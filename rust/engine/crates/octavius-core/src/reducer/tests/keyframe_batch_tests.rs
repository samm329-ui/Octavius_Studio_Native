#![allow(non_snake_case)]

//! Atomic multi-channel keyframe writes (`SET_KEYFRAME_TRACKS` /
//! `REMOVE_KEYFRAME_TRACKS`).
//!
//! Mask path tracking produces the six affine channels `a/b/c/d/tx/ty` for one
//! run. Written channel-by-channel they cost six history entries, so ONE undo
//! press reverts one channel and leaves the evaluator sampling a half-rewound
//! affine. These tests pin the contract that the whole channel set lands, and
//! reverts, as a single state change.

use super::super::*;
use super::helpers::clip;
use crate::commands::*;
use crate::model::{create_empty_project, Project};
use serde_json::json;

const CHANNELS: [&str; 6] = ["a", "b", "c", "d", "tx", "ty"];

fn affine_tracks(seed: f64) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for (i, channel) in CHANNELS.iter().enumerate() {
        map.insert(
            format!("mask.m1.{channel}"),
            json!({
                "property": format!("mask.m1.{channel}"),
                "keyframes": [{ "time": 0.0, "value": seed + i as f64 }],
                "defaultValue": 0.0,
                "valueTypeName": "number",
            }),
        );
    }
    serde_json::Value::Object(map)
}

fn tracked_clip_project() -> Project {
    let mut p = create_empty_project("t");
    // The keyframe owner must be a REAL clip: the reducer refuses phantom
    // keyframe bags (regression: missing-clip write), and these tests are
    // about channel isolation, not about writing to nonexistent ids.
    let lane = p
        .tracks
        .values()
        .next()
        .expect("cold project has a track")
        .id
        .clone();
    let mut owner = clip("a", 0.0, 1000.0);
    owner.track_id = lane;
    p.clips.insert("a".into(), owner);
    reduce(&mut p, EditorCommand::SetKeyframeTrack {
        clipId: "a".into(),
        property: "mask.m1.tx".into(),
        track: json!({"keyframes": [{ "time": 0.0, "value": 999.0 }]}),
    });
    p
}

#[test]
fn one_dispatch_writes_every_channel_of_the_run() {
    let mut p = tracked_clip_project();
    assert!(reduce(
        &mut p,
        set_keyframe_tracks("a", affine_tracks(0.0))
    ));
    for (i, channel) in CHANNELS.iter().enumerate() {
        let key = format!("mask.m1.{channel}");
        assert_eq!(
            p.keyframes_by_clip["a"][&key]["keyframes"][0]["value"],
            serde_json::json!(i as f64),
            "{channel} must land in the same state change"
        );
    }
}

#[test]
fn tracks_written_by_a_run_replaced_only_their_own_channels() {
    let mut p = tracked_clip_project();
    reduce(
        &mut p,
        EditorCommand::SetKeyframeTrack {
            clipId: "a".into(),
            property: "opacity".into(),
            track: json!({"keyframes": [{ "time": 5.0, "value": 0.25 }]}),
        },
    );
    reduce(&mut p, set_keyframe_tracks("a", affine_tracks(1.0)));
    assert_eq!(p.keyframes_by_clip["a"]["opacity"]["keyframes"][0]["time"], 5.0);
    assert_eq!(
            p.keyframes_by_clip["a"]["mask.m1.ty"]["keyframes"][0]["value"],
            json!(6.0)
        );
}

#[test]
fn an_empty_or_malformed_batch_changes_nothing() {
    let mut p = tracked_clip_project();
    let before = p.clone();
    assert!(!reduce(&mut p, set_keyframe_tracks("a", json!({}))));
    assert!(!reduce(&mut p, set_keyframe_tracks("a", json!([]))));
    assert!(!reduce(&mut p, set_keyframe_tracks("a", json!("opacity"))));
    assert_eq!(p, before, "a rejected batch must not touch state");
}

#[test]
fn removing_a_mask_drops_all_six_channels_in_one_step() {
    let mut p = tracked_clip_project();
    reduce(&mut p, set_keyframe_tracks("a", affine_tracks(0.0)));
    let properties: Vec<String> = CHANNELS
        .iter()
        .map(|c| format!("mask.m1.{c}"))
        .collect();
    assert!(reduce(&mut p, remove_keyframe_tracks("a", properties)));
    let remaining = p.keyframes_by_clip["a"].as_object().unwrap();
    assert!(
        remaining.keys().all(|k| !k.starts_with("mask.m1.")),
        "no orphan mask channel may survive: {remaining:?}"
    );
}

#[test]
fn a_removal_covering_no_channel_reports_no_change() {
    let mut p = tracked_clip_project();
    let before = p.clone();
    assert!(!reduce(
        &mut p,
        remove_keyframe_tracks("a", vec!["mask.missing.tx".into()])
    ));
    assert!(!reduce(
        &mut p,
        remove_keyframe_tracks("missing-clip", vec!["mask.m1.tx".into()])
    ));
    assert_eq!(p, before);
}

#[test]
fn the_wire_shape_matches_the_typescript_command() {
    let cmd = set_keyframe_tracks("clip-1", affine_tracks(0.0));
    let wire = serde_json::to_value(&cmd).unwrap();
    assert_eq!(wire["type"], "SET_KEYFRAME_TRACKS");
    assert_eq!(wire["payload"]["clipId"], "clip-1");
    assert_eq!(
        wire["payload"]["tracks"]["mask.m1.a"]["keyframes"][0]["value"],
        json!(0.0)
    );

    let remove = serde_json::to_value(remove_keyframe_tracks(
        "clip-1",
        vec!["mask.m1.a".into()],
    ))
    .unwrap();
    assert_eq!(remove["type"], "REMOVE_KEYFRAME_TRACKS");
    assert_eq!(remove["payload"]["properties"][0], "mask.m1.a");
}

#[test]
fn the_wire_command_deserializes_back_into_the_same_variant() {
    let wire = json!({
        "type": "SET_KEYFRAME_TRACKS",
        "payload": { "clipId": "a", "tracks": { "mask.m1.a": { "keyframes": [] } } },
    });
    let cmd: EditorCommand = serde_json::from_value(wire).unwrap();
    let mut p = tracked_clip_project();
    assert!(valid_authored_track(&p, "a", "mask.m1.a", &json!({ "keyframes": [] })));
    assert!(reduce(&mut p, cmd));
    assert_eq!(p.keyframes_by_clip["a"]["mask.m1.a"], json!({ "keyframes": [] }));
}

#[test]
fn invalid_numeric_keyframe_batch_leaves_all_tracks_unchanged() {
    let mut p = tracked_clip_project();
    let before = p.clone();
    let cmd = set_keyframe_tracks("a", json!({
        "positionX": {"keyframes": [{"time": 0, "value": 42}]},
        "positionY": {"keyframes": [{"time": 0, "value": "invalid"}]}
    }));
    assert!(!reduce(&mut p, cmd));
    assert_eq!(p, before);
}
