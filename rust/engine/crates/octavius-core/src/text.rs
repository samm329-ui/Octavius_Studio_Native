//! N8 text model: text clip creation, inspector detail surface, caption
//! creation, font/animation detail commands.
//!
//! Source authority:
//! - `editing-toolbar.tsx:112-156` (`doAddText` — track selection, start at
//!   max text-track end, 5000ms default, exact details object);
//! - `panels/text-properties-panel.tsx:48-103` (detail writes go through
//!   `UPDATE_CLIP.details`, nested `effects` merge; transform through
//!   `updateTransform`);
//! - `panels/animation-gallery-panel.tsx:21-34,466-485` (the 12 text animations
//!   and the exact `animations/animDurationMs/perWordStaggerMs` patch);
//! - `data/fonts.ts` + `utils/fonts.ts` (font rows -> canonical `FontData`,
//!   family/url clip-detail writes);
//! - `data/caption-template-apply.ts` (caption template detail patch).
//!
//! React/JSX modules are not TTR targets; this is the behavior-only port.

use crate::caption_templates;
use crate::fonts;
use crate::model::{Clip, ClipType, Project, TimeRange, Track, TrackGroup, TrackType};
use serde_json::{json, Value};
use uuid::Uuid;

pub const TEXT_DEFAULT_DURATION_MS: f64 = 5000.0;

pub fn default_text_details() -> Value {
    json!({
        "text": "New Text",
        "fontSize": 80.0,
        "color": "#ffffff",
        "fontFamily": "Inter",
        "textAlign": "center"
    })
}

/// Exact port of editing-toolbar `doAddText` track choice and default clip.
pub fn create_text_clip(project: &Project, clip_id: &str) -> (Track, Clip) {
    let mut ordered: Vec<&Track> = project.tracks.values().collect();
    ordered.sort_by_key(|t| t.order);
    let text_tracks: Vec<&&Track> = ordered
        .iter()
        .filter(|t| t.track_type == TrackType::Text)
        .collect();

    let mut track = if !text_tracks.is_empty() {
        let mut best = text_tracks[0];
        let mut max_end = 0.0f64;
        for t in text_tracks.iter() {
            let ends: Vec<f64> = project
                .clips
                .values()
                .filter(|c| c.track_id == t.id)
                .map(|c| c.display.to)
                .collect();
            if ends.is_empty() {
                if max_end == 0.0 {
                    best = t;
                }
            } else {
                let last_end = ends.into_iter().fold(0.0f64, f64::max);
                if last_end > max_end {
                    max_end = last_end;
                    best = t;
                }
            }
        }
        (*best).clone()
    } else {
        Track {
            id: format!("track-{}", Uuid::new_v4()),
            track_type: TrackType::Text,
            group: TrackGroup::Text,
            name: "T1".to_string(),
            order: ordered.len() as i32,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        }
    };
    let start_ms = if !track.id.is_empty() {
        let ends: Vec<f64> = project
            .clips
            .values()
            .filter(|c| c.track_id == track.id)
            .map(|c| c.display.to)
            .collect();
        ends.into_iter().fold(0.0f64, f64::max)
    } else {
        0.0
    };
    let clip = Clip {
        id: clip_id.to_string(),
        clip_type: ClipType::Text,
        track_id: track.id.clone(),
        asset_id: None,
        name: "Text".to_string(),
        display: TimeRange {
            from: start_ms,
            to: start_ms + TEXT_DEFAULT_DURATION_MS,
        },
        trim: TimeRange {
            from: 0.0,
            to: TEXT_DEFAULT_DURATION_MS,
        },
        transform: Default::default(),
        details: default_text_details(),
        applied_effects: Vec::new(),
        effect_ids: Vec::new(),
        keyframe_ids: Vec::new(),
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
    };
    track.clip_ids.push(clip_id.to_string());
    (track, clip)
}

/// TS text/caption detail merge. `effects` is nested and must be merged, not
/// replaced; every other scalar is a direct patch.
pub fn merge_text_details(current: &Value, patch: &Value) -> Value {
    let mut out = current.as_object().cloned().unwrap_or_default();
    if let Some(map) = patch.as_object() {
        for (k, v) in map {
            if k == "effects" {
                let current_effects = out.get("effects").cloned().unwrap_or_else(|| json!({}));
                out.insert(k.clone(), merge_json_objects(&current_effects, v));
            } else {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(out)
}

fn merge_json_objects(base: &Value, patch: &Value) -> Value {
    let mut out = base.as_object().cloned().unwrap_or_default();
    if let Some(map) = patch.as_object() {
        for (k, v) in map {
            out.insert(k.clone(), v.clone());
        }
    }
    Value::Object(out)
}

pub fn text_animation_details(key: &str) -> Option<Value> {
    let item = text_animations::gallery_by_key(key)?;
    let animations = if item.loop_ {
        json!({"in": null, "out": null, "loop": {"name": key}})
    } else {
        json!({
            "in": { "name": key, "direction": item.direction.unwrap_or("normal") },
            "out": null,
            "loop": null
        })
    };
    Some(json!({
        "animations": animations,
        "perWordStaggerMs": item.default_stagger_ms,
        "animDurationMs": item.default_duration_ms
    }))
}

pub fn clear_text_animation_details() -> Value {
    json!({ "animations": { "in": null, "out": null, "loop": null } })
}

pub fn set_font_details(clip: &Clip, face_id: &str) -> Option<Value> {
    let face = fonts::face_by_id(face_id)?;
    let mut out = clip.details.as_object().cloned().unwrap_or_default();
    for (k, v) in fonts::font_details_for_face(face).as_object()? {
        out.insert(k.clone(), v.clone());
    }
    Some(Value::Object(out))
}

pub fn apply_caption_template_details(id: &str, text: &str) -> Value {
    caption_templates::template_details_patch(id, text)
}

pub fn make_caption_clip(
    clip_id: &str,
    track: &Track,
    text: &str,
    start_ms: f64,
    end_ms: f64,
) -> Clip {
    let template = caption_templates::get_template(caption_templates::default_template_id());
    let mut details = caption_templates::template_details_patch(
        template["id"].as_str().unwrap_or("clean-motion"),
        text,
    );
    let obj = details.as_object_mut().unwrap();
    obj.insert(
        "words".into(),
        json!([
            { "start": 0.0, "end": (end_ms - start_ms).max(1.0), "word": text }
        ]),
    );
    Clip {
        id: clip_id.to_string(),
        clip_type: ClipType::Caption,
        track_id: track.id.clone(),
        asset_id: None,
        name: "Caption".to_string(),
        display: TimeRange {
            from: start_ms,
            to: end_ms,
        },
        trim: TimeRange {
            from: 0.0,
            to: (end_ms - start_ms).max(0.0),
        },
        transform: crate::model::Transform {
            scale_x: 0.85,
            scale_y: 0.85,
            ..Default::default()
        },
        details,
        applied_effects: Vec::new(),
        effect_ids: Vec::new(),
        keyframe_ids: Vec::new(),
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

pub fn create_caption_track(project: &Project) -> Track {
    let mut ordered: Vec<&Track> = project.tracks.values().collect();
    ordered.sort_by_key(|t| t.order);
    if let Some(t) = ordered.iter().find(|t| t.track_type == TrackType::Caption) {
        return (*t).clone();
    }
    Track {
        id: format!("caption-{}", Uuid::new_v4()),
        track_type: TrackType::Caption,
        group: TrackGroup::Subtitle,
        name: "S1".to_string(),
        order: ordered.len() as i32,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: vec![],
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    }
}

pub fn split_caption_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(|s| s.to_string()).collect()
}

pub mod text_animations {
    include!("text_animations_registry.rs");

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct GalleryAnimation<'a> {
        pub key: &'a str,
        pub label: &'a str,
        pub category: &'a str,
        pub keyframe: &'a str,
        pub default_duration_ms: f64,
        pub default_stagger_ms: f64,
        pub direction: Option<&'a str>,
        pub loop_: bool,
    }

    pub fn all() -> Vec<GalleryAnimation<'static>> {
        TEXT_GALLERY_ANIMATIONS
            .iter()
            .map(
                |(key, label, category, keyframe, dur, stagger, direction, loop_)| {
                    GalleryAnimation {
                        key,
                        label,
                        category,
                        keyframe,
                        default_duration_ms: *dur,
                        default_stagger_ms: *stagger,
                        direction: *direction,
                        loop_: *loop_,
                    }
                },
            )
            .collect()
    }

    pub fn gallery_by_key(key: &str) -> Option<GalleryAnimation<'static>> {
        all().into_iter().find(|a| a.key == key)
    }

    pub fn is_known_gallery(key: &str) -> bool {
        TEXT_GALLERY_ANIMATION_KEYS.contains(&key)
    }

    pub fn is_known_legacy_preset(key: &str) -> bool {
        TEXT_PRESET_NAMES.contains(&key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::create_empty_project;

    #[test]
    fn text_default_details_match_editing_toolbar() {
        let d = default_text_details();
        assert_eq!(d["text"], "New Text");
        assert_eq!(d["fontSize"], 80.0);
        assert_eq!(d["color"], "#ffffff");
        assert_eq!(d["fontFamily"], "Inter");
        assert_eq!(d["textAlign"], "center");
    }

    #[test]
    fn create_text_uses_existing_text_track_after_last_end() {
        let mut p = create_empty_project("t");
        let tr = Track {
            id: "t1".into(),
            track_type: TrackType::Text,
            group: TrackGroup::Text,
            name: "T1".into(),
            order: 1,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        };
        p.tracks.insert(tr.id.clone(), tr.clone());
        let (_, mut clip) = create_text_clip(&p, "c1");
        clip.display = TimeRange {
            from: 1234.0,
            to: 4000.0,
        };
        p.clips.insert(clip.id.clone(), clip);
        let (_, clip2) = create_text_clip(&p, "c2");
        assert_eq!(clip2.track_id, "t1");
        assert_eq!(clip2.display.from, 4000.0);
        assert_eq!(clip2.display.to, 9000.0);
    }

    #[test]
    fn effects_details_merge_is_nested_like_text_panel() {
        let current = json!({"effects": {"shadow": {"x":1}, "glow": {"r":2}}});
        let merged = merge_text_details(&current, &json!({"effects": {"shadow": {"x":9}}}));
        assert_eq!(merged["effects"]["shadow"]["x"], 9);
        assert_eq!(merged["effects"]["glow"]["r"], 2);
    }

    #[test]
    fn gallery_animation_patch_matches_source_apply() {
        let d = text_animation_details("slideUp").unwrap();
        assert_eq!(d["animations"]["in"]["name"], "slideUp");
        assert_eq!(d["animations"]["in"]["direction"], "normal");
        assert_eq!(d["perWordStaggerMs"], 40.0);
        assert_eq!(d["animDurationMs"], 250.0);
        let loop_d = text_animation_details("spin").unwrap();
        assert_eq!(loop_d["animations"]["loop"]["name"], "spin");
        assert!(loop_d["animations"]["in"].is_null());
    }

    #[test]
    fn text_animation_inventory_matches_generated_source_count() {
        assert_eq!(text_animations::TEXT_GALLERY_ANIMATION_COUNT, 12);
        assert_eq!(text_animations::TEXT_GALLERY_ANIMATION_KEYS.len(), 12);
        assert_eq!(text_animations::TEXT_PRESET_NAMES.len(), 61);
        assert!(text_animations::is_known_gallery("rotation"));
        assert!(text_animations::is_known_legacy_preset("scaleIn"));
    }

    #[test]
    fn caption_template_patch_is_generated_source_exact() {
        let d = apply_caption_template_details("kalakar", "hello");
        assert_eq!(d["fontFamily"], "Bebas Neue");
        assert_eq!(d["effects"]["glow"]["radius"], 12);
        assert_eq!(d["animation"]["entry"], "fadeIn");
        assert_eq!(d["appliedTemplateId"], "kalakar");
    }
}
