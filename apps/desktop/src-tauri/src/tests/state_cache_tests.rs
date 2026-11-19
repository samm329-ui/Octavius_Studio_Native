use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::preview_loop::*;
use crate::preview_pipeline::*;
use crate::*;
use octavius_playback::scene::*;

use super::helpers::*;

#[test]
fn app_state_is_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<AppState>();
}


#[test]
fn audio_sink_starts_inactive_and_survives_transport_calls() {
    // Phase 10: the managed audio sink must be inert until a project's PCM
    // is loaded, and must never panic or open a device in that state (the
    // `play()` path returns early on an empty buffer).
    let app = AppState::new();
    assert!(
        !app.audio.lock().is_active(),
        "no PCM loaded => sink inactive"
    );
    assert!(
        !app.audio.lock().is_playing(),
        "a fresh sink must report parked, never armed"
    );
    {
        let mut a = app.audio.lock();
        a.seek(1234.0);
        a.set_volume(0.5);
        a.play();
        a.pause();
    }
    assert!(!app.audio.lock().is_active(), "still inactive after calls");
    assert!(
        !app.audio.lock().is_playing(),
        "pause must leave the sink parked (the pause-path assertion reads this)"
    );
}


/// THE AUDIO COMMANDS MUST NOT RUN ON THE TAURI MAIN THREAD.
///
/// A SYNCHRONOUS `#[tauri::command]` runs ON THE MAIN THREAD; an `async
/// fn` command is spawned onto the async runtime instead (`tauri::ipc`
/// calls `crate::async_runtime::spawn` for it). That distinction is
/// load-bearing here, not a style choice:
///
/// * `octavius_audio_load` renders the WHOLE PROJECT's audio mix into one
///   PCM buffer (the captured 18.22 s project = 1 748 944 samples) and
///   holds `state.audio` for the whole render.
/// * The preview delivers pixels through `with_webview`, which (wry
///   0.55.1, `dispatch_handler`) POSTs a message to the HOST WINDOW and
///   runs the closure on that window's thread — the Tauri main thread.
///   A busy main thread means the closure never runs, the sink's 100 ms
///   `SHARED_POST_TIMEOUT` expires, and the frame falls back to PNG.
///
/// The captured session shows exactly that: "shared-buffer post failed;
/// using PNG fallback ... shared presentation post timed out" landing
/// INSIDE the audio-load window (play armed 17:07:59.010, mix completed
/// 17:08:01.625, post timed out 17:07:59.887).
///
/// Every command that takes `state.audio` is async for the same reason: a
/// `play`/`pause`/`seek` that lands while a load is in flight would
/// otherwise block the main thread for the rest of that render.
///
/// This scans the source so the fix cannot be silently reverted by a
/// "make it consistent again" edit.
#[test]
fn the_audio_commands_are_async_so_they_never_block_the_main_thread() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/commands/audio.rs"),
    )
    .expect("the shell source must be readable");
    for command in [
        "octavius_audio_load",
        "octavius_audio_play",
        "octavius_audio_pause",
        "octavius_audio_seek",
        "octavius_audio_playhead",
        "octavius_audio_is_active",
        "octavius_audio_set_volume",
        "octavius_audio_set_fade",
    ] {
        let needle = format!("async fn {command}(");
        assert!(
            source.contains(&needle),
            "{command} must be an `async fn` command: a synchronous one runs on \
             the Tauri main thread, and the shared-buffer presentation path \
             needs that thread to stay free"
        );
    }
}


/// The rolling rate must read zero before any traffic, then report a real
/// rate ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â and must never divide by a window that never opened, which is what
/// would turn "no publications yet" into a huge bogus fps.
#[test]
fn the_rate_window_reads_zero_before_any_publication() {
    let perf = PerfCounters::default();
    assert_eq!(
        perf.achieved_fps_milli(),
        0,
        "an idle renderer must not invent a frame rate"
    );
}


#[test]
fn the_rate_window_reports_a_rate_once_frames_are_published() {
    let perf = PerfCounters::default();
    for _ in 0..30 {
        perf.note_publish();
        // Past the 200ms floor so the read is a rate, not a single sample.
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let fps_milli = perf.achieved_fps_milli();
    assert!(
        fps_milli > 0,
        "30 publications over ~300ms must read as a positive rate"
    );
    // 30 frames in ~300ms is ~100fps by construction (the sleep dominates
    // nothing), so only the order of magnitude is asserted: the point is that
    // it is a RATE (scaled by elapsed time), not the raw count of 30.
    assert!(
        fps_milli > 30_000,
        "a rate must be scaled by elapsed time, got {fps_milli} milli-fps"
    );
}


/// The snapshot must always name the frame budget, so a caller can compare
/// `render.frame.total.p95` against it without doing the arithmetic.
#[test]
fn the_frame_budget_matches_the_sequence_fps() {
    // The budget is the reciprocal of the fps, not a rounded 33ms ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â and it is
    // stored at nanosecond precision, so the comparison is a tolerance
    /// rather than an exact float equality.
    fn close(actual: std::time::Duration, expected_secs: f64) -> bool {
        (actual.as_secs_f64() - expected_secs).abs() < 1e-6
    }
    assert!(close(preview_pipeline::frame_deadline(30.0), 1.0 / 30.0));
    assert!(close(preview_pipeline::frame_deadline(60.0), 1.0 / 60.0));
    let at_30 = preview_pipeline::frame_deadline(30.0);
    assert!(
        at_30.as_micros() > 33_000 && at_30.as_micros() < 33_400,
        "30fps budget is ~33.3ms, got {at_30:?}"
    );
    // Out-of-range rates are clamped by the same expression the render loop
    // uses, so a malformed project fps cannot produce a zero budget.
    assert_eq!(
        preview_pipeline::frame_deadline(0.0),
        preview_pipeline::frame_deadline(1.0)
    );
    assert_eq!(
        preview_pipeline::frame_deadline(1000.0),
        preview_pipeline::frame_deadline(120.0)
    );
}


/// Decode stall counters must be readable through `Arc<dyn FrameProvider>`,
/// and a provider with no streaming leg must say so rather than answer
/// zeroes that read as a healthy stream.
///
/// This is the seam the decode diagnosis depends on: a caller holding trait
/// objects has to be able to ask "why is decode slow" without a downcast, and
/// "I have no stream to measure" has to be distinguishable from "my stream
/// is fine".
#[test]
fn a_provider_without_a_streaming_leg_reports_no_summary() {
    struct BareProvider;
    impl ner_decoder::FrameProvider for BareProvider {
        fn dimensions(&self) -> (u32, u32) {
            (16, 9)
        }
        fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
            anyhow::bail!("no frames")
        }
    }
    let provider: Arc<dyn ner_decoder::FrameProvider> = Arc::new(BareProvider);
    assert!(
        provider.stall_summary().is_none(),
        "a provider with no stream must not report zeroes, which would read \
         as a healthy decode leg"
    );
}


/// The audio media-resolution report must be a faithful projection of the
/// shared resolver, and it must survive a load with no clips.
#[test]
fn the_audio_source_report_starts_empty_and_is_readable() {
    let app = AppState::new();
    assert!(
        app.audio_sources.lock().is_empty(),
        "a fresh shell has resolved nothing yet"
    );
}


/// A clip whose media cannot be resolved must be REPORTED, not dropped.
///
/// This is the shape of the bug being closed: an unresolvable `src` used to
/// be left in place, the mixer opened nothing, and the sink played a
/// zero-length buffer ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â silence with no error anywhere.
#[test]
fn an_unresolvable_media_reference_is_reported_rather_than_ignored() {
    let dir = std::env::temp_dir().join("octavius-audio-report-unresolvable");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let resolved = octavius_media::resolve_clip_media(
        &serde_json::json!({ "src": "http://asset.localhost/missing.wav" }),
        &dir,
    );
    assert!(!resolved.is_resolved());
    let reason = resolved.reason.unwrap_or_default();
    assert!(
        reason.contains("asset-protocol URL"),
        "the report must name the failure, got {reason}"
    );
}


#[test]
fn frame_cache_starts_empty_and_round_trips_a_frame() {
    // Phase 11: the managed cache must start empty at the default capacity
    // and actually retain a stored frame (the render loop depends on this).
    let app = AppState::new();
    {
        let c = app.frame_cache.lock();
        assert!(c.is_empty());
        assert!(c.capacity() == 60 || c.capacity() == 120, "unexpected capacity: {}", c.capacity());
    }
    let key = FrameKey::new(0, 64, 64);
    let bytes = 64 * 64 * 4;
    app.frame_cache
        .lock()
        .insert(key, RgbaFrame::new(64, 64, vec![1u8; bytes]), 30.0);

    let c = app.frame_cache.lock();
    assert_eq!(1, c.len());
    assert!(c.contains(key));
    assert_eq!(bytes, c.byte_len());
    // A cached frame's span reads as "cached" (yellow), not baked (green).
    assert_eq!(
        octavius_playback::frame_cache::CacheTier::Cached,
        c.tier_at(10.0)
    );
    assert_eq!(
        octavius_playback::frame_cache::CacheTier::Uncached,
        c.tier_at(10_000.0)
    );
}


#[test]
fn cached_frame_rgba_serves_pixels_and_fallback_encodes_once() {
    // Live cache hits publish RGBA; the PNG fallback encodes once per key
    // downstream instead of on every hit.
    let app = AppState::new();
    let key = FrameKey::new(0, 8, 8);
    app.frame_cache
        .lock()
        .insert(key, RgbaFrame::new(8, 8, vec![0u8; 8 * 8 * 4]), 30.0);

    assert!(cached_frame_rgba(&app.frame_cache, FrameKey::new(99, 8, 8)).is_none());
    let cached = cached_frame_rgba(&app.frame_cache, key).expect("cached RGBA");
    assert_eq!((8, 8), (cached.width, cached.height));
    assert_eq!(8 * 8 * 4, cached.rgba.len());
    assert!(app.frame_cache.lock().get_encoded(key).is_none());

    let first = crate::commands::preview::encode_png_for_cache(
        &app.frame_cache,
        key,
        &cached.rgba,
        cached.width,
        cached.height,
    )
    .expect("fallback encode");
    assert!(!first.is_empty());
    assert_eq!(Some(&first[..]), app.frame_cache.lock().get_encoded(key));
    for _ in 0..3 {
        let again = crate::commands::preview::encode_png_for_cache(
            &app.frame_cache,
            key,
            &cached.rgba,
            cached.width,
            cached.height,
        )
        .expect("stored encode");
        assert_eq!(first, again);
    }
}


#[test]
fn preview_frame_is_fresh_tracks_the_live_playhead() {
    // Newest-frame-wins contract: a frame the loop produced for the
    // playhead it cloned is fresh only while the playhead still points at
    // it. A 500ms seek always crosses a frame boundary (any fps >= 1), so
    // the pre-seek key must read stale afterwards ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â that staleness is what
    // lets the loop drop late frames instead of emitting them into a gap.
    let app = seeded_app();
    let cfg = PreviewConfig {
        enabled: true,
        width: 64,
        height: 64,
    };
    app.transport_seek(0.0);
    let key_at_zero = current_preview_key(&app, cfg);
    assert!(
        preview_frame_is_fresh(&app, cfg, key_at_zero),
        "the frame for the current playhead must read fresh"
    );
    app.transport_seek(500.0);
    assert!(
        !preview_frame_is_fresh(&app, cfg, key_at_zero),
        "a frame produced before the seek must read stale, so the loop drops it"
    );
    assert!(
        preview_frame_is_fresh(&app, cfg, current_preview_key(&app, cfg)),
        "the frame for the new playhead must read fresh"
    );
}


#[test]
fn perf_counters_keep_timings_and_event_counts_side_by_side() {
    // The snapshot merges both maps, so timings and lifecycle counters
    // must coexist without colliding: a dropped-stale count must never
    // overwrite a phase timing or vice versa.
    let perf = PerfCounters::default();
    perf.record("render-loop.render", 123);
    perf.increment("render-loop.emitted");
    perf.increment("render-loop.dropped-stale");
    perf.increment("render-loop.dropped-stale");

    assert_eq!(Some(&123), perf.last_us.lock().get("render-loop.render"));
    assert_eq!(Some(&1), perf.counts.lock().get("render-loop.emitted"));
    assert_eq!(
        Some(&2),
        perf.counts.lock().get("render-loop.dropped-stale")
    );
    assert!(
        perf.last_us
            .lock()
            .get("render-loop.dropped-stale")
            .is_none(),
        "event counters must not leak into the timing map"
    );
}


#[test]
fn cached_frame_rgba_stops_serving_after_invalidation() {
    // An edit invalidates the frame and its encoding together, otherwise
    // the fallback would stream a frame the cache no longer holds.
    let app = AppState::new();
    let key = FrameKey::new(0, 8, 8);
    app.frame_cache
        .lock()
        .insert(key, RgbaFrame::new(8, 8, vec![0u8; 8 * 8 * 4]), 30.0);
    assert!(cached_frame_rgba(&app.frame_cache, key).is_some());

    app.frame_cache.lock().invalidate_from_ms(0.0, 30.0);
    assert!(cached_frame_rgba(&app.frame_cache, key).is_none());
    assert!(app.frame_cache.lock().get_encoded(key).is_none());

    // A revision bump (project-level change) must also drop it.
    let key2 = FrameKey::new(5, 8, 8);
    app.frame_cache
        .lock()
        .insert(key2, RgbaFrame::new(8, 8, vec![0u8; 8 * 8 * 4]), 30.0);
    assert!(cached_frame_rgba(&app.frame_cache, key2).is_some());
    app.frame_cache.lock().set_revision(1);
    assert!(cached_frame_rgba(&app.frame_cache, key2).is_none());
}


#[test]
fn preview_supersede_aligns_frame_cache_era_with_snapshot_revision() {
    // The frame cache revision IS the era the live worker's insert guard
    // compares against. Every path that invalidates the snapshot must
    // align the cache era with it, or the worker refuses inserts until
    // some unrelated edit re-aligns them (silently empty raster cache).
    let app = AppState::new();
    let start_revision = app.preview_snapshot.revision();
    assert_eq!(app.frame_cache.lock().revision(), start_revision);

    // Content edit boundary.
    app.note_preview_content_edit();
    let after_edit = app.preview_snapshot.revision();
    assert!(after_edit > start_revision);
    assert_eq!(app.frame_cache.lock().revision(), after_edit);

    // Explicit-transition boundary (generation bump).
    app.supersede_preview_for_edit();
    let after_supersede = app.preview_snapshot.revision();
    assert!(after_supersede > after_edit);
    assert_eq!(app.frame_cache.lock().revision(), after_supersede);

    // Project swap boundary.
    app.invalidate_render_caches();
    let after_swap = app.preview_snapshot.revision();
    assert!(after_swap > after_supersede);
    assert_eq!(app.frame_cache.lock().revision(), after_swap);
}


#[test]
fn cache_insert_is_current_rejects_frames_of_a_past_era() {
    // Race reproduction: the render samples (generation, revision) at
    // tick start; an edit commits; the render completes and tries to
    // insert. The guard must run BOTH halves under the cache mutex and
    // must refuse once the revision has moved — with or without a
    // generation change.
    let app = seeded_app();
    let app: &AppState = &app;
    let generation = app.preview_generation.load(std::sync::atomic::Ordering::Acquire);
    let revision = app.preview_snapshot.revision();
    assert!(
        app.cache_insert_is_current(generation, revision),
        "fresh identity must be insertable"
    );

    // Edit lands between the render and the insert (content revision
    // axis, no generation bump):
    app.note_preview_content_edit();
    assert!(
        !app.cache_insert_is_current(generation, revision),
        "a pre-edit frame must not enter the post-edit cache era"
    );
    let new_revision = app.preview_snapshot.revision();
    assert!(
        app.cache_insert_is_current(generation, new_revision),
        "a frame rendered in the new era is insertable"
    );

    // Edit lands on the explicit-transition axis (generation bump):
    let gen2 = app.preview_generation.load(std::sync::atomic::Ordering::Acquire);
    app.supersede_preview_for_edit();
    assert!(
        !app.cache_insert_is_current(gen2, app.preview_snapshot.revision()),
        "a frame of a superseded generation must not be cached"
    );
}


/// REGRESSION: the live worker's cache-insert must never self-deadlock.
///
/// # The defect
///
/// `render_worker_main` holds `state.frame_cache.lock()` across the
/// revision check and the insert, because that atomicity is the entire
/// point of the check. It used to do that by calling
/// `AppState::cache_insert_is_current` INSIDE the hold — and that method
/// acquires `frame_cache` again. `frame_cache` is a `parking_lot::Mutex`
/// (`lib.rs:20`), which is NOT reentrant, so the second acquisition parks
/// the render worker forever while it still holds the first guard.
///
/// # Why the freeze looked like everything else at once
///
/// The worker dies on the FIRST live frame that takes the generic render
/// path (`from_fast_path == false`). It never reaches the ring publish, so
/// nothing is ever delivered; but the playback clock is a different thread
/// and keeps advancing, so the symptom is "clock runs, preview frozen".
/// The still / on-demand path renders and publishes normally because it
/// never calls this guard under a held mutex — which is exactly why
/// scrubbing appeared healthy and masked the fault.
///
/// # Why a timeout, not a value assertion
///
/// A self-deadlock cannot be observed as a wrong value; the thread simply
/// stops. `join()` would hang the suite instead of failing it, and a test
/// that can only hang is a test nobody trusts. The worker sends its key
/// over a channel and the main thread asserts it arrives well inside any
/// real render time — generous enough not to flake, far too short to
/// absorb a genuine deadlock.
#[test]
fn live_cache_insert_never_self_deadlocks_on_frame_cache() {
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::Duration;

    const INSERT_BUDGET: Duration = Duration::from_secs(5);

    let app = Arc::new(seeded_app());
    let generation = app.preview_generation.load(std::sync::atomic::Ordering::Acquire);
    let revision = app.preview_snapshot.revision();

    let (tx, rx) = mpsc::channel();
    let worker = Arc::clone(&app);
    std::thread::spawn(move || {
        // The EXACT production entry point used by `render_worker_main`
        // (lib.rs:8770): one `frame_cache` hold covering the era check and
        // the insert. Not a re-implementation — if the hold is ever
        // re-entered, this thread parks and the assertion below fires.
        let outcome = worker.live_cache_insert(
            FrameKey::new(0, 64, 64),
            RgbaFrame::new(64, 64, vec![7u8; 64 * 64 * 4]),
            30.0,
            generation,
            revision,
        );
        let _ = tx.send(matches!(outcome, LiveCacheInsert::Inserted));
    });

    let inserted = rx.recv_timeout(INSERT_BUDGET).unwrap_or_else(|e| {
        panic!(
            "the live cache-insert did not complete within {INSERT_BUDGET:?} ({e}); \
             `frame_cache` is a non-reentrant parking_lot::Mutex and the worker \
             re-acquired it while still holding the guard, so the render worker \
             parked forever on the first non-fast-path frame — playback continued \
             with no frame ever reaching the preview ring"
        )
    });

    assert!(inserted, "a fresh-identity frame must be insertable");
    // The insert really landed, so the sequence completed end to end rather
    // than merely not-deadlocking.
    assert!(
        app.frame_cache.lock().contains(FrameKey::new(0, 64, 64)),
        "the guarded insert must have reached the cache"
    );
}


/// The insert and the era check must be ONE atomic step.
///
/// The retired implementation sampled the era, RELEASED the cache lock,
/// and then took it again to insert. An edit landing in that window
/// slipped a pre-edit frame into the post-edit era — the exact defect
/// `live_cache_insert` exists to prevent.
///
/// This test is deterministic, not timing-based: whatever the
/// interleaving of the two threads is, the cache must not hold a frame
/// from the pre-edit era at the end.
///   * the insert lands BEFORE the edit → the edit clears the cache;
///   * the insert lands AFTER the edit → the stale identity is refused.
/// The broken implementation had a third outcome: the insert lands
/// AFTER the check but BEFORE the edit's clear... which the clear also
/// removes — but the broken window is the one where the check passes,
/// the edit clears, and THEN the stale frame is inserted. That frame
/// survives in the post-edit era, and this test fails.
#[test]
fn a_revision_change_during_the_insert_never_commits_a_stale_entry() {
    use std::sync::Arc;

    let app = Arc::new(seeded_app());
    let generation = app.preview_generation.load(std::sync::atomic::Ordering::Acquire);
    let revision = app.preview_snapshot.revision();
    let key = FrameKey::new(3, 64, 64);

    let inserter = {
        let app = Arc::clone(&app);
        std::thread::spawn(move || {
            app.live_cache_insert(
                key,
                RgbaFrame::new(64, 64, vec![9u8; 64 * 64 * 4]),
                30.0,
                generation,
                revision,
            )
        })
    };

    // The editor lands a content edit while the insert is in flight.
    app.note_preview_content_edit();
    let new_revision = app.preview_snapshot.revision();
    let outcome = inserter.join().expect("the insert thread must not panic");

    assert!(
        new_revision > revision,
        "the content edit must have advanced the project revision"
    );
    assert!(
        matches!(
            outcome,
            LiveCacheInsert::Inserted | LiveCacheInsert::Superseded { .. }
        ),
        "the insert must resolve to exactly one of the two defined outcomes"
    );
    let cache = app.frame_cache.lock();
    assert!(
        !cache.contains(key),
        "a pre-edit frame must never survive in the post-edit cache era \
         (the era check and the insert must be one atomic step)"
    );
}


#[test]
fn render_frame_png_serves_identical_pixels_with_and_without_snapshot() {
    // Phase A3: the scrub path reuses the render worker's cached
    // `FontStore` when a snapshot is published instead of rebuilding it.
    // The cached path must produce byte-identical output to the uncached
    // path, or "reuse the snapshot" would be a visual regression. The
    // seeded project needs no media providers (provider-less video clip)
    // and no fonts (no text clips), so this stays offline-safe.
    let app = seeded_app();
    let uncached = app
        .render_frame_png(500.0, 64, 36, None, None)
        .expect("uncached scrub render");
    assert!(uncached.png_base64.len() > 100);
    assert!(uncached.skipped_sources.is_empty());

    let project = app.store.lock().project.clone();
    let snapshot = preview_pipeline::build_snapshot(
        std::sync::Arc::new(project),
        &app.media,
        preview_pipeline::SNAPSHOT_BUDGET,
        None,
    )
    .expect("seeded project under the full budget must build");
    app.preview_snapshot.publish(snapshot);

    let cached = app
        .render_frame_png(500.0, 64, 36, None, None)
        .expect("snapshot-backed scrub render");
    assert_eq!(
        uncached.png_base64, cached.png_base64,
        "reusing the snapshot font store must not change rendered pixels"
    );
    assert_eq!(
        (uncached.width, uncached.height),
        (cached.width, cached.height)
    );
}


#[test]
fn render_generation_supersedes_older_requests() {
    // The one-shot scrub path and the live render worker share one
    // generation: any explicit transition or edit must obsolete renders
    // started before it, or a slow paused request overwrites newer live
    // frames (the reported "stuck first frame").
    let app = seeded_app();
    let revision = app.preview_snapshot.revision();
    assert!(
        app.render_output_is_current(0, revision),
        "a fresh render belongs to the current generation"
    );
    app.bump_preview_generation();
    assert!(
        !app.render_output_is_current(0, revision),
        "a transition must supersede the in-flight render"
    );
    let generation = app.preview_generation.load(Ordering::Acquire);
    assert!(app.render_output_is_current(generation, revision));
    app.invalidate_render_caches();
    assert!(
        !app.render_output_is_current(generation, revision),
        "a content edit must supersede the in-flight render"
    );
}


#[test]
fn edit_boundary_supersedes_renders_and_wakes_parked_workers() {
    // The dispatch hooks share `supersede_preview_for_edit`: a content
    // edit must obsolete in-flight renders on BOTH axes (generation and
    // snapshot revision) and notify parked workers. A bare snapshot
    // invalidate would leave the old generation live.
    let app = seeded_app();
    let generation = app.preview_generation.load(Ordering::Acquire);
    let revision = app.preview_snapshot.revision();
    assert!(app.render_output_is_current(generation, revision));
    let waker_generation = app.preview_waker.generation();
    app.supersede_preview_for_edit();
    assert!(
        !app.render_output_is_current(generation, revision),
        "a content edit must supersede the in-flight render"
    );
    assert!(
        app.preview_waker.generation() != waker_generation,
        "a content edit must notify parked preview workers"
    );
}


#[test]
fn soft_content_edit_preserves_in_flight_still_but_obsoletes_worker_output() {
    // High-frequency edits (effect-slider ticks) must NOT abort the
    // in-flight still: the still renders its immutable snapshot to
    // completion (generation-only currency) while the live worker still
    // re-renders on the next pass (revision currency). Assert both
    // predicates explicitly — a single combined check would hide a
    // regression on either axis.
    let app = seeded_app();
    let generation = app.preview_generation.load(Ordering::Acquire);
    let revision = app.preview_snapshot.revision();
    assert!(app.render_output_is_current(generation, revision));
    let waker_generation = app.preview_waker.generation();
    let cancel_before = app.preview_cancel_flag();
    app.note_preview_content_edit();
    assert!(
        app.render_generation_is_current(generation),
        "soft edit must not supersede the in-flight still on the generation axis"
    );
    assert!(
        !app.render_output_is_current(generation, revision),
        "soft edit must still obsolete worker output on the revision axis"
    );
    assert!(
        app.preview_waker.generation() != waker_generation,
        "soft edit must wake parked preview workers"
    );
    assert!(
        !cancel_before.load(Ordering::Acquire),
        "soft edit must not cancel the in-flight render's flag"
    );
    assert!(
        Arc::ptr_eq(&cancel_before, &app.preview_cancel_flag()),
        "soft edit must not install a new cancellation flag"
    );
}


#[test]
fn still_raster_scale_uses_contained_delivered_geometry() {
    // v13 Phase 2: contain (min), not cover (max), and no 0.4 floor.
    let s = still_raster_scale(StillQuality::Delivered, None, 725, 408, 3840, 2160);
    let (w, h) = raster_size(3840, 2160, s);
    assert!(w <= 725 && h <= 408, "raster must fit delivered on both axes");
    assert_eq!((w * h * 4) as u64, 1_183_200, "725x408 RGBA, not 33 MB");
    assert!(
        (w * h * 4) as u64 * 10 < (3840 * 2160 * 4) as u64,
        "the stale full-canvas still raster must be an order of magnitude larger"
    );

    // 720x1280 canvas delivered 252x449 -> 252x448 contain, not cover 252x449.
    let s = still_raster_scale(StillQuality::Delivered, None, 252, 449, 720, 1280);
    let (w, h) = raster_size(720, 1280, s);
    assert!(w <= 252 && h <= 449);
    assert_eq!(h, 448);

    // Wider delivered region 800x400 from 3840x2160 -> 711x400, NOT 800x450.
    let s = still_raster_scale(StillQuality::Delivered, None, 800, 400, 3840, 2160);
    let (w, h) = raster_size(3840, 2160, s);
    assert!(w <= 800 && h <= 400);
    assert_eq!((w, h), (711, 400));

    // Taller delivered region 400x800 -> 400x225.
    let s = still_raster_scale(StillQuality::Delivered, None, 400, 800, 3840, 2160);
    let (w, h) = raster_size(3840, 2160, s);
    assert!(w <= 400 && h <= 800);
    assert_eq!((w, h), (400, 225));

    // Landscape canvas in portrait panel and portrait canvas in landscape
    // panel must both stay within the delivered box.
    for (out_w, out_h, cw, ch) in [(300, 600, 1920, 1080), (600, 300, 1080, 1920)] {
        let s = still_raster_scale(StillQuality::Delivered, None, out_w, out_h, cw, ch);
        let (w, h) = raster_size(cw, ch, s);
        assert!(w <= out_w && h <= out_h, "contain must hold on both axes");
    }
}

#[test]
fn still_raster_gestures_are_capped_and_inspect_is_explicit() {
    // Gesture intermediates follow delivered geometry capped at Half and
    // never exceed it, even for a large monitor.
    let s = still_raster_scale(StillQuality::Delivered, Some("drag"), 640, 640, 720, 1280);
    assert_eq!(s, 0.5);
    // Contain = min(224/720, 400/1280) = 224/720 (~0.3111); the old cover
    // policy's 0.3125 would raster past the delivered height after scaling.
    let contained = 224.0 / 720.0;
    let s = still_raster_scale(StillQuality::Delivered, Some("attach"), 224, 400, 720, 1280);
    assert!((s - contained).abs() < 1e-12, "attach follows contained need");
    for reason in [Some("revision"), Some("seek"), Some("manual"), None] {
        let s = still_raster_scale(StillQuality::Delivered, reason, 224, 400, 720, 1280);
        assert!(
            (s - contained).abs() < 1e-12,
            "non-gesture reasons use the contained need"
        );
    }
    // Explicit InspectRaster is the ONLY path to a full-canvas raster, and it
    // is a compositor raster over the capped decode edge (upscaled, not
    // full-source fidelity).
    let s = still_raster_scale(StillQuality::InspectRaster, None, 725, 408, 3840, 2160);
    assert_eq!(s, 1.0);
    let (w, h) = raster_size(3840, 2160, s);
    assert_eq!((w, h), (3840, 2160));
}

#[test]
fn still_quality_ipc_boundary_does_not_overload_reason() {
    assert_eq!(StillQuality::from_ipc(None), StillQuality::Delivered);
    assert_eq!(StillQuality::from_ipc(Some("seek")), StillQuality::Delivered);
    assert_eq!(StillQuality::from_ipc(Some("drag")), StillQuality::Delivered);
    assert_eq!(
        StillQuality::from_ipc(Some("inspect")),
        StillQuality::InspectRaster
    );
    assert_eq!(
        StillQuality::from_ipc(Some("InspectRaster")),
        StillQuality::InspectRaster
    );
}


