use super::intervals::*;
use super::planner::*;
use super::scope::*;
use super::state::*;
use super::transitions::*;
use super::types::*;
use crate::commands::{ripple_delete, RippleScope};
use crate::history::History;
use crate::model::*;
use crate::reducer::reduce;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

fn track(id: &str, name: &str, order: i32, locked: bool) -> Track {
    let group = if name.starts_with('A') {
        TrackGroup::Audio
    } else if name.starts_with('S') {
        TrackGroup::Subtitle
    } else if name.starts_with('T') {
        TrackGroup::Text
    } else {
        TrackGroup::Video
    };
    let track_type = match group {
        TrackGroup::Audio => TrackType::Audio,
        TrackGroup::Subtitle => TrackType::Caption,
        TrackGroup::Text => TrackType::Text,
        TrackGroup::Video => TrackType::Video,
    };
    Track {
        id: id.into(),
        track_type,
        group,
        name: name.into(),
        order,
        locked,
        muted: false,
        hidden: false,
        clip_ids: Vec::new(),
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    }
}

fn test_clip(id: &str, track_id: &str, from: f64, to: f64, link_group_id: Option<&str>) -> Clip {
    Clip {
        id: id.into(),
        clip_type: ClipType::Video,
        track_id: track_id.into(),
        asset_id: None,
        name: id.into(),
        display: TimeRange { from, to },
        trim: TimeRange {
            from: 0.0,
            to: to - from,
        },
        transform: Default::default(),
        details: serde_json::json!({}),
        applied_effects: vec![],
        effect_ids: vec![],
        keyframe_ids: vec![],
        metadata: None,
        link_group_id: link_group_id.map(str::to_string),
        is_rotoscope_subject: false,
        rotoscope_source_track_id: None,
        rotoscope_matte_set_id: None,
        rotoscope_matte_version: None,
        rotoscope_matte_quality: None,
        label: None,
        is_merged: false,
        merged_clip_data: None,
        source_fps: None,
        source_duration: Some(60.0),
        insertion_in: None,
        insertion_out: None,
    }
}

fn project_with(tracks: Vec<Track>, clips: Vec<Clip>) -> Project {
    let mut project = create_empty_project("ripple");
    let sequence_id = project.root_sequence_id.clone();
    project.tracks.clear();
    project.clips.clear();
    project.timeline_markers.clear();
    project.keyframes_by_clip.clear();
    project.ui.selection.clear();
    project.ui.playhead_time = 0.0;
    project.ui.active_tool = ActiveTool::RippleEdit;
    project.ui.crop_size = CropSize::default();
    project.ui.workspace = "edit".into();
    if let Some(seq) = project.sequences.get_mut(&sequence_id) {
        seq.track_ids = tracks.iter().map(|t| t.id.clone()).collect();
        seq.fps = 30.0;
        seq.duration = 120_000.0;
    }
    for t in tracks {
        project.tracks.insert(t.id.clone(), t);
    }
    for c in clips {
        let tid = c.track_id.clone();
        if let Some(t) = project.tracks.get_mut(&tid) {
            t.clip_ids.push(c.id.clone());
        }
        project.clips.insert(c.id.clone(), c);
    }
    project
}

fn assert_near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 0.001, "{actual} ≈ {expected}");
}

fn sorted_track_clips(project: &Project, track_id: &str) -> Vec<Clip> {
    clips_for_track(project, track_id)
        .into_iter()
        .cloned()
        .collect()
}

#[test]
fn intervals_match_ts_normalization_and_retained_segments() {
    let merged = normalize_intervals(
        &[
            TimeRange {
                from: 20.0,
                to: 30.0,
            },
            TimeRange {
                from: 5.0,
                to: 10.0,
            },
            TimeRange {
                from: 8.0,
                to: 15.0,
            },
        ],
        0.0,
    );
    assert_eq!(
        merged,
        vec![
            TimeRange {
                from: 5.0,
                to: 15.0
            },
            TimeRange {
                from: 20.0,
                to: 30.0
            }
        ]
    );
    assert_eq!(
        normalize_intervals(
            &[
                TimeRange {
                    from: 5.0,
                    to: 10.0
                },
                TimeRange {
                    from: 10.0,
                    to: 20.0
                }
            ],
            0.0
        ),
        vec![TimeRange {
            from: 5.0,
            to: 20.0
        }]
    );
    assert_eq!(
        get_retained_segments(
            0.0,
            10.0,
            &[TimeRange {
                from: 10.0,
                to: 20.0
            }]
        ),
        vec![TimeRange {
            from: 0.0,
            to: 10.0
        }]
    );
    let intervals = normalize_intervals(
        &[
            TimeRange {
                from: 5.0,
                to: 10.0,
            },
            TimeRange {
                from: 20.0,
                to: 30.0,
            },
        ],
        0.0,
    );
    assert_eq!(displacement_at(4.0, &intervals), 0.0);
    assert_eq!(displacement_at(12.0, &intervals), 5.0);
    assert_eq!(displacement_at(25.0, &intervals), 5.0);
    assert_eq!(displacement_at(40.0, &intervals), 15.0);
}

#[test]
fn normal_ripple_deletes_clip_and_shifts_later_clips() {
    let mut project = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![
            test_clip("a", "t1", 0.0, 10_000.0, None),
            test_clip("b", "t1", 10_000.0, 20_000.0, None),
            test_clip("c", "t1", 20_000.0, 30_000.0, None),
        ],
    );
    assert!(reduce(
        &mut project,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    assert!(!project.clips.contains_key("b"));
    assert_eq!(project.clips["a"].display.from, 0.0);
    assert_eq!(
        project.clips["c"].display,
        TimeRange {
            from: 10_000.0,
            to: 20_000.0
        }
    );
}

#[test]
fn partial_overlaps_trim_or_move_with_playback_rate_compensation() {
    let mut project = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![
            test_clip("right", "t1", 5_000.0, 15_000.0, None),
            test_clip("left", "t1", 15_000.0, 25_000.0, None),
            test_clip("spans", "t1", 0.0, 30_000.0, None),
        ],
    );
    assert!(reduce(
        &mut project,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    assert_eq!(
        project.clips["right"].display,
        TimeRange {
            from: 5_000.0,
            to: 10_000.0
        }
    );
    assert_eq!(project.clips["right"].trim.to, 5_000.0);
    assert_eq!(
        project.clips["left"].display,
        TimeRange {
            from: 10_000.0,
            to: 15_000.0
        }
    );
    assert_eq!(project.clips["left"].trim.from, 5_000.0);
    let spans = sorted_track_clips(&project, "t1")
        .into_iter()
        .filter(|c| c.name.starts_with("spans"))
        .collect::<Vec<_>>();
    assert_eq!(spans.len(), 2);
}

#[test]
fn edge_gaps_and_overlap_context_menu_bug_are_handled() {
    let mut gap = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![
            test_clip("a", "t1", 0.0, 5_000.0, None),
            test_clip("b", "t1", 20_000.0, 30_000.0, None),
        ],
    );
    assert!(reduce(
        &mut gap,
        ripple_delete(
            vec![TimeRange {
                from: 5_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    assert_eq!(
        gap.clips["b"].display,
        TimeRange {
            from: 5_000.0,
            to: 15_000.0
        }
    );

    let mut overlap = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![
            test_clip("del", "t1", 10_000.0, 20_000.0, None),
            test_clip("overlap", "t1", 15_000.0, 25_000.0, None),
        ],
    );
    assert!(reduce(
        &mut overlap,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    assert!(!overlap.clips.contains_key("del"));
    assert_eq!(
        overlap.clips["overlap"].display,
        TimeRange {
            from: 10_000.0,
            to: 15_000.0
        }
    );
}

#[test]
fn multi_track_selected_and_locked_scopes_match_ts() {
    let mut all = project_with(
        vec![
            track("v1", "V1", 0, false),
            track("a1", "A1", 1, false),
            track("s1", "S1", 2, false),
        ],
        vec![
            test_clip("vc", "v1", 10_000.0, 20_000.0, None),
            {
                let mut c = test_clip("ac", "a1", 10_000.0, 20_000.0, None);
                c.clip_type = ClipType::Audio;
                c
            },
            {
                let mut c = test_clip("cc", "s1", 10_000.0, 20_000.0, None);
                c.clip_type = ClipType::Caption;
                c
            },
            test_clip("later", "v1", 20_000.0, 30_000.0, None),
        ],
    );
    assert!(reduce(
        &mut all,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    assert!(all
        .clips
        .values()
        .all(|c| !["vc", "ac", "cc"].contains(&c.id.as_str())));
    assert_eq!(all.clips["later"].display.from, 10_000.0);

    let mut selected = project_with(
        vec![track("v1", "V1", 0, false), track("a1", "A1", 1, false)],
        vec![
            test_clip("vc", "v1", 10_000.0, 20_000.0, None),
            test_clip("ac", "a1", 5_000.0, 25_000.0, None),
        ],
    );
    assert!(reduce(
        &mut selected,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::SelectedTracks {
                trackIds: vec!["v1".into()]
            },
            false,
        )
    ));
    assert!(!selected.clips.contains_key("vc"));
    assert_eq!(selected.clips["ac"].display.from, 5_000.0);

    let mut locked = project_with(
        vec![track("v1", "V1", 0, false), track("a1", "A1", 1, true)],
        vec![
            test_clip("vc", "v1", 10_000.0, 20_000.0, None),
            test_clip("ac", "a1", 10_000.0, 20_000.0, None),
            test_clip("laterV", "v1", 20_000.0, 30_000.0, None),
            test_clip("laterA", "a1", 20_000.0, 30_000.0, None),
        ],
    );
    assert!(reduce(
        &mut locked,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    assert!(!locked.clips.contains_key("vc"));
    assert!(locked.clips.contains_key("ac"));
    assert_eq!(locked.clips["laterV"].display.from, 10_000.0);
    assert_eq!(locked.clips["laterA"].display.from, 20_000.0);
}

#[test]
fn linked_audio_video_pairs_split_relink_and_follow_locked_scope_rules() {
    let mut paired = project_with(
        vec![track("v1", "V1", 0, false), track("a1", "A1", 1, false)],
        vec![
            test_clip("v", "v1", 0.0, 30_000.0, Some("link1")),
            test_clip("a", "a1", 0.0, 30_000.0, Some("link1")),
        ],
    );
    assert!(reduce(
        &mut paired,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    let v = sorted_track_clips(&paired, "v1");
    let a = sorted_track_clips(&paired, "a1");
    assert_eq!(v.len(), 2);
    assert_eq!(a.len(), 2);
    assert_eq!(v[0].display.to, 10_000.0);
    assert_eq!(v[1].display.from, 10_000.0);
    assert_eq!(a[0].display.to, 10_000.0);
    assert_eq!(a[1].display.from, 10_000.0);
    assert_eq!(v[0].link_group_id, a[0].link_group_id);
    assert_eq!(v[1].link_group_id, a[1].link_group_id);
    assert_ne!(v[0].link_group_id, v[1].link_group_id);

    let mut implicit = project_with(
        vec![track("v1", "V1", 0, false), track("a1", "A1", 1, false)],
        vec![
            test_clip("v", "v1", 10_000.0, 20_000.0, Some("g2")),
            test_clip("a", "a1", 10_000.0, 20_000.0, Some("g2")),
        ],
    );
    assert!(reduce(
        &mut implicit,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::SelectedTracks {
                trackIds: vec!["v1".into()]
            },
            true,
        )
    ));
    assert!(!implicit.clips.contains_key("v"));
    assert!(!implicit.clips.contains_key("a"));

    let mut locked_partner = project_with(
        vec![track("v1", "V1", 0, false), track("a1", "A1", 1, true)],
        vec![
            test_clip("v", "v1", 10_000.0, 20_000.0, Some("g3")),
            test_clip("a", "a1", 10_000.0, 20_000.0, Some("g3")),
        ],
    );
    assert!(reduce(
        &mut locked_partner,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::SelectedTracks {
                trackIds: vec!["v1".into()]
            },
            true,
        )
    ));
    assert!(!locked_partner.clips.contains_key("v"));
    assert!(locked_partner.clips.contains_key("a"));
}

#[test]
fn playhead_selection_markers_and_transitions_follow_plan() {
    let mut project = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![
            test_clip("a", "t1", 0.0, 10_000.0, None),
            test_clip("b", "t1", 20_000.0, 30_000.0, None),
            test_clip("spans", "t1", 0.0, 30_000.0, None),
        ],
    );
    project.ui.playhead_time = 25_000.0;
    project.ui.selection = vec!["a".into(), "spans".into()];
    project.timeline_markers.push(crate::model::TimelineMarker {
        id: "m1".into(),
        time_ms: 25_000.0,
        end_time_ms: Some(27_000.0),
        label: "M".into(),
        color: MarkerColor::Color1,
        marker_type: "marker".into(),
        clip_id: None,
        notes: None,
    });
    assert!(reduce(
        &mut project,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    assert_eq!(project.ui.playhead_time, 15_000.0);
    assert_eq!(project.timeline_markers[0].time_ms, 15_000.0);
    assert_eq!(project.timeline_markers[0].end_time_ms, Some(17_000.0));
    assert!(project.ui.selection.contains(&"a".into()));
    assert_eq!(project.ui.selection.len(), 3);

    let mut inside = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![test_clip("a", "t1", 0.0, 30_000.0, None)],
    );
    inside.ui.playhead_time = 15_000.0;
    assert!(reduce(
        &mut inside,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    assert_eq!(inside.ui.playhead_time, 10_000.0);
}

#[test]
fn transition_touching_deleted_region_is_removed() {
    let mut project = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![
            test_clip("a", "t1", 0.0, 10_000.0, None),
            test_clip("b", "t1", 10_000.0, 20_000.0, None),
            test_clip("c", "t1", 20_000.0, 30_000.0, None),
        ],
    );
    project.transitions.insert(
        "tr".into(),
        Transition {
            id: "tr".into(),
            kind: "fade".into(),
            outgoing_clip_id: "a".into(),
            incoming_clip_id: Some("b".into()),
            placement: TransitionPlacement::Between,
            duration_ms: 2_000.0,
            alignment: TransitionAlignment::Center,
            easing: TransitionEasing::Linear,
            params: Default::default(),
            reverse: false,
            handles: TransitionHandles::default(),
        },
    );
    assert!(reduce(
        &mut project,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    assert!(project.clips.contains_key("a"));
    assert!(!project.clips.contains_key("b"));
    assert!(!project.transitions.contains_key("tr"));
}

#[test]
fn ripple_delete_is_undoable_and_redo_restores_result() {
    let mut project = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![
            test_clip("a", "t1", 10_000.0, 20_000.0, None),
            test_clip("b", "t1", 20_000.0, 30_000.0, None),
        ],
    );
    let before: BTreeSet<String> = project.clips.keys().cloned().collect();
    let cmd = ripple_delete(
        vec![TimeRange {
            from: 10_000.0,
            to: 20_000.0,
        }],
        RippleScope::AllUnlocked,
        true,
    );
    let mut history = History::new();
    history.push_cmd(&cmd, &project);
    assert!(reduce(&mut project, cmd));
    assert!(!project.clips.contains_key("a"));
    assert!(history.undo(&mut project));
    assert_eq!(
        project.clips.keys().cloned().collect::<BTreeSet<_>>(),
        before
    );
    assert!(history.redo(&mut project));
    assert!(!project.clips.contains_key("a"));
}

#[test]
fn playback_rate_is_used_when_partitioning_ripple_trim() {
    let mut clip = test_clip("a", "t1", 0.0, 5_000.0, None);
    clip.trim = TimeRange {
        from: 0.0,
        to: 10_000.0,
    };
    clip.details = serde_json::json!({ "playbackRate": 2 });
    let mut project = project_with(vec![track("t1", "V1", 0, false)], vec![clip]);
    assert!(reduce(
        &mut project,
        ripple_delete(
            vec![TimeRange {
                from: 2_000.0,
                to: 4_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    let clips = sorted_track_clips(&project, "t1");
    assert_eq!(clips.len(), 2);
    assert_near(clips[0].display.from, 0.0);
    assert_near(clips[0].display.to, 2_000.0);
    assert_near(clips[1].display.from, 2_000.0);
    assert_near(clips[1].display.to, 3_000.0);
    assert!((clips[0].trim.to - 4_000.0).abs() < 0.001);
    assert!((clips[1].trim.from - 8_000.0).abs() < 0.001);
    assert_eq!(clips[1].trim.to, 10_000.0);
}

#[test]
fn command_wire_shape_matches_ts_payload() {
    let value = serde_json::to_value(ripple_delete(
        vec![TimeRange {
            from: 5.0,
            to: 10.0,
        }],
        RippleScope::SelectedTracks {
            trackIds: vec!["v1".into()],
        },
        false,
    ))
    .unwrap();
    assert_eq!(value["type"], "RIPPLE_DELETE");
    assert_eq!(value["payload"]["regions"][0]["from"], 5.0);
    assert_eq!(value["payload"]["scope"]["mode"], "selected-tracks");
    assert_eq!(value["payload"]["scope"]["trackIds"][0], "v1");
    assert_eq!(value["payload"]["preserveLinkedSync"], false);
}

#[test]
fn confirmation_policy_matches_ts_thresholds() {
    let project = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![test_clip("a", "t1", 0.0, 30_000.0, None)],
    );
    let plan = plan_ripple_delete(
        &project,
        &RippleOperation {
            regions: vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0,
            }],
            scope: RippleScope::AllUnlocked,
            preserve_linked_sync: true,
        },
    );
    assert!(plan.valid);
    assert!(should_confirm_ripple_delete(
        &plan,
        &DEFAULT_RIPPLE_IMPACT_POLICY
    ));

    let project = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![test_clip("a", "t1", 0.0, 5_000.0, None)],
    );
    let plan = plan_ripple_delete(
        &project,
        &RippleOperation {
            regions: vec![TimeRange {
                from: 1_000.0,
                to: 2_000.0,
            }],
            scope: RippleScope::AllUnlocked,
            preserve_linked_sync: true,
        },
    );
    assert!(plan.valid);
    assert!(!should_confirm_ripple_delete(
        &plan,
        &DEFAULT_RIPPLE_IMPACT_POLICY
    ));
}

#[test]
fn keyframe_segments_follow_ripple_partitions() {
    let mut project = project_with(
        vec![track("t1", "V1", 0, false)],
        vec![test_clip("a", "t1", 0.0, 30_000.0, None)],
    );
    project.keyframes_by_clip.insert(
        "a".into(),
        serde_json::json!({
            "opacity": {
                "property": "opacity",
                "defaultValue": 1,
                "keyframes": [
                    {"id":"k0","time":0,"value":0,"interpolation":"linear"},
                    {"id":"k1","time":15000,"value":0.5,"interpolation":"linear"},
                    {"id":"k2","time":25000,"value":1,"interpolation":"linear"}
                ]
            }
        }),
    );
    assert!(reduce(
        &mut project,
        ripple_delete(
            vec![TimeRange {
                from: 10_000.0,
                to: 20_000.0
            }],
            RippleScope::AllUnlocked,
            true,
        )
    ));
    let clips = sorted_track_clips(&project, "t1");
    let first = clips.iter().find(|c| c.display.from == 0.0).unwrap();
    let second = clips.iter().find(|c| c.display.from == 10_000.0).unwrap();
    assert_eq!(
        project.keyframes_by_clip[&first.id]["opacity"]["keyframes"][0]["time"],
        0.0
    );
    assert_eq!(
        project.keyframes_by_clip[&second.id]["opacity"]["keyframes"][0]["time"],
        5_000.0
    );
}
