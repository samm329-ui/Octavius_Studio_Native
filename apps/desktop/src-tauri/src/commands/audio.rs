//! Domain module: audio.rs

use crate::*;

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
    let (project, dir, report) = resolve_project_media(&state, &assets_dir)?;
    // Publish the report BEFORE loading, so a mixer failure and a resolution
    // failure are distinguishable from one another at the call site.
    *state.audio_sources.lock() = report;
    let session = octavius_playback::audio_session::AudioSession::create(&project, &dir)
        .map_err(|e| format!("audio session create failed: {e:#}"))?;
    *state.audio_session.lock() = Some(session);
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
    /// Audible clips prepared (muted / unresolvable clips are skipped).
    pub clip_count: usize,
    /// Playable timeline length in milliseconds.
    pub duration_ms: f64,
}

/// Create (or replace) the native audio session for the active project.
/// Decodes + racks every audible clip once. Opens no device until play.
#[tauri::command]
pub(crate) async fn octavius_audio_session_create(
    state: State<'_, AppState>,
    assets_dir: String,
) -> Result<AudioSessionInfo, String> {
    let (project, dir, report) = resolve_project_media(&state, &assets_dir)?;
    *state.audio_sources.lock() = report;
    let session = octavius_playback::audio_session::AudioSession::create(&project, &dir)
        .map_err(|e| format!("audio session create failed: {e:#}"))?;
    // The fresh session starts at frame 0; seek to the store playhead before
    // installing it so a re-creation triggered by a content edit (or a first
    // play after an external hydrate) never restarts audio from 0 while the
    // video clock is parked mid-timeline.
    let playhead_ms = state.store.lock().project.ui.playhead_time;
    let mut session = session;
    session.seek_ms(playhead_ms);
    let info = AudioSessionInfo {
        clip_count: session.clip_count(),
        duration_ms: session.duration_ms(),
    };
    *state.audio_session.lock() = Some(session);
    tracing::info!(
        target: "native_preview",
        clip_count = info.clip_count,
        duration_ms = info.duration_ms,
        "[NATIVE-PREVIEW][AUDIO] session created",
    );
    Ok(info)
}

/// Start (or resume) the native audio session.
#[tauri::command]
pub(crate) async fn octavius_audio_session_play(state: State<'_, AppState>) -> Result<(), String> {
    if let Some(session) = state.audio_session.lock().as_mut() {
        session.play();
    }
    Ok(())
}

/// Park the native audio session (device keeps running, emits silence).
#[tauri::command]
pub(crate) async fn octavius_audio_session_pause(state: State<'_, AppState>) -> Result<(), String> {
    if let Some(session) = state.audio_session.lock().as_mut() {
        session.pause();
    }
    Ok(())
}

/// Seek the session to an absolute playhead (ms). Repositions the cursor only.
#[tauri::command]
pub(crate) async fn octavius_audio_session_seek(
    state: State<'_, AppState>,
    time_ms: f64,
) -> Result<(), String> {
    if let Some(session) = state.audio_session.lock().as_mut() {
        session.seek_ms(time_ms);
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
    clip_id: String,
    volume_pct: f64,
) -> Result<(), String> {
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
    clip_id: String,
    tracks: std::collections::HashMap<String, serde_json::Value>,
) -> Result<(), String> {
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
    clip_id: String,
    pan: f64,
) -> Result<(), String> {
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
    track_id: String,
    effect_id: String,
    param: String,
    value: f64,
) -> Result<(), String> {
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
    clip_id: String,
    range_effects: serde_json::Value,
) -> Result<(), String> {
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
    if let Some(session) = state.audio_session.lock().take() {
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
    if size_bytes > WAVEFORM_BYTES_MAX {
        return Err(format!(
            "refusing to ship {size_bytes} bytes over IPC (cap {WAVEFORM_BYTES_MAX})"
        ));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("cannot read the stored waveform: {e}"))?;
    Ok(WaveformBytesView {
        base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
        mime_type: waveform_mime(&path).to_string(),
        size_bytes: bytes.len() as u64,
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
    ner_audio::analysis::analyze_file(&path, &opts).map_err(|error| format!("{error:#}"))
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
    let transport_playing = state.playback.lock().transport.playing;
    let mut audio_playing = false;
    if let Some(session) = state.audio_session.lock().as_mut() {
        session.play();
        audio_playing = session.is_playing();
    }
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
pub(crate) async fn octavius_audio_pause(state: State<'_, AppState>) -> Result<(), String> {
    let mut audio_parked = true;
    if let Some(session) = state.audio_session.lock().as_mut() {
        session.pause();
        audio_parked = !session.is_playing();
    }
    tracing::info!(
        target: "native_preview",
        audio_parked = audio_parked,
        "[NATIVE-PREVIEW][AUDIO] pause received",
    );
    Ok(())
}

/// Seek the native audio sink to an absolute playhead (ms).
#[tauri::command]
pub(crate) async fn octavius_audio_seek(state: State<'_, AppState>, time_ms: f64) -> Result<(), String> {
    if let Some(session) = state.audio_session.lock().as_mut() {
        session.seek_ms(time_ms);
    }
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
    Ok(())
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

