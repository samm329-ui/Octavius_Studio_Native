//! Domain module: mask_intel.rs — native promptable segmentation, neural VOS sequence tracking, and matte staging.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Emitter, State};

use ner_mask_intel::{
    extract_contour_points, refine_frame, select_connected_foreground, MatteFormat, MatteSetSpec,
    MatteSetStager, MediaTime, NativePromptSegmentationEngine, PromptPolarity,
    SegmentationBackend, SegmentationRequest, SelectionPrompt, TrackingState,
};
use crate::mask_tracking::find_mask;
use crate::AppState;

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
}

/// Prompt segmentation command using native offline neural inference on actual source frame.
#[tauri::command]
pub(crate) async fn octavius_mask_segment_frame(
    state: State<'_, AppState>,
    clip_id: Option<String>,
    mask_id: Option<String>,
    time_ms: Option<f64>,
    prompts: Vec<PromptInput>,
) -> Result<SegmentFrameResponse, String> {
    let engine = NativePromptSegmentationEngine::default();
    let mut native_prompts = Vec::new();

    for p in &prompts {
        let pol = if p.polarity.as_deref() == Some("negative") { PromptPolarity::Negative } else { PromptPolarity::Positive };
        native_prompts.push(SelectionPrompt::Point { position: p.position, polarity: pol });
    }
    if native_prompts.is_empty() {
        native_prompts.push(SelectionPrompt::Point { position: [0.5, 0.5], polarity: PromptPolarity::Positive });
    }

    let mut w = 128u32;
    let mut h = 128u32;
    let mut rgba_bytes = vec![128u8; 128 * 128 * 4];

    if let Some(ref cid) = clip_id {
        let (project, providers) = {
            let store = state.store.lock();
            (store.project.clone(), state.media.snapshot(&store.project))
        };
        if let Some(clip) = project.clips.get(cid) {
            if let Some(src) = clip.details.get("src").and_then(|v| v.as_str()) {
                if let Some(provider) = providers.get(src) {
                    let (pw, ph) = provider.dimensions();
                    let t = time_ms.unwrap_or(clip.trim.from);
                    if let Ok(vf) = provider.get_frame(t) {
                        w = vf.width;
                        h = vf.height;
                        rgba_bytes = vf.data;
                    } else if pw > 0 && ph > 0 {
                        w = pw;
                        h = ph;
                    }
                }
            }
        }
    }

    let pts_us = (time_ms.unwrap_or(0.0) * 1000.0).round() as i64;
    let req = SegmentationRequest {
        image_rgba: &rgba_bytes,
        width: w,
        height: h,
        prompts: &native_prompts,
        reference_time: MediaTime::new(pts_us, 1, 1_000_000)
            .unwrap_or_else(|| MediaTime::new(0, 1, 1000).unwrap()),
    };

    let mut res = engine.segment_frame(&req).map_err(|e| e.to_string())?;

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

    Ok(SegmentFrameResponse {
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

/// Video Object Segmentation (VOS) sequence tracking and dense matte staging.
#[tauri::command]
pub(crate) async fn octavius_mask_track_sequence(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    input: TrackSequenceInput,
) -> Result<TrackSequenceResponse, String> {
    let (project, providers, base) = {
        let store = state.store.lock();
        (store.project.clone(), state.media.snapshot(&store.project), state.assets_base.lock().clone())
    };

    let clip_id = input.clip_id.clone();
    let mask_id = input.mask_id.clone();
    let times_ms = input.times_ms;
    if times_ms.is_empty() {
        return Err("No frame times specified for sequence tracking".into());
    }

    let clip = project.clips.get(&clip_id)
        .ok_or_else(|| format!("clip {clip_id} not found"))?;
    let src = clip.details.get("src").and_then(|v| v.as_str())
        .ok_or_else(|| format!("clip {clip_id} has no media src"))?;
    let provider = providers.get(src)
        .ok_or_else(|| format!("no provider for {src}"))?;
    let (src_w, src_h) = provider.dimensions();

    let mask = find_mask(clip, &mask_id)
        .ok_or_else(|| format!("mask {mask_id} not found"))?;

    let cancel_flag = Arc::new(AtomicBool::new(false));
    let req_id = input.request_id.clone().unwrap_or_else(|| format!("vos-{}", input.mask_id));
    state.mask_track_cancels.lock().insert(req_id.clone(), cancel_flag.clone());

    let source_start = input.source_start_ms.unwrap_or(clip.trim.from);
    let rate = input.source_rate.unwrap_or(1.0).max(0.0625);

    let engine = NativePromptSegmentationEngine::default();

    // Extract seed prompts or centroid from existing mask points
    let mut seed_prompts = Vec::new();
    if let Some(pts_arr) = mask.get("promptPoints").and_then(|v| v.as_array()) {
        for p in pts_arr {
            let px = p.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 / src_w.max(1) as f32;
            let py = p.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 / src_h.max(1) as f32;
            let positive = p.get("positive").and_then(|v| v.as_bool()).unwrap_or(true);
            seed_prompts.push(SelectionPrompt::Point {
                position: [px, py],
                polarity: if positive { PromptPolarity::Positive } else { PromptPolarity::Negative },
            });
        }
    }
    if seed_prompts.is_empty() {
        seed_prompts.push(SelectionPrompt::Point {
            position: [0.5, 0.5],
            polarity: PromptPolarity::Positive,
        });
    }

    // Step 1: Decode seed frame and initialize recurrent memory
    let seed_t = times_ms[0];
    let seed_frame = provider.get_frame((source_start + seed_t * rate).max(0.0))
        .map_err(|e| format!("decode seed frame: {e}"))?;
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

    // Step 2: Initialize MatteSetStager
    let matte_set_id = format!("matte-{}", mask_id);
    let matte_version = 1u32;
    let expected_pts_us: Vec<i64> = times_ms.iter().map(|&t| (t * 1000.0).round() as i64).collect();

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
    let mut stager = MatteSetStager::begin(&staging_temp, &format!("stage-{}", mask_id), spec)
        .map_err(|e| e.to_string())?;

    stager.append(seed_pts_us, &current_matte.data).map_err(|e| e.to_string())?;

    let mut last_tracked_frame = 0i64;
    let mut lost_reason = None;
    let mut cancelled = false;
    let mut final_state = TrackingState::Tracking;
    let mut total_conf = current_matte.confidence;
    let mut frame_count = 1usize;

    // Step 3: Recurrent VOS tracking across sequence
    for (i, &t) in times_ms.iter().enumerate().skip(1) {
        if cancel_flag.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }

        let media_time = (source_start + t * rate).max(0.0);
        let frame = match provider.get_frame(media_time) {
            Ok(f) => f,
            Err(e) => {
                lost_reason = Some(format!("decode failed at frame {i}: {e}"));
                final_state = TrackingState::Failed;
                break;
            }
        };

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

        if report.state == TrackingState::Lost || report.state == TrackingState::OutOfFrame {
            next_matte.data.fill(0);
            final_state = report.state;
            lost_reason = Some(format!("object disappeared at frame {i}"));
        } else {
            last_tracked_frame = i as i64;
            final_state = report.state;
        }

        stager.append(pts_us, &next_matte.data).map_err(|e| e.to_string())?;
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

    // Step 4: Promote staged mattes to project assets directory. Only drop
    // cached entries for this set once the new version is durably committed,
    // so a failed/cancelled track never wipes a valid prior cache entry.
    let assets_root = crate::commands::mattes::matte_asset_root(&base, &project.id, &project.name)?;
    if stager.finish(&assets_root).is_ok() {
        state
            .matte_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .invalidate_mask(&matte_set_id);
    }

    // Step 5: Refresh native preview matte provider
    let _ = crate::commands::mattes::sync_preview_matte(&state, true);

    state.mask_track_cancels.lock().remove(&req_id);

    Ok(TrackSequenceResponse {
        keyframes: Vec::new(),
        last_tracked_frame,
        lost_reason,
        cancelled,
        state: final_state,
        confidence: if frame_count > 0 { total_conf / frame_count as f32 } else { 0.0 },
        matte_set_id,
        matte_version,
    })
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
