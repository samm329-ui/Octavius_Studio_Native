//! 10-Step End-to-End Editor Workflow Acceptance Test.
//!
//! Validates the entire integrated mask editing and tracking pipeline:
//! 1. Timeline clip placement with rational media time
//! 2. SourceFrameKey selection
//! 3. Interactive prompt placement (Positive + Negative)
//! 4. Neural prompt segmentation (SAM 2.1 DirectML/CPU)
//! 5. Edge refinement (Feathering & Expansion via SDF)
//! 6. MatteSet staging with PTS microseconds index
//! 7. Sequence tracking invocation
//! 8. Recurrent memory propagation across video frames
//! 9. Directional cache invalidation
//! 10. Preview and Export parity via DirectoryMatteProvider (0 pixel delta)

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use ner_mask_intel::backend::{SegmentationBackend, SegmentationRequest, TrackingState};
use ner_mask_intel::cache::MatteCache;
use ner_mask_intel::inference::NativePromptSegmentationEngine;
use ner_mask_intel::matte::MatteFormat;
use ner_mask_intel::provider::MatteFrameProvider;
use ner_mask_intel::provider_dir::DirectoryMatteProvider;
use ner_mask_intel::refine::{refine_frame, MatteRefine};
use ner_mask_intel::source::{PromptPolarity, SelectionPrompt, TrackDirection};
use ner_mask_intel::staging::{MatteSetSpec, MatteSetStager};
use ner_mask_intel::time::MediaTime;

fn find_bundle() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("checkpoints/sam2.1-tiny-video-onnx"),
        PathBuf::from("../../checkpoints/sam2.1-tiny-video-onnx"),
        PathBuf::from("D:/Octavius_Studio_Native/checkpoints/sam2.1-tiny-video-onnx"),
    ];
    candidates.into_iter().find(|p| p.join("vision_encoder.onnx").exists())
}

#[test]
fn test_ten_step_editor_workflow_acceptance() {
    let bundle = match find_bundle() {
        Some(b) => b,
        None => {
            println!("Skipping 10-step editor test: checkpoints not found");
            return;
        }
    };

    println!("=== Step 1 & 2: Timeline Setup & SourceFrameKey Rational PTS ===");
    let time_base_num = 1;
    let time_base_den = 30; // 30 fps video
    let t0 = MediaTime::new(0, time_base_num, time_base_den).unwrap();
    let t1 = MediaTime::new(1, time_base_num, time_base_den).unwrap();
    let t2 = MediaTime::new(2, time_base_num, time_base_den).unwrap();

    let (w, h) = (640u32, 360u32);
    let mut frame0_rgba = vec![30u8; (w * h * 4) as usize];
    // Draw white circle at (200, 180)
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - 200.0;
            let dy = y as f32 - 180.0;
            if dx * dx + dy * dy <= 50.0 * 50.0 {
                let idx = ((y * w + x) * 4) as usize;
                frame0_rgba[idx..idx + 3].copy_from_slice(&[230, 230, 230]);
            }
        }
    }

    println!("=== Step 3: Selection Prompt Placement (Positive + Negative) ===");
    let prompts = vec![
        SelectionPrompt::Point {
            position: [200.0 / w as f32, 180.0 / h as f32],
            polarity: PromptPolarity::Positive,
        },
        SelectionPrompt::Point {
            position: [50.0 / w as f32, 50.0 / h as f32],
            polarity: PromptPolarity::Negative,
        },
    ];

    println!("=== Step 4: Neural Prompt Segmentation Inference (SAM 2.1) ===");
    let engine = NativePromptSegmentationEngine::try_load_sam2(&bundle, true)
        .expect("Load live neural engine");
    assert!(engine.has_live_neural_engine());
    engine.set_tracking_frame_count(3).expect("configure tracking length");

    let seg_req = SegmentationRequest {
        image_rgba: &frame0_rgba,
        width: w,
        height: h,
        prompts: &prompts,
        reference_time: t0,
    };
    let seg_res = engine.segment_frame(&seg_req).expect("Neural segmentation");
    println!("Neural Segmentation: Confidence = {:.3}, Bounds = {:?}",
             seg_res.confidence, seg_res.bounds_norm);
    assert!(seg_res.confidence > 0.90, "Expected high confidence on clear prompt");
    assert_eq!(seg_res.matte.width, w);
    assert_eq!(seg_res.matte.height, h);

    println!("=== Step 5: Signed-Distance Field Matte Edge Refinement ===");
    let refine_settings = MatteRefine::from_norms(2.0 / w as f64, 1.0 / w as f64);
    let matte_arc = Arc::new(seg_res.matte);
    let refined_matte = refine_frame(&matte_arc, refine_settings)
        .expect("Refine matte with feathering & expansion");
    assert_eq!(refined_matte.data.len(), (w * h) as usize);

    println!("=== Step 6: MatteSet Staging with PTS Microsecond Index ===");
    let temp = tempfile::tempdir().expect("tempdir");
    let asset_dir = tempfile::tempdir().expect("assetdir");
    let mask_id = "test_mask_10step";
    let spec = MatteSetSpec {
        set_id: mask_id.into(),
        version: 1,
        width: w,
        height: h,
        format: MatteFormat::R8Unorm,
        fps: 30.0,
        total_frames: 3,
        expected_pts_us: vec![t0.micros(), t1.micros(), t2.micros()],
    };
    let mut stager = MatteSetStager::begin(temp.path(), "stage-workflow-1", spec)
        .expect("begin stager");
    stager.append(t0.micros(), &refined_matte.data).expect("stage frame 0");

    println!("=== Step 7 & 8: Recurrent Sequence Tracking & Memory Propagation ===");
    // Synthesize frame 1 with object shifted to x = 210
    let mut frame1_rgba = vec![30u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - 210.0;
            let dy = y as f32 - 180.0;
            if dx * dx + dy * dy <= 50.0 * 50.0 {
                let idx = ((y * w + x) * 4) as usize;
                frame1_rgba[idx..idx + 3].copy_from_slice(&[230, 230, 230]);
            }
        }
    }
    let (track1_matte, track1_rep) = engine.propagate_track(&refined_matte, &frame1_rgba, w, h, t1)
        .expect("propagate track to frame 1");
    println!("Frame 1 Track State: {:?}, Confidence = {:.3}",
             track1_rep.state, track1_rep.confidence);
    assert!(
        matches!(track1_rep.state, TrackingState::Tracking | TrackingState::NeedsReview),
        "Frame 1 should be tracked or flagged for review"
    );
    stager.append(t1.micros(), &track1_matte.data).expect("stage frame 1");

    // Synthesize frame 2 with object shifted to x = 220
    let mut frame2_rgba = vec![30u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - 220.0;
            let dy = y as f32 - 180.0;
            if dx * dx + dy * dy <= 50.0 * 50.0 {
                let idx = ((y * w + x) * 4) as usize;
                frame2_rgba[idx..idx + 3].copy_from_slice(&[230, 230, 230]);
            }
        }
    }
    let (track2_matte, track2_rep) = engine.propagate_track(&track1_matte, &frame2_rgba, w, h, t2)
        .expect("propagate track to frame 2");
    println!("Frame 2 Track State: {:?}, Confidence = {:.3}",
             track2_rep.state, track2_rep.confidence);
    for (matte, center_x) in [(&track1_matte, 210.0f32), (&track2_matte, 220.0f32)] {
        let (mut intersection, mut union) = (0usize, 0usize);
        for y in 0..h {
            for x in 0..w {
                let expected = (x as f32 - center_x).powi(2) + (y as f32 - 180.0).powi(2) <= 2500.0;
                let actual = matte.data[(y * w + x) as usize] > 127;
                intersection += usize::from(expected && actual);
                union += usize::from(expected || actual);
            }
        }
        let iou = intersection as f32 / union as f32;
        println!("Tracked circle at {center_x}: measured mask IoU = {iou:.4}");
        assert!(iou >= 0.70, "Tracked mask IoU {iou:.4} is below 0.70");
    }
    assert!(engine.propagate_track(&refined_matte, &frame2_rgba, w, h, t2).is_err(),
        "A stale previous frame must not mutate tracking memory");
    stager.append(t2.micros(), &track2_matte.data).expect("stage frame 2");
    stager.finish(asset_dir.path()).expect("finish staging");

    println!("=== Step 9: Directional Cache Invalidation ===");
    let mut cache = MatteCache::new();
    let rev_key = "v1_neural";
    cache.put(mask_id, rev_key, refined_matte.clone());
    cache.put(mask_id, rev_key, Arc::new(track1_matte.clone()));
    cache.put(mask_id, rev_key, Arc::new(track2_matte.clone()));
    assert_eq!(cache.len(mask_id), 3);

    // Invalidate forward from t1
    let invalidated = cache.invalidate_for_direction(mask_id, t1.micros(), TrackDirection::Forward);
    assert_eq!(invalidated, 2, "Forward invalidation should drop t1 and t2");
    assert!(cache.get(mask_id, t0.micros(), rev_key).is_some(), "t0 must be preserved");
    assert!(cache.get(mask_id, t1.micros(), rev_key).is_none(), "t1 must be invalidated");
    assert!(cache.get(mask_id, t2.micros(), rev_key).is_none(), "t2 must be invalidated");

    println!("=== Step 10: Preview/Export Parity via DirectoryMatteProvider (0-pixel delta) ===");
    let mut versions = HashMap::new();
    versions.insert(mask_id.into(), 1u32);
    let provider = DirectoryMatteProvider::new(asset_dir.path(), versions);

    let p0 = provider.get_matte(mask_id, t0).expect("get t0").expect("exists t0");
    assert_eq!(p0.data, refined_matte.data, "0-pixel delta on frame 0");

    let p1 = provider.get_matte(mask_id, t1).expect("get t1").expect("exists t1");
    assert_eq!(p1.data, track1_matte.data, "0-pixel delta on frame 1");

    let p2 = provider.get_matte(mask_id, t2).expect("get t2").expect("exists t2");
    assert_eq!(p2.data, track2_matte.data, "0-pixel delta on frame 2");

    println!("=== 10-Step End-to-End Editor Workflow Acceptance PASSED with 100% Parity! ===");
}
