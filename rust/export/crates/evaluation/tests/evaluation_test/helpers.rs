use ner_protocol::snapshot::Effect;
use ner_snapshot::{Clip, Transition};
use std::collections::HashMap;

pub fn make_effect(id: &str, kind: &str, params: Vec<(&str, f64)>) -> Effect {
    let mut p = HashMap::new();
    for (k, v) in params {
        p.insert(k.to_string(), serde_json::json!(v));
    }
    Effect {
        id: id.to_string(),
        kind: kind.to_string(),
        params: p,
        enabled: true,
    }
}

pub fn make_transition(easing: &str) -> Transition {
    make_transition_kind("cross-dissolve", easing)
}

pub fn make_transition_kind(kind: &str, easing: &str) -> Transition {
    Transition {
        id: "t1".to_string(),
        kind: kind.to_string(),
        outgoing_clip_id: "clip-out".to_string(),
        incoming_clip_id: Some("clip-in".to_string()),
        duration_ms: 1000.0,
        easing: easing.to_string(),
        params: HashMap::new(),
        resolved_controls: HashMap::new(),
        alignment: "center".to_string(),
        placement: ner_snapshot::TransitionPlacement::Between,
        reverse: false,
    }
}

pub fn make_clip(id: &str, from: f64, to: f64) -> Clip {
    make_clip_with_handle(id, from, to, 0.0, to - from)
}

pub fn make_clip_with_handle(id: &str, from: f64, to: f64, trim_from: f64, trim_to: f64) -> Clip {
    Clip {
        id: id.to_string(),
        name: id.to_string(),
        clip_type: ner_snapshot::ClipType::Video,
        track_id: "track-1".to_string(),
        display: ner_protocol::snapshot::TimeRange { from, to },
        trim: ner_protocol::snapshot::TimeRange {
            from: trim_from,
            to: trim_to,
        },
        transform: ner_protocol::snapshot::Transform::default(),
        details: HashMap::new(),
        effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: false,
        merged_clip_data: vec![],
        colormatte_color: None,
    }
}

pub fn make_frame_context(time_ms: f64) -> ner_evaluation::FrameContext {
    ner_evaluation::FrameContext {
        frame_index: 0,
        time_ms,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: Default::default(),
        measurer: None,
    }
}

/// Minimal visible video clip as the evaluator would hold it before
/// `evaluate_transitions` stamps transition state onto it. Module-level so the
/// outside-the-window test does not have to re-declare the 60-line struct
/// literal the in-window tests each carry.
pub fn make_eval_clip(id: &str, z: i32) -> ner_evaluation::EvaluatedClip {
    use ner_evaluation::{EvaluatedClip, EvaluatedCompositing, EvaluatedTransform, MediaRef};
    EvaluatedClip {
        clip_id: id.to_string(),
        clip_type: ner_evaluation::ClipType::Video,
        visible: true,
        z_index: z,
        transform: EvaluatedTransform {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate: 0.0,
            anchor_x: 0.5,
            anchor_y: 0.5,
            width: 1920.0,
            height: 1080.0,
            flip_x: false,
            flip_y: false,
        },
        compositing: EvaluatedCompositing {
            opacity: 1.0,
            blend_mode: ner_evaluation::BlendMode::Normal,
            blend_mode_param: None,
        },
        effects: vec![],
        crop: None,
        typography: None,
        shape: None,
        media: Some(MediaRef {
            src: String::new(),
            provider_key: String::new(),
            local_time_ms: 0.0,
            width: 1920.0,
            height: 1080.0,
            frame_blend: 0.0,
            source_reversed: false,
            trim_from_ms: 0.0,
            trim_to_ms: 0.0,
        }),
        transition_opacity: 1.0,
        additive_blend: false,
        is_adjustment: false,
        is_colormatte: false,
        colormatte_color: None,
        merged_clip_data: None,
        track_type: "video".to_string(),
        track_order: 0,
        masks: vec![],
        transition_kind: None,
        transition_params: HashMap::new(),
        transition_pair_clip_id: None,
        transition_progress: 0.0,
        transition_is_incoming: false,
        recordly: None,
    }
}

/// Minimal single-video-clip project (Phase 6 temporal tests).
pub fn minimal_video_project(clip: Clip) -> ner_snapshot::ProjectState {
    ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 2000.0,
        total_frames: 60,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ner_snapshot::Track {
            id: "track-1".to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip],
        transitions: vec![],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    }
}

/// make_effect with a raw JSON param map (Phase 6 tests).
pub fn make_effect_json(kind: &str, params: serde_json::Map<String, serde_json::Value>) -> Effect {
    Effect {
        id: "fx-p6".to_string(),
        kind: kind.to_string(),
        params: params.into_iter().collect(),
        enabled: true,
    }
}
