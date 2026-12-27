// Link against existing ner_evaluation and ner_curves artifacts. No app source changes.
use ner_curves::CurveKeyframe;
use ner_evaluation::keyframe_eval::compute_source_time_at_frame_structured;

fn main() {
    let keys = [
        CurveKeyframe { time: 0.0, value: 0.0, interpolation: "ease-in-out".into(), ..Default::default() },
        CurveKeyframe { time: 1000.0, value: 100.0, interpolation: "linear".into(), ..Default::default() },
    ];
    let middle = compute_source_time_at_frame_structured(&keys, 100.0, 500.0, 16);
    let end = compute_source_time_at_frame_structured(&keys, 100.0, 1000.0, 16);
    println!("Native midpoint: {middle:.6} ms; end: {end:.6} ms");
    println!("Independent reference midpoint: approximately 85.625 ms");
    assert!((middle - 250.0).abs() < 0.01);
    assert!((end - 500.0).abs() < 0.01);

    let linear = [
        CurveKeyframe { time: 0.0, value: 0.0, interpolation: "linear".into(), ..Default::default() },
        CurveKeyframe { time: 1000.0, value: 200.0, interpolation: "linear".into(), ..Default::default() },
    ];
    let source_at_half = compute_source_time_at_frame_structured(&linear, 100.0, 500.0, 16);
    println!("Linear 0–200% ramp source at 500 ms: {source_at_half:.6} ms");
    assert!((source_at_half - 250.0).abs() < 0.01);
}
