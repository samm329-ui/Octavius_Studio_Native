//! Domain module: audio.rs

use crate::*;

#[path = "waveform_store.rs"]
mod waveform_store;

// Open only the installed program session's device, after retiring the old
// session. Opening happens on the audio owner thread and never waits here.
fn prepare_current_audio_output(state: &AppState) {
    if let Some(session) = state.audio_session.lock().as_mut() {
        if let Err(error) = session.prepare_output() {
            tracing::warn!(target: "native_preview", %error, "audio output pre-open failed");
        }
    }
}

/// Invalidate installed and preparing program sessions after a project switch.
pub(crate) fn invalidate_program_audio(state: &AppState) {
    let previous = {
        let _transition = state.transport_gate.lock();
        state.audio_session_epoch.fetch_add(1, Ordering::AcqRel);
        *state.audio_session_owner.lock() = None;
        let mut slot = state.audio_session.lock();
        if let Some(session) = slot.as_mut() { session.pause(); }
        slot.take()
    };
    drop(previous);
}

fn validate_audio_owner(state: &AppState) -> Result<(), String> {
    let store = state.store.lock();
    let owner = state.audio_session_owner.lock();
    match owner.as_ref() {
        Some((id, epoch, revision, _)) if *id == store.project.id
            && *epoch == store.epoch() && *revision == store.audio_revision() => Ok(()),
        _ => Err("AUDIO_SESSION_STALE_OR_UNAVAILABLE".into()),
    }
}

// Called while holding transport_gate, which also guards installation and retirement.
fn validate_audio_parameter_owner(state: &AppState, token: &str) -> Result<(), String> {
    validate_audio_owner(state)?;
    let owner = state.audio_session_owner.lock();
    match owner.as_ref() {
        Some((_, _, _, installed)) if installed.to_string() == token => Ok(()),
        _ => Err("AUDIO_SESSION_STALE_OR_UNAVAILABLE".into()),
    }
}

#[cfg(test)]
mod parameter_owner_tests {
    use super::*;

    #[test]
    fn parameter_updates_reject_retired_sessions_and_replaced_projects() {
        let state = AppState::new();
        let token = uuid::Uuid::new_v4();
        let (id, epoch, revision, project) = {
            let store = state.store.lock();
            (store.project.id.clone(), store.epoch(), store.audio_revision(), store.project.clone())
        };
        *state.audio_session_owner.lock() = Some((id, epoch, revision, token));
        assert!(validate_audio_parameter_owner(&state, &token.to_string()).is_ok());
        assert!(validate_audio_parameter_owner(&state, &uuid::Uuid::new_v4().to_string()).is_err());
        state.store.lock().replace_project(project);
        assert!(validate_audio_parameter_owner(&state, &token.to_string()).is_err());
    }
}

// ---------------------------------------------------------------------------
// Native audio sink ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â Phase 10.
//
// The device sink (`CpalSink`, behind the `audio-device` feature) renders the
// whole project's mixed PCM once via `ner_audio::AudioMixer` and streams it
// through cpal in real time. Device ownership + wall-clock A/V sync are the
// deferred manual verification gate (real hardware); all headless-relevant
// logic (render length, seek math, volume scaling, end-of-buffer silence) is
// unit-tested in the crate. These commands are the UI seam; the sink is a
// `NullSink` (silent) when the feature is off, so the build stays headless-safe.
// ---------------------------------------------------------------------------

/// Render + load the current project's mixed audio into the sink.
///
/// `assets_dir` is the base the mixer resolves clip `src` filenames against.
///
/// SOURCE RESOLUTION: the mixer joins `src` against `assets_dir`
/// (`Path::join`), which only works for a plain path. A clip whose `src` is a
/// Tauri asset-protocol URL ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â what the shell writes so the webview can load it
/// ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â would silently fail to resolve and the clip would play silent. So every
/// `src` is first put through the SAME resolver the preview providers use
/// (`octavius_media::resolve_media_source`) and rewritten to an absolute path.
/// One interpretation of `details.src` for both consumers, which is the only
/// way "renders but is silent" cannot happen.
///
/// Best-effort: on any error the sink stays silent and playback continues
/// without audio.
// THE MIX RENDER MUST NOT RUN ON THE TAURI MAIN THREAD.
//
// A SYNC `#[tauri::command]` runs ON THE MAIN THREAD (an `async fn` command is
// spawned onto the async runtime instead — `tauri::ipc` calls
// `crate::async_runtime::spawn` for it). That matters here because:
//
//   1. `load()` renders the WHOLE PROJECT's audio into one PCM buffer before
//      any sample can be played. For the captured 18.22 s project that is
//      1 748 944 samples and ~2.6 s of CPU.
//   2. The preview delivers pixels through `with_webview`, which (wry 0.55.1,
//      `dispatch_handler`) POSTS a message to the HOST WINDOW and runs the
//      closure on that window's thread — the Tauri main thread. If the main
//      thread is busy, the closure never runs, the sink's 100 ms
//      `SHARED_POST_TIMEOUT` expires, and the frame falls back to PNG.
//   3. So a synchronous audio load STARVES THE PRESENTATION PATH: the
//      captured session shows exactly that — "shared-buffer post failed; using
//      PNG fallback ... error=shared presentation post timed out" landing
//      INSIDE the audio-load window (play armed 17:07:59.010, mix completed
//      17:08:01.625, post timed out 17:07:59.887).
//
// The fix is to take the render off the main thread. The wire shape is
// unchanged (same command name, same argument), so the TS contract tests and
// the bridge-wiring gate are unaffected.
#[tauri::command]
pub(crate) async fn octavius_audio_load(state: State<'_, AppState>, assets_dir: String) -> Result<(), String> {
    let generation = state.audio_session_epoch.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    let (project_epoch, audio_revision) = {
        let store = state.store.lock();
        (store.epoch(), store.audio_revision())
    };
    let mds_span = crate::mds::begin_span(
        octavius_mds::schema::EventKind::Command,
        octavius_mds::schema::Subsystem::PbAudio,
        "audio_load",
        None,
        None,
    )
    .map(|s| s.with_ids(format!("assets_dir:{assets_dir}"), String::new()));
    let (project, dir, report) = resolve_project_media(&state, &assets_dir)?;
    // Publish the report BEFORE loading, so a mixer failure and a resolution
    // failure are distinguishable from one another at the call site.
    let project_id = project.id.clone();
    crate::resource_telemetry::log_memory_boundary("audio_session_create:before");
    // PRA-08-FU1 Phase A: priority preparation around the parked playhead;
    // remaining clips prepare in the background (see AudioSession::create_at).
    let clip_count = project.clips.len();
    let priority_ms = project.ui.playhead_time;
    let session = tauri::async_runtime::spawn_blocking(move || {
        let _mds_lease = if crate::mds::fast_active() {
            Some(crate::mds::begin_work(
                octavius_mds::activity::RuntimeWorkKind::Audio,
            ))
        } else {
            None
        };
        crate::resource_telemetry::log_memory_boundary("audio_session_create:worker_enter");
        let result =
            octavius_playback::audio_session::AudioSession::create_at(&project, &dir, priority_ms);
        crate::resource_telemetry::log_memory_boundary("audio_session_create:worker_exit");
        result
    })
    .await
    .map_err(|e| format!("audio session create task failed: {e}"))?
    .map_err(|e| format!("audio session create failed: {e:#}"))?;
    let previous = {
        let _transition = state.transport_gate.lock();
        let store = state.store.lock();
        if state.audio_session_epoch.load(Ordering::Acquire) != generation
            || store.epoch() != project_epoch || store.project.id != project_id
            || store.audio_revision() != audio_revision {
            return Err("audio session creation superseded".into());
        }
        *state.audio_session_owner.lock() = Some((project_id, project_epoch, audio_revision, uuid::Uuid::new_v4()));
        *state.audio_sources.lock() = report;
        state.audio_session.lock().replace(session)
    };
    drop(previous);
    prepare_current_audio_output(&state);
    crate::resource_telemetry::log_memory_boundary("audio_session_create:after");
    if let Some(s) = mds_span {
        s.with_detail(format!("clips={clip_count}")).finish_ok();
    }
    Ok(())
}

/// Resolve every media clip's source to a REAL FILE through the shared native
/// resolver, rewriting `details.src` on the returned project, and return the
/// per-clip report plus the assets base.
///
/// Shared by the legacy sink load and the native audio session create so both
/// consume exactly ONE interpretation of `details.src`: nativePath first, then
/// the src round trip, then the stored file NAME inside THIS project's assets
/// directory (project-scoped). The report is what makes "renders but is silent"
/// attributable per clip instead of a silent zero-length mix.
pub(crate) fn resolve_project_media(
    state: &AppState,
    assets_dir: &str,
) -> Result<(octavius_core::model::Project, PathBuf, Vec<AudioSourceReport>), String> {
    // Phase 0: an empty `assets_dir` means the active project's asset
    // directory, not the process working directory.
    let dir = if assets_dir.is_empty() {
        state.sync_project_assets()?
    } else {
        PathBuf::from(assets_dir)
    };
    let mut project = {
        let s = state.store.lock();
        s.project.clone()
    };
    // Pass 1 (immutable): resolve every media clip to a REAL FILE,
    // PROJECT-SCOPED. The resolution needs `&project`; the rewrite below needs
    // `&mut project`, so the two cannot be the same pass.
    let mut resolved_sources: Vec<(String, Result<PathBuf, String>)> = Vec::new();
    for clip in project.clips.values() {
        // Only media clips carry a file reference; text/shape clips do not
        // and must not be reported as failures.
        let is_media = matches!(
            clip.clip_type,
            ClipType::Video | ClipType::Audio | ClipType::Image
        );
        if !is_media {
            continue;
        }
        let outcome = media_providers::resolve_clip_asset_in_project(&project, clip, &dir)
            .map_err(|e| e.to_string());
        resolved_sources.push((clip.id.clone(), outcome));
    }

    // Pass 2 (mutable): apply the resolved paths and record what happened.
    let mut report: Vec<AudioSourceReport> = Vec::new();
    for (clip_id, outcome) in resolved_sources {
        let Some(clip) = project.clips.get_mut(&clip_id) else {
            continue;
        };
        match outcome {
            Ok(path) => {
                let rewritten = path.to_string_lossy().into_owned();
                if let Some(obj) = clip.details.as_object_mut() {
                    obj.insert(
                        "src".to_string(),
                        serde_json::Value::String(rewritten.clone()),
                    );
                }
                report.push(AudioSourceReport {
                    clip_id,
                    resolved: true,
                    via: "project-scoped".to_string(),
                    reference: String::new(),
                    path: Some(rewritten),
                    reason: None,
                });
            }
            Err(reason) => {
                // A refused source is REPORTED, never substituted: the mixer
                // must not silently play a different file.
                report.push(AudioSourceReport {
                    clip_id,
                    resolved: false,
                    via: "refused".to_string(),
                    reference: String::new(),
                    path: None,
                    reason: Some(reason),
                });
            }
        }
    }
    Ok((project, dir, report))
}

// ---------------------------------------------------------------------------
// Native audio SESSION (audio-effect migration, Milestone 1).
//
// The session is the Rust-authoritative playback primitive: per-clip decoded
// PCM + per-clip rack, mixed through one shared cpal output lifecycle. It never
// re-renders the whole project for a transport action or a live effect change.
// These commands are additive — the legacy `octavius_audio_*` sink above is
// untouched, and no TypeScript DSP path is changed or disabled.
// ---------------------------------------------------------------------------

/// Summary of a freshly created native audio session.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSessionInfo {
    pub session_token: String,
    /// Audible clip slots registered (muted / unresolvable-at-create clips
    /// are skipped). PRA-08-FU1 Phase A: includes pending/failed slots.
    pub clip_count: usize,
    /// Playable timeline length in milliseconds.
    pub duration_ms: f64,
    /// PRA-08-FU1 Phase A: clips ready at install time.
    pub ready_clips: usize,
    /// PRA-08-FU1 Phase A: clips still preparing in the background.
    pub pending_clips: usize,
    /// PRA-08-FU1 Phase A: clips failed at install time (background
    /// failures land here later via `octavius_audio_session_prep_stats`).
    pub failed_clips: usize,
}

/// Stage 0 instrumentation: one read-only observation of the live session at
/// a user-visible command boundary. This deliberately reuses the existing
/// stats/readiness snapshot instead of adding a second diagnostics store.
fn record_audio_session_point(
    op: &'static str,
    session: &octavius_playback::audio_session::AudioSession,
    prefix: &str,
) {
    if !crate::mds::fast_active() {
        return;
    }
    let stats = session.stream_stats();
    let detail = format!(
        "{prefix} playing={} playhead_ms={:.1} plan_generation={} \
         playhead_audio_frame={} playhead_audio_targets={} playhead_audio_ready={} \
         prep_ready_clips={} prep_pending_clips={} prep_failed_clips={} \
         prep_current_clip={} window_ready={} window_pending={} window_evicted={} \
         window_failed={} window_total={} window_evictions={} \
         retained_window_bytes={} window_budget_bytes={} prep_cancellations={} \
         last_window_prep_ms={:.2} underruns={} underrun_autopaused={} \
         device_status={} rerenders_in_flight={}",
        session.is_playing(),
        session.playhead_ms(),
        stats.plan_generation,
        stats.playhead_audio_frame,
        stats.playhead_audio_targets,
        stats.playhead_audio_ready,
        stats.prep_ready_clips,
        stats.prep_pending_clips,
        stats.prep_failed_clips,
        stats.prep_current_clip.as_deref().unwrap_or("-"),
        stats.window_ready,
        stats.window_pending,
        stats.window_evicted,
        stats.window_failed,
        stats.window_total,
        stats.window_evictions,
        stats.retained_window_bytes,
        stats.window_budget_bytes,
        stats.prep_cancellations,
        stats.last_window_prep_ms,
        stats.underruns,
        stats.underrun_autopaused,
        stats.device_status,
        stats.rerenders_in_flight,
    );
    crate::mds::record_point(
        octavius_mds::schema::EventKind::Point,
        octavius_mds::schema::Subsystem::PbAudio,
        op,
        Some(detail),
    );
}

/// Create (or replace) the native audio session for the active project.
/// Decodes + racks every audible clip once. Opens no device until play.
#[tauri::command]
pub(crate) async fn octavius_audio_session_create(
    state: State<'_, AppState>,
    assets_dir: String,
    follow_transport: Option<bool>,
) -> Result<AudioSessionInfo, String> {
    // TEMP DIAGNOSTIC: phase clock for the session-create breakdown.
    let diag_t0 = std::time::Instant::now();
    let epoch = state.audio_session_epoch.fetch_add(1, Ordering::AcqRel);
    // Decode runs on a blocking worker. Stamp the transport generation now so
    // a session installed after a newer play/seek/stop cannot arm from the
    // stale intent that started the create.
    let audio_seq = state.audio_transition_seq.load(Ordering::Acquire);
    // Audio-plan structure watermark at the start of preparation. A
    // structural edit while the session decodes must not install the now
    // stale mix; continuous parameter edits intentionally do not move this.
    let (audio_revision, project_epoch) = {
        let store = state.store.lock();
        (store.audio_revision(), store.epoch())
    };
    let (project, dir, report) = resolve_project_media(&state, &assets_dir)?;
    let diag_resolve = diag_t0.elapsed();
    let project_id = project.id.clone();
    // PRA-08-FU1 Phase A: prepare around the live transport position when
    // playing, else the parked playhead. The session installs as soon as
    // the priority region is ready; the rest prepares in the background.
    let priority_ms = {
        let upper = select_duration(&project);
        let playback = state.playback.lock();
        if playback.transport.playing {
            playback.current_playhead_ms(upper)
        } else {
            project.ui.playhead_time
        }
    };
    let mut session = tauri::async_runtime::spawn_blocking(move || {
        octavius_playback::audio_session::AudioSession::create_at(&project, &dir, priority_ms)
    })
    .await
    .map_err(|e| format!("audio session worker failed: {e}"))?
    .map_err(|e| format!("audio session create failed: {e:#}"))?;
    let diag_create = diag_t0.elapsed();
    // PRA-08-FU1 Phase B: initialize worker conversion at the live
    // transport rate (a project restored at 2x must not start at 1x).
    {
        let rate_now = state.playback.lock().transport.playback_rate;
        session.set_playback_rate(rate_now);
    }
    let diag_rate = diag_t0.elapsed();
    let prep_at_install = session.prep_readiness();
    let session_token = uuid::Uuid::new_v4();
    let info = AudioSessionInfo {
        session_token: session_token.to_string(),
        clip_count: session.clip_count(),
        duration_ms: session.duration_ms(),
        ready_clips: prep_at_install.ready_clips,
        pending_clips: prep_at_install.pending_clips,
        failed_clips: prep_at_install.failed_clips,
    };
    let previous = {
        let _transition = state.transport_gate.lock();
        if state.audio_session_epoch.load(Ordering::Acquire) != epoch.wrapping_add(1) {
            return Err("audio session creation superseded".into());
        }
        let (upper, parked_ms) = {
            let store = state.store.lock();
            if store.project.id != project_id || store.epoch() != project_epoch {
                return Err("audio session superseded by a project change".into());
            }
            if store.audio_revision() != audio_revision {
                return Err(
                    "audio session superseded by a structural audio change".into(),
                );
            }
            (select_duration(&store.project), store.project.ui.playhead_time)
        };
        let mut slot = state.audio_session.lock();
        if let Some(previous) = slot.as_mut() {
            previous.pause();
        }
        // Generation check: a transport transition landed during decode. The
        // caller's `follow_transport` intent and the store playhead are both
        // stale in that case; re-derive the cursor from live transport truth.
        let transitioned_during_create =
            state.audio_transition_seq.load(Ordering::Acquire) != audio_seq;
        // A prewarm may start after Play was issued (including during preroll,
        // before `transport.playing` flips true) and before a session existed.
        // Adopt either a playing transport or an armed preroll at installation,
        // or the clock can see a parked, non-buffering session and miss audio.
        let preroll_start_ms = state.playback_preroll.lock().as_ref().map(|p| p.time_ms);
        let playback = state.playback.lock();
        let time_ms = playback.current_playhead_ms(upper);
        if playback.transport.playing && time_ms < upper {
            crate::state::transport::arm_audio_session_if_ready(&mut session, time_ms);
        } else if let Some(start_ms) = preroll_start_ms.filter(|&ms| ms < upper) {
            crate::state::transport::arm_audio_session_if_ready(&mut session, start_ms);
        } else if follow_transport.unwrap_or(false) || transitioned_during_create {
            session.seek_ms(time_ms);
        } else {
            session.seek_ms(parked_ms);
        }
        drop(playback);
        *state.audio_sources.lock() = report;
        *state.audio_session_owner.lock() = Some((project_id, project_epoch, audio_revision, session_token));
        slot.replace(session)
    };
    drop(previous);
    prepare_current_audio_output(&state);
    let diag_install = diag_t0.elapsed();
    tracing::info!(
        target: "native_preview",
        subsystem = "audio_diag",
        resolve_us = diag_resolve.as_micros() as u64,
        create_us = (diag_create - diag_resolve).as_micros() as u64,
        rate_us = (diag_rate - diag_create).as_micros() as u64,
        install_us = (diag_install - diag_rate).as_micros() as u64,
        total_us = diag_install.as_micros() as u64,
        "[DIAG] audio.session.phases"
    );
    tracing::info!(
        target: "native_preview",
        clip_count = info.clip_count,
        duration_ms = info.duration_ms,
        "[NATIVE-PREVIEW][AUDIO] session created",
    );
    crate::mds::record_point(
        octavius_mds::schema::EventKind::Lifecycle,
        octavius_mds::schema::Subsystem::PbAudio,
        "audio.session.create",
        Some(format!(
            "resolve_us={} create_us={} rate_us={} install_us={} total_us={} \
             clip_count={} duration_ms={:.1} ready_clips={} pending_clips={} failed_clips={} \
             window_total={} window_ready={} window_pending={} window_evicted={} \
             window_failed={} retained_window_bytes={} window_budget_bytes={}",
            diag_resolve.as_micros() as u64,
            (diag_create - diag_resolve).as_micros() as u64,
            (diag_rate - diag_create).as_micros() as u64,
            (diag_install - diag_rate).as_micros() as u64,
            diag_install.as_micros() as u64,
            info.clip_count,
            info.duration_ms,
            prep_at_install.ready_clips,
            prep_at_install.pending_clips,
            prep_at_install.failed_clips,
            prep_at_install.window_total,
            prep_at_install.window_ready,
            prep_at_install.window_pending,
            prep_at_install.window_evicted,
            prep_at_install.window_failed,
            prep_at_install.retained_window_bytes,
            prep_at_install.window_budget_bytes,
        )),
    );
    Ok(info)
}

/// Start (or resume) the native audio session.
#[tauri::command]
pub(crate) async fn octavius_audio_session_play(
    state: State<'_, AppState>,
    follow_transport: Option<bool>,
) -> Result<String, String> {
    let _transition = state.transport_gate.lock();
    validate_audio_owner(&state)?;
    let target = if follow_transport.unwrap_or(false) {
        let upper = crate::content_upper_ms(&state);
        let playback = state.playback.lock();
        if !playback.transport.playing {
            return Err("AUDIO_PLAY_SUPERSEDED".to_string());
        }
        Some(playback.current_playhead_ms(upper))
    } else {
        None
    };
    let mut slot = state.audio_session.lock();
    let session = slot.as_mut().ok_or_else(|| "AUDIO_SESSION_UNAVAILABLE".to_string())?;
    {
        // PRA-08-FU1 Phase B: never play at a stale conversion rate.
        let rate_now = state.playback.lock().transport.playback_rate;
        session.set_playback_rate(rate_now);
        let at_ms = target.unwrap_or_else(|| session.playhead_ms());
        let armed = crate::state::transport::arm_audio_session_if_ready(session, at_ms);
        record_audio_session_point(
            "audio.session.play",
            session,
            &format!(
                "target_ms={} follow_transport={}",
                target.map(|ms| format!("{ms:.1}")).unwrap_or_else(|| "-".into()),
                follow_transport.unwrap_or(false),
            ),
        );
        return Ok(if armed { "armed" } else { "buffering" }.into());
    }
}

/// Park the native audio session (device keeps running, emits silence).
#[tauri::command]
pub(crate) async fn octavius_audio_session_pause(state: State<'_, AppState>) -> Result<String, String> {
    // Serialize with transport transitions. A bare session pause could park a
    // session that a concurrent seek/play had just armed.
    let _transition = state.transport_gate.lock();
    let mut slot = state.audio_session.lock();
    let Some(session) = slot.as_mut() else { return Ok("no-session".into()); };
    let was_playing = session.is_playing();
    session.pause();
    Ok(if was_playing { "paused" } else { "already-paused" }.into())
}

/// Seek the session to an absolute playhead (ms). Repositions the cursor only.
#[tauri::command]
pub(crate) async fn octavius_audio_session_seek(
    state: State<'_, AppState>,
    time_ms: f64,
) -> Result<(), String> {
    if !time_ms.is_finite() || time_ms < 0.0 {
        return Err("INVALID_AUDIO_SEEK".to_string());
    }
    // Same transport fence as pause/play; an out-of-order seek must not move
    // the cursor of a session that a newer transition already re-armed.
    let _transition = state.transport_gate.lock();
    validate_audio_owner(&state)?;
    let mut slot = state.audio_session.lock();
    let session = slot.as_mut().ok_or_else(|| "AUDIO_SESSION_UNAVAILABLE".to_string())?;
    {
        session.seek_ms(time_ms);
        record_audio_session_point(
            "audio.session.seek",
            session,
            &format!("target_ms={time_ms:.1}"),
        );
    }
    Ok(())
}

/// Current session playhead (ms).
#[tauri::command]
pub(crate) async fn octavius_audio_session_playhead(
    state: State<'_, AppState>,
) -> Result<f64, String> {
    Ok(state
        .audio_session
        .lock()
        .as_ref()
        .map(|s| s.playhead_ms())
        .unwrap_or(0.0))
}

/// Whether the session holds audible clips (so the UI can show a meter).
#[tauri::command]
pub(crate) async fn octavius_audio_session_is_active(
    state: State<'_, AppState>,
) -> Result<bool, String> {
    Ok(state
        .audio_session
        .lock()
        .as_ref()
        .map(|s| s.is_active())
        .unwrap_or(false))
}

/// Whether the session transport is armed.
#[tauri::command]
pub(crate) async fn octavius_audio_session_is_playing(
    state: State<'_, AppState>,
) -> Result<bool, String> {
    Ok(state
        .audio_session
        .lock()
        .as_ref()
        .map(|s| s.is_playing())
        .unwrap_or(false))
}

/// Detailed HUD telemetry snapshot of the live audio session.
#[tauri::command]
pub(crate) async fn octavius_audio_session_stats(
    state: State<'_, AppState>,
) -> Result<Option<octavius_playback::audio_session::StreamStats>, String> {
    let guard = state.audio_session.lock();
    Ok(guard.as_ref().map(|s| s.stream_stats()))
}

/// PRA-08-FU1 Phase A: incremental preparation readiness of the live
/// session (per-clip pending/preparing/ready/failed). Observable so a
/// not-yet-prepared clip is never indistinguishable from silence-by-design.
#[tauri::command]
pub(crate) async fn octavius_audio_session_prep_stats(
    state: State<'_, AppState>,
) -> Result<Option<octavius_playback::audio_session::PrepReadiness>, String> {
    let guard = state.audio_session.lock();
    Ok(guard.as_ref().map(|s| s.prep_readiness()))
}

/// Whether a clip (or any clip in the session) is currently re-rendering in Lane B.
#[tauri::command]
pub(crate) async fn octavius_audio_session_is_rerendering(
    state: State<'_, AppState>,
    clip_id: Option<String>,
) -> Result<bool, String> {
    let guard = state.audio_session.lock();
    let Some(session) = guard.as_ref() else {
        return Ok(false);
    };
    if let Some(cid) = clip_id {
        Ok(session.is_clip_rerendering(&cid))
    } else {
        Ok(session.is_rerendering())
    }
}

/// Live-update one effect parameter on one clip WITHOUT rebuilding the mix.
///
/// Accepts a JSON value so a non-numeric (string/enum/boolean) parameter is a
/// TYPED refusal instead of a silent coercion. The `unsupported:` prefix is the
/// machine-readable contract the frontend maps to
/// `NativeAudioUnsupportedError`.
#[tauri::command]
pub(crate) async fn octavius_audio_session_set_effect_param(
    state: State<'_, AppState>,
    session_token: String,
    clip_id: String,
    effect_id: String,
    param: String,
    value: serde_json::Value,
) -> Result<(), String> {
    let numeric = match &value {
        serde_json::Value::Number(n) => n.as_f64().ok_or_else(|| {
            "unsupported:non-numeric-param: value is not a finite number".to_string()
        })?,
        other => {
            return Err(format!(
                "unsupported:non-numeric-param: '{param}' = {other} cannot be live-updated; \
                 only numeric parameters update without a session rebuild"
            ))
        }
    };
    let _transition = state.transport_gate.lock();
    validate_audio_parameter_owner(&state, &session_token)?;
    let mut guard = state.audio_session.lock();
    let Some(session) = guard.as_mut() else {
        return Err("unsupported:no-session: no native audio session is active".to_string());
    };
    session
        .set_effect_param(&clip_id, &effect_id, &param, numeric)
        .map_err(|e| e.to_string())
}

/// Live-update one clip's volume (percent) without rebuilding the mix.
#[tauri::command]
pub(crate) async fn octavius_audio_session_set_clip_volume(
    state: State<'_, AppState>,
    session_token: String,
    clip_id: String,
    volume_pct: f64,
) -> Result<(), String> {
    let _transition = state.transport_gate.lock();
    validate_audio_parameter_owner(&state, &session_token)?;
    let mut guard = state.audio_session.lock();
    let Some(session) = guard.as_mut() else {
        return Err("unsupported:no-session: no native audio session is active".to_string());
    };
    session
        .set_clip_volume(&clip_id, volume_pct)
        .map_err(|e| e.to_string())
}

/// Master session volume (0..1, clamped to 4 by the engine).
#[tauri::command]
pub(crate) async fn octavius_audio_session_set_volume(
    state: State<'_, AppState>,
    volume01: f64,
) -> Result<(), String> {
    let mut guard = state.audio_session.lock();
    let Some(session) = guard.as_mut() else {
        return Err("unsupported:no-session: no native audio session is active".to_string());
    };
    session.set_volume(volume01 as f32);
    Ok(())
}

/// Replace ONE clip's automation (keyframe) tracks and re-render only that
/// clip, without rebuilding the project mix.
///
/// `tracks` is the serialized `Project.keyframes_by_clip[clipId]` map. Both the
/// canonical editor object shape and the legacy bare-array shape are accepted;
/// an empty map clears that clip's automation.
#[tauri::command]
pub(crate) async fn octavius_audio_session_set_clip_keyframes(
    state: State<'_, AppState>,
    session_token: String,
    clip_id: String,
    tracks: std::collections::HashMap<String, serde_json::Value>,
) -> Result<(), String> {
    let _transition = state.transport_gate.lock();
    validate_audio_parameter_owner(&state, &session_token)?;
    let mut guard = state.audio_session.lock();
    let Some(session) = guard.as_mut() else {
        return Err("no native audio session is active".to_string());
    };
    session
        .set_clip_keyframes(&clip_id, &tracks)
        .map_err(|e| e.to_string())
}

/// Live-update one clip's stereo balance in [-1, 1] (0 = center).
#[tauri::command]
pub(crate) async fn octavius_audio_session_set_clip_pan(
    state: State<'_, AppState>,
    session_token: String,
    clip_id: String,
    pan: f64,
) -> Result<(), String> {
    let _transition = state.transport_gate.lock();
    validate_audio_parameter_owner(&state, &session_token)?;
    let mut guard = state.audio_session.lock();
    let Some(session) = guard.as_mut() else {
        return Err("unsupported:no-session: no native audio session is active".to_string());
    };
    session
        .set_clip_pan(&clip_id, pan)
        .map_err(|e| e.to_string())
}

/// Live-update ONE parameter of ONE effect on ONE track's insert chain
/// (the Core Console / track rack). Continuous params slew through the
/// session mailbox like clip params — no session rebuild.
#[tauri::command]
pub(crate) async fn octavius_audio_session_set_track_effect_param(
    state: State<'_, AppState>,
    session_token: String,
    track_id: String,
    effect_id: String,
    param: String,
    value: f64,
) -> Result<(), String> {
    let _transition = state.transport_gate.lock();
    validate_audio_parameter_owner(&state, &session_token)?;
    let mut guard = state.audio_session.lock();
    let Some(session) = guard.as_mut() else {
        return Err("unsupported:no-session: no native audio session is active".to_string());
    };
    session
        .set_track_effect_param(&track_id, &effect_id, &param, value)
        .map_err(|e| e.to_string())
}

/// Replace ONE clip's time-windowed ("range") effect attachments and
/// re-render only that clip, without rebuilding the project mix.
///
/// `range_effects` is the COMPLETE array (never merged); pass `[]` to clear
/// all range processing. Validation is fail-closed: any enabled attachment
/// whose `kind` has no native implementation is refused.
#[tauri::command]
pub(crate) async fn octavius_audio_session_set_clip_range_effects(
    state: State<'_, AppState>,
    session_token: String,
    clip_id: String,
    range_effects: serde_json::Value,
) -> Result<(), String> {
    let _transition = state.transport_gate.lock();
    validate_audio_parameter_owner(&state, &session_token)?;
    let mut guard = state.audio_session.lock();
    let Some(session) = guard.as_mut() else {
        return Err("no native audio session is active".to_string());
    };
    session
        .set_clip_range_effects(&clip_id, &range_effects)
        .map_err(|e| e.to_string())
}

/// Live per-track measurement for meters / the Core Console.
#[tauri::command]
pub(crate) async fn octavius_audio_session_track_tap(
    state: State<'_, AppState>,
    track_id: String,
) -> Result<Option<octavius_playback::audio_session::TrackTap>, String> {
    let guard = state.audio_session.lock();
    let Some(session) = guard.as_ref() else {
        return Ok(None);
    };
    Ok(session.track_tap(&track_id))
}

/// Live measurement of the session mix at the current cursor.
///
/// Read-only: sums already-rendered clip PCM. The frontend meters, scope and
/// analysis drawer read this instead of owning a second Web Audio graph.
/// Resolves `null` when no session exists (native audio unavailable).
#[tauri::command]
pub(crate) async fn octavius_audio_session_tap(
    state: State<'_, AppState>,
    frames: Option<usize>,
    columns: Option<usize>,
    fft_size: Option<usize>,
) -> Result<Option<octavius_playback::audio_session::SessionTap>, String> {
    let guard = state.audio_session.lock();
    let Some(session) = guard.as_ref() else {
        return Ok(None);
    };
    Ok(Some(session.tap(
        frames.unwrap_or(2048),
        columns.unwrap_or(256),
        fft_size.unwrap_or(1024),
    )))
}

/// Pure curve probe for the effect-card graphs. Single authority for the
/// curve math the cards draw — the web UI receives points only and never
/// computes DSP itself. No session state is read or mutated; this is a pure
/// function of (kind, params).
#[tauri::command]
pub(crate) async fn octavius_audio_effect_curve(
    kind: String,
    params: std::collections::HashMap<String, serde_json::Value>,
    x_min: f64,
    x_max: f64,
    points: usize,
) -> Result<Vec<[f64; 2]>, String> {
    ner_audio::probe::effect_curve(&kind, &params, x_min, x_max, points)
}

/// Render one clip's rack (or one candidate effect on it) natively and return
/// the measured peaks/levels — the native replacement for the browser graph's
/// `OfflineAudioContext` preview and for `measureSource`.
#[tauri::command]
pub(crate) async fn octavius_audio_session_clip_preview(
    state: State<'_, AppState>,
    clip_id: String,
    effect: Option<serde_json::Value>,
    columns: Option<usize>,
) -> Result<octavius_playback::audio_session::ClipPreview, String> {
    let parsed: Option<ner_protocol::snapshot::Effect> = match effect {
        None | Some(serde_json::Value::Null) => None,
        Some(value) => Some(
            serde_json::from_value(value)
                .map_err(|e| format!("invalid effect payload: {e}"))?,
        ),
    };
    let guard = state.audio_session.lock();
    let Some(session) = guard.as_ref() else {
        return Err("no native audio session is active".to_string());
    };
    session
        .clip_preview(&clip_id, parsed.as_ref(), columns.unwrap_or(320))
        .map_err(|e| e.to_string())
}

/// Dispose the native audio session (closes the device, frees clip PCM).
#[tauri::command]
pub(crate) async fn octavius_audio_session_dispose(
    state: State<'_, AppState>,
) -> Result<(), String> {
    let previous = {
        let _transition = state.transport_gate.lock();
        state.audio_session_epoch.fetch_add(1, Ordering::AcqRel);
        *state.audio_session_owner.lock() = None;
        state.audio_session.lock().take()
    };
    if let Some(session) = previous {
        session.dispose();
    }
    Ok(())
}

/// Per-clip media resolution outcome from the last `octavius_audio_load`.
///
/// Diagnostic only, and deliberately a separate command: the 403 that made audio
/// silent was visible in the *browser* network log while the native side
/// reported nothing at all. This is the native-side answer to "what src arrived,
/// what did Rust resolve it to, and why not" ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the trace the fix depends on.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSourceReport {
    clip_id: String,
    /// Whether a real file was found.
    resolved: bool,
    /// Which input produced the answer: `nativePath`, `src` or `assets-dir-name`.
    via: String,
    /// The reference as it arrived on the clip.
    reference: String,
    /// The real file the mixer will open, when one was found.
    path: Option<String>,
    /// Why no file was found.
    reason: Option<String>,
}

/// Read the last audio media-resolution report.
#[tauri::command]
pub(crate) fn octavius_audio_diagnose(state: State<'_, AppState>) -> Vec<AudioSourceReport> {
    state.audio_sources.lock().clone()
}

/// Audio bytes for one native-stored clip, for the timeline waveform.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveformBytesView {
    pub base64: String,
    pub mime_type: String,
    pub size_bytes: u64,
}

/// Upper bound for one waveform read: a timeline WAV is seconds long.
/// Anything bigger is a caller bug, not audio ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â and a whole film must never
/// cross IPC as one payload.
pub const WAVEFORM_BYTES_MAX: u64 = 32 * 1024 * 1024;

fn waveform_mime(path: &std::path::Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());
    match ext.as_deref() {
        Some("wav") => "audio/wav",
        Some("mp3") => "audio/mpeg",
        Some("ogg" | "oga") => "audio/ogg",
        Some("flac") => "audio/flac",
        Some("m4a") => "audio/mp4",
        Some("webm") => "audio/webm",
        _ => "application/octet-stream",
    }
}

/// Compact waveform envelope for one native-stored asset.
///
/// The timeline used to ask for the ENTIRE decoded WAV (a 662 s stereo sidecar
/// is ~121 MiB) and decode it again in the WebView. That payload is refused by
/// the IPC cap and makes a long clip show no waveform at all. Rust now owns
/// the decode and the envelope; only a few KiB of `{min,max,peak,rms}` buckets
/// for the requested zoom window cross the bridge.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveformPeaksView {
    pub asset_id: String,
    pub analysis_version: u32,
    pub sample_rate: u32,
    pub duration_secs: f64,
    /// Source time the returned window actually starts at.
    pub start_sec: f64,
    /// Source time the returned window actually ends at.
    pub end_sec: f64,
    pub level: ner_audio::analysis::WaveformLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_level: Option<ner_audio::analysis::channel_waveform::ChannelWaveformLevel>,
    /// `hit` (cached fine envelope) or `generated` (decoded this call).
    pub cache: String,
    /// Cache-owned bytes after this call (PRA-04 accounting; excludes
    /// caller-held `Arc` readers). Observable so memory bound enforcement is
    /// verifiable at runtime, not just in unit tests.
    #[serde(default)]
    pub cache_owned_bytes: u64,
    /// Entries retained by the cache after this call.
    #[serde(default)]
    pub cache_entries: usize,
}

/// Result of the background whole-asset waveform precompute.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveformPrepareView {
    #[serde(default)]
    pub prepared: bool,
    #[serde(default)]
    pub already_cached: bool,
    #[serde(default)]
    pub too_long: bool,
    #[serde(default)]
    pub duration_secs: f64,
    #[serde(default)]
    pub cache_owned_bytes: u64,
    #[serde(default)]
    pub cache_entries: usize,
}

/// One fine envelope cached per asset. Keyed by canonical path + size + mtime
/// so an overwritten sidecar invalidates automatically.
#[derive(Debug, Clone)]
pub(crate) struct CachedWaveformPeaks {
    pub sample_rate: u32,
    /// Source time the first bucket of `fine` starts at (the decoded window).
    pub start_sec: f64,
    /// Total asset duration in seconds, from the container header when known.
    pub duration_secs: f64,
    /// Fine envelope covering ONLY the decoded window, starting at `start_sec`.
    pub fine: ner_audio::analysis::WaveformLevel,
    pub channel_level: Option<ner_audio::analysis::channel_waveform::ChannelWaveformLevel>,
}

type WaveformJobResult = Result<std::sync::Arc<CachedWaveformPeaks>, String>;
type WaveformJobCell = std::sync::Arc<tokio::sync::OnceCell<WaveformJobResult>>;

// Visible requests have reserved capacity independent of idle whole-asset work.
static WAVEFORM_VISIBLE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
static WAVEFORM_BACKGROUND: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
static WAVEFORM_JOBS: std::sync::LazyLock<
    parking_lot::Mutex<std::collections::HashMap<String, WaveformJobCell>>,
> = std::sync::LazyLock::new(Default::default);

struct CancelWaveformOnDrop(tokio_util::sync::CancellationToken);

struct WaveformGenerationGuard<'a> {
    state: &'a AppState,
    key: String,
}

impl Drop for WaveformGenerationGuard<'_> {
    fn drop(&mut self) {
        self.state.waveform_generation.lock().remove(&self.key);
    }
}
impl Drop for CancelWaveformOnDrop {
    fn drop(&mut self) { self.0.cancel(); }
}

async fn visible_waveform_job(
    key: String,
    work: impl FnOnce(tokio_util::sync::CancellationToken) -> Result<CachedWaveformPeaks, String>
        + Send + 'static,
) -> WaveformJobResult {
    let cell = {
        let mut jobs = WAVEFORM_JOBS.lock();
        if let Some(cell) = jobs.get(&key) { cell.clone() } else {
            // Abandoned initializers may leave an uninitialized cell behind.
            jobs.retain(|_, cell| std::sync::Arc::strong_count(cell) > 1);
            if jobs.len() >= 64 { return Err("waveform analysis queue is full".into()); }
            let cell = std::sync::Arc::new(tokio::sync::OnceCell::new());
            jobs.insert(key.clone(), cell.clone());
            cell
        }
    };
    let result = cell.get_or_init(|| async move {
        let permit = tokio::time::timeout(
            std::time::Duration::from_secs(5), WAVEFORM_VISIBLE.acquire(),
        ).await.map_err(|_| "waveform analysis queue timed out".to_string())?
            .map_err(|_| "waveform analysis queue closed".to_string())?;
        let cancel = tokio_util::sync::CancellationToken::new();
        let _guard = CancelWaveformOnDrop(cancel.clone());
        tauri::async_runtime::spawn_blocking(move || {
            let _permit = permit;
            work(cancel).map(std::sync::Arc::new)
        }).await.map_err(|e| format!("waveform worker failed: {e}"))?
    }).await.clone();
    let mut jobs = WAVEFORM_JOBS.lock();
    if jobs.get(&key).is_some_and(|current| std::sync::Arc::ptr_eq(current, &cell)) {
        jobs.remove(&key);
    }
    result
}

/// Slice a cached envelope — usually the whole-asset one — down to the source
/// window requested by the timeline. Returns `None` when the entry does not
/// cover the window, so the caller falls back to a bounded window decode.
/// Frame positions are derived from milliseconds so every viewport request
/// gets the same source alignment regardless of the cache entry's span.
pub(crate) fn slice_cached_waveform_window(
    entry: &CachedWaveformPeaks,
    window_start_ms: i64,
    window_end_ms: i64,
    buckets: usize,
) -> Option<(ner_audio::analysis::WaveformLevel, f64, f64)> {
    let sample_rate = entry.sample_rate.max(1) as f64;
    let full_start_sec = entry.start_sec;
    let full_end_sec = full_start_sec + entry.fine.frames as f64 / sample_rate;
    let full_start_ms = (full_start_sec * 1000.0).floor() as i64;
    let full_end_ms = (full_end_sec * 1000.0).ceil() as i64;
    if window_start_ms < full_start_ms || window_end_ms > full_end_ms {
        return None;
    }
    let start_frame = (((window_start_ms as f64 / 1000.0) - full_start_sec) * sample_rate)
        .round()
        .max(0.0) as usize;
    let end_frame = ((((window_end_ms as f64 / 1000.0) - full_start_sec) * sample_rate)
        .round()
        .max(0.0) as usize)
        .min(entry.fine.frames);
    if end_frame <= start_frame {
        return None;
    }
    let level =
        ner_audio::analysis::waveform::slice_and_merge(&entry.fine, start_frame, end_frame, buckets);
    Some((
        level,
        full_start_sec + start_frame as f64 / sample_rate,
        full_start_sec + end_frame as f64 / sample_rate,
    ))
}

/// Fine buckets per second of source. 662 s at 256/s is ~169k buckets (~2.7
/// MB) — small enough to cache, fine enough that a deep zoom still has signal
/// detail after re-bucketing.
pub(crate) const WAVEFORM_FINE_BUCKETS_PER_SEC: usize = 256;

// ── PRA-04: bounded waveform cache ─────────────────────────────────────
//
// Before: a plain insert-only HashMap. Every distinct (asset, window) ever
// requested stayed resident forever — ~29.5 MB per full-length 2-hour
// envelope (256 buckets/s × 7200 s × 16 B/bucket), unbounded over a session.
//
// Now: a byte-accounted LRU. Accounting charges each entry its actual Vec
// capacity (`buckets.capacity() × size_of::<PeakBucket>()`, 16 B) plus its
// key bytes and struct overhead. Insertion happens under the cache lock, so
// concurrent inserts cannot race past the budget; decoding stays outside
// the lock. Entries are `Arc`-shared: eviction drops only the cache's
// reference, so a waveform already handed to a reader stays valid.
// Oversized single entries (> budget) are returned to their caller but
// never retained.

/// Waveform-cache byte budget for the host RAM tier, mirroring the frame
/// cache tiers in `state::core` (256 MB frame budget on 8 GB hosts).
/// Waveform envelopes are secondary to preview frames, so the waveform
/// budget is a quarter of the frame budget at each tier: 64 MiB on the
/// 8 GB target — enough for two full-length 2-hour envelopes (29.5 MB
/// each) or ~500 typical 32 s windows, at <1% of RAM.
pub(crate) fn waveform_cache_budget_bytes(ram_bytes: u64) -> u64 {
    if ram_bytes >= 14 * 1024 * 1024 * 1024 {
        128 * 1024 * 1024
    } else if ram_bytes >= 7 * 1024 * 1024 * 1024 {
        64 * 1024 * 1024
    } else {
        32 * 1024 * 1024
    }
}

/// Actual cache-owned bytes for one entry: allocated bucket storage
/// (capacity, not length), the key string, and the entry struct itself.
fn cached_entry_bytes(key: &str, entry: &CachedWaveformPeaks) -> u64 {
    let channel_bytes = entry.channel_level.as_ref().map_or(0, |level| {
        let outer = level.buckets.capacity().saturating_mul(std::mem::size_of::<Vec<ner_audio::analysis::channel_waveform::ChannelPeakBucket>>());
        let inner = level.buckets.iter().map(|b| b.capacity().saturating_mul(std::mem::size_of::<ner_audio::analysis::channel_waveform::ChannelPeakBucket>())).sum::<usize>();
        outer.saturating_add(inner) as u64
    });
    (entry.fine.buckets.capacity() as u64)
        .saturating_mul(std::mem::size_of::<ner_audio::analysis::waveform::PeakBucket>() as u64)
        .saturating_add(channel_bytes)
        .saturating_add(key.len() as u64)
        .saturating_add(std::mem::size_of::<CachedWaveformPeaks>() as u64)
}

#[derive(Debug)]
struct WaveformCacheEntry {
    data: std::sync::Arc<CachedWaveformPeaks>,
    bytes: u64,
    last_access: u64,
}

/// Byte-budgeted LRU cache for fine waveform envelopes. All methods take
/// `&mut self` under the caller's single cache mutex, which makes budget
/// accounting race-free by construction.
#[derive(Debug)]
pub(crate) struct WaveformCache {
    budget_bytes: u64,
    owned_bytes: u64,
    seq: u64,
    entries: std::collections::HashMap<String, WaveformCacheEntry>,
}

impl WaveformCache {
    pub(crate) fn new(budget_bytes: u64) -> Self {
        Self {
            budget_bytes,
            owned_bytes: 0,
            seq: 0,
            entries: std::collections::HashMap::new(),
        }
    }

    pub(crate) fn budget_bytes(&self) -> u64 {
        self.budget_bytes
    }

    pub(crate) fn owned_bytes(&self) -> u64 {
        self.owned_bytes
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Look up an entry and stamp it most-recently-used. The returned `Arc`
    /// keeps the envelope alive for the reader even if a later insertion
    /// evicts it from the cache.
    pub(crate) fn get(
        &mut self,
        key: &str,
    ) -> Option<std::sync::Arc<CachedWaveformPeaks>> {
        let seq = next_seq(&mut self.seq);
        let entry = self.entries.get_mut(key)?;
        entry.last_access = seq;
        Some(std::sync::Arc::clone(&entry.data))
    }

    /// Insert (or replace) an entry, evicting least-recently-used entries
    /// until the budget holds. Replacement of the same key first releases
    /// the old entry's bytes, so an identical key never double-counts.
    /// An entry larger than the whole budget is returned to the caller
    /// unretained — the caller still gets its waveform, the cache bound
    /// still holds.
    pub(crate) fn insert(
        &mut self,
        key: String,
        data: std::sync::Arc<CachedWaveformPeaks>,
    ) -> std::sync::Arc<CachedWaveformPeaks> {
        let bytes = cached_entry_bytes(&key, &data);
        if bytes > self.budget_bytes {
            return data;
        }
        if let Some(old) = self.entries.remove(&key) {
            self.owned_bytes = self.owned_bytes.saturating_sub(old.bytes);
        }
        while self.owned_bytes.saturating_add(bytes) > self.budget_bytes {
            // Deterministic LRU: smallest (last_access, key) first.
            let victim = self
                .entries
                .iter()
                .min_by(|(ka, a), (kb, b)| {
                    a.last_access.cmp(&b.last_access).then_with(|| ka.cmp(kb))
                })
                .map(|(k, _)| k.clone());
            let Some(victim) = victim else { break };
            if let Some(evicted) = self.entries.remove(&victim) {
                self.owned_bytes = self.owned_bytes.saturating_sub(evicted.bytes);
            }
        }
        let seq = next_seq(&mut self.seq);
        self.owned_bytes = self.owned_bytes.saturating_add(bytes);
        self.entries.insert(
            key,
            WaveformCacheEntry {
                data: std::sync::Arc::clone(&data),
                bytes,
                last_access: seq,
            },
        );
        data
    }

    /// Remove every entry whose key belongs to `canonical` (the cache key
    /// format is `{canonical}|{len}|{mtime}|…`). Returns how many were
    /// removed. Used for asset-scoped invalidation; changed assets normally
    /// invalidate themselves via the size/mtime key components.
    pub(crate) fn remove_asset(&mut self, canonical: &str) -> usize {
        let prefix = format!("{canonical}|");
        let keys: Vec<String> = self
            .entries
            .keys()
            .filter(|k| k.starts_with(&prefix))
            .cloned()
            .collect();
        let mut removed = 0;
        for key in keys {
            if let Some(entry) = self.entries.remove(&key) {
                self.owned_bytes = self.owned_bytes.saturating_sub(entry.bytes);
                removed += 1;
            }
        }
        removed
    }
}

fn next_seq(seq: &mut u64) -> u64 {
    *seq = seq.wrapping_add(1);
    *seq
}

/// Base64 audio bytes for the timeline waveform of a native-stored clip.
///
/// The webview cannot fetch an `asset.localhost` URL the asset protocol
/// refuses (403 ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â scope/token), which left extracted companions with an empty
/// waveform even though the WAV on disk is valid. This command reads the same
/// project storage the mixer resolves (`nativePath` contained to the active
/// assets dir ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â never a browser URL, never an arbitrary path) and hands the
/// bytes to the UI, which decodes them into `AudioData` exactly as before.
/// A missing waveform therefore still means missing audio, not a 403.
///
/// PROJECT SCOPE: a stored `nativePath` that points into ANOTHER project's
/// assets dir is REFUSED (a typed error naming the clip, the asset and the
/// project), never quietly replaced by the same file name inside this
/// project's dir. The timeline and the mixer must agree about which file a
/// clip means, and a substitution is how they stopped agreeing.
/// Pick an integer decimation rate that keeps a PCM16 WAV under the IPC cap,
/// from the 44-byte WAV header (no decode pass). `None` for non-WAV sidecars,
/// where a conservative 12 kHz is used instead.
fn wav_target_rate(path: &std::path::Path, size_bytes: u64) -> Option<u32> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 44];
    file.read_exact(&mut head).ok()?;
    if &head[..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return None;
    }
    let channels = u16::from_le_bytes(head[22..24].try_into().ok()?) as f64;
    let rate = u32::from_le_bytes(head[24..28].try_into().ok()?) as f64;
    let bits = u16::from_le_bytes(head[34..36].try_into().ok()?) as f64;
    let bytes_per_sec = rate * channels * bits / 8.0;
    if bytes_per_sec <= 0.0 || rate <= 0.0 {
        return None;
    }
    let seconds = size_bytes as f64 / bytes_per_sec;
    // PCM16 output: seconds * target_rate * channels * 2 <= cap.
    let ideal = WAVEFORM_BYTES_MAX as f64 / (seconds * channels.max(1.0) * 2.0);
    if ideal < 1.0 {
        return Some(4_000);
    }
    // Integer decimation divides the source rate; round DOWN so the result is
    // guaranteed to fit the cap.
    let factor = (rate / ideal).max(1.0) as u32;
    Some((rate as u32 / factor).max(4_000))
}

/// Whole-file duration from the canonical 44-byte WAV header (no decode pass).
/// `None` for non-WAV sidecars, where the caller falls back to the window end.
fn wav_duration_secs(path: &std::path::Path, size_bytes: u64) -> Option<f64> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 44];
    file.read_exact(&mut head).ok()?;
    if &head[..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return None;
    }
    let channels = u16::from_le_bytes(head[22..24].try_into().ok()?) as f64;
    let rate = u32::from_le_bytes(head[24..28].try_into().ok()?) as f64;
    let bits = u16::from_le_bytes(head[34..36].try_into().ok()?) as f64;
    let bytes_per_sec = rate * channels * bits / 8.0;
    if bytes_per_sec <= 0.0 || rate <= 0.0 {
        return None;
    }
    Some(size_bytes.saturating_sub(44) as f64 / bytes_per_sec)
}

/// Encode interleaved mono/stereo f32 as PCM16 LE WAV. Fallible allocation so
/// an oversized payload reports an error instead of aborting the process.
fn encode_pcm16_wav(samples: &[f32], sample_rate: u32, channels: u16) -> Result<Vec<u8>, String> {
    let data_bytes = samples
        .len()
        .checked_mul(2)
        .ok_or_else(|| "waveform WAV size overflow".to_string())?;
    let total = 44usize.checked_add(data_bytes).ok_or_else(|| "waveform WAV size overflow".to_string())?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(total)
        .map_err(|_| format!("waveform WAV allocation failed ({total} bytes)"))?;
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36u32.saturating_add(data_bytes as u32)).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * channels as u32 * 2).to_le_bytes());
    bytes.extend_from_slice(&(channels * 2).to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for &sample in samples {
        let pcm = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        bytes.extend_from_slice(&pcm.to_le_bytes());
    }
    Ok(bytes)
}

#[tauri::command]
pub(crate) fn octavius_audio_waveform_bytes(
    state: State<'_, AppState>,
    native_path: String,
) -> Result<WaveformBytesView, String> {
    // Same base the mixer resolves against: one interpretation of storage.
    let dir = state.sync_project_assets()?;
    // PROJECT SCOPE: the stored `nativePath` must name a file in THIS
    // project's assets dir.
    //
    // The old behaviour silently substituted "the same file NAME inside the
    // CURRENT assets dir" when the stored path pointed into another project.
    // That substitution is the defect this removes: it made a waveform show
    // (or omit) audio for a file the mixer is not playing, so the timeline and
    // the mixer disagreed about the same clip. A path that belongs to another
    // project is now REFUSED with a typed error that names the clip, the asset
    // and the project — loud, and never a substitution.
    let project = {
        let store = state.store.lock();
        store.project.clone()
    };
    let path = media_providers::resolve_waveform_asset_path(&project, &native_path, &dir)
        .map_err(|error| error.to_string())?;
    let size_bytes = std::fs::metadata(&path)
        .map_err(|e| format!("cannot stat the stored waveform: {e}"))?
        .len();
    let bytes = if size_bytes > WAVEFORM_BYTES_MAX {
        // A 121 MiB sidecar used to be REFUSED here, which pushed the frontend
        // to `getAudioData(src)` on the original media: a full-clip JS decode
        // that exhausted the V8 heap. Decode the same stored WAV in bounded
        // windows, decimate it once, and ship a small equivalent. The
        // frontend contract (base64 WAV -> AudioData) is unchanged.
        // Choose the decimation from the WAV header so we never decode twice
        // on this synchronous IPC command.
        let target_rate = wav_target_rate(&path, size_bytes).unwrap_or(12_000);
        crate::resource_telemetry::log_memory_boundary("waveform_bytes_decimate:before");
        let (pcm, rate, channels) =
            ner_audio::analysis::decode_file_to_decimated_pcm(&path, target_rate)
                .map_err(|e| format!("waveform downsample failed: {e:#}"))?;
        crate::resource_telemetry::log_memory_boundary("waveform_bytes_decimate:decoded");
        let wav = encode_pcm16_wav(&pcm, rate, channels as u16)?;
        crate::resource_telemetry::log_memory_boundary("waveform_bytes_decimate:encoded");
        wav
    } else {
        std::fs::read(&path).map_err(|e| format!("cannot read the stored waveform: {e}"))?
    };
    Ok(WaveformBytesView {
        base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
        mime_type: waveform_mime(&path).to_string(),
        size_bytes: bytes.len() as u64,
    })
}

/// Cache identity for a fine waveform envelope. Asset identity (canonical
/// path), byte length and modification time together make an overwrite
/// invalidate automatically without a manual cache-clear command.
pub(crate) fn waveform_cache_key(canonical: &str, len: u64, mtime_ns: u128) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        canonical,
        len,
        mtime_ns,
        ner_audio::analysis::ANALYSIS_VERSION,
        WAVEFORM_FINE_BUCKETS_PER_SEC
    )
}

/// Cache key for the optional whole-asset fine envelope. Kept separate from
/// the per-window keys so a viewport request can either consume the whole
/// asset or decode only its own span; the asset-identity prefix still makes
/// `WaveformCache::remove_asset` invalidate both together.
fn waveform_full_cache_key(asset_key: &str) -> String {
    format!("{asset_key}|full")
}

/// Native waveform peaks for a zoom/scroll window of one stored asset.
///
/// Decoding is done on a blocking worker (a full-length WAV can take seconds)
/// and the fine envelope is cached by asset identity + size + modification
/// time. Every later window is an energy-weighted re-bucket of that cache —
/// no second decode, no full PCM payload over IPC. Path resolution is the same
/// project-scoped resolver used by the mixer and the legacy bytes command.
#[tauri::command]
pub(crate) async fn octavius_audio_waveform_peaks(
    state: State<'_, AppState>,
    native_path: String,
    start_sec: f64,
    duration_sec: f64,
    buckets: usize,
    asset_id: Option<String>,
    audio_stream: Option<usize>,
) -> Result<WaveformPeaksView, String> {
    // TEMP DIAGNOSTIC: total time for one waveform window request (cache hit
    // or decode+envelope), so the waveform workstream gets real numbers.
    let diag_t0 = std::time::Instant::now();
    let mds_span = crate::mds::begin_span(
        octavius_mds::schema::EventKind::CacheOp,
        octavius_mds::schema::Subsystem::PbAudio,
        "waveform_peaks",
        None,
        None,
    );
    let dir = state.sync_project_assets()?;
    let project = {
        let store = state.store.lock();
        store.project.clone()
    };
    let path = media_providers::resolve_waveform_asset_path_for(
        &project,
        &native_path,
        &dir,
        asset_id.as_deref(),
    )
    .map_err(|error| error.to_string())?;
    let metadata = std::fs::metadata(&path)
        .map_err(|e| format!("cannot stat the stored waveform: {e}"))?;
    let mtime_ns = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let canonical = std::fs::canonicalize(&path)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_string_lossy().into_owned());
    let asset_key = format!("{}|stream:{audio_stream:?}", waveform_cache_key(&canonical, metadata.len(), mtime_ns));
    // Canonicalise the requested window to whole milliseconds so a repeated
    // render asks for the exact same key: stable results and cache hits.
    let window_start_ms = (start_sec.max(0.0) * 1000.0).round() as i64;
    let window_end_ms =
        ((start_sec.max(0.0) + duration_sec.max(0.0)) * 1000.0).round() as i64;
    let key = format!("{asset_key}|{window_start_ms}|{window_end_ms}");

    // Stage 3: if the idle whole-asset envelope is ready, every viewport is a
    // slice of it. This is a cache hit only when the whole envelope actually
    // covers the requested window; otherwise the bounded per-window decode
    // below remains the fallback.
    let full_key = waveform_full_cache_key(&asset_key);
    // Drop the cache guard before slicing or reading accounting below. An
    // if-let scrutinee temporary can otherwise retain the mutex throughout
    // the body and deadlock the second lock acquisition on a cache hit.
    let full_entry = { state.waveform_peaks.lock().get(&full_key) };
    if let Some(entry) = full_entry {
        if let Some((level, slice_start_sec, slice_end_sec)) = slice_cached_waveform_window(
            &entry,
            window_start_ms,
            window_end_ms,
            buckets,
        ) {
            let (cache_owned_bytes, cache_entries) = {
                let cache = state.waveform_peaks.lock();
                (cache.owned_bytes(), cache.len())
            };
            let cache_state = "hit";
            if let Some(s) = mds_span {
                s.with_ids(format!("asset_key:{asset_key}"), String::new())
                    .with_detail(format!(
                        "cache={cache_state}:full window_ms={window_start_ms}..{window_end_ms} \
                         buckets={buckets} elapsed_us={} cache_entries={cache_entries} \
                         cache_owned_bytes={cache_owned_bytes}",
                        diag_t0.elapsed().as_micros() as u64
                    ))
                    .finish_ok();
            }
            tracing::debug!(
                target: "native_preview",
                subsystem = "waveform_diag",
                cache = "hit_full",
                buckets,
                start_sec,
                duration_sec,
                elapsed_us = diag_t0.elapsed().as_micros() as u64,
                cache_owned_bytes,
                cache_entries,
                "[DIAG] waveform.peaks"
            );
            return Ok(WaveformPeaksView {
                asset_id: asset_id.unwrap_or_else(|| canonical),
                analysis_version: ner_audio::analysis::ANALYSIS_VERSION,
                sample_rate: entry.sample_rate,
                duration_secs: entry.duration_secs,
                start_sec: slice_start_sec,
                end_sec: slice_end_sec,
                channel_level: entry.channel_level.as_ref().map(|c| {
                    let start = ((slice_start_sec - entry.start_sec) * f64::from(entry.sample_rate)).round().max(0.0) as u64;
                    let end = ((slice_end_sec - entry.start_sec) * f64::from(entry.sample_rate)).round().max(0.0) as u64;
                    c.view(start, end, buckets)
                }),
                level,
                cache: cache_state.to_string(),
                cache_owned_bytes,
                cache_entries,
            });
        }
    }

    let cached = state.waveform_peaks.lock().get(&key);
    let was_hit = cached.is_some();
    let entry = match cached {
        Some(entry) => entry,
        None => {
            let decode_path = path.clone();
            let window_start_sec = window_start_ms as f64 / 1000.0;
            let window_end_sec = window_end_ms as f64 / 1000.0;
            let asset_duration = wav_duration_secs(&path, metadata.len()).unwrap_or(window_end_sec);
            let generated = visible_waveform_job(key.clone(), move |cancel| {
                let channel_level = waveform_store::load_or_analyze(
                    &decode_path, window_start_sec, window_end_sec,
                    WAVEFORM_FINE_BUCKETS_PER_SEC, audio_stream, true, &|| cancel.is_cancelled(),
                )?;
                let sample_rate = channel_level.sample_rate;
                let actual_start = channel_level.source_start_frame as f64 / f64::from(sample_rate);
                let fine = channel_level.combined();
                Ok(CachedWaveformPeaks {
                    sample_rate, start_sec: actual_start, duration_secs: asset_duration,
                    fine, channel_level: Some(channel_level),
                })
            }).await?;
            state.waveform_peaks.lock().insert(key.clone(), generated)
        }
    };

    let cache_state = if was_hit { "hit" } else { "generated" };
    let sample_rate = entry.sample_rate.max(1) as f64;
    // The cached level covers only this window and starts at frame 0, so slice
    // the whole of it down to the caller's bucket count.
    let level = ner_audio::analysis::waveform::slice_and_merge(
        &entry.fine,
        0,
        entry.fine.frames,
        buckets,
    );
    let window_end = entry.start_sec + entry.fine.frames as f64 / sample_rate;
    let (cache_owned_bytes, cache_entries) = {
        let cache = state.waveform_peaks.lock();
        (cache.owned_bytes(), cache.len())
    };
    tracing::debug!(
        target: "native_preview",
        subsystem = "waveform_diag",
        cache = cache_state,
        buckets,
        start_sec,
        duration_sec,
        elapsed_us = diag_t0.elapsed().as_micros() as u64,
        cache_owned_bytes,
        cache_entries,
        "[DIAG] waveform.peaks"
    );
    if let Some(s) = mds_span {
        s.with_ids(format!("asset_key:{asset_key}"), String::new())
            .with_detail(format!(
                "cache={cache_state} window_ms={window_start_ms}..{window_end_ms} \
                 buckets={buckets} requested_start_sec={start_sec:.3} \
                 requested_duration_sec={duration_sec:.3} elapsed_us={} \
                 cache_entries={cache_entries} cache_owned_bytes={cache_owned_bytes}",
                diag_t0.elapsed().as_micros() as u64
            ))
            .finish_ok();
    }
    Ok(WaveformPeaksView {
        asset_id: asset_id.unwrap_or_else(|| canonical),
        analysis_version: ner_audio::analysis::ANALYSIS_VERSION,
        sample_rate: entry.sample_rate,
        duration_secs: entry.duration_secs,
        start_sec: entry.start_sec,
        end_sec: window_end,
        channel_level: entry.channel_level.as_ref().map(|c| c.view(0, entry.fine.frames as u64, buckets)),
        level,
        cache: cache_state.to_string(),
        cache_owned_bytes,
        cache_entries,
    })
}

/// Build one whole-asset fine waveform envelope asynchronously.
///
/// Stage 3: the viewport path deliberately delivers fixed windows so the first
/// paint never waits for the whole source. Once those windows are painted (or
/// the editor is idle), this command fills the missing whole-asset envelope so
/// scrubbing, zooming, and splitting do not each pay a fresh decode. It uses
/// the same `decode_range_to_waveform` decoder as every window, stores under
/// the existing byte budget, and is keyed by asset identity + size + mtime.
///
/// Fire-and-forget from the UI: the command holds no presentation path and no
/// IPC payload beyond the small result struct. If an asset is longer than the
/// waveform cache can retain at fine resolution, it refuses up front rather
/// than decoding data that would be immediately evicted.
#[tauri::command]
pub(crate) async fn octavius_audio_waveform_prepare(
    state: State<'_, AppState>,
    native_path: String,
    duration_secs: f64,
    asset_id: Option<String>,
    audio_stream: Option<usize>,
) -> Result<WaveformPrepareView, String> {
    let dir = state.sync_project_assets()?;
    let project = {
        let store = state.store.lock();
        store.project.clone()
    };
    let path = media_providers::resolve_waveform_asset_path_for(
        &project,
        &native_path,
        &dir,
        asset_id.as_deref(),
    )
    .map_err(|error| error.to_string())?;
    let metadata = std::fs::metadata(&path)
        .map_err(|e| format!("cannot stat the stored waveform: {e}"))?;
    let mtime_ns = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let canonical = std::fs::canonicalize(&path)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_string_lossy().into_owned());
    let asset_key = format!("{}|stream:{audio_stream:?}", waveform_cache_key(&canonical, metadata.len(), mtime_ns));
    let full_key = waveform_full_cache_key(&asset_key);

    if !duration_secs.is_finite() || duration_secs <= 0.0 {
        return Err("waveform precompute requires a positive duration".to_string());
    }
    let actual_duration = wav_duration_secs(&path, metadata.len())
        .filter(|d| *d > 0.0)
        .unwrap_or(duration_secs);
    let budget_seconds = {
        let cache = state.waveform_peaks.lock();
        // Account conservatively for up to eight channel statistics plus the
        // combined compatibility bucket and per-bucket vector overhead.
        let bytes_per_sec = WAVEFORM_FINE_BUCKETS_PER_SEC as u64
            * (std::mem::size_of::<ner_audio::analysis::waveform::PeakBucket>()
                + std::mem::size_of::<Vec<ner_audio::analysis::channel_waveform::ChannelPeakBucket>>()
                + 8 * std::mem::size_of::<ner_audio::analysis::channel_waveform::ChannelPeakBucket>()) as u64;
        (cache.budget_bytes().saturating_mul(3) / 4) / bytes_per_sec.max(1)
    };
    if actual_duration > budget_seconds as f64 {
        return Ok(WaveformPrepareView {
            prepared: false,
            already_cached: false,
            too_long: true,
            duration_secs: actual_duration,
            cache_owned_bytes: 0,
            cache_entries: 0,
        });
    }

    let already_cached = state.waveform_peaks.lock().get(&full_key).is_some();
    if !already_cached {
        // One producer per asset. A second idle trigger returns immediately;
        // the first one will finish the same entry.
        let mut map = state.waveform_generation.lock();
        if map.contains_key(&full_key) {
            return Ok(WaveformPrepareView {
                prepared: false,
                already_cached: false,
                too_long: false,
                duration_secs: actual_duration,
                cache_owned_bytes: 0,
                cache_entries: 0,
            });
        }
        map.insert(
            full_key.clone(),
            std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1)),
        );
    } else {
        return Ok(WaveformPrepareView {
            prepared: true,
            already_cached: true,
            too_long: false,
            duration_secs: actual_duration,
            cache_owned_bytes: 0,
            cache_entries: 0,
        });
    }

    let _generation_guard = WaveformGenerationGuard { state: &state, key: full_key.clone() };
    let mds_span = crate::mds::begin_span(
        octavius_mds::schema::EventKind::CacheOp,
        octavius_mds::schema::Subsystem::PbAudio,
        "waveform_prepare",
        None,
        None,
    );
    let started = std::time::Instant::now();
    let permit = WAVEFORM_BACKGROUND.try_acquire()
        .map_err(|_| "background waveform analysis is busy".to_string())?;
    // Hold the estimate until the blocking worker exits, even if the caller
    // is cancelled. Visible work retains its independent queue.
    let reservation = ner_protocol::resource_pressure::try_reserve_background(64 * 1024 * 1024)
        .ok_or_else(|| "background waveform analysis deferred under memory pressure".to_string())?;
    let cancel = tokio_util::sync::CancellationToken::new();
    let _cancel_guard = CancelWaveformOnDrop(cancel.clone());
    let decode_path = path.clone();
    let decode_duration = actual_duration;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _reservation = reservation;
        crate::resource_telemetry::log_memory_boundary("waveform_prepare:worker_enter");
        let _permit = permit;
        let channel_level = waveform_store::load_or_analyze(
                &decode_path,
                0.0,
                decode_duration,
                WAVEFORM_FINE_BUCKETS_PER_SEC,
                audio_stream,
                false,
                &|| cancel.is_cancelled(),
            )
            .map_err(|e| format!("waveform precompute failed: {e:#}"))?;
        let sample_rate = channel_level.sample_rate;
        let actual_start = channel_level.source_start_frame as f64 / f64::from(sample_rate);
        let fine = channel_level.combined();
        crate::resource_telemetry::log_memory_boundary("waveform_prepare:worker_decoded");
        Ok::<_, String>(CachedWaveformPeaks {
            sample_rate,
            start_sec: actual_start,
            duration_secs: decode_duration,
            fine,
            channel_level: Some(channel_level),
        })
    })
    .await;
    let generated = match result {
        Ok(inner) => inner?,
        Err(e) => return Err(format!("waveform precompute worker failed: {e}")),
    };
    let generated = std::sync::Arc::new(generated);
    state
        .waveform_peaks
        .lock()
        .insert(full_key.clone(), std::sync::Arc::clone(&generated));
    let (cache_owned_bytes, cache_entries) = {
        let cache = state.waveform_peaks.lock();
        (cache.owned_bytes(), cache.len())
    };
    let kept = state.waveform_peaks.lock().get(&full_key).is_some();
    if let Some(s) = mds_span {
        s.with_ids(format!("asset_key:{asset_key}"), String::new())
            .with_detail(format!(
                "cache=prepared duration_sec={actual_duration:.3} kept={kept} \
                 elapsed_us={} cache_entries={cache_entries} \
                 cache_owned_bytes={cache_owned_bytes}",
                started.elapsed().as_micros() as u64
            ))
            .finish_ok();
    }
    Ok(WaveformPrepareView {
        prepared: true,
        already_cached: false,
        too_long: false,
        duration_secs: actual_duration,
        cache_owned_bytes,
        cache_entries,
    })
}

/// Authoritative audio analysis for one native-stored asset.
///
/// The measurements live in `ner_audio::analysis` (sample levels, BS.1770
/// momentary/short-term/integrated loudness and LRA, true peak, waveform
/// pyramid, one FFT spectrum, the stereo field, and the clipping/silence
/// regions the timeline markers and auto-cut panel consume). This command owns
/// only the two things the shell owns:
///
///   * resolving `nativePath` inside THIS project's storage, through the same
///     `resolve_waveform_asset_path` the timeline waveform uses — one
///     interpretation of where a clip's audio lives, and a typed refusal for a
///     path that belongs to another project;
///   * decoding, through the mixer's own symphonia→ffmpeg chain (never a second
///     decoder), so analysis sees the exact samples playback and export see.
///
/// Async on purpose: a full analysis is CPU work (≈0.3 s per analysed minute on
/// a release build). Run synchronously it would execute on the Tauri main
/// thread and starve the presentation path for its whole duration.
///
/// `options` is the typed `AnalysisOptions` shape; omitting it asks for the full
/// drawer set. Sections the caller does not ask for are not computed at all.
#[tauri::command]
pub(crate) async fn octavius_audio_analyze(
    state: State<'_, AppState>,
    native_path: String,
    options: Option<ner_audio::analysis::AnalysisOptions>,
) -> Result<ner_audio::analysis::AnalysisReport, String> {
    let dir = state.sync_project_assets()?;
    let project = {
        let store = state.store.lock();
        store.project.clone()
    };
    let path = media_providers::resolve_waveform_asset_path(&project, &native_path, &dir)
        .map_err(|error| error.to_string())?;
    let opts = options.unwrap_or_else(ner_audio::analysis::AnalysisOptions::full);
    // Decoding and measurement are CPU-bound. Keep them off the async IPC
    // executor so analysis cannot block transport and audio-session commands.
    tauri::async_runtime::spawn_blocking(move || {
        ner_audio::analysis::analyze_file(&path, &opts).map_err(|error| format!("{error:#}"))
    })
    .await
    .map_err(|error| format!("audio analysis worker failed: {error}"))?
}

/// Start (or resume) native audio from the sink's current read position.
///
/// Logs the transport state at receipt: the UI's play leg is deferred behind
/// a buffer load, so a play that arrives while the transport is NOT playing
/// is the stale-play signature (a pause landed mid-load and must win — the
/// TS driver drops it, and this line is the receipt that proves it arrived).
// Async for the same reason as `octavius_audio_load`: these take the SAME
// `state.audio` mutex that the load holds for the whole mix render. Left
// synchronous, a `play`/`pause`/`seek` that lands while a load is in flight
// blocks the TAURI MAIN THREAD for the rest of that render — which is exactly
// the window in which the presentation path must not be starved.
#[tauri::command]
pub(crate) async fn octavius_audio_play(state: State<'_, AppState>) -> Result<(), String> {
    let _transition = state.transport_gate.lock();
    validate_audio_owner(&state)?;
    let transport_playing = state.playback.lock().transport.playing;
    let mut slot = state.audio_session.lock();
    let session = slot.as_mut().ok_or_else(|| "AUDIO_SESSION_UNAVAILABLE".to_string())?;
    session.play();
    let audio_playing = session.is_playing();
    if !audio_playing { return Err("AUDIO_SESSION_NOT_PLAYING".to_string()); }
    tracing::info!(
        target: "native_preview",
        transport_playing = transport_playing,
        audio_playing = audio_playing,
        "[NATIVE-PREVIEW][AUDIO] play received",
    );
    Ok(())
}

/// Pause native audio (the device keeps running and emits silence).
#[tauri::command]
pub(crate) async fn octavius_audio_pause(state: State<'_, AppState>) -> Result<String, String> {
    let _transition = state.transport_gate.lock();
    let mut slot = state.audio_session.lock();
    let Some(session) = slot.as_mut() else { return Ok("no-session".into()); };
    let was_playing = session.is_playing();
    session.pause();
    let audio_parked = !session.is_playing();
    tracing::info!(
        target: "native_preview",
        audio_parked = audio_parked,
        "[NATIVE-PREVIEW][AUDIO] pause received",
    );
    Ok(if was_playing { "paused" } else { "already-paused" }.into())
}

/// Seek the native audio sink to an absolute playhead (ms).
#[tauri::command]
pub(crate) async fn octavius_audio_seek(state: State<'_, AppState>, time_ms: f64) -> Result<(), String> {
    if !time_ms.is_finite() || time_ms < 0.0 {
        return Err("INVALID_AUDIO_SEEK".to_string());
    }
    let _transition = state.transport_gate.lock();
    validate_audio_owner(&state)?;
    let mut slot = state.audio_session.lock();
    let session = slot.as_mut().ok_or_else(|| "AUDIO_SESSION_UNAVAILABLE".to_string())?;
    session.seek_ms(time_ms);
    Ok(())
}

/// Set native audio output volume (0..1; clamped up to 4ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â inside the sink).
#[tauri::command]
pub(crate) async fn octavius_audio_set_volume(
    state: State<'_, AppState>,
    volume_0_1: f32,
) -> Result<(), String> {
    if let Some(session) = state.audio_session.lock().as_mut() {
        session.set_volume(volume_0_1);
    }
    Ok(())
}

/// Transport-gain fade ramps (ms, negatives clamped to 0 inside the sink).
/// Linear in/out applied per frame on pull ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the native side of the TS
/// `audio-renderer` `linearRamp` preview fades. Rack DSP stays parked.
#[tauri::command]
pub(crate) async fn octavius_audio_set_fade(
    _state: State<'_, AppState>,
    _fade_in_ms: f64,
    _fade_out_ms: f64,
) -> Result<(), String> {
    Err("AUDIO_FADE_UNSUPPORTED".into())
}

/// Current audio playhead in ms (the sink's device-derived clock).
///
/// Async for the same mutex reason as the other audio commands: this reads
/// `state.audio`, which a mix render holds for its whole duration. It is
/// called at most once per play gesture, so the thread hop costs nothing.
#[tauri::command]
pub(crate) async fn octavius_audio_playhead(state: State<'_, AppState>) -> Result<f64, String> {
    Ok(state
        .audio_session
        .lock()
        .as_ref()
        .map(|s| s.playhead_ms())
        .unwrap_or(0.0))
}

/// Whether a real PCM session is active (so the UI can show an audio meter).
#[tauri::command]
pub(crate) async fn octavius_audio_is_active(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state
        .audio_session
        .lock()
        .as_ref()
        .map(|s| s.is_active())
        .unwrap_or(false))
}

