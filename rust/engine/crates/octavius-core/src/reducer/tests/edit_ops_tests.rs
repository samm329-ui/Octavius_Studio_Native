#![allow(non_snake_case)]

use super::super::*;
use super::helpers::*;
use crate::commands::*;
use crate::model::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// N3/N4 acceptance seed: add → move → split → delete (display/trim world).
#[test]
fn scripted_edit_sequence_matches_ts_semantics() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    assert!(reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("a", 0.0, 2000.0),
            trackId: Some("t1".into())
        }
    ));
    assert_eq!(p.tracks["t1"].clip_ids, vec!["a"]);
    assert!(reduce(
        &mut p,
        EditorCommand::MoveClip {
            clipId: "a".into(),
            newStart: 500.0,
            newTrackId: None
        }
    ));
    assert_eq!(p.clips["a"].display.from, 500.0);
    assert!(reduce(
        &mut p,
        EditorCommand::SplitClip {
            clipId: "a".into(),
            splitTimeMs: 1000.0
        }
    ));
    assert_eq!(p.clips.len(), 2);
    assert_eq!(p.ui.selection.len(), 2);
    assert!(!p.clips.contains_key("a"));
    let total: f64 = p.clips.values().map(|c| c.duration_ms()).sum();
    assert!((total - 2000.0).abs() < 1e-6);
    let doomed = p.ui.selection.clone();
    assert!(reduce(
        &mut p,
        EditorCommand::DeleteClip { clipIds: doomed }
    ));
    assert!(p.clips.is_empty());
    assert!(p.tracks["t1"].clip_ids.is_empty());
}

#[test]
fn add_clip_extends_root_sequence_duration() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    let root_id = p.root_sequence_id.clone();
    let before = p.sequences[&root_id].duration;

    assert!(reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("a", 0.0, 2500.0),
            trackId: Some("t1".into()),
        },
    ));

    assert_eq!(p.sequences[&root_id].duration, before.max(2500.0));
}

#[test]
fn split_outside_clip_is_noop_like_ts_guard() {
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
            clip: clip("a", 0.0, 1000.0),
            trackId: Some("t1".into()),
        },
    );
    assert!(!reduce(
        &mut p,
        EditorCommand::SplitClip {
            clipId: "a".into(),
            splitTimeMs: 5000.0
        }
    ));
}

#[test]
fn move_clip_moves_only_the_named_clip_and_validates_track_group() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: Track {
                id: "audio1".into(),
                track_type: TrackType::Audio,
                group: TrackGroup::Audio,
                name: "A0".into(),
                order: 1,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                paired_track_id: None, format: None,
            solo: false,
            applied_effects: vec![],
            },
        },
    );
    let mut a = clip("a", 0.0, 1000.0);
    a.link_group_id = Some("g".into());
    let mut b = clip("b", 100.0, 1100.0);
    b.link_group_id = Some("g".into());
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: a,
            trackId: Some("t1".into()),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: b,
            trackId: Some("t1".into()),
        },
    );
    assert!(reduce(
        &mut p,
        EditorCommand::MoveClip {
            clipId: "a".into(),
            newStart: 250.0,
            newTrackId: None
        }
    ));
    assert_eq!(p.clips["a"].display.from, 250.0);
    assert_eq!(p.clips["b"].display.from, 100.0);
    assert!(!reduce(
        &mut p,
        EditorCommand::MoveClip {
            clipId: "a".into(),
            newStart: 400.0,
            newTrackId: Some("audio1".into()),
        }
    ));
    assert_eq!(p.clips["a"].track_id, "t1");
    assert_eq!(p.clips["a"].display.from, 250.0);
}

#[test]
fn remove_track_drops_its_clips() {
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
            clip: clip("a", 0.0, 500.0),
            trackId: Some("t1".into()),
        },
    );
    assert!(reduce(
        &mut p,
        EditorCommand::RemoveTrack {
            trackId: "t1".into()
        }
    ));
    assert!(p.clips.is_empty());
}

#[test]
fn delete_clip_command_expands_to_whole_link_group() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    let mut a = clip("a", 0.0, 1000.0);
    a.link_group_id = Some("g".into());
    let mut b = clip("b", 100.0, 1100.0);
    b.link_group_id = Some("g".into());
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: a,
            trackId: Some("t1".into()),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: b,
            trackId: Some("t1".into()),
        },
    );
    assert!(reduce(
        &mut p,
        EditorCommand::DeleteClip {
            clipIds: vec!["a".into()]
        }
    ));
    assert!(p.clips.is_empty());
}

#[test]
fn unmerge_clip_restores_children_order_and_selection() {
    let mut p = create_empty_project("t");
    let first = clip("first", 0.0, 1000.0);
    let second = clip("second", 1000.0, 2000.0);
    let mut merged = clip("merged", 0.0, 2000.0);
    merged.is_merged = true;
    merged.name = "first + second".into();
    merged.merged_clip_data = Some(vec![first.clone(), second.clone()]);
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: merged,
            trackId: Some("t1".into()),
        },
    );
    assert_eq!(p.tracks["t1"].clip_ids, vec!["merged"]);

    assert!(reduce(
        &mut p,
        EditorCommand::UnmergeClip {
            clipId: "merged".into()
        }
    ));
    assert!(!p.clips.contains_key("merged"));
    assert_eq!(p.clips["first"].id, "first");
    assert_eq!(p.clips["second"].id, "second");
    assert_eq!(p.tracks["t1"].clip_ids, vec!["first", "second"]);
    assert_eq!(p.ui.selection, vec!["first", "second"]);
}

#[test]
fn split_partitions_keyframes_names_selection_and_track_membership_like_ts() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    let mut a = clip("a", 0.0, 2000.0);
    a.trim = TimeRange {
        from: 0.0,
        to: 2000.0,
    };
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: a,
            trackId: Some("t1".into()),
        },
    );
    assert!(reduce(
        &mut p,
        EditorCommand::SetKeyframeTrack {
            clipId: "a".into(),
            property: "x".into(),
            track: serde_json::json!({
                "keyframes": [
                    {"id": "k1", "time": 500.0},
                    {"id": "k2", "time": 1500.0},
                ]
            }),
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SplitClip {
            clipId: "a".into(),
            splitTimeMs: 1000.0
        }
    ));
    assert!(!p.clips.contains_key("a"));
    assert_eq!(p.ui.selection.len(), 2);
    let first_id = p.ui.selection[0].clone();
    let second_id = p.ui.selection[1].clone();
    assert_eq!(p.clips[&first_id].name, "a (1)");
    assert_eq!(p.clips[&second_id].name, "a (2)");
    assert_eq!(
        (
            p.clips[&first_id].display.from,
            p.clips[&first_id].display.to
        ),
        (0.0, 1000.0)
    );
    assert_eq!(
        (p.clips[&first_id].trim.from, p.clips[&first_id].trim.to),
        (0.0, 1000.0)
    );
    assert_eq!(
        (
            p.clips[&second_id].display.from,
            p.clips[&second_id].display.to
        ),
        (1000.0, 2000.0)
    );
    assert_eq!(
        (p.clips[&second_id].trim.from, p.clips[&second_id].trim.to),
        (1000.0, 2000.0)
    );
    assert_eq!(
        p.tracks["t1"].clip_ids,
        vec![first_id.clone(), second_id.clone()]
    );
    assert_eq!(
        p.keyframes_by_clip[&first_id]["x"]["keyframes"][0]["time"],
        500.0
    );
    assert_eq!(
        p.keyframes_by_clip[&second_id]["x"]["keyframes"][0]["time"],
        500.0
    );
}

#[test]
fn clone_commands_create_numbered_lanes_copies_and_selection_like_ts() {
    let mut p = create_empty_project_without_lanes("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("a", 100.0, 600.0),
            trackId: Some("t1".into()),
        },
    );
    assert!(reduce(
        &mut p,
        EditorCommand::CloneClip { clipId: "a".into() }
    ));
    let seq = p.sequences[&p.root_sequence_id].clone();
    assert_eq!(seq.track_ids.len(), 2);
    let lane_id = seq.track_ids[1].clone();
    assert_eq!(p.tracks[&lane_id].name, "V1");
    assert_eq!(p.tracks[&lane_id].order, 1);
    assert_eq!(p.ui.selection.len(), 1);
    let clone_id = p.ui.selection[0].clone();
    assert_eq!(p.clips[&clone_id].name, "a (copy)");
    assert_eq!(
        (
            p.clips[&clone_id].display.from,
            p.clips[&clone_id].display.to
        ),
        (100.0, 600.0)
    );
    assert_eq!(p.tracks[&lane_id].clip_ids, vec![clone_id.clone()]);

    assert!(reduce(
        &mut p,
        EditorCommand::CloneClipToNewLane {
            clipId: "a".into(),
            position: "above".into()
        }
    ));
    let seq = p.sequences[&p.root_sequence_id].clone();
    assert_eq!(seq.track_ids.len(), 3);
    let upper_lane = seq.track_ids[0].clone();
    assert_eq!(p.tracks[&upper_lane].name, "V2");
    assert_eq!(p.tracks[&upper_lane].order, -1);
    assert_eq!(p.ui.selection.len(), 1);
    assert_ne!(p.ui.selection[0], clone_id);
}

#[test]
fn merge_clips_builds_compound_clip_and_rejects_gaps_like_ts() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    let mut m1 = clip("m1", 0.0, 1000.0);
    m1.trim = TimeRange {
        from: 0.0,
        to: 1000.0,
    };
    let mut m2 = clip("m2", 1000.0, 2000.0);
    m2.trim = TimeRange {
        from: 1000.0,
        to: 2000.0,
    };
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: m1,
            trackId: Some("t1".into()),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: m2,
            trackId: Some("t1".into()),
        },
    );
    assert!(reduce(
        &mut p,
        EditorCommand::MergeClips {
            clipIds: vec!["m1".into(), "m2".into()]
        }
    ));
    assert_eq!(p.ui.selection.len(), 1);
    let merged_id = p.ui.selection[0].clone();
    assert_eq!(p.clips[&merged_id].name, "m1 + m2");
    assert_eq!(
        (
            p.clips[&merged_id].display.from,
            p.clips[&merged_id].display.to
        ),
        (0.0, 2000.0)
    );
    assert_eq!(
        (p.clips[&merged_id].trim.from, p.clips[&merged_id].trim.to),
        (0.0, 2000.0)
    );
    assert_eq!(p.clips[&merged_id].label.as_deref(), Some("merged"));
    assert_eq!(p.tracks["t1"].clip_ids, vec![merged_id]);

    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("n1", 0.0, 500.0),
            trackId: Some("t1".into()),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("n2", 600.0, 1100.0),
            trackId: Some("t1".into()),
        },
    );
    assert!(!reduce(
        &mut p,
        EditorCommand::MergeClips {
            clipIds: vec!["n1".into(), "n2".into()]
        }
    ));
}
