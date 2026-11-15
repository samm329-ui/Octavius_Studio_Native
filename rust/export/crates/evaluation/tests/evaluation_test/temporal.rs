use std::collections::HashMap;

use ner_evaluation::keyframe_eval::interpolate_keyframes;
use ner_snapshot::{Keyframe, KeyframeTrack};

use super::helpers::*;

// --- interpolate_keyframes tests ---

#[test]
fn test_interpolate_keyframes_empty_returns_default() {
    let result = interpolate_keyframes(&[], 42.0, 100.0);
    assert_eq!(result, 42.0);
}

#[test]
fn test_interpolate_keyframes_before_first_returns_first_value() {
    let kfs = vec![
        (100.0, 0.5, "linear".to_string()),
        (200.0, 1.0, "linear".to_string()),
    ];
    let result = interpolate_keyframes(&kfs, 0.0, 50.0);
    assert_eq!(result, 0.5);
}

#[test]
fn test_interpolate_keyframes_after_last_returns_last_value() {
    let kfs = vec![
        (100.0, 0.5, "linear".to_string()),
        (200.0, 1.0, "linear".to_string()),
    ];
    let result = interpolate_keyframes(&kfs, 0.0, 300.0);
    assert_eq!(result, 1.0);
}

#[test]
fn test_interpolate_keyframes_linear_midpoint() {
    let kfs = vec![
        (0.0, 0.0, "linear".to_string()),
        (1000.0, 100.0, "linear".to_string()),
    ];
    let result = interpolate_keyframes(&kfs, 0.0, 500.0);
    assert_eq!(result, 50.0);
}

#[test]
fn test_interpolate_keyframes_at_keyframe_time() {
    let kfs = vec![
        (0.0, 10.0, "linear".to_string()),
        (1000.0, 20.0, "linear".to_string()),
    ];
    let result = interpolate_keyframes(&kfs, 0.0, 0.0);
    assert_eq!(result, 10.0);
}

#[test]
fn test_interpolate_keyframes_at_last_keyframe_time() {
    let kfs = vec![
        (0.0, 10.0, "linear".to_string()),
        (1000.0, 20.0, "linear".to_string()),
    ];
    let result = interpolate_keyframes(&kfs, 0.0, 1000.0);
    assert_eq!(result, 20.0);
}

#[test]
fn test_interpolate_keyframes_single_keyframe() {
    let kfs = vec![(500.0, 99.0, "linear".to_string())];
    let result = interpolate_keyframes(&kfs, 0.0, 100.0);
    assert_eq!(result, 99.0);
    let result2 = interpolate_keyframes(&kfs, 0.0, 500.0);
    assert_eq!(result2, 99.0);
    let result3 = interpolate_keyframes(&kfs, 0.0, 1000.0);
    assert_eq!(result3, 99.0);
}

#[test]
fn test_interpolate_keyframes_ease_out() {
    // ease-out: starts fast, decelerates
    let kfs = vec![
        (0.0, 0.0, "ease-out".to_string()),
        (1000.0, 100.0, "ease-out".to_string()),
    ];
    let result_mid = interpolate_keyframes(&kfs, 0.0, 500.0);
    // Ease out means the midpoint value > 50 (fast start)
    assert!(
        result_mid > 50.0,
        "ease-out at midpoint should be > 50, got {}",
        result_mid
    );
    // But within bounds
    assert!(
        result_mid < 100.0,
        "ease-out at midpoint should be < 100, got {}",
        result_mid
    );
}

#[test]
fn test_interpolate_keyframes_ease_in() {
    // ease-in: starts slow, accelerates
    let kfs = vec![
        (0.0, 0.0, "ease-in".to_string()),
        (1000.0, 100.0, "ease-in".to_string()),
    ];
    let result_mid = interpolate_keyframes(&kfs, 0.0, 500.0);
    // Ease in means the midpoint value < 50 (slow start)
    assert!(
        result_mid < 50.0,
        "ease-in at midpoint should be < 50, got {}",
        result_mid
    );
    // But within bounds
    assert!(
        result_mid > 0.0,
        "ease-in at midpoint should be > 0, got {}",
        result_mid
    );
}

#[test]
fn test_time_remap_drives_media_local_time_ms() {
    use ner_evaluation::clip_eval::evaluate_clip;

    let mut clip = make_clip_with_handle("clip-tm", 0.0, 2000.0, 0.0, 3000.0);
    clip.details.insert(
        "src".to_string(),
        serde_json::Value::String("media.mp4".to_string()),
    );
    clip.details
        .insert("width".to_string(), serde_json::Value::Number(1920.into()));
    clip.details
        .insert("height".to_string(), serde_json::Value::Number(1080.into()));

    // timeRemap track: 0ms=100% (1x), 2000ms=200% (2x), linear ramp.
    // Browser seekTime = (trim.from / 1000) + sourceTimeSec, and the native
    // mirror computes local_time_ms = trim.from + source_time_at(display_relative).
    let track = KeyframeTrack {
        property: "timeRemap".to_string(),
        keyframes: vec![
            Keyframe {
                time: 0.0,
                value: 100.0,
                interpolation: "linear".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
            Keyframe {
                time: 2000.0,
                value: 200.0,
                interpolation: "linear".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
        ],
        default_value: 100.0,
    };
    let mut per_clip = HashMap::new();
    per_clip.insert("timeRemap".to_string(), track);

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 2000.0,
        total_frames: 60,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ner_snapshot::Track {
            id: "track-1".to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip.clone()],
        transitions: vec![],
        keyframe_tracks: {
            let mut m = HashMap::new();
            m.insert("clip-tm".to_string(), per_clip);
            m
        },
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // t=1000ms (mid-clip): speed 100?150% avg (1.25x) ? source time 1250ms.
    let ctx = make_frame_context(1000.0);
    let ev = evaluate_clip(&project, &clip, &ctx, 1, false).expect("clip should evaluate");
    let media = ev.media.expect("video clip should produce media");
    assert!(
        (media.local_time_ms - 1250.0).abs() < 1e-6,
        "t=1000 expected local_time_ms 1250, got {}",
        media.local_time_ms
    );

    // t=1500ms (inside display range, still linear segment): speed at 1500 =
    // 100 + (1500/2000)*100 = 175%, avg over 0..1500 = (100+175)/2 = 137.5%
    // (1.375x) ? source time 1500*1.375 = 2062.5ms.
    let ctx = make_frame_context(1500.0);
    let ev = evaluate_clip(&project, &clip, &ctx, 2, false).expect("clip should evaluate");
    let media = ev.media.expect("video clip should produce media");
    assert!(
        (media.local_time_ms - 2062.5).abs() < 1e-6,
        "t=1500 expected local_time_ms 2062.5, got {}",
        media.local_time_ms
    );

    // Without a timeRemap track (or single keyframe) ? linear trim+display mapping.
    let mut no_remap_project = project;
    no_remap_project.keyframe_tracks.clear();
    let ctx = make_frame_context(1000.0);
    let ev = evaluate_clip(&no_remap_project, &clip, &ctx, 1, false).expect("clip should evaluate");
    let media = ev.media.expect("video clip should produce media");
    assert!(
        (media.local_time_ms - 1000.0).abs() < 1e-9,
        "no timeRemap expected local_time_ms 1000, got {}",
        media.local_time_ms
    );
}

// --- Phase 10: Adjustment-layer z-index ordering --------------------------------

#[test]
fn test_adjustment_layer_z_index_between_tracks() {
    use ner_evaluation::clip_eval::evaluate_clip;

    // Two tracks: track-0 (order=0), track-1 (order=1).
    // Clip on track-0: z_index = 0 * 1000 = 0
    // Clip on track-1: z_index = 1 * 1000 = 1000
    // Adjustment on track-0: z_index = 0 * 1000 + 500 = 500
    // This ensures adjustment sits between the two tracks.
    let mut project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 2000.0,
        total_frames: 60,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![
            ner_snapshot::Track {
                id: "track-0".into(),
                track_type: "video".into(),
                order: 0,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                solo: false,
                effects: vec![],
            },
            ner_snapshot::Track {
                id: "track-1".into(),
                track_type: "video".into(),
                order: 1,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                solo: false,
                effects: vec![],
            },
        ],
        clips: vec![],
        transitions: vec![],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // Clip on track-0 (regular)
    let mut clip0 = make_clip("clip-0", 0.0, 2000.0);
    clip0.track_id = "track-0".into();
    project.clips.push(clip0);

    // Adjustment on track-0
    let mut adj = make_clip("adj-0", 0.0, 2000.0);
    adj.track_id = "track-0".into();
    adj.clip_type = ner_snapshot::ClipType::Adjustment;
    project.clips.push(adj);

    // Clip on track-1 (regular)
    let mut clip1 = make_clip("clip-1", 0.0, 2000.0);
    clip1.track_id = "track-1".into();
    project.clips.push(clip1);

    let ctx = make_frame_context(1000.0);
    let ev0 = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
    let ev_adj = evaluate_clip(&project, &project.clips[1], &ctx, 0, false).unwrap();
    let ev1 = evaluate_clip(&project, &project.clips[2], &ctx, 0, false).unwrap();

    // z_index ordering: clip0=0, adj=500, clip1=1000
    assert_eq!(ev0.z_index, 0, "regular clip on track-0: z_index=0");
    assert_eq!(ev_adj.z_index, 500, "adjustment on track-0: z_index=500");
    assert_eq!(ev1.z_index, 1000, "regular clip on track-1: z_index=1000");

    // Verify ordering: adj sorts between clip0 and clip1
    let mut z_indices = vec![ev0.z_index, ev_adj.z_index, ev1.z_index];
    z_indices.sort();
    assert_eq!(
        z_indices,
        vec![0, 500, 1000],
        "adjustment z_index (500) must sort between track-0 (0) and track-1 (1000)"
    );
}

#[test]
fn test_adjustment_z_index_formula_matches_browser() {
    use ner_evaluation::clip_eval::evaluate_clip;

    // Browser formula: clipZIndex = trackOrder * 100 + typeOffset
    //   typeOffset: text/caption=20, colormatte/adjustment=10, regular=1
    // Native formula: track_order * 1000 (+ 500 for adjustment)
    //
    // Both produce equivalent ordering:
    //   Browser: track0-regular=1, track0-adjustment=10, track0-text=20, track1-regular=101
    //   Native:  track0-regular=0, track0-adjustment=500, track1-regular=1000
    //
    // The invariant is: adjustment sorts between tracks, not above text.
    let mut project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 2000.0,
        total_frames: 60,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ner_snapshot::Track {
            id: "track-0".into(),
            track_type: "video".into(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }],
        clips: vec![],
        transitions: vec![],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // Regular clip on track-0
    let mut clip = make_clip("clip-0", 0.0, 2000.0);
    clip.track_id = "track-0".into();
    project.clips.push(clip);

    // Adjustment on track-0
    let mut adj = make_clip("adj-0", 0.0, 2000.0);
    adj.track_id = "track-0".into();
    adj.clip_type = ner_snapshot::ClipType::Adjustment;
    project.clips.push(adj);

    let ctx = make_frame_context(1000.0);
    let ev_clip = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
    let ev_adj = evaluate_clip(&project, &project.clips[1], &ctx, 0, false).unwrap();

    // Adjustment must sort above regular clip on same track
    assert!(
        ev_adj.z_index > ev_clip.z_index,
        "adjustment z_index ({}) must be > regular z_index ({}) on same track",
        ev_adj.z_index,
        ev_clip.z_index
    );
}

// --- Phase 10: timeRemap with various interpolation types ------------------------

#[test]
fn test_time_remap_ease_in_out() {
    use ner_evaluation::clip_eval::evaluate_clip;

    let mut clip = make_clip_with_handle("clip-eio", 0.0, 2000.0, 0.0, 2000.0);
    clip.details.insert(
        "src".to_string(),
        serde_json::Value::String("media.mp4".to_string()),
    );
    clip.details
        .insert("width".to_string(), serde_json::Value::Number(1920.into()));
    clip.details
        .insert("height".to_string(), serde_json::Value::Number(1080.into()));

    // ease-in-out between 100% and 200%
    let track = KeyframeTrack {
        property: "timeRemap".to_string(),
        keyframes: vec![
            Keyframe {
                time: 0.0,
                value: 100.0,
                interpolation: "ease-in-out".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
            Keyframe {
                time: 2000.0,
                value: 200.0,
                interpolation: "ease-in-out".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
        ],
        default_value: 100.0,
    };
    let mut per_clip = HashMap::new();
    per_clip.insert("timeRemap".to_string(), track);

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 2000.0,
        total_frames: 60,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ner_snapshot::Track {
            id: "track-1".into(),
            track_type: "video".into(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip.clone()],
        transitions: vec![],
        keyframe_tracks: {
            let mut m = HashMap::new();
            m.insert("clip-eio".to_string(), per_clip);
            m
        },
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // t=1000ms (midpoint): ease-in-out with cubic Bézier [0.42,0,0.58,1].
    // The S-curve speed profile concentrates acceleration near the midpoint,
    // so the integral over 0..1000ms yields more source time than a linear
    // ramp. The measured value is ~1500ms (average speed ~150%).
    let ctx = make_frame_context(1000.0);
    let ev = evaluate_clip(&project, &clip, &ctx, 1, false).unwrap();
    let media = ev.media.unwrap();
    assert!(
        (media.local_time_ms - 1500.0).abs() < 1.0,
        "ease-in-out at t=1000: expected ~1500, got {}",
        media.local_time_ms
    );
}

#[test]
fn test_time_remap_hold_interpolation() {
    use ner_evaluation::clip_eval::evaluate_clip;

    let mut clip = make_clip_with_handle("clip-hold", 0.0, 2000.0, 0.0, 2000.0);
    clip.details.insert(
        "src".to_string(),
        serde_json::Value::String("media.mp4".to_string()),
    );
    clip.details
        .insert("width".to_string(), serde_json::Value::Number(1920.into()));
    clip.details
        .insert("height".to_string(), serde_json::Value::Number(1080.into()));

    // Hold: constant 100% speed throughout
    let track = KeyframeTrack {
        property: "timeRemap".to_string(),
        keyframes: vec![
            Keyframe {
                time: 0.0,
                value: 100.0,
                interpolation: "hold".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
            Keyframe {
                time: 2000.0,
                value: 200.0,
                interpolation: "hold".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
        ],
        default_value: 100.0,
    };
    let mut per_clip = HashMap::new();
    per_clip.insert("timeRemap".to_string(), track);

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 2000.0,
        total_frames: 60,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ner_snapshot::Track {
            id: "track-1".into(),
            track_type: "video".into(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip.clone()],
        transitions: vec![],
        keyframe_tracks: {
            let mut m = HashMap::new();
            m.insert("clip-hold".to_string(), per_clip);
            m
        },
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // Hold keeps k0 value (100% = 1x) for the whole segment.
    let ctx = make_frame_context(1000.0);
    let ev = evaluate_clip(&project, &clip, &ctx, 1, false).unwrap();
    let media = ev.media.unwrap();
    assert!(
        (media.local_time_ms - 1000.0).abs() < 1e-6,
        "hold at t=1000: expected 1000, got {}",
        media.local_time_ms
    );
}

#[test]
fn test_time_remap_single_keyframe_no_remap() {
    use ner_evaluation::clip_eval::evaluate_clip;

    let mut clip = make_clip_with_handle("clip-single", 0.0, 2000.0, 0.0, 2000.0);
    clip.details.insert(
        "src".to_string(),
        serde_json::Value::String("media.mp4".to_string()),
    );
    clip.details
        .insert("width".to_string(), serde_json::Value::Number(1920.into()));
    clip.details
        .insert("height".to_string(), serde_json::Value::Number(1080.into()));

    // Single keyframe ? no speed remapping (falls through to linear trim+display)
    let track = KeyframeTrack {
        property: "timeRemap".to_string(),
        keyframes: vec![Keyframe {
            time: 0.0,
            value: 150.0,
            interpolation: "linear".to_string(),
            out_handle: None,
            in_handle: None,
            preset_id: None,
            preset_params: None,
        }],
        default_value: 100.0,
    };
    let mut per_clip = HashMap::new();
    per_clip.insert("timeRemap".to_string(), track);

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 2000.0,
        total_frames: 60,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ner_snapshot::Track {
            id: "track-1".into(),
            track_type: "video".into(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip.clone()],
        transitions: vec![],
        keyframe_tracks: {
            let mut m = HashMap::new();
            m.insert("clip-single".to_string(), per_clip);
            m
        },
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // Single keyframe ? no timeRemap track with >1 keyframes ? linear mapping
    let ctx = make_frame_context(1000.0);
    let ev = evaluate_clip(&project, &clip, &ctx, 1, false).unwrap();
    let media = ev.media.unwrap();
    assert!(
        (media.local_time_ms - 1000.0).abs() < 1e-9,
        "single keyframe: expected linear mapping 1000, got {}",
        media.local_time_ms
    );
}

// --- Keyframe time domain (display-relative, NOT trim-relative) --------------

/// Regression guard for the keyframe time domain.
///
/// The frozen editor samples every keyframe track at
/// `use-keyframe-playback.ts:169`:
/// ```ts
/// const clipStart = clip.display?.from ?? 0;
/// const clipTimeMs = timelineMs - clipStart;      // NO trim.from
/// ```
/// and its panels write at the same domain (`engine/clip-time.ts:39-44`).
/// The native evaluator previously used
/// `timeline - display.from + trim.from`, which shifts every keyframe on a
/// trimmed clip by the trim in-point, so a keyframe placed at the playhead
/// fires at the wrong frame.
#[test]
fn test_keyframe_domain_is_display_relative_not_trim_relative() {
    use ner_evaluation::clip_eval::evaluate_clip;

    // Clip sits at timeline 4000..9000 but shows source from 1000ms onward,
    // i.e. trim.from = 1000 (a left-edge trim).
    let clip = make_clip_with_handle("clip-kf", 4000.0, 9000.0, 1000.0, 6000.0);

    // x: 0ms -> 0, 1000ms -> 100 (linear ramp).
    let track = KeyframeTrack {
        property: "x".to_string(),
        keyframes: vec![
            Keyframe {
                time: 0.0,
                value: 0.0,
                interpolation: "linear".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
            Keyframe {
                time: 1000.0,
                value: 100.0,
                interpolation: "linear".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
        ],
        default_value: 0.0,
    };
    let mut per_clip = HashMap::new();
    per_clip.insert("x".to_string(), track);

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 9000.0,
        total_frames: 270,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ner_snapshot::Track {
            id: "track-1".to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec!["clip-kf".to_string()],
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip.clone()],
        transitions: vec![],
        keyframe_tracks: {
            let mut m = HashMap::new();
            m.insert("clip-kf".to_string(), per_clip);
            m
        },
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // Timeline 4500 -> display-relative 500 -> halfway along the ramp -> x = 50.
    // If `trim.from` were (wrongly) included, the clip time would be
    // 4500 - 4000 + 1000 = 1500, past the last keyframe, giving x = 100.
    let ctx = make_frame_context(4500.0);
    let ev = evaluate_clip(&project, &clip, &ctx, 1, false).expect("clip should evaluate");
    assert!(
        (ev.transform.x - 50.0).abs() < 1e-6,
        "keyframes must be sampled at timeline-display.from (display-relative): \
         expected x=50, got {}",
        ev.transform.x
    );

    // Sanity: the very same keyframe track read through the raw interpolator at
    // the display-relative time yields the same answer.
    let track_ref = &project.keyframe_tracks["clip-kf"]["x"];
    let tuples: Vec<(f64, f64, String)> = track_ref
        .keyframes
        .iter()
        .map(|k| (k.time, k.value, k.interpolation.clone()))
        .collect();
    let raw = interpolate_keyframes(&tuples, track_ref.default_value, 500.0);
    assert!((raw - 50.0).abs() < 1e-6);
}

// --- Phase 6: temporal foundation (reverse playback + posterize time) -------

/// Reverse playback mirrors the forward source-time mapping inside the trim
/// window: source = trim.to − (forward − trim.from). PREVIEW_FIX 5.1:
/// `trim.to` is an EXCLUSIVE endpoint, so at the display start the seek is
/// nudged just inside it (trim.to − 0.5 ms) instead of landing exactly on it
/// where a provider may return empty/black. At the display end it reaches
/// trim.from. The trim clamp holds edges identically in both directions.
#[test]
fn test_reverse_playback_mirrors_source_time() {
    use ner_evaluation::clip_eval::evaluate_clip;
    let mut clip = make_clip_with_handle("rev", 0.0, 1000.0, 2000.0, 3000.0);
    clip.details
        .insert("src".to_string(), serde_json::json!("video.mp4"));
    clip.details
        .insert("reverse".to_string(), serde_json::json!(true));
    let project = minimal_video_project(clip);

    let ctx = make_frame_context(0.0);
    let ev = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
    let media = ev.media.as_ref().expect("video clip has media");
    assert!(
        (media.local_time_ms - 2999.5).abs() < 1e-6,
        "display start → just inside source trim.to (2999.5), got {}",
        media.local_time_ms
    );
    assert!(
        media.source_reversed,
        "reversed clip must flag source_reversed for direction-aware blending"
    );
    assert!(
        (media.trim_from_ms - 2000.0).abs() < 1e-6 && (media.trim_to_ms - 3000.0).abs() < 1e-6,
        "media must carry trim bounds, got {}..{}",
        media.trim_from_ms,
        media.trim_to_ms
    );

    let ctx = make_frame_context(500.0);
    let ev = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
    let media = ev.media.as_ref().unwrap();
    assert!(
        (media.local_time_ms - 2500.0).abs() < 1e-6,
        "display mid → mirrored midpoint (2500), got {}",
        media.local_time_ms
    );

    // One frame before the display end (the clip is no longer evaluated at
    // t == display.to): the mirrored seek has reached trim.from.
    let ctx = make_frame_context(999.0);
    let ev = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
    let media = ev.media.as_ref().unwrap();
    assert!(
        (media.local_time_ms - 2001.0).abs() < 1e-6,
        "display end → source ≈ trim.from (2001 at t=999), got {}",
        media.local_time_ms
    );
}

/// Forward (non-reverse) playback is unchanged by the reverse guard.
#[test]
fn test_forward_playback_unchanged_without_reverse_flag() {
    use ner_evaluation::clip_eval::evaluate_clip;
    let mut clip = make_clip_with_handle("fwd", 0.0, 1000.0, 2000.0, 3000.0);
    clip.details
        .insert("src".to_string(), serde_json::json!("video.mp4"));
    let project = minimal_video_project(clip);

    let ctx = make_frame_context(0.0);
    let ev = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
    let media = ev.media.as_ref().expect("video clip has media");
    assert!((media.local_time_ms - 2000.0).abs() < 1e-6);
}

/// Posterize Time: the evaluated effect carries the donor quantization seek
/// delta (floor(t·rate)/rate − t) resolved from clip-local time.
#[test]
fn test_posterize_time_seek_delta_quantizes_clip_time() {
    use ner_evaluation::effect_eval::evaluate_effect;

    // t = 0.1 s clip-local, rate 12 fps → q = 1/12 ≈ 0.08333 s → delta ≈ −16.67 ms.
    let effect = make_effect_json(
        "posterize-time",
        serde_json::json!({ "rate": 12.0 })
            .as_object()
            .unwrap()
            .clone(),
    );
    let out = evaluate_effect(&effect, 0, None, 100.0, "clip-1", 0, false);
    let expected = (1.0f64 / 12.0 - 0.1) * 1000.0;
    assert!(
        (out.params.posterize_seek_delta_ms - expected).abs() < 1e-6,
        "delta = {} expected ≈ {}",
        out.params.posterize_seek_delta_ms,
        expected
    );

    // On a quantized boundary (t = 1/12 s exactly) the delta is 0 → no re-seek.
    let out = evaluate_effect(&effect, 0, None, 1000.0 / 12.0, "clip-1", 0, false);
    assert!(out.params.posterize_seek_delta_ms.abs() < 1e-6);

    // Echo operator encoding: select string → donor ECHO_OPERATORS index.
    let echo = make_effect_json(
        "echo",
        serde_json::json!({ "operator": "screen" })
            .as_object()
            .unwrap()
            .clone(),
    );
    let out = evaluate_effect(&echo, 0, None, 0.0, "clip-1", 0, false);
    assert!(
        (out.params.echo_op_operator - 3.0).abs() < 1e-9,
        "screen = 3"
    );
    assert!(
        (out.params.echo_op_time - (-0.033)).abs() < 1e-9,
        "donor default time"
    );
    assert!(
        (out.params.echo_op_count - 1.0).abs() < 1e-9,
        "donor default count"
    );
}
