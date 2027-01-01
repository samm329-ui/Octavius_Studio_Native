//! Domain module: audio_lab.rs
//!
//! Audio Lab voice cleanup over project-stored audio. Both commands resolve
//! the clip's `nativePath` inside THIS project's storage (same resolver as
//! `octavius_audio_analyze`), decode through ner-audio's symphonia→ffmpeg
//! chain (never a second decoder, so lab/preview/export hear identical
//! samples), slice the clip's trim range, and run the vendored
//! `octavius-audio-lab-core` chain in `spawn_blocking` — this work is seconds
//! of CPU at most and must never sit on the Tauri main thread.
//!
//! `octavius_audio_lab_process` renders a preview WAV into the project cache
//! and returns measurements (the exact `ProcessResult` shape the standalone
//! web UI consumes, path-based instead of base64). `octavius_audio_lab_apply`
//! renders the same chain once, publishes the WAV through the shared
//! staging/hash/register tail (the `octavius_extract_audio` path), and
//! returns the new asset — the caller repoints the clip in one facade batch.
//! Fail-closed: any error leaves the project untouched (no dispatch has
//! happened on the TS side yet, and staging files are removed on error).

use crate::*;
use octavius_audio_lab_core::process::{process_buffer, ProcessOutcome};
use octavius_audio_lab_core::AudioBuffer;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Bounded wait for the shared audio lane (same budget as media imports).
const LAB_SLOT_WAIT: Duration = Duration::from_secs(45);

/// Single-flight preview renders (the standalone server serializes renders
/// the same way: each holds several full-buffer copies).
static LAB_PROCESSING: AtomicBool = AtomicBool::new(false);

struct ProcessingGuard;
impl Drop for ProcessingGuard {
    fn drop(&mut self) {
        LAB_PROCESSING.store(false, Ordering::SeqCst);
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Deterministic settings fingerprint (serde_json maps are key-sorted, so
/// equal states hash equal regardless of TS key order).
fn settings_hash(state: &serde_json::Value) -> String {
    let text = serde_json::to_string(state).unwrap_or_default();
    format!("{:016x}", fnv1a(text.as_bytes()))
}

fn source_fingerprint(path: &Path) -> Result<(u64, u64, String), String> {
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("cannot read source media at {}: {e:#}", path.display()))?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let canonical = path
        .canonicalize()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string_lossy().to_string());
    Ok((meta.len(), mtime_ns, canonical))
}

/// Resolve `native_path` inside the active project's assets dir — the same
/// project-scoped refusal `octavius_audio_analyze` applies.
fn resolve_lab_source(state: &AppState, native_path: &str) -> Result<(PathBuf, PathBuf), String> {
    let dir = state.sync_project_assets()?;
    let project = {
        let store = state.store.lock();
        store.project.clone()
    };
    let resolved = media_providers::resolve_waveform_asset_path(&project, native_path, &dir)
        .map_err(|error| error.to_string())?;
    Ok((dir, resolved))
}

/// Analyze only bounded source windows. The UI receives quantized display
/// levels, never PCM or a full-file WAV.
fn timeline_spectrogram(
    path: &Path,
    start_ms: f64,
    end_ms: f64,
    cols: usize,
    rows: usize,
    stream: Option<usize>,
) -> Result<Vec<u8>, String> {
    use ner_audio::{AudioDecoderPolicy, AudioMixer};
    if !start_ms.is_finite() || !end_ms.is_finite() || start_ms < 0.0
        || end_ms <= start_ms || end_ms - start_ms > 86_400_000.0
        || !(1..=768).contains(&cols) || !(1..=256).contains(&rows)
    {
        return Err("invalid timeline spectrogram range or dimensions".into());
    }
    type CacheKey = (PathBuf, u64, u128, u64, u64, usize, usize, Option<usize>);
    static CACHE: std::sync::OnceLock<parking_lot::Mutex<std::collections::VecDeque<(CacheKey, Vec<u8>)>>> =
        std::sync::OnceLock::new();
    let metadata = std::fs::metadata(path).map_err(|e| format!("cannot read spectrogram source: {e}"))?;
    let modified = metadata.modified().ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let key = (path.to_path_buf(), metadata.len(), modified, start_ms.to_bits(),
        end_ms.to_bits(), cols, rows, stream);
    let cache = CACHE.get_or_init(Default::default);
    {
        let mut entries = cache.lock();
        if let Some(index) = entries.iter().position(|(k, _)| *k == key) {
            let entry = entries.remove(index).expect("located cache entry");
            let result = entry.1.clone();
            entries.push_back(entry);
            return Ok(result);
        }
    }
    let (probe_rate, probe_channels) = AudioMixer::probe_decode_geometry(path)
        .map_err(|e| format!("cannot probe spectrogram source: {e:#}"))?;
    let estimate = u64::from(probe_rate.max(48_000))
        .saturating_mul(u64::from(probe_channels.max(2)))
        .saturating_mul(17 * 4 * 3)
        .saturating_add(8 * 1024 * 1024);
    if estimate > 512 * 1024 * 1024 {
        return Err("spectrogram decode exceeds the memory budget".into());
    }
    let _reservation = ner_protocol::resource_pressure::reserve_foreground_for(ner_protocol::resource_pressure::WorkKind::AudioAnalysis, estimate)
        .ok_or_else(|| "spectrogram deferred under memory pressure".to_string())?;
    let mixer = AudioMixer::new(48_000, 2);
    let mut result = vec![0; cols * rows];
    let mut col = 0;
    let mut geometry: Option<(u32, usize, usize)> = None;
    while col < cols {
        let window_start = match geometry {
            Some((rate, hop, _)) => start_ms + col as f64 * hop as f64 * 1000.0 / f64::from(rate),
            None => start_ms,
        };
        if window_start >= end_ms { break; }
        let needed_ms = geometry.map_or(16_000.0, |(rate, hop, fft)| {
            let frames = (cols - 1 - col).saturating_mul(hop).saturating_add(fft);
            (frames as f64 * 1000.0 / f64::from(rate)).min(16_000.0)
        });
        let window_end = (window_start + needed_ms).min(end_ms);
        let (decoded, origin_ms, _) = mixer.decode_audio_range_selected(
            path, window_start, Some(window_end), AudioDecoderPolicy::Auto, stream, &|| false,
        ).map_err(|e| format!("spectrogram decode failed: {e:#}"))?;
        let rate = decoded.sample_rate;
        let channels = usize::from(decoded.channels);
        if rate == 0 || channels == 0 || !origin_ms.is_finite() {
            return Err("invalid spectrogram audio geometry".into());
        }
        let (hop, fft_size) = if let Some((r, hop, fft_size)) = geometry {
            if r != rate { return Err("spectrogram sample rate changed".into()); }
            (hop, fft_size)
        } else {
            let hop = (((end_ms - start_ms) * f64::from(rate) / 1000.0) as usize / cols).max(1);
            let mut fft_size = 1024;
            while fft_size < 8192 && fft_size < hop.saturating_mul(2) { fft_size *= 2; }
            geometry = Some((rate, hop, fft_size));
            (hop, fft_size)
        };
        let origin_frame = (origin_ms * f64::from(rate) / 1000.0).round() as i64;
        let start_frame = (start_ms * f64::from(rate) / 1000.0).round() as i64;
        let end_frame = (end_ms * f64::from(rate) / 1000.0).round() as i64;
        let window_end_frame = (window_end * f64::from(rate) / 1000.0).round() as i64;
        let mut starts = Vec::new();
        while col + starts.len() < cols {
            let frame = start_frame.saturating_add(((col + starts.len()) * hop) as i64);
            if frame >= end_frame { break; }
            if !starts.is_empty() && frame.saturating_add(fft_size as i64) > window_end_frame
                && window_end < end_ms { break; }
            if frame < origin_frame { return Err("decoder skipped spectrogram source frames".into()); }
            starts.push((frame - origin_frame) as usize);
        }
        if starts.is_empty() { break; }
        let valid_frames = (end_frame - origin_frame).max(0) as usize;
        let valid_samples = valid_frames.saturating_mul(channels).min(decoded.samples.len());
        let tile = octavius_audio_lab_core::timeline_spectrogram::columns(
            &decoded.samples[..valid_samples], channels, rate, &starts, fft_size, rows,
        );
        if tile.len() != starts.len() * rows { return Err("invalid spectrogram tile".into()); }
        result[col * rows..(col + starts.len()) * rows].copy_from_slice(&tile);
        col += starts.len();
    }
    let mut entries = cache.lock();
    if entries.len() >= 16 { entries.pop_front(); }
    entries.push_back((key, result.clone()));
    Ok(result)
}

#[tauri::command]
pub(crate) async fn octavius_timeline_spectrogram(
    app: tauri::AppHandle,
    native_path: String,
    start_ms: f64,
    end_ms: f64,
    cols: usize,
    rows: usize,
    audio_stream: Option<usize>,
) -> Result<tauri::ipc::Response, String> {
    static SLOT: std::sync::OnceLock<std::sync::Arc<tokio::sync::Semaphore>> = std::sync::OnceLock::new();
    let slot = SLOT.get_or_init(|| std::sync::Arc::new(tokio::sync::Semaphore::new(1))).clone();
    let permit = tokio::time::timeout(Duration::from_secs(3), slot.acquire_owned())
        .await.map_err(|_| "spectrogram worker busy".to_string())?
        .map_err(|_| "spectrogram worker stopped".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let state = app.state::<AppState>();
        let (_, path) = resolve_lab_source(&state, &native_path)?;
        timeline_spectrogram(&path, start_ms, end_ms, cols, rows, audio_stream)
            .map(tauri::ipc::Response::new)
    }).await.map_err(|e| format!("spectrogram worker failed: {e}"))?
}

/// Decode the source and slice `[in_ms, out_ms)` (source ms, `None` = file
/// bounds) into a planar buffer. Trimmed length is preserved exactly, so a
/// baked file drops into the clip without moving the timeline.
fn decode_trimmed(
    path: &Path,
    in_ms: Option<f64>,
    out_ms: Option<f64>,
    expected_geometry: (u32, u16),
) -> Result<AudioBuffer, String> {
    let mixer = ner_audio::AudioMixer::new(48_000, 2);
    let start_ms = in_ms.filter(|v| v.is_finite()).unwrap_or(0.0).max(0.0);
    let limit_ms = start_ms + 1_800_001.0;
    let end_ms = out_ms.filter(|v| v.is_finite()).unwrap_or(limit_ms).min(limit_ms);
    if end_ms <= start_ms {
        return Err("empty clip range for Audio Lab (trim covers no audio)".to_string());
    }
    let (decoded, _) = mixer.decode_audio_range(path, start_ms, Some(end_ms))
        .map_err(|e| format!("audio decode failed: {e:#}"))?;
    if (decoded.sample_rate, decoded.channels) != expected_geometry {
        return Err("Audio Lab source geometry changed after admission; retry the operation".into());
    }
    let channels = (decoded.channels.max(1)) as usize;
    let total_frames = decoded.samples.len() / channels;
    let start = 0;
    let end = total_frames;
    if end <= start {
        return Err("empty clip range for Audio Lab (trim covers no audio)".to_string());
    }
    if (end - start) > decoded.sample_rate as usize * 1800 {
        return Err(format!(
            "clip range too long for Audio Lab ({} min > 30 min max)",
            (end - start) / decoded.sample_rate as usize / 60
        ));
    }
    let mut planar: Vec<Vec<f32>> = vec![Vec::with_capacity(end - start); channels];
    for frame in start..end {
        let base = frame * channels;
        for (c, ch) in planar.iter_mut().enumerate() {
            ch.push(decoded.samples[base + c]);
        }
    }
    Ok(AudioBuffer {
        sample_rate: decoded.sample_rate,
        channels: planar,
    })
}

fn encode_wav(buf: &AudioBuffer) -> Result<Vec<u8>, String> {
    craft_audio::encode(
        buf,
        &craft_audio::EncodeOptions::new(craft_audio::EncodeFormat::Wav)
            .with_bit_depth(craft_audio::BitDepth::Float32),
    )
    .map_err(|e| format!("wav encode failed: {e}"))
}

struct LabReservation {
    _permit: ner_protocol::resource_pressure::AttributedWork<ner_protocol::resource_pressure::ForegroundReservation>,
    geometry: (u32, u16),
}

fn reserve_lab_work(path: &Path, in_ms: Option<f64>, out_ms: Option<f64>)
    -> Result<LabReservation, String>
{
    let geometry = ner_audio::AudioMixer::probe_decode_geometry(path)
        .map_err(|e| format!("cannot probe Audio Lab source: {e:#}"))?;
    let start = in_ms.filter(|v| v.is_finite()).unwrap_or(0.0).max(0.0);
    let duration = out_ms.filter(|v| v.is_finite()).map(|end| (end - start).min(1_800_001.0))
        .unwrap_or(1_800_001.0);
    let estimate = octavius_audio_lab_core::work_budget::estimated_working_set(geometry.0, geometry.1, duration)?;
    // Audio Lab is a user-requested whole-buffer job. It shares the hard
    // ceiling with background reservations and remains single-flight.
    let permit = ner_protocol::resource_pressure::reserve_foreground_for(ner_protocol::resource_pressure::WorkKind::AudioLab, estimate)
        .ok_or_else(|| format!("Audio Lab needs an estimated {} MiB; select a shorter range or retry under lower memory pressure", estimate.div_ceil(1024 * 1024)))?;
    tracing::info!(estimated_bytes = estimate, rate = geometry.0, channels = geometry.1, "Audio Lab work admitted");
    Ok(LabReservation { _permit: permit, geometry })
}

/// True peak measured on the encoded-then-decoded bytes (the standalone
/// server's exported-file measurement), falling back to the in-memory value.
fn exported_true_peak(bytes: &[u8], fallback: f32) -> f32 {
    craft_audio::decode(bytes, Some("wav"))
        .map(|(_, b)| octavius_audio_lab_core::measure_true_peak_db(&b))
        .unwrap_or(fallback)
}

fn outcome_json(
    out: &ProcessOutcome,
    audio_path: &Path,
    true_peak_exported: f32,
    audition: &str,
) -> serde_json::Value {
    serde_json::json!({
        "ok": true,
        "audioPath": audio_path.to_string_lossy().to_string(),
        "audition": audition,
        "nrProfileSource": out.nr_profile_source,
        "nrProfileDurationSec": out.nr_profile_duration_sec,
        "nrReductionDb": out.nr_reduction_db,
        "nrMode": out.nr_mode,
        "lufsBefore": out.lufs_before,
        "lufsAfter": out.lufs_after,
        "peakDbAfter": out.peak_db_after,
        "truePeakDbAfter": out.true_peak_after,
        "truePeakDbExported": true_peak_exported,
        "manualFilledRegions": out.manual_filled_regions,
        "durationSec": out.duration_sec,
        "sampleRate": out.sample_rate,
        "channels": out.channels,
        "peaks": out.peaks,
        "origPeaks": out.orig_peaks,
        "residualPeaks": out.residual_peaks,
        "spectrogram": { "cols": 240, "rows": 96, "data": out.spectrogram },
        "speechLeakageDb": out.speech_leakage_db,
        "nrProfileSpectrumDb": out.nr_profile_spectrum_db,
        "spectrum": out.spectrum,
        "clicks": out.clicks,
        "clicksRemoved": out.clicks_removed,
    })
}

/// Render a preview of the cleanup chain over one clip's trim range.
/// The preview WAV lands in `<project assets>/audio-lab-cache/` (never
/// registered as an asset); the TS side plays it via the asset URL.
#[tauri::command]
pub(crate) async fn octavius_audio_lab_process(
    app: tauri::AppHandle,
    native_path: String,
    in_ms: Option<f64>,
    out_ms: Option<f64>,
    fx_state: serde_json::Value,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<serde_json::Value, String> {
        if LAB_PROCESSING.swap(true, Ordering::SeqCst) {
            return Err("another Audio Lab render is in progress, please retry".to_string());
        }
        let _guard = ProcessingGuard;
        let state = app.state::<AppState>();
        let shell_state: &AppState = &state;
        let (dir, resolved) = resolve_lab_source(shell_state, &native_path)?;
        let reservation = reserve_lab_work(&resolved, in_ms, out_ms)?;
        let (size, mtime_ns, _canonical) = source_fingerprint(&resolved)?;
        let buf = decode_trimmed(&resolved, in_ms, out_ms, reservation.geometry)?;
        let out = process_buffer(buf, &fx_state)?;
        let bytes = encode_wav(&out.audition)?;
        let true_peak_exported = exported_true_peak(&bytes, out.true_peak_after);
        let cache_dir = dir.join("audio-lab-cache");
        std::fs::create_dir_all(&cache_dir)
            .map_err(|e| format!("cannot create Audio Lab cache dir: {e}"))?;
        let key = fnv1a(
            format!(
                "{}|{}|{}|{:?}|{:?}|{}",
                resolved.to_string_lossy(),
                size,
                mtime_ns,
                in_ms,
                out_ms,
                settings_hash(&fx_state)
            )
            .as_bytes(),
        );
        let cache_path = cache_dir.join(format!("lab-{key:016x}.wav"));
        std::fs::write(&cache_path, &bytes)
            .map_err(|e| format!("cannot write Audio Lab preview: {e}"))?;
        let audition = fx_state
            .get("audition")
            .and_then(|v| v.as_str())
            .unwrap_or("cleaned")
            .to_string();
        Ok(outcome_json(
            &out,
            &cache_path,
            true_peak_exported,
            &audition,
        ))
    })
    .await
    .map_err(|e| format!("audio-lab worker failed: {e}"))?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PreparedAudioLabResult {
    #[serde(flatten)]
    result: ImportResult,
    /// Absent for an existing deduplicated asset. New assets are registered
    /// with the clip update in the caller's fenced transaction.
    asset: Option<octavius_core::model::MediaAsset>,
}

/// Bake into project-owned storage without changing the project. The caller
/// registers the asset and repoints the clip in one fenced transaction.
#[tauri::command]
pub(crate) async fn octavius_audio_lab_apply(
    app: tauri::AppHandle,
    native_path: String,
    in_ms: Option<f64>,
    out_ms: Option<f64>,
    fx_state: serde_json::Value,
    display_name: Option<String>,
    expected_epoch: Option<String>,
) -> Result<PreparedAudioLabResult, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<PreparedAudioLabResult, String> {
        let state = app.state::<AppState>();
        let shell_state: &AppState = &state;
        let _slot = lock_audio_lane(shell_state, LAB_SLOT_WAIT)?;
        let assets_base = shell_state.assets_base.lock().clone();
        let (project_id, project_name, project_epoch) = {
            let store = shell_state.store.lock();
            let epoch = store.epoch();
            if expected_epoch.as_ref().is_some_and(|e| e != &epoch.to_string()) {
                return Err("The project changed before Audio Lab started".into());
            }
            (store.project.id.clone(), store.project.name.clone(), epoch)
        };
        let (_dir, resolved) = resolve_lab_source(shell_state, &native_path)?;
        let (source_size, mtime_ns, canonical_source) = source_fingerprint(&resolved)?;
        let settings = settings_hash(&fx_state);
        let stem = resolved
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("audio")
            .to_string();
        let display_name = display_name.unwrap_or_else(|| format!("{stem} (Cleaned).wav"));

        // Dedupe: same source fingerprint + range + settings already baked.
        {
            let store = shell_state.store.lock();
            if store.epoch() != project_epoch {
                return Err("The project changed during Audio Lab".into());
            }
            if let Some(existing) = store.project.media_assets.iter().find(|a| {
                if a.kind != "audio" {
                    return false;
                }
                let is_on_disk = a
                    .native_path
                    .as_ref()
                    .map(|p| Path::new(p).exists())
                    .unwrap_or(false);
                if !is_on_disk {
                    return false;
                }
                if let Some(probe) = &a.probe {
                    if let Some(lab) = probe.get("audio_lab") {
                        return lab.get("source_path").and_then(|v| v.as_str())
                            == Some(canonical_source.as_str())
                            && lab.get("source_size").and_then(|v| v.as_u64())
                                == Some(source_size)
                            && lab.get("source_mtime_ns").and_then(|v| v.as_u64())
                                == Some(mtime_ns)
                            && lab.get("in_ms").and_then(|v| v.as_f64()) == in_ms
                            && lab.get("out_ms").and_then(|v| v.as_f64()) == out_ms
                            && lab.get("settings_hash").and_then(|v| v.as_str())
                                == Some(settings.as_str());
                    }
                }
                false
            }) {
                let path_str = existing.native_path.clone().unwrap_or_default();
                let size_bytes = std::fs::metadata(&path_str).map(|m| m.len()).unwrap_or(0);
                return Ok(PreparedAudioLabResult { result: ImportResult {
                    id: existing.id.clone(),
                    name: existing.name.clone(),
                    source_name: existing.name.clone(),
                    kind: "audio".to_string(),
                    duration_ms: existing.duration.map(|s| s * 1000.0),
                    width: None,
                    height: None,
                    fps: None,
                    rotation_deg: None,
                    vfr: false,
                    path: path_str,
                    size_bytes,
                    mime: "audio/wav".to_string(),
                    storage_mode: existing
                        .storage_mode
                        .as_ref()
                        .map(|m| m.as_str().to_string())
                        .unwrap_or_else(|| "managed".to_string()),
                    content_hash: existing.content_hash.clone(),
                }, asset: None });
            }
        }

        let reservation = reserve_lab_work(&resolved, in_ms, out_ms)?;
        let buf = decode_trimmed(&resolved, in_ms, out_ms, reservation.geometry)?;
        let out = process_buffer(buf, &fx_state)?;
        let bytes = encode_wav(&out.cleaned)?;

        let staging = octavius_app::asset_store::allocate_ingest_staging(
            &assets_base,
            &project_id,
            &project_name,
            "wav",
        )
        .map_err(|e| format!("cannot allocate audio-lab staging: {e}"))?;
        if let Err(e) = std::fs::write(&staging, &bytes) {
            let _ = std::fs::remove_file(&staging);
            return Err(format!("cannot write cleaned audio staging: {e}"));
        }
        let never_cancel = || false;
        let stored = octavius_app::asset_store::publish_staged_file_timed(
            &assets_base,
            &project_id,
            &project_name,
            &staging,
            &display_name,
            &never_cancel,
        )
        .map(|(asset, _timing)| asset)
        .map_err(|error| {
            let _ = std::fs::remove_file(&staging);
            error.to_string()
        })?;

        let prepared = octavius_app::media_ops::prepare_import_with_provenance(
            &stored.path, None, Some(stored.hash.clone()), None,
        ).map_err(|e| format!("{e:#}"))?;
        let mut probe = prepared.probe.map(serde_json::to_value).transpose()
            .map_err(|e| e.to_string())?.unwrap_or_else(|| serde_json::json!({}));
        probe.as_object_mut().ok_or("invalid audio probe")?.insert(
            "audio_lab".into(), serde_json::json!({
                "source_path": canonical_source, "source_size": source_size,
                "source_mtime_ns": mtime_ns, "in_ms": in_ms, "out_ms": out_ms,
                "settings_hash": settings, "format": "wav-float32",
                "sample_rate": out.sample_rate, "channels": out.channels,
            }),
        );
        if shell_state.store.lock().epoch() != project_epoch {
            return Err("The project changed during Audio Lab".into());
        }
        let path = stored.path.to_string_lossy().into_owned();
        let asset = octavius_core::model::MediaAsset {
            id: prepared.id.clone(), name: display_name.clone(), kind: "audio".into(),
            duration: prepared.duration_ms.map(|ms| ms / 1000.0),
            width: prepared.width, height: prepared.height, fps: prepared.fps,
            probe: Some(probe), persist_status: None, asset_ref: Some(prepared.id.clone()),
            decode_strategy: None, native_path: Some(path.clone()), source_url: None,
            provenance: None, storage_mode: Some(prepared.storage_mode),
            content_hash: Some(stored.hash.clone()), size_bytes: Some(stored.size_bytes),
            source_review: None, proxy: None,
        };
        let result = ImportResult {
            id: prepared.id, name: display_name.clone(), source_name: display_name,
            kind: "audio".into(), duration_ms: prepared.duration_ms,
            width: None, height: None, fps: prepared.fps, rotation_deg: prepared.rotation_deg,
            vfr: prepared.vfr, path, size_bytes: stored.size_bytes, mime: "audio/wav".into(),
            storage_mode: "managed".into(), content_hash: Some(stored.hash),
        };
        Ok(PreparedAudioLabResult { result, asset: Some(asset) })
    })
    .await
    .map_err(|e| format!("audio-lab worker failed: {e}"))?
}
