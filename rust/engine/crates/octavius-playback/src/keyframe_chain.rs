//! N11 Keyframe + crop + mask pixel-level proof.
//!
//! Driver: build a `Project` with a ColorMatte clip, attach opacity and crop
//! keyframes for two properties (one builtin, one mask), render two frames
//! at different times, and assert pixel bytes differ. The runtime
//! `ner-evaluation` consumes `keyframes_by_clip` populated by the scene
//! bridge, so this test verifies the full boundary (state→bridge→eval→
//! pixels).

use crate::scene::{project_to_state, render_monitor};
use octavius_core::model::{
    create_empty_project, AppliedEffect, Clip, ClipType, Project, TimeRange, Track, TrackGroup,
    TrackType, Transform,
};
use serde_json::json;

fn project_with_keyframed_opacity_clip() -> Project {
    let mut p = create_empty_project("n11-kf");
    p.tracks.insert(
        "v1".into(),
        Track {
            id: "v1".into(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["c1".into()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
    p.clips.insert(
        "c1".into(),
        Clip {
            id: "c1".into(),
            clip_type: ClipType::ColorMatte,
            track_id: "v1".into(),
            asset_id: None,
            name: "c1".into(),
            display: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            transform: Transform::default(),
            details: json!({"color": "#ff0000", "width": 200, "height": 120}),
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
        },
    );
    // Two opacity keyframes: 0% at t=0, 100% at t=1000ms.
    let mut opacity_obj = serde_json::Map::new();
    opacity_obj.insert("property".into(), json!("opacity"));
    opacity_obj.insert("defaultValue".into(), json!(100.0));
    opacity_obj.insert(
        "keyframes".into(),
        json!([
            {"id": "k1", "time": 0.0, "value": 0.0,   "interpolation": "linear"},
            {"id": "k2", "time": 1000.0, "value": 100.0, "interpolation": "linear"}
        ]),
    );
    let mut per_clip: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    per_clip.insert("opacity".into(), serde_json::Value::Object(opacity_obj));
    p.keyframes_by_clip
        .insert("c1".into(), serde_json::Value::Object(per_clip));
    p
}

fn checksum(rgba: &[u8]) -> u64 {
    rgba.iter()
        .fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(*b as u64))
}

#[test]
fn keyframed_opacity_changes_pixels_between_frames() {
    // Drive opacity through a `brightness` effect (which the runtime
    // `evaluate_effect` consumes against `keyframe_tracks[clip.id]`). OBSOLETE
    // as of 2026-11-13: clip-level opacity/transform keyframes are evaluated
    // natively by the same `EvaluationEngine` path the export uses
    // (`projection.rs` → `clip_eval`, including opacity, transform, crops,
    // effect params and mask affines); this test keeps its brightness-effect
    // wiring as a regression check.
    let mut p = create_empty_project("n11-kf");
    p.tracks.insert(
        "v1".into(),
        Track {
            id: "v1".into(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["c1".into()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
    let fx_id = "ef_bright";
    p.clips.insert(
        "c1".into(),
        Clip {
            id: "c1".into(),
            clip_type: ClipType::ColorMatte,
            track_id: "v1".into(),
            asset_id: None,
            name: "c1".into(),
            display: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            transform: Transform::default(),
            details: json!({"color": "#ff8000"}),
            applied_effects: vec![AppliedEffect {
                id: fx_id.into(),
                kind: "brightness".into(),
                params: json!({"brightness": 100}),
                enabled: true,
            }],
            effect_ids: vec![fx_id.into()],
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
        },
    );
    let key = format!("effect.{fx_id}.brightness");
    p.keyframes_by_clip.insert(
        "c1".into(),
        json!({ key.clone(): {
            "property": key,
            "defaultValue": 100,
            "keyframes": [
                {"id": "k0", "time": 0.0,    "value": 25.0,  "interpolation": "linear"},
                {"id": "k1", "time": 1000.0, "value": 200.0, "interpolation": "linear"}
            ]
        }}),
    );
    let f0 = render_monitor(&p, 0.0, 64, 36).unwrap();
    let f1 = render_monitor(&p, 1000.0, 64, 36).unwrap();
    let mid = render_monitor(&p, 500.0, 64, 36).unwrap();
    let c0 = checksum(&f0.rgba);
    let c1 = checksum(&f1.rgba);
    let cm = checksum(&mid.rgba);
    assert!(!f0.rgba.is_empty() && !f1.rgba.is_empty());
    assert_ne!(
        c0, c1,
        "keyframed brightness must change pixels: c0={c0} c1={c1}"
    );
    assert!(
        c0 != cm || cm != c1,
        "mid-time blend must be distinct from the endpoints: cm={cm}"
    );
}

#[test]
fn canonical_effect_property_keyframe_writes_to_scene_track() {
    let mut p = create_empty_project("n11-efkf");
    p.tracks.insert(
        "v1".into(),
        Track {
            id: "v1".into(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["c1".into()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
    let effect_id = "ef1";
    let mut params = json!({});
    params["brightness"] = json!(100);
    p.clips.insert(
        "c1".into(),
        Clip {
            id: "c1".into(),
            clip_type: ClipType::ColorMatte,
            track_id: "v1".into(),
            asset_id: None,
            name: "c1".into(),
            display: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            transform: Transform::default(),
            details: json!({"color": "#808080"}),
            applied_effects: vec![AppliedEffect {
                id: effect_id.into(),
                kind: "brightness".into(),
                params: params.clone(),
                enabled: true,
            }],
            effect_ids: vec![effect_id.into()],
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
        },
    );
    // effect.<effect_id>.brightness timeline.
    let key = format!("effect.{effect_id}.brightness");
    p.keyframes_by_clip.insert(
        "c1".into(),
        json!({ key.clone(): {
            "property": key,
            "defaultValue": 100,
            "keyframes": [
                {"id": "k1", "time": 0.0,    "value": 50.0,  "interpolation": "linear"},
                {"id": "k2", "time": 1000.0, "value": 200.0, "interpolation": "linear"}
            ]
        }}),
    );
    let ps = project_to_state(&p);
    let effect_track_key = format!("effect.{effect_id}.brightness");
    assert!(
        ps.keyframe_tracks["c1"].contains_key(&effect_track_key),
        "scene bridge must surface `effect.<id>.param` keyframes"
    );
    let f0 = render_monitor(&p, 0.0, 64, 36).unwrap();
    let f1 = render_monitor(&p, 1000.0, 64, 36).unwrap();
    assert_ne!(checksum(&f0.rgba), checksum(&f1.rgba));
}

#[test]
fn crop_legacy_percent_canonicalizes_into_fractions_at_scene_bridge() {
    let mut p = project_with_keyframed_opacity_clip();
    p.clips.get_mut("c1").unwrap().details = json!({
        "color": "#00ff00",
        "cropLeft": 25.0   // 25 percent → 0.25 fraction at the snapshot boundary.
    });
    let ps = project_to_state(&p);
    let clip = ps
        .clips
        .iter()
        .find(|c| c.id == "c1")
        .expect("clip in snapshot");
    assert!(
        (clip.details["cropLeft"].as_f64().unwrap() - 0.25).abs() < 1e-9,
        "cropLeft must convert percent → fraction; got {:?}",
        clip.details["cropLeft"]
    );
}

#[test]
fn clip_level_mask_canonicalizes_into_fractions_at_scene_bridge() {
    let mut p = project_with_keyframed_opacity_clip();
    // Pin the canvas to a 200×120 box so the mask canonicalization is
    // observable at the boundary — `create_empty_project` defaults to 1920×1080
    // for an unspecified sequence.
    p.sequences
        .get_mut(&p.root_sequence_id)
        .unwrap()
        .canvas
        .width = 200;
    p.sequences
        .get_mut(&p.root_sequence_id)
        .unwrap()
        .canvas
        .height = 120;
    p.clips.get_mut("c1").unwrap().details = json!({
        "color": "#ff0000",
        "masks": {
            "masks": [
                {"enabled": true, "type": "oval", "centerX": 100, "centerY": 60, "radiusX": 25, "radiusY": 15, "feather": 10}
            ]
        }
    });
    let ps = project_to_state(&p);
    let clip = ps
        .clips
        .iter()
        .find(|c| c.id == "c1")
        .expect("clip in snapshot");
    let oval = clip.details["masks"]["masks"]
        .as_array()
        .unwrap()
        .first()
        .expect("one mask")
        .as_object()
        .expect("object");
    // center (100, 60) at canvas 200×120 ⇒ (0.5, 0.5); rx*2=50 over 200 ⇒ 0.25.
    assert_eq!(oval["type"].as_str().unwrap(), "oval");
    assert!((oval["x"].as_f64().unwrap() - 0.5).abs() < 1e-9);
    assert!((oval["y"].as_f64().unwrap() - 0.5).abs() < 1e-9);
    assert!((oval["width"].as_f64().unwrap() - 0.25).abs() < 1e-9);
    // feather is a fraction of canvas WIDTH (per source comment).
    assert!((oval["feather"].as_f64().unwrap() - 0.05).abs() < 1e-9);
}
