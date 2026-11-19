//! Stage D instrumentation tests: the native wire-byte counter is real and
//! the frontend receive→enqueue→rAF hooks are wired at the actual sites.

use ner_protocol::perf::perf;

#[test]
fn stage_d_hooks_exist_at_the_real_sites() {
    let stream = include_str!("../frame_stream.rs");
    assert!(stream.contains("orpv_payload(wire_bytes)"));
    assert!(stream.contains("let wire_bytes = message.len() as u64"));

    let renderer = include_str!(
        "../../../../editor-ui/src/features/editor/player/preview-blit-renderers.ts"
    );
    assert!(renderer.contains("setPaddingTimingSink"));
    assert!(renderer.contains("paddingTimingSink((performance.now() - paddingT0) * 1000)"));

    let canvas = include_str!(
        "../../../../editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx"
    );
    assert!(canvas.contains("beginPresentationSample("));
    assert!(canvas.contains("commitPresentationSample(sample)"));
    assert!(canvas.contains("canvas_raf_observed_us = rafTs * 1000"));
    assert!(canvas.contains("requestAnimationFrame((rafTs)"));

    let trace = include_str!(
        "../../../../editor-ui/src/features/editor/player/presentation-trace.ts"
    );
    assert!(trace.contains("canvas_raf_observed_us"));
    assert!(trace.contains("gpu_complete_us"));
}

#[test]
fn orpv_payload_bytes_are_measured_at_the_wire() {
    let before = perf().resources();
    perf().orpv_payload(33_000);
    perf().orpv_payload(34_000);
    let after = perf().resources();
    assert!(after.orpv_bytes_total >= before.orpv_bytes_total + 67_000);
    assert!(after.orpv_frames >= before.orpv_frames + 2);
}
