use super::*;
use crate::model::*;

fn make_clip(id: &str, track_id: &str, from: f64, to: f64) -> Clip {
    Clip {
        id: id.to_string(),
        clip_type: ClipType::Video,
        track_id: track_id.to_string(),
        asset_id: None,
        name: id.to_string(),
        display: TimeRange { from, to },
        trim: TimeRange { from: 0.0, to: to - from },
        transform: Default::default(),
        details: serde_json::json!({}),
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

fn test_project() -> Project {
    let mut p = create_empty_project("test");
    let track = Track {
        id: "track-1".to_string(),
        name: "V1".to_string(),
        track_type: TrackType::Video,
        group: TrackGroup::Video,
        order: 0,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: Vec::new(),
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    };
    p.tracks.insert("track-1".to_string(), track);
    p
}

#[test]
fn test_overwrite_head_split_and_roll() {
    let mut p = test_project();
    let base_clip = make_clip("base-1", "track-1", 1000.0, 5000.0);
    p.clips.insert(base_clip.id.clone(), base_clip);
    p.tracks.get_mut("track-1").unwrap().clip_ids.push("base-1".to_string());

    // Overwrite middle: 2000 to 3000
    let cutter = make_clip("cutter-1", "track-1", 2000.0, 3000.0);

    let res = overwrite_clip(&mut p, "track-1", cutter).unwrap();
    assert!(res.contains(&"cutter-1".to_string()));
    // Original base-1 is head: from 1000 to 2000
    let head = p.clips.get("base-1").unwrap();
    assert_eq!(head.display.from, 1000.0);
    assert_eq!(head.display.to, 2000.0);

    // A new tail clip was created: from 3000 to 5000
    assert_eq!(p.clips.len(), 3);
}

#[test]
fn test_slip_edit() {
    let mut p = test_project();
    let mut clip = make_clip("c1", "track-1", 1000.0, 3000.0);
    clip.source_duration = Some(10000.0);
    clip.trim = TimeRange { from: 500.0, to: 2500.0 };
    p.clips.insert(clip.id.clone(), clip);

    let delta = slip_edit(&mut p, "c1", 200.0).unwrap();
    assert_eq!(delta, 200.0);
    let updated = p.clips.get("c1").unwrap();
    assert_eq!(updated.trim.from, 700.0);
    assert_eq!(updated.trim.to, 2700.0);
    assert_eq!(updated.display.from, 1000.0);
}

#[test]
fn test_roll_edit() {
    let mut p = test_project();
    let c1 = make_clip("c1", "track-1", 1000.0, 3000.0);
    let c2 = make_clip("c2", "track-1", 3000.0, 5000.0);
    p.clips.insert(c1.id.clone(), c1);
    p.clips.insert(c2.id.clone(), c2);
    p.tracks.get_mut("track-1").unwrap().clip_ids = vec!["c1".into(), "c2".into()];

    let delta = roll_edit(&mut p, "c1", "c2", 500.0).unwrap();
    assert_eq!(delta, 500.0);
    let c1_up = p.clips.get("c1").unwrap();
    let c2_up = p.clips.get("c2").unwrap();
    assert_eq!(c1_up.display.to, 3500.0);
    assert_eq!(c2_up.display.from, 3500.0);
}
