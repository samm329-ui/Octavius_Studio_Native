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
    _permit: ner_protocol::resource_pressure::ForegroundReservation,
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
    let permit = ner_protocol::resource_pressure::try_reserve_foreground(estimate)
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
