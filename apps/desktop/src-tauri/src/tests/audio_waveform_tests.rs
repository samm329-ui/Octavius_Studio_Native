//! P0 waveform regression: the fine native envelope is cached by asset
//! identity + size + mtime and re-bucketed for each zoom/scroll window.

use std::sync::Arc;

use crate::commands::audio::{
    slice_cached_waveform_window, waveform_cache_budget_bytes, waveform_cache_key,
    CachedWaveformPeaks, WaveformCache,
};
use crate::*;

#[test]
fn waveform_cache_key_tracks_asset_identity_size_and_mtime() {
    let key = waveform_cache_key("C:\\proj\\assets\\take.wav", 127_273_614, 42);
    assert_eq!(key, waveform_cache_key("C:\\proj\\assets\\take.wav", 127_273_614, 42));
    assert_ne!(key, waveform_cache_key("C:\\proj\\assets\\take.wav", 127_273_614, 43));
    assert_ne!(key, waveform_cache_key("C:\\proj\\assets\\take.wav", 127_273_615, 42));
    assert_ne!(key, waveform_cache_key("C:\\proj\\assets\\other.wav", 127_273_614, 42));
}

#[test]
fn one_cached_fine_envelope_serves_multiple_windows_without_redecoding() {
    let app = AppState::new();
    let key = waveform_cache_key("take.wav", 1000, 7);
    let samples: Vec<f32> = (0..4800).map(|i| i as f32 / 4800.0).collect();
    let fine = ner_audio::analysis::waveform::waveform_level(&[samples], 4800, 256);
    {
        let mut cache = app.waveform_peaks.lock();
        cache.insert(
            key.clone(),
            Arc::new(CachedWaveformPeaks {
                channel_level: None,
                sample_rate: 48_000,
                start_sec: 0.0,
                duration_secs: 0.1,
                fine,
            }),
        );
        assert_eq!(cache.len(), 1);
    }

    let first = {
        let mut cache = app.waveform_peaks.lock();
        let entry = cache.get(&key).expect("fine envelope cached");
        ner_audio::analysis::waveform::slice_and_merge(&entry.fine, 0, 2400, 64)
    };
    let second = {
        let mut cache = app.waveform_peaks.lock();
        let entry = cache.get(&key).expect("fine envelope cached");
        ner_audio::analysis::waveform::slice_and_merge(&entry.fine, 2400, 4800, 64)
    };

    assert_eq!(first.frames, 2400);
    assert_eq!(second.frames, 2400);
    assert_eq!(first.buckets.len(), 64);
    assert_eq!(second.buckets.len(), 64);
    // The two windows carry different signal — the view is range-accurate,
    // not the same coarse envelope repeated for every zoom position.
    assert!(
        (first.buckets[0].peak - second.buckets[0].peak).abs() > 0.1,
        "different windows must carry different peaks"
    );
    assert_eq!(app.waveform_peaks.lock().len(), 1, "no second decode/cached entry");
}

#[test]
fn a_stale_fine_envelope_is_not_reused_after_a_new_asset_version() {
    let app = AppState::new();
    let old_key = waveform_cache_key("take.wav", 1000, 7);
    let new_key = waveform_cache_key("take.wav", 1000, 8);
    let fine = ner_audio::analysis::waveform::waveform_level(&[vec![0.0f32; 256]], 256, 8);
    app.waveform_peaks.lock().insert(
        old_key.clone(),
        Arc::new(CachedWaveformPeaks {
                channel_level: None,
            sample_rate: 48_000,
            start_sec: 0.0,
            duration_secs: 0.005,
            fine,
        }),
    );
    assert!(app.waveform_peaks.lock().get(&old_key).is_some());
    assert!(app.waveform_peaks.lock().get(&new_key).is_none());
}

#[test]
fn whole_asset_envelope_slices_exactly_for_viewports() {
    // 4 s at 8 kHz: first half quiet, second half loud.
    let mut samples = vec![0.25f32; 32_000];
    samples[16_000..].fill(0.8);
    let fine = ner_audio::analysis::waveform::waveform_level(&[samples], 32_000, 256);
    let entry = CachedWaveformPeaks {
                channel_level: None,
        sample_rate: 8_000,
        start_sec: 0.0,
        duration_secs: 4.0,
        fine,
    };

    let (early, early_start, early_end) =
        slice_cached_waveform_window(&entry, 0, 1_000, 64).expect("early viewport");
    let (late, late_start, late_end) =
        slice_cached_waveform_window(&entry, 2_000, 3_000, 64).expect("late viewport");
    assert_eq!((early.frames, early.buckets.len()), (8_000, 64));
    assert_eq!((late.frames, late.buckets.len()), (8_000, 64));
    assert!((early_start - 0.0).abs() < 1e-9);
    assert!((early_end - 1.0).abs() < 1e-9);
    assert!((late_start - 2.0).abs() < 1e-9);
    assert!((late_end - 3.0).abs() < 1e-9);
    assert!((early.buckets[0].peak - 0.25).abs() < 0.01);
    assert!((late.buckets[0].peak - 0.8).abs() < 0.01);

    // A window outside the cached asset must not be silently clamped.
    assert!(slice_cached_waveform_window(&entry, 3_500, 4_500, 64).is_none());
}

// ── PRA-04: bounded waveform cache ─────────────────────────────────────

fn synthetic_entry(buckets: usize) -> Arc<CachedWaveformPeaks> {
    Arc::new(CachedWaveformPeaks {
                channel_level: None,
        sample_rate: 48_000,
        start_sec: 0.0,
        duration_secs: 1.0,
        fine: ner_audio::analysis::WaveformLevel {
            bucket_count: buckets,
            frames_per_bucket: 1,
            frames: buckets,
            buckets: vec![
                ner_audio::analysis::waveform::PeakBucket::SILENT;
                buckets
            ],
        },
    })
}

#[test]
fn waveform_budget_tiers_match_ram_policy() {
    assert_eq!(waveform_cache_budget_bytes(8 * 1024 * 1024 * 1024), 64 * 1024 * 1024);
    assert_eq!(waveform_cache_budget_bytes(16 * 1024 * 1024 * 1024), 128 * 1024 * 1024);
    assert_eq!(waveform_cache_budget_bytes(4 * 1024 * 1024 * 1024), 32 * 1024 * 1024);
    assert_eq!(waveform_cache_budget_bytes(0), 32 * 1024 * 1024);
}

#[test]
fn cache_insertion_within_budget_and_hit() {
    let mut cache = WaveformCache::new(1_000_000);
    cache.insert("a|0|100".into(), synthetic_entry(100));
    assert_eq!(cache.len(), 1);
    assert!(cache.owned_bytes() >= 100 * 16, "accounting charges bucket capacity");
    assert!(cache.owned_bytes() < 100 * 16 + 1024, "accounting overhead stays small");
    assert!(cache.get("a|0|100").is_some());
    assert!(cache.get("missing").is_none());
}

#[test]
fn lru_eviction_respects_recency() {
    // Budget fits roughly two 100-bucket entries (each ~1.7 KB accounted).
    let mut cache = WaveformCache::new(4_000);
    cache.insert("a".into(), synthetic_entry(100));
    cache.insert("b".into(), synthetic_entry(100));
    // Touch a: b becomes least-recently-used.
    assert!(cache.get("a").is_some());
    cache.insert("c".into(), synthetic_entry(100));
    assert!(cache.owned_bytes() <= 4_000);
    assert!(cache.get("b").is_none(), "LRU entry b must be evicted");
    assert!(cache.get("a").is_some(), "recently used a must survive");
    assert!(cache.get("c").is_some());
}

#[test]
fn oversized_entry_is_returned_but_not_retained() {
    let mut cache = WaveformCache::new(1_000);
    let returned = cache.insert("big".into(), synthetic_entry(10_000));
    assert_eq!(returned.fine.buckets.len(), 10_000, "caller still receives its waveform");
    assert_eq!(cache.len(), 0, "oversized entry must not defeat the budget");
    assert_eq!(cache.owned_bytes(), 0);
}

#[test]
fn same_key_replacement_does_not_double_count() {
    let mut cache = WaveformCache::new(1_000_000);
    cache.insert("k".into(), synthetic_entry(100));
    let first = cache.owned_bytes();
    cache.insert("k".into(), synthetic_entry(200));
    assert_eq!(cache.len(), 1);
    let second = cache.owned_bytes();
    assert!(second > first, "larger replacement charges its own bytes");
    assert!(
        second < first + 200 * 16,
        "replacement must release the old entry, not sum both: first={first} second={second}"
    );
    assert_eq!(cache.get("k").unwrap().fine.buckets.len(), 200);
}

#[test]
fn stress_insertions_never_exceed_budget() {
    let budget = 8_192u64;
    let mut cache = WaveformCache::new(budget);
    for i in 0..300 {
        cache.insert(format!("asset|win{i}"), synthetic_entry(200));
        assert!(
            cache.owned_bytes() <= budget,
            "owned {} exceeded budget {} at insert {i}",
            cache.owned_bytes(),
            budget
        );
    }
    assert!(cache.len() < 300, "eviction must have occurred under stress");
    assert!(cache.get("asset|win299").is_some(), "most recent survives");
    assert!(cache.get("asset|win0").is_none(), "oldest evicted");
}

#[test]
fn many_sequential_windows_keep_recent_and_bounded() {
    let budget = 64_000u64;
    let mut cache = WaveformCache::new(budget);
    for i in 0..200 {
        cache.insert(format!("w{i}"), synthetic_entry(100));
    }
    assert!(cache.owned_bytes() <= budget);
    assert!(cache.get("w199").is_some());
    assert!(cache.get("w0").is_none());
}

#[test]
fn active_reader_survives_eviction() {
    let mut cache = WaveformCache::new(4_000);
    let held = cache.insert("held".into(), synthetic_entry(100));
    let reader_ref = std::sync::Arc::clone(&held);
    // Force the held entry out of the cache.
    for i in 0..10 {
        cache.insert(format!("filler{i}"), synthetic_entry(100));
    }
    assert!(cache.get("held").is_none(), "evicted from cache");
    assert_eq!(
        reader_ref.fine.buckets.len(),
        100,
        "active reader's envelope remains valid after eviction"
    );
}

#[test]
fn remove_asset_drops_only_that_assets_entries() {
    let mut cache = WaveformCache::new(1_000_000);
    cache.insert("C:\\a.wav|100|1|2|256|0|1000".into(), synthetic_entry(50));
    cache.insert("C:\\a.wav|100|1|2|256|1000|2000".into(), synthetic_entry(50));
    cache.insert("C:\\b.wav|100|1|2|256|0|1000".into(), synthetic_entry(50));
    let before = cache.owned_bytes();
    assert_eq!(cache.remove_asset("C:\\a.wav"), 2);
    assert_eq!(cache.len(), 1);
    assert!(cache.owned_bytes() < before);
    assert!(cache.get("C:\\b.wav|100|1|2|256|0|1000").is_some());
}

#[test]
fn concurrent_insertions_cannot_exceed_budget() {
    use std::sync::Mutex as StdMutex;
    let budget = 16_384u64;
    let cache = Arc::new(StdMutex::new(WaveformCache::new(budget)));
    let mut handles = Vec::new();
    for t in 0..8 {
        let cache = Arc::clone(&cache);
        handles.push(std::thread::spawn(move || {
            for i in 0..100usize {
                let mut c = cache.lock().unwrap();
                c.insert(format!("t{t}|win{i}"), synthetic_entry(100));
                let _ = c.get(&format!("t{t}|win{}", i.saturating_sub(1)));
                assert!(c.owned_bytes() <= budget);
            }
        }));
    }
    for h in handles {
        h.join().expect("worker panicked");
    }
    assert!(cache.lock().unwrap().owned_bytes() <= budget);
}
