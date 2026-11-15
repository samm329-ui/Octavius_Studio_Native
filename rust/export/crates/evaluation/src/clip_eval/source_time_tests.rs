//! Source-time resolution tests.
//!
//! These pin the display-relative → source-media mapping used by BOTH the
//! media seek path and matte evaluation. Every matte in the `source` domain
//! must land on the frame the decoder is asked for, so trim, static speed,
//! reverse, the keyframed speed LUT, transition freeze and the endpoint clamp
//! are asserted here.

use std::collections::HashMap;

use ner_protocol::snapshot::{TimeRange, Transform as SnapshotTransform};
use ner_snapshot::{Clip, ClipType, Keyframe, KeyframeTrack};

use super::source_time;

fn clip_with(details: serde_json::Value, trim: (f64, f64)) -> Clip {
    Clip {
        id: "clip-1".to_string(),
        name: "clip-1".to_string(),
        clip_type: ClipType::Video,
        track_id: "track-1".to_string(),
        display: TimeRange {
            from: 0.0,
            to: 5000.0,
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

fn source_at(clip: &Clip, tracks: Option<&HashMap<String, KeyframeTrack>>, ctx_ms: f64) -> f64 {
    source_time::resolve_source_time(
        clip,
        tracks,
        ctx_ms,
        false,
        clip.display.from,
        clip.trim.from,
    )
    .local_ms
}

fn remap_track(points: &[(f64, f64)]) -> HashMap<String, KeyframeTrack> {
    let keyframes: Vec<Keyframe> = points
        .iter()
        .map(|&(time, value)| Keyframe {
            time,
            value,
            interpolation: "linear".to_string(),
            out_handle: None,
            in_handle: None,
            preset_id: None,
            preset_params: None,
        })
        .collect();
    let track = KeyframeTrack {
        property: "timeRemap".to_string(),
        default_value: 100.0,
        keyframes,
    };
    [("timeRemap".to_string(), track)].into_iter().collect()
}

#[test]
fn trim_offsets_the_source_clock() {
    let clip = clip_with(serde_json::json!({}), (20_000.0, 30_000.0));
    assert!((source_at(&clip, None, 5_000.0) - 25_000.0).abs() < 1e-9);
}

#[test]
fn constant_speed_scales_the_display_clock() {
    let clip = clip_with(serde_json::json!({ "timeRemap": 200.0 }), (20_000.0, 80_000.0));
    assert!((source_at(&clip, None, 5_000.0) - 30_000.0).abs() < 1e-9);

    // playbackRate multiplies timeRemap, clamped to the 0.0625 floor.
    let clip = clip_with(
        serde_json::json!({ "timeRemap": 200.0, "playbackRate": 0.25 }),
        (20_000.0, 80_000.0),
    );
    assert!((source_at(&clip, None, 5_000.0) - 22_500.0).abs() < 1e-9);
}

#[test]
fn reverse_mirrors_inside_the_trim_window() {
    let clip = clip_with(serde_json::json!({ "reverse": true }), (0.0, 60_000.0));
    assert!((source_at(&clip, None, 5_000.0) - 55_000.0).abs() < 1e-9);
    // The first displayed frame maps to the inclusive end, nudged inside by
    // 0.5 ms so it stays on the last real source frame.
    assert!((source_at(&clip, None, 0.0) - 59_999.5).abs() < 1e-9);
}

#[test]
fn keyframed_speed_lut_integrates_speed_percentages() {
    // 100% → 200% linear over 0..1000 ms; a 500 ms seek integrates the
    // trapezoid (1.0 + 1.5) / 2 * 500 = 625 ms of source time.
    let tracks = remap_track(&[(0.0, 100.0), (1000.0, 200.0)]);
    let clip = clip_with(serde_json::json!({}), (20_000.0, 80_000.0));
    assert!((source_at(&clip, Some(&tracks), 500.0) - 20_625.0).abs() < 1e-9);
    // Past the last keyframe the final speed holds: 1500 ms integrated across
    // the ramp plus 1000 ms at 200%.
    assert!((source_at(&clip, Some(&tracks), 2_000.0) - 23_500.0).abs() < 1e-9);
}

#[test]
fn the_trim_window_clamps_in_both_directions() {
    let fast = clip_with(serde_json::json!({ "timeRemap": 400.0 }), (20_000.0, 50_000.0));
    assert!((source_at(&fast, None, 10_000.0) - 50_000.0).abs() < 1e-9);

    let reversed = clip_with(serde_json::json!({ "reverse": true }), (0.0, 60_000.0));
    assert!((source_at(&reversed, None, 120_000.0) - 0.0).abs() < 1e-9);
}

#[test]
fn seeking_after_a_speed_change_uses_the_new_rate() {
    // Same clip object, two evaluations: no cached source clock survives, so
    // a seek issued after the rate changes resolves against the new rate.
    let mut clip = clip_with(serde_json::json!({}), (20_000.0, 80_000.0));
    assert!((source_at(&clip, None, 1_000.0) - 21_000.0).abs() < 1e-9);
    clip.details.insert("playbackRate".to_string(), serde_json::json!(0.5));
    assert!((source_at(&clip, None, 3_000.0) - 21_500.0).abs() < 1e-9);
}

// ─── Shared golden: authored easings in timeRemap ───────────────────────────
//
// `source-time-easing-golden.json` is generated from the TypeScript integration
// (`computeSourceTimeAtFrame`, 16 trapezoid steps/segment) — which honors custom
// bezier handles and preset easings incl. params. Before 2026-11-13 the native
// path silently produced different numbers here (handles dropped, presets →
// linear). This test locks the structured integrator to the shared fixture.

const SOURCE_TIME_GOLDEN: &str =
    include_str!("../../../../tests/fixtures/source-time-easing-golden.json");

#[test]
fn shared_source_time_easing_fixture_matches_the_structured_integrator() {
    let fixture: serde_json::Value = serde_json::from_str(SOURCE_TIME_GOLDEN).unwrap();
    let scenarios = fixture["scenarios"].as_array().unwrap();
    assert_eq!(scenarios.len(), 6, "fixture scenario count changed");

    let clip = clip_with(serde_json::json!({}), (0.0, 1_000_000_000.0));
    for scenario in scenarios {
        let name = scenario["name"].as_str().unwrap();
        let kfs = scenario["keyframes"].as_array().unwrap();
        let keyframes: Vec<Keyframe> = kfs
            .iter()
            .map(|k| Keyframe {
                time: k["time"].as_f64().unwrap(),
                value: k["value"].as_f64().unwrap(),
                interpolation: k["interpolation"].as_str().unwrap().to_string(),
                out_handle: k["outHandle"]
                    .as_array()
                    .map(|v| [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]),
                in_handle: k["inHandle"]
                    .as_array()
                    .map(|v| [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]),
                preset_id: k["presetRef"]["id"].as_str().map(|s| s.to_string()),
                preset_params: k["presetRef"]["params"].as_object().map(|p| {
                    p.iter()
                        .map(|(k, v)| (k.clone(), v.as_f64().unwrap()))
                        .collect()
                }),
            })
            .collect();
        let track = KeyframeTrack {
            property: "timeRemap".to_string(),
            default_value: scenario["defaultValue"].as_f64().unwrap(),
            keyframes,
        };
        let tracks: HashMap<String, KeyframeTrack> =
            [("timeRemap".to_string(), track)].into_iter().collect();

        let expected = scenario["expectedSourceMs"].as_array().unwrap();
        for (f, want_value) in expected.iter().enumerate() {
            let t = f as f64 * 100.0; // fps = 10 → 100 ms per frame
            let want = want_value.as_f64().unwrap();
            let got = source_at(&clip, Some(&tracks), t);
            assert!(
                (got - want).abs() <= 1e-6,
                "scenario '{name}' frame {f}: native {got} != shared fixture {want}"
            );
        }
    }
}

#[test]
fn the_transition_window_freezes_before_the_clip_opens() {
    let clip = clip_with(serde_json::json!({}), (20_000.0, 30_000.0));
    let st = source_time::resolve_source_time(&clip, None, -600.0, true, -500.0, 21_000.0);
    assert!((st.local_ms - 21_000.0).abs() < 1e-9, "holds the trim in-point");
    assert!((st.trim_from - 21_000.0).abs() < 1e-9);
    assert!(!st.is_reversed);
}
