#![allow(non_snake_case)]

use super::super::*;
use super::helpers::*;
use crate::commands::*;
use crate::model::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[test]
fn analysis_and_clip_transform_effects_cannot_be_inserted_in_a_chain() {
    let mut project = create_empty_project("audio chain");
    project.clips.insert("a".into(), clip("a", 0.0, 1000.0));
    for kind in ["loudness-meter", "spectrum-analyzer", "time-stretch"] {
        assert!(!reduce(&mut project, EditorCommand::ApplyEffect {
            clipId: "a".into(),
            effect: AppliedEffect {
                id: kind.into(), kind: kind.into(), params: json!({}), enabled: true,
            },
        }));
    }
    assert!(project.clips["a"].applied_effects.is_empty());
    assert!(reduce(&mut project, EditorCommand::ApplyEffect {
        clipId: "a".into(),
        effect: AppliedEffect {
            id: "compressor".into(), kind: "compressor".into(), params: json!({}), enabled: true,
        },
    }));
}

#[test]
fn effect_moves_preserve_current_instance_data_and_reject_missing_targets() {
    let mut project = create_empty_project("effects");
    project.clips.insert("a".into(), clip("a", 0.0, 1000.0));
    for id in ["one", "two", "three"] {
        assert!(reduce(&mut project, EditorCommand::ApplyEffect {
            clipId: "a".into(),
            effect: AppliedEffect {
                id: id.into(), kind: "brightness".into(),
                params: json!({"brightness": 120}), enabled: true,
            },
        }));
    }
    assert!(reduce(&mut project, EditorCommand::UpdateEffect {
        clipId: "a".into(), effectId: "two".into(), params: json!({"brightness": 150}),
    }));
    assert!(!reduce(&mut project, EditorCommand::MoveEffect {
        clipId: "a".into(), effectId: "two".into(), beforeEffectId: Some("missing".into()),
    }));
    assert!(reduce(&mut project, EditorCommand::MoveEffect {
        clipId: "a".into(), effectId: "two".into(), beforeEffectId: Some("one".into()),
    }));
    let effects = &project.clips["a"].applied_effects;
    assert_eq!(effects.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["two", "one", "three"]);
    assert_eq!(effects[0].params["brightness"], 150);
    assert!(reduce(&mut project, EditorCommand::MoveEffect {
        clipId: "a".into(), effectId: "two".into(), beforeEffectId: None,
    }));
    assert_eq!(project.clips["a"].applied_effects[2].id, "two");
}

#[test]
fn invalid_effect_parameter_patch_leaves_instance_unchanged() {
    let mut project = create_empty_project("effects");
    project.clips.insert("a".into(), clip("a", 0.0, 1000.0));
    assert!(reduce(&mut project, EditorCommand::ApplyEffect {
        clipId: "a".into(),
        effect: AppliedEffect {
            id: "e".into(), kind: "brightness".into(),
            params: json!({"brightness": 100, "custom": {"keep": true}}), enabled: true,
        },
    }));
    for value in [json!({"brightness": "bad"}), json!({"brightness": 201}), json!(null)] {
        assert!(!reduce(&mut project, EditorCommand::UpdateEffect {
            clipId: "a".into(), effectId: "e".into(), params: value,
        }));
        assert_eq!(project.clips["a"].applied_effects[0].params["brightness"], 100);
    }
    assert!(reduce(&mut project, EditorCommand::UpdateEffect {
        clipId: "a".into(), effectId: "e".into(), params: json!({"brightness": 180}),
    }));
    assert_eq!(project.clips["a"].applied_effects[0].params["custom"]["keep"], true);
}

#[test]
fn selection_and_playhead_are_not_undoable() {
    assert!(!is_undoable(&EditorCommand::SetSelection {
        clipIds: vec![]
    }));
    assert!(!is_undoable(&EditorCommand::SetPlayhead { timeMs: 0.0 }));
    assert!(is_undoable(&EditorCommand::DeleteClip {
        clipIds: vec!["x".into()]
    }));
}

#[test]
fn source_review_commands_are_not_undoable() {
    // Phase 2 (plan §2.10): review checkpoints/markers are persisted
    // review metadata, never timeline edits.
    assert!(!is_undoable(&EditorCommand::UpdateMediaAssetSourceReview {
        assetId: "a".into(),
        sourceReview: None,
    }));
    assert!(!is_undoable(&EditorCommand::AddSourceMarker {
        marker: SourceMarker {
            id: "m".into(),
            asset_id: "a".into(),
            position_ms: 0.0,
            end_ms: None,
            name: None,
            comment: None,
            color: MarkerColor::Color1,
            created_at_ms: 0,
        },
    }));
    assert!(!is_undoable(&EditorCommand::UpdateSourceMarker {
        id: "m".into(),
        updates: json!({}),
    }));
    assert!(!is_undoable(&EditorCommand::RemoveSourceMarker {
        id: "m".into(),
    }));
}

#[test]
fn command_state_updates_match_ts_fields_and_defaults() {
    let mut p = create_empty_project("t");
    assert!(reduce(
        &mut p,
        EditorCommand::SetPlaybackRate { rate: 12.0 }
    ));
    assert_eq!(p.ui.playback_rate, 4.0);
    assert!(reduce(
        &mut p,
        EditorCommand::SetScroll {
            scrollX: Some(50.0),
            scrollY: Some(20.0)
        }
    ));
    assert_eq!(p.ui.scroll_x, 50.0);
    assert_eq!(p.ui.scroll_y, 20.0);
    assert!(reduce(&mut p, EditorCommand::ClearMarks));
    assert!(p.ui.mark_in.is_none());
    assert!(p.ui.mark_out.is_none());
    assert!(reduce(
        &mut p,
        EditorCommand::SetViewTimeline { visible: false }
    ));
    assert!(!p.view_timeline);
}

#[test]
fn upload_folder_media_and_font_state_preserve_order_and_relink_rules() {
    let mut p = create_empty_project("t");
    let upload = |id: &str| UploadedFile {
        id: id.into(),
        file_name: format!("{id}.mp4"),
        file_path: format!("C:/{id}.mp4"),
        file_size: 1,
        content_type: "video/mp4".into(),
        upload_type: crate::model::UploadType::Video,
        object_url: format!("file:///{id}.mp4"),
        status: "ready".into(),
        progress: 100.0,
        created_at: 0,
        duration: None,
        width: None,
        height: None,
        fps: None,
        color: None,
        folder_id: Some("old".into()),
        probe: None,
        persist_status: None,
        asset_ref: None,
        decode_strategy: None,
        native_path: None,
        source_url: None,
    };
    let folder = |id: &str, name: &str| crate::model::ProjectFolder {
        id: id.into(),
        name: name.into(),
        created_at: 0,
    };

    assert!(reduce(
        &mut p,
        EditorCommand::AddUpload {
            upload: upload("new")
        }
    ));
    assert_eq!(p.uploads[0].id, "new");
    assert!(reduce(
        &mut p,
        EditorCommand::AddUpload {
            upload: upload("older")
        }
    ));
    assert_eq!(p.uploads[0].id, "older");

    assert!(reduce(
        &mut p,
        EditorCommand::AddFolder {
            folder: folder("f1", "Media")
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::RenameFolder {
            id: "f1".into(),
            name: "Renamed".into()
        }
    ));
    assert_eq!(p.folders[0].name, "Renamed");

    assert!(reduce(
        &mut p,
        EditorCommand::MoveFileToFolder {
            fileId: "older".into(),
            folderId: Some("f1".into())
        }
    ));
    assert_eq!(
        p.uploads
            .iter()
            .find(|u| u.id == "older")
            .unwrap()
            .folder_id
            .as_deref(),
        Some("f1")
    );
    assert!(reduce(
        &mut p,
        EditorCommand::RemoveFolder { id: "f1".into() }
    ));
    assert_eq!(
        p.uploads
            .iter()
            .find(|u| u.id == "older")
            .unwrap()
            .folder_id,
        None
    );

    let marker = crate::model::TimelineMarker {
        id: "m1".into(),
        time_ms: 500.0,
        end_time_ms: Some(700.0),
        label: "Start".into(),
        color: crate::model::MarkerColor::Color1,
        marker_type: "marker".into(),
        clip_id: None,
        notes: None,
    };
    assert!(reduce(&mut p, EditorCommand::AddMarker { marker }));
    assert!(reduce(
        &mut p,
        EditorCommand::MoveMarker {
            id: "m1".into(),
            timeMs: 900.0
        }
    ));
    assert_eq!(p.timeline_markers[0].time_ms, 900.0);
    assert!(reduce(
        &mut p,
        EditorCommand::UpdateMarker {
            id: "m1".into(),
            updates: serde_json::json!({"label":"Cue"}),
        }
    ));
    assert_eq!(p.timeline_markers[0].label, "Cue");
    assert!(reduce(
        &mut p,
        EditorCommand::RemoveMarker { id: "m1".into() }
    ));
    assert!(p.timeline_markers.is_empty());

    assert!(reduce(
        &mut p,
        EditorCommand::SetFonts {
            fonts: vec![crate::model::FontData {
                name: "Inter".into(),
                post_script_name: "Inter-Regular".into(),
                url: None,
                category: None,
                preview: None,
            }]
        }
    ));
    assert_eq!(p.fonts[0].name, "Inter");
}

#[test]
fn optional_export_and_crop_state_fields_follow_ts_undefined_semantics() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::SetCropTarget {
            target: Some("clip".into()),
        },
    );
    reduce(
        &mut p,
        EditorCommand::SetCropState {
            fileLoading: Some(false),
            step: Some(2),
            scale: Some(1.5),
            size: None,
        },
    );
    reduce(
        &mut p,
        EditorCommand::SetExportState {
            projectId: Some("p1".into()),
            exporting: Some(true),
            exportType: Some("mp4".into()),
            exportProgress: Some(0.5),
            exportOutput: Some(serde_json::json!({"url":"out.mp4","type":"mp4"})),
            displayProgressModal: Some(true),
            exportStage: Some("encoding".into()),
            exportDetail: Some("frame".into()),
            exportElapsedMs: Some(1000.0),
            exportEstimatedMs: Some(2000.0),
            exportTotalFrames: Some(30.0),
            exportCurrentFrame: Some(10.0),
        },
    );

    reduce(
        &mut p,
        EditorCommand::SetExportState {
            projectId: None,
            exporting: Some(false),
            exportType: None,
            exportProgress: None,
            exportOutput: Some(Value::Null),
            displayProgressModal: None,
            exportStage: None,
            exportDetail: None,
            exportElapsedMs: None,
            exportEstimatedMs: None,
            exportTotalFrames: None,
            exportCurrentFrame: None,
        },
    );
    assert_eq!(p.ui.project_id, "p1");
    assert_eq!(p.ui.export_type, "mp4");
    assert!(!p.ui.exporting);
    assert!(p.ui.export_output.is_none());
    assert_eq!(p.ui.crop_step, 2);
    assert_eq!(p.ui.crop_scale, 1.5);

    reduce(&mut p, EditorCommand::ClearCrop);
    assert!(p.ui.crop_target.is_none());
    assert_eq!(p.ui.crop_area, [0.0, 0.0, 0.0, 0.0]);
}

#[test]
fn update_effect_params_deep_merge_like_ts() {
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
    reduce(
        &mut p,
        EditorCommand::ApplyEffect {
            clipId: "a".into(),
            effect: crate::model::AppliedEffect {
                id: "e1".into(),
                kind: "brightness".into(),
                params: serde_json::json!({"nested":{"x":1,"y":2}}),
                enabled: true,
            },
        },
    );
    assert!(reduce(
        &mut p,
        EditorCommand::UpdateEffect {
            clipId: "a".into(),
            effectId: "e1".into(),
            params: serde_json::json!({"nested":{"y":20,"z":30},"keep":true}),
        }
    ));
    let effect = &p.clips["a"].applied_effects[0];
    assert_eq!(effect.params["nested"]["x"], 1);
    assert_eq!(effect.params["nested"]["y"], 20);
    assert_eq!(effect.params["nested"]["z"], 30);
    assert_eq!(effect.params["keep"], true);
}

#[test]
fn project_state_exactness_matches_ts_guards_and_clamps() {
    let mut missing_seq = create_empty_project("t");
    missing_seq.sequences.clear();
    assert!(!reduce(
        &mut missing_seq,
        EditorCommand::AddTrack {
            track: track("t1", 0)
        }
    ));
    assert!(!reduce(
        &mut missing_seq,
        EditorCommand::SetCanvas {
            width: 640,
            height: 480
        }
    ));

    let mut p = create_empty_project("t");
    assert!(!reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("orphan", 0.0, 500.0),
            trackId: Some("missing".into())
        }
    ));
    assert!(!p.clips.contains_key("orphan"));

    assert!(reduce(&mut p, EditorCommand::SetZoom { zoom: 0.0 }));
    assert_eq!(p.ui.zoom, 0.00005);
    assert!(reduce(&mut p, EditorCommand::SetZoom { zoom: 100.0 }));
    assert_eq!(p.ui.zoom, 100.0);
    assert!(reduce(
        &mut p,
        EditorCommand::SetScroll {
            scrollX: Some(-12.0),
            scrollY: Some(-8.0)
        }
    ));
    assert_eq!((p.ui.scroll_x, p.ui.scroll_y), (-12.0, -8.0));
    assert!(reduce(
        &mut p,
        EditorCommand::SetMarkIn { timeMs: Some(-5.0) }
    ));
    assert_eq!(p.ui.mark_in, Some(0.0));
    assert!(reduce(&mut p, EditorCommand::SetMarkOut { timeMs: None }));
    assert!(p.ui.mark_out.is_none());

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
        EditorCommand::SetClipLabel {
            clipId: "a".into(),
            label: Some("".into())
        }
    ));
    assert!(p.clips["a"].label.is_none());
    assert!(reduce(
        &mut p,
        EditorCommand::SetClipLabel {
            clipId: "a".into(),
            label: Some("red".into())
        }
    ));
    assert_eq!(p.clips["a"].label.as_deref(), Some("red"));

    assert!(reduce(
        &mut p,
        EditorCommand::SetLayout(serde_json::json!({"activeMenuItem": "media"}))
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SetLayout(serde_json::json!({"activeMenuItem": null, "drawerOpen": true}))
    ));
    assert_eq!(p.ui.active_menu_item.as_deref(), Some("media"));
    assert!(p.ui.drawer_open);

    assert!(reduce(
        &mut p,
        EditorCommand::SetGlobalGrading {
            enabled: Some(true),
            params: Some(serde_json::json!({"kept": 1})),
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SetGlobalGrading {
            enabled: None,
            params: Some(Value::Null)
        }
    ));
    assert!(p.global_grading.enabled);
    assert_eq!(p.global_grading.params["kept"], 1);

    // Phase 4 D11: factory no longer clamps to 120; the unified bound
    // (<=1000, enforced in the reducer) accepts 500 verbatim.
    let EditorCommand::SetFps { fps } = crate::commands::set_fps(500.0) else {
        panic!("wrong factory")
    };
    assert_eq!(fps, 500.0);
    assert!(reduce(&mut p, EditorCommand::SetFps { fps }));
    assert_eq!(p.sequences[&p.root_sequence_id].fps, 500.0);
}

#[test]
fn command_factories_emit_ts_payload_shapes() {
    let EditorCommand::SetPlayhead { timeMs } = crate::commands::set_playhead(-5.0) else {
        panic!("wrong factory")
    };
    assert_eq!(timeMs, 0.0);
    let EditorCommand::ApplyEffect { effect, .. } =
        crate::commands::apply_effect("a", "blur", serde_json::json!({}), None)
    else {
        panic!("wrong factory")
    };
    assert_eq!((effect.kind.as_str(), effect.enabled), ("blur", true));
    assert!(!effect.id.is_empty());
    let v = serde_json::to_value(crate::commands::apply_transition(
        "a",
        Some("b".into()),
        "crossfade",
        250.0,
        HashMap::new(),
        Some(crate::model::TransitionAlignment::Start),
        None,
        Some(true),
        None,
    ))
    .unwrap();
    assert_eq!(v["type"], "APPLY_TRANSITION");
    assert_eq!(v["payload"]["outgoingClipId"], "a");
    assert_eq!(v["payload"]["alignment"], "start");
    assert_eq!(v["payload"]["reverse"], true);
    let v = serde_json::to_value(crate::commands::set_active_menu_item(None)).unwrap();
    assert_eq!(v["type"], "SET_LAYOUT");
    assert!(v["payload"]["activeMenuItem"].is_null());
}

#[test]
fn simple_state_commands_have_observable_parity_evidence() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    let mut a = clip("a", 0.0, 1000.0);
    a.link_group_id = Some("g".into());
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: a,
            trackId: Some("t1".into()),
        },
    );

    assert!(reduce(
        &mut p,
        EditorCommand::SetSelection {
            clipIds: vec!["a".into()]
        }
    ));
    assert_eq!(p.ui.selection, vec!["a"]);
    assert!(reduce(&mut p, EditorCommand::SetPlaying { playing: true }));
    assert!(p.ui.is_playing);
    assert!(reduce(
        &mut p,
        EditorCommand::SetTool {
            tool: crate::model::ActiveTool::Razor
        }
    ));
    assert_eq!(p.ui.active_tool, crate::model::ActiveTool::Razor);
    assert!(reduce(
        &mut p,
        EditorCommand::SetBackground {
            background: crate::model::Background {
                bg_type: "color".into(),
                value: "#112233".into(),
            },
        }
    ));
    assert_eq!(p.background.value, "#112233");
    assert!(reduce(&mut p, EditorCommand::SetUploadModal { show: true }));
    assert!(p.show_upload_modal);
    assert!(reduce(
        &mut p,
        EditorCommand::SetFolderState {
            valueFolder: Some("media".into()),
            folderVideos: Some(vec![serde_json::json!({"id": "v1"})]),
        }
    ));
    assert_eq!(p.ui.value_folder, "media");
    assert_eq!(p.ui.folder_videos.len(), 1);

    assert!(reduce(
        &mut p,
        EditorCommand::SetAudioGraphPanelOpen { open: true }
    ));
    assert!(p.ui.audio_graph_panel_open);
    assert!(reduce(
        &mut p,
        EditorCommand::SetAudioGraphPanelPosition { x: 3.0, y: 4.0 }
    ));
    assert_eq!(
        p.ui.audio_graph_panel_position,
        Some(crate::model::Position { x: 3.0, y: 4.0 })
    );
    assert!(reduce(
        &mut p,
        EditorCommand::SetRotoscopePanelOpen { open: true }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SetRotoscopePanelPosition { x: 1.0, y: 2.0 }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SetTextBehindRotoscope { enabled: true }
    ));
    assert!(p.ui.rotoscope_panel_open);
    assert!(p.ui.send_text_behind_rotoscope_subject);
    assert!(reduce(
        &mut p,
        EditorCommand::SetClipRotoscopeFlags {
            clipId: "a".into(),
            isRotoscopeSubject: Some(Value::Bool(true)),
            rotoscopeSourceTrackId: Some(Value::Null),
            rotoscopeMatteSetId: None,
            rotoscopeMatteVersion: None,
            rotoscopeMatteQuality: None,
        }
    ));
    assert!(p.clips["a"].is_rotoscope_subject);
    assert!(p.clips["a"].rotoscope_source_track_id.is_none());

    assert!(reduce(
        &mut p,
        EditorCommand::SetCropTarget {
            target: Some("a".into())
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SetCropArea {
            area: [1.0, 2.0, 3.0, 4.0]
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SetCropSrc { src: "src".into() }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SetCropElement {
            element: Some("el".into())
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SetCropState {
            fileLoading: Some(true),
            step: None,
            scale: Some(2.0),
            size: None,
        }
    ));
    assert_eq!(p.ui.crop_target.as_deref(), Some("a"));
    assert_eq!(p.ui.crop_area, [1.0, 2.0, 3.0, 4.0]);
    assert!(p.ui.crop_file_loading);
    assert_eq!(p.ui.crop_scale, 2.0);

    assert!(reduce(
        &mut p,
        EditorCommand::SetKeyframeTrack {
            clipId: "a".into(),
            property: "x".into(),
            track: serde_json::json!({"keyframes": []}),
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::ClearKeyframesForClip { clipId: "a".into() }
    ));
    assert!(!p.keyframes_by_clip.contains_key("a"));
    assert!(reduce(
        &mut p,
        EditorCommand::AddMarker {
            marker: crate::model::TimelineMarker {
                id: "m".into(),
                time_ms: 10.0,
                end_time_ms: None,
                label: "m".into(),
                color: crate::model::MarkerColor::Color1,
                marker_type: "sequence".into(),
                clip_id: None,
                notes: None,
            },
        }
    ));
    assert!(reduce(&mut p, EditorCommand::ClearMarkers));
    assert!(p.timeline_markers.is_empty());

    assert!(reduce(
        &mut p,
        EditorCommand::ApplyEffect {
            clipId: "a".into(),
            effect: crate::model::AppliedEffect {
                id: "e".into(),
                kind: "blur".into(),
                params: serde_json::json!({}),
                enabled: false,
            },
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::ToggleEffect {
            clipId: "a".into(),
            effectId: "e".into(),
            enabled: true
        }
    ));
    assert!(p.clips["a"].applied_effects[0].enabled);
    assert!(!reduce(
        &mut p,
        EditorCommand::ToggleEffect {
            clipId: "a".into(),
            effectId: "missing".into(),
            enabled: true
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::RemoveEffect {
            clipId: "a".into(),
            effectId: "e".into()
        }
    ));
    assert!(p.clips["a"].applied_effects.is_empty());
    assert!(reduce(
        &mut p,
        EditorCommand::UnlinkClips {
            clipIds: vec!["a".into()]
        }
    ));
    assert!(p.clips["a"].link_group_id.is_none());
    assert!(reduce(
        &mut p,
        EditorCommand::UpdateTrack {
            trackId: "t1".into(),
            locked: Some(true),
            muted: None,
            hidden: None,
            name: Some("Main".into()),
            order: None,
            pairedTrackId: None,
            solo: None,
        }
    ));
    assert!(p.tracks["t1"].locked);
    assert_eq!(p.tracks["t1"].name, "Main");

    p.uploads.push(crate::model::UploadedFile {
        id: "u".into(),
        file_name: "u.mp4".into(),
        file_path: "C:/u.mp4".into(),
        file_size: 1,
        content_type: "video/mp4".into(),
        upload_type: crate::model::UploadType::Video,
        object_url: "file:///u.mp4".into(),
        status: "ready".into(),
        progress: 100.0,
        created_at: 0,
        duration: None,
        width: None,
        height: None,
        fps: None,
        color: None,
        folder_id: None,
        probe: None,
        persist_status: None,
        asset_ref: None,
        decode_strategy: None,
        native_path: None,
        source_url: None,
    });
    assert!(reduce(
        &mut p,
        EditorCommand::UpdateUpload {
            id: "u".into(),
            patch: serde_json::json!({"status": "done"}),
        }
    ));
    assert_eq!(p.uploads[0].status, "done");
    assert!(reduce(
        &mut p,
        EditorCommand::RemoveUpload { id: "u".into() }
    ));
    assert!(p.uploads.is_empty());
    p.folders.push(crate::model::ProjectFolder {
        id: "f".into(),
        name: "f".into(),
        created_at: 0,
    });
    p.media_assets.push(crate::model::MediaAsset {
        id: "m".into(),
        name: "m".into(),
        kind: "video".into(),
        duration: None,
        width: None,
        height: None,
        fps: None,
        probe: None,
        persist_status: None,
        asset_ref: None,
        decode_strategy: None,
        native_path: None,
        source_url: None,
        provenance: None,
        storage_mode: None,
        content_hash: None,
        size_bytes: None,
        source_review: None,
        proxy: None,
    });
    assert!(reduce(&mut p, EditorCommand::ClearUploads));
    assert!(p.uploads.is_empty() && p.folders.is_empty() && p.media_assets.is_empty());
}

#[test]
fn remaining_n36_gaps_have_direct_parity_evidence() {
    let mut p = create_empty_project_without_lanes("t");
    assert!(reduce(
        &mut p,
        EditorCommand::AddMediaAsset {
            asset: crate::model::MediaAsset {
                id: "new".into(),
                name: "new".into(),
                kind: "video".into(),
                duration: None,
                width: None,
                height: None,
                fps: None,
                probe: None,
                persist_status: None,
                asset_ref: None,
                decode_strategy: None,
                native_path: None,
                source_url: None,
                provenance: None,
                storage_mode: None,
                content_hash: None,
                size_bytes: None,
                source_review: None,
                proxy: None,
            },
        }
    ));
    assert_eq!(p.media_assets[0].id, "new");

    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("src", 5),
        },
    );
    p.tracks.get_mut("src").unwrap().name = "V5".into();
    assert!(reduce(
        &mut p,
        EditorCommand::InsertTrackAbove {
            sourceTrackId: "src".into()
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::InsertTrackBelow {
            sourceTrackId: "src".into()
        }
    ));
    let seq = p.sequences[&p.root_sequence_id].clone();
    assert_eq!(seq.track_ids.len(), 3);
    assert_eq!(p.tracks[&seq.track_ids[0]].name, "V4");
    assert_eq!(p.tracks[&seq.track_ids[2]].name, "V6");
    assert_eq!(seq.track_ids[1], "src");

    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 10),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("a", 0.0, 1000.0),
            trackId: Some("t1".into()),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("b", 0.0, 1000.0),
            trackId: Some("t1".into()),
        },
    );
    assert!(!reduce(
        &mut p,
        EditorCommand::LinkClips {
            clipIds: vec!["a".into()]
        }
    ));
    assert!(p.clips["a"].link_group_id.is_none());
    assert!(reduce(
        &mut p,
        EditorCommand::LinkClips {
            clipIds: vec!["a".into(), "b".into()]
        }
    ));
    assert_eq!(p.clips["a"].link_group_id, p.clips["b"].link_group_id);

    assert!(reduce(
        &mut p,
        EditorCommand::ApplyEffect {
            clipId: "a".into(),
            effect: crate::model::AppliedEffect {
                id: "e1".into(),
                kind: "blur".into(),
                params: serde_json::json!({"v": 1}),
                enabled: true,
            },
        }
    ));
    assert!(!reduce(
        &mut p,
        EditorCommand::ApplyEffect {
            clipId: "a".into(),
            effect: crate::model::AppliedEffect {
                id: "e1".into(),
                kind: "blur".into(),
                params: serde_json::json!({"v": 2}),
                enabled: true,
            },
        }
    ));
    assert_eq!(p.clips["a"].applied_effects[0].params["v"], 1);

    assert!(reduce(
        &mut p,
        EditorCommand::SetCanvas {
            width: 640,
            height: 480
        }
    ));
    assert_eq!(
        (
            p.sequences[&p.root_sequence_id].canvas.width,
            p.sequences[&p.root_sequence_id].canvas.height
        ),
        (640, 480)
    );
    assert!(reduce(
        &mut p,
        EditorCommand::SetPlayhead { timeMs: 5000.0 }
    ));
    // Phase 4 D5: playhead bound is the effective duration
    // max(stored 10000, contentEnd 1000) = 10000, so 5000 stands.
    // (Pre-D5 min-bound clamped to the 1000 content end.)
    assert_eq!(p.ui.playhead_time, 5000.0);

    let before_duration = p.sequences[&p.root_sequence_id].duration;
    assert!(reduce(
        &mut p,
        EditorCommand::TrimClip {
            clipId: "a".into(),
            display: TimeRange {
                from: 100.0,
                to: 900.0
            },
            trim: None,
        }
    ));
    assert_eq!(
        (p.clips["a"].display.from, p.clips["a"].display.to),
        (100.0, 900.0)
    );
    assert!(reduce(
        &mut p,
        EditorCommand::UpdateClip {
            clipId: "a".into(),
            details: Some(serde_json::json!({"note": "x"})),
            transform: None,
            display: None,
            trim: None,
            name: Some("renamed".into()),
            appliedEffects: None,
            assetId: None,
        }
    ));
    assert_eq!(p.clips["a"].name, "renamed");
    assert_eq!(p.sequences[&p.root_sequence_id].duration, before_duration);

    p.transitions.insert(
        "tr1".into(),
        crate::model::Transition {
            id: "tr1".into(),
            kind: "fade".into(),
            outgoing_clip_id: "a".into(),
            incoming_clip_id: None,
            placement: crate::model::TransitionPlacement::Out,
            duration_ms: 100.0,
            alignment: crate::model::TransitionAlignment::Center,
            easing: crate::model::TransitionEasing::Linear,
            params: HashMap::new(),
            reverse: false,
            handles: crate::model::TransitionHandles::default(),
        },
    );
    p.clips.get_mut("a").unwrap().details =
        serde_json::json!({"volume": 100, "transition": {"id": "tr1"}});
    assert!(reduce(
        &mut p,
        EditorCommand::RemoveTransition {
            transitionId: "tr1".into()
        }
    ));
    assert!(!p.transitions.contains_key("tr1"));
    assert!(p.clips["a"].details.get("transition").is_none());
    assert_eq!(p.clips["a"].details["volume"], 100);

    assert!(reduce(
        &mut p,
        EditorCommand::AddMarker {
            marker: crate::model::TimelineMarker {
                id: "m".into(),
                time_ms: 5.0,
                end_time_ms: None,
                label: "m".into(),
                color: crate::model::MarkerColor::Color2,
                marker_type: "sequence".into(),
                clip_id: None,
                notes: None,
            },
        }
    ));
    assert!(reduce(
        &mut p,
        EditorCommand::SetSelection {
            clipIds: vec!["a".into()]
        }
    ));
    assert!(reduce(&mut p, EditorCommand::SetPlaying { playing: true }));
    assert!(reduce(&mut p, EditorCommand::SetPlayhead { timeMs: 10.0 }));
    assert!(reduce(&mut p, EditorCommand::ClearAll));
    assert!(p.clips.is_empty());
    assert!(p.tracks.is_empty());
    // TL-D1: the root sequence is project structure, not content. Emptying
    // `sequences` left `rootSequenceId` dangling and made ADD_TRACK/SET_CANVAS
    // no-ops (SET_FPS even reported success while changing nothing).
    assert_eq!(p.sequences.len(), 1, "only the root sequence survives");
    assert!(
        p.sequences[&p.root_sequence_id].track_ids.is_empty(),
        "its tracks are cleared"
    );
    assert!(p.transitions.is_empty());
    assert!(p.timeline_markers.is_empty());
    assert!(p.ui.selection.is_empty());
    assert_eq!(p.ui.playhead_time, 0.0);
    assert!(!p.ui.is_playing);
}

/// §1 #10: CLEAR_ALL must clear the live marker array AND the dead map.
#[test]
fn clear_all_clears_both_marker_stores() {
    let mut p = seeded();
    reduce(
        &mut p,
        EditorCommand::AddMarker {
            marker: crate::model::TimelineMarker {
                id: "m1".into(),
                time_ms: 500.0,
                end_time_ms: None,
                label: "Cue".into(),
                color: crate::model::MarkerColor::Color1,
                marker_type: "sequence".into(),
                clip_id: None,
                notes: None,
            },
        },
    );
    p.markers
        .insert("legacy".into(), serde_json::json!({"id": "legacy"}));
    assert_eq!(p.timeline_markers.len(), 1);
    assert_eq!(p.markers.len(), 1);
    assert!(reduce(&mut p, EditorCommand::ClearAll));
    assert!(p.timeline_markers.is_empty(), "live markers cleared");
    assert!(p.markers.is_empty(), "dead markers map cleared");
}

/// Store-local clipboard commands are safe no-ops on the reducer path.
#[test]
fn store_local_commands_are_reducer_noops() {
    let mut p = seeded();
    let before = p.clone();
    assert!(!reduce(
        &mut p,
        EditorCommand::CopySelection {
            clipIds: vec!["a".into()]
        }
    ));
    assert!(!reduce(
        &mut p,
        EditorCommand::PasteAtPlayhead { playheadMs: None }
    ));
    assert!(!reduce(
        &mut p,
        EditorCommand::CutSelection {
            clipIds: vec!["a".into()]
        }
    ));
    assert!(!reduce(
        &mut p,
        EditorCommand::EffectPaste { clipId: "a".into() }
    ));
    assert_eq!(p, before);
}
