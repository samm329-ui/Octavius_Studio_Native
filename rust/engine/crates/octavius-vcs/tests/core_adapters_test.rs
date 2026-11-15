//! Task 5.2 verification: Core Slice Adapters (Project, Sequence, Track, Clip) (§B).

use octavius_core::model::{create_empty_project, Clip, ClipType, Sequence, SequenceTimebase, TimeRange, Track, TrackGroup, TrackType, Transform};
use octavius_vcs::adapter::*;
use serde_json::json;
use std::sync::Arc;

#[test]
fn test_project_adapter_lifecycle() {
    let adapter = ProjectAdapter::new();
    let mut p = create_empty_project("My Project");
    p.version = 2;
    p.root_sequence_id = "seq_main".to_string();

    let state = adapter.read(&p).unwrap();
    assert_eq!(state.subsystem_id, SubsystemId::new("project"));
    assert_eq!(state.payload["name"], "My Project");
    assert_eq!(state.payload["version"], 2);

    // Diff
    let mut target_state = state.clone();
    target_state.payload["name"] = json!("Renamed Project");
    let changes = adapter.diff(&state, &target_state).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, ChangeKind::Modified);

    // 3-way merge clean
    let mut ours = state.clone();
    ours.payload["name"] = json!("Renamed Project");
    let theirs = state.clone();
    let outcome = adapter.merge(&state, &ours, &theirs).unwrap();
    assert!(!outcome.is_conflicted());
    assert_eq!(outcome.state().payload["name"], "Renamed Project");

    // 3-way merge conflict
    let mut theirs_conflict = state.clone();
    theirs_conflict.payload["name"] = json!("Other Name");
    let conflict_outcome = adapter.merge(&state, &ours, &theirs_conflict).unwrap();
    assert!(conflict_outcome.is_conflicted());
    assert_eq!(conflict_outcome.conflicts().len(), 1);

    // Write candidate
    let mut candidate = p.clone();
    adapter.write(&mut candidate, &target_state).unwrap();
    assert_eq!(candidate.name, "Renamed Project");
}

#[test]
fn test_sequence_adapter_and_rational_timebase() {
    let adapter = SequenceAdapter::new();
    let mut p = create_empty_project("My Project");
    p.sequences.clear();

    p.sequences.insert("seq_1".to_string(), Sequence {
        id: "seq_1".to_string(), name: "Main Sequence".to_string(),
        duration: 5000.0, fps: 29.97, canvas: Default::default(),
        track_ids: vec!["trk_v1".to_string()], background: Default::default(),
        timebase: Some(SequenceTimebase { num: 30000, den: 1001 }),
    });

    let state = adapter.read(&p).unwrap();
    let seq_obj = &state.payload["sequences"]["seq_1"];
    assert_eq!(seq_obj["timebase"]["num"], 30000);
    assert_eq!(seq_obj["timebase"]["den"], 1001);

    // Validation
    assert!(adapter.validate(&p).unwrap().is_empty());

    // Incompatible zero timebase rejected
    p.sequences.get_mut("seq_1").unwrap().timebase = Some(SequenceTimebase { num: 0, den: 1001 });
    let violations = adapter.validate(&p).unwrap();
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].code, "ZERO_TIMEBASE");
}

#[test]
fn test_track_adapter_authoritative_clip_ids() {
    let adapter = TrackAdapter::new();
    let mut p = create_empty_project("My Project");
    p.tracks.clear();

    p.tracks.insert("trk_v1".to_string(), Track {
        id: "trk_v1".to_string(), track_type: TrackType::Video, group: TrackGroup::Video,
        name: "V1".to_string(), order: 0, locked: false, muted: false, hidden: false,
        clip_ids: vec!["c1".to_string(), "c2".to_string()], paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    });

    let base_state = adapter.read(&p).unwrap();

    // 3-way merge of ordered clip_ids
    let mut ours = base_state.clone();
    ours.payload["tracks"]["trk_v1"]["clip_ids"] = json!(["c1", "c_new", "c2"]);

    let theirs = base_state.clone();
    let outcome = adapter.merge(&base_state, &ours, &theirs).unwrap();
    assert!(!outcome.is_conflicted());
    assert_eq!(outcome.state().payload["tracks"]["trk_v1"]["clip_ids"], json!(["c1", "c_new", "c2"]));

    // Validation: duplicate clip in track rejected
    p.tracks.get_mut("trk_v1").unwrap().clip_ids = vec!["c1".to_string(), "c1".to_string()];
    let violations = adapter.validate(&p).unwrap();
    assert!(!violations.is_empty());
    assert!(violations.iter().any(|v| v.code == "DUPLICATE_CLIP_IN_TRACK"));
}

#[test]
fn test_clip_adapter_derived_projection_and_move_conflict() {
    let adapter = ClipAdapter::new();
    let mut p = create_empty_project("My Project");
    p.clips.clear();

    p.clips.insert("c1".to_string(), Clip {
        id: "c1".to_string(), clip_type: ClipType::Video, track_id: "trk_v1".to_string(),
        asset_id: Some("asset_mov".to_string()), name: "Clip 1".to_string(),
        display: TimeRange { from: 0.0, to: 1000.0 }, trim: TimeRange { from: 0.0, to: 1000.0 },
        transform: Transform::default(), details: json!({}), applied_effects: Vec::new(),
        effect_ids: Vec::new(), keyframe_ids: Vec::new(), metadata: None, link_group_id: None,
        is_rotoscope_subject: false, rotoscope_source_track_id: None, rotoscope_matte_set_id: None,
        rotoscope_matte_version: None, rotoscope_matte_quality: None, label: None,
        is_merged: false, merged_clip_data: None, source_fps: None, source_duration: None,
        insertion_in: None, insertion_out: None,
    });

    let base_state = adapter.read(&p).unwrap();

    // Move conflict: concurrent move of c1 to trk_v2 vs trk_v3
    let mut ours = base_state.clone();
    ours.payload["clips"]["c1"]["track_id"] = json!("trk_v2");

    let mut theirs = base_state.clone();
    theirs.payload["clips"]["c1"]["track_id"] = json!("trk_v3");

    let outcome = adapter.merge(&base_state, &ours, &theirs).unwrap();
    assert!(outcome.is_conflicted());
    assert_eq!(outcome.conflicts()[0].kind, octavius_vcs::merge::conflict::ConflictKind::DanglingReference);

    // Dependencies
    let deps = adapter.dependencies(&p).unwrap();
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].id, "asset_mov");
}

#[test]
fn test_cross_adapter_candidate_project_rule_and_integrity() {
    let mut reg = SubsystemRegistry::new();
    reg.register(Arc::new(ProjectAdapter::new())).unwrap();
    reg.register(Arc::new(SequenceAdapter::new())).unwrap();
    reg.register(Arc::new(TrackAdapter::new())).unwrap();
    reg.register(Arc::new(ClipAdapter::new())).unwrap();

    // Verify deterministic coverage report
    let rep = reg.coverage_report();
    assert_eq!(rep.total_subsystems, 4);
    assert_eq!(rep.fully_supported, 4);

    let original = create_empty_project("Original Project");

    // Coordinated candidate project mutation across Project, Sequence, Track, Clip
    let proj_state = SubsystemState::new(SubsystemId::new("project"), json!({
        "id": original.id, "name": "Coordinated Name", "version": 2,
        "root_sequence_id": "seq_main", "background": { "type": "color", "value": "#000" }, "view_timeline": true
    }), 2);

    let seq_state = SubsystemState::new(SubsystemId::new("sequence"), json!({
        "sequences": {
            "seq_main": { "id": "seq_main", "name": "Main", "fps": 30.0, "duration": 2000.0, "track_ids": ["trk_1"] }
        }
    }), 2);

    let trk_state = SubsystemState::new(SubsystemId::new("track"), json!({
        "tracks": {
            "trk_1": { "id": "trk_1", "name": "Track 1", "order": 0, "locked": false, "muted": false, "hidden": false, "clip_ids": ["c_1"] }
        }
    }), 2);

    let clip_state = SubsystemState::new(SubsystemId::new("clip"), json!({
        "clips": {
            "c_1": { "id": "c_1", "name": "Clip 1", "track_id": "trk_1", "display": { "from": 0.0, "to": 1000.0 }, "trim": { "from": 0.0, "to": 1000.0 } }
        }
    }), 2);

    // Apply all four mutations through Candidate-Project Rule
    let candidate = reg.write_candidate(&original, &[
        (SubsystemId::new("project"), proj_state),
        (SubsystemId::new("sequence"), seq_state),
        (SubsystemId::new("track"), trk_state),
        (SubsystemId::new("clip"), clip_state),
    ]).unwrap();

    assert_eq!(candidate.name, "Coordinated Name");
    assert_eq!(candidate.sequences.len(), 1);
    assert_eq!(candidate.tracks.len(), 1);
    assert_eq!(candidate.clips.len(), 1);
    assert_eq!(candidate.tracks["trk_1"].clip_ids, vec!["c_1"]);
    assert_eq!(candidate.clips["c_1"].track_id, "trk_1");

    // Verify active project untouched
    assert_eq!(original.name, "Original Project");
}
