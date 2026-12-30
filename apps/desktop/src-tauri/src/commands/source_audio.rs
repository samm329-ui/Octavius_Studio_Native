//! Phase 1b: Source Monitor audio audition.
//!
//! Reuses the Program `AudioSession` machinery wholesale via a synthetic
//! one-clip snapshot (`AudioSession::create_from_snapshot`): same
//! symphonia/ffmpeg decode, 48 kHz stereo resample/downmix, ring, and
//! lazy cpal thread — no new sink or decoder. Exactly one session is
//! audible at a time by policy: source play pauses the program session
//! first (and Program play pauses source, in `transport_play_prepared`).
//! Reverse/shuttle-negative rates pause audio (session rates are
//! positive-only); stream selection uses the decoder's default audio
//! track. All functions here are called from blocking contexts —
//! session creation decodes audio and must not run on the async runtime.

use std::path::{Path, PathBuf};

use ner_protocol::snapshot::{ExportClip, ExportSnapshot, ExportTrack, TimeRange};

use crate::AppState;
use crate::commands::source_monitor_dto::SourceClockSnapshot;
use crate::source_monitor::SourceCore;

/// Prepare without modifying the active session. The caller publishes this
/// only after checking the source open request under the monitor lock.
pub(crate) fn prepare_source_audio(
    path: &Path,
    duration_ms: f64,
    fps: f64,
    width: u32,
    height: u32,
    assets_dir: &Path,
) -> Result<(octavius_playback::audio_session::AudioSession, f64), String> {
    let duration_ms = if duration_ms > 0.0 {
        duration_ms
    } else {
        let mixer = ner_audio::AudioMixer::new(48000, 2);
        match mixer.decode_audio_file(path) {
            Ok(decoded) => decoded.duration_secs * 1000.0,
            Err(e) => return Err(format!("cannot probe audio duration: {e:#}")),
        }
    };
    if duration_ms <= 0.0 {
        return Err("source audio has zero duration".to_string());
    }
    let fps = if fps > 0.0 { fps } else { 25.0 };
    let clip_id = "source-clip".to_string();
    let path_string = path.to_string_lossy().into_owned();
    let mut details = std::collections::HashMap::new();
    details.insert("src".to_string(), serde_json::Value::String(path_string.clone()));
    details.insert(
        "nativePath".to_string(),
        serde_json::Value::String(path_string),
    );
    let total_frames = ((duration_ms / 1000.0) * fps).round().max(0.0) as u32;
    let snapshot = ExportSnapshot {
        version: 1,
        evaluator_version: 0,
        scene_revision: 0,
        id: "source-audio-snapshot".to_string(),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        fps,
        width,
        height,
        pixel_aspect: None,
        duration_ms,
        start_frame: 0,
        end_frame: total_frames,
        total_frames,
        background: Default::default(),
        tracks: vec![ExportTrack {
            id: "source-a1".to_string(),
            track_type: "audio".to_string(),
            group: "audio".to_string(),
            name: "A1".to_string(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![clip_id.clone()],
            format: None,
            solo: false,
            effects: Vec::new(),
        }],
        clips: vec![ExportClip {
            id: clip_id,
            clip_type: "audio".to_string(),
            track_id: "source-a1".to_string(),
            name: String::new(),
            display: TimeRange { from: 0.0, to: duration_ms },
            trim: TimeRange { from: 0.0, to: duration_ms },
            transform: Default::default(),
            details,
            applied_effects: Vec::new(),
            keyframe_ids: Vec::new(),
            source_fps: Some(fps),
            source_duration: Some(duration_ms / 1000.0),
            is_merged: None,
            merged_clip_data: None,
        }],
        transitions: Vec::new(),
        keyframes_by_clip: Default::default(),
        fonts: Vec::new(),
        global_grading: Default::default(),
        master_volume: 1.0,
    };
    let session =
        octavius_playback::audio_session::AudioSession::create_from_snapshot(
            snapshot,
            assets_dir,
            0.0,
        )
        .map_err(|e| format!("{e:#}"))?;
    Ok((session, duration_ms))
}

/// Call while holding the source monitor lock. Dispose the returned session
/// after releasing that lock.
pub(crate) fn replace_source_audio(
    state: &AppState,
    session: Option<octavius_playback::audio_session::AudioSession>,
) -> Option<octavius_playback::audio_session::AudioSession> {
    std::mem::replace(&mut *state.source_audio_session.lock(), session)
}

/// Invalidate pending opens and detach the previous project's source session.
/// Called under the project lifecycle gate after a replacement.
pub(crate) fn invalidate_source_monitor(state: &AppState) {
    let old = {
        let mut monitor = state.source_monitor.lock();
        monitor.begin_open();
        let _ = monitor.take_current();
        monitor.bump_generation();
        replace_source_audio(state, None)
    };
    if let Some(old) = old { old.dispose(); }
}

fn with_owned_audio<T>(
    state: &AppState,
    id: &str,
    f: impl FnOnce(&mut octavius_playback::audio_session::AudioSession) -> T,
) -> Option<T> {
    let monitor = state.source_monitor.lock();
    if !monitor.owns_session(id) {
        return None;
    }
    state.source_audio_session.lock().as_mut().map(f)
}

/// Pause the Program audio session (exclusivity on source play).
pub(crate) fn pause_program_audio(state: &AppState) {
    if let Some(session) = state.audio_session.lock().as_mut() {
        session.pause();
    }
}

pub(crate) fn source_audio_play(state: &AppState, id: &str, position_ms: f64, rate: f64) {
    with_owned_audio(state, id, |session| {
        if rate > 0.0 {
            session.set_playback_rate(rate);
        }
        session.play_at(position_ms.max(0.0));
    });
}

pub(crate) fn source_audio_pause(state: &AppState, id: &str) {
    with_owned_audio(state, id, |session| session.pause());
}

pub(crate) fn source_audio_seek(state: &AppState, id: &str, position_ms: f64) {
    with_owned_audio(state, id, |session| session.seek_ms(position_ms.max(0.0)));
}

pub(crate) fn source_audio_playhead(state: &AppState) -> Option<f64> {
    state
        .source_audio_session
        .lock()
        .as_ref()
        .map(|s| s.clock_playhead_ms().unwrap_or_else(|| s.playhead_ms()))
}

pub(crate) fn source_audio_is_playing(state: &AppState) -> bool {
    state
        .source_audio_session
        .lock()
        .as_ref()
        .map(|s| s.is_playing())
        .unwrap_or(false)
}

pub(crate) fn source_audio_rate(state: &AppState) -> f64 {
    state.source_audio_session.lock().as_ref().map(|s| s.playback_rate()).unwrap_or(1.0)
}

pub(crate) fn source_audio_present(state: &AppState) -> bool {
    state.source_audio_session.lock().is_some()
}

pub(crate) fn snapshot_of(session_id: &str, core: &SourceCore) -> SourceClockSnapshot {
    let clock = core.clock.lock().unwrap_or_else(|p| p.into_inner());
    SourceClockSnapshot {
        session_id: session_id.to_string(),
        position_ms: clock.position_ms,
        rate: clock.rate,
        playing: clock.playing,
        duration_ms: core.duration_ms,
    }
}

pub(crate) fn core_for(
    state: &AppState,
    session_id: &str,
) -> Result<std::sync::Arc<SourceCore>, String> {
    let guard = state.source_monitor.lock();
    match guard.current.as_ref() {
        Some(handle) if handle.session_id == session_id => {
            Ok(std::sync::Arc::clone(&handle.core))
        }
        _ => Err(format!("unknown source session: {session_id}")),
    }
}

/// Snapshot for an audio-only source session (Phase 1b), if `session_id`
/// names the installed audio session and no video core is active.
pub(crate) fn audio_only_snapshot(
    state: &AppState,
    session_id: &str,
) -> Option<SourceClockSnapshot> {
    let guard = state.source_monitor.lock();
    if guard.current.is_some() || guard.audio_session_id.as_deref() != Some(session_id) {
        return None;
    }
    Some(SourceClockSnapshot {
        session_id: session_id.to_string(),
        position_ms: source_audio_playhead(state).unwrap_or(0.0),
        rate: source_audio_rate(state),
        playing: source_audio_is_playing(state),
        duration_ms: guard.audio_duration_ms,
    })
}

/// Resolve an opened asset to its on-disk media file (shared by the
/// video and audio-only open paths): clip-referencing resolution first
/// (authoritative project resolver), then the asset's absolute native
/// path, then the waveform resolver's linked/contained check.
pub(crate) fn resolve_source_path(
    state: &AppState,
    asset_id: &str,
    asset_ref: &str,
    native_hint: &str,
) -> Result<Option<PathBuf>, String> {
    let project = state.store.lock().project.clone();
    let dir = state.sync_project_assets()?;
    let want_ref = asset_ref.trim();
    let clip_path = project
        .clips
        .values()
        .find(|c| {
            c.asset_id.as_deref().map(str::trim) == Some(asset_id)
                || (!want_ref.is_empty()
                    && c.details
                        .get("assetRef")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        == Some(want_ref))
        })
        .and_then(|c| {
            crate::media_providers::resolve_clip_asset_in_project(&project, c, &dir).ok()
        });
    if let Some(p) = clip_path {
        if p.exists() {
            return Ok(Some(p));
        }
    }
    let trimmed = native_hint.trim();
    if !trimmed.is_empty() && Path::new(trimmed).is_absolute() {
        let p = PathBuf::from(trimmed);
        if p.exists() {
            return Ok(Some(p));
        }
    }
    Ok(crate::media_providers::resolve_waveform_asset_path_for(
        &project,
        native_hint,
        &dir,
        Some(asset_id),
    )
    .ok()
    .filter(|p| p.exists()))
}
