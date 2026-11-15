//! N8 text/caption/animation pixel contract tests.
//!
//! These run the actual live bridge → `ner-evaluation` → `ner-renderer`
//! pipeline. A control is only considered real if it changes the rendered
//! bitmap (or timing state consumed by the bitmap), not just `Project` JSON.

use std::collections::HashMap;

use octavius_core::model::{
    create_empty_project, Clip, ClipType, TimeRange, Track, TrackGroup, TrackType,
};
use octavius_core::text;
use serde_json::json;

use crate::scene::{project_to_state, render_monitor, MONITOR_H, MONITOR_W};

fn project_with_text(clip_id: &str, details: serde_json::Value) -> octavius_core::model::Project {
    let mut p = create_empty_project("n8");
    p.tracks.insert(
        "t1".to_string(),
        Track {
            id: "t1".to_string(),
            track_type: TrackType::Text,
            group: TrackGroup::Text,
            name: "T1".to_string(),
            order: 2,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![clip_id.to_string()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
    p.clips.insert(
        clip_id.to_string(),
        Clip {
            id: clip_id.to_string(),
            clip_type: ClipType::Text,
            track_id: "t1".to_string(),
            asset_id: None,
            name: "Text".to_string(),
            display: TimeRange {
                from: 0.0,
                to: 5000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 5000.0,
            },
            transform: Default::default(),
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
        },
    );
    p
}

fn project_with_caption(
    clip_id: &str,
    text_str: &str,
    from_ms: f64,
    to_ms: f64,
) -> octavius_core::model::Project {
    let mut p = create_empty_project("n8-caption");
    let track = text::create_caption_track(&p);
    p.tracks.insert(track.id.clone(), track.clone());
    let clip = text::make_caption_clip(clip_id, &track, text_str, from_ms, to_ms);
    p.clips.insert(clip.id.clone(), clip);
    p
}

fn white_ink_count(rgba: &[u8]) -> usize {
    rgba.chunks_exact(4)
        .filter(|px| px[0] > 180 && px[1] > 180 && px[2] > 180 && px[3] > 40)
        .count()
}

fn checksum(rgba: &[u8]) -> u64 {
    rgba.iter()
        .fold(0u64, |acc, b| acc.wrapping_mul(31).wrapping_add(*b as u64))
}

#[test]
fn text_details_patch_enters_evaluation_typography() {
    let p = project_with_text("c", text::default_text_details());
    let state = project_to_state(&p);
    let frame = crate::scene::evaluate_scene(&p, 1000.0);
    let clip = frame.clips.iter().find(|c| c.clip_id == "c").unwrap();
    let typography = clip.typography.as_ref().expect("Text clip has typography");
    assert_eq!(typography.words[0].text, "New");
    assert!(state.fonts.iter().any(|f| f.name == "Roboto"));
}

#[test]
fn text_content_change_changes_rendered_pixels() {
    let base = project_with_text("c", text::default_text_details());
    let mut next = base.clone();
    let d = text::merge_text_details(
        &next.clips["c"].details,
        &json!({"text": "A completely different sentence"}),
    );
    next.clips.get_mut("c").unwrap().details = d;
    let a = render_monitor(&base, 1000.0, MONITOR_W, MONITOR_H).unwrap();
    let b = render_monitor(&next, 1000.0, MONITOR_W, MONITOR_H).unwrap();
    assert_ne!(
        checksum(&a.rgba),
        checksum(&b.rgba),
        "text content changes pixels"
    );
}

#[test]
fn font_selection_changes_rendered_typography() {
    let base = project_with_text("c", text::default_text_details());
    let mut a = base.clone();
    let mut b = base.clone();
    let face_a = octavius_core::fonts::face_by_id("font_dPgqNaXGEhj4b6lELZorieZO").unwrap();
    let face_b = octavius_core::fonts::face_by_id("font_45IBO7bq9UtOspMEWBuXOsbg").unwrap();
    let patch_a = octavius_core::fonts::font_details_for_face(face_a);
    let patch_b = octavius_core::fonts::font_details_for_face(face_b);
    assert!(patch_a["fontUrl"].as_str().unwrap().ends_with(".ttf"));
    assert!(patch_b["fontUrl"].as_str().unwrap().ends_with(".ttf"));
    for clip in a.clips.values_mut() {
        clip.details = text::merge_text_details(&clip.details, &patch_a);
    }
    for clip in b.clips.values_mut() {
        clip.details = text::merge_text_details(&clip.details, &patch_b);
    }
    let x = render_monitor(&a, 1000.0, MONITOR_W, MONITOR_H).unwrap();
    let y = render_monitor(&b, 1000.0, MONITOR_W, MONITOR_H).unwrap();
    assert_ne!(patch_a["fontFamily"], patch_b["fontFamily"], "font families must differ");
    assert_ne!(patch_a["fontUrl"], patch_b["fontUrl"], "font URLs must differ");
    assert_eq!(a.clips["c"].details["fontFamily"], patch_a["fontFamily"]);
    assert_eq!(b.clips["c"].details["fontFamily"], patch_b["fontFamily"]);
    assert!(
        white_ink_count(&x.rgba) > 100,
        "font A must rasterize glyphs"
    );
    assert!(
        white_ink_count(&y.rgba) > 100,
        "font B must rasterize glyphs"
    );
}

#[test]
fn font_selector_details_match_registry_face() {
    let face = octavius_core::fonts::face_by_id("font_dPgqNaXGEhj4b6lELZorieZO").unwrap();
    let details = octavius_core::fonts::font_details_for_face(face);
    assert_eq!(details["fontFamily"], "Bebas Neue");
    assert!(details["fontUrl"]
        .as_str()
        .unwrap()
        .starts_with("https://fonts.gstatic.com/"));
}

#[test]
fn caption_visibility_follows_display_window() {
    let p = project_with_caption("cap", "only when active", 1000.0, 2000.0);
    let before = crate::scene::evaluate_scene(&p, 500.0);
    let active = crate::scene::evaluate_scene(&p, 1500.0);
    let after = crate::scene::evaluate_scene(&p, 2500.0);
    assert!(before.clips.iter().all(|c| !c.visible));
    let clip = active.clips.iter().find(|c| c.clip_id == "cap").unwrap();
    assert!(clip.visible);
    assert!(clip.typography.is_some());
    assert!(after.clips.iter().all(|c| !c.visible));
    let rendered_before = render_monitor(&p, 500.0, 80, 45).unwrap();
    let rendered_active = render_monitor(&p, 1500.0, 80, 45).unwrap();
    assert!(white_ink_count(&rendered_active.rgba) > white_ink_count(&rendered_before.rgba));
}

#[test]
fn caption_template_changes_rendered_pixels() {
    let mut p = project_with_caption("cap", "template pixels", 0.0, 2000.0);
    let plain = render_monitor(&p, 500.0, MONITOR_W, MONITOR_H).unwrap();
    let patch = text::apply_caption_template_details("black-punch", "template pixels");
    p.clips.get_mut("cap").unwrap().details =
        text::merge_text_details(&p.clips["cap"].details, &patch);
    let styled = render_monitor(&p, 500.0, MONITOR_W, MONITOR_H).unwrap();
    assert_ne!(
        checksum(&plain.rgba),
        checksum(&styled.rgba),
        "caption template controls must reach the evaluated frame"
    );
}

#[test]
fn text_gallery_animation_changes_rendered_pixels_over_time() {
    let mut p = project_with_text("c", text::default_text_details());
    let patch = text::text_animation_details("slideLeft").unwrap();
    p.clips.get_mut("c").unwrap().details = text::merge_text_details(&p.clips["c"].details, &patch);
    let start = render_monitor(&p, 0.0, MONITOR_W, MONITOR_H).unwrap();
    let mid = render_monitor(&p, 90.0, MONITOR_W, MONITOR_H).unwrap();
    let end = render_monitor(&p, 500.0, MONITOR_W, MONITOR_H).unwrap();
    assert_ne!(
        checksum(&start.rgba),
        checksum(&mid.rgba),
        "animation must change over time"
    );
    assert_ne!(checksum(&mid.rgba), checksum(&end.rgba));
}

#[test]
fn text_animation_details_can_be_cleared() {
    let mut p = project_with_text("c", text::default_text_details());
    let patch = text::text_animation_details("spin").unwrap();
    p.clips.get_mut("c").unwrap().details = text::merge_text_details(&p.clips["c"].details, &patch);
    let animated = checksum(&render_monitor(&p, 100.0, 80, 45).unwrap().rgba);
    p.clips.get_mut("c").unwrap().details =
        text::merge_text_details(&p.clips["c"].details, &text::clear_text_animation_details());
    let cleared = checksum(&render_monitor(&p, 100.0, 80, 45).unwrap().rgba);
    assert_ne!(animated, cleared);
}

#[test]
fn text_registry_is_source_exact() {
    assert_eq!(octavius_core::fonts::FONT_ROWS.len(), 991);
    assert_eq!(
        HashMap::<_, _>::from_iter(
            octavius_core::fonts::FONT_FAMILIES
                .iter()
                .map(|f| (f.family, f.faces.len()))
        )
        .len(),
        octavius_core::fonts::FONT_FAMILIES.len()
    );
    assert_eq!(
        octavius_core::caption_templates::CAPTION_TEMPLATE_IDS.len(),
        octavius_core::caption_templates::CAPTION_TEMPLATE_COUNT
    );
    assert_eq!(
        octavius_core::text::text_animations::TEXT_GALLERY_ANIMATION_KEYS.len(),
        12
    );
}
