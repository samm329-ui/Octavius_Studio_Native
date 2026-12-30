use ner_mask_intel::{MediaTime, NativePromptSegmentationEngine, PromptPolarity,
    SegmentationBackend, SegmentationRequest, SelectionPrompt};

fn image(cx: u32) -> Vec<u8> {
    let mut pixels = Vec::new();
    for y in 0u32..128 {
        for x in 0u32..128 {
            let subject = x.abs_diff(cx) < 16 && y.abs_diff(64) < 16;
            pixels.extend_from_slice(if subject { &[220, 30, 20, 255] } else { &[20, 30, 220, 255] });
        }
    }
    pixels
}

fn main() {
    let engine = NativePromptSegmentationEngine::default();
    println!("backend={} live_neural={} gpu_capability={}", engine.backend_id(),
        engine.has_live_neural_engine(), engine.capabilities().supports_gpu_acceleration);
    assert!(!engine.has_live_neural_engine(), "This fixture requires absent neural checkpoints");
    let first = image(40);
    let moved = image(88);
    let prompts = [SelectionPrompt::Point { position: [40.0/128.0, 0.5], polarity: PromptPolarity::Positive }];
    let time = |n| MediaTime::new(n, 1, 30).unwrap();
    let req = SegmentationRequest { image_rgba: &first, width: 128, height: 128,
        prompts: &prompts, reference_time: time(0) };
    let seed = engine.segment_frame(&req).unwrap().matte;
    let (propagated, status) = engine.propagate_track(&seed, &moved, 128, 128, time(1)).unwrap();
    let changed = seed.data.iter().zip(&propagated.data).filter(|(a,b)| a != b).count();
    println!("propagated_changed_pixels={} confidence={} state={:?}", changed, status.confidence, status.state);
    assert_eq!(changed, 0);
    let moved_prompts = [SelectionPrompt::Point { position: [88.0/128.0, 0.5], polarity: PromptPolarity::Positive }];
    let moved_req = SegmentationRequest { image_rgba: &moved, width: 128, height: 128,
        prompts: &moved_prompts, reference_time: time(1) };
    let fresh = engine.segment_frame(&moved_req).unwrap().matte;
    let expected_change = seed.data.iter().zip(&fresh.data).filter(|(a,b)| a != b).count();
    println!("fresh_segmentation_changed_pixels={}", expected_change);
    assert!(expected_change > 0);
    let invalid = SegmentationRequest { image_rgba: &first, width: 1920, height: 1080,
        prompts: &prompts, reference_time: time(0) };
    let error = engine.segment_frame(&invalid).err().expect("invalid buffer must be rejected");
    println!("invalid_buffer_error={}", error);
}
