//! Regression tests for VF-01: MatteCache OAMR admission must never run while
//! holding the shared `matte_cache` mutex that the shell's `"matte_cache"`
//! reclaimer locks.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ner_mask_intel::{MatteFrameProvider, MediaTime};
use ner_protocol::resource_pressure::{
    global_resource_snapshot, register_reclaimer_guard, set_memory_ceilings,
    DEFAULT_HARD_CEILING_BYTES, DEFAULT_SOFT_CEILING_BYTES,
};

use crate::commands::mattes::{
    matte_stage_append, matte_stage_begin, matte_stage_finish, sync_preview_matte,
};
use crate::state::core::AppState;

use super::preview_matte_tests::{project_with_matte_mask, SET};

static CEILING_TEST_LOCK: Mutex<()> = Mutex::new(());

struct CeilingRestore;

impl Drop for CeilingRestore {
    fn drop(&mut self) {
        set_memory_ceilings(DEFAULT_SOFT_CEILING_BYTES, DEFAULT_HARD_CEILING_BYTES);
    }
}

fn media_us(us: i64) -> MediaTime {
    MediaTime::new(us, 1, 1_000_000).expect("valid timebase")
}

#[test]
fn preview_matte_over_hard_ceiling_runs_reclaimers_without_reentrant_deadlock() {
    let _serial = CEILING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _restore = CeilingRestore;

    let project = project_with_matte_mask(1);
    let app = AppState::new();
    let dir = std::env::temp_dir().join(format!("octavius-vf01-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    *app.assets_base.lock() = dir.clone();
    app.store.lock().replace_project(project);
    app.sync_project_assets().expect("sync assets");

    // Stage a 3-frame matte set at 0, 1s, 2s.
    let expected_pts = vec![0, 1_000_000, 2_000_000];
    let begin = matte_stage_begin(
        &app,
        SET.into(),
        1,
        4,
        2,
        Some("r8".into()),
        30.0,
        3,
        expected_pts,
    )
    .expect("begin staging");
    for (i, _) in (0..3).enumerate() {
        matte_stage_append(&app, &begin.staging_id, i as i64 * 1_000_000, &[200; 8])
            .expect("append frame");
    }
    matte_stage_finish(&app, &begin.staging_id).expect("finish staging");
    assert!(sync_preview_matte(&app, true).expect("sync preview matte"));

    let provider: Arc<dyn MatteFrameProvider> = app
        .preview_matte_provider()
        .expect("preview matte provider installed");
    // Warm frame 0 into the shared cache so retained_bytes > 0.
    let warm = provider
        .get_matte(SET, media_us(0))
        .expect("get warm matte")
        .expect("warm matte present");
    assert_eq!(warm.data.len(), 8);
    {
        let cache = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        assert!(cache.retained_bytes() > 0);
        assert_eq!(cache.accounting_bytes(), cache.retained_bytes() as u64);
    }

    // Prove global reclaimer dispatch fires during our provider call: a probe
    // callback plus the real AppState `"matte_cache"` reclaimer are both run by
    // `enforce_pressure_policy(true)`. On pre-fix code, the `"matte_cache"` callback
    // re-locks `app.matte_cache` on this same thread and deadlocks inside `get_matte`.
    let probe_calls = Arc::new(AtomicUsize::new(0));
    let probe_calls_thread = Arc::clone(&probe_calls);
    let _probe_guard = register_reclaimer_guard("vf01_matte_probe", move |_tier| {
        probe_calls_thread.fetch_add(1, Ordering::Relaxed);
        0
    });
    let reclaims_before = global_resource_snapshot().reclaims_triggered;

    // Hard ceiling = 1 byte forces every positive NonEssential growth request
    // over the hard ceiling and into the inline reclaimer path.
    set_memory_ceilings(1, 1);

    let (tx, rx) = std::sync::mpsc::channel();
    let provider_thread = Arc::clone(&provider);
    let worker = std::thread::spawn(move || {
        let res = provider_thread.get_matte(SET, media_us(1_000_000));
        let _ = tx.send(res);
    });
    let result = rx
        .recv_timeout(Duration::from_secs(15))
        .expect("preview get_matte must complete without deadlock over hard ceiling")
        .expect("get_matte result ok")
        .expect("frame returned even when cache insert is rejected");
    worker.join().expect("provider thread join");
    assert_eq!(result.data.as_slice(), &[200; 8]);

    assert!(probe_calls.load(Ordering::Relaxed) >= 1, "reclaimer callbacks must have run");
    assert!(
        global_resource_snapshot().reclaims_triggered > reclaims_before,
        "hard-ceiling enforcement must trigger global reclaims"
    );

    // Cache mutex is immediately available and accounting is self-consistent.
    {
        let cache = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(cache.accounting_bytes(), cache.retained_bytes() as u64);
        assert!(cache.retained_bytes() <= warm.data.capacity() * 3);
    }

    drop(provider);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn put_shared_on_app_cache_preserves_unique_arc_and_replacement_accounting() {
    let _serial = CEILING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _restore = CeilingRestore;
    let app = AppState::new();

    // Ensure positive growth is admitted (well above any live tracked bytes).
    let total = ner_protocol::resource_pressure::aggregate_memory_snapshot().total_bytes;
    set_memory_ceilings(total.saturating_add(512 * 1024 * 1024), total.saturating_add(1024 * 1024 * 1024));

    let frame_a = Arc::new(
        ner_mask_intel::MatteFrame::from_r8(16, 16, media_us(0), vec![10; 256], 1.0).unwrap(),
    );
    let frame_b = Arc::new(
        ner_mask_intel::MatteFrame::from_r8(32, 16, media_us(0), vec![20; 512], 1.0).unwrap(),
    );
    let frame_c = Arc::new(
        ner_mask_intel::MatteFrame::from_r8(16, 8, media_us(0), vec![30; 128], 1.0).unwrap(),
    );

    let shared = app.matte_cache.clone();
    assert!(ner_mask_intel::MatteCache::put_shared(&shared, "m1", "k1", Arc::clone(&frame_a)));
    {
        let c = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(c.retained_bytes(), frame_a.data.capacity());
        assert_eq!(c.accounting_bytes(), c.retained_bytes() as u64);
    }

    // Same Arc retained by a second entry adds zero unique bytes.
    assert!(ner_mask_intel::MatteCache::put_shared(&shared, "m2", "k2", Arc::clone(&frame_a)));
    // Re-putting the identical Arc at the same slot is also zero growth.
    assert!(ner_mask_intel::MatteCache::put_shared(&shared, "m1", "k1", Arc::clone(&frame_a)));
    {
        let c = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(c.retained_bytes(), frame_a.data.capacity());
        assert_eq!(c.accounting_bytes(), c.retained_bytes() as u64);
    }

    // Replacing m2's slot with B while m1 still references A: A stays retained
    // (shared_refs > 1), so only B's 512 bytes are newly added.
    assert!(ner_mask_intel::MatteCache::put_shared(&shared, "m2", "k2", Arc::clone(&frame_b)));
    {
        let c = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        let expected = frame_a.data.capacity() + frame_b.data.capacity();
        assert_eq!(c.retained_bytes(), expected);
        assert_eq!(c.accounting_bytes(), expected as u64);
    }

    // Replacing m1's slot (last cache ref to A) with C: A's unique bytes are released.
    assert!(ner_mask_intel::MatteCache::put_shared(&shared, "m1", "k1", Arc::clone(&frame_c)));
    {
        let c = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        let expected = frame_b.data.capacity() + frame_c.data.capacity();
        assert_eq!(c.retained_bytes(), expected);
        assert_eq!(c.accounting_bytes(), expected as u64);
    }

    // Concurrent producers on the shared cache never corrupt accounting.
    let mut handles = Vec::new();
    for t in 0..4u8 {
        let shared = shared.clone();
        handles.push(std::thread::spawn(move || {
            for i in 0..24 {
                let ts = MediaTime::new(10_000_000 + i as i64 * 33_333 + t as i64, 1, 1_000_000).unwrap();
                let f = Arc::new(
                    ner_mask_intel::MatteFrame::from_r8(8, 8, ts, vec![t; 64], 1.0).unwrap(),
                );
                ner_mask_intel::MatteCache::put_shared(&shared, "concurrent", "kc", f);
            }
        }));
    }
    for h in handles {
        h.join().expect("producer join");
    }
    let c = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(c.accounting_bytes(), c.retained_bytes() as u64);
    assert!(c.retained_bytes() <= c.byte_budget());
}
