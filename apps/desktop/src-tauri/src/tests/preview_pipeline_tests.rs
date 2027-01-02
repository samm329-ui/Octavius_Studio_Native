use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::preview_loop::*;
use crate::preview_pipeline::*;
use crate::*;
use octavius_playback::scene::*;

use super::helpers::*;

/// `is_render_relevant` is the predicate the dispatch hook uses. Pin it
/// so a slice name change in the engine doesn't silently break
/// invalidation.
#[test]
fn render_relevant_predicate_covers_all_pixel_changing_slices() {
    // Render-relevant slices: a change here can affect rendered pixels.
    for s in [
        "clips",
        "tracks",
        "sequences",
        "transitions",
        "effects",
        "keyframesByClip",
        "fonts",
        "mediaAssets",
        "background",
        "globalGrading",
        "project",
    ] {
        assert!(
            is_render_relevant(&[s.to_string()]),
            "{s} must invalidate the render snapshot"
        );
    }
    // View-only / transport mirrors: a change here CANNOT affect pixels.
    for s in [
        "ui",
        "viewTimeline",
        "showUploadModal",
        "markers",
        "timelineMarkers",
    ] {
        assert!(
            !is_render_relevant(&[s.to_string()]),
            "{s} must NOT invalidate the render snapshot"
        );
    }
    // An empty list is the safety net the classifier always returns;
    // missing render-relevant slices must default to invalidate.
    assert!(!is_render_relevant(&[]));
    // A non-render-relevant slice alongside a render-relevant one
    // still invalidates (the OR is the right shape: any render-relevant
    // slice is enough).
    assert!(is_render_relevant(
        &["ui".to_string(), "clips".to_string(),]
    ));
}


/// The preview ring is the only path between renderer and IPC. A
/// pipeline regression that breaks the newest-wins contract is what causes
/// the "frame arrives but it's the wrong one" failure mode.
#[test]
fn preview_ring_handoff_round_trips_a_frame() {
    let ring = PreviewRing::new();
    let frame = preview_pipeline::RenderedFrame {
        key: preview_pipeline::PreviewFrameKey {
            frame_index: 7,
            width: 16,
            height: 16,
        },
        time_ms: 233.3,
        width: 16,
        height: 16,
        rgba: vec![0u8; 16 * 16 * 4],
        texture: None,
        before_texture: None,
        device_generation: None,
        encoded_png: None,
        skipped_sources: vec!["missing.mp4".to_string()],
    };
    let control = FrameControl::new(7, 233_300, 1, 2);
    let descriptor = ring
        .publish(frame.clone(), control)
        .expect("valid RGBA publishes");
    let (taken, taken_descriptor, skipped) =
        ring.take_latest().expect("ring must hand the frame off");
    assert_eq!(taken.key.frame_index, 7);
    assert_eq!(taken.skipped_sources, vec!["missing.mp4".to_string()]);
    assert_eq!(taken_descriptor.slot(), descriptor.slot());
    assert_eq!(skipped, 0);
    assert!(ring.release(taken_descriptor.slot()));
    // After take the ring is empty.
    assert!(ring.take_latest().is_none());
}


/// The FrameScheduler is the lock-free target the renderer reads.
/// Stale-target detection (the report's "drop stale frames" rule) must
/// work end-to-end.
#[test]
fn scheduler_stale_target_detection_works_under_live_publish() {
    let scheduler = FrameScheduler::new();
    scheduler.publish(preview_pipeline::PreviewFrameKey {
        frame_index: 10,
        width: 64,
        height: 36,
    });
    assert!(scheduler.is_current(preview_pipeline::PreviewFrameKey {
        frame_index: 10,
        width: 64,
        height: 36,
    }));
    // The clock thread publishes new keys in tight succession; the
    // render worker must observe the latest.
    scheduler.publish(preview_pipeline::PreviewFrameKey {
        frame_index: 11,
        width: 64,
        height: 36,
    });
    assert!(!scheduler.is_current(preview_pipeline::PreviewFrameKey {
        frame_index: 10,
        width: 64,
        height: 36,
    }));
    assert!(scheduler.is_current(preview_pipeline::PreviewFrameKey {
        frame_index: 11,
        width: 64,
        height: 36,
    }));
}


/// `compute_time_for_frame` is the inverse of `PreviewFrameKey::at_time`.
/// Used by the render worker to recover the playhead from a quantized
/// frame index. Pin it so a future fps change cannot desync the two.
#[test]
fn compute_time_for_frame_inverts_at_time_at_30fps() {
    for frame in [0u64, 1, 15, 30, 90, 300] {
        let t = compute_time_for_frame(frame, 30.0);
        let key = preview_pipeline::PreviewFrameKey::at_time(t, 30.0, 64, 36);
        assert_eq!(
            key.frame_index, frame,
            "round-trip at frame {frame} must yield the same frame_index (got {})",
            key.frame_index,
        );
    }
}


/// Integration of monotonic transport + the new pipeline's app state:
/// after a single `transport_play` the engine is anchored, and a
/// subsequent `transport_tick` re-anchors so `current_playhead_ms` reads
/// the new position immediately (no waiting required).
#[test]
fn transport_play_then_tick_re_anchors_for_continuous_readout() {
    let app = seeded_app();
    app.transport_seek(0.0);
    let t0 = play_and_promote(&app);
    assert!(t0.playing);
    assert!(app.playback.lock().transport.anchor_instant.is_some());

    let (playing, _) = app.transport_tick(250.0);
    assert!(playing);
    let engine = app.playback.lock();
    let upper = content_upper_ms(&app);
    let now = engine.current_playhead_ms(upper);
    assert!(
        (250.0..=260.0).contains(&now),
        "after a 250ms tick the anchor formula must read 250ms immediately; got {now}"
    );
}


#[test]
fn every_transport_command_returns_the_engine_transport() {
    // The IPC contract: every command returns `PlaybackTransport` built from
    // the engine's own transport, so the UI can trust the return value
    // instead of issuing a follow-up read.
    //
    // Each call is compared IMMEDIATELY: building a Vec of all the returns
    // and comparing them at the end would compare stale values against the
    // final engine state, which is a false pass.
    let app = seeded_app();

    macro_rules! returns_engine_transport {
        ($name:literal, $call:expr) => {{
            let returned = $call;
            let engine = app.playback.lock().transport;
            assert_eq!(
                returned, engine,
                "{} must return the engine's transport verbatim",
                $name
            );
        }};
    }

    returns_engine_transport!("play", app.transport_play());
    returns_engine_transport!("pause", app.transport_pause());
    returns_engine_transport!("stop", app.transport_stop());
    returns_engine_transport!("seek", app.transport_seek(123.0));
    returns_engine_transport!("step_frame", app.transport_step_frame(1));
    returns_engine_transport!("set_rate", app.transport_set_rate(1.5));
    returns_engine_transport!("set_loop", app.transport_set_loop(false, 0.0, 0.0));
    returns_engine_transport!("tick", app.transport_tick(16.0).1);
    returns_engine_transport!(
        "sync_from_store",
        app.transport_sync_from_store(50.0, false, 1.0)
    );
}


#[test]
fn transport_commands_never_leave_engine_and_store_disagreeing_on_playing() {
    // The single-writer invariant, exercised across a realistic sequence.
    // If any command updates one side without the other, the UI's transport
    // UI and the native clock diverge ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the exact failure I.1 forbids.
    let app = seeded_app();

    let steps: Vec<(&str, Box<dyn Fn(&AppState)>)> = vec![
        (
            "play",
            Box::new(|a: &AppState| {
                a.transport_play();
            }),
        ),
        (
            "tick",
            Box::new(|a: &AppState| {
                a.transport_tick(100.0);
            }),
        ),
        (
            "pause",
            Box::new(|a: &AppState| {
                a.transport_pause();
            }),
        ),
        (
            "seek",
            Box::new(|a: &AppState| {
                a.transport_seek(500.0);
            }),
        ),
        (
            "step",
            Box::new(|a: &AppState| {
                a.transport_step_frame(1);
            }),
        ),
        (
            "stop",
            Box::new(|a: &AppState| {
                a.transport_stop();
            }),
        ),
        (
            "play-again",
            Box::new(|a: &AppState| {
                a.transport_play();
            }),
        ),
        (
            "tick-to-end",
            Box::new(|a: &AppState| {
                a.transport_tick(99_999.0);
            }),
        ),
    ];

    for (name, step) in steps {
        step(&app);
        let engine = app.playback.lock().transport;
        let ui = app.store.lock().project.ui.clone();
        assert_eq!(
            engine.playing, ui.is_playing,
            "after {name}: engine playing={} but store is_playing={}",
            engine.playing, ui.is_playing
        );
        assert!(
            (engine.playhead_ms - ui.playhead_time).abs() < 1e-6,
            "after {name}: engine playhead {} != store playhead {}",
            engine.playhead_ms,
            ui.playhead_time
        );
    }
}


#[test]
fn scene_evaluation_runs_on_empty_project() {
    // Bridges the Phase 7 evaluation path without a Tauri runtime: evaluate
    // the default empty project at t=0 and confirm the native
    // `evaluate_scene` pipeline returns a well-formed frame (no clips,
    // defined background) rather than panicking. Uses the same calls the
    // commands make.
    let app = AppState::new();
    let frame = {
        let s = app.store.lock();
        evaluate_scene(&s.project, 0.0)
    };
    let view = evaluated_frame_to_view(&frame);
    assert_eq!(view.time_ms, 0.0);
    assert!(view.clips.is_empty(), "empty project has no active clips");
    assert!(
        view.background_color.is_some(),
        "scene must carry a background color"
    );
}


#[test]
fn scene_evaluation_follows_the_store_playhead() {
    // GATE 1.3: `octavius_evaluate_scene_at_playhead` reads the playhead from
    // the store rather than taking it as an argument, so the store really is
    // the single writer (I.1). Prove the evaluated frame tracks it.
    let app = AppState::new();
    for t in [0.0_f64, 1000.0, 2500.5] {
        app.store
            .lock()
            .dispatch(EditorCommand::SetPlayhead { timeMs: t });
        let view = {
            let s = app.store.lock();
            evaluated_frame_to_view(&evaluate_scene(&s.project, s.project.ui.playhead_time))
        };
        assert_eq!(
            view.time_ms, t,
            "evaluated frame must report the store playhead"
        );
    }
}


#[test]
fn scene_evaluation_is_deterministic_for_the_same_time() {
    // The scene surface is read-only and must not depend on call order or
    // hidden state ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the preview loop calls it ~30x/second.
    let app = AppState::new();
    let first = {
        let s = app.store.lock();
        evaluated_frame_to_view(&evaluate_scene(&s.project, 1234.0))
    };
    // Interleave an unrelated evaluation at another time.
    {
        let s = app.store.lock();
        let _ = evaluated_frame_to_view(&evaluate_scene(&s.project, 9999.0));
    }
    let second = {
        let s = app.store.lock();
        evaluated_frame_to_view(&evaluate_scene(&s.project, 1234.0))
    };
    assert_eq!(
        serde_json::to_value(&first).unwrap(),
        serde_json::to_value(&second).unwrap(),
        "evaluating the same project at the same time must be stable"
    );
}


#[test]
fn render_frame_produces_rgba_of_expected_size() {
    // Bridges the Phase 8 render path without a Tauri runtime: render the
    // empty project at t=0 and confirm the native renderer produces an
    // RGBA buffer of exactly width*height*4 and that it encodes to a valid
    // PNG. Real scene/effect/transition rendering is covered by the
    // octavius-playback renderer tests; this proves the shell bridge drives
    // the existing pipeline.
    let app = AppState::new();
    let rendered = {
        let s = app.store.lock();
        octavius_playback::scene::render_monitor(&s.project, 0.0, 64, 64).unwrap()
    };
    assert_eq!(rendered.width, 64);
    assert_eq!(rendered.height, 64);
    assert_eq!(rendered.rgba.len(), (64 * 64 * 4) as usize);
    let png = encode_rgba_to_png(&rendered.rgba, rendered.width, rendered.height).unwrap();
    assert!(
        png.len() > 8 && &png[1..4] == b"PNG",
        "encoded bytes must be a PNG"
    );
}


#[test]
fn preview_config_defaults_and_updates() {
    // GATE 1.4, superseded by Phase 5: the render loop is gated by
    // `preview.enabled`. It USED to start disabled, waiting for a real user
    // toggle via `octavius_preview_config`, because a Remotion fallback
    // covered the monitor meanwhile. That fallback is gone, so the Lock 6
    // policy now starts the native renderer ON ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â see `preview_default`.
    // There is still no compiled-in bypass: the gate, the toggle and the
    // renderer all read this one value.
    let app = AppState::new();
    let cfg = *app.preview.lock();
    assert!(
        cfg.enabled,
        "preview must start enabled: no fallback renderer ships"
    );
    // 640x360 is the 16:9 case of `preview_size_for_canvas`, not a separate
    // constant, so the default and the derived value agree by construction.
    assert_eq!((640, 360), (cfg.width, cfg.height));
    assert_eq!(preview_size_for_canvas(1920, 1080), (cfg.width, cfg.height));

    // The update half now goes through the real command body rather than
    // writing the managed cell directly ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a test that pokes the cell proves
    // nothing about the command. (`preview_config_writes_the_state_the_render_loop_reads`
    // covers the write path in full.)
    let cfg = app.preview_configure(true, 800, 450);
    assert!(cfg.enabled);
    assert_eq!((800, 450), (cfg.width, cfg.height));
    // One lock per statement: `parking_lot::Mutex` is NOT reentrant, and a
    // tuple like `(m.lock().a, m.lock().b)` deadlocks ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the first guard lives
    // until the end of the statement.
    let live = *app.preview.lock();
    assert_eq!((800, 450), (live.width, live.height));
}


/// The behavioural proof of the lock rule, and the reason
/// `publish_desired_preview_frame` exists as its own function.
///
/// A non-reentrant double-lock does not fail ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â it HANGS, holding the guard
/// for the life of the process. So the assertion has to come from a
/// timeout, not from a value comparison: `join()` on the worker would hang
/// the suite instead of failing it, and a test that can only hang is a test
/// nobody trusts. The worker sends the key it published; the main thread
/// asserts it arrives within a generous bound that still cannot absorb a
/// real deadlock.
#[test]
fn publishing_a_desired_frame_never_parks_on_the_preview_lock() {
    use std::sync::mpsc;
    use std::sync::Arc;
    use std::time::Duration;

    const HANDOFF_BUDGET: Duration = Duration::from_secs(5);

    // `AppState` is not `Clone` (production reaches it through Tauri's own
    // `State` handle), so the worker gets an `Arc` clone. `AppState` is
    // `Send + Sync` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â pinned by the static assertion on the struct ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â which
    // is what makes that sound.
    let app = Arc::new(AppState::new());
    app.preview_configure(true, 640, 360);

    let (tx, rx) = mpsc::channel();
    let worker = Arc::clone(&app);
    std::thread::spawn(move || {
        let key = publish_desired_preview_frame(&worker, 1_000.0, octavius_core::time::FrameRate::FPS_30);
        let _ = tx.send((key.frame_index, key.width, key.height));
    });

    let (frame_index, width, height) = rx.recv_timeout(HANDOFF_BUDGET).unwrap_or_else(|e| {
        panic!(
            "playback clock hand-off did not complete within {HANDOFF_BUDGET:?} ({e}); \
                 the clock thread is parked while holding AppState::preview, which also \
                 wedges render_worker_main, preview_configure behind \
                 octavius_preview_config, and every other main-thread command that \
                 reads preview"
        )
    });

    // Read the atomic from this thread ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â `desired_index` takes no lock, so
    // this assertion cannot itself be affected by a held `preview` guard.
    assert_eq!(app.preview_scheduler.desired_index(), Some(frame_index));
    // `PreviewFrameKey::at_time` floors: floor(1000ms * 30fps / 1000) == 30.
    assert_eq!(frame_index, 30);
    // The key carries the CONFIGURED preview size, proving the single lock
    // read produced both dimensions rather than a stale or partial one.
    assert_eq!((width, height), (640, 360));
    // And the published key is exactly what the clock would publish for
    // this time/config ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the scheduler is genuinely current.
    assert!(app
        .preview_scheduler
        .is_current(preview_pipeline::PreviewFrameKey::at_time(
            1_000.0, 30.0, 640, 360
        )));
}


#[test]
fn no_statement_acquires_the_preview_lock_twice() {
    // `AppState::preview` is a `parking_lot::Mutex` and is NOT reentrant.
    // Two `preview.lock()` in one statement parks the acquiring thread
    // forever holding the first guard ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â see
    // `publishing_a_desired_frame_never_parks_on_the_preview_lock` for what
    // that costs at runtime. This is the cheap structural tripwire for the
    // exact shape, deliberately NOT a Rust parser:
    //
    //   * Statement boundaries are `;`, so the file is walked statement by
    //     statement rather than line by line. The original defect spanned
    //     four lines, which a per-line count would have missed.
    //   * Line comments are skipped, so documenting the broken shape in a
    //     doc comment cannot fail the guard. (Block comments are not
    //     handled; that is a false NEGATIVE, the harmless direction.)
    //   * Scoped to the production region: everything before this crate's
    //     single `mod tests`. `split_once` on that is safe against
    //     self-reference ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â this literal also appears in the guard below,
    //     but always AFTER the real module, and the split takes the first.
    //     (Splitting on `#[cfg(test)]` instead would be wrong twice over:
    //     the file has two small test-only helper FUNCTIONS before the
    //     module, and the guard's own literal would become the last hit.)
    //   * Only ever a false NEGATIVE otherwise (a `;` inside a string
    //     literal between two locks would hide a hit). That is the safe
    //     direction: this guard never invents a failure, and the liveness
    //     test above is the authoritative behavioural proof.
    let prod_str = format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}",
        include_str!("../playback_clock.rs"),
        include_str!("../preview_loop.rs"),
        include_str!("../commands/preview.rs"),
        include_str!("../commands/playback.rs"),
        include_str!("../state/core.rs"),
        include_str!("../state/transport.rs"),
        include_str!("../state/render.rs"),
    );
    let production = prod_str.as_str();
    for anchor in [
        "fn spawn_playback_clock",
        "fn publish_desired_preview_frame",
    ] {
        assert!(
            production.contains(anchor),
            "`{anchor}` is not in the scanned production region; \
             this guard is scanning the wrong slice of the file"
        );
    }
    const NEEDLE: &str = "preview.lock()";

    let mut statement = String::new();
    let mut first_needle_line = 0usize;
    let mut seen = 0usize;
    for (idx, raw) in production.lines().enumerate() {
        if raw.trim_start().starts_with("//") {
            continue;
        }
        if statement.trim().is_empty() && first_needle_line == 0 {
            statement.clear();
        }
        if first_needle_line == 0 && raw.contains(NEEDLE) {
            first_needle_line = idx + 1;
        }
        statement.push_str(raw);
        statement.push('\n');
        // A `;` closes the statement; check what accumulated up to it.
        while let Some(semi) = statement.find(';') {
            let closed: String = statement.drain(..=semi).collect();
            let hits = closed.matches(NEEDLE).count();
            seen += hits;
            assert!(
                hits <= 1,
                "{hits} `{NEEDLE}` acquisitions in one statement, first at \
                 lib.rs:{first_needle_line} ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â one statement, two locks, guaranteed \
                 deadlock:\n{}",
                closed.trim()
            );
            if statement.trim().is_empty() {
                first_needle_line = 0;
            }
        }
    }
    // A trailing statement with no `;` (a block tail, a `match` arm) is
    // still a statement.
    let hits = statement.matches(NEEDLE).count();
    seen += hits;
    assert!(
        hits <= 1,
        "{hits} `{NEEDLE}` acquisitions in one unterminated statement, first at \
         lib.rs:{first_needle_line} ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â one statement, two locks, guaranteed deadlock:\n{}",
        statement.trim()
    );

    // The hand-off is the one place the clock may read `preview`. If this
    // ever hits zero the extraction was undone and the liveness test above
    // is no longer covering the real production statement.
    assert!(
        seen >= 1,
        "no `{NEEDLE}` found in the production region ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â \
         `publish_desired_preview_frame` no longer reads the preview config"
    );
}


#[test]
fn preview_dimensions_are_clamped_at_the_boundary() {
    // An unbounded size is a memory hazard, not a cosmetic problem: the loop
    // allocates w*h*4 bytes per frame plus the PNG. `width.max(1)` (the old
    // behaviour) would have accepted 100_000x100_000.
    assert_eq!(
        (PreviewConfig::MAX_DIMENSION, PreviewConfig::MAX_DIMENSION),
        PreviewConfig::clamp_dimensions(100_000, 100_000)
    );
    assert_eq!(
        (PreviewConfig::MIN_DIMENSION, PreviewConfig::MIN_DIMENSION),
        PreviewConfig::clamp_dimensions(0, 0)
    );
    // A sane request passes through untouched.
    assert_eq!((1280, 720), PreviewConfig::clamp_dimensions(1280, 720));

    // Worst case is bounded and survivable.
    let worst = PreviewConfig {
        enabled: true,
        width: PreviewConfig::MAX_DIMENSION,
        height: PreviewConfig::MAX_DIMENSION,
        rendering_profile: ner_protocol::rendering_profile::RenderingProfile::Rgba8Fast,
    };
    assert_eq!(
        3840 * 3840 * 4,
        worst.frame_bytes(),
        "worst-case RGBA per frame"
    );
    assert!(
        worst.frame_bytes() < 64 * 1024 * 1024,
        "worst-case frame must stay under 64 MB"
    );
}


#[test]
fn preview_size_follows_canvas_aspect_within_budget() {
    // A fixed 16:9 preview letterboxes a portrait or square project, so the
    // program monitor's framing would differ from the export. Deriving from
    // the canvas keeps framing identical at every aspect ratio.
    assert_eq!((640, 360), preview_size_for_canvas(1920, 1080));
    assert_eq!((360, 640), preview_size_for_canvas(1080, 1920));
    assert_eq!((640, 640), preview_size_for_canvas(1080, 1080));
    // Already within budget: no upscaling.
    assert_eq!((640, 360), preview_size_for_canvas(640, 360));
    // Small canvas is raised to the floor, never to zero.
    let (w, h) = preview_size_for_canvas(8, 4);
    assert!(w >= PreviewConfig::MIN_DIMENSION && h >= PreviewConfig::MIN_DIMENSION);
    // Unknown canvas falls back to 16:9 rather than 0x0.
    assert_eq!((640, 360), preview_size_for_canvas(0, 0));

    // Every result is inside the accepted range and preserves the aspect
    // ratio to within one rounding step.
    for (cw, ch) in [(1920u32, 1080u32), (1080, 1920), (1080, 1080), (3840, 2160)] {
        let (w, h) = preview_size_for_canvas(cw, ch);
        assert!(w <= PreviewConfig::MAX_DIMENSION && h <= PreviewConfig::MAX_DIMENSION);
        let want = cw as f64 / ch as f64;
        let got = w as f64 / h as f64;
        assert!(
            (want - got).abs() < 0.01,
            "aspect drifted for {cw}x{ch}: want {want}, got {got}"
        );
        assert!(
            w.max(h) <= PREVIEW_LONGEST_EDGE,
            "streamed preview must stay within the streaming budget"
        );
    }
}


#[test]
fn preview_frame_payload_matches_the_ui_contract() {
    // GATE 1.3 (scene surface, UI half). The program monitor paints this
    // payload directly as `data:image/png;base64,ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â¦`, so its JSON field names
    // are a real cross-boundary contract, not an implementation detail.
    // Nothing pinned it before: `PreviewFrame` is only ever built inside
    // `spawn_render_loop`, which needs a live `AppHandle`. A rename on
    // either side would therefore blank the monitor *silently*. Pin the
    // shape here so it fails loudly instead.
    let payload = PreviewFrame {
        transport: PlaybackTransport {
            sequence: 7,
            playing: true,
            playhead_ms: 1234.5,
            playback_rate: 1.0,
            loop_enabled: false,
            loop_in_ms: 0.0,
            loop_out_ms: 0.0,
        },
        width: 640,
        height: 360,
        png_base64: "iVBORw0KGgo=".to_string(),
        frame_index: 37,
        transport_sequence: 7,
        ring_sequence: 92,
        generation: 4,
        timestamp_us: 1_234_500,
        skipped_sources: vec!["blob:http://localhost/abc".to_string()],
        revision: 41,
    };
    let v = serde_json::to_value(&payload).unwrap();

    // Top level: exactly the wire fields, snake_case, nothing extra.
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
    keys.sort_unstable();
    assert_eq!(
        vec![
            "frame_index",
            "generation",
            "height",
            "png_base64",
            "revision",
            "ring_sequence",
            "skipped_sources",
            "timestamp_us",
            "transport",
            "transport_sequence",
            "width"
        ],
        keys,
        "PreviewFrame field names ARE the UI contract"
    );
    // The stream revision attributes a delivered playback frame to the
    // project state it was rendered from (stale-frame diagnosis).
    assert_eq!(
        41,
        v["revision"].as_u64().unwrap(),
        "revision must round-trip on the stream payload"
    );
    assert_eq!(640, v["width"].as_u64().unwrap());
    assert_eq!(360, v["height"].as_u64().unwrap());
    assert_eq!(37, v["frame_index"].as_u64().unwrap());
    assert_eq!(7, v["transport_sequence"].as_u64().unwrap());
    assert_eq!(92, v["ring_sequence"].as_u64().unwrap());
    assert_eq!(4, v["generation"].as_u64().unwrap());
    assert_eq!(1_234_500, v["timestamp_us"].as_i64().unwrap());
    // The skip list must survive serialization ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â it is the only thing that
    // distinguishes "a native frame" from "a native frame containing your clip".
    assert_eq!(
        vec!["blob:http://localhost/abc"],
        v["skipped_sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect::<Vec<_>>(),
        "skipped_sources must round-trip as a JSON array of strings"
    );

    // Nested transport: exactly the seven snake_case fields the UI mirrors.
    let mut tkeys: Vec<&str> = v["transport"]
        .as_object()
        .unwrap()
        .keys()
        .map(|k| k.as_str())
        .collect();
    tkeys.sort_unstable();
    assert_eq!(
        vec![
            "loop_enabled",
            "loop_in_ms",
            "loop_out_ms",
            "playback_rate",
            "playhead_ms",
            "playing",
            "sequence",
        ],
        tkeys,
        "the nested transport shape must match the playback-tick surface"
    );
    assert!(v["transport"]["playing"].as_bool().unwrap());
    assert_eq!(1234.5, v["transport"]["playhead_ms"].as_f64().unwrap());
    assert_eq!(7, v["transport"]["sequence"].as_u64().unwrap());

    // The UI decodes what we emit, so the round-trip must hold.
    let back: PreviewFrame = serde_json::from_value(v).unwrap();
    assert_eq!(640, back.width);
    assert_eq!(1234.5, back.transport.playhead_ms);
    assert!(back.transport.playing);
    assert_eq!(7, back.transport.sequence);
}


/// The `octavius://playback-anchor` event is the contract the browser
/// derives its rAF-time continuous playhead from. Pin the JSON shape so
/// a rename on either side fails loudly.
#[test]
fn playback_anchor_payload_matches_the_ui_contract() {
    let payload = PlaybackAnchor {
        sequence: 7,
        anchor_playhead_ms: 12_500.0,
        anchor_epoch_ms: 0.0,
        playback_rate: 1.0,
        playing: true,
        loop_enabled: true,
        loop_in_ms: 0.0,
        loop_out_ms: 1_600.0,
    };
    let v = serde_json::to_value(&payload).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
    keys.sort_unstable();
    assert_eq!(
        vec![
            "anchor_epoch_ms",
            "anchor_playhead_ms",
            "loop_enabled",
            "loop_in_ms",
            "loop_out_ms",
            "playback_rate",
            "playing",
            "sequence",
        ],
        keys,
        "PlaybackAnchor field names ARE the UI contract"
    );
    // Round-trip through serde to catch any field whose wire type would
    // not survive the JS bridge (e.g. NaN ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ null, f64 ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ number).
    let back: PlaybackAnchor = serde_json::from_value(v).unwrap();
    assert_eq!(7, back.sequence);
    assert_eq!(12_500.0, back.anchor_playhead_ms);
    assert!(back.playing);
    // The loop fields must survive the wire, or the browser silently falls
    // back to linear extrapolation (the pre-fix behavior).
    assert!(back.loop_enabled);
    assert_eq!(0.0, back.loop_in_ms);
    assert_eq!(1_600.0, back.loop_out_ms);
}


#[test]
fn preview_frame_png_is_a_paintable_data_url_body() {
    // The UI paints `data:image/png;base64,${png_base64}`. Prove the body is
    // a real PNG and carries NO data-url prefix ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a prefix here would be
    // doubled by the UI and paint nothing. This is the only thing that
    // catches a broken encoder masquerading as a working preview.
    let app = AppState::new();
    let rendered = {
        let s = app.store.lock();
        octavius_playback::scene::render_monitor(&s.project, 0.0, 32, 32).unwrap()
    };
    let png = encode_rgba_to_png(&rendered.rgba, rendered.width, rendered.height).unwrap();
    let payload = PreviewFrame {
        transport: PlaybackTransport::from(app.playback.lock().transport),
        width: rendered.width,
        height: rendered.height,
        png_base64: base64::engine::general_purpose::STANDARD.encode(&png),
        frame_index: 0,
        transport_sequence: 0,
        ring_sequence: 0,
        generation: 0,
        timestamp_us: 0,
        // This test is about the PNG body; the skip list's own contract is
        // pinned by `preview_frame_field_names_are_the_ui_contract`.
        skipped_sources: Vec::new(),
        revision: 0,
    };
    let v = serde_json::to_value(&payload).unwrap();
    let encoded = v["png_base64"].as_str().unwrap();

    assert!(
        !encoded.starts_with("data:"),
        "png_base64 must be the bare body; the UI adds the data-url prefix"
    );
    assert_eq!(32, v["width"].as_u64().unwrap());
    assert_eq!(32, v["height"].as_u64().unwrap());

    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .expect("png_base64 must be valid standard base64");
    assert_eq!(
        decoded, png,
        "the encoded body must round-trip byte-for-byte"
    );
    assert!(
        decoded.len() > 8 && &decoded[1..4] == b"PNG",
        "decoded body must be a PNG"
    );
}


#[test]
fn render_frame_view_payload_matches_the_ui_contract() {
    // `octavius_render_frame` returns this on the scrub/seek path. Same
    // argument as `PreviewFrame`: it is a cross-boundary contract (the UI
    // paints `data:image/png;base64,${png_base64}`) that nothing pinned.
    let view = RenderedFrameView {
        native_presented: false,
        width: 64,
        height: 48,
        png_base64: "iVBORw0KGgo=".to_string(),
        skipped_sources: vec!["blob:http://localhost/abc".to_string()],
        revision: 41,
    };
    let v = serde_json::to_value(&view).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
    keys.sort_unstable();
    assert_eq!(
        vec!["height", "native_presented", "png_base64", "revision", "skipped_sources", "width"],
        keys,
        "RenderedFrameView field names ARE the UI contract"
    );
    let back: RenderedFrameView = serde_json::from_value(v).unwrap();
    assert_eq!((64, 48), (back.width, back.height));
    assert_eq!(
        vec!["blob:http://localhost/abc"],
        back.skipped_sources,
        "the skip list must survive the round trip the UI performs"
    );
    assert_eq!(41, back.revision, "the frame revision must survive the round trip");
}


/// The skip list must be produced by the REAL command body from a REAL
/// project ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â not restated by the test. This is the end-to-end path a
/// `blob:`-sourced clip takes: the project references a source Rust cannot
/// resolve, so the frame must admit it.
#[test]
fn render_frame_png_reports_the_media_it_had_to_skip() {
    let app = seeded_app();
    {
        let mut s = app.store.lock();
        // Take the track id from the app's OWN project: ids are per-project,
        // so a fixture built from a separate `create_empty_project` would
        // name a track this project does not have.
        let track_id = s
            .project
            .tracks
            .values()
            .find(|t| t.track_type == octavius_core::model::TrackType::Video)
            .map(|t| t.id.clone())
            .expect("the seeded project must have a video track");
        let clip = blob_sourced_video_clip(&track_id);
        s.project.clips.insert(clip.id.clone(), clip.clone());
        s.project
            .tracks
            .get_mut(&track_id)
            .expect("the track we just found")
            .clip_ids
            .push(clip.id.clone());
    }

    let view = app
        .render_frame_png(0.0, 32, 32, None, None)
        .expect("a project with an unresolvable clip must still render");

    assert_eq!(
        view.skipped_sources,
        vec!["blob:http://localhost/abc".to_string()],
        "the frame must name the clip it could not decode ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â otherwise the \
         readout reports `native` for a monitor showing none of the user's media"
    );

    // The negative control: a project whose clips DO decode must not cry wolf.
    let clean = AppState::new();
    let clean_view = clean.render_frame_png(0.0, 32, 32, None, None).expect("render");
    assert!(
        clean_view.skipped_sources.is_empty(),
        "an empty/decodable project must not report missing media, got {:?}",
        clean_view.skipped_sources
    );
}


/// A `Video` clip on `track_id` whose `src` is a webview-only `blob:` URL ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â
/// exactly what the OLD web import path produces, and the one source Rust
/// can never resolve.
/// Scrub and stream must SHARE one skip computation. This pins the wiring:
/// the on-demand `render_frame_png` response must equal `collect_skipped`
/// over the snapshot it rendered from — not the failure map alone, which
/// omits never-attempted (timed-out) sources and would emit a false-green
/// empty list for a frame missing such a clip.
#[test]
fn render_frame_png_skip_list_matches_snapshot_computation() {
    let app = seeded_app();
    {
        let mut s = app.store.lock();
        let track_id = s
            .project
            .tracks
            .values()
            .find(|t| t.track_type == octavius_core::model::TrackType::Video)
            .map(|t| t.id.clone())
            .expect("the seeded project must have a video track");
        let clip = blob_sourced_video_clip(&track_id);
        s.project.clips.insert(clip.id.clone(), clip.clone());
        s.project
            .tracks
            .get_mut(&track_id)
            .expect("the track we just found")
            .clip_ids
            .push(clip.id.clone());
    }

    let view = app
        .render_frame_png(0.0, 32, 32, None, None)
        .expect("a project with an unresolvable clip must still render");
    let snapshot =
        ensure_snapshot(&app).expect("the scrub path builds a servable snapshot");
    assert_eq!(
        view.skipped_sources,
        preview_pipeline::collect_skipped(&snapshot, 0.0),
        "scrub response and snapshot computation must be the same list"
    );
    assert!(
        !view.skipped_sources.is_empty(),
        "the unresolvable clip must be named, never an empty list"
    );
}


