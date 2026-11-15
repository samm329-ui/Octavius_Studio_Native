#![allow(non_snake_case)]

use super::super::*;
use crate::commands::EditorCommand;
use crate::model::{
    create_empty_project, create_empty_project_without_lanes, Clip, ClipType, Project, TimeRange,
    Track, TrackGroup, TrackType,
};
use std::collections::HashMap;

pub(crate) fn track(id: &str, order: i32) -> Track {
    Track {
        id: id.into(),
        track_type: TrackType::Video,
        group: TrackGroup::Video,
        name: id.into(),
        order,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: vec![],
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    }
}

pub(crate) fn clip(id: &str, from: f64, to: f64) -> Clip {
    Clip {
        id: id.into(),
        clip_type: ClipType::Video,
        track_id: "t1".into(),
        asset_id: None,
        name: id.into(),
        display: TimeRange { from, to },
        trim: TimeRange {
            from: 0.0,
            to: to - from,
        },
        transform: Default::default(),
        details: serde_json::json!({"volume": 100}),
        applied_effects: vec![],
        effect_ids: vec![],
        keyframe_ids: vec![],
        metadata: None,
        link_group_id: None,
        is_rotoscope_subject: false,
        rotoscope_source_track_id: None,
        rotoscope_matte_set_id: None,
        rotoscope_matte_version: None,
        rotoscope_matte_quality: None,
        label: None,
        is_merged: false,
        merged_clip_data: None,
        source_fps: None,
        source_duration: None,
        insertion_in: None,
        insertion_out: None,
    }
}

pub(crate) fn transition_with_clips_fixture() -> Project {
    let mut p = create_empty_project("t");
    let mut a = clip("a", 0.0, 2000.0);
    a.trim = TimeRange {
        from: 0.0,
        to: 4700.0,
    };
    let mut b = clip("b", 2000.0, 4000.0);
    b.trim = TimeRange {
        from: 1500.0,
        to: 4000.0,
    };
    p.clips.insert("a".into(), a);
    p.clips.insert("b".into(), b);
    p.transitions.insert(
        "tr1".into(),
        crate::model::Transition {
            id: "tr1".into(),
            kind: "crossfade".into(),
            outgoing_clip_id: "a".into(),
            incoming_clip_id: Some("b".into()),
            placement: crate::model::TransitionPlacement::Between,
            duration_ms: 1000.0,
            alignment: crate::model::TransitionAlignment::Center,
            easing: crate::model::TransitionEasing::EaseInOut,
            params: HashMap::new(),
            reverse: false,
            handles: crate::model::TransitionHandles::default(),
        },
    );
    p
}

pub(crate) fn trim_clip(id: &str, display: (f64, f64), trim: (f64, f64)) -> Clip {
    let mut c = clip(id, display.0, display.1);
    c.trim = TimeRange {
        from: trim.0,
        to: trim.1,
    };
    c.source_duration = Some(60.0);
    c
}

pub(crate) fn seeded() -> Project {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("a", 0.0, 2000.0),
            trackId: Some("t1".into()),
        },
    );
    p
}
