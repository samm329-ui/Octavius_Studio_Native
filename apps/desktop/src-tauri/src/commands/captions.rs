//! Tauri adapter for the native, offline caption engine.
//!
//! Every command here is a thin typed bridge to `octavius-captions`. No Python
//! service, no port 8000, no runtime package install, no network at inference.
//! Heavy work runs in `spawn_blocking` so the webview never freezes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use octavius_captions::caption_layer::{segments_to_caption_layers, validate_layers_with_duration};
use octavius_captions::models::manager::{
    download_model, import_local, list_installed, models_dir, profile_summary,
};
use octavius_captions::models::manifest::{roles, ModelRole, ProfileEntry};
use octavius_captions::{
    run_pipeline, CaptionOptions, EngineBundle, Intensity, Language, PipelineConfig, Profile,
};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::AppState;

/// Per-job cancellation tokens. Two concurrent jobs can never share a flag.
#[derive(Default)]
pub struct CaptionJobs {
    pub(crate) generation: HashMap<String, Arc<AtomicBool>>,
    pub(crate) downloads: HashMap<String, Arc<AtomicBool>>,
}

/// Guarantees a token is removed even on panic/cancel inside the worker.
struct TokenGuard {
    app: AppHandle,
    job_id: String,
    generation: bool,
}

impl Drop for TokenGuard {
    fn drop(&mut self) {
        let state = self.app.state::<AppState>();
        let mut jobs = state.caption_jobs.lock();
        if self.generation {
            jobs.generation.remove(&self.job_id);
        } else {
            jobs.downloads.remove(&self.job_id);
        }
    }
}

/// Guaranteed cleanup of the ffmpeg WAV scratch directory.
struct TempWavDir(PathBuf);

impl Drop for TempWavDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const MODEL_EVENT: &str = "octavius://captions-model-event";
const PROGRESS_EVENT: &str = "octavius://captions-progress";

use super::captions_dto::{
    parse_profile, parse_role, err, Capabilities, CaptionLayerDto, CaptionWordDto, GenerateProgress,
    GenerateResult, ModelEvent, ModelInfo,
};

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| format!("app data dir unavailable: {e}"))
}

fn model_infos(profile: Profile, dir: &Path) -> Vec<ModelInfo> {
    let states = list_installed(profile, dir);
    roles(profile).iter().map(|role| {
        let m = octavius_captions::models::manifest::entry(profile, *role);
        ModelInfo {
            role: role.as_str().to_string(),
            state: states.get(role.as_str()).map(|s| s.as_str().to_string())
                .unwrap_or_else(|| "NotInstalled".to_string()),
            filename: m.filename.clone(),
            bytes: m.approx_bytes,
            sha256: m.sha256.clone(),
        }
    }).collect()
}

fn emit_model(app: &AppHandle, profile: Profile, role: ModelRole, state: &str,
              downloaded: u64, total: u64, message: &str) {
    let _ = app.emit(MODEL_EVENT, ModelEvent {
        profile: profile.as_str().to_string(), role: role.as_str().to_string(),
        state: state.to_string(), downloaded, total,
        percent: if total == 0 { 0 } else { ((downloaded as f64 / total as f64) * 100.0) as i32 },
        message: message.to_string(),
    });
}

/// Capability facts + the two explicit tiers. The editor uses this to present
/// a real choice instead of silently picking a model for the user.
#[tauri::command]
pub(crate) fn octavius_captions_probe(app: AppHandle) -> Result<serde_json::Value, String> {
    let dir = data_dir(&app)?;
    let mut sys = sysinfo::System::new().map_err(|e| format!("system info unavailable: {e}"))?;
    sys.refresh_memory();
    let gib = 1024u64 * 1024 * 1024;
    let total_ram_gb = sys.total_memory() / gib;
    let available_ram_gb = sys.available_memory() / gib;
    let disks = sysinfo::Disks::new_with_refreshed_list()
        .map_err(|e| format!("disk info unavailable: {e}"))?;
    let available_disk_gb = disks.iter()
        .find(|d| dir.starts_with(d.mount_point()))
        .map(|d| d.available_space() / gib)
        .unwrap_or(0);
    let q: ProfileEntry = profile_summary(Profile::Quality);
    let recommend = if total_ram_gb >= q.min_ram_gb as u64
        && available_disk_gb >= q.approx_download_bytes / gib + 1 {
        "quality"
    } else {
        "lite"
    };
    let profiles = [Profile::Quality, Profile::Lite].iter().map(|p| {
        let s = profile_summary(*p);
        serde_json::json!({
            "id": p.as_str(),
            "displayName": s.display_name,
            "minRamGb": s.min_ram_gb,
            "approxDownloadBytes": s.approx_download_bytes,
            "models": model_infos(*p, &dir),
        })
    }).collect::<Vec<_>>();
    Ok(serde_json::json!({
        "capabilities": Capabilities {
            total_ram_gb, available_ram_gb, available_disk_gb,
            recommended_profile: recommend.to_string(),
        },
        "profiles": profiles,
    }))
}

#[tauri::command]
pub(crate) fn octavius_captions_status(app: AppHandle, profile: String) -> Result<serde_json::Value, String> {
    let p = parse_profile(&profile)?;
    Ok(serde_json::json!(model_infos(p, &data_dir(&app)?)))
}

/// One-time, explicit download. Streams to `.part`, verifies SHA-256, then
/// publishes atomically. Progress and cancellation are live over Tauri events.
#[tauri::command]
pub(crate) async fn octavius_captions_download(
    app: AppHandle,
    state: State<'_, AppState>,
    profile: String,
    job_id: String,
) -> Result<serde_json::Value, String> {
    let p = parse_profile(&profile)?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut jobs = state.caption_jobs.lock();
        if jobs.downloads.contains_key(&job_id) {
            return Err("CAPTION_JOB_ALREADY_RUNNING".to_string());
        }
        jobs.downloads.insert(job_id.clone(), Arc::clone(&cancel));
    }
    tauri::async_runtime::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let _guard = TokenGuard { app: app.clone(), job_id: job_id.clone(), generation: false };
        let dir = data_dir(&app)?;
        let _ = std::fs::create_dir_all(models_dir(&dir));
        for role in roles(p) {
            let model = octavius_captions::models::manifest::entry(p, role);
            emit_model(&app, p, role, "Downloading", 0, model.approx_bytes, "");
            let a = app.clone();
            let result = download_model(p, role, &dir,
                |done, total| emit_model(&a, p, role, "Downloading", done, total, ""),
                || cancel.load(Ordering::SeqCst));
            match result {
                Ok(_) => emit_model(&app, p, role, "Installed", model.approx_bytes,
                                    model.approx_bytes, "verified and installed"),
                Err(e) => {
                    emit_model(&app, p, role, "Failed", 0, 0, &err(e.clone()));
                    return Err(err(e));
                }
            }
        }
        Ok(serde_json::json!(model_infos(p, &dir)))
    }).await.map_err(|e| format!("caption download worker failed: {e}"))?
}

#[tauri::command]
pub(crate) fn octavius_captions_cancel_download(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), String> {
    let jobs = state.caption_jobs.lock();
    let token = jobs
        .downloads
        .get(&job_id)
        .ok_or_else(|| format!("unknown caption download job: {job_id}"))?;
    token.store(true, Ordering::SeqCst);
    Ok(())
}

/// Air-gapped install of a verified local GGUF file.
#[tauri::command]
pub(crate) async fn octavius_captions_import(
    app: AppHandle, profile: String, role: String, path: String,
) -> Result<serde_json::Value, String> {
    let p = parse_profile(&profile)?;
    let r = parse_role(&role)?;
    tauri::async_runtime::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let dir = data_dir(&app)?;
        emit_model(&app, p, r, "ImportingLocal", 0, 0, "");
        import_local(Path::new(&path), r, p, None, &dir).map_err(err)?;
        emit_model(&app, p, r, "Installed", 0, 0, "local model verified and installed");
        Ok(serde_json::json!(model_infos(p, &dir)))
    }).await.map_err(|e| format!("caption import worker failed: {e}"))?
}

/// Generate caption layers from a media file. The native side performs the
/// 16 kHz mono PCM conversion so the crate's typed contract is exact.
#[tauri::command]
pub(crate) async fn octavius_captions_generate(
    app: AppHandle,
    state: State<'_, AppState>,
    source_path: String,
    language: String,
    intensity: String,
    profile: String,
    words_per_line: usize,
    job_id: String,
    range_start_s: Option<f64>,
    range_end_s: Option<f64>,
    detect_speakers: Option<bool>,
) -> Result<GenerateResult, String> {
    let p = parse_profile(&profile)?;
    // A Whisper language code (e.g. "hi", "ja", "sw") is forwarded unchanged;
    // Auto-detect is represented by an empty/auto request. The legacy enum is
    // only the prompt/scoring hint and must not reject a supported code.
    let normalized_language = language.trim().to_ascii_lowercase();
    // "hinglish" is a legacy prompt style, not a Whisper code (older callers
    // such as the AI transcribe path still send it). Map it to auto-detect
    // with the Hinglish prompt hint, exactly as the pre-registry backend did,
    // instead of rejecting it as an unsupported code.
    let hinglish_requested = normalized_language == "hinglish";
    let requested_code = if normalized_language.is_empty()
        || normalized_language == "auto"
        || hinglish_requested
    {
        None
    } else {
        Some(normalized_language)
    };
    if let Some(code) = requested_code.as_deref() {
        if !octavius_captions::language::is_supported_language(code) {
            return Err(format!("unsupported language code: {code}"));
        }
    }
    let lang = if hinglish_requested {
        Language::Hinglish
    } else {
        Language::parse(requested_code.as_deref().unwrap_or("hinglish"))
            .unwrap_or(Language::En)
    };
    let intensity = match intensity.as_str() {
        "none" => Intensity::None,
        "light" => Intensity::Light,
        "aggressive" => Intensity::Aggressive,
        _ => Intensity::Medium,
    };
    let cancel = Arc::new(AtomicBool::new(false));
    {
        // Single-flight policy (F9): at most one generation may load a model
        // at a time. A second, different job is rejected with a typed busy
        // error instead of loading a second Whisper state and competing for
        // CPU/RAM. The editor UI generates targets sequentially, so this
        // never blocks the normal flow.
        let mut jobs = state.caption_jobs.lock();
        if jobs.generation.contains_key(&job_id) {
            return Err("CAPTION_JOB_ALREADY_RUNNING".to_string());
        }
        if !jobs.generation.is_empty() {
            return Err("caption generation already in progress".to_string());
        }
        jobs.generation.insert(job_id.clone(), Arc::clone(&cancel));
    }
    tauri::async_runtime::spawn_blocking(move || -> Result<GenerateResult, String> {
        let _token = TokenGuard { app: app.clone(), job_id: job_id.clone(), generation: true };
        let dir = data_dir(&app)?;
        let ffmpeg = ner_decoder::find_ffmpeg().map_err(|e| format!("ffmpeg unavailable: {e:#}"))?;
        let tmp = TempWavDir(
            std::env::temp_dir().join(format!("octavius-captions-{}", uuid::Uuid::new_v4())),
        );
        std::fs::create_dir_all(&tmp.0).map_err(|e| e.to_string())?;
        let wav = tmp.0.join("audio.wav");
        let mut cmd = std::process::Command::new(&ffmpeg);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let range_start = range_start_s.unwrap_or(0.0);
        let range_end = range_end_s;
        if !range_start.is_finite() || range_start < 0.0
            || range_end.is_some_and(|end| !end.is_finite() || end <= range_start)
        {
            return Err("invalid caption source range".to_string());
        }
        let requested_range = range_end.map(|end| end - range_start);
        // Input-side seeking (-ss/-t before -i): ffmpeg seeks by timestamp
        // and decodes/discards to the exact requested sample, so a trimmed
        // clip no longer pays full-file decode time. Range behaviour was
        // verified sample-identical against output seeking on a generated
        // WAV; only the requested range is converted and transcribed.
        cmd.arg("-hide_banner").arg("-loglevel").arg("error").arg("-y");
        if range_start > 0.0 {
            cmd.arg("-ss").arg(format!("{range_start:.3}"));
        }
        if let Some(duration) = requested_range {
            cmd.arg("-t").arg(format!("{duration:.3}"));
        }
        cmd.arg("-i").arg(&source_path).arg("-vn");
        cmd.arg("-c:a").arg("pcm_s16le").arg("-ar").arg("16000").arg("-ac").arg("1")
            .arg(&wav)
            .stderr(std::process::Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("ffmpeg spawn failed: {e}"))?;
        let stderr = child.stderr.take();
        // Bounded wait (Increment G2): job cancellation now terminates
        // the conversion child instead of being consulted only after
        // ffmpeg exits on its own.
        let is_cancelled = || cancel.load(std::sync::atomic::Ordering::SeqCst);
        let (status, _stderr) = super::media::wait_child_bounded(
            &mut child,
            stderr,
            super::media::AUDIO_CONVERSION_TIMEOUT,
            Some(&is_cancelled),
            "ffmpeg audio conversion",
        )?;
        if !status.success() {
            return Err("audio conversion failed".to_string());
        }
        // One canonical resolver: the editor's explicit profile is honoured
        // only if it is verified-installed in the shared model root.
        let resolved = octavius_captions::models::resolver::resolve_profile(&dir, Some(p))
            .map_err(err)?;
        let engines = EngineBundle::installed(resolved, &dir, requested_code.as_deref()).map_err(err)?;
        engines.set_cancel_flag(Arc::clone(&cancel));
        let mut cfg = PipelineConfig::default();
        let words = words_per_line.clamp(1, 8);
        cfg.values.sentence_max_words = words;
        cfg.values.sentence_max_words_strict = words;
        let options = CaptionOptions {
            target_lang: lang, requested_language: requested_code.clone(),
            detect_speakers: detect_speakers.unwrap_or(false),
            intensity, profile: p,
            source_lang_override: None, data_dir: Some(dir),
            scoring_mode: octavius_captions::ScoringMode::KeywordOnly,
        };
        let a = app.clone();
        let result = run_pipeline(&wav, &options, &engines, &cfg,
            |ev| {
                let _ = a.emit(PROGRESS_EVENT, GenerateProgress {
                    job_id: job_id.clone(),
                    stage: ev.stage, percent: ev.percent, phase: ev.phase.as_str().to_string(),
                });
            },
            || cancel.load(Ordering::SeqCst),
        ).map_err(err)?;
        let layers = segments_to_caption_layers(&result);
        validate_layers_with_duration(&layers, result.audio_duration_s).map_err(err)?;
        Ok(GenerateResult {
            job_id: job_id.clone(),
            layers: layers.into_iter().map(|l| CaptionLayerDto {
                text: l.text, start_ms: (l.start * 1000.0) as i64,
                end_ms: (l.end * 1000.0) as i64, speaker: l.speaker,
                words: l.words.into_iter().map(|w| CaptionWordDto {
                    text: w.text, start_ms: (w.start * 1000.0) as i64,
                    end_ms: (w.end * 1000.0) as i64, score: w.score, bold: w.bold,
                    alignment: w.alignment.as_str().to_string(),
                    timing_confidence: w.timing_confidence,
                    speaker: w.speaker, speaker_overlap: w.speaker_overlap,
                }).collect(),
            }).collect(),
            audio_duration_s: result.audio_duration_s,
            total_chunks: result.metrics.total_chunks, accepted: result.metrics.accepted,
            rejected: result.metrics.rejected, avg_score: result.metrics.avg_score,
            job_id,
            requested_language: result.requested_language,
            detected_language: result.detected_language,
            detected_languages: result.detected_languages,
            mixed_language: result.mixed_language,
            warnings: result.warnings,
            source_offset_s: range_start,
            speaker_count: result.speaker_count,
        })
    }).await.map_err(|e| format!("caption generation worker failed: {e}"))?
}

#[tauri::command]
pub(crate) fn octavius_captions_cancel_generate(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), String> {
    let jobs = state.caption_jobs.lock();
    let token = jobs
        .generation
        .get(&job_id)
        .ok_or_else(|| format!("unknown caption generation job: {job_id}"))?;
    token.store(true, Ordering::SeqCst);
    Ok(())
}
