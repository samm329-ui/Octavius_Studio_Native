//! Exact matte-request parity through the production clip evaluator.
//!
//! The browser staging planner (`rotoscope/bridge/matte-plan.ts`) declares the
//! `pts_us` set it will stage. The native exporter asks its provider for those
//! timestamps while rendering. Both sides must resolve the SAME instants, so
//! these tests drive `evaluate_clip` (not a reimplementation of its clock) and
//! assert the exact microsecond values the provider will be asked for.
//!
//! Scenarios mirror `apps/editor-ui/tests/matte-stage-plan.test.ts` one-to-one:
//! trim in-point, reverse, constant speed, keyframed speed LUT, mark-in window,
//! display-window filtering and multiple clips sharing one set.

use std::collections::HashMap;

use ner_protocol::snapshot::{TimeRange, Transform as SnapshotTransform};
use ner_snapshot::{Clip, ClipType, Keyframe, KeyframeTrack, ProjectState, Track};

use super::{evaluate_clip, CancellationToken, FrameContext};

const SET: &str = "set-a";
const FPS: f64 = 10.0;

/// Canonical matte mask exactly as the browser stages it: no `enabled` key
/// (the native evaluator processes every entry whose `enabled` is not false).
fn matte_details(clip_extra: serde_json::Value) -> serde_json::Value {
    let mask = serde_json::json!({
        "id": format!("matte-{SET}"),
        "type": "matte",
        "combine": "lighten",
        "opacity": 1,
        "inverted": false,
        "feather": 0,
        "points": [],
        "matteSetId": SET,
        "matteVersion": 3,
        "matteTimeDomain": "source",
        "matteWidth": 64,
        "matteHeight": 36,
        "matteFormat": "r8",
        "matteAlpha": "coverage",
        "missingMatte": "fail",
    });
    let mut details = serde_json::json!({
        "src": "test://source.mp4",
        "masks": { "masks": [mask] },
    });
    if let Some(extra_obj) = clip_extra.as_object() {
        for (key, value) in extra_obj {
            details[key] = value.clone();
        }
    }
    details
}

fn make_clip(
    id: &str,
    display: (f64, f64),
    trim: (f64, f64),
    clip_extra: serde_json::Value,
) -> Clip {
    let details = matte_details(clip_extra);
    Clip {
        id: id.to_string(),
        name: id.to_string(),
        clip_type: ClipType::Video,
        track_id: "track-1".to_string(),
        display: TimeRange {
            from: display.0,
            to: display.1,
        },
        trim: TimeRange {
            from: trim.0,
            to: trim.1,
        },
        transform: SnapshotTransform {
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
        details: details.as_object().unwrap().clone().into_iter().collect(),
        effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: false,
        merged_clip_data: vec![],
        colormatte_color: None,
    }
}

fn project(clips: Vec<Clip>) -> ProjectState {
    ProjectState {
        width: 64,
        height: 36,
        fps: FPS,
        duration_ms: 10_000.0,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".to_string(),
            value: "#000000".to_string(),
        },
        tracks: vec![Track {
            id: "track-1".to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: clips.iter().map(|c| c.id.clone()).collect(),
            solo: false,
            effects: vec![],
        }],
        clips,
        transitions: vec![],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        total_frames: 100,
    }
}

/// Mirrors the production frame loop in `runtime/src/pipeline.rs`: the export
/// frame index stays LOCAL to the window while `time_ms` is absolute timeline
/// time (`frame_time_ms(start_frame, frame_idx, fps)`). Speed and matte clocks
/// derive from `time_ms`, so a mark-in must not shift `frame_index`.
fn ctx(start_frame: u64, frame_idx: u64) -> FrameContext {
    FrameContext {
        frame_index: frame_idx,
        time_ms: ((start_frame + frame_idx) as f64 / FPS) * 1000.0,
        fps: FPS,
        width: 64,
        height: 36,
        cancellation: CancellationToken::new(),
        measurer: None,
    }
}

/// Every matte `pts_us` the evaluator requests across an export window.
fn requests(
    project: &ProjectState,
    clip: &Clip,
    start_frame: u64,
    total_frames: u64,
) -> Vec<i64> {
    let mut out = Vec::new();
    for i in 0..total_frames {
        let ctx = ctx(start_frame, i);
        if let Some(evaluated) = evaluate_clip(project, clip, &ctx, ctx.frame_index, false) {
            for mask in &evaluated.masks {
                if let Some(matte) = &mask.matte {
                    out.push(matte.pts.micros());
                }
            }
        }
    }
    out
}

fn one_clip_requests(clip: Clip, start_frame: u64, total_frames: u64) -> Vec<i64> {
    let project = project(vec![clip.clone()]);
    requests(&project, &clip, start_frame, total_frames)
}

#[test]
fn one_to_one_clip_requests_segment_source_timestamps() {
    let pts = one_clip_requests(make_clip("clip-a", (0.0, 1000.0), (0.0, 1000.0), serde_json::json!({})), 0, 10);
    assert_eq!(pts, vec![0, 100_000, 200_000, 300_000, 400_000, 500_000, 600_000, 700_000, 800_000, 900_000]);
}

#[test]
fn trim_in_point_offsets_source_timestamps() {
    let pts = one_clip_requests(make_clip("clip-a", (0.0, 1000.0), (2000.0, 3000.0), serde_json::json!({})), 0, 10);
    assert_eq!(pts, vec![2_000_000, 2_100_000, 2_200_000, 2_300_000, 2_400_000, 2_500_000, 2_600_000, 2_700_000, 2_800_000, 2_900_000]);
}

#[test]
fn reverse_requests_walk_the_segment_backwards() {
    let pts = one_clip_requests(
        make_clip("clip-a", (0.0, 1000.0), (0.0, 1000.0), serde_json::json!({ "reverse": true })),
        0,
        10,
    );
    assert_eq!(pts[0], 999_500, "first frame reads the inclusive segment end");
    assert_eq!(pts[1], 900_000);
    assert_eq!(pts[9], 100_000);
}

#[test]
fn constant_speed_multiplies_the_source_clock() {
    let pts = one_clip_requests(
        make_clip("clip-a", (0.0, 1000.0), (0.0, 1000.0), serde_json::json!({ "timeRemap": 50.0 })),
        0,
        10,
    );
    assert_eq!(pts, vec![0, 50_000, 100_000, 150_000, 200_000, 250_000, 300_000, 350_000, 400_000, 450_000]);
}

#[test]
fn keyframed_speed_lut_integrates_like_the_player() {
    let clip = make_clip(
        "clip-a",
        (0.0, 1000.0),
        (0.0, 5000.0),
        serde_json::json!({}),
    );
    let mut project = project(vec![clip.clone()]);
    let track = KeyframeTrack {
        property: "timeRemap".to_string(),
        default_value: 200.0,
        keyframes: vec![
            Keyframe {
                time: 0.0,
                value: 200.0,
                interpolation: "linear".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
            Keyframe {
                time: 1000.0,
                value: 200.0,
                interpolation: "linear".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
        ],
    };
    project.keyframe_tracks.insert(
        "clip-a".to_string(),
        [("timeRemap".to_string(), track)].into_iter().collect(),
    );
    let pts = requests(&project, &clip, 0, 10);
    assert_eq!(pts, vec![0, 200_000, 400_000, 600_000, 800_000, 1_000_000, 1_200_000, 1_400_000, 1_600_000, 1_800_000]);
}

#[test]
fn mark_in_window_offsets_the_timeline_clock_not_the_source_base() {
    let pts = one_clip_requests(make_clip("clip-a", (0.0, 3000.0), (0.0, 5000.0), serde_json::json!({})), 10, 5);
    assert_eq!(pts, vec![1_000_000, 1_100_000, 1_200_000, 1_300_000, 1_400_000]);
}

#[test]
fn frames_outside_the_display_window_are_not_requested() {
    let pts = one_clip_requests(make_clip("clip-a", (500.0, 800.0), (0.0, 1000.0), serde_json::json!({})), 0, 10);
    assert_eq!(pts, vec![0, 100_000, 200_000], "three visible frames map to clip-local source 0..200ms");
}

#[test]
fn multiple_clips_sharing_a_set_merge_into_one_timestamp_union() {
    let a = make_clip("clip-a", (0.0, 1000.0), (0.0, 1000.0), serde_json::json!({}));
    let b = make_clip("clip-b", (500.0, 1000.0), (0.0, 500.0), serde_json::json!({}));
    let project = project(vec![a.clone(), b.clone()]);
    let mut pts: Vec<i64> = requests(&project, &a, 0, 10)
        .into_iter()
        .chain(requests(&project, &b, 0, 10))
        .collect();
    pts.sort_unstable();
    pts.dedup();
    assert_eq!(pts, vec![0, 100_000, 200_000, 300_000, 400_000, 500_000, 600_000, 700_000, 800_000, 900_000]);
}

/// The same JSON fixture the TypeScript planner test reads
/// (`apps/editor-ui/tests/matte-timestamp-golden.test.ts`). If these two
/// disagree, the browser stages keys the exporter never requests (or vice
/// versa) and the exported video loses its matte.
const GOLDEN_FIXTURE: &str =
    include_str!("../../../../tests/fixtures/matte-timestamp-golden.json");

fn speed_track_from_golden(value: &serde_json::Value) -> Option<KeyframeTrack> {
    let obj = value.as_object()?;
    let keyframes = obj
        .get("keyframes")?
        .as_array()?
        .iter()
        .map(|k| Keyframe {
            time: k["time"].as_f64().unwrap_or(0.0),
            value: k["value"].as_f64().unwrap_or(0.0),
            interpolation: k["interpolation"].as_str().unwrap_or("linear").to_string(),
            out_handle: None,
            in_handle: None,
            preset_id: None,
            preset_params: None,
        })
        .collect();
    Some(KeyframeTrack {
        property: obj
            .get("property")
            .and_then(|p| p.as_str())
            .unwrap_or("timeRemap")
            .to_string(),
        default_value: obj.get("defaultValue").and_then(|v| v.as_f64()).unwrap_or(100.0),
        keyframes,
    })
}

#[test]
fn shared_golden_fixture_matches_the_native_evaluator() {
    let fixture: serde_json::Value = serde_json::from_str(GOLDEN_FIXTURE).unwrap();
    let scenarios = fixture["scenarios"].as_array().unwrap();
    assert_eq!(scenarios.len(), 10, "fixture scenario count changed");

    for scenario in scenarios {
        let name = scenario["name"].as_str().unwrap();
        let window = &scenario["window"];
        let start_frame = window["startFrame"].as_u64().unwrap();
        let total_frames = window["totalFrames"].as_u64().unwrap();

        let golden_clips = scenario["clips"].as_array().unwrap();
        let clips: Vec<Clip> = golden_clips
            .iter()
            .map(|c| {
                let display = &c["display"];
                let trim = &c["trim"];
                make_clip(
                    c["clipId"].as_str().unwrap(),
                    (display["from"].as_f64().unwrap(), display["to"].as_f64().unwrap()),
                    (trim["from"].as_f64().unwrap(), trim["to"].as_f64().unwrap()),
                    c["details"].clone(),
                )
            })
            .collect();

        let mut project = project(clips.clone());
        for (clip, golden_clip) in clips.iter().zip(golden_clips) {
            if let Some(track) = speed_track_from_golden(&golden_clip["speedTrack"]) {
                project.keyframe_tracks.insert(
                    clip.id.clone(),
                    [(track.property.clone(), track)].into_iter().collect(),
                );
            }
        }

        let mut union = Vec::new();
        for (clip, golden_clip) in clips.iter().zip(golden_clips) {
            let actual = requests(&project, clip, start_frame, total_frames);
            let expected: Vec<i64> = golden_clip["frames"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f["ptsUs"].as_i64().unwrap())
                .collect();
            assert_eq!(
                actual, expected,
                "scenario '{name}' clip '{}': native requests diverged from the shared fixture",
                clip.id
            );
            for frame in golden_clip["frames"].as_array().unwrap() {
                let source_ms = frame["sourceMs"].as_f64().unwrap();
                let pts = frame["ptsUs"].as_i64().unwrap();
                assert!(
                    (source_ms * 1000.0 - pts as f64).abs() <= 1.0,
                    "scenario '{name}': golden sourceMs {source_ms} does not round to pts {pts}"
                );
            }
            union.extend(actual);
        }

        union.sort_unstable();
        union.dedup();
        let golden_union: Vec<i64> = scenario["unionPtsUs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(
            union, golden_union,
            "scenario '{name}': staged timestamp union diverged from the shared fixture"
        );
    }
}
