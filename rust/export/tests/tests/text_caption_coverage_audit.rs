/// Phase 0 — Property Coverage Audit (registry-driven, with DEGRADED status).
///
/// Builds a kitchen-sink caption clip carrying EVERY registered editor key
/// (plus meaningful visual values so the primitives actually resolve + render),
/// runs it through the real evaluator/renderer trace pipeline, and emits a
/// machine-readable matrix:
///
///   editor_key → canonical_target → {Snapshot, Evaluator, RenderGraph,
///                                    Renderer, Raster, Composite} → overall
///
/// where `overall` ∈ {OK, DEGRADED, BROKEN/MISSING}. `DEGRADED` means the
/// primitive rendered but with a known low-fidelity approximation (see
/// `crate::diag::DEGRADED_FIDELITY`).
///
/// Run: `cargo test -p integration-tests --test text_caption_coverage_audit`
use std::collections::HashMap;

use ner_evaluation::feature_registry::FEATURES;
use ner_evaluation::{diag, EvaluationEngine, FrameContext};
use ner_forensic::property_trace;
use ner_protocol::snapshot::{
    Background, ExportClip, ExportSnapshot, ExportTrack, GlobalGrading, SNAPSHOT_VERSION,
};
use ner_snapshot::ProjectState;
use serde_json::{json, Map, Value};

const CLIP_ID: &str = "audit-caption-1";

/// Build a kitchen-sink caption clip: a placeholder for every registered editor
/// key (so Snapshot reads RESOLVED) plus meaningful visual values so glow /
/// stroke / shadow / box / gradient / animation actually resolve and render.
fn kitchen_sink_details() -> Map<String, Value> {
    let mut d = Map::new();
    for f in FEATURES {
        let v = match f.kind {
            "string" => json!("x"),
            "number" => json!(10.0),
            "boolean" => json!(true),
            "array" => json!([]),
            "object" | "record" => json!({}),
            _ => json!("x"),
        };
        d.insert(f.editor_key.to_string(), v);
    }

    // Meaningful values so primitives resolve + render (override placeholders).
    d.insert("text".into(), json!("Audit Kitchen Sink Preview"));
    d.insert(
        "words".into(),
        json!([
            {"word": "Audit", "start": 0, "end": 1000},
            {"word": "Kitchen", "start": 0, "end": 1000},
            {"word": "Sink", "start": 0, "end": 1000}
        ]),
    );
    d.insert("fontFamily".into(), json!("Arial"));
    d.insert("fontSize".into(), json!(48));
    d.insert("color".into(), json!("#ffffff"));
    d.insert(
        "effects".into(),
        json!({
            "shadow":  {"enabled": true, "layers": [{"x": 2, "y": 2, "blur": 4, "color": "#000000", "opacity": 1}]},
            "glow":    {"enabled": true, "layers": [{"color": "#ff0000", "blur": 8, "opacity": 1, "intensity": 1}]},
            "stroke":  {"enabled": true, "layers": [{"color": "#00ff00", "width": 3, "opacity": 1}]},
            "outline": {"enabled": true, "layers": [{"color": "#0000ff", "width": 2, "opacity": 1}]}
        }),
    );
    d.insert(
        "glow".into(),
        json!({"enabled": true, "color": "#ff00ff", "blur": 8, "opacity": 1}),
    );
    d.insert(
        "boxShadow".into(),
        json!({"enabled": true, "color": "#000000", "x": 2, "y": 2, "blur": 4, "opacity": 1}),
    );
    d.insert(
        "boxShadow2".into(),
        json!({"enabled": true, "color": "#333333", "x": 1, "y": 1, "blur": 2, "opacity": 1}),
    );
    d.insert(
        "textGradient".into(),
        json!({"enabled": true, "type": "linear", "colorA": "#ff0000", "colorB": "#0000ff", "angle": 90}),
    );
    d.insert("boxBackgroundEnabled".into(), json!(true));
    d.insert("boxColor".into(), json!("#101010"));
    d.insert("boxOpacity".into(), json!(0.8));
    d.insert("boxPaddingX".into(), json!(12));
    d.insert("boxPaddingY".into(), json!(12));
    d.insert("boxRadius".into(), json!(10));
    d.insert("boxBorderWidth".into(), json!(2));
    d.insert("boxBorderColor".into(), json!("#ffffff"));
    d.insert("boxStyle".into(), json!("solid"));
    d.insert("boxGradientType".into(), json!("linear"));
    d.insert("boxGradientColorA".into(), json!("#ff0000"));
    d.insert("boxGradientColorB".into(), json!("#0000ff"));
    d.insert("boxGradientAngle".into(), json!(45.0));
    d.insert("backdropBlur".into(), json!(4.0));
    d.insert("boxBlur".into(), json!(4.0));
    d.insert(
        "wordBehavior".into(),
        json!({"mode": "currentWord", "activeWordColor": "#ffff00", "inactiveWordOpacity": 0.4}),
    );
    d.insert("animation".into(), json!("fadeIn"));
    d.insert("animationDuration".into(), json!(200.0));
    d.insert("perWordStaggerMs".into(), json!(50.0));
    d.insert(
        "wordGlows".into(),
        json!({"0": {"color": "#ff0000", "blur": 8, "opacity": 1}}),
    );
    d.insert(
        "wordStrokes".into(),
        json!({"0": {"color": "#00ff00", "width": 3, "opacity": 1}}),
    );
    d.insert(
        "wordShadows".into(),
        json!({"0": {"x": 2, "y": 2, "blur": 4, "color": "#000000", "opacity": 1}}),
    );
    d
}

fn kitchen_sink_snapshot() -> ExportSnapshot {
    let details: HashMap<String, Value> = kitchen_sink_details().into_iter().collect();
    let mut clips: Vec<ExportClip> = Vec::new();
    clips.push(ExportClip {
        id: CLIP_ID.into(),
        clip_type: "caption".into(),
        track_id: "track-1".into(),
        name: "Audit Caption".into(),
        display: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        trim: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        transform: {
            let mut t = ner_protocol::snapshot::Transform::default();
            t.opacity = 1.0;
            t
        },
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: None,
        merged_clip_data: None,
    });

    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: "audit-test".into(),
        name: "Coverage Audit".into(),
        fps: 30.0,
        width: 640,
        height: 360,
        pixel_aspect: None,
        duration_ms: 3000.0,
        start_frame: 0,
        end_frame: 89,
        total_frames: 90,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![CLIP_ID.into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips,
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

#[test]
fn coverage_audit_emits_matrix() {
    let snapshot = kitchen_sink_snapshot();

    property_trace::begin_job("coverage-audit");

    let project = ProjectState::from_snapshot(snapshot.clone()).expect("ProjectState conversion");
    let clip = &project.clips[0];
    let clip_id = clip.id.clone();

    // Snapshot stage (registry-driven).
    diag::trace_snapshot(&clip_id, clip);

    // Evaluator stage. The single `EvaluatedTypography` is the only carrier —
    // style/words/canonical/layout are all read from it downstream.
    let engine = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: snapshot.fps,
        width: snapshot.width,
        height: snapshot.height,
        cancellation: Default::default(),
        measurer: None,
    };
    let evaluated = engine.evaluate(&project, &ctx);
    let et = evaluated
        .clips
        .get(0)
        .and_then(|c| c.typography.as_ref())
        .expect("evaluated typography");

    diag::trace_evaluator(&clip_id, clip, et);
    diag::trace_render_graph(&clip_id, et);
    diag::trace_renderer(&clip_id, et, clip.transform.opacity);
    diag::trace_raster(&clip_id, 0.0, 0.0);
    diag::trace_composite(&clip_id);

    // Mark known low-fidelity (rendered-but-wrong) primitives as DEGRADED.
    diag::apply_fidelity_annotations(&clip_id);

    let report = property_trace::drain_json();

    // Persist the raw trace artifact.
    let json_str = serde_json::to_string_pretty(&report).expect("serialize report");
    let _ = std::fs::write("coverage-report.json", &json_str);

    // ── Build the per-feature matrix from the trace ──────────────────────────
    let props = report["clips"]
        .get(0)
        .and_then(|c| c["properties"].as_array())
        .cloned()
        .unwrap_or_default();

    let degraded_set: std::collections::HashSet<String> = report["fidelityIssues"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|f| f["property"].as_str().map(|s| s.to_string()))
        .collect();

    fn stage_status(props: &[Value], target: &str, stage: &str) -> Option<String> {
        props
            .iter()
            .find(|p| p["property"].as_str() == Some(target))
            .and_then(|p| p["stages"][stage].as_str().map(|s| s.to_string()))
    }

    let mut ok = 0usize;
    let mut degraded = 0usize;
    let mut broken = 0usize;
    let mut degraded_list: Vec<String> = Vec::new();
    let mut broken_list: Vec<String> = Vec::new();

    println!("\n=== Text/Caption Property Coverage Audit ===");
    println!(
        "{:<28} {:<22} {:<10}",
        "editor_key", "canonical_target", "status"
    );
    for f in FEATURES {
        let mut overall = "OK".to_string();
        for target in f.canonical_target.split('/') {
            let target = target.trim();
            if target.is_empty() {
                continue;
            }
            for stage in [
                "Snapshot",
                "Evaluator",
                "RenderGraph",
                "Renderer",
                "Raster",
                "Composite",
            ] {
                if let Some(s) = stage_status(&props, target, stage) {
                    if s == "MISSING" || s == "UNSUPPORTED" || s == "SKIPPED" {
                        overall = "BROKEN".to_string();
                    }
                }
            }
            if overall != "BROKEN" && degraded_set.contains(target) {
                overall = "DEGRADED".to_string();
            }
        }
        match overall.as_str() {
            "OK" => ok += 1,
            "DEGRADED" => {
                degraded += 1;
                degraded_list.push(format!("{} -> {}", f.editor_key, f.canonical_target));
            }
            _ => {
                broken += 1;
                broken_list.push(format!("{} -> {}", f.editor_key, f.canonical_target));
            }
        }
        println!(
            "{:<28} {:<22} {:<10}",
            f.editor_key, f.canonical_target, overall
        );
    }

    println!(
        "\nSummary: OK={}  DEGRADED={}  BROKEN={}",
        ok, degraded, broken
    );
    if !degraded_list.is_empty() {
        println!("\nDEGRADED (renders but low fidelity):");
        for l in &degraded_list {
            println!("  - {}", l);
        }
    }
    if !broken_list.is_empty() {
        println!("\nBROKEN (missing/unsupported in pipeline):");
        for l in &broken_list {
            println!("  - {}", l);
        }
    }
    println!("\nRaw artifact: native-export-runtime/coverage-report.json");

    // Sanity: the audit must have produced a non-empty trace.
    assert!(!props.is_empty(), "audit produced no property traces");
    assert!(
        degraded > 0,
        "expected at least the known-fidelity-debt primitives (glow/stroke/shadow) to be DEGRADED"
    );
}
