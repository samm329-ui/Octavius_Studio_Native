//! Engine wiring: the screen-recording post-pass must fold the camera into the
//! transform the clip already carries, and must leave unmarked clips untouched.

use std::collections::HashMap;

use ner_snapshot::{Clip, ProjectState, Track};
use serde_json::{json, Value};

use crate::recordly::screen_recording::compose_camera_into_transform;
use crate::types::{CancellationToken, FrameContext};

use super::transform;

fn recording_clip(details: HashMap<String, Value>) -> Clip {
    Clip {
        id: "clip-1".to_string(),
        name: "clip-1".to_string(),
        clip_type: ner_snapshot::ClipType::Video,
        track_id: "track-1".to_string(),
        display: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 6000.0,
        },
        trim: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 6000.0,
        },
        // A real authored clip transform: `Transform::default()` would zero the
        // scale (the struct derives `Default`), so "multiply" and "replace"
        // would be indistinguishable at 0.
        transform: ner_protocol::snapshot::Transform {
            scale_x: 1.25,
            scale_y: 1.25,
            anchor_x: 0.5,
            anchor_y: 0.5,
            opacity: 1.0,
            ..Default::default()
        },
        details,
        effects: vec![],
        keyframe_ids: vec![],
        source_fps: Some(30.0),
        source_duration: Some(6000.0),
        is_merged: false,
        merged_clip_data: vec![],
        colormatte_color: None,
    }
}

/// One video clip on one track; `with_recordly` decides whether the
/// `details.recordly` payload is present.
fn recording_project(with_recordly: bool) -> ProjectState {
    let mut details: HashMap<String, Value> = HashMap::new();
    details.insert("src".into(), json!("media/recording.mp4"));
    details.insert("width".into(), json!(1920));
    details.insert("height".into(), json!(1080));
    if with_recordly {
        details.insert(
            "recordly".into(),
            json!({
                "version": 1,
                "enabled": true,
                "camera": { "regions": [
                    { "id": "r1", "startMs": 500, "endMs": 3000, "depth": 3,
                      "focus": { "cx": 0.25, "cy": 0.75 } }
                ] },
                "cursor": { "telemetry": [
                    { "timeMs": 0, "cx": 0.3, "cy": 0.3 },
                    { "timeMs": 2000, "cx": 0.7, "cy": 0.6 }
                ] }
            }),
        );
    }
    ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 6000.0,
        total_frames: 180,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![Track {
            id: "track-1".to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }],
        clips: vec![recording_clip(details)],
        transitions: vec![],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading::default(),
    }
}

fn frame_context(time_ms: f64) -> FrameContext {
    FrameContext {
        frame_index: 0,
        time_ms,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: CancellationToken::new(),
        measurer: None,
    }
}

#[test]
fn engine_composes_the_zoom_into_the_evaluated_clip_transform() {
    let engine = crate::EvaluationEngine::new();
    let ctx = frame_context(2500.0);

    let plain = engine.evaluate(&recording_project(false), &ctx);
    let plain = plain
        .clips
        .iter()
        .find(|c| c.clip_id == "clip-1")
        .expect("clip");
    assert!(plain.recordly.is_none(), "no payload → untouched clip");

    let zoomed_frame = engine.evaluate(&recording_project(true), &ctx);
    let zoomed = zoomed_frame
        .clips
        .iter()
        .find(|c| c.clip_id == "clip-1")
        .expect("clip");
    let recording = zoomed.recordly.as_ref().expect("screen recording state");
    assert_eq!(recording.camera.strength, 1.0);
    assert_eq!(recording.camera.region_id.as_deref(), Some("r1"));
    assert!(recording.cursor.is_some());

    // The fold is exactly `compose_camera_into_transform` of the plain result.
    let camera = &recording.camera;
    let expected = {
        let mut t = transform(
            plain.transform.x,
            plain.transform.y,
            plain.transform.width,
            plain.transform.height,
        );
        t.scale_x = plain.transform.scale_x;
        t.scale_y = plain.transform.scale_y;
        t.anchor_x = plain.transform.anchor_x;
        t.anchor_y = plain.transform.anchor_y;
        compose_camera_into_transform(&mut t, camera);
        t
    };
    assert_eq!(zoomed.transform.x, expected.x);
    assert_eq!(zoomed.transform.y, expected.y);
    assert_eq!(zoomed.transform.scale_x, expected.scale_x);
    assert_eq!(zoomed.transform.scale_y, expected.scale_y);
    assert_eq!(zoomed.transform.rotate, plain.transform.rotate);
    assert!(
        zoomed.transform.scale_x > plain.transform.scale_x,
        "the zoom must multiply the clip's own scale, not replace it"
    );

    // Clip-local time: the same clip at display offset 2500 is the same frame.
    let offset_project = {
        let mut project = recording_project(true);
        project.clips[0].display.from = 1000.0;
        project.clips[0].display.to = 7000.0;
        project
    };
    let offset = engine
        .evaluate(&offset_project, &frame_context(3500.0))
        .clips
        .into_iter()
        .find(|c| c.clip_id == "clip-1")
        .expect("clip");
    assert_eq!(offset.recordly.as_ref().unwrap().camera, camera.clone());
    assert_eq!(offset.transform.scale_x, zoomed.transform.scale_x);
}
