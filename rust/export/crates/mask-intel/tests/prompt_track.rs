use ner_mask_intel::*;

fn t(ms: i64) -> MediaTime {
    MediaTime::new(ms, 1, 1000).expect("valid time base")
}

#[test]
fn native_prompt_segmentation_positive_and_negative_points() {
    let engine = NativePromptSegmentationEngine::new(ModelManifest::sam2_tiny_video(), QualityMode::Balanced);
    assert_eq!(engine.backend_id(), "analytical:prompt-v1");

    let w = 64u32;
    let h = 64u32;
    let image_rgba = vec![128u8; (w * h * 4) as usize];

    // Positive point at center (0.5, 0.5)
    let req = SegmentationRequest {
        image_rgba: &image_rgba,
        width: w,
        height: h,
        prompts: &[
            SelectionPrompt::Point {
                position: [0.5, 0.5],
                polarity: PromptPolarity::Positive,
            },
        ],
        reference_time: t(0),
    };

    let res = engine.segment_frame(&req).expect("segmentation succeeds");
    assert!(res.confidence > 0.50);
    // Center pixel must be active foreground
    let center_idx = (32 * 64 + 32) as usize;
    assert!(res.matte.data[center_idx] > 200, "center pixel should have high coverage");

    // Add negative point near center to verify suppression
    let req_with_neg = SegmentationRequest {
        image_rgba: &image_rgba,
        width: w,
        height: h,
        prompts: &[
            SelectionPrompt::Point {
                position: [0.5, 0.5],
                polarity: PromptPolarity::Positive,
            },
            SelectionPrompt::Point {
                position: [0.52, 0.52],
                polarity: PromptPolarity::Negative,
            },
        ],
        reference_time: t(0),
    };

    let res_neg = engine.segment_frame(&req_with_neg).expect("segmentation with negative succeeds");
    let suppressed_idx = (33 * 64 + 33) as usize;
    assert!(res_neg.matte.data[suppressed_idx] < res.matte.data[suppressed_idx], "negative point must suppress local alpha");
}

#[test]
fn native_temporal_propagation_requires_a_loaded_backend() {
    let engine = NativePromptSegmentationEngine::new(ModelManifest::sam2_tiny_video(), QualityMode::Balanced);
    assert!(!engine.capabilities().supports_temporal_propagation);
    assert_eq!(engine.backend_id(), "analytical:prompt-v1");
    let (w, h) = (32, 32);
    let image = vec![128; (w * h * 4) as usize];
    for value in [0, 255] {
        let matte = MatteFrame {
            width: w, height: h, pts: t(0), format: MatteFormat::R8Unorm,
            data: vec![value; (w * h) as usize], confidence: 0.95,
        };
        assert!(matches!(engine.propagate_track(&matte, &image, w, h, t(33)),
            Err(MaskError::UnsupportedOperation(_))));
    }
}
