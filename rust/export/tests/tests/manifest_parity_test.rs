use ner_preflight::analyze_project_requirements;
/// Phase 0 — CI Gate Tests
///
/// These tests verify that every browser feature kind is parseable by the
/// native `from_str` parsers.  If a browser effect or transition kind is
/// added but the native parser is not updated, these tests will fail.
use ner_preflight::capability::{BlendModeKind, EffectKind, TransitionKind};
use ner_preflight::manifest::BrowserFeatureManifest;
use ner_preflight::CapabilityRegistry;
use ner_protocol::snapshot::{
    Background, ExportClip, ExportSnapshot, ExportTrack, ExportTransition, GlobalGrading,
    TimeRange, Transform,
};
use std::collections::HashMap;

/// CI GATE: Every browser effect kind must be parseable by EffectKind::from_str.
#[test]
fn ci_gate_all_browser_effects_parseable() {
    let manifest = BrowserFeatureManifest::current();
    let mut failures = Vec::new();

    for kind in &manifest.effects {
        if EffectKind::from_str(kind).is_none() {
            failures.push(kind.to_string());
        }
    }

    assert!(
        failures.is_empty(),
        "The following browser effect kinds are NOT parseable by native EffectKind::from_str():\n  {:?}\n\n\
         These effects will cause silent passthrough or preflight rejection.  \
         Add them to EffectKind::from_str() in capability.rs.",
        failures
    );
}

/// CI GATE: Every browser transition kind must be parseable by TransitionKind::from_str.
#[test]
fn ci_gate_all_browser_transitions_parseable() {
    let manifest = BrowserFeatureManifest::current();
    let mut failures = Vec::new();

    for kind in &manifest.transitions {
        if TransitionKind::from_str(kind).is_none() {
            failures.push(kind.to_string());
        }
    }

    assert!(
        failures.is_empty(),
        "The following browser transition kinds are NOT parseable by native TransitionKind::from_str():\n  {:?}\n\n\
         These transitions will cause silent fallback to dissolve.  \
         Add them to TransitionKind::from_str() in capability.rs.",
        failures
    );
}

/// CI GATE: Every browser blend mode must be parseable by BlendModeKind::from_str.
#[test]
fn ci_gate_all_browser_blend_modes_parseable() {
    let manifest = BrowserFeatureManifest::current();
    let mut failures = Vec::new();

    for kind in &manifest.blend_modes {
        if BlendModeKind::from_str(kind).is_none() {
            failures.push(kind.to_string());
        }
    }

    assert!(
        failures.is_empty(),
        "The following browser blend modes are NOT parseable by native BlendModeKind::from_str():\n  {:?}\n\n\
         These blend modes will cause silent fallback to Normal.  \
         Add them to BlendModeKind::from_str() in capability.rs.",
        failures
    );
}

/// Informational: print the full coverage matrix.
/// This test always passes — run it to see the current state.
#[test]
fn implementation_coverage_report() {
    let manifest = BrowserFeatureManifest::current();
    let comparison = manifest.compare();

    println!("\n═══ Phase 0 — Representation Coverage Report ═══\n");

    println!(
        "Effects:    {}/{} parsed",
        comparison.effects.parsed_by_native, comparison.effects.total_browser
    );
    if !comparison.effects.unparsed.is_empty() {
        println!("  UNPARSED: {:?}", comparison.effects.unparsed);
    }

    println!(
        "Transitions: {}/{} parsed",
        comparison.transitions.parsed_by_native, comparison.transitions.total_browser
    );
    if !comparison.transitions.unparsed.is_empty() {
        println!("  UNPARSED: {:?}", comparison.transitions.unparsed);
    }

    println!(
        "Blend Modes: {}/{} parsed",
        comparison.blend_modes.parsed_by_native, comparison.blend_modes.total_browser
    );
    if !comparison.blend_modes.unparsed.is_empty() {
        println!("  UNPARSED: {:?}", comparison.blend_modes.unparsed);
    }

    println!(
        "Mask Types:  {}/{} parsed",
        comparison.mask_types.parsed_by_native, comparison.mask_types.total_browser
    );
    if !comparison.mask_types.unparsed.is_empty() {
        println!("  UNPARSED: {:?}", comparison.mask_types.unparsed);
    }

    // Verify all families pass
    assert_eq!(
        comparison.effects.unparsed,
        Vec::<String>::new(),
        "Some effects are unparsed"
    );
    assert_eq!(
        comparison.transitions.unparsed,
        Vec::<String>::new(),
        "Some transitions are unparsed"
    );
    assert_eq!(
        comparison.blend_modes.unparsed,
        Vec::<String>::new(),
        "Some blend modes are unparsed"
    );
    assert_eq!(
        comparison.mask_types.unparsed,
        Vec::<String>::new(),
        "Some mask types are unparsed"
    );

    println!("\n═══ All families: 100% parsed ═══\n");
}

// ═══════════════════════════════════════════════════════════════
// Phase 1 — Analyzer Tests
// ═══════════════════════════════════════════════════════════════

fn base_snapshot() -> ExportSnapshot {
    ExportSnapshot {
        version: 1,
        evaluator_version: 1,
        scene_revision: 1,
        id: "analyzer-test".into(),
        name: "Analyzer Test".into(),
        fps: 30.0,
        width: 640,
        height: 360,
        pixel_aspect: None,
        duration_ms: 1000.0,
        start_frame: 0,
        end_frame: 29,
        total_frames: 30,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "t0".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "V".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["c0".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

fn text_clip(id: &str) -> ExportClip {
    ExportClip {
        id: id.into(),
        clip_type: "text".into(),
        track_id: "t0".into(),
        name: "Text".into(),
        display: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        transform: Transform {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate: 0.0,
            opacity: 1.0,
            flip_x: false,
            flip_y: false,
            anchor_x: 0.5,
            anchor_y: 0.5,
        },
        details: {
            let mut m = HashMap::new();
            m.insert("text".into(), serde_json::Value::String("Hello".into()));
            m.insert(
                "fontFamily".into(),
                serde_json::Value::String("Arial".into()),
            );
            m.insert("fontSize".into(), serde_json::json!(24));
            m.insert("color".into(), serde_json::Value::String("#ffffff".into()));
            m
        },
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

fn video_clip(id: &str) -> ExportClip {
    ExportClip {
        id: id.into(),
        clip_type: "video".into(),
        track_id: "t0".into(),
        name: "V".into(),
        display: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        transform: Transform {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate: 0.0,
            opacity: 1.0,
            flip_x: false,
            flip_y: false,
            anchor_x: 0.5,
            anchor_y: 0.5,
        },
        details: {
            let mut m = HashMap::new();
            m.insert(
                "src".into(),
                serde_json::Value::String("runtime://vid".into()),
            );
            m
        },
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: Some(30.0),
        source_duration: Some(1000.0),
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

fn make_report(snapshot: &ExportSnapshot) -> ner_preflight::CapabilityReport {
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    analyze_project_requirements(snapshot, &gpu_registry, &cpu_registry)
}

/// Text clips: clip types are never capability-blocked — executors rasterize
/// text on CPU and upload to GPU (Phase 1 aligned uploads), so both backends
/// accept text/caption clips.
#[test]
fn analyzer_accepts_text_on_gpu() {
    let mut s = base_snapshot();
    s.clips.push(text_clip("t1"));
    let report = make_report(&s);
    assert!(
        report.gpu_supported,
        "GPU should support text (CPU rasterize + upload)"
    );
    assert!(report.cpu_supported, "CPU should support text (ab_glyph)");
    assert!(
        report.any_backend_supported(),
        "At least one backend should support text"
    );
}

/// Text clips on CPU: should be fully supported.
#[test]
fn analyzer_accepts_text_on_cpu() {
    let mut s = base_snapshot();
    s.clips.push(text_clip("t1"));
    let report = make_report(&s);
    assert!(report.cpu_supported, "CPU should support text rendering");
    assert!(
        report.cpu_unsupported.is_empty(),
        "No CPU unsupported features for text project"
    );
}

/// Global grading: supported on both backends.
#[test]
fn analyzer_accepts_global_grading_both() {
    let mut s = base_snapshot();
    s.clips.push(video_clip("v1"));
    s.global_grading.enabled = true;
    let report = make_report(&s);
    assert!(report.gpu_supported, "GPU should support global grading");
    assert!(report.cpu_supported, "CPU should support global grading");
    assert!(
        report.any_backend_supported(),
        "At least one backend should support global grading"
    );
}

/// Transitions never block a backend: even an unknown kind degrades to
/// cross-dissolve on both paths (builder normalize + CPU `_` arm), keeping
/// the project exportable. The old GPU-rejection behavior hard-failed real
/// exports over registry drift; see the never-fail rule in analyzer.rs.
#[test]
fn analyzer_transitions_never_block_backend() {
    let mut s = base_snapshot();
    s.clips.push(video_clip("v1"));
    s.clips.push(video_clip("v2"));
    s.transitions.push(ExportTransition {
        id: "t1".into(),
        kind: "totally-unknown-transition".into(),
        outgoing_clip_id: "v1".into(),
        incoming_clip_id: Some("v2".into()),
        duration_ms: 500.0,
        alignment: "center".into(),
        easing: "linear".into(),
        params: HashMap::new(),
        reverse: false,
        placement: None,
        resolved_controls: Default::default(),
        family: Default::default(),
        shader: Default::default(),
    });
    let report = make_report(&s);
    assert!(
        report.gpu_supported,
        "GPU must not reject over a transition kind (cross-dissolve fallback)"
    );
    assert!(
        report.cpu_supported,
        "CPU must not reject over a transition kind (cross-dissolve fallback)"
    );
    assert!(
        report.any_backend_supported(),
        "Unknown transition must keep the project exportable"
    );
    assert!(
        !report.gpu_unsupported.iter().any(|u| {
            matches!(
                u.feature,
                ner_preflight::capability::Capability::Transition(_)
            )
        }),
        "transitions must never appear in the GPU unsupported list"
    );
    assert!(
        !report.cpu_unsupported.iter().any(|u| {
            matches!(
                u.feature,
                ner_preflight::capability::Capability::Transition(_)
            )
        }),
        "transitions must never appear in the CPU unsupported list"
    );
}

/// Supported project: both backends approve simple colormatte.
#[test]
fn analyzer_approves_supported_project_both() {
    let s = base_snapshot();
    let report = make_report(&s);
    assert!(
        report.gpu_supported,
        "GPU should support empty/colormatte project"
    );
    assert!(
        report.cpu_supported,
        "CPU should support empty/colormatte project"
    );
    assert!(
        report.any_backend_supported(),
        "Both backends should support simple project"
    );
}

/// No-backend case: unknown effect → both insufficient.
#[test]
fn analyzer_no_backend_rejects() {
    let mut s = base_snapshot();
    let mut clip = video_clip("v1");
    clip.applied_effects.push(ner_protocol::snapshot::Effect {
        id: "e1".into(),
        kind: "mystery-unsupported-effect".into(),
        params: Default::default(),
        enabled: true,
    });
    s.clips.push(clip);
    let report = make_report(&s);
    assert!(
        !report.any_backend_supported(),
        "No backend should handle unknown effect"
    );
    assert!(!report.gpu_supported, "GPU should reject unknown effect");
    assert!(!report.cpu_supported, "CPU should reject unknown effect");
}
