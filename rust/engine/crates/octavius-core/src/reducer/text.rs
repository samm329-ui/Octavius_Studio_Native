#![allow(non_snake_case)]

use crate::model::{Clip, ClipType, TimeRange, Track, TrackGroup, TrackType};

/// Creates a text track lane (TS `createTrack("text")` default in toolbars).
pub fn make_text_track(order: i32) -> Track {
    Track {
        id: uuid::Uuid::new_v4().to_string(),
        track_type: TrackType::Text,
        group: TrackGroup::Text,
        name: "T1".to_string(),
        order,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: Vec::new(),
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    }
}

/// TS add-text/add-caption clip factory (media/editing/timeline toolbars):
/// 5s clip at lane end, Inter 80 white / caption 60 white centered.
pub fn make_text_clip(track_id: &str, start_ms: f64, caption: bool) -> Clip {
    let (name, clip_type, font_size) = if caption {
        ("Caption", ClipType::Caption, 60)
    } else {
        ("Text", ClipType::Text, 80)
    };
    Clip {
        id: uuid::Uuid::new_v4().to_string(),
        clip_type,
        track_id: track_id.to_string(),
        asset_id: None,
        name: name.to_string(),
        display: TimeRange {
            from: start_ms,
            to: start_ms + 5000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 5000.0,
        },
        transform: Default::default(),
        details: serde_json::json!({
            "text": if caption { "Caption" } else { "New Text" },
            "fontSize": font_size,
            "color": "#ffffff",
            "fontFamily": "Inter",
            "textAlign": "center",
        }),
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
