//! Standard compatibility and end-to-end test fixtures for Octavius projects.
//!
//! Generates full-fidelity Project instances containing:
//! - Multiple video & audio tracks
//! - Video, audio, color matte clips
//! - Applied effects with serialized parameters
//! - Transitions with placement and alignment
//! - Keyframes across clip properties
//! - Captions and timeline markers
//! - Rotoscope mattes / masks
//! - Media assets with provenance

use crate::model::*;
use serde_json::json;
use std::collections::HashMap;

/// Creates a rich, multi-track, multi-asset test project covering every subsystem:
/// video, audio, effects, transitions, captions, keyframes, masks, and metadata.
pub fn create_test_project(name: &str) -> Project {
    let mut project = create_empty_project(name);
    let root_seq_id = project.root_sequence_id.clone();

    // Track IDs
    let v1_id = "track-video-v1".to_string();
    let v2_id = "track-video-v2".to_string();
    let a1_id = "track-audio-a1".to_string();

    // Clip IDs
    let clip1_id = "clip-video-interview-1".to_string();
    let clip2_id = "clip-video-broll-2".to_string();
    let clip3_id = "clip-overlay-title-3".to_string();
    let audio1_id = "clip-audio-dialogue-1".to_string();

    // Transition ID
    let trans1_id = "trans-cross-dissolve-1".to_string();

    // Setup Video Track 1
    project.tracks.insert(
        v1_id.clone(),
        Track {
            id: v1_id.clone(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".to_string(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![clip1_id.clone(), clip2_id.clone()],
            paired_track_id: Some(a1_id.clone()),
            format: None,
        solo: false,
        applied_effects: vec![],
        },
    );

    // Setup Video Track 2 (Overlay / B-roll)
    project.tracks.insert(
        v2_id.clone(),
        Track {
            id: v2_id.clone(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V2".to_string(),
            order: 1,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![clip3_id.clone()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );

    // Setup Audio Track 1
    project.tracks.insert(
        a1_id.clone(),
        Track {
            id: a1_id.clone(),
            track_type: TrackType::Audio,
            group: TrackGroup::Audio,
            name: "A1".to_string(),
            order: 2,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![audio1_id.clone()],
            paired_track_id: Some(v1_id.clone()),
            format: None,
        solo: false,
        applied_effects: vec![],
        },
    );

    // Update sequence with track IDs
    if let Some(seq) = project.sequences.get_mut(&root_seq_id) {
        seq.track_ids = vec![v1_id.clone(), v2_id.clone(), a1_id.clone()];
    }

    // Clip 1: Video clip on V1 with Applied Effect & Keyframes
    project.clips.insert(
        clip1_id.clone(),
        Clip {
            id: clip1_id.clone(),
            clip_type: ClipType::Video,
            track_id: v1_id.clone(),
            asset_id: Some("asset-interview-raw".to_string()),
            name: "Interview_AngleA.mp4".to_string(),
            display: TimeRange {
                from: 0.0,
                to: 5000.0,
            },
            trim: TimeRange {
                from: 1000.0,
                to: 6000.0,
            },
            transform: Transform {
                x: 0.0,
                y: 0.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotate: 0.0,
                opacity: 1.0,
                flip_x: false,
                flip_y: false,
                anchor_x: 0.5,
                anchor_y: 0.5,
            },
            details: json!({
                "volume": 100.0,
                "cropTop": 0.0,
                "cropBottom": 0.0,
            }),
            applied_effects: vec![
                AppliedEffect {
                    id: "fx-color-grading".to_string(),
                    kind: "lumetri-color".to_string(),
                    params: json!({
                        "exposure": 0.35,
                        "contrast": 1.1,
                        "saturation": 1.05,
                        "temperature": 5600.0
                    }),
                    enabled: true,
                },
                AppliedEffect {
                    id: "fx-gaussian-blur".to_string(),
                    kind: "gaussian-blur".to_string(),
                    params: json!({
                        "radius": 4.5
                    }),
                    enabled: false,
                },
            ],
            effect_ids: vec!["fx-color-grading".to_string(), "fx-gaussian-blur".to_string()],
            keyframe_ids: vec!["kf-clip1-opacity".to_string()],
            metadata: Some(json!({"scene": "Scene 1", "take": 3})),
            link_group_id: Some("link-group-1".to_string()),
            is_rotoscope_subject: true,
            rotoscope_source_track_id: Some(v1_id.clone()),
            rotoscope_matte_set_id: Some("matte-set-subject-alpha".to_string()),
            rotoscope_matte_version: Some(2),
            rotoscope_matte_quality: Some("high".to_string()),
            label: Some("interview".to_string()),
            is_merged: false,
            merged_clip_data: None,
            source_fps: Some(29.97),
            source_duration: Some(15000.0),
            insertion_in: None,
            insertion_out: None,
        },
    );

    // Clip 2: Video clip on V1 directly following Clip 1
    project.clips.insert(
        clip2_id.clone(),
        Clip {
            id: clip2_id.clone(),
            clip_type: ClipType::Video,
            track_id: v1_id.clone(),
            asset_id: Some("asset-broll-city".to_string()),
            name: "City_Broll_4K.mp4".to_string(),
            display: TimeRange {
                from: 5000.0,
                to: 12000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 7000.0,
            },
            transform: Transform {
                x: 0.0,
                y: 0.0,
                scale_x: 1.05,
                scale_y: 1.05,
                rotate: 0.0,
                opacity: 1.0,
                flip_x: false,
                flip_y: false,
                anchor_x: 0.5,
                anchor_y: 0.5,
            },
            details: json!({
                "volume": 90.0,
            }),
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
            label: Some("broll".to_string()),
            is_merged: false,
            merged_clip_data: None,
            source_fps: Some(60.0),
            source_duration: Some(20000.0),
            insertion_in: None,
            insertion_out: None,
        },
    );

    // Clip 3: ColorMatte/Overlay title on V2
    project.clips.insert(
        clip3_id.clone(),
        Clip {
            id: clip3_id.clone(),
            clip_type: ClipType::ColorMatte,
            track_id: v2_id.clone(),
            asset_id: None,
            name: "Title Card".to_string(),
            display: TimeRange {
                from: 1000.0,
                to: 4000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 3000.0,
            },
            transform: Transform {
                x: 0.0,
                y: 0.2,
                scale_x: 0.8,
                scale_y: 0.8,
                rotate: 0.0,
                opacity: 0.95,
                flip_x: false,
                flip_y: false,
                anchor_x: 0.5,
                anchor_y: 0.5,
            },
            details: json!({
                "color": "#7C6AFE",
                "text": "Octavius Native Architecture",
                "fontSize": 48
            }),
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
            label: Some("title".to_string()),
            is_merged: false,
            merged_clip_data: None,
            source_fps: None,
            source_duration: None,
            insertion_in: None,
            insertion_out: None,
        },
    );

    // Audio Clip on A1 paired with Clip 1
    project.clips.insert(
        audio1_id.clone(),
        Clip {
            id: audio1_id.clone(),
            clip_type: ClipType::Audio,
            track_id: a1_id.clone(),
            asset_id: Some("asset-interview-raw".to_string()),
            name: "Interview_AngleA.wav".to_string(),
            display: TimeRange {
                from: 0.0,
                to: 5000.0,
            },
            trim: TimeRange {
                from: 1000.0,
                to: 6000.0,
            },
            transform: Transform::default(),
            details: json!({
                "volume": 105.0,
                "pan": 0.0,
                "mute": false
            }),
            applied_effects: vec![],
            effect_ids: vec![],
            keyframe_ids: vec![],
            metadata: None,
            link_group_id: Some("link-group-1".to_string()),
            is_rotoscope_subject: false,
            rotoscope_source_track_id: None,
            rotoscope_matte_set_id: None,
            rotoscope_matte_version: None,
            rotoscope_matte_quality: None,
            label: Some("dialogue".to_string()),
            is_merged: false,
            merged_clip_data: None,
            source_fps: None,
            source_duration: Some(15000.0),
            insertion_in: None,
            insertion_out: None,
        },
    );

    // Transition between Clip 1 and Clip 2 on V1
    let mut trans_params = HashMap::new();
    trans_params.insert("softness".to_string(), json!(0.2));
    project.transitions.insert(
        trans1_id.clone(),
        Transition {
            id: trans1_id.clone(),
            kind: "cross-dissolve".to_string(),
            outgoing_clip_id: clip1_id.clone(),
            incoming_clip_id: Some(clip2_id.clone()),
            placement: TransitionPlacement::Between,
            duration_ms: 1000.0,
            alignment: TransitionAlignment::Center,
            easing: TransitionEasing::Linear,
            params: trans_params,
            reverse: false,
            handles: TransitionHandles {
                left_available_ms: 500.0,
                right_available_ms: 500.0,
                warning: false,
            },
        },
    );

    // Captions in project
    project.captions.insert(
        "cap-1".to_string(),
        json!({
            "id": "cap-1",
            "startMs": 500.0,
            "endMs": 3500.0,
            "text": "Welcome to Project Octavius native editing.",
            "style": {
                "fontFamily": "Inter",
                "fontSize": 32,
                "color": "#FFFFFF",
                "backgroundColor": "rgba(0, 0, 0, 0.7)"
            }
        }),
    );

    // Keyframes by clip
    project.keyframes_by_clip.insert(
        clip1_id.clone(),
        json!({
            "transform.opacity": {
                "property": "transform.opacity",
                "keyframes": [
                    {"time": 0.0, "value": 0.0, "interpolation": "linear"},
                    {"time": 800.0, "value": 1.0, "interpolation": "linear"},
                    {"time": 4200.0, "value": 1.0, "interpolation": "ease-out"},
                    {"time": 5000.0, "value": 0.2, "interpolation": "linear"}
                ]
            }
        }),
    );

    // Mask / Matte Asset
    project.assets.insert(
        "matte-set-subject-alpha".to_string(),
        json!({
            "type": "rotoscope-matte",
            "version": 2,
            "width": 1920,
            "height": 1080,
            "maskPath": {
                "points": [
                    [0.3, 0.2],
                    [0.7, 0.2],
                    [0.8, 0.8],
                    [0.2, 0.8]
                ],
                "closed": true
            }
        }),
    );

    // Media Assets with Provenance
    project.media_assets.push(MediaAsset {
        id: "asset-interview-raw".to_string(),
        name: "Interview_AngleA.mp4".to_string(),
        kind: "video".to_string(),
        duration: Some(15000.0),
        width: Some(3840),
        height: Some(2160),
        fps: Some(29.97),
        probe: Some(json!({"codec": "h264", "bitrate": 45000000})),
        persist_status: Some("persisted".to_string()),
        asset_ref: Some("sha256-abc123interview".to_string()),
        decode_strategy: Some("native".to_string()),
        native_path: Some("/media/footage/interview.mp4".to_string()),
        source_url: None,
        provenance: Some(AssetProvenance {
            source_url: None,
            source_domain: None,
            original_url: None,
            creator: Some("Director".to_string()),
            license_name: Some("Internal Commercial".to_string()),
            license_url: None,
            attribution_required: Some(false),
            commercial_use: Some(true),
            retrieved_at_ms: 1730500000000,
            sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_string(),
        }),
    });

    // Second asset — clips below reference it. (The fixture previously
    // dropped this record — a dangling clip→asset reference; the Item 12
    // publication gate correctly rejects such projects, so the fixture is
    // repaired here rather than weakening the gate.)
    project.media_assets.push(MediaAsset {
        id: "asset-broll-city".to_string(),
        name: "Broll_City.mp4".to_string(),
        kind: "video".to_string(),
        duration: Some(8000.0),
        width: Some(3840),
        height: Some(2160),
        fps: Some(29.97),
        probe: Some(json!({"codec": "h264", "bitrate": 40000000})),
        persist_status: Some("persisted".to_string()),
        asset_ref: Some("sha256-b7f1a4c52e9d3a8b".to_string()),
        decode_strategy: Some("native".to_string()),
        native_path: Some("/media/footage/broll_city.mp4".to_string()),
        source_url: None,
        provenance: Some(AssetProvenance {
            source_url: None,
            source_domain: None,
            original_url: None,
            creator: Some("Director".to_string()),
            license_name: Some("Internal Commercial".to_string()),
            license_url: None,
            attribution_required: Some(false),
            commercial_use: Some(true),
            retrieved_at_ms: 1730500001000,
            sha256: "1b4f0e985197241c8a1f513e8e72d1b63f69f95d45534dcae3b47ca4b92be890".to_string(),
        }),
    });

    // Timeline Markers
    project.timeline_markers.push(TimelineMarker {
        id: "marker-intro".to_string(),
        time_ms: 1000.0,
        end_time_ms: None,
        color: MarkerColor::Color1,
        marker_type: "comment".to_string(),
        clip_id: None,
        notes: None,
        label: "Intro start".to_string(),
    });

    project
}
