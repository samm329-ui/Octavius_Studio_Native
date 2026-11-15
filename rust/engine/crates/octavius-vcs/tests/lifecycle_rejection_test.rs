//! Phase 2 Task 5.3: Negative Lifecycle & Candidate Rejection Tests (§B, §15.2, §20.2).
//!
//! Verifies that invalid relationships, corrupted temporal intervals, duplicate
//! clip memberships, and invalid candidate mutations fail closed before publication,
//! leaving the active project state bit-for-bit unchanged.

use octavius_core::model::{
    create_empty_project, Background, CanvasSize, Clip, ClipType, Project, Sequence,
    SequenceTimebase, TimeRange, Track, TrackGroup, TrackType, Transform,
};
use octavius_vcs::adapter::*;
use octavius_vcs::VcsEngine;
use serde_json::json;
use tempfile::tempdir;

fn build_valid_project(proj_id: &str) -> Project {
    let mut p = create_empty_project("Rejection Test Baseline");
    p.id = proj_id.to_string();
    p.version = 2;
    p.root_sequence_id = "seq-1".to_string();
    p.tracks.clear();
    p.clips.clear();
    p.sequences.clear();

    p.sequences.insert("seq-1".to_string(), Sequence {
        id: "seq-1".to_string(),
        name: "Timeline".to_string(),
        duration: 10000.0,
        fps: 30.0,
        canvas: CanvasSize { width: 1920, height: 1080 },
        track_ids: vec!["trk-1".to_string(), "trk-2".to_string()],
        background: Background::default(),
        timebase: Some(SequenceTimebase { num: 30, den: 1 }),
    });

    p.tracks.insert("trk-1".to_string(), Track {
        id: "trk-1".to_string(), track_type: TrackType::Video, group: TrackGroup::Video,
        name: "Track 1".to_string(), order: 0, locked: false, muted: false, hidden: false,
        clip_ids: vec!["c-1".to_string()], paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
    });
    p.tracks.insert("trk-2".to_string(), Track {
        id: "trk-2".to_string(), track_type: TrackType::Video, group: TrackGroup::Video,
        name: "Track 2".to_string(), order: 1, locked: false, muted: false, hidden: false,
        clip_ids: vec!["c-2".to_string()], paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    });

    let mk = |id: &str, trk: &str, from: f64, to: f64| Clip {
        id: id.to_string(), name: format!("Clip {}", id), track_id: trk.to_string(),
        asset_id: Some("asset-1.mp4".to_string()), clip_type: ClipType::Video,
        display: TimeRange { from, to }, trim: TimeRange { from: 0.0, to: to - from },
        transform: Transform::default(), details: json!({}), applied_effects: Vec::new(),
        effect_ids: Vec::new(), keyframe_ids: Vec::new(), metadata: None, link_group_id: None,
        is_rotoscope_subject: false, rotoscope_source_track_id: None, rotoscope_matte_set_id: None,
        rotoscope_matte_version: None, rotoscope_matte_quality: None, label: None,
        is_merged: false, merged_clip_data: None, source_fps: None, source_duration: None,
        insertion_in: None, insertion_out: None,
    };
    p.clips.insert("c-1".to_string(), mk("c-1", "trk-1", 0.0, 3000.0));
    p.clips.insert("c-2".to_string(), mk("c-2", "trk-2", 1000.0, 4000.0));
    // The Item 12 publication gate requires clip→asset references to
    // resolve; register the referenced asset (previously dangling).
    p.media_assets.push(octavius_core::model::MediaAsset {
        id: "asset-1.mp4".to_string(),
        name: "ClipSource.mp4".to_string(),
        kind: "video".to_string(),
        duration: Some(5000.0),
        width: Some(1920),
        height: Some(1080),
        fps: Some(30.0),
        probe: None,
        persist_status: Some("persisted".to_string()),
        asset_ref: Some("sha256-0000000000000000000000000000000000000000000000000000000000000001".to_string()),
        decode_strategy: Some("native".to_string()),
        native_path: Some("/media/footage/source.mp4".to_string()),
        source_url: None,
        provenance: None,
    });
    p
}

#[test]
fn test_negative_duration_candidate_rejected_without_modifying_active_project() {
    let dir = tempdir().unwrap();
    let engine = VcsEngine::open_or_init(dir.path(), "proj-neg-duration").unwrap();
    let initial = build_valid_project("proj-neg-duration");
    let (s0, active_proj) = engine.save_candidate_version(&initial, &[], Some("Base".into()), None, None).unwrap();

    let reg = create_core_subsystem_registry();
    let mut clip_state = reg.read(&SubsystemId::new("clip"), &active_proj).unwrap();
    // Negative duration: display.from > display.to (5000.0 > 2000.0)
    clip_state.payload["clips"]["c-1"]["display"]["from"] = json!(5000.0);
    clip_state.payload["clips"]["c-1"]["display"]["to"] = json!(2000.0);

    let res = engine.save_candidate_version(&active_proj, &[(SubsystemId::new("clip"), clip_state)], Some("Bad".into()), None, None);
    assert!(res.is_err(), "Candidate mutation with negative duration must fail closed");

    // Active project state is bit-for-bit unchanged
    assert_eq!(active_proj.clips["c-1"].display.from, 0.0);
    assert_eq!(active_proj.clips["c-1"].display.to, 3000.0);

    // Repository HEAD untouched
    let head = engine.repo.get_head_branch().unwrap();
    assert_eq!(head.head_commit_id.as_deref(), Some(s0.commit_id.as_str()));
}

#[test]
fn test_duplicate_clip_membership_rejected_fail_closed() {
    let dir = tempdir().unwrap();
    let engine = VcsEngine::open_or_init(dir.path(), "proj-dup-clip").unwrap();
    let initial = build_valid_project("proj-dup-clip");
    let (_, active_proj) = engine.save_candidate_version(&initial, &[], Some("Base".into()), None, None).unwrap();

    let reg = create_core_subsystem_registry();
    let mut trk_state = reg.read(&SubsystemId::new("track"), &active_proj).unwrap();
    // Add c-1 to trk-2 as well -> duplicate membership across tracks
    trk_state.payload["tracks"]["trk-2"]["clip_ids"].as_array_mut().unwrap().push(json!("c-1"));

    let res = engine.save_candidate_version(&active_proj, &[(SubsystemId::new("track"), trk_state)], Some("Duplicate".into()), None, None);
    assert!(res.is_err(), "Duplicate clip membership across tracks must fail closed");

    // Active project state untouched
    assert_eq!(active_proj.tracks["trk-2"].clip_ids, vec!["c-2"]);
}

#[test]
fn test_orphaned_clip_reference_rejected_fail_closed() {
    let dir = tempdir().unwrap();
    let engine = VcsEngine::open_or_init(dir.path(), "proj-orphan-clip").unwrap();
    let initial = build_valid_project("proj-orphan-clip");
    let (_, active_proj) = engine.save_candidate_version(&initial, &[], Some("Base".into()), None, None).unwrap();

    let reg = create_core_subsystem_registry();
    let mut clip_state = reg.read(&SubsystemId::new("clip"), &active_proj).unwrap();
    // Reference non-existent track
    clip_state.payload["clips"]["c-1"]["track_id"] = json!("non-existent-track-99");

    let res = engine.save_candidate_version(&active_proj, &[(SubsystemId::new("clip"), clip_state)], Some("Orphan".into()), None, None);
    assert!(res.is_err(), "Orphaned clip referencing invalid track must fail closed");

    assert_eq!(active_proj.clips["c-1"].track_id, "trk-1");
}

#[test]
fn test_zero_timebase_candidate_rejected_fail_closed() {
    let dir = tempdir().unwrap();
    let engine = VcsEngine::open_or_init(dir.path(), "proj-zero-tb").unwrap();
    let initial = build_valid_project("proj-zero-tb");
    let (_, active_proj) = engine.save_candidate_version(&initial, &[], Some("Base".into()), None, None).unwrap();

    let reg = create_core_subsystem_registry();
    let mut seq_state = reg.read(&SubsystemId::new("sequence"), &active_proj).unwrap();
    // Set invalid zero denominator
    seq_state.payload["sequences"]["seq-1"]["timebase"]["den"] = json!(0);

    let res = engine.save_candidate_version(&active_proj, &[(SubsystemId::new("sequence"), seq_state)], Some("Zero TB".into()), None, None);
    assert!(res.is_err(), "Zero rational timebase must fail closed");

    assert_eq!(active_proj.sequences["seq-1"].timebase.as_ref().unwrap().den, 1);
}
