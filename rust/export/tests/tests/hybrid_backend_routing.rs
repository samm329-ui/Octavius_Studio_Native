//! Hybrid backend selection for adopted (FilmCraft) transitions.
//!
//! 107 of the 111 transitions the Transitions panel applies are
//! `CPU_ONLY_TRANSITION_KINDS`: a donor CPU kernel, no WGSL shader. Reporting
//! them as GPU gaps is correct — the executor must not draw a different
//! algorithm — but it used to mean the WHOLE export ran on the CPU renderer, so
//! one half-second transition put every frame of a minutes-long project on a
//! rasteriser roughly 8x slower than the GPU.
//!
//! The export now keeps the GPU session and lets `RenderPipeline` route only
//! the transition-window frames to the CPU compositor. These tests pin the
//! preflight predicate that decision rests on, including that a REAL GPU gap
//! (no CPU kernel either) still forces whole-session CPU.

use std::collections::HashMap;

use ner_preflight::{analyze_project_requirements, CapabilityRegistry};
use ner_protocol::snapshot::{
    Background, Effect, ExportClip, ExportSnapshot, ExportTrack, ExportTransition, GlobalGrading,
    TimeRange, Transform,
};

fn clip(id: &str, from: f64, to: f64, effects: Vec<Effect>) -> ExportClip {
    let mut details = HashMap::new();
    details.insert("src".into(), serde_json::Value::String("test://a.mp4".into()));
    ExportClip {
        id: id.into(),
        clip_type: "video".into(),
        track_id: "track-1".into(),
        name: format!("V {id}"),
        display: TimeRange { from, to },
        trim: TimeRange { from: 0.0, to: to - from },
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
        details,
        applied_effects: effects,
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

fn snapshot(kind: &str, effects: Vec<Effect>) -> ExportSnapshot {
    ExportSnapshot {
        version: ner_protocol::snapshot::SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: format!("hybrid-{kind}"),
        name: format!("Hybrid {kind}"),
        fps: 30.0,
        width: 320,
        height: 180,
        pixel_aspect: None,
        duration_ms: 4000.0,
        start_frame: 0,
        end_frame: 119,
        total_frames: 120,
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
            clip_ids: vec!["out".into(), "inc".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![
            clip("out", 0.0, 2000.0, effects),
            clip("inc", 2000.0, 4000.0, vec![]),
        ],
        transitions: vec![ExportTransition {
            id: "tr".into(),
            kind: kind.into(),
            outgoing_clip_id: "out".into(),
            incoming_clip_id: Some("inc".into()),
            duration_ms: 500.0,
            alignment: "center".into(),
            easing: "linear".into(),
            params: HashMap::new(),
            resolved_controls: HashMap::new(),
            family: String::new(),
            shader: String::new(),
            reverse: false,
            placement: Some("BETWEEN".into()),
        }],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

fn report_for(kind: &str, effects: Vec<Effect>) -> ner_preflight::CapabilityReport {
    analyze_project_requirements(
        &snapshot(kind, effects),
        &CapabilityRegistry::gpu_supported(),
        &CapabilityRegistry::cpu_supported(),
    )
}

/// An adopted transition alone is a PER-FRAME gap: the export keeps the GPU.
#[test]
fn adopted_transition_alone_leaves_the_gpu_session_available() {
    for kind in ["ocx-kaleidoscope", "ocx-glass", "ocx-zoom-blur", "ocx-tv-power", "ocx-cube-spin"] {
        let report = report_for(kind, vec![]);
        assert!(
            !report.gpu_supported,
            "{kind} has no WGSL shader, so the GPU cannot draw it: {kind} must stay in \
             CPU_ONLY_TRANSITION_KINDS"
        );
        assert!(
            report.cpu_supported,
            "{kind} must stay renderable on the CPU, else the export aborts: {:?}",
            report.cpu_unsupported
        );
        assert!(
            report.gpu_gaps_are_per_frame_cpu_transitions(),
            "{kind} is the only gap, so the export must keep the GPU session and route \
             only its frames to the CPU compositor (gaps: {:?})",
            report.gpu_unsupported
                .iter()
                .map(|u| u.reason.clone())
                .collect::<Vec<_>>()
        );
    }
}

/// A transition the GPU has a shader for leaves no gap at all.
#[test]
fn gpu_shaded_transition_leaves_no_gap_to_route() {
    let report = report_for("cross-dissolve", vec![]);
    assert!(
        report.gpu_supported,
        "cross-dissolve has a WGSL shader: {:?}",
        report.gpu_unsupported
    );
    assert!(!report.gpu_gaps_are_per_frame_cpu_transitions());
}

/// The hybrid route must never be taken for a feature the GPU genuinely cannot
/// hand to the CPU per frame either — whole-session CPU still applies.
#[test]
fn non_transition_gpu_gap_still_forces_whole_session_cpu() {
    // An audio-rack kind has no GPU path and is not a transition, so the gap
    // cannot be routed frame by frame.
    let effect = Effect {
        id: "fx".into(),
        kind: "reverb".into(),
        params: HashMap::new(),
        enabled: true,
    };
    let report = report_for("ocx-kaleidoscope", vec![effect]);
    assert!(
        !report.gpu_gaps_are_per_frame_cpu_transitions(),
        "a non-transition GPU gap must keep the whole-session CPU decision: {:?}",
        report
            .gpu_unsupported
            .iter()
            .map(|u| u.reason.clone())
            .collect::<Vec<_>>()
    );
}
