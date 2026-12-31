//! Domain module: mask_intel.rs — native promptable segmentation, neural VOS sequence tracking, and matte staging.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Emitter, Manager, State};

use ner_mask_intel::{
    extract_contour_points, refine_frame, select_connected_foreground, MatteFormat, MatteSetSpec,
    MatteSetStager, MediaTime, NativePromptSegmentationEngine, PromptPolarity,
    SegmentationBackend, SegmentationRequest, SelectionPrompt, TrackingState,
};
use crate::mask_tracking::find_mask;
use crate::AppState;

fn load_mask_engine<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<NativePromptSegmentationEngine, String> {
    const BUNDLE: &str = "sam2.1-tiny-video-onnx";
    let mut candidates = Vec::new();
    if let Ok(root) = app.path().app_data_dir() {
        candidates.push(root.join("models").join("masks").join(BUNDLE));
    }
    if let Ok(root) = app.path().resource_dir() {
        candidates.push(root.join("models").join("masks").join(BUNDLE));
    }
    for path in candidates {
        if path.join("vision_encoder.onnx").exists() {
            return NativePromptSegmentationEngine::try_load_sam2(&path, true)
                .map_err(|e| format!("Invalid mask model at {}: {e}", path.display()));
        }
    }
    Ok(NativePromptSegmentationEngine::default())
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptInput {
    pub r#type: String,
    pub position: [f32; 2],
    pub polarity: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentFrameResponse {
    pub confidence: f32,
    pub bounds_norm: [f32; 4],
    pub width: u32,
    pub height: u32,
    pub mask_id: Option<String>,
    pub clip_id: Option<String>,
    pub matte_r8: Option<Vec<u8>>,
    pub contour_points: Option<Vec<[f32; 2]>>,
    pub source_path: String,
    pub source_ms: f64,
    pub decoded_pts_ms: f64,
    pub backend_id: String,
    pub project_epoch: String,
    pub revision: u64,
}

/// Persist the exact alpha returned by a selection, as an immutable seed matte.
/// The caller attaches the returned reference through the normal project command.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreSelectionMatteInput {
    pub clip_id: String,
    pub project_epoch: String,
    pub revision: u64,
    pub width: u32,
    pub height: u32,
    pub pts_us: i64,
    pub data_base64: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredSelectionMatte {
    pub set_id: String,
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub pts_us: i64,
}

#[tauri::command]
pub(crate) async fn octavius_mask_store_selection_matte(
    app: tauri::AppHandle,
    input: StoreSelectionMatteInput,
) -> Result<StoredSelectionMatte, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        store_selection_matte(&state, input)
    }).await.map_err(|e| format!("Selection matte worker failed: {e}"))?
}

fn store_selection_matte(
    state: &AppState,
    input: StoreSelectionMatteInput,
) -> Result<StoredSelectionMatte, String> {
    use base64::Engine as _;
    let size = (input.width as usize).checked_mul(input.height as usize)
        .filter(|&n| n > 0 && n <= 64 * 1024 * 1024)
        .ok_or("Invalid selection matte dimensions")?;
    if input.data_base64.len() > size.div_ceil(3) * 4 {
        return Err("Selection matte exceeds its declared dimensions".into());
    }
    let alpha = base64::engine::general_purpose::STANDARD.decode(input.data_base64.as_bytes())
        .map_err(|e| format!("Decode selection matte: {e}"))?;
    if alpha.len() != size || input.pts_us < 0 {
        return Err("Invalid selection matte data or timestamp".into());
    }
    let store = state.store.lock();
    if store.epoch().to_string() != input.project_epoch || store.revision() != input.revision
        || !store.project.clips.contains_key(&input.clip_id)
    {
        return Err("Selection superseded by a project change".into());
    }
    let base = state.assets_base.lock().clone();
    let root = crate::commands::mattes::matte_asset_root(&base, &store.project.id, &store.project.name)?;
    drop(store);
    let set_id = format!("matte-{}", uuid::Uuid::new_v4());
    let spec = MatteSetSpec {
        set_id: set_id.clone(), version: 1, width: input.width, height: input.height,
        format: MatteFormat::R8Unorm, fps: 1.0, total_frames: 1,
        expected_pts_us: vec![input.pts_us],
    };
    let temp = std::env::temp_dir().join("octavius-matte-staging");
    std::fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let mut stage = MatteSetStager::begin(&temp, &uuid::Uuid::new_v4().to_string(), spec)
        .map_err(|e| e.to_string())?;
    if let Err(e) = stage.append(input.pts_us, &alpha) {
        stage.abort();
        return Err(e.to_string());
    }
    let store = state.store.lock();
    if store.epoch().to_string() != input.project_epoch || store.revision() != input.revision {
        stage.abort();
        return Err("Selection superseded by a project change".into());
    }
    stage.finish(&root).map_err(|e| e.to_string())?;
    drop(store);
    Ok(StoredSelectionMatte {
        set_id, version: 1, width: input.width, height: input.height, pts_us: input.pts_us,
    })
}

/// Resolve clip-local mask times through the same source mapping as scene evaluation.
pub(crate) fn resolve_mask_source_times(
    project: &octavius_core::model::Project, clip_id: &str, local_times: &[f64],
) -> Result<Vec<f64>, String> {
    let clip = project.clips.get(clip_id).ok_or("Selection clip no longer exists")?;
    let duration = clip.display.to - clip.display.from;
    if local_times.iter().any(|t| !t.is_finite() || *t < 0.0 || *t >= duration) {
        return Err("Mask time is outside the clip".into());
    }
    let scene = octavius_playback::scene::project_to_state(project);
    let evaluated = scene.clips.iter().find(|c| c.id == clip_id)
        .ok_or("Selection clip cannot be evaluated")?;
    local_times.iter().map(|t| {
        let source = ner_evaluation::clip_eval::source_time::resolve_source_time(
            evaluated, scene.keyframe_tracks.get(clip_id), evaluated.display.from + t,
            false, evaluated.display.from, evaluated.trim.from,
        ).local_ms;
        if source.is_finite() && source >= 0.0 { Ok(source) }
        else { Err("Selection source time is invalid".into()) }
    }).collect()
}

/// Prompt segmentation command using the native segmentation backend on a source frame.
#[tauri::command]
pub(crate) async fn octavius_mask_segment_frame<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    clip_id: Option<String>,
    mask_id: Option<String>,
    time_ms: Option<f64>,
    prompts: Vec<PromptInput>,
) -> Result<SegmentFrameResponse, String> {
    let mds_span = crate::mds::begin_span(
        octavius_mds::schema::EventKind::Span,
        octavius_mds::schema::Subsystem::AiMask,
        "mask_segment_frame",
        None,
        None,
    )
    .map(|s| s.with_ids(clip_id.clone().unwrap_or_default(), mask_id.clone().unwrap_or_default()));
    let engine = load_mask_engine(&app)?;
    let mut native_prompts = Vec::new();

    for p in &prompts {
        let pol = if p.polarity.as_deref() == Some("negative") { PromptPolarity::Negative } else { PromptPolarity::Positive };
        native_prompts.push(SelectionPrompt::Point { position: p.position, polarity: pol });
    }
    if native_prompts.is_empty() {
        native_prompts.push(SelectionPrompt::Point { position: [0.5, 0.5], polarity: PromptPolarity::Positive });
    }

    // time_ms is a timeline coordinate. Use the same mapping as the scene,
    // including trim, reverse and keyframed speed, before asking the decoder.
    let cid = clip_id.as_deref().ok_or("A clip is required for segmentation")?;
    let (project, providers, epoch, revision) = {
        let store = state.store.lock();
        (store.project.clone(), state.media.snapshot(&store.project), store.epoch(), store.revision())
    };
    let clip = project.clips.get(cid).ok_or("Selection clip no longer exists")?;
    let timeline_ms = time_ms.unwrap_or(clip.display.from);
    if !timeline_ms.is_finite() || timeline_ms < clip.display.from || timeline_ms >= clip.display.to {
        return Err("Selection time is outside the clip".into());
    }
    let source_ms = resolve_mask_source_times(&project, cid, &[timeline_ms - clip.display.from])?[0];
    let source_path = clip.details.get("src").and_then(|v| v.as_str())
        .ok_or("Selection clip has no source")?.to_string();
    let provider = providers.get(&source_path).ok_or("Selection source is unavailable")?;
    let frame = provider.get_frame(source_ms).map_err(|e| format!("Selection frame decode failed: {e}"))?;
    if frame.synthetic || !ner_decoder::is_valid_frame(&frame) || !frame.pts_ms.is_finite() {
        return Err("Selection decoder returned an invalid or synthetic frame".into());
    }
    let (w, h, decoded_pts_ms) = (frame.width, frame.height, frame.pts_ms);
    let rgba_bytes = frame.data;
    let pts_us = (decoded_pts_ms * 1000.0).round() as i64;
    let req = SegmentationRequest {
        image_rgba: &rgba_bytes,
        width: w,
        height: h,
        prompts: &native_prompts,
        reference_time: MediaTime::new(pts_us, 1, 1_000_000)
            .unwrap_or_else(|| MediaTime::new(0, 1, 1000).unwrap()),
    };

    let mut res = match engine.segment_frame(&req) {
        Ok(res) => res,
        Err(e) => {
            if let Some(span) = mds_span {
                span.finish_error(
                    octavius_mds::schema::ErrorClass::Inference,
                    &e.to_string(),
                );
            }
            return Err(e.to_string());
        }
    };

    let norm_seeds: Vec<[f32; 2]> = prompts
        .iter()
        .filter(|p| p.polarity.as_deref() != Some("negative"))
        .map(|p| p.position)
        .collect();
    select_connected_foreground(&mut res.matte.data, res.matte.width, res.matte.height, &norm_seeds);

    let active_pixels = res.matte.data.iter().filter(|&&a| a > 32).count();
    let total_pixels = (res.matte.width * res.matte.height) as usize;
    let pct = (active_pixels as f32 / total_pixels.max(1) as f32) * 100.0;
    println!(
        "[mask_intel] segment: size={}x{}, prompts={}, active={:.1}% ({} px), bounds={:?}, conf={:.2}",
        res.matte.width, res.matte.height, prompts.len(), pct, active_pixels, res.bounds_norm, res.confidence
    );

    let contour = extract_contour_points(&res.matte.data, res.matte.width, res.matte.height, 36);

    if let Some(span) = mds_span {
        span.with_detail(format!(
            "size={}x{} prompts={} active_pct={:.1} confidence={:.2}",
            res.matte.width, res.matte.height, prompts.len(), pct, res.confidence
        ))
        .finish_ok();
    }

    // A result from a replaced project or changed clip must never be published.
    {
        let store = state.store.lock();
        if store.epoch() != epoch || store.revision() != revision {
            return Err("Selection superseded by a project change".into());
        }
    }
    Ok(SegmentFrameResponse {
        source_path,
        source_ms,
        decoded_pts_ms,
        backend_id: engine.backend_id().to_string(),
        project_epoch: epoch.to_string(),
        revision,
        confidence: res.confidence,
        bounds_norm: res.bounds_norm,
        width: res.matte.width,
        height: res.matte.height,
        mask_id,
        clip_id,
        matte_r8: Some(res.matte.data),
        contour_points: if contour.is_empty() { None } else { Some(contour) },
    })
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatteRefineInput {
    pub width: u32,
    pub height: u32,
    pub feather: f32,
    pub expansion: f32,
    pub invert: bool,
    pub data: Vec<u8>,
}

/// Signed-distance field matte edge refinement (feathering, dilation, erosion).
#[tauri::command]
pub(crate) fn octavius_mask_refine_matte(
    input: MatteRefineInput,
) -> Result<Vec<u8>, String> {
    let time = MediaTime::new(0, 1, 1000).unwrap();
    let frame = std::sync::Arc::new(
        ner_mask_intel::MatteFrame::from_r8(
            input.width,
            input.height,
            time,
            input.data,
            1.0,
        )
        .map_err(|e| e.to_string())?,
    );

    let settings = ner_mask_intel::MatteRefine::from_norms(
        (input.feather as f64) / (input.width as f64).max(1.0),
        (input.expansion as f64) / (input.width as f64).max(1.0),
    );

    let refined = refine_frame(&frame, settings).unwrap_or(frame);
    Ok(refined.data.clone())
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackSequenceInput {
    pub request_id: Option<String>,
    pub clip_id: String,
    pub mask_id: String,
    pub times_ms: Vec<f64>,
    pub direction: Option<String>,
    pub method: Option<String>,
    pub source_start_ms: Option<f64>,
    pub source_rate: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackSequenceResponse {
    pub keyframes: Vec<crate::mask_tracking::MaskKeyframe>,
    pub last_tracked_frame: i64,
    pub lost_reason: Option<String>,
    pub cancelled: bool,
    pub state: TrackingState,
    pub confidence: f32,
    pub matte_set_id: String,
    pub matte_version: u32,
}

type MaskTrackCancelMap =
    parking_lot::Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>;

/// Register `flag` as the active cancellation token for `req_id`, cancelling
/// any previously registered run with the same ID (`Ordering::Release`).
fn register_mask_track_cancel(
    cancels: &MaskTrackCancelMap,
    req_id: &str,
    flag: &Arc<AtomicBool>,
) {
    let previous = {
        let mut runs = cancels.lock();
        runs.insert(req_id.to_string(), Arc::clone(flag))
    };
    if let Some(previous_flag) = previous {
        previous_flag.store(true, Ordering::Release);
    }
}

/// Remove `req_id` from `mask_track_cancels` ONLY when the currently stored
/// `Arc` is still this run's flag — a superseded older run must never remove
/// its successor's cancellation token.
fn remove_mask_track_cancel_if_owner(
    cancels: &MaskTrackCancelMap,
    req_id: &str,
    flag: &Arc<AtomicBool>,
) {
    let mut runs = cancels.lock();
    if runs
        .get(req_id)
        .is_some_and(|current| Arc::ptr_eq(current, flag))
    {
        runs.remove(req_id);
    }
}

/// RAII cleanup so EVERY exit path out of the tracking worker (early `?` on
/// decode/segment/stage errors, panic unwind, normal return, cancellation)
/// unregisters only its own cancel flag and never leaks map entries.
struct MaskTrackCancelGuard<'a> {
    cancels: &'a MaskTrackCancelMap,
    req_id: &'a str,
    flag: &'a Arc<AtomicBool>,
}

impl Drop for MaskTrackCancelGuard<'_> {
    fn drop(&mut self) {
        remove_mask_track_cancel_if_owner(self.cancels, self.req_id, self.flag);
    }
}

fn cancelled_track_sequence_response(
    matte_set_id: String,
    matte_version: u32,
) -> TrackSequenceResponse {
    TrackSequenceResponse {
        keyframes: Vec::new(),
        last_tracked_frame: 0,
        lost_reason: None,
        cancelled: true,
        state: TrackingState::Tracking,
        confidence: 0.0,
        matte_set_id,
        matte_version,
    }
}

/// Video Object Segmentation (VOS) sequence tracking and dense matte staging.
#[tauri::command]
pub(crate) async fn octavius_mask_track_sequence(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    input: TrackSequenceInput,
) -> Result<TrackSequenceResponse, String> {
    let (project_id, project_name, providers, base, src, seed_prompts, epoch, revision, project) = {
        let store = state.store.lock();
        let project = store.project.clone();
        let clip = project
            .clips
            .get(&input.clip_id)
            .ok_or_else(|| format!("clip {} not found", input.clip_id))?;
        let src = clip
            .details
            .get("src")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| format!("clip {} has no media src", input.clip_id))?;
        let mask = find_mask(clip, &input.mask_id)
            .ok_or_else(|| format!("mask {} not found", input.mask_id))?;
        let mut raw_prompts: Vec<(f32, f32, bool)> = Vec::new();
        if let Some(pts_arr) = mask.get("promptPoints").and_then(|v| v.as_array()) {
            for p in pts_arr {
                let px = p.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let py = p.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let positive = p.get("positive").and_then(|v| v.as_bool()).unwrap_or(true);
                raw_prompts.push((px, py, positive));
            }
        }
        (
            project.id.clone(),
            project.name.clone(),
            state.media.snapshot(&project),
            state.assets_base.lock().clone(),
            src,
            raw_prompts,
            store.epoch(),
            store.revision(),
            project,
        )
    };

    let clip_id = input.clip_id.clone();
    let mask_id = input.mask_id.clone();
    if input.direction.as_deref() == Some("both") {
        return Err("Bidirectional neural tracking is not supported".into());
    }
    let times_ms = input.times_ms;
    if times_ms.is_empty() {
        return Err("No frame times specified for sequence tracking".into());
    }

    if times_ms.len() > 100_000 {
        return Err("Too many mask frames requested".into());
    }
    // Legacy scalar source hints cannot represent reverse or animated speed.
    // The captured project is authoritative for every requested source frame.
    let source_times = resolve_mask_source_times(&project, &clip_id, &times_ms)?;

    let cancel_flag = Arc::new(AtomicBool::new(false));
    let req_id = input.request_id.clone().unwrap_or_else(|| format!("vos-{}", input.mask_id));
    register_mask_track_cancel(&state.mask_track_cancels, &req_id, &cancel_flag);

    // Move all blocking ONNX engine construction, decode, segmentation and
    // recurrent propagation off the async command executor onto a blocking
    // worker thread via Tauri's async runtime (shell tokio lacks rt-multi-thread).
    tauri::async_runtime::spawn_blocking(move || {
        let mds_lease = if crate::mds::fast_active() {
            Some(crate::mds::begin_work(
                octavius_mds::activity::RuntimeWorkKind::MaskInference,
            ))
        } else {
            None
        };
        let mds_span = crate::mds::begin_span(
            octavius_mds::schema::EventKind::Span,
            octavius_mds::schema::Subsystem::AiRotoscope,
            "mask_track_sequence",
            None,
            None,
        )
        .map(|s| s.with_ids(format!("clip:{clip_id}"), format!("mask:{mask_id}")));
        let state = app.state::<AppState>();
        let app_state: &AppState = state.inner();
        let _cancel_guard = MaskTrackCancelGuard {
            cancels: &app_state.mask_track_cancels,
            req_id: &req_id,
            flag: &cancel_flag,
        };
        let is_superseded = || {
            let cancels = app_state.mask_track_cancels.lock();
            cancels
                .get(&req_id)
                .map_or(false, |cur| !Arc::ptr_eq(cur, &cancel_flag))
        };

        // Published matte sets are immutable. Each run owns a fresh set so
        // retracking cannot silently reuse pixels from a previous run.
        let matte_set_id = format!("matte-{}", uuid::Uuid::new_v4());
        let matte_version = 1u32;

        if cancel_flag.load(Ordering::Relaxed) || is_superseded() {
            return Ok(cancelled_track_sequence_response(matte_set_id, matte_version));
        }

        let provider = providers
            .get(&src)
            .ok_or_else(|| format!("no provider for {src}"))?;
        let (src_w, src_h) = provider.dimensions();

        let seed_prompts: Vec<SelectionPrompt> = {
            let mut out: Vec<SelectionPrompt> = seed_prompts
                .iter()
                .map(|&(px, py, positive)| SelectionPrompt::Point {
                    position: [
                        px / src_w.max(1) as f32,
                        py / src_h.max(1) as f32,
                    ],
                    polarity: if positive {
                        PromptPolarity::Positive
                    } else {
                        PromptPolarity::Negative
                    },
                })
                .collect();
            if out.is_empty() {
                out.push(SelectionPrompt::Point {
                    position: [0.5, 0.5],
                    polarity: PromptPolarity::Positive,
                });
            }
            out
        };

        // Per-call engine construction only: ort 2.0.0-rc.2 Send+Sync and
        // DirectML single-threaded dispatch concurrency are unverified, so
        // NO global engine/session cache is introduced here.
        let engine = load_mask_engine(&app)?;
        if times_ms.len() > 1 && !engine.has_live_neural_engine() {
            return Err("Temporal tracking requires a loaded neural backend".into());
        }
        engine.set_tracking_frame_count(times_ms.len()).map_err(|e| e.to_string())?;
        if cancel_flag.load(Ordering::Relaxed) || is_superseded() {
            return Ok(cancelled_track_sequence_response(matte_set_id, matte_version));
        }

        // Step 1: Decode seed frame and initialize recurrent memory
        let seed_t = times_ms[0];
        let seed_frame = provider
            .get_frame(source_times[0])
            .map_err(|e| format!("decode seed frame: {e}"))?;
        if seed_frame.synthetic || !ner_decoder::is_valid_frame(&seed_frame) {
            return Err("decode seed frame returned invalid or synthetic pixels".into());
        }
        let (sw, sh) = (seed_frame.width, seed_frame.height);

        let seed_pts_us = (seed_t * 1000.0).round() as i64;
        let seed_req = SegmentationRequest {
            image_rgba: &seed_frame.data,
            width: sw,
            height: sh,
            prompts: &seed_prompts,
            reference_time: MediaTime::new(seed_pts_us, 1, 1_000_000)
                .unwrap_or_else(|| MediaTime::new(0, 1, 1000).unwrap()),
        };

        let seed_res = engine.segment_frame(&seed_req).map_err(|e| e.to_string())?;
        let mut current_matte = seed_res.matte;

        // Step 2: Initialize MatteSetStager (unique per-run staging directory
        // so an older superseded run never writes into its successor's folder).
        let staging_nonce = uuid::Uuid::new_v4();
        let expected_pts_us: Vec<i64> =
            times_ms.iter().map(|&t| (t * 1000.0).round() as i64).collect();
        let spec = MatteSetSpec {
            set_id: matte_set_id.clone(),
            version: matte_version,
            width: sw,
            height: sh,
            format: MatteFormat::R8Unorm,
            fps: 30.0,
            total_frames: times_ms.len() as u32,
            expected_pts_us,
        };
        let staging_temp = std::env::temp_dir().join("octavius-matte-staging");
        let mut stager = MatteSetStager::begin(
            &staging_temp,
            &format!("stage-{staging_nonce}"),
            spec,
        )
        .map_err(|e| e.to_string())?;

        if let Err(e) = stager.append(seed_pts_us, &current_matte.data) {
            stager.abort();
            return Err(e.to_string());
        }

        if cancel_flag.load(Ordering::Relaxed) || is_superseded() {
            stager.abort();
            return Ok(cancelled_track_sequence_response(matte_set_id, matte_version));
        }

        let mut last_tracked_frame = 0i64;
        let mut lost_reason = None;
        let mut cancelled = false;
        let mut final_state = TrackingState::Tracking;
        let mut total_conf = current_matte.confidence;
        let mut frame_count = 1usize;

        // Step 3: Recurrent VOS tracking across sequence — cancellation checked
        // around every decode, propagation, and stage append step.
        for (i, &t) in times_ms.iter().enumerate().skip(1) {
            if cancel_flag.load(Ordering::Relaxed) || is_superseded() {
                cancelled = true;
                break;
            }

            let media_time = source_times[i];
            let frame = match provider.get_frame(media_time) {
                Ok(f) => f,
                Err(e) => {
                    lost_reason = Some(format!("decode failed at frame {i}: {e}"));
                    final_state = TrackingState::Failed;
                    break;
                }
            };
            if frame.synthetic || !ner_decoder::is_valid_frame(&frame)
                || frame.width != sw || frame.height != sh
            {
                lost_reason = Some(format!("invalid or changed frame at index {i}"));
                final_state = TrackingState::Failed;
                break;
            }
            if cancel_flag.load(Ordering::Relaxed) || is_superseded() {
                cancelled = true;
                break;
            }

            let pts_us = (t * 1000.0).round() as i64;
            let target_pts = MediaTime::new(pts_us, 1, 1_000_000)
                .unwrap_or_else(|| MediaTime::new(0, 1, 1000).unwrap());

            let (mut next_matte, report) = match engine.propagate_track(
                &current_matte,
                &frame.data,
                frame.width,
                frame.height,
                target_pts,
            ) {
                Ok(pair) => pair,
                Err(e) => {
                    lost_reason = Some(format!("tracking error at frame {i}: {e}"));
                    final_state = TrackingState::Failed;
                    break;
                }
            };

            if cancel_flag.load(Ordering::Relaxed) || is_superseded() {
                cancelled = true;
                break;
            }

            if report.state == TrackingState::Lost || report.state == TrackingState::OutOfFrame {
                next_matte.data.fill(0);
                final_state = report.state;
                lost_reason = Some(format!("object disappeared at frame {i}"));
            } else {
                last_tracked_frame = i as i64;
                final_state = report.state;
            }

            if let Err(e) = stager.append(pts_us, &next_matte.data) {
                stager.abort();
                return Err(e.to_string());
            }
            total_conf += report.confidence;
            frame_count += 1;
            current_matte = next_matte;

            if (i % 2 == 0) || i + 1 == times_ms.len() {
                let _ = app.emit(
                    "octavius://mask-track-progress",
                    serde_json::json!({
                        "requestId": req_id,
                        "clipId": clip_id,
                        "maskId": mask_id,
                        "done": i + 1,
                        "total": times_ms.len(),
                        "state": format!("{:?}", final_state),
                        "confidence": report.confidence,
                    }),
                );
            }
        }

        // Step 4: Promote staged mattes ONLY when this run completed and was
        // not superseded. Cancelled or superseded runs abort their temp dir so
        // partial frames never overwrite a prior valid set or race a newer run.
        let superseded = is_superseded() || cancel_flag.load(Ordering::Relaxed);
        if cancelled || superseded || final_state == TrackingState::Failed {
            stager.abort();
            if final_state == TrackingState::Failed {
                return Err(lost_reason.unwrap_or_else(|| "Mask tracking failed".into()));
            }
        } else {
            let assets_root = match crate::commands::mattes::matte_asset_root(
                &base,
                &project_id,
                &project_name,
            ) {
                Ok(root) => root,
                Err(e) => {
                    stager.abort();
                    return Err(e);
                }
            };
            // Publication belongs to the exact project snapshot used for inference.
            // Keep replacement and content edits outside this final ownership check.
            let store = app_state.store.lock();
            if store.epoch() != epoch || store.revision() != revision
                || cancel_flag.load(Ordering::Relaxed) || is_superseded()
            {
                stager.abort();
                return Ok(cancelled_track_sequence_response(matte_set_id, matte_version));
            }
            stager.finish(&assets_root).map_err(|e| format!("Publish matte set: {e}"))?;
            drop(store);
            app_state
                .matte_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .invalidate_mask(&matte_set_id);
            // Step 5: Refresh native preview matte provider.
            let _ = crate::commands::mattes::sync_preview_matte(app_state, true);
        }

        if let Some(span) = mds_span {
            let span = span.with_detail(format!(
                "frames={} cancelled={} superseded={} state={:?}",
                frame_count, cancelled, superseded, final_state
            ));
            if cancelled || superseded {
                span.finish(
                    octavius_mds::schema::Outcome::Cancelled,
                    octavius_mds::schema::ErrorClass::Cancelled,
                );
            } else {
                span.finish_ok();
            }
        }
        drop(mds_lease);
        Ok(TrackSequenceResponse {
            keyframes: Vec::new(),
            last_tracked_frame,
            lost_reason,
            cancelled: cancelled || superseded,
            state: final_state,
            confidence: if frame_count > 0 { total_conf / frame_count as f32 } else { 0.0 },
            matte_set_id,
            matte_version,
        })
    })
    .await
    .map_err(|e| format!("mask sequence tracking worker failed: {e}"))?
}

/// Core invalidation logic shared by the Tauri command and unit tests.
/// Invalidates dependent render caches ONLY when at least one cached matte
/// entry was actually removed, avoiding unnecessary global cache clears.
pub(crate) fn invalidate_mask_range_inner(
    state: &AppState,
    mask_id: &str,
    from_micros: i64,
    direction: ner_mask_intel::TrackDirection,
) -> usize {
    let removed = state
        .matte_cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .invalidate_for_direction(mask_id, from_micros, direction);
    if removed > 0 {
        state.invalidate_render_caches();
    }
    removed
}

/// Invalidate cache entries by dependency direction on the shared app cache.
#[tauri::command]
pub(crate) fn octavius_mask_invalidate_range(
    state: State<'_, AppState>,
    mask_id: String,
    from_micros: i64,
    direction: Option<String>,
) -> usize {
    let dir = match direction.as_deref() {
        Some("backward") => ner_mask_intel::TrackDirection::Backward,
        Some("both") | Some("bidirectional") => ner_mask_intel::TrackDirection::Bidirectional,
        _ => ner_mask_intel::TrackDirection::Forward,
    };
    invalidate_mask_range_inner(&state, &mask_id, from_micros, dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_mask_intel::{MatteFrame, MediaTime, TrackDirection};

    #[test]
    fn mask_track_cancel_supersession_and_ptr_eq_cleanup_semantics() {
        let map: MaskTrackCancelMap = parking_lot::Mutex::new(std::collections::HashMap::new());
        let first = Arc::new(AtomicBool::new(false));
        let second = Arc::new(AtomicBool::new(false));

        register_mask_track_cancel(&map, "req-1", &first);
        assert!(!first.load(Ordering::Acquire));

        // Same request ID supersedes: old flag set with Release, map points to new.
        register_mask_track_cancel(&map, "req-1", &second);
        assert!(first.load(Ordering::Acquire));
        assert!(!second.load(Ordering::Acquire));

        // Old run finishing (or unwinding) must NOT remove successor's entry.
        remove_mask_track_cancel_if_owner(&map, "req-1", &first);
        {
            let runs = map.lock();
            assert_eq!(runs.len(), 1);
            assert!(Arc::ptr_eq(runs.get("req-1").unwrap(), &second));
        }

        // Distinct req_id runs are independent and never cross-cancel.
        let other = Arc::new(AtomicBool::new(false));
        register_mask_track_cancel(&map, "req-2", &other);
        assert!(!other.load(Ordering::Acquire));
        assert!(!second.load(Ordering::Acquire));
        remove_mask_track_cancel_if_owner(&map, "req-2", &other);
        assert_eq!(map.lock().len(), 1);

        // Owner removal cleans up only its own flag.
        remove_mask_track_cancel_if_owner(&map, "req-1", &second);
        assert!(map.lock().is_empty());
    }

    #[test]
    fn mask_track_cancel_guard_cleans_map_on_early_exit_and_unwind() {
        let map: MaskTrackCancelMap = parking_lot::Mutex::new(std::collections::HashMap::new());
        {
            let flag = Arc::new(AtomicBool::new(false));
            register_mask_track_cancel(&map, "early", &flag);
            let _guard = MaskTrackCancelGuard { cancels: &map, req_id: "early", flag: &flag };
            // Simulate early `?` return via scope drop.
        }
        assert!(map.lock().is_empty(), "early exit must not leak map entry");

        // Panic unwind inside blocking worker still runs Drop and preserves successor.
        let map_ref = &map;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let old_flag = Arc::new(AtomicBool::new(false));
            register_mask_track_cancel(map_ref, "p", &old_flag);
            let _guard = MaskTrackCancelGuard { cancels: map_ref, req_id: "p", flag: &old_flag };
            let new_flag = Arc::new(AtomicBool::new(false));
            register_mask_track_cancel(map_ref, "p", &new_flag);
            panic!("simulated worker panic after supersession");
        }));
        assert!(result.is_err());
        let runs = map.lock();
        assert_eq!(runs.len(), 1, "unwinding superseded run must not delete successor entry");
    }

    #[test]
    fn invalidate_for_direction_clears_shared_app_state_cache() {
        let state = AppState::new();
        let make_frame = |pts_us: i64| {
            Arc::new(
                MatteFrame::from_r8(
                    16,
                    16,
                    MediaTime::new(pts_us, 1, 1_000_000).unwrap(),
                    vec![200u8; 256],
                    1.0,
                )
                .unwrap(),
            )
        };
        {
            let mut cache = state.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
            assert!(cache.put("mask-a", "rev-1", make_frame(0)));
            assert!(cache.put("mask-a", "rev-1", make_frame(1000)));
            assert!(cache.put("mask-a", "rev-1", make_frame(2000)));
            assert!(cache.put("mask-b", "rev-1", make_frame(2000)));
        }
        let removed = state
            .matte_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .invalidate_for_direction("mask-a", 1000, TrackDirection::Forward);
        assert_eq!(removed, 2);
        let mut cache = state.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        assert!(cache.get("mask-a", 0, "rev-1").is_some());
        assert!(cache.get("mask-a", 1000, "rev-1").is_none());
        assert!(cache.get("mask-a", 2000, "rev-1").is_none());
        assert!(cache.get("mask-b", 2000, "rev-1").is_some());
    }

    #[test]
    fn preview_matte_provider_populates_and_invalidates_shared_app_state_cache() {
        use ner_mask_intel::MatteFormat;
        use ner_protocol::resource_pressure::ResourcePressureTier;

        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("octavius-matte-int-{unique}"));
        let staging = base.join("staging");
        std::fs::create_dir_all(&staging).unwrap();

        let state = AppState::new();
        {
            *state.assets_base.lock() = base.clone();
            let mut store = state.store.lock();
            store.project.id = "proj-matte-int".to_string();
            store.project.name = "MatteIntegration".to_string();
            let mut clip = crate::tests::helpers::blob_sourced_video_clip("track-1");
            clip.id = "clip-m".to_string();
            clip.rotoscope_matte_set_id = Some("matte-m1".to_string());
            clip.rotoscope_matte_version = Some(1);
            store.project.clips.insert(clip.id.clone(), clip);
        }

        let res = (|| -> Result<(), String> {
            let (project_id, project_name) = {
                let s = state.store.lock();
                (s.project.id.clone(), s.project.name.clone())
            };
            let assets_root =
                crate::commands::mattes::matte_asset_root(&base, &project_id, &project_name)?;
            let spec = MatteSetSpec {
                set_id: "matte-m1".to_string(),
                version: 1,
                width: 4,
                height: 2,
                format: MatteFormat::R8Unorm,
                fps: 30.0,
                total_frames: 3,
                expected_pts_us: vec![0, 33_333, 66_667],
            };
            let mut stager =
                MatteSetStager::begin(&staging, "stage-m1", spec).map_err(|e| e.to_string())?;
            stager.append(0, &[10u8; 8]).map_err(|e| e.to_string())?;
            stager
                .append(33_333, &[20u8; 8])
                .map_err(|e| e.to_string())?;
            stager
                .append(66_667, &[30u8; 8])
                .map_err(|e| e.to_string())?;
            stager.finish(&assets_root).map_err(|e| e.to_string())?;

            // Force preview matte sync: installs DirectoryMatteProvider sharing state.matte_cache.
            assert!(crate::commands::mattes::sync_preview_matte(&state, true)?);
            let provider = state
                .preview_matte_provider()
                .ok_or_else(|| "preview matte provider missing".to_string())?;

            // Consumer reads populate state.matte_cache and return the exact cached Arc.
            let t0 = MediaTime::new(0, 1, 1_000_000).unwrap();
            let t1 = MediaTime::new(33_333, 1, 1_000_000).unwrap();
            let t2 = MediaTime::new(66_667, 1, 1_000_000).unwrap();
            let f0 = provider
                .get_matte("matte-m1", t0)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "missing t0".to_string())?;
            let f0_hit = provider
                .get_matte("matte-m1", t0)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "missing t0 hit".to_string())?;
            assert!(Arc::ptr_eq(&f0, &f0_hit));
            let _ = provider
                .get_matte("matte-m1", t1)
                .map_err(|e| e.to_string())?;
            let _ = provider
                .get_matte("matte-m1", t2)
                .map_err(|e| e.to_string())?;

            {
                let cache = state.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
                assert_eq!(cache.len("matte-m1"), 3);
                assert_eq!(cache.retained_bytes(), 24);
                assert_eq!(cache.accounting_bytes(), 24);
            }

            // Range invalidation removes real entries from the shared cache.
            let removed = state
                .matte_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .invalidate_for_direction("matte-m1", 33_333, TrackDirection::Forward);
            assert_eq!(removed, 2);
            {
                let cache = state.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
                assert_eq!(cache.len("matte-m1"), 1);
                assert_eq!(cache.retained_bytes(), 8);
                assert_eq!(cache.accounting_bytes(), 8);
            }

            // Critical pressure triggers reclamation while external Arc `f0` stays valid.
            {
                let mut cache = state.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
                let _ = cache.set_byte_budget(16);
                let freed = cache.reclaim_for_tier(ResourcePressureTier::Critical);
                assert_eq!(freed, 8);
                assert_eq!(cache.retained_bytes(), 0);
                assert_eq!(cache.accounting_bytes(), 0);
            }
            assert_eq!(f0.data, vec![10u8; 8]);
            Ok(())
        })();

        let _ = std::fs::remove_dir_all(&base);
        res.unwrap();
    }

    #[test]
    fn invalidate_mask_range_invalidates_frame_cache_only_when_entries_removed() {
        use octavius_playback::frame_cache::{FrameKey, RgbaFrame};

        let state = AppState::new();
        let make_frame = |pts_us: i64| {
            Arc::new(
                MatteFrame::from_r8(
                    16,
                    16,
                    MediaTime::new(pts_us, 1, 1_000_000).unwrap(),
                    vec![180u8; 256],
                    1.0,
                )
                .unwrap(),
            )
        };
        {
            let mut cache = state.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
            assert!(cache.put("matte-r1", "rev-1", make_frame(0)));
            assert!(cache.put("matte-r1", "rev-1", make_frame(33_333)));
        }

        let key = FrameKey::new(0, 16, 16);
        let initial_rev = state.preview_snapshot.revision();
        {
            let mut fc = state.frame_cache.lock();
            fc.set_revision(initial_rev);
            fc.insert(key, RgbaFrame::new(16, 16, vec![255u8; 16 * 16 * 4]), 30.0);
        }

        // Non-matching set_id removes 0 matte entries -> frame_cache stays intact.
        assert_eq!(
            invalidate_mask_range_inner(&state, "matte-absent", 0, TrackDirection::Forward),
            0
        );
        assert_eq!(state.preview_snapshot.revision(), initial_rev);
        assert!(state.frame_cache.lock().contains(key));

        // Out-of-range forward invalidation removes 0 entries -> frame_cache stays intact.
        assert_eq!(
            invalidate_mask_range_inner(&state, "matte-r1", 100_000, TrackDirection::Forward),
            0
        );
        assert_eq!(state.preview_snapshot.revision(), initial_rev);
        assert!(state.frame_cache.lock().contains(key));

        // Matching range removes 1 entry -> stale rendered frame MUST be invalidated.
        assert_eq!(
            invalidate_mask_range_inner(&state, "matte-r1", 33_333, TrackDirection::Forward),
            1
        );
        assert!(state.preview_snapshot.revision() > initial_rev);
        assert!(!state.frame_cache.lock().contains(key));
    }
}
