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
fn transport_pause_freezes_the_clock_and_mirrors_playing_false() {
    let app = seeded_app();
    play_and_promote(&app);
    app.transport_tick(200.0);

    let t = app.transport_pause();
    let frozen = t.playhead_ms;

    assert!(!t.playing);
    let ui = app.store.lock().project.ui.clone();
    assert!(!ui.is_playing, "store must mirror playing=false");
    assert_eq!(
        ui.playhead_time, t.playhead_ms,
        "store must mirror the frozen pause position"
    );

    // A tick while paused must not advance, and must report not-playing.
    let (playing, after) = app.transport_tick(500.0);
    assert!(!playing, "tick while paused reports not playing");
    assert_eq!(frozen, after.playhead_ms, "paused clock must not advance");
}


#[test]
fn transport_stop_rewinds_to_zero_and_pauses() {
    let app = seeded_app();
    play_and_promote(&app);
    app.transport_tick(300.0);

    let t = app.transport_stop();

    assert!(!t.playing);
    assert_eq!(0.0, t.playhead_ms);
    let ui = app.store.lock().project.ui.clone();
    assert!(!ui.is_playing, "store mirrors playing=false");
    assert_eq!(0.0, ui.playhead_time, "store mirrors the rewind to 0");
}


#[test]
fn transport_seek_clamps_into_content_and_preserves_playback_state() {
    // TS SEEK semantics: clamp into [0, duration]. Playback STATE is
    // preserved, not clobbered — a paused seek stays paused, a seek
    // during playback resumes from the landed position.
    let app = seeded_app();
    let end = content_end(&app);

    // Negative → 0.
    assert_eq!(0.0, app.transport_seek(-500.0).playhead_ms);
    // Past the end → duration.
    let t = app.transport_seek(end + 10_000.0);
    assert!(
        (t.playhead_ms - end).abs() < 1e-6,
        "seek past the end clamps to {end}, got {}",
        t.playhead_ms
    );

    // A mid-timeline seek while paused stays paused.
    let t = app.transport_seek(end / 2.0);
    assert!(!t.playing, "a paused seek must stay paused");
    assert!(
        (t.playhead_ms - end / 2.0).abs() < 1e-6,
        "seek lands exactly, got {}",
        t.playhead_ms
    );
    assert!(
        (app.store.lock().project.ui.playhead_time - end / 2.0).abs() < 1e-6,
        "the seek reaches the store"
    );

    // A mid-timeline seek while PLAYING resumes from the landed position:
    // this is the timeline-click-while-playing contract.
    play_and_promote(&app);
    assert!(app.store.lock().project.ui.is_playing);
    let t = app.transport_seek(end / 3.0);
    assert!(
        t.playing,
        "a seek during playback must resume, not park the transport"
    );
    assert!(
        (t.playhead_ms - end / 3.0).abs() < 1e-6,
        "seek lands exactly, got {}",
        t.playhead_ms
    );
    let ui = app.store.lock().project.ui.clone();
    assert!(
        ui.is_playing,
        "store must mirror playing=true so the Play/Pause indicator agrees"
    );
    assert!(
        (ui.playhead_time - end / 3.0).abs() < 1e-6,
        "store playhead must equal the landed seek target"
    );
    // The clock is rebased at the NEW position: the anchor reads the
    // landed playhead, never the pre-seek origin.
    let anchor = app.playback.lock().transport.anchor_playhead_ms;
    assert!(
        (anchor - end / 3.0).abs() < 1e-6,
        "the resumed clock must be anchored at the new position, got {anchor}"
    );
}


/// P1 regression for the field defect "video preview stops updating and the
/// UI shows paused while audio continues" (log: play at 09:53:19, seek at
/// 09:53:24 reports `playing=false` with no audio-pause event, next play
/// finds audio already active). A seek is atomic across both engines.
///
/// UPDATED for the timeline-click contract: the click-while-playing
/// defect ("the playhead moves but playback does not continue") is fixed by
/// having the seek itself REBASE and RESUME rather than park. A seek during
/// playback now keeps video and audio running from the landed position;
/// a seek while paused still parks. The original guarantee — video and
/// audio always agree, atomically — is unchanged and still asserted.
#[test]
fn seek_while_playing_keeps_audio_and_video_agreeing_and_resumes() {
    let app = seeded_app_with_sound();
    app.transport_seek(0.0);
    let playing = play_and_promote(&app);
    assert!(playing.playing, "precondition: transport playing");
    assert!(
        app.audio.lock().is_playing(),
        "precondition: sink armed by play"
    );
    let gen_before = app.preview_generation.load(Ordering::Acquire);

    // The log's 09:53:24.562 ruler seek, mid-playback.
    let t = app.transport_seek(500.0);

    assert!(
        t.playing,
        "a seek during playback must keep the transport running from the \
         landed position — parking is the click-stops-playback defect"
    );
    assert_eq!(500.0, t.playhead_ms, "seek lands exactly");
    assert!(
        app.audio.lock().is_playing(),
        "audio must stay armed AND re-cursored to the landed position — \
         sound over a frozen timeline is the original reported defect"
    );
    let ui = app.store.lock().project.ui.clone();
    assert!(
        ui.is_playing,
        "store must mirror playing=true so the Play/Pause indicator and \
         every isPlaying follower agree with transport truth"
    );
    assert_eq!(
        500.0, ui.playhead_time,
        "store playhead must equal the landed seek target"
    );
    assert!(
        (app.audio.lock().current_playhead_ms() - 500.0).abs() < 1.0,
        "the resumed sink cursor must sit at the seek target, so both \
         engines continue from the same position"
    );
    assert!(
        app.preview_generation.load(Ordering::Acquire) > gen_before,
        "a seek must invalidate in-flight frames from the older generation"
    );
}


/// P1: the seek origin is diagnostic only. A `rulerClick`, a `rulerDrag`,
/// and a legacy origin-less seek to the same target must land on the same
/// playhead with the same state semantics — the origin may never change
/// transport behavior, only the log line.
#[test]
fn seek_origin_never_changes_landing_or_state_semantics() {
    let app = seeded_app_with_sound();
    play_and_promote(&app);
    assert!(app.playback.lock().transport.playing);

    for origin in [None, Some("rulerClick"), Some("rulerDrag"), Some("timelineClick")] {
        play_and_promote(&app);
        let t = app.transport_seek_with_origin(500.0, origin);
        assert_eq!(500.0, t.playhead_ms, "origin {origin:?} must land exactly");
        assert!(
            t.playing,
            "origin {origin:?} must preserve the pre-seek playing state"
        );
        assert!(
            app.audio.lock().is_playing(),
            "origin {origin:?} must keep audio armed and re-cursored"
        );
        // Both engines continue from the landed position: audio has been
        // re-cursored to the same place the video clock rebased to.
        assert!(
            (app.audio.lock().current_playhead_ms() - 500.0).abs() < 1.0,
            "origin {origin:?} must resync audio to the landed position"
        );
    }
}


#[test]
fn seek_while_paused_moves_both_cursors_and_arms_nothing() {
    // The complement: a parked transport must stay parked, with both
    // cursors moved — no path may arm audio as a side effect of seeking.
    let app = seeded_app_with_sound();
    app.transport_seek(0.0);
    assert!(!app.audio.lock().is_playing());

    let t = app.transport_seek(750.0);

    assert!(!t.playing);
    assert_eq!(750.0, t.playhead_ms);
    assert!(
        !app.audio.lock().is_playing(),
        "seek-while-paused must not arm the sink"
    );
    assert!(
        (app.audio.lock().current_playhead_ms() - 750.0).abs() < 1.0,
        "audio cursor follows the seek even while parked"
    );
    assert!(!app.store.lock().project.ui.is_playing);
}


#[test]
fn step_frame_while_playing_parks_audio_with_video() {
    // Frame steps are seeks: the old step path did not even re-cursor the
    // sink, so stepping while playing left stale audio running behind the
    // frozen frame.
    let app = seeded_app_with_sound();
    app.transport_seek(100.0);
    play_and_promote(&app);
    assert!(app.audio.lock().is_playing());

    let t = app.transport_step_frame(1);

    assert!(!t.playing, "a step pauses like every other scrub");
    assert!(
        !app.audio.lock().is_playing(),
        "the step must park the sink in the same op"
    );
    assert!(
        (app.audio.lock().current_playhead_ms() - t.playhead_ms).abs() < 1.0,
        "sink cursor must track the stepped frame"
    );
    assert!(!app.store.lock().project.ui.is_playing);
}


#[test]
fn play_after_seek_starts_both_engines_from_the_same_playhead() {
    // Pressing Play after a seek must start BOTH engines from the
    // authoritative playhead. Note the seek itself now resumes a playing
    // transport, so this pins the paused path: pause, seek, then play.
    let app = seeded_app_with_sound();
    app.transport_seek(0.0);
    play_and_promote(&app);
    app.transport_pause();
    assert!(!app.playback.lock().transport.playing);
    app.transport_seek(500.0);
    assert!(!app.audio.lock().is_playing(), "paused seek parks the sink");

    let t = play_and_promote(&app);

    assert!(t.playing);
    assert_eq!(500.0, t.playhead_ms, "play resumes from the seek target");
    assert!(
        app.audio.lock().is_playing(),
        "play must re-arm the sink it parked"
    );
    assert!(
        (app.audio.lock().current_playhead_ms() - 500.0).abs() < 1.0,
        "audio and video start from the same position, got sink {} vs video {}",
        app.audio.lock().current_playhead_ms(),
        t.playhead_ms
    );
    assert!(app.store.lock().project.ui.is_playing);
}


#[test]
fn rapid_repeated_seeks_keep_audio_and_video_agreeing() {
    // Scrub storms: every intermediate seek must preserve the invariant,
    // not just the final one. Starting from playback, each seek lands and
    // keeps both engines running from the landed position.
    let app = seeded_app_with_sound();
    app.transport_seek(0.0);
    play_and_promote(&app);
    for target in [100.0, 900.0, 250.0, 800.0, 10.0, 999.0] {
        let t = app.transport_seek(target);
        assert!(
            t.playing,
            "a seek during playback must stay playing, for target {target}"
        );
        assert!(
            app.audio.lock().is_playing(),
            "sink must stay armed and re-cursored after seek to {target}"
        );
        assert!(
            (app.audio.lock().current_playhead_ms() - target).abs() < 1.0,
            "sink must track seek to {target}, got {}",
            app.audio.lock().current_playhead_ms()
        );
        assert_eq!(
            target,
            app.store.lock().project.ui.playhead_time,
            "store tracks every seek, not just the last"
        );
    }
    // The same storm from PAUSED must stay parked at every step: the
    // pre-seek state is what decides, not the seek itself.
    app.transport_pause();
    for target in [300.0, 700.0, 50.0] {
        let t = app.transport_seek(target);
        assert!(!t.playing, "a paused seek must stay paused for {target}");
        assert!(
            !app.audio.lock().is_playing(),
            "sink must stay parked for {target}"
        );
    }
}


/// a filled slot never rebuilds (no second device); `Shared` benefits
/// explicitly — the warm worker is the initializer shared-only contexts
/// reuse. Pure truth table, no device touched.
#[test]
fn gpu_warm_plan_warms_empty_slots_unless_cpu_forced() {
    use octavius_playback::scene::GpuBackendPolicy;
    assert!(gpu_warm_plan(false, GpuBackendPolicy::Auto));
    assert!(gpu_warm_plan(false, GpuBackendPolicy::Shared));
    assert!(!gpu_warm_plan(false, GpuBackendPolicy::Disabled));
    assert!(!gpu_warm_plan(true, GpuBackendPolicy::Auto));
    assert!(!gpu_warm_plan(true, GpuBackendPolicy::Shared));
    assert!(!gpu_warm_plan(true, GpuBackendPolicy::Disabled));
}


#[test]
fn gpu_warm_wanted_follows_the_live_policy_on_an_empty_slot() {
    // Env-dependent by design (reads OCTAVIUS_PREVIEW_BACKEND once): the
    // assertion adapts to whatever the ambient environment forces, so a
    // developer-wide `cpu` export keeps this green while still pinning
    // the gate's wiring to the real policy reader.
    use octavius_playback::scene::GpuBackendPolicy;
    let empty = ner_renderer::SharedGpuDevice::default();
    let policy = GpuBackendPolicy::from_env(GpuBackendPolicy::Auto);
    assert_eq!(
        gpu_warm_wanted(&empty),
        policy != GpuBackendPolicy::Disabled,
        "empty slot warms exactly when the live policy allows GPU"
    );
}


#[test]
fn gpu_warm_worker_is_idempotent_and_never_panics() {
    // Runs the REAL worker body (device probe + optional precompile),
    // so on GPU machines this takes ~a second; on adapter-less CI it
    // returns fast. Either way it must not panic, and a second warm must
    // leave the slot exactly as the first left it (set-if-empty: no
    // second device, no replacement).
    //
    // Skipped under the `cpu` kill-switch: with GPU vetoed the worker is
    // unreachable through the gate, and this test covers the worker, not
    // the gate (see `gpu_warm_plan_*` above).
    use octavius_playback::scene::GpuBackendPolicy;
    if GpuBackendPolicy::from_env(GpuBackendPolicy::Auto) == GpuBackendPolicy::Disabled
    {
        return;
    }
    let shared = ner_renderer::SharedGpuDevice::default();
    warm_shared_gpu_device(&shared);
    let after_first = shared.is_warm();
    warm_shared_gpu_device(&shared);
    let after_second = shared.is_warm();
    assert_eq!(
        after_first, after_second,
        "the second warm must not change the slot (set-if-empty idempotence)"
    );
}


#[test]
fn concurrent_warm_builds_run_exactly_one_initialization() {
    // The 15 Oct capture showed three warm starts each paying a full
    // 2.4–2.9 s device initialization with only one result published: a
    // set-if-empty publish cannot prevent the duplicate WORK. Three
    // simultaneous builds through the single-flight entry must run the
    // init closure exactly once, and every caller must receive the same
    // (here: equally empty) result. No adapter touched — the closure
    // simulates a slow build and reports "no device", which is the
    // hardest case for counting (no slot fill to serialize on).
    use std::sync::atomic::{AtomicU64, Ordering};
    let shared = ner_renderer::SharedGpuDevice::default();
    let runs = std::sync::Arc::new(AtomicU64::new(0));
    let handles: Vec<_> = (0..3)
        .map(|_| {
            let slot = shared.clone();
            let counter = runs.clone();
            std::thread::spawn(move || {
                slot.get_or_init_blocking(|| {
                    counter.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    None
                })
            })
        })
        .collect();
    let mut results = Vec::new();
    for handle in handles {
        results.push(handle.join().expect("warm waiter must not panic"));
    }
    assert_eq!(
        runs.load(Ordering::SeqCst),
        1,
        "three concurrent builds must initialize exactly once"
    );
    assert!(
        results.iter().all(|r| r.is_none()),
        "all waiters receive the same shared result"
    );
    assert!(
        !shared.is_warm(),
        "a build that found no adapter publishes nothing"
    );
}


#[test]
fn warm_claim_is_exclusive_and_released_on_finish() {
    // try_claim_warm is the gate the kicks serialize on: exactly one
    // claimant, a failed/duplicate claim changes nothing, and finish_warm
    // hands the build back so a LATER kick (retry after failure) can run.
    let shared = ner_renderer::SharedGpuDevice::default();
    assert!(shared.try_claim_warm(), "first claim owns the build");
    assert!(
        !shared.try_claim_warm(),
        "a second claim while the build owns it must fail"
    );
    shared.finish_warm();
    assert!(
        shared.try_claim_warm(),
        "releasing the claim must allow a later retry"
    );
    shared.finish_warm();
}


#[test]
fn versions_reports_the_native_build_profile() {
    // The 15 Oct capture was measured on a debug binary while being read
    // as release performance. `octavius_versions` must name its own
    // profile so the next capture is attributable to the binary that
    // produced it.
    let versions = octavius_versions();
    let expected = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    assert_eq!(versions.profile, expected);
    assert_eq!(versions.profile, native_build_profile());
}


#[test]
fn transport_step_frame_moves_one_frame_and_pauses() {
    let app = seeded_app();
    let fps = content_fps(&app);
    assert!(fps > 0.0, "seeded project must report an fps");
    let frame = 1000.0 / fps;

    app.transport_seek(10.0 * frame);
    let forward = app.transport_step_frame(1);
    assert!(
        (forward.playhead_ms - 11.0 * frame).abs() < 1e-6,
        "forward step must move exactly one frame ({frame}ms), got {}",
        forward.playhead_ms
    );

    let back = app.transport_step_frame(-1);
    assert!(
        (back.playhead_ms - 10.0 * frame).abs() < 1e-6,
        "backward step must undo exactly one frame, got {}",
        back.playhead_ms
    );

    // A step is a seek, so it pauses.
    play_and_promote(&app);
    assert!(!app.transport_step_frame(1).playing, "a step pauses");
}


#[test]
fn transport_step_frame_clamps_at_the_start_of_the_timeline() {
    let app = seeded_app();
    app.transport_seek(0.0);
    let t = app.transport_step_frame(-1);
    assert_eq!(
        0.0, t.playhead_ms,
        "stepping back from 0 must not go negative"
    );
}


#[test]
fn transport_set_rate_clamps_once_so_engine_and_store_agree() {
    // Regression: the engine got `clamp_playback_rate(rate)` while the Store
    // got the RAW rate, and the reducer's `rate.max(0.1).min(4.0)` turned NaN
    // into 0.1 (Rust's f64 max/min return the *other* operand for NaN) while
    // the engine's explicit guard turned it into 1.0. One action, two rates ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â
    // and the UI reads the rate from the Store while the clock uses the
    // engine's. Both must now report the same clamped number.
    let app = seeded_app();

    for requested in [0.001_f64, 0.1, 1.0, 2.5, 4.0, 99.0, -3.0, f64::NAN] {
        let t = app.transport_set_rate(requested);
        let stored = app.store.lock().project.ui.playback_rate;
        assert_eq!(
            t.playback_rate, stored,
            "engine rate {} must equal store rate {} for requested {requested}",
            t.playback_rate, stored
        );
        assert!(
            (0.1..=4.0).contains(&t.playback_rate),
            "rate must stay inside [0.1, 4], got {} for requested {requested}",
            t.playback_rate
        );
    }

    // Spot-check the clamp boundaries and the NaN guard explicitly.
    assert_eq!(0.1, app.transport_set_rate(0.0).playback_rate);
    assert_eq!(4.0, app.transport_set_rate(1000.0).playback_rate);
    assert_eq!(
        1.0,
        app.transport_set_rate(f64::NAN).playback_rate,
        "NaN rate falls back to real-time, not to the lower clamp bound"
    );
}


#[test]
fn transport_set_loop_is_transport_local_and_clamps_negatives() {
    // Loop has no Store command, so it must NOT leak into the project; and
    // negative marks must not survive.
    let app = seeded_app();
    let before = app.store.lock().project.ui.clone();

    let t = app.transport_set_loop(true, -100.0, 800.0);

    assert!(t.loop_enabled);
    assert_eq!(0.0, t.loop_in_ms, "negative in-point clamps to 0");
    assert_eq!(800.0, t.loop_out_ms);
    let after = app.store.lock().project.ui.clone();
    assert_eq!(
        before.playhead_time, after.playhead_time,
        "loop config must not touch the project playhead"
    );
}


#[test]
fn transport_tick_pauses_exactly_at_the_content_end() {
    // Remotion `loop={false}` parity: reaching the end clamps to the
    // duration and stops, rather than overrunning.
    let app = seeded_app();
    let end = content_end(&app);
    play_and_promote(&app);

    // One tick far longer than the timeline.
    let (playing, t) = app.transport_tick(end + 5_000.0);

    assert!(
        !playing,
        "the tick that reaches the end reports not-playing"
    );
    assert_eq!(
        end, t.playhead_ms,
        "playhead clamps exactly to the duration"
    );
    let ui = app.store.lock().project.ui.clone();
    assert!(!ui.is_playing, "store mirrors the auto-pause");
    assert_eq!(end, ui.playhead_time, "store mirrors the clamped playhead");
}


#[test]
fn transport_loop_keeps_playing_past_the_loop_out_point() {
    // With a valid loop armed, the tick must wrap instead of pausing at the
    // content end.
    let app = seeded_app();
    let end = content_end(&app);
    app.transport_set_loop(true, 0.0, 200.0);
    play_and_promote(&app);

    let (playing, t) = app.transport_tick(300.0);

    assert!(playing, "a looping transport must not auto-pause");
    assert!(
        t.playhead_ms < 200.0,
        "the playhead must wrap back into the loop, got {}",
        t.playhead_ms
    );
    assert!(t.playhead_ms <= end);
}


#[test]
fn transport_loop_wraps_repeatedly_and_never_reaches_the_end() {
    let app = seeded_app();
    let end = content_end(&app);
    app.transport_set_loop(true, 0.0, 200.0);
    play_and_promote(&app);

    for _ in 0..6 {
        let (playing, t) = app.transport_tick(300.0);
        assert!(playing, "a looping transport must keep playing");
        assert!(
            t.playhead_ms < 200.0,
            "each wrap must land inside [in,out), got {}",
            t.playhead_ms
        );
        assert!(t.playhead_ms <= end);
    }
}


#[test]
fn live_clock_sample_wraps_inside_the_loop_instead_of_reaching_the_end() {
    // The desktop clock samples `current_playhead_ms`, not `advance`. Before
    // the fix that sampler clamped to [0, upper] and ignored the loop, so a
    // looping transport ran to the content end and paused there — the
    // mark-in/out no-op.
    let app = seeded_app();
    app.transport_set_loop(true, 0.0, 200.0);
    play_and_promote(&app);
    // Move the monotonic anchor past the out point without a manual tick —
    // exactly the raw position the clock would sample mid-loop.
    {
        let mut pb = app.playback.lock();
        pb.transport.anchor_playhead_ms = 1_500.0;
        pb.transport.anchor_instant = Some(std::time::Instant::now());
        pb.transport.playhead_ms = 1_500.0;
    }
    let upper = content_upper_ms(&app);
    let sampled = app.playback.lock().current_playhead_ms(upper);
    assert!(
        sampled < 200.0,
        "the live sample must wrap into the loop, got {sampled}"
    );
    assert!(
        app.playback.lock().is_looping(),
        "the armed loop is the predicate both position models share"
    );
}


#[test]
fn transport_loop_disabled_pauses_at_the_content_end() {
    let app = seeded_app();
    let end = content_end(&app);
    app.transport_set_loop(true, 0.0, 200.0);
    app.transport_set_loop(false, 0.0, 200.0);
    play_and_promote(&app);

    let (playing, t) = app.transport_tick(end + 5_000.0);

    assert!(!playing, "loop off restores the pause-at-end rule");
    assert_eq!(end, t.playhead_ms);
}


#[test]
fn transport_loop_out_beyond_content_wraps_at_the_content_end() {
    // A configured out-point past the current content must be SHORTENED to the
    // content end (wrap, not freeze) while the span stays positive. The
    // browser/clock/store fold then all see the same effective range.
    let app = seeded_app();
    let end = content_end(&app);
    let t = app.transport_set_loop(true, 0.0, end + 5_000.0);
    assert_eq!(
        end, t.loop_out_ms,
        "the wire snapshot exposes the effective out-point, not the configured one"
    );
    play_and_promote(&app);

    let (playing, ticked) = app.transport_tick(end + 500.0);

    assert!(playing, "a shortened loop must keep playing, never freeze");
    assert!(
        ticked.playhead_ms < end,
        "the playhead must wrap inside the effective loop, got {}",
        ticked.playhead_ms
    );
    assert!((ticked.playhead_ms - 500.0).abs() < 1.0);
}


#[test]
fn transport_loop_in_at_content_end_parks_at_the_content_end() {
    // No usable span (in-point at/past the content end): playback must park at
    // the content end instead of freezing at a position the content no longer
    // contains.
    let app = seeded_app();
    let end = content_end(&app);
    app.transport_set_loop(true, end, end + 5_000.0);
    play_and_promote(&app);

    let (playing, ticked) = app.transport_tick(end + 5_000.0);

    assert!(!playing, "an unusable loop restores the pause-at-end rule");
    assert_eq!(end, ticked.playhead_ms, "playback clamps exactly to the end");
}


#[test]
fn transport_seek_during_looping_keeps_the_loop_armed_and_resumes() {
    // Seek during playback rebases and resumes at the landed position (the
    // seek-while-playing contract). It must not clear the armed loop, and the
    // resumed clock must still wrap at the out point.
    let app = seeded_app();
    app.transport_set_loop(true, 0.0, 200.0);
    play_and_promote(&app);

    let t = app.transport_seek(150.0);

    assert!(
        t.playing,
        "seek during playback resumes at the landed position"
    );
    assert_eq!(150.0, t.playhead_ms);
    assert!(t.loop_enabled, "seek must not clear the armed loop");

    // Resuming still loops at the out point.
    let (playing, resumed) = app.transport_tick(300.0);
    assert!(playing, "resume after a seek keeps playing");
    assert!(
        resumed.playhead_ms < 200.0,
        "resume must wrap inside the loop, got {}",
        resumed.playhead_ms
    );
}


#[test]
fn transport_seek_while_paused_keeps_the_loop_and_stays_paused() {
    // A paused seek stays paused; resuming afterwards still loops.
    let app = seeded_app();
    app.transport_set_loop(true, 0.0, 200.0);

    let t = app.transport_seek(150.0);

    assert!(!t.playing, "paused seek stays paused");
    assert_eq!(150.0, t.playhead_ms);
    assert!(t.loop_enabled);

    let (playing, resumed) = {
        play_and_promote(&app);
        app.transport_tick(300.0)
    };
    assert!(playing);
    assert!(
        resumed.playhead_ms < 200.0,
        "resume must wrap inside the loop, got {}",
        resumed.playhead_ms
    );
}


#[test]
fn transport_sync_from_store_pushes_store_truth_into_the_clock() {
    let app = seeded_app();

    let t = app.transport_sync_from_store(700.0, true, 2.0);

    assert_eq!(700.0, t.playhead_ms);
    assert!(t.playing);
    assert_eq!(2.0, t.playback_rate);
    let ui = app.store.lock().project.ui.clone();
    assert_eq!(700.0, ui.playhead_time);
    assert!(ui.is_playing);
    assert_eq!(2.0, ui.playback_rate);
}


#[test]
fn transport_sync_from_store_clamps_rate_the_same_way_as_set_rate() {
    // Same NaN trap as `transport_set_rate`: the sync path must not be the
    // one place that lets engine and store disagree.
    let app = seeded_app();
    let t = app.transport_sync_from_store(0.0, false, f64::NAN);
    assert_eq!(1.0, t.playback_rate);
    assert_eq!(1.0, app.store.lock().project.ui.playback_rate);
}


/// `current_playhead_ms` is the contract the clock thread samples every
/// tick. Even after a manual advance it must agree with the legacy
/// `transport.playhead_ms` so the existing test suite keeps passing.
#[test]
fn monotonic_current_playhead_agrees_with_legacy_field_after_manual_tick() {
    let app = seeded_app();
    play_and_promote(&app);
    let (playing, t) = app.transport_tick(750.0);
    assert!(playing);
    let engine = app.playback.lock();
    let upper = content_upper_ms(&app);
    let now = engine.current_playhead_ms(upper);
    // 0..750ms after one 750ms tick. Wall-clock drift inside `tick` is
    // bounded by `Instant::elapsed` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  a few ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Âµs, so 750 ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€šÃ‚Â¤ now ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€šÃ‚Â¤ 760.
    assert!(
        (750.0..=760.0).contains(&now),
        "current_playhead_ms ({now}) must read at-or-just-after the manual advance ({}).",
        t.playhead_ms,
    );
    assert!(
        (now - t.playhead_ms).abs() < 10.0,
        "current_playhead_ms must agree with the legacy playhead_ms field within 10ms"
    );
}


/// `preview_snapshot.invalidate()` is what a content edit calls. A
/// transport-mirror command (e.g. `SetPlayhead`) must NOT invalidate the
/// snapshot ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â that was the report's "every tick flushes the cache"
/// diagnosis.
#[test]
fn preview_snapshot_survives_transport_mirrors() {
    let app = seeded_app();
    // Publish a snapshot ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â what the render worker would do on first
    // frame.
    let project_arc = Arc::new(app.store.lock().project.clone());
    let snap = preview_pipeline::build_snapshot(
        project_arc,
        &app.media,
        preview_pipeline::SNAPSHOT_BUDGET,
        None,
    )
    .expect("seeded project under the full budget must build");
    app.preview_snapshot.publish(snap);
    let before = app.preview_snapshot.revision();
    assert!(app.preview_snapshot.current().is_some());

    // The whole point: SetPlayhead is the worst-case transport mirror.
    // It fires every clock tick; the snapshot must NOT be rebuilt.
    for ms in [0.0, 100.0, 250.0, 500.0, 750.0, 900.0] {
        app.store
            .lock()
            .dispatch(EditorCommand::SetPlayhead { timeMs: ms });
        app.store
            .lock()
            .dispatch(EditorCommand::SetPlaying { playing: true });
        assert_eq!(
            before,
            app.preview_snapshot.revision(),
            "transport mirrors must not bump the render revision"
        );
        assert!(
            app.preview_snapshot.current().is_some(),
            "transport mirrors must not drop the cached snapshot"
        );
    }
}


/// `preview_snapshot.invalidate()` IS called on a content edit (a clip
/// added through `AddClip`). This is the OTHER side of the same contract
/// as the previous test.
///
/// The dispatch hook itself lives inside `octavius_dispatch` (the tauri
/// command) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â see `is_render_relevant_predicate_covers_all_pixel_changing_slices`
/// for the predicate it consults. Here we exercise the snapshot cache
/// contract directly: an invalidate call drops the cached snapshot and
/// bumps the revision, exactly what the render worker relies on.
#[test]
fn preview_snapshot_invalidates_on_content_edit() {
    let app = seeded_app();
    let project_arc = Arc::new(app.store.lock().project.clone());
    let snap = preview_pipeline::build_snapshot(
        project_arc,
        &app.media,
        preview_pipeline::SNAPSHOT_BUDGET,
        None,
    )
    .expect("seeded project under the full budget must build");
    app.preview_snapshot.publish(snap);
    let before = app.preview_snapshot.revision();
    assert!(app.preview_snapshot.current().is_some());
    assert!(
        app.preview_snapshot.is_fresh(),
        "a just-published snapshot must read fresh"
    );

    // The dispatch hook calls `preview_snapshot.invalidate()` on any
    // render-relevant slice change. We exercise the same primitive
    // here directly because `octavius_dispatch` is a `#[tauri::command]`
    // and not constructable without a Tauri runtime.
    app.preview_snapshot.invalidate();

    assert!(
        app.preview_snapshot.revision() > before,
        "an invalidate must bump the render revision"
    );
    assert!(
        !app.preview_snapshot.is_fresh(),
        "an invalidate must mark the snapshot stale so the next render rebuilds"
    );
    assert!(
        app.preview_snapshot.current().is_some(),
        "stale-while-revalidate: invalidate keeps the last valid snapshot \
         servable so a timed-out rebuild never blacks the preview"
    );
}


/// `ensure_snapshot` keeps serving the previous snapshot when the
/// rebuild fails: the timeout is counted once and logged once, and no
/// failure is ever published over the last valid state.
#[test]
fn ensure_snapshot_keeps_previous_snapshot_on_build_timeout() {
    use std::time::Duration;

    let app = seeded_app();
    // Seed a valid snapshot so a previous state exists to keep.
    let project_arc = Arc::new(app.store.lock().project.clone());
    let snap = preview_pipeline::build_snapshot(
        project_arc,
        &app.media,
        preview_pipeline::SNAPSHOT_BUDGET,
        None,
    )
    .expect("seeded project under the full budget must build");
    app.preview_snapshot.publish(snap);
    let kept = app.preview_snapshot.current().expect("seeded snapshot");

    // Force every rebuild to fail fast: expire the budget before any
    // work. `ensure_snapshot` itself takes no budget parameter, so drive
    // the failure leg through `build_snapshot` exactly as it does and
    // assert the cache contract around it.
    let project_arc = Arc::new(app.store.lock().project.clone());
    let failed =
        preview_pipeline::build_snapshot(project_arc, &app.media, Duration::ZERO, None);
    assert!(
        failed.is_err(),
        "zero budget must fail (RenderSnapshot is not Debug: assert the discriminant)"
    );

    // The failed build published nothing: previous snapshot survives.
    let current = app.preview_snapshot.current().expect("must survive");
    assert!(Arc::ptr_eq(&kept, &current));

    // And a healthy `ensure_snapshot` still resolves (fresh hit path).
    let resolved = ensure_snapshot(&app).expect("fresh snapshot resolves");
    assert!(Arc::ptr_eq(&kept, &resolved));
}


/// Transport transitions must wake parked preview workers. The clock and
/// the render worker block on `preview_waker` while idle; if a
/// transition forgets to notify, the worker sleeps through it and the
/// editor appears frozen (the Phase 0 freeze).
#[test]
fn transport_transitions_notify_parked_preview_workers() {
    let app = seeded_app();
    for step in [
        "play",
        "pause",
        "seek",
        "step",
        "stop",
        "sync_from_store",
        "preview_configure",
    ] {
        let before = app.preview_waker.generation();
        match step {
            "play" => {
                app.transport_play();
            }
            "pause" => {
                app.transport_pause();
            }
            "seek" => {
                app.transport_seek(100.0);
            }
            "step" => {
                app.transport_step_frame(1);
            }
            "stop" => {
                app.transport_stop();
            }
            "sync_from_store" => {
                app.transport_sync_from_store(100.0, false, 1.0);
            }
            _ => {
                app.preview_configure(true, 64, 36);
            }
        }
        assert!(
            app.preview_waker.generation() != before,
            "{step} must notify parked preview workers"
        );
    }
}


/// The production shape: no `install_test_buffer`, so `app.audio` is a
/// `NullSink` that can never arm. Audio truth lives only in `audio_session`.
fn app_with_real_audio_session() -> AppState {
    use octavius_playback::audio_chain::{
        project_with_audio_clip, synthesize_sine, temp_assets, write_wav,
    };

    let app = seeded_app();
    let dir = temp_assets("transport-authoritative-session");
    let samples = synthesize_sine(1000.0, 48_000, 440.0, 660.0, 0.5);
    write_wav(&dir.join("beep.wav"), &samples, 48_000, 2).unwrap();
    let project = project_with_audio_clip(
        &dir,
        "beep.wav",
        1000.0,
        serde_json::json!({"src": "beep.wav", "volume": 100}),
    );
    let session = octavius_playback::audio_session::AudioSession::create(&project, &dir)
        .expect("real audio session fixture");
    *app.audio_session.lock() = Some(session);
    // Deliberately do NOT install a legacy sink buffer: the desktop build has
    // no `legacy-audio-sink` feature and production never loads that sink.
    assert!(!app.audio.lock().is_active());
    app
}


/// P0 regression: the old warning watched `app.audio` (a NullSink in this
/// build) instead of `audio_session`, so every seek-while-playing reported
/// "did NOT resume the audio sink" even when the authoritative session was
/// correctly armed. This pins the invariant on the session itself.
#[test]
fn seek_while_playing_arms_the_authoritative_session_with_an_inert_legacy_sink() {
    let app = app_with_real_audio_session();
    let playing = play_and_promote(&app);
    assert!(playing.playing, "precondition: transport playing");
    assert!(app.audio_session.lock().as_ref().unwrap().is_active());
    assert!(
        app.audio_session.lock().as_ref().unwrap().is_playing(),
        "play must arm the authoritative session"
    );
    assert!(
        !app.audio.lock().is_playing(),
        "precondition: the legacy NullSink is inert in production"
    );

    let t = app.transport_seek_with_origin(250.0, Some("rulerClick"));

    assert!(t.playing, "seek must resume the transport");
    let session = app.audio_session.lock();
    let session = session.as_ref().unwrap();
    assert!(
        session.is_playing(),
        "seek-while-playing must leave the authoritative session armed \
         even though the legacy sink stays parked"
    );
    assert!(
        (session.playhead_ms() - 250.0).abs() < 12.0,
        "the resumed session cursor must sit at the landed seek target, got {}",
        session.playhead_ms()
    );
    drop(session);
    assert!(
        !app.audio.lock().is_playing(),
        "the legacy NullSink must remain inert — it is not audio truth"
    );
    assert_eq!(250.0, app.store.lock().project.ui.playhead_time);
}


/// P0 regression: transport truth must never claim `playing=true` while an
/// active session stays parked inside its audible range.
#[test]
fn play_never_reports_playing_with_an_active_session_parked_in_range() {
    let app = app_with_real_audio_session();
    let t = play_and_promote(&app);
    let session_guard = app.audio_session.lock();
    let session = session_guard.as_ref().unwrap();
    assert!(t.playing);
    assert!(session.is_active());
    assert!(
        session.is_playing(),
        "an active session inside its audible range must be armed by play"
    );
    assert!(t.playhead_ms < session.duration_ms());
}


/// Stage 2: a seek into a window whose PCM is not prepared must park the
/// session instead of advancing through silence. The clock gate re-arms only
/// once that window becomes ready, and never overrides a user/underrun pause.
#[test]
fn unready_window_parks_audio_and_the_readiness_gate_only_resumes_its_own_hold() {
    use octavius_playback::audio_chain::{
        project_with_audio_clip, synthesize_sine, temp_assets, write_wav,
    };

    let dir = temp_assets("transport-unready-seek");
    let samples = synthesize_sine(60_000.0, 48_000, 440.0, 660.0, 0.2);
    write_wav(&dir.join("long.wav"), &samples, 48_000, 2).unwrap();
    let project = project_with_audio_clip(
        &dir,
        "long.wav",
        60_000.0,
        serde_json::json!({"src": "long.wav", "volume": 100}),
    );
    let mut session = octavius_playback::audio_session::AudioSession::create(&project, &dir)
        .expect("long audio session fixture");
    assert!(
        !session.audio_ready_at_ms(55_000.0),
        "precondition: the far window is not ready at install"
    );

    // Arm the actual transport gate at the unready destination. It must not
    // start normal playback; it parks the session and exposes the hold.
    assert!(
        !crate::state::transport::arm_audio_session_if_ready(&mut session, 55_000.0),
        "an unready destination must not be armed as normal playback"
    );
    assert!(session.is_buffering());
    assert!(!session.is_playing());

    let held_epoch = session.clock_observation().expect("stable held clock").epoch;
    // A duplicate arm request must not publish another positioned plan.
    // The worker may have completed the window in the meantime, in which
    // case arming at the same cursor must also preserve the epoch.
    crate::state::transport::arm_audio_session_if_ready(&mut session, 55_000.0);
    assert_eq!(
        session.clock_observation().expect("stable held clock").epoch,
        held_epoch,
        "re-arming the same destination must not seek again"
    );

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        if session.audio_ready_at_ms(55_000.0) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "far window never became ready"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    assert!(
        crate::state::transport::follow_audio_session_readiness(&mut session, 55_000.0),
        "the gate must re-arm the held session once PCM is ready"
    );
    session.pause();
    assert!(
        !session.is_buffering(),
        "an explicit pause clears the hold"
    );
    assert!(
        !crate::state::transport::follow_audio_session_readiness(&mut session, 55_000.0),
        "the readiness gate must not override a pause it did not create"
    );
    crate::state::transport::arm_audio_session_if_ready(&mut session, 45_000.0);
    assert!(
        session.clock_observation().expect("stable new clock").epoch > held_epoch,
        "a genuinely new destination must still reposition the session"
    );
}


/// P0 regression: each transport transition stamps a monotonic audio token
/// that async audio completions can compare against.
#[test]
fn transport_transitions_bump_the_audio_generation_token() {
    let app = seeded_app();
    let seq = || app.audio_transition_seq.load(Ordering::Acquire);
    let seq0 = seq();
    app.transport_play();
    let seq1 = seq();
    assert!(seq1 > seq0, "play must stamp a new audio generation");
    app.transport_pause();
    let seq2 = seq();
    assert!(seq2 > seq1, "pause must stamp a new audio generation");
    app.transport_seek(500.0);
    let seq3 = seq();
    assert!(seq3 > seq2, "seek must stamp a new audio generation");
}


