use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::preview_loop::*;
use crate::preview_loop::governor::*;
use crate::preview_pipeline::*;
use crate::*;
use octavius_playback::scene::*;

use super::helpers::*;

#[test]
fn worker_issue_and_hold_throttles_log_first_then_sparse() {
    // A frozen monitor must warn at info level, but a per-frame warn at
    // render rate would bury the log it is trying to explain.
    assert!(warn_on_issue_streak(1));
    assert!(!warn_on_issue_streak(2));
    assert!(!warn_on_issue_streak(59));
    assert!(warn_on_issue_streak(60));
    assert!(warn_on_issue_streak(120));
    assert!(!warn_on_issue_streak(121));
    // Holds under ~1 s stay silent (normal decode-gap rule); then info.
    assert!(!info_on_hold_streak(1));
    assert!(!info_on_hold_streak(29));
    assert!(info_on_hold_streak(30));
    assert!(!info_on_hold_streak(31));
    assert!(info_on_hold_streak(150));
    assert!(info_on_hold_streak(300));
    assert!(!info_on_hold_streak(151));
}


#[test]
fn provider_cancel_flag_protocol_installs_and_clears() {
    // The worker/still contract: install reaches every provider through
    // the trait (no downcast), and clearing restores the default so a
    // stale set flag can never fail unrelated later requests.
    struct RecordingProvider {
        seen: Mutex<Vec<bool>>,
    }
    impl ner_decoder::FrameProvider for RecordingProvider {
        fn dimensions(&self) -> (u32, u32) {
            (1, 1)
        }
        fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
            Err(anyhow::anyhow!("never called in this test"))
        }
        fn set_cancel_flag(&self, cancel: Option<Arc<AtomicBool>>) {
            self.seen.lock().push(cancel.is_some());
        }
    }
    let provider = Arc::new(RecordingProvider { seen: Mutex::new(Vec::new()) });
    let mut providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    providers.insert("test://clip.mp4".to_string(), provider.clone());
    let flag = Arc::new(AtomicBool::new(false));
    AppState::install_provider_cancel_flag(&providers, Some(flag));
    AppState::install_provider_cancel_flag(&providers, None);
    assert_eq!(*provider.seen.lock(), vec![true, false]);
}


#[test]
fn preview_generation_bump_replaces_cancellation_flag() {
    // The LIVE worker's cooperative cancellation shares the generation
    // lifecycle: an explicit transition cancels the previous live flag and
    // installs a fresh one. The still token is independent.
    let app = seeded_app();
    let previous = app.live_cancel_flag();
    assert!(!previous.load(Ordering::Acquire));
    app.bump_preview_generation();
    assert!(previous.load(Ordering::Acquire));
    let current = app.live_cancel_flag();
    assert!(!Arc::ptr_eq(&previous, &current));
    assert!(!current.load(Ordering::Acquire));
}


#[test]
fn still_cancel_flag_hygiene_replaces_only_stale_set_flags() {
    // A still starting after an explicit transition must not inherit the
    // stale set flag (instant self-abort), but consecutive drag stills
    // (no bump between them) must share one unset flag so they never
    // abort each other — the soft-supersede contract.
    let app = seeded_app();
    let first = app.cancel_flag_for_still();
    assert!(!first.load(Ordering::Acquire));
    // No bump in between: same unset flag, no replacement.
    let second = app.cancel_flag_for_still();
    assert!(Arc::ptr_eq(&first, &second));
    // A still-superseding cancellation sets the flag …
    app.cancel_still_render();
    assert!(first.load(Ordering::Acquire));
    // … so the next still gets a fresh unset one, and the stale object
    // is no longer current.
    let third = app.cancel_flag_for_still();
    assert!(!Arc::ptr_eq(&first, &third));
    assert!(!third.load(Ordering::Acquire));
    assert!(Arc::ptr_eq(&third, &app.preview_cancel_flag()));
}


#[test]
fn cancelled_preview_render_reports_supersession() {
    // A flag left set by an OLDER explicit transition must not abort a
    // newer still at entry: hygiene refreshes the stale flag and the
    // render proceeds because its generation is current. (Aborting here
    // would wedge every still after any seek.) A NEW still supersedes an old
    // one by setting the still token before taking a fresh one; live and
    // historical tokens are never touched.
    let app = seeded_app();
    let stale = app.preview_cancel_flag();
    stale.store(true, Ordering::Release);
    let view = app
        .render_frame_png(0.0, 64, 36, None, None)
        .expect("stale set flag must be refreshed, not abort the newest still");
    assert_eq!((view.width, view.height), (64, 36));
    let current = app.preview_cancel_flag();
    assert!(!Arc::ptr_eq(&stale, &current));
    assert!(!current.load(Ordering::Acquire));
}


#[test]
fn transport_mirror_engine_syncs_clock_from_store_truth() {
    // `octavius_dispatch` mirrors `SetPlayhead` / `SetPlaying` /
    // `SetPlaybackRate` into the engine so the clock can never keep stale
    // truth while the content store has moved on (the reported "playhead
    // frozen, then jumps on pause").
    let app = seeded_app();
    app.transport_mirror_engine(500.0, true, 1.0);
    let playing = app.playback.lock().transport;
    assert!(playing.playing);
    assert_eq!(playing.playhead_ms, 500.0);
    assert!(
        playing.anchor_instant.is_some(),
        "playing truth must anchor so the clock reads continuously"
    );
    app.transport_mirror_engine(700.0, false, 1.0);
    let paused = app.playback.lock().transport;
    assert!(!paused.playing);
    assert_eq!(paused.playhead_ms, 700.0);
}


#[test]
fn transport_play_refuses_an_empty_timeline() {
    // With no content the native store has no duration: claiming
    // `playing = true` would park the clock at the boundary on the next
    // tick while the UI runs away on a dead anchor (frozen preview plus
    // runaway playhead). Refuse loudly instead.
    let app = AppState::new();
    assert_eq!(0.0, content_upper_ms(&app));
    let t = app.transport_play();
    assert!(
        !t.playing,
        "play with no timeline must stay paused, got {t:?}"
    );
}


/// The empty-timeline refusal is only actionable if the UI can SEE why.
///
/// This is the diagnostic that turns "the monitor is stuck on waiting and
/// there is no sound" into a stated reason. Without it the user cannot
/// distinguish a rejected play from a hang, which is exactly how the
/// imported-video-played-silent defect stayed undiagnosable.
#[test]
fn preview_diagnostics_explain_an_empty_native_timeline() {
    let app = AppState::new();
    let view = preview_diagnostics_view(&app);
    assert_eq!(0, view.native_clip_count);
    assert_eq!(0.0, view.native_duration_ms);
    // The value `transport_play` refuses on, so the UI can name the cause.
    assert!(
        view.native_duration_ms <= 0.0,
        "duration is the refusal threshold; the UI reports it verbatim"
    );
    assert!(!view.playing, "a fresh app is not playing");
    assert!(view.blob_src_clips.is_empty());
}


/// A clip whose `src` is a `blob:` is unresolvable natively, so the
/// renderer silently skips it ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â black video, and (for the muted-video /
/// extracted-audio split) no sound at all. The diagnostic must NAME those
/// clips rather than reporting a generic failure.
#[test]
fn preview_diagnostics_name_blob_sourced_clips() {
    use octavius_core::model::Clip;

    let mut app = AppState::new();
    // Built through serde rather than a struct literal: this is the shape
    // the clip actually arrives in from the TS dispatch, and it avoids
    // needing a `Default` impl on `Clip`.
    let clip: Clip = serde_json::from_value(serde_json::json!({
        "id": "c1",
        "type": "video",
        "trackId": "t1",
        "name": "probe",
        "display": { "from": 0.0, "to": 1000.0 },
        "trim": { "from": 0.0, "to": 1000.0 },
        "details": { "src": "blob:http://localhost/abc" },
    }))
    .expect("probe clip must deserialize from the wire shape");
    {
        let mut s = app.store.lock();
        s.project.clips.insert("c1".into(), clip);
    }
    let view = preview_diagnostics_view(&app);
    assert_eq!(1, view.native_clip_count);
    assert_eq!(
        vec!["c1".to_string()],
        view.blob_src_clips,
        "the unresolvable clip must be named so the cause is attributable"
    );
    assert_eq!(0, view.native_src_clips);
    // And the timeline is NOT empty, so play is not refused here ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â which is
    // the case that looks healthy on the surface while staying silent.
    assert!(view.native_duration_ms > 0.0);
}


#[test]
fn transport_mirror_engine_bumps_only_on_change() {
    // Scrub drags mirror per pointer move; an unconditional bump would
    // cancel every in-flight render even when the values are identical.
    let app = seeded_app();
    app.transport_mirror_engine(500.0, true, 1.0);
    let generation = app.preview_generation.load(Ordering::Acquire);
    app.transport_mirror_engine(500.0, true, 1.0);
    assert_eq!(
        generation,
        app.preview_generation.load(Ordering::Acquire),
        "an identical mirror must not supersede in-flight renders"
    );
    app.transport_mirror_engine(700.0, true, 1.0);
    assert!(
        generation != app.preview_generation.load(Ordering::Acquire),
        "a changed mirror must supersede in-flight renders"
    );
}


#[test]
fn export_queue_starts_empty_and_round_trips_a_job() {
    // Phase 13: the render-queue panel binds to `octavius_export_status`,
    // which returns engine `ExportJob`s. Assert the shell's queue starts
    // empty and can hold a submitted job with its render params attached.
    let app = AppState::new();
    assert!(app.export.lock().manager.jobs().is_empty());
    assert!(!app.export.lock().manager.has_running());

    let id = {
        let mut q = app.export.lock();
        let id = q.manager.submit("out.mp4");
        q.manager.set_output(&id, "/tmp/out.mp4");
        q.requests.insert(
            id.clone(),
            ExportRequest {
                output_path: "/tmp/out.mp4".to_string(),
                asset_dir: PathBuf::from("/tmp"),
                fps: 30,
                width: 0,
                height: 0,
                // The historical default, spelled out because this test is
                // about queueing rather than about formats.
                codec: VideoCodec::H264,
                container: Container::Mp4,
                audio_codec: AudioCodec::Aac,
                quality: Quality::High,
                // Pre-existing field added to ExportRequest after this test was
                // written; this test is about queueing rather than formats.
                project_override: None,
            },
        );
        id
    };

    let q = app.export.lock();
    assert_eq!(1, q.manager.len());
    let job = q.manager.get(&id).expect("job exists");
    assert_eq!(Some("/tmp/out.mp4".to_string()), job.output);
    assert_eq!(1, q.requests.len(), "params travel with the job");
}


#[test]
fn queued_exports_run_one_at_a_time_and_can_be_cancelled() {
    // The shell spawns one worker; `start_next` must refuse to start a
    // second render while the first is running, and a queued job that the
    // user cancels must never run.
    let app = AppState::new();
    let mut q = app.export.lock();
    let a = q.manager.submit("a.mp4");
    let b = q.manager.submit("b.mp4");

    assert_eq!(Some(a.clone()), q.manager.start_next());
    assert_eq!(None, q.manager.start_next(), "single-flight: one render");

    assert!(q.manager.request_cancel(&b), "queued job can be cancelled");
    q.manager.finish(&a, "/out/a.mp4");
    assert_eq!(
        None,
        q.manager.start_next(),
        "the cancelled job must not run"
    );
}


#[test]
fn export_events_carry_job_identity_and_outcome() {
    // The emit payloads are the only channel the UI gets during a
    // background export ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â assert their wire shape (a rename here silently
    // breaks the queue panel).
    let p = serde_json::to_value(ExportProgress {
        job_id: "j1".to_string(),
        name: "out.mp4".to_string(),
        progress_0_1: 0.5,
        stage: "rendering".to_string(),
        done_frames: 5,
        total_frames: 10,
    })
    .unwrap();
    assert_eq!("j1", p["job_id"]);
    assert_eq!(0.5, p["progress_0_1"]);
    assert_eq!("rendering", p["stage"]);
    assert_eq!(5, p["done_frames"]);
    assert_eq!(10, p["total_frames"]);

    let d = serde_json::to_value(ExportDone {
        job_id: "j1".to_string(),
        name: "out.mp4".to_string(),
        ok: false,
        cancelled: true,
        output: "/out/x.mp4".to_string(),
        error: Some("export cancelled".to_string()),
    })
    .unwrap();
    assert_eq!(true, d["cancelled"]);
    assert_eq!(false, d["ok"]);
    assert_eq!("export cancelled", d["error"]);
}


#[test]
fn playback_clock_mirrors_into_store_on_tick() {
    // Drive the real tick path and assert the authoritative playhead moved.
    // `transport_seek(0.0)` normalizes BOTH sides ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â `seeded_store()` leaves
    // the store's playhead at 4000 while the engine's is 0, so a raw store
    // dispatch would compare two different starting points.
    let app = seeded_app();
    app.transport_seek(0.0);
    play_and_promote(&app);

    let before = app.store.lock().project.ui.playhead_time;
    let (playing, t) = app.transport_tick(500.0);
    let after = app.store.lock().project.ui.playhead_time;

    assert!(playing, "still playing 500ms into a 1000ms timeline");
    assert!(
        (t.playhead_ms - 500.0).abs() < 1e-6,
        "engine advanced, got {}",
        t.playhead_ms
    );
    assert!(after > before, "playhead must advance on tick");
    assert!(
        (after - 500.0).abs() < 1e-6,
        "playhead ~= 500ms after one 500ms tick, got {after}"
    );
    assert_eq!(
        after, t.playhead_ms,
        "the store mirrors the engine, so the two can never disagree"
    );
}


#[test]
fn transport_play_mirrors_both_playing_and_playhead_into_the_store() {
    // I.1: the Store is the single source of truth. Play must publish BOTH
    // facts ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a playhead without `playing` leaves the UI's transport UI
    // showing "paused" while the clock runs.
    //
    // Park the ENGINE (not just the store): the engine owns the clock, and a
    // raw store dispatch would leave the two out of step, which is precisely
    // the divergence these tests exist to catch.
    let app = seeded_app();
    app.transport_seek(250.0);

    let t = play_and_promote(&app);

    assert!(t.playing, "engine transport reports playing");
    assert_eq!(250.0, t.playhead_ms, "play continues from where we parked");
    let ui = app.store.lock().project.ui.clone();
    assert!(ui.is_playing, "store must mirror playing=true");
    assert!(
        (ui.playhead_time - t.playhead_ms).abs() < 1e-6,
        "store playhead {} must equal engine playhead {}",
        ui.playhead_time,
        t.playhead_ms
    );
}


#[test]
fn transport_play_restarts_from_zero_when_parked_at_the_end() {
    // TS play-after-end parity: pressing play while parked at/past the end
    // replays from the top instead of sitting paused at the boundary.
    let app = seeded_app();
    let end = content_end(&app);
    assert!(end > 0.0, "seeded content must have a non-zero duration");
    // Park the engine AT the end, so the rewind is genuinely exercised.
    let parked = app.transport_seek(end);
    assert_eq!(end, parked.playhead_ms, "seek parks exactly at the end");

    let t = play_and_promote(&app);

    assert_eq!(0.0, t.playhead_ms, "play at the end must rewind to 0");
    assert!(t.playing);
    assert_eq!(
        0.0,
        app.store.lock().project.ui.playhead_time,
        "the rewind must reach the store, not just the engine"
    );
}


#[test]
fn transport_play_does_not_rewind_when_parked_mid_timeline() {
    // The complement of the test above: the rewind must be conditional, or
    // every play would restart from zero.
    let app = seeded_app();
    let parked = app.transport_seek(400.0);
    assert_eq!(400.0, parked.playhead_ms);

    let t = app.transport_play();

    assert_eq!(400.0, t.playhead_ms, "mid-timeline play must not rewind");
}


#[test]
fn transport_play_while_running_is_idempotent_and_keeps_the_live_position() {
    let app = seeded_app();
    app.preview_configure(true, 320, 240);
    app.transport_seek(400.0);
    let started = play_and_promote(&app);
    assert!(started.playing);

    let (_, advanced) = app.transport_tick(500.0);
    assert!(advanced.playhead_ms > 400.0);
    let generation = app.preview_generation.load(Ordering::Acquire);
    let sequence = advanced.sequence;

    let repeated = app.transport_play();

    assert!(repeated.playing);
    assert_eq!(sequence, repeated.sequence, "redundant Play must not create a transport transition");
    assert!(
        repeated.playhead_ms >= advanced.playhead_ms - 1.0,
        "redundant Play must not rewind the live clock position"
    );
    assert_eq!(generation, app.preview_generation.load(Ordering::Acquire));
    assert!(app.playback_preroll.lock().is_none(), "running playback must not arm another preroll");
}


#[test]
fn transport_play_arms_a_preroll_behind_preview() {
    // With the native preview enabled, play must NOT anchor the engine or
    // flip the store to playing: it arms a preroll request whose identity
    // (generation captured AFTER the hand-off bump, snapshot revision)
    // is exactly what the preroll loop and the render worker will
    // coordinate on.
    let app = seeded_app();
    app.preview_configure(true, 320, 240);
    app.transport_seek(250.0);

    let t = app.transport_play();

    assert!(!t.playing, "pre-roll holds the transport before a frame");
    let ui = app.store.lock().project.ui.clone();
    assert!(!ui.is_playing, "store must not mirror playing on arm");
    assert_eq!(
        250.0, ui.playhead_time,
        "the store playhead moves to the start position on arm"
    );
    let armed = app
        .playback_preroll
        .lock()
        .as_ref()
        .cloned()
        .expect("play must arm a preroll when preview is enabled");
    assert_eq!(250.0, armed.time_ms);
    assert_eq!(
        app.preview_generation.load(Ordering::Acquire),
        armed.generation,
        "armed generation is the bumped one, not the pre-bump value"
    );
    assert_eq!(
        app.preview_snapshot.revision(),
        armed.revision,
        "armed revision is the snapshot revision at arm time"
    );
}


#[test]
fn transport_play_arms_from_zero_when_parked_at_the_end() {
    // The arm must replicate the engine's restart-at-end rule: playing
    // from the end boundary rewinds to 0, so the preroll renders frame 0.
    let app = seeded_app();
    app.preview_configure(true, 320, 240);
    let end = content_end(&app);
    app.transport_seek(end);

    app.transport_play();

    let armed = app
        .playback_preroll
        .lock()
        .as_ref()
        .cloned()
        .expect("play at the end must arm frame 0");
    assert_eq!(0.0, armed.time_ms);
}


#[test]
fn transport_play_without_preview_keeps_the_immediate_contract() {
    // Preview DISABLED: no preroll machinery — the historical behavior
    // (engine anchored, store flipped, nothing armed) is unchanged.
    let app = seeded_app();
    app.preview_configure(false, 320, 240);
    app.transport_seek(250.0);

    let t = app.transport_play();

    assert!(t.playing, "legacy play starts immediately");
    assert!(app.playback_preroll.lock().is_none(), "nothing armed");
    let ui = app.store.lock().project.ui.clone();
    assert!(ui.is_playing);
}


#[test]
fn playback_preroll_promotes_to_the_full_play_contract() {
    // Promotion IS `transport_play_prepared`: engine anchored at the
    // armed position, store mirrors playing + playhead, audio playing,
    // and the armed slot is consumed.
    let app = seeded_app();
    app.preview_configure(true, 320, 240);
    app.transport_seek(400.0);
    let t = app.transport_play();
    assert!(!t.playing);
    let armed = app.playback_preroll.lock().as_ref().cloned().expect("armed");

    app.promote_playback_preroll(&armed, content_upper_ms(&app));

    let engine = app.playback.lock().transport;
    assert!(engine.playing, "promotion starts the engine");
    assert_eq!(
        400.0, engine.playhead_ms,
        "promotion anchors at the armed position"
    );
    let ui = app.store.lock().project.ui.clone();
    assert!(ui.is_playing, "store must mirror playing=true");
    assert!(
        (ui.playhead_time - 400.0).abs() < 1e-6,
        "store must mirror the anchor position, got {}",
        ui.playhead_time
    );
    // NOTE: the audio sink contract is covered by the pre-existing
    // `seeded_app_with_sound` transport tests; a soundless seeded app has
    // no active device, so `is_playing()` stays false here by design.
    assert!(app.playback_preroll.lock().is_none(), "slot consumed");
}


#[test]
fn playback_preroll_promotes_only_the_armed_request() {
    // A promotion attempt for a request that is no longer armed (its
    // slot was replaced or dropped by an intervening transition) must
    // leave the transport untouched.
    let app = seeded_app();
    app.preview_configure(true, 320, 240);
    app.transport_seek(300.0);
    app.transport_play();
    let armed = app.playback_preroll.lock().as_ref().cloned().expect("armed");
    *app.playback_preroll.lock() = None; // abandoned by an intervening pause

    app.promote_playback_preroll(&armed, content_upper_ms(&app));

    assert!(
        !app.playback.lock().transport.playing,
        "a stale promotion must not start the engine"
    );
}


#[test]
fn playback_preroll_abandons_when_the_generation_moves() {
    // The preroll loop's first duty: when the armed identity is stale (a
    // pause/seek/newer hand-off bumped the generation), the arm is
    // dropped cleanly and NOTHING starts.
    let app = seeded_app();
    app.preview_configure(true, 320, 240);
    app.transport_seek(100.0);
    let t = app.transport_play();
    assert!(!t.playing);
    let armed = app.playback_preroll.lock().as_ref().cloned().expect("armed");

    app.transport_pause(); // bumps the preview generation

    let mutation = app.playback_preroll.lock().clone();
    assert!(mutation.is_none(), "arm dropped");
    // NOTE: `run_playback_preroll` is exercised end-to-end in the
    // forced-start test below; the assertion above pins the discard
    // path it calls into.
    assert!(!app.playback.lock().transport.playing);
}


#[test]
fn playback_preroll_forces_start_after_the_bounded_wait() {
    // No render worker is running in this test, so no frame can ever be
    // published into the ring — the preroll MUST still start the play
    // once PREROLL_MAX_WAIT elapses. Bounded latency, never a deadlock.
    let app = seeded_app();
    app.preview_configure(true, 320, 240);
    app.transport_seek(200.0);
    let t = app.transport_play();
    assert!(!t.playing);
    let armed = app.playback_preroll.lock().as_ref().cloned().expect("armed");

    let t0 = std::time::Instant::now();
    run_playback_preroll(&app, &armed);
    let waited = t0.elapsed();

    let engine = app.playback.lock().transport;
    assert!(
        engine.playing,
        "fallback must start the transport when no frame arrives"
    );
    assert_eq!(200.0, engine.playhead_ms);
    assert!(
        waited >= PREROLL_MAX_WAIT,
        "the fallback must honor the bound, waited {:?}",
        waited
    );
    assert!(
        waited < PREROLL_MAX_WAIT + std::time::Duration::from_millis(250),
        "the fallback must fire promptly after the bound, waited {:?}",
        waited
    );
    assert!(app.playback_preroll.lock().is_none(), "slot consumed");
}

#[test]
fn live_and_still_cancellation_tokens_are_independent() {
    use std::sync::atomic::Ordering;
    let state = AppState::new();
    let live = state.live_cancel_flag();
    let still = state.preview_cancel_flag();
    assert!(!live.load(Ordering::Acquire));
    assert!(!still.load(Ordering::Acquire));

    state.cancel_still_render();
    assert!(still.load(Ordering::Acquire), "still token cancelled");
    assert!(!live.load(Ordering::Acquire), "live token must not be cancelled");

    state.bump_preview_generation();
    let newer_live = state.live_cancel_flag();
    assert!(live.load(Ordering::Acquire), "older live token cancelled");
    assert!(!newer_live.load(Ordering::Acquire), "new live token clean");
    assert!(still.load(Ordering::Acquire), "still token unchanged by live bump");
}

#[test]
fn a_new_still_supersedes_only_the_old_still_token() {
    let app = seeded_app();
    let previous = app.preview_cancel_flag();
    let live = app.live_cancel_flag();
    app.render_frame_png(0.0, 64, 36, None, None)
        .expect("still render must succeed");
    assert!(previous.load(Ordering::Acquire), "old still token cancelled");
    assert!(!live.load(Ordering::Acquire), "live token untouched");
    let current = app.preview_cancel_flag();
    assert!(!Arc::ptr_eq(&previous, &current));
    assert!(!current.load(Ordering::Acquire), "new still token starts clean");
}

#[test]
fn publish_gate_serializes_generation_transitions() {
    let app = Arc::new(seeded_app());
    let gate = app.publish_gate.lock();
    let done = Arc::new(AtomicBool::new(false));
    let seen = done.clone();
    let worker_app = app.clone();
    let thread = std::thread::spawn(move || {
        worker_app.bump_preview_generation();
        seen.store(true, Ordering::Release);
    });
    std::thread::sleep(std::time::Duration::from_millis(25));
    assert!(!done.load(Ordering::Acquire), "bump must wait for the publish gate");
    drop(gate);
    thread.join().unwrap();
    assert!(done.load(Ordering::Acquire));
}

#[test]
fn still_generation_bump_invalidates_armed_preroll() {
    let state = AppState::new();
    let request = PlaybackPreroll {
        generation: 1,
        revision: 1,
        time_ms: 0.0,
        fps: octavius_core::time::FrameRate::FPS_30,
        started: std::time::Instant::now(),
    };
    *state.playback_preroll.lock() = Some(request.clone());
    let generation = state.preview_generation.load(std::sync::atomic::Ordering::Acquire);
    state.bump_still_generation();
    assert_eq!(
        state.preview_generation.load(std::sync::atomic::Ordering::Acquire),
        generation + 1
    );
    assert!(state.playback_preroll.lock().is_none());
}

#[test]
fn typed_decode_config_is_applied_before_decode() {
    use ner_decoder::{FrameProvider, PreviewDecodeConfig};
    struct StubProvider(std::sync::Mutex<PreviewDecodeConfig>);
    impl FrameProvider for StubProvider {
        fn dimensions(&self) -> (u32, u32) { (3840, 2160) }
        fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
            anyhow::bail!("stub provider")
        }
        fn set_decode_config(&self, config: PreviewDecodeConfig) {
            *self.0.lock().unwrap() = config;
        }
        fn decode_config(&self) -> PreviewDecodeConfig { *self.0.lock().unwrap() }
    }
    let shared: std::sync::Arc<dyn FrameProvider> = std::sync::Arc::new(StubProvider(
        std::sync::Mutex::new(ner_decoder::preview_decode_config()),
    ));
    let providers: HashMap<String, std::sync::Arc<dyn FrameProvider>> =
        HashMap::from([("clip".to_string(), shared.clone())]);
    AppState::apply_decode_config(&providers, PreviewDecodeConfig::with_edge(640));
    assert_eq!(shared.decode_config().max_edge, 640);

    let cache = crate::media_providers::MediaProviderCache::new(std::path::PathBuf::from("."));
    cache.set_decode_config(PreviewDecodeConfig::with_edge(960));
    assert_eq!(cache.decode_config().max_edge, 960);

    // The provider-open path must stamp the typed config before first decode.
    let slots = include_str!("../media_providers/slots.rs");
    assert!(slots.contains("provider.set_decode_config(decode_config)"));
}

#[test]
fn publish_time_rejects_stale_generation_and_revision() {
    use crate::preview_loop::delivery::publish_identity_is_current;
    assert!(publish_identity_is_current(4, 9, 4, 9));
    assert!(!publish_identity_is_current(3, 9, 4, 9));
    assert!(!publish_identity_is_current(4, 8, 4, 9));
    assert!(!publish_identity_is_current(3, 8, 4, 9));
}


