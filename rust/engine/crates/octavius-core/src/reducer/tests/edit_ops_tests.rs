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
            splitTimeMs: 1000.0,
            temporaryIds: None,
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
            splitTimeMs: 5000.0,
            temporaryIds: None,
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
fn remove_track_clears_partner_pairing_trkpair() {
    // Cold-open project pairs its V1/A1 lanes; removing one side must clear
    // the survivor's back-reference instead of leaving it dangling.
    let mut p = create_empty_project("t");
    let video_id = p
        .tracks
        .values()
        .find(|t| t.track_type == TrackType::Video)
        .expect("cold-open video track")
        .id
        .clone();
    let audio_id = p.tracks[&video_id]
        .paired_track_id
        .clone()
        .expect("cold-open pair must exist");
    assert!(reduce(
        &mut p,
        EditorCommand::RemoveTrack {
            trackId: audio_id.clone()
        }
    ));
    assert!(!p.tracks.contains_key(&audio_id));
    assert_eq!(p.tracks[&video_id].paired_track_id, None);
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
fn split_linear_speed_and_opacity_preserves_source_and_samples() {
    let mut p = create_empty_project("t");
    reduce(&mut p, EditorCommand::AddTrack { track: track("t1", 0) });
    let mut a = clip("a", 0.0, 1000.0);
    a.trim = TimeRange { from: 0.0, to: 500.0 };
    reduce(&mut p, EditorCommand::AddClip { clip: a, trackId: Some("t1".into()) });
    let tracks = json!({
        "timeRemap": {"property":"timeRemap", "defaultValue":100, "keyframes":[
            {"id":"s0","time":0,"value":0,"interpolation":"linear"},
            {"id":"s1","time":1000,"value":100,"interpolation":"linear"}]},
        "opacity": {"property":"opacity", "defaultValue":1, "keyframes":[
            {"id":"o0","time":0,"value":0,"interpolation":"linear"},
            {"id":"o1","time":1000,"value":1,"interpolation":"linear"}]}
    });
    p.keyframes_by_clip.insert("a".into(), tracks);
    assert!(reduce(&mut p, EditorCommand::SplitClip {
        clipId: "a".into(), splitTimeMs: 500.0, temporaryIds: None,
    }));
    let left = &p.ui.selection[0];
    let right = &p.ui.selection[1];
    assert!((p.clips[left].trim.to - 125.0).abs() < 1e-8);
    assert!((p.clips[right].trim.from - 125.0).abs() < 1e-8);
    for (id, offset) in [(left, 0.0), (right, 500.0)] {
        let bag = &p.keyframes_by_clip[id];
        let mut actual_ids = p.clips[id].keyframe_ids.clone();
        let mut expected_ids = super::super::keyframes::split_bag_key_ids(bag);
        actual_ids.sort();
        expected_ids.sort();
        assert_eq!(actual_ids, expected_ids);
        let track = crate::keyframes::KeyframeTrack::from_json(
            "opacity", &p.keyframes_by_clip[id]["opacity"]).unwrap();
        for local in [0.0, 125.0, 250.0, 499.0] {
            let expected = (offset + local) / 1000.0;
            assert!((crate::keyframes::sample_number(&track, local) - expected).abs() < 1e-8);
        }
    }
    let speed = &p.keyframes_by_clip[right]["timeRemap"];
    assert!((super::super::keyframes::split_speed_source_delta(speed, 250.0).unwrap() - 156.25).abs() < 1e-8);
}

#[test]
fn split_unsupported_curve_leaves_linked_project_unchanged() {
    let mut p = create_empty_project("t");
    reduce(&mut p, EditorCommand::AddTrack { track: track("t1", 0) });
    reduce(&mut p, EditorCommand::AddClip { clip: clip("a", 0.0, 1000.0), trackId: Some("t1".into()) });
    p.keyframes_by_clip.insert("a".into(), json!({
        "opacity": {"property":"opacity", "keyframes":[
            {"id":"a","time":0,"value":0,"interpolation":"preset","presetRef":{"id":"spring"}},
            {"id":"b","time":1000,"value":1,"interpolation":"linear"}]}
    }));
    let before = p.clone();
    assert!(!reduce(&mut p, EditorCommand::SplitClip {
        clipId: "a".into(), splitTimeMs: 500.0, temporaryIds: None,
    }));
    assert_eq!(p.clips, before.clips);
    assert_eq!(p.keyframes_by_clip, before.keyframes_by_clip);
}

#[test]
fn split_cubic_preserves_samples_on_both_sides() {
    use super::super::keyframes::partition_keyframe_value;
    for (mode, out, input) in [
        ("bezier", [0.18, 0.1], [0.71, 0.9]),
        ("ease-in", [0.42, 0.0], [1.0, 1.0]),
        ("ease-out", [0.0, 0.0], [0.58, 1.0]),
        ("ease-in-out", [0.42, 0.0], [0.58, 1.0]),
    ] {
        let bag = json!({"opacity":{"property":"opacity","keyframes":[
            {"id":"a","time":0,"value":0.1,"interpolation":mode,"outHandle":out},
            {"id":"b","time":1000,"value":0.9,"interpolation":"linear","inHandle":input}
        ]}});
        let original = crate::keyframes::KeyframeTrack::from_json("opacity", &bag["opacity"]).unwrap();
        for cut in [125.0, 500.0, 875.0] {
            let (left, right) = partition_keyframe_value(&bag, cut, 1000.0).unwrap();
            let l = crate::keyframes::KeyframeTrack::from_json("opacity", &left["opacity"]).unwrap();
            let r = crate::keyframes::KeyframeTrack::from_json("opacity", &right["opacity"]).unwrap();
            for sample in 0..=100 {
                let t = sample as f64 * 10.0;
                let actual = if t <= cut { crate::keyframes::sample_number(&l, t) }
                    else { crate::keyframes::sample_number(&r, t - cut) };
                let expected = crate::keyframes::sample_number(&original, t);
                assert!((actual-expected).abs() < 0.000002, "{mode} cut {cut} at {t}: {actual} != {expected}");
            }
        }
    }
}

#[test]
fn split_cubic_speed_preserves_source_clock() {
    use super::super::keyframes::{partition_keyframe_value, split_speed_source_delta};
    use crate::keyframes::{KeyframeTrack, source_time_at_frame};
    for (mode, preset) in [("bezier", "linear"), ("ease-in-out", "linear"), ("preset", "ease")] {
        let bag = json!({"timeRemap":{"property":"timeRemap","keyframes":[
            {"id":"a","time":0,"value":25,"interpolation":mode,
                "outHandle":[0.18,0.1],"presetRef":{"id":preset}},
            {"id":"b","time":1000,"value":175,"interpolation":"linear","inHandle":[0.71,0.9]}
        ]}});
        let original = KeyframeTrack::from_json("timeRemap", &bag["timeRemap"]).unwrap();
        for cut in [125.0, 500.0, 875.0] {
            let delta = split_speed_source_delta(&bag["timeRemap"], cut).unwrap();
            let (left, right) = partition_keyframe_value(&bag, cut, 1000.0).unwrap();
            let l = KeyframeTrack::from_json("timeRemap", &left["timeRemap"]).unwrap();
            let r = KeyframeTrack::from_json("timeRemap", &right["timeRemap"]).unwrap();
            for t in (0..=100).map(|i| i as f64 * 10.0) {
                let actual = if t <= cut { source_time_at_frame(&l, t, 16) }
                    else { delta + source_time_at_frame(&r, t-cut, 16) };
                let expected = source_time_at_frame(&original, t, 16);
                assert!((actual-expected).abs() < 0.00001, "{mode} cut {cut} at {t}: {actual} != {expected}");
            }
        }
    }
}

#[test]
fn split_preserves_outer_fades_and_refuses_cuts_inside_envelopes() {
    let mut p = create_empty_project("t");
    reduce(&mut p, EditorCommand::AddTrack { track: track("t1", 0) });
    let mut a = clip("a", 0.0, 1000.0);
    a.trim = TimeRange { from: 0.0, to: 1000.0 };
    a.details = json!({"fadeInMs": 100.0, "fadeOutMs": 120.0});
    reduce(&mut p, EditorCommand::AddClip { clip: a, trackId: Some("t1".into()) });
    let before = p.clone();
    for cut in [50.0, 950.0] {
        assert!(!reduce(&mut p, EditorCommand::SplitClip {
            clipId: "a".into(), splitTimeMs: cut, temporaryIds: None,
        }));
        assert_eq!(p.clips, before.clips);
    }
    assert!(reduce(&mut p, EditorCommand::SplitClip {
        clipId: "a".into(), splitTimeMs: 500.0, temporaryIds: None,
    }));
    let left = &p.clips[&p.ui.selection[0]];
    let right = &p.clips[&p.ui.selection[1]];
    assert_eq!(left.details["fadeInMs"], 100.0);
    assert_eq!(left.details["fadeOutMs"], 0);
    assert_eq!(right.details["fadeInMs"], 0);
    assert_eq!(right.details["fadeOutMs"], 120.0);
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
                    {"id": "k1", "time": 500.0, "value": 0.0, "interpolation": "linear"},
                    {"id": "k2", "time": 1500.0, "value": 1.0, "interpolation": "linear"},
                ]
            }),
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SplitClip {
            clipId: "a".into(),
            splitTimeMs: 1000.0,
            temporaryIds: None,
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
        p.keyframes_by_clip[&second_id]["x"]["keyframes"][1]["time"],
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

#[test]
fn move_clip_to_a_missing_track_is_refused_and_leaves_state_intact() {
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
    let before = serde_json::to_value(&p).unwrap();
    assert!(!reduce(
        &mut p,
        EditorCommand::MoveClip {
            clipId: "a".into(),
            newStart: 500.0,
            newTrackId: Some("missing".into()),
        }
    ));
    assert_eq!(
        serde_json::to_value(&p).unwrap(),
        before,
        "a refused move must not touch the project"
    );
}

#[test]
fn set_keyframe_track_refuses_a_missing_clip_and_noops_an_identical_write() {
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
        EditorCommand::SetKeyframeTrack {
            clipId: "ghost".into(),
            property: "transform.x".into(),
            track: json!({ "keyframes": [] }),
        }
    ));
    assert!(
        p.keyframes_by_clip.get("ghost").is_none(),
        "no keyframe bag for a nonexistent clip"
    );

    let write = || EditorCommand::SetKeyframeTrack {
        clipId: "a".into(),
        property: "transform.x".into(),
        track: json!({ "keyframes": [{ "time": 0, "value": 1 }] }),
    };
    assert!(p.clips.contains_key("a"), "the fixture must contain the target clip");
    assert!(valid_authored_track(&p, "a", "transform.x", &json!({ "keyframes": [{ "time": 0, "value": 1 }] })));
    assert!(reduce(&mut p, write()), "the first write applies");
    assert!(!reduce(&mut p, write()), "an identical write is a no-op");
}

#[test]
fn native_speed_updates_geometry_once_and_honors_locks() {
    let mut p = seeded();
    assert!(reduce(&mut p, EditorCommand::SetClipSpeed { clipIds: vec!["a".into(), "a".into()], speed: 200.0 }));
    assert_eq!(p.clips["a"].display.to, 1000.0);
    assert_eq!(p.clips["a"].trim.to, 2000.0);
    assert_eq!(p.clips["a"].details["timeRemap"], 200.0);
    p.tracks.get_mut("t1").unwrap().locked = true;
    let before = p.clone();
    assert!(!reduce(&mut p, EditorCommand::SetClipSpeed { clipIds: vec!["a".into()], speed: 50.0 }));
    assert_eq!(p, before);
}

#[test]
fn native_subclip_uses_source_rate_and_free_lane_position() {
    let mut p = seeded();
    assert!(reduce(&mut p, EditorCommand::SetClipSpeed { clipIds: vec!["a".into()], speed: 200.0 }));
    assert!(reduce(&mut p, EditorCommand::MakeSubclip {
        clipId: "a".into(), fromMs: 200.0, toMs: 600.0, name: "Part".into()
    }));
    let sub = p.clips.values().find(|c| c.name == "Part").unwrap();
    assert_eq!(sub.display, TimeRange { from: 1000.0, to: 1400.0 });
    assert_eq!(sub.trim, TimeRange { from: 400.0, to: 1200.0 });
    let before = p.clone();
    assert!(!reduce(&mut p, EditorCommand::MakeSubclip {
        clipId: "a".into(), fromMs: -1.0, toMs: 600.0, name: "Invalid".into()
    }));
    assert_eq!(p, before);
}

#[test]
fn native_add_edit_all_splits_linked_group_only_once() {
    let mut p = seeded();
    let mut b = clip("b", 0.0, 2000.0);
    b.link_group_id = Some("g".into());
    p.clips.get_mut("a").unwrap().link_group_id = Some("g".into());
    assert!(reduce(&mut p, EditorCommand::AddClip { clip: b, trackId: Some("t1".into()) }));
    assert!(reduce(&mut p, EditorCommand::AddEditAll { timeMs: 1000.0 }));
    assert_eq!(p.clips.len(), 4);
    assert!(p.clips.values().all(|c| c.display.to <= 1000.0 || c.display.from >= 1000.0));
}

#[test]
fn native_extract_audio_links_shared_source() {
    let mut p = seeded();
    p.clips.get_mut("a").unwrap().asset_id = Some("asset".into());
    let mut audio = track("audio", 1);
    audio.track_type = TrackType::Audio;
    audio.group = TrackGroup::Audio;
    assert!(reduce(&mut p, EditorCommand::AddTrack { track: audio }));
    assert!(reduce(&mut p, EditorCommand::ExtractAudio { clipId: "a".into() }));
    let a = &p.clips["a"];
    let companion = p.clips.values().find(|c| c.clip_type == ClipType::Audio).unwrap();
    assert_eq!(companion.asset_id, a.asset_id);
    assert_eq!(companion.link_group_id, a.link_group_id);
    assert!(companion.link_group_id.is_some());
    assert_eq!(a.details["volume"], 0);
}

#[test]
fn native_linked_move_creates_paired_lane_and_moves_both_atomically() {
    let mut p = seeded();
    let mut target = track("v2", 1);
    target.track_type = TrackType::Video;
    target.group = TrackGroup::Video;
    assert!(reduce(&mut p, EditorCommand::AddTrack { track: target }));
    let mut audio = track("audio", 2);
    audio.track_type = TrackType::Audio;
    audio.group = TrackGroup::Audio;
    assert!(reduce(&mut p, EditorCommand::AddTrack { track: audio }));
    let mut partner = clip("b", 0.0, 2000.0);
    partner.clip_type = ClipType::Audio;
    partner.link_group_id = Some("g".into());
    p.clips.get_mut("a").unwrap().link_group_id = Some("g".into());
    assert!(reduce(&mut p, EditorCommand::AddClip { clip: partner, trackId: Some("audio".into()) }));
    assert!(reduce(&mut p, EditorCommand::MoveLinkedClips {
        clipId: "a".into(), newStart: 500.0, newTrackId: Some("v2".into())
    }));
    assert_eq!(p.clips["a"].track_id, "v2");
    assert_eq!(p.clips["b"].display.from, 500.0);
    let paired = p.tracks["v2"].paired_track_id.as_ref().unwrap();
    assert_eq!(&p.clips["b"].track_id, paired);
    assert_eq!(p.tracks[paired].group, TrackGroup::Audio);
}

#[test]
fn native_close_gaps_keeps_clip_durations_and_locked_lanes() {
    let mut p = seeded();
    assert!(reduce(&mut p, EditorCommand::AddClip {
        clip: clip("b", 3000.0, 4000.0), trackId: Some("t1".into())
    }));
    p.tracks.get_mut("t1").unwrap().locked = true;
    let before = p.clone();
    assert!(!reduce(&mut p, EditorCommand::CloseGaps));
    assert_eq!(p, before);
    p.tracks.get_mut("t1").unwrap().locked = false;
    assert!(reduce(&mut p, EditorCommand::CloseGaps));
    assert!((p.clips["b"].display.from - p.clips["a"].display.to).abs() < 1e-8);
    assert!((p.clips["b"].duration_ms() - 1000.0).abs() < 1e-8);
}

#[test]
fn native_attributes_apply_to_selected_clips_atomically() {
    let mut p = seeded();
    assert!(reduce(&mut p, EditorCommand::AddClip { clip: clip("b", 2000.0, 3000.0), trackId: Some("t1".into()) }));
    let cmd = || EditorCommand::ApplyClipAttributes {
        clipIds: vec!["a".into(), "b".into()],
        source: json!({"transform": {"x": 42, "opacity": 0.5}, "label": "Blue", "details": {"volume": 35}}),
        flags: json!({"transform": true, "opacity": true, "label": true, "volume": true}),
        remove: false,
    };
    p.tracks.get_mut("t1").unwrap().locked = true;
    let before = p.clone();
    assert!(!reduce(&mut p, cmd()));
    assert_eq!(p, before);
    p.tracks.get_mut("t1").unwrap().locked = false;
    assert!(reduce(&mut p, cmd()));
    for id in ["a", "b"] {
        assert_eq!(p.clips[id].transform.x, 42.0);
        assert_eq!(p.clips[id].transform.opacity, 0.5);
        assert_eq!(p.clips[id].label.as_deref(), Some("Blue"));
        assert_eq!(p.clips[id].details["volume"], 35.0);
    }
}

#[test]
fn native_fit_uses_project_canvas_and_source_dimensions() {
    let mut p = seeded();
    p.sequences.get_mut(&p.root_sequence_id).unwrap().canvas = CanvasSize { width: 1920, height: 1080 };
    p.clips.get_mut("a").unwrap().details = json!({"width": 1080, "height": 1920});
    assert!(reduce(&mut p, EditorCommand::FitClipToCanvas { clipId: "a".into(), mode: "fill".into() }));
    let t = &p.clips["a"].transform;
    assert!((t.scale_x - 1920.0 / 1080.0).abs() < 1e-8);
    assert!((t.y - (1080.0 - 1920.0 * 1920.0 / 1080.0) / 2.0).abs() < 1e-8);
    let before = p.clone();
    assert!(!reduce(&mut p, EditorCommand::FitClipToCanvas { clipId: "a".into(), mode: "invalid".into() }));
    assert_eq!(p, before);
}

#[test]
fn native_silence_cut_rejects_overlaps_and_ripples_the_selected_lane() {
    let mut p = seeded();
    let command = || EditorCommand::AutoCutSilence { clipId: "a".into(),
        regions: vec![TimeRange { from: 200.0, to: 400.0 }] };
    assert!(reduce(&mut p, EditorCommand::AddClip { clip: clip("b", 2000.0, 3000.0), trackId: Some("t1".into()) }));
    assert!(reduce(&mut p, command()));
    assert!((p.clips["b"].display.from - 1800.0).abs() < 1e-8);
    let mut overlap = seeded();
    assert!(reduce(&mut overlap, EditorCommand::AddClip { clip: clip("other", 300.0, 600.0), trackId: Some("t1".into()) }));
    let before = overlap.clone();
    assert!(!reduce(&mut overlap, command()));
    assert_eq!(overlap, before);
}

#[test]
fn native_keyframe_edit_and_paste_preserve_handles_and_assign_fresh_ids() {
    let mut p = seeded();
    assert!(reduce(&mut p, EditorCommand::EditKeyframe {
        clipId: "a".into(), property: "opacity".into(), keyframeId: None,
        timeMs: Some(100.0), patch: json!({"value": 0.5, "interpolation": "linear", "handleOut": [0.3, 0.2]}),
        defaultValue: Some(1.0),
    }));
    let source = p.keyframes_by_clip["a"]["opacity"].clone();
    let original = source["keyframes"][0]["id"].as_str().unwrap().to_owned();
    assert!(reduce(&mut p, EditorCommand::PasteKeyframeTrack {
        clipId: "a".into(), property: "positionX".into(), source, offsetMs: 500.0,
    }));
    let key = &p.keyframes_by_clip["a"]["positionX"]["keyframes"][0];
    assert_ne!(key["id"], original);
    assert_eq!(key["time"], 500.0);
    assert_eq!(key["outHandle"], json!([0.3, 0.2]));
}

#[test]
fn native_speed_ramp_validates_before_replacing_automation() {
    let mut p = seeded();
    p.clips.get_mut("a").unwrap().details["playbackRate"] = json!(2);
    let segment = |from_ms, to_ms, rate_percent| SpeedRampSegment { from_ms, to_ms, rate_percent };
    assert!(reduce(&mut p, EditorCommand::SetSpeedRamp {
        clipId: "a".into(), mode: "steps".into(),
        segments: vec![segment(200.0, 800.0, 50.0), segment(800.0, 1500.0, 200.0)],
    }));
    assert_eq!(p.clips["a"].details["playbackRate"], 1);
    let track = &p.keyframes_by_clip["a"]["timeRemap"]["keyframes"];
    assert_eq!(track[0]["time"], 0.0);
    assert_eq!(track[1]["value"], 50.0);
    let before = p.clone();
    assert!(!reduce(&mut p, EditorCommand::SetSpeedRamp {
        clipId: "a".into(), mode: "steps".into(), segments: vec![segment(0.0, 99999.0, 50.0)],
    }));
    assert_eq!(p, before);
}

#[test]
fn native_duck_audio_builds_volume_automation_for_overlapping_speech() {
    let mut p = seeded();
    assert!(reduce(&mut p, EditorCommand::AddTrack { track: track("voice", 1) }));
    assert!(reduce(&mut p, EditorCommand::AddClip { clip: clip("v", 500.0, 1000.0), trackId: Some("voice".into()) }));
    assert!(reduce(&mut p, EditorCommand::DuckAudio {
        musicTrackId: "t1".into(), voiceTrackId: "voice".into(), volumePercent: 25.0, padMs: 0.0, rampMs: 100.0,
    }));
    let keys = p.keyframes_by_clip["a"]["volume"]["keyframes"].as_array().unwrap();
    assert!(keys.iter().any(|k| k["time"] == 500.0 && k["value"] == 25.0));
    assert!(keys.iter().any(|k| k["time"] == 400.0 && k["value"] == 100.0));
}

#[test]
fn native_keyframe_moves_presets_and_paste_preserve_other_keys() {
    let mut p = seeded();
    for time in [100.0, 900.0] {
        assert!(reduce(&mut p, EditorCommand::EditKeyframe {
            clipId: "a".into(), property: "opacity".into(), keyframeId: None,
            timeMs: Some(time), patch: json!({"value": 0.5, "interpolation": "linear"}), defaultValue: Some(1.0),
        }));
    }
    let original = p.keyframes_by_clip["a"]["opacity"].clone();
    let id = original["keyframes"][0]["id"].as_str().unwrap().to_string();
    assert!(reduce(&mut p, EditorCommand::EditKeyframe {
        clipId: "a".into(), property: "opacity".into(), keyframeId: Some(id),
        timeMs: Some(200.0), patch: json!({"presetRef": {"id": "ease-in"}}), defaultValue: None,
    }));
    assert_eq!(p.keyframes_by_clip["a"]["opacity"]["keyframes"][0]["time"], 200.0);
    assert_eq!(p.keyframes_by_clip["a"]["opacity"]["keyframes"][0]["outgoingInterpolation"], "preset");
    assert!(reduce(&mut p, EditorCommand::PasteKeyframeTrack {
        clipId: "a".into(), property: "opacity".into(), source: original, offsetMs: 400.0,
    }));
    let keys = p.keyframes_by_clip["a"]["opacity"]["keyframes"].as_array().unwrap();
    assert_eq!(keys.len(), 4);
    assert_eq!(keys[0]["time"], 200.0);
    assert_eq!(keys[3]["time"], 1200.0);
}

#[test]
fn native_keyframe_add_preserves_other_handles_and_replaces_same_time() {
    let mut p = seeded();
    let add = |p: &mut Project, time, patch| reduce(p, EditorCommand::EditKeyframe {
        clipId: "a".into(), property: "opacity".into(), keyframeId: None,
        timeMs: Some(time), patch, defaultValue: Some(1.0),
    });
    assert!(add(&mut p, 0.0, json!({"value": 1, "outHandle": [0.3, 0.2]})));
    assert!(add(&mut p, 100.0, json!({"value": 0.5, "outHandle": [0.4, 0.1]})));
    let replaced = p.keyframes_by_clip["a"]["opacity"]["keyframes"][1]["id"].clone();
    assert!(add(&mut p, 100.0, json!({"value": 0.25})));
    let keys = &p.keyframes_by_clip["a"]["opacity"]["keyframes"];
    assert_eq!(keys.as_array().unwrap().len(), 2);
    assert_eq!(keys[0]["outHandle"], json!([0.3, 0.2]));
    assert_ne!(keys[1]["id"], replaced);
    assert!(keys[1].get("outHandle").is_none());
}
