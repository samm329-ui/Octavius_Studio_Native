use super::*;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use ner_renderer::{fonts::build_font_store, fonts::used_families_for, FontStore, RenderedFrame};
use octavius_core::model::*;

/// The warm queue is produced once per rendered clip and drained by a
/// background thread, so its contract is about not flooding: identical
/// requests collapse, distinct ones queue, and an over-long queue drops
/// its oldest (a warm for a frame already presented is worthless).
#[test]
fn warm_request_queue_dedupes_drains_and_stays_bounded() {
    let queue = WarmRequestQueue::new();
    // Same source + ~same time: one entry (the render loop issues these
    // every frame; without the dedup the queue would be all repeats of
    // the frame being decoded right now).
    queue.push("clip-a.mp4", 1000.0);
    queue.push("clip-a.mp4", 1000.0);
    assert_eq!(queue.pending_len(), 1);
    // A distinct frame of the same source queues.
    queue.push("clip-a.mp4", 1200.0);
    // A distinct source queues.
    queue.push("clip-b.mp4", 1000.0);
    assert_eq!(queue.pending_len(), 3);

    let mut drained: Vec<(String, f64)> = Vec::new();
    queue.drain_into(&mut drained);
    assert_eq!(drained.len(), 3, "drain moves every pending request");
    assert_eq!(queue.pending_len(), 0, "drain clears the queue");

    // Bounded: the oldest entries go first when the queue overflows.
    for i in 0..(WARM_QUEUE_LIMIT + 20) {
        queue.push("flood.mp4", 5000.0 + (i as f64) * 200.0);
    }
    assert!(
        queue.pending_len() <= WARM_QUEUE_LIMIT,
        "queue must stay bounded, got {}",
        queue.pending_len(),
    );
}

/// Monitor contexts (still + live) carry the export-parity font measurer
/// (`monitor_frame_context`), never the heuristic fallback: the same
/// shared project state must wrap and lay out text identically in preview
/// and export (the wrap-width divergence's sister bug).
#[test]
fn monitor_frame_context_uses_font_store_measurer_not_heuristic() {
    use ner_evaluation::text_renderer::fallback_font_bytes;
    use ner_evaluation::types::HeuristicTextMeasurer;
    use ner_evaluation::types::TextMeasurer;

    let mut store = FontStore::new();
    store.load_font("inter", 400, "regular", fallback_font_bytes().to_vec());
    let store = Arc::new(store);
    let ctx = monitor_frame_context(64, 36, 30.0, 1000.0, &store);
    let measurer = ctx.measurer.expect("monitor ctx must carry a measurer");
    // The font-backed measurer resolves "inter": its advance widths for
    // "MMM" differ from the heuristic (chars * fontSize * 0.6 = 0.6 * 48
    // * 3 = 86.4).
    let measured = measurer.measure("MMM", 48.0, 400, "inter");
    let heuristic = HeuristicTextMeasurer.measure("MMM", 48.0, 400, "inter");
    assert_ne!(
        measured, heuristic,
        "measurer must be the font store, not the heuristic fallback"
    );
    // The store itself agrees (same ab_glyph advance widths).
    assert_eq!(measured, store.measure("MMM", 48.0, 400, "inter"));
}

fn project_with_clip() -> Project {
    let mut p = create_empty_project("n5");
    // Start from a clean lane stack. `create_empty_project` is the TS
    // `createEmptyProject` contract and therefore ships a cold-open V1/A1
    // pair; this fixture wants a single explicit lane, and the pair also
    // ties with the fixture's track on `order` (both 0), which would make
    // the `tracks.sort_by_key(order)` below depend on HashMap iteration
    // order. Clearing both the map and the sequence membership keeps the
    // fixture deterministic and TS-valid.
    p.tracks.clear();
    for seq in p.sequences.values_mut() {
        seq.track_ids.clear();
    }
    p.tracks.insert(
        "v1".to_string(),
        Track {
            id: "v1".to_string(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".to_string(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["c1".to_string()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
    // Phase 4 D5 fixture repair: register the lane on the root sequence.
    // Content-end/duration selectors are root-track scoped; an unregistered
    // track modeled the pre-D5 scan-all-clips world and yields contentEnd 0.
    {
        let root_id = p.root_sequence_id.clone();
        if let Some(seq) = p.sequences.get_mut(&root_id) {
            seq.track_ids = vec!["v1".to_string()];
        }
    }
    p.clips.insert(
        "c1".to_string(),
        Clip {
            id: "c1".to_string(),
            clip_type: ClipType::ColorMatte,
            track_id: "v1".to_string(),
            asset_id: None,
            name: "matte".to_string(),
            display: TimeRange {
                from: 1000.0,
                to: 3000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 2000.0,
            },
            transform: Default::default(),
            details: serde_json::json!({"color": "#ff0000"}),
            applied_effects: Vec::new(),
            effect_ids: Vec::new(),
            keyframe_ids: Vec::new(),
            metadata: None,
            link_group_id: None,
            is_rotoscope_subject: false,
            rotoscope_source_track_id: None,
            rotoscope_matte_set_id: None,
            rotoscope_matte_version: None,
            rotoscope_matte_quality: None,
            label: None,
            is_merged: false,
            merged_clip_data: None,
            source_fps: None,
            source_duration: None,
            insertion_in: None,
            insertion_out: None,
        },
    );
    p
}

/// `ProjectState::fps` IS `scene_fps(project)` — the invariant the native
/// preview's project→state hoist depends on.
///
/// The preview renders from a cached `ProjectState` instead of re-deriving
/// it per frame, so the scene fps now arrives as `state.fps`. That is only
/// behaviour-preserving while `project_to_state` assigns exactly what
/// `scene_fps` returns. The cases that matter are the ones where the two
/// plausible fps readers disagree: a root fps of `0` (or negative) falls back
/// to `30.0` in `scene_fps`, and a root fps above `120` is passed through
/// unchanged — whereas the transport's `select_fps(..).clamp(1.0, 120.0)`
/// would report `1.0` and `120.0` for the same projects.
#[test]
fn project_state_fps_is_scene_fps_for_every_root_fps() {
    for (root_fps, expected) in [
        (30.0_f64, 30.0_f64),
        (24.0, 24.0),
        (60.0, 60.0),
        (0.0, DEFAULT_FPS),
        (-1.0, DEFAULT_FPS),
        (240.0, 240.0),
    ] {
        let mut p = project_with_clip();
        let root = p.root_sequence_id.clone();
        p.sequences
            .get_mut(&root)
            .expect("root sequence exists")
            .fps = root_fps;
        let expected_fps = scene_fps(&p);
        assert_eq!(
            expected_fps, expected,
            "scene_fps fallback for root fps {root_fps}"
        );
        assert_eq!(
            project_to_state(&p).fps,
            expected_fps,
            "ProjectState::fps must equal scene_fps for root fps {root_fps}"
        );
    }
}

/// A project with no root sequence resolves to the default through BOTH
/// readers, so the "missing sequence" case is not a divergence.
#[test]
fn project_state_fps_falls_back_when_the_root_sequence_is_missing() {
    let mut p = project_with_clip();
    p.root_sequence_id = "does-not-exist".to_string();
    assert_eq!(scene_fps(&p), DEFAULT_FPS);
    assert_eq!(project_to_state(&p).fps, DEFAULT_FPS);
}

/// THE WARM POLICY MUST COVER THE CURRENT POSITION AND THE INCOMING
/// SIDE OF A TRANSITION.
///
/// This is the transition that "never happens", pinned as a policy:
///
/// 1. The CURRENT source position is warmed (not only the frames ahead).
///    A child opened one frame AHEAD of the request can never produce the
///    requested frame, so the incoming layer of a blend stayed empty for
///    the whole first half of the window.
/// 2. The INCOMING clip's own cursor is warmed BEFORE the window opens.
///    The incoming clip is invisible until the window starts, so nothing
///    else ever warmed it — and at the window's first tick the decoder
///    had no frame for it.
#[test]
fn the_warm_policy_covers_the_current_position_and_the_incoming_side() {
    use octavius_core::model::{
        Transition, TransitionAlignment, TransitionEasing, TransitionHandles, TransitionPlacement,
    };

    struct WarmProbe;
    impl ner_decoder::FrameProvider for WarmProbe {
        fn dimensions(&self) -> (u32, u32) {
            (64, 36)
        }
        fn get_frame(&self, time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
            Ok(ner_decoder::VideoFrame {
                width: 64,
                height: 36,
                data: vec![0; 64 * 36 * 4],
                pts_ms: time_ms,
                synthetic: false,
            })
        }
    }

    let mut p = create_empty_project("warm-policy");
    p.tracks.clear();
    for seq in p.sequences.values_mut() {
        seq.track_ids.clear();
    }
    p.tracks.insert(
        "v1".to_string(),
        Track {
            id: "v1".to_string(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".to_string(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["a".to_string(), "b".to_string()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
    let video = |id: &str, from: f64, to: f64| Clip {
        id: id.to_string(),
        clip_type: ClipType::Video,
        track_id: "v1".to_string(),
        asset_id: None,
        name: id.to_string(),
        display: TimeRange { from, to },
        trim: TimeRange {
            from: 0.0,
            to: to - from,
        },
        transform: Default::default(),
        details: serde_json::json!({"src": format!("{id}.mp4")}),
        applied_effects: Vec::new(),
        effect_ids: Vec::new(),
        keyframe_ids: Vec::new(),
        metadata: None,
        link_group_id: None,
        is_rotoscope_subject: false,
        rotoscope_source_track_id: None,
        rotoscope_matte_set_id: None,
        rotoscope_matte_version: None,
        rotoscope_matte_quality: None,
        label: None,
        is_merged: false,
        merged_clip_data: None,
        source_fps: None,
        source_duration: None,
        insertion_in: None,
        insertion_out: None,
    };
    p.clips.insert("a".to_string(), video("a", 0.0, 1000.0));
    p.clips.insert("b".to_string(), video("b", 1000.0, 2000.0));
    p.transitions.insert(
        "t1".to_string(),
        Transition {
            id: "t1".to_string(),
            kind: "additive-dissolve".to_string(),
            outgoing_clip_id: "a".to_string(),
            incoming_clip_id: Some("b".to_string()),
            placement: TransitionPlacement::Between,
            duration_ms: 500.0,
            alignment: TransitionAlignment::Center,
            easing: TransitionEasing::Linear,
            params: Default::default(),
            reverse: false,
            handles: TransitionHandles {
                left_available_ms: 500.0,
                right_available_ms: 500.0,
                warning: false,
            },
        },
    );

    let state = project_to_state(&p);
    let key_a = ner_evaluation::types::provider_key_for("a.mp4", "a");
    let key_b = ner_evaluation::types::provider_key_for("b.mp4", "b");
    let probe: Arc<dyn ner_decoder::FrameProvider> = Arc::new(WarmProbe);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> =
        HashMap::from([(key_a.clone(), probe.clone()), (key_b.clone(), probe)]);

    // One frame BEFORE the transition window opens (the window is
    // [750, 1250] for a centred 500 ms transition at the 1000 ms cut).
    let time_ms = 700.0;
    let frame = evaluate_scene(&p, time_ms);
    let targets = decode_warm_targets(&frame, &state, &providers, time_ms, 30.0);

    assert!(
        targets
            .iter()
            .any(|(key, at)| key == &key_a && (*at - time_ms).abs() < 0.001),
        "the CURRENT source position must be warmed, got {targets:?}"
    );
    assert!(
        targets
            .iter()
            .any(|(key, at)| key == &key_b && at.abs() < 0.001),
        "the INCOMING clip's first source frame must be warmed before the \
             window opens, got {targets:?}"
    );
}

/// The variant-warm selection (Task 3) is project-driven and bounded: an
/// effect-bearing clip contributes its start, a transition contributes
/// its midpoint, and the total never exceeds the cap.
#[test]
fn representative_warm_times_cover_effects_and_transition_midpoints() {
    use octavius_core::model::{
        Transition, TransitionAlignment, TransitionEasing, TransitionHandles, TransitionPlacement,
    };
    let mut p = create_empty_project("warm-times");
    let video = |id: &str, from: f64, to: f64, effects: Vec<AppliedEffect>| Clip {
        id: id.to_string(),
        clip_type: ClipType::Video,
        track_id: "v1".to_string(),
        asset_id: None,
        name: id.to_string(),
        display: TimeRange { from, to },
        trim: TimeRange {
            from: 0.0,
            to: to - from,
        },
        transform: Default::default(),
        details: serde_json::json!({"src": format!("{id}.mp4")}),
        applied_effects: effects,
        effect_ids: Vec::new(),
        keyframe_ids: Vec::new(),
        metadata: None,
        link_group_id: None,
        is_rotoscope_subject: false,
        rotoscope_source_track_id: None,
        rotoscope_matte_set_id: None,
        rotoscope_matte_version: None,
        rotoscope_matte_quality: None,
        label: None,
        is_merged: false,
        merged_clip_data: None,
        source_fps: None,
        source_duration: None,
        insertion_in: None,
        insertion_out: None,
    };
    let effect = AppliedEffect {
        id: "fx1".to_string(),
        kind: "brightness".to_string(),
        params: serde_json::json!({}),
        enabled: true,
    };
    p.clips
        .insert("a".to_string(), video("a", 0.0, 2000.0, vec![effect]));
    p.clips
        .insert("b".to_string(), video("b", 2000.0, 4000.0, Vec::new()));
    p.transitions.insert(
        "t1".to_string(),
        Transition {
            id: "t1".to_string(),
            kind: "additive-dissolve".to_string(),
            outgoing_clip_id: "a".to_string(),
            incoming_clip_id: Some("b".to_string()),
            placement: TransitionPlacement::Between,
            duration_ms: 500.0,
            alignment: TransitionAlignment::Center,
            easing: TransitionEasing::Linear,
            params: Default::default(),
            reverse: false,
            handles: TransitionHandles {
                left_available_ms: 500.0,
                right_available_ms: 500.0,
                warning: false,
            },
        },
    );
    // 30 fps: clip-a start + one frame, clip-b has no effects (only the
    // first-frame base time), transition midpoint at 2000.
    let times = representative_warm_times(&p, 30.0);
    assert!(
        times.iter().any(|t| (*t - 33.333).abs() < 1.0),
        "effect clip start warms its effect pipelines, got {times:?}"
    );
    assert!(
        times.iter().any(|t| (*t - 2000.0).abs() < 1.0),
        "transition midpoint warms its transition pipeline, got {times:?}"
    );
    assert!(
        times.len() <= MAX_VARIANT_WARM_RENDERS,
        "warm selection stays bounded, got {times:?}"
    );
    let mut sorted = times.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(times, sorted, "warm times render in timeline order");
}

#[test]
fn duration_matches_player_computed_duration() {
    let p = project_with_clip();
    // Phase 4 D5 Option A: effective = max(stored 10000, contentEnd 3000).
    assert_eq!(computed_duration_ms(&p), 10_000.0);
    assert_eq!(natural_end_ms(&p), 3000.0);
    let empty = create_empty_project("empty");
    assert_eq!(natural_end_ms(&empty), 0.0);
    assert_eq!(computed_duration_ms(&empty), DEFAULT_DURATION_MS);
}

#[test]
fn bridge_maps_sequence_track_clip_like_live_input() {
    let p = project_with_clip();
    let s = project_to_state(&p);
    // TS `createEmptyProject` (engine-core.ts:499) is portrait 1080x1920.
    assert_eq!((s.width, s.height), (1080, 1920));
    assert_eq!(s.fps, 30.0);
    assert_eq!(s.duration_ms, 10_000.0); // D5 effective duration (stored wins)
    assert_eq!(s.tracks.len(), 1);
    assert_eq!(s.tracks[0].track_type, "video");
    assert_eq!(s.clips.len(), 1);
    assert_eq!(s.clips[0].display.from, 1000.0);
    assert_eq!(s.clips[0].colormatte_color, Some([255, 0, 0, 255]));
}

#[test]
fn active_clips_use_half_open_window_sorted_by_from() {
    let p = project_with_clip();
    assert!(active_clips_at(&p, 999.0).is_empty());
    let at = active_clips_at(&p, 1000.0);
    assert_eq!(at.len(), 1);
    assert_eq!(at[0].clip_id, "c1");
    assert_eq!(at[0].local_ms, 0.0);
    assert_eq!(at[0].source_ms, 0.0);
    assert!(active_clips_at(&p, 3000.0).is_empty());
    let mid = active_clips_at(&p, 2000.0);
    assert_eq!(mid[0].local_ms, 1000.0);
}

#[test]
fn scalar_rate_inversion_mirrors_media_playhead() {
    let mut p = project_with_clip();
    let c = p.clips.get_mut("c1").unwrap();
    c.details = serde_json::json!({"playbackRate": 2.0});
    let at = active_clips_at(&p, 2000.0);
    assert_eq!(at[0].effective_rate, 2.0);
    assert_eq!(at[0].source_ms, 2000.0);
}

#[test]
fn evaluate_scene_finds_clip_with_effects_and_background() {
    let p = project_with_clip();
    let frame = evaluate_scene(&p, 2000.0);
    assert_eq!(frame.clips.len(), 1);
    assert_eq!(frame.clips[0].clip_id, "c1");
    assert_eq!(frame.background_color, Some([0, 0, 0, 255]));
    let empty = evaluate_scene(&p, 500.0);
    assert!(empty.clips.iter().all(|c| !c.visible));
}

/// Per-effect mask canvas (plan V2 Phase 4): effect-level masks are stored
/// in canvas units, so `snapshot_effects` must canonicalize against the
/// REAL scene canvas — not the 1920x1080 DEFAULT fallback. The default
/// project is portrait 1080x1920, where the two denominators visibly
/// disagree (oval cx=270 → x=0.25 real vs ≈0.14 fallback).
#[test]
fn effect_masks_canonicalize_against_scene_canvas_not_default() {
    let mut p = project_with_clip();
    // Portrait default project canvas (asserted by bridge test above).
    let seq_id = p.root_sequence_id.clone();
    let canvas = p.sequences.get(&seq_id).map(|s| s.canvas).unwrap();
    assert_eq!((canvas.width, canvas.height), (1080, 1920));
    p.clips
        .get_mut("c1")
        .unwrap()
        .applied_effects
        .push(AppliedEffect {
            id: "e1".into(),
            kind: "brightness".into(),
            params: serde_json::json!({
                "effectMasks": { "masks": [{
                    "id": "m1", "enabled": true, "type": "oval",
                    "centerX": 270.0, "centerY": 960.0,
                    "radiusX": 108.0, "radiusY": 192.0
                }]},
            }),
            enabled: true,
        });
    let state = project_to_state(&p);
    let masks = state.clips[0].effects[0].params["effectMasks"]["masks"]
        .as_array()
        .expect("effect masks survive snapshotting");
    assert_eq!(masks.len(), 1);
    let (x, y) = (
        masks[0]["x"].as_f64().unwrap(),
        masks[0]["y"].as_f64().unwrap(),
    );
    assert!(
        (x - 0.25).abs() < 1e-9,
        "x must use scene width 1080 (270/1080), got {x}"
    );
    assert!(
        (y - 0.5).abs() < 1e-9,
        "y must use scene height 1920 (960/1920), got {y}"
    );
}

#[test]
fn render_monitor_produces_colored_pixels() {
    let p = project_with_clip();
    let out = render_monitor(&p, 2000.0, 64, 36).unwrap();
    assert_eq!((out.width, out.height), (64, 36));
    assert_eq!(out.rgba.len(), 64 * 36 * 4);
    // Red matte over black background: red channel dominates.
    let n = 64 * 36;
    let (mut r, mut b) = (0u64, 0u64);
    for px in out.rgba.chunks_exact(4) {
        r += px[0] as u64;
        b += px[2] as u64;
    }
    assert!((r / n as u64) > 200, "red matte must dominate");
    assert!((b / n as u64) < 50, "blue must stay near background");
}

#[test]
fn preview_output_reports_full_canvas_raster_workload() {
    // Formal Phase 2B checkpoint: a 640×360 request is only the output
    // contract. The stages must separately report the internally
    // rasterized canvas so a 4K preview request cannot be mistaken for a
    // 640×360 workload.
    let mut p = project_with_clip();
    for seq in p.sequences.values_mut() {
        seq.canvas.width = 3840;
        seq.canvas.height = 2160;
    }
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let (rendered, stages) =
        render_monitor_with_cached_resources_timed(&p, 2000.0, 640, 360, &providers, &font_store)
            .unwrap();
    assert_eq!((rendered.width, rendered.height), (640, 360));
    assert_eq!(
        (stages.internal_width, stages.internal_height),
        (3840, 2160),
        "the preview output is downsampled after full-canvas rasterization"
    );
}

/// The user's failing shape: a 720×1280 portrait project previewed at
/// 360×640. Half raster must report half internals, return the output
/// size, and SKIP the downsample entirely (`scale_us == 0` — the 4× pixel
/// work simply never happens).
#[test]
fn half_raster_skips_downscale_and_reports_half_internals() {
    let mut p = project_with_clip();
    for seq in p.sequences.values_mut() {
        seq.canvas.width = 720;
        seq.canvas.height = 1280;
    }
    let state = project_to_state(&p);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let Some((rendered, stages)) = render_preview_cancellable_with_state(
        &state,
        scene_fps(&p),
        2000.0,
        360,
        640,
        &providers,
        &font_store,
        &cancel,
        0.5,
    )
    .unwrap() else {
        panic!("half render must complete");
    };
    assert_eq!((rendered.width, rendered.height), (360, 640));
    assert_eq!(
        (stages.internal_width, stages.internal_height),
        (360, 640),
        "half raster must rasterize at the output size, not the canvas"
    );
    assert_eq!(
        stages.scale_us, 0,
        "raster == output must skip the downsample pass"
    );
    // Non-vacuity: the red matte must paint (placement survived scaling).
    let n = 360 * 640;
    let mut r = 0u64;
    for px in rendered.rgba.chunks_exact(4) {
        r += px[0] as u64;
    }
    assert!(
        (r / n as u64) > 200,
        "red matte must dominate the half frame"
    );
}

/// Full-vs-Half parity on the same portrait project: the old path
/// (720×1280 raster → 360×640 downsample) and the new path (360×640
/// raster, no downsample) must agree, and Half must be deterministic.
#[test]
fn half_output_matches_full_output_downscaled_for_matte() {
    let mut p = project_with_clip();
    for seq in p.sequences.values_mut() {
        seq.canvas.width = 720;
        seq.canvas.height = 1280;
    }
    let state = project_to_state(&p);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let render = |scale: f64| {
        render_preview_cancellable_with_state(
            &state,
            scene_fps(&p),
            2000.0,
            360,
            640,
            &providers,
            &font_store,
            &cancel,
            scale,
        )
        .unwrap()
        .expect("render must complete")
        .0
    };
    let full = render(1.0);
    let half = render(0.5);
    let half_again = render(0.5);
    assert_eq!(
        half.rgba, half_again.rgba,
        "half raster must be deterministic"
    );
    let diff = full
        .rgba
        .iter()
        .zip(half.rgba.iter())
        .map(|(a, b)| a.abs_diff(*b) as u64)
        .sum::<u64>() as f64
        / full.rgba.len() as f64;
    assert!(
        diff < 2.0,
        "half output must match downscaled full (mean diff {diff:.2})"
    );
}

#[test]
fn render_monitor_with_cached_resources_matches_uncached_pixels() {
    // The preview pipeline caches the font store across frames; the
    // cached path must produce byte-identical pixels to the uncached
    // path, or "persistent fonts" would be a visual regression.
    let p = project_with_clip();
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let plain = render_monitor_with_providers(&p, 2000.0, 64, 36, &providers).unwrap();
    let state = project_to_state(&p);
    let used = used_families_for(&state.clips);
    let font_store = Arc::new(build_font_store(&state.fonts, &used, &font_cache_dir()));
    let cached =
        render_monitor_with_cached_resources(&p, 2000.0, 64, 36, &providers, &font_store).unwrap();
    assert_eq!((cached.width, cached.height), (plain.width, plain.height));
    assert_eq!(
        cached.rgba, plain.rgba,
        "cached font store must not change rendered pixels"
    );
}

// --- GPU backend selection / cancellation (Phase 3 integration) ---

/// `OCTAVIUS_PREVIEW_BACKEND` mapping: explicit CPU forces the CPU path,
/// explicit GPU/auto opts in, anything unrecognized keeps the caller's
/// default (so a typo can never silently disable a requested GPU).
#[test]
fn gpu_backend_env_values_map_to_policies() {
    for value in ["cpu", "CPU", " off ", "0"] {
        assert_eq!(
            GpuBackendPolicy::parse(value, GpuBackendPolicy::Auto),
            GpuBackendPolicy::Disabled,
            "{value} must force the CPU path"
        );
    }
    for value in ["gpu", "GPU", "auto", "1"] {
        assert_eq!(
            GpuBackendPolicy::parse(value, GpuBackendPolicy::Disabled),
            GpuBackendPolicy::Auto,
            "{value} must opt in to the GPU path"
        );
    }
    for value in ["shared", "SHARED", " warm "] {
        assert_eq!(
            GpuBackendPolicy::parse(value, GpuBackendPolicy::Auto),
            GpuBackendPolicy::Shared,
            "{value} must select warm-device reuse without cold init"
        );
    }
    assert_eq!(GpuBackendPolicy::Disabled.as_str(), "disabled");
    assert_eq!(GpuBackendPolicy::Auto.as_str(), "auto");
    assert_eq!(GpuBackendPolicy::Shared.as_str(), "shared");
    for value in ["", "nonsense", "yes"] {
        assert_eq!(
            GpuBackendPolicy::parse(value, GpuBackendPolicy::Disabled),
            GpuBackendPolicy::Disabled,
            "{value} must keep the caller's default"
        );
        assert_eq!(
            GpuBackendPolicy::parse(value, GpuBackendPolicy::Auto),
            GpuBackendPolicy::Auto
        );
    }
}

/// Backend selection: a `Disabled` context must never probe for an adapter.
/// Every one-shot caller (export harnesses, stills, tests) builds its
/// context per frame, so an implicit probe would add wgpu device
/// acquisition to each of them.
#[test]
fn gpu_policy_disabled_never_attempts_gpu_initialization() {
    let p = project_with_clip();
    let state = project_to_state(&p);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let mut ctx = PreviewRenderContext::new();
    assert_eq!(ctx.gpu_policy(), GpuBackendPolicy::Disabled);
    let Some((rendered, stages)) = ctx
        .render_preview_cancellable_with_state(
            &state,
            scene_fps(&p),
            2000.0,
            64,
            36,
            &providers,
            &font_store,
            &cancel,
            1.0,
        )
        .unwrap()
    else {
        panic!("unflagged render must complete");
    };
    assert_eq!((rendered.width, rendered.height), (64, 36));
    assert_eq!(stages.backend, PreviewBackend::Cpu);
    assert_eq!(
        (stages.internal_width, stages.internal_height),
        (state.width, state.height),
        "raster stays full-canvas; the preview downsamples after"
    );
    assert!(
        !ctx.gpu_initialization_attempted(),
        "Disabled policy must never probe for an adapter"
    );
    assert_eq!(ctx.gpu_init_elapsed_us(), None);
}

/// The persistent preview engine reuses structurally identical indexes across
/// revisions and rebuilds when the structural signature requires it.
#[test]
fn snapshot_revision_keys_the_interval_index_cache() {
    let p = project_with_clip();
    let state = project_to_state(&p);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let mut ctx = PreviewRenderContext::new();
    let render = |ctx: &mut PreviewRenderContext, state: &ProjectState, revision: u64| {
        ctx.render_preview_cancellable_with_state_and_revision(
            state,
            revision,
            scene_fps(&p),
            2000.0,
            64,
            36,
            &providers,
            &font_store,
            &cancel,
            1.0,
        )
        .unwrap()
        .expect("unflagged render must complete");
    };
    render(&mut ctx, &state, 7);
    assert_eq!(ctx.index_build_count(), 1);
    render(&mut ctx, &state, 7);
    assert_eq!(
        ctx.index_build_count(),
        1,
        "every frame of one snapshot reuses its index"
    );
    render(&mut ctx, &state, 8);
    assert_eq!(
        ctx.index_build_count(),
        1,
        "an unchanged structure can reuse the index at a new revision"
    );
    let mut changed = state.clone();
    changed.tracks[0].hidden = !changed.tracks[0].hidden;
    render(&mut ctx, &changed, 9);
    assert_eq!(ctx.index_build_count(), 2, "track changes require a rebuild");
    // A caller accidentally reusing a revision must also invalidate the index.
    changed.clips[0].display.from += 1.0;
    render(&mut ctx, &changed, 9);
    assert_eq!(ctx.index_build_count(), 3, "same-revision structural changes rebuild");
}

/// Render helper shared by the sharing tests: one unflagged frame through
/// any context, returning its reported backend.
fn render_one_frame(
    ctx: &mut PreviewRenderContext,
    state: &ProjectState,
    fps: f64,
    providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>,
    font_store: &Arc<FontStore>,
    cancel: &Arc<AtomicBool>,
    time_ms: f64,
) -> PreviewBackend {
    let (rendered, stages) = ctx
        .render_preview_cancellable_with_state(
            state, fps, time_ms, 64, 36, providers, font_store, cancel, 1.0,
        )
        .unwrap()
        .expect("unflagged render must complete");
    // Zero-readback GPU frames carry no CPU pixels: the presentation layer
    // scales them, so only CPU-readback frames are downsampled to the requested
    // preview size. On the texture-backed GPU path the raster IS full-canvas.
    if rendered.texture.is_some() && rendered.rgba.is_empty() {
        assert_eq!(
            (stages.internal_width, stages.internal_height),
            (state.width, state.height),
            "texture-backed GPU frame rasters full-canvas"
        );
    } else {
        assert_eq!((rendered.width, rendered.height), (64, 36));
    }
    stages.backend
}

/// Warm-device sharing: whichever context initializes first publishes the
/// device; a `Shared` still then renders on the GPU WITHOUT a cold init
/// (`gpu_init_us` stays `None`, no second acquisition). Without an
/// adapter the still stays on CPU and never probes — same pixels policy,
/// no new failure mode.
#[test]
fn shared_policy_reuses_a_warm_device_without_cold_init() {
    let p = project_with_clip();
    let state = project_to_state(&p);
    let fps = scene_fps(&p);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let shared = SharedGpuDevice::default();

    let mut warmer = PreviewRenderContext::new_live_preview_shared(shared.clone());
    let warm_backend = render_one_frame(
        &mut warmer,
        &state,
        fps,
        &providers,
        &font_store,
        &cancel,
        2000.0,
    );

    let mut still = PreviewRenderContext::new_paused_preview(shared.clone());
    assert_eq!(still.gpu_policy(), GpuBackendPolicy::Shared);
    let still_backend = render_one_frame(
        &mut still,
        &state,
        fps,
        &providers,
        &font_store,
        &cancel,
        2000.0,
    );

    if warmer.gpu_pipeline_ready() {
        println!("sharing test: warm device published, still reuses it (no cold init)");
        assert_eq!(warm_backend, PreviewBackend::Gpu);
        assert!(
            shared.is_warm(),
            "the first successful init must publish the warm device"
        );
        assert!(
            still.gpu_pipeline_ready(),
            "a still must reuse the published device"
        );
        assert_eq!(
            still.gpu_init_elapsed_us(),
            None,
            "reuse must not pay cold acquisition"
        );
        assert!(
            !still.gpu_initialization_attempted(),
            "reuse must not probe for an adapter"
        );
        assert_eq!(
            still_backend,
            PreviewBackend::Gpu,
            "the still renders where the worker renders"
        );
    } else {
        println!("sharing test: no adapter, still stays CPU without probing");
        assert_eq!(warm_backend, PreviewBackend::Cpu);
        assert!(!shared.is_warm(), "a failed init must publish nothing");
        assert_eq!(still_backend, PreviewBackend::Cpu);
        assert!(
            !still.gpu_initialization_attempted(),
            "Shared stills never probe, with or without an adapter"
        );
    }
}

/// Device-loss recovery across the shared boundary (full state chain):
/// a healthy context renders GPU → the device reports lost → the next
/// frame retires the slot AND the shared device and renders CPU → the
/// frame after that acquires a replacement through the existing
/// single-flight path. With an adapter the replacement publishes and the
/// GPU resumes; without one the attempt fails, arms the cooldown, and
/// subsequent frames stay CPU with ZERO further attempts (no per-frame
/// rebuild loop). Skipped on machines without an adapter — the recovery
/// chain needs a device to lose.
#[test]
fn device_loss_recovers_across_the_shared_boundary() {
    let p = project_with_clip();
    let state = project_to_state(&p);
    let fps = scene_fps(&p);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let shared = SharedGpuDevice::default();
    let mut ctx = PreviewRenderContext::new_live_preview_shared(shared.clone());

    let warm_backend = render_one_frame(
        &mut ctx,
        &state,
        fps,
        &providers,
        &font_store,
        &cancel,
        2000.0,
    );
    if !ctx.gpu_pipeline_ready() {
        eprintln!("SKIP device_loss_recovers_across_the_shared_boundary: no GPU adapter available");
        return;
    }
    assert_eq!(warm_backend, PreviewBackend::Gpu);
    assert!(shared.is_warm());

    // Simulate wgpu's lost callback having fired: the flag is shared by
    // every holder of the device (the slot's copy, the context's
    // executor, this test's clone), so marking this clone marks them all.
    let device = shared.get().expect("warm device is published");
    device.mark_lost();

    // The frame AFTER the loss: retired at the boundary, this frame is
    // CPU, and the shared slot is empty again so nothing can clone the
    // dead device.
    let loss_frame_backend = render_one_frame(
        &mut ctx,
        &state,
        fps,
        &providers,
        &font_store,
        &cancel,
        2000.0,
    );
    assert_eq!(loss_frame_backend, PreviewBackend::Cpu);
    assert!(
        !shared.is_warm(),
        "the lost device must be retired from the shared slot"
    );
    assert!(!ctx.gpu_pipeline_ready());
    assert_eq!(
        ctx.gpu_recovery_attempts(),
        0,
        "the loss frame retires; it must not yet pay a rebuild"
    );

    // The NEXT frame re-enters lazy init as if uninitialized: with an
    // adapter it acquires a replacement device and the GPU resumes.
    let recovery_backend = render_one_frame(
        &mut ctx,
        &state,
        fps,
        &providers,
        &font_store,
        &cancel,
        2000.0,
    );
    assert_eq!(ctx.gpu_recovery_attempts(), 1);
    if recovery_backend == PreviewBackend::Gpu {
        assert!(
            shared.is_warm(),
            "a successful recovery publishes the replacement device"
        );
        assert!(ctx.gpu_pipeline_ready());
        // And a further frame renders on the replacement without
        // touching recovery again.
        let resumed_backend = render_one_frame(
            &mut ctx,
            &state,
            fps,
            &providers,
            &font_store,
            &cancel,
            2000.0,
        );
        assert_eq!(resumed_backend, PreviewBackend::Gpu);
        assert_eq!(
            ctx.gpu_recovery_attempts(),
            1,
            "steady state after recovery must not attempt again"
        );
    } else {
        assert_eq!(
            recovery_backend,
            PreviewBackend::Cpu,
            "a failed recovery attempt must fall back to CPU"
        );
        // Failed recovery arms the cooldown: several immediate frames
        // stay CPU with NO further acquisition attempts (no per-frame
        // rebuild loop).
        for i in 0..3 {
            let backend = render_one_frame(
                &mut ctx,
                &state,
                fps,
                &providers,
                &font_store,
                &cancel,
                2000.0,
            );
            assert_eq!(backend, PreviewBackend::Cpu, "cooldown frame {i}");
        }
        assert_eq!(
            ctx.gpu_recovery_attempts(),
            1,
            "the cooldown must bound recovery to one attempt per window"
        );
    }
}

/// A `Shared` still with no warm device anywhere renders CPU and probes
/// nothing: cold-app seeks stay fast and identical to the old behaviour.
#[test]
fn shared_policy_without_a_warm_device_is_cpu_and_probes_nothing() {
    let p = project_with_clip();
    let state = project_to_state(&p);
    let fps = scene_fps(&p);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let mut still = PreviewRenderContext::new_paused_preview(SharedGpuDevice::default());

    let backend = render_one_frame(
        &mut still,
        &state,
        fps,
        &providers,
        &font_store,
        &cancel,
        2000.0,
    );
    assert_eq!(backend, PreviewBackend::Cpu);
    assert!(!still.gpu_initialization_attempted());
    assert_eq!(still.gpu_init_elapsed_us(), None);
    assert!(!still.gpu_pipeline_ready());
}

/// Auto policy: initialize ONCE, on the first frame, then reuse — and
/// report the backend that ACTUALLY rendered each frame. With an adapter
/// present that must be `Gpu`; without one it must be an honest `Cpu`,
/// never a `Gpu` claimed on the strength of a probe.
#[test]
fn auto_gpu_policy_initializes_once_and_reports_the_backend_that_rendered() {
    let p = project_with_clip();
    let state = project_to_state(&p);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let mut ctx = PreviewRenderContext::new_with_gpu_policy(GpuBackendPolicy::Auto);

    let render_at = |ctx: &mut PreviewRenderContext, time_ms: f64| {
        ctx.render_preview_cancellable_with_state(
            &state,
            scene_fps(&p),
            time_ms,
            64,
            36,
            &providers,
            &font_store,
            &cancel,
            1.0,
        )
        .unwrap()
        .expect("unflagged render must complete")
    };

    let (first, stages) = render_at(&mut ctx, 2000.0);
    if first.texture.is_some() && first.rgba.is_empty() {
        assert_eq!(
            (stages.internal_width, stages.internal_height),
            (state.width, state.height),
            "texture-backed GPU frame rasters full-canvas"
        );
    } else {
        assert_eq!((first.width, first.height), (64, 36));
    }
    assert!(
        ctx.gpu_initialization_attempted(),
        "the first frame pays the one-time initialization"
    );
    let init_us = ctx
        .gpu_init_elapsed_us()
        .expect("initialization must be timed");

    let (second, stages2) = render_at(&mut ctx, 2033.0);
    assert_eq!(
        (second.width, second.height),
        (first.width, first.height),
        "the frame size must not change between frames"
    );
    assert_eq!(
        ctx.gpu_init_elapsed_us(),
        Some(init_us),
        "initialization must happen once per context, not per frame"
    );
    assert_eq!(
        stages2.backend, stages.backend,
        "the backend must not flap between frames"
    );
    // Visible with `-- --nocapture`: the machine's actual outcome, so a
    // green run says WHICH backend was exercised rather than implying one.
    eprintln!(
        "gpu policy=auto adapter={} init_us={:?} frame_path={}",
        ctx.gpu_pipeline_ready(),
        ctx.gpu_init_elapsed_us(),
        stages.backend.as_str(),
    );
    if ctx.gpu_pipeline_ready() {
        assert_eq!(
            stages.backend,
            PreviewBackend::Gpu,
            "an available GPU must be the one that renders"
        );
    } else {
        assert_eq!(
            stages.backend,
            PreviewBackend::Cpu,
            "no adapter must be reported as CPU, never as GPU"
        );
    }
    // Accounting stays meaningful on either backend: the raster geometry
    // (full canvas, then downsampled) and the clip coverage the
    // black-frame signal reads from.
    assert_eq!(
        (stages.internal_width, stages.internal_height),
        (state.width, state.height),
        "both backends rasterize the same canvas geometry"
    );
    assert!(
        stages.raster.evaluated_clips >= 1,
        "clip coverage must be reported on the active backend, got {stages:?}"
    );
    assert!(
        stages.raster.visible_clips >= 1,
        "the project's clip is visible at 2000ms"
    );
}

#[test]
fn first_lazy_gpu_frame_uses_live_nonblocking_media_fetch() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct LiveProbe {
        blocking_fetches: AtomicUsize,
        live_fetches: AtomicUsize,
        live_tick: AtomicUsize,
    }

    impl ner_decoder::FrameProvider for LiveProbe {
        fn dimensions(&self) -> (u32, u32) {
            (64, 36)
        }

        fn get_frame(&self, time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
            self.blocking_fetches.fetch_add(1, Ordering::Relaxed);
            Ok(frame(time_ms))
        }

        fn try_get_frame(&self, time_ms: f64) -> Option<ner_decoder::VideoFrame> {
            self.live_fetches.fetch_add(1, Ordering::Relaxed);
            Some(frame(time_ms))
        }

        fn note_live_tick(&self, tick: u64) {
            self.live_tick.store(tick as usize, Ordering::Relaxed);
        }
    }

    fn frame(time_ms: f64) -> ner_decoder::VideoFrame {
        let mut data = vec![0; 64 * 36 * 4];
        for pixel in data.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[180, 32, 16, 255]);
        }
        ner_decoder::VideoFrame {
            width: 64,
            height: 36,
            data,
            pts_ms: time_ms,
            synthetic: false,
        }
    }

    let mut project = project_with_clip();
    let clip = project.clips.get_mut("c1").expect("fixture clip");
    clip.clip_type = ClipType::Video;
    clip.details = serde_json::json!({"src": "live-probe.mp4", "width": 64, "height": 36});
    let state = project_to_state(&project);
    let probe = Arc::new(LiveProbe {
        blocking_fetches: AtomicUsize::new(0),
        live_fetches: AtomicUsize::new(0),
        live_tick: AtomicUsize::new(0),
    });
    let provider: Arc<dyn ner_decoder::FrameProvider> = probe.clone();
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> =
        HashMap::from([("live-probe.mp4".to_string(), provider)]);
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let mut context = PreviewRenderContext::new_with_gpu_policy(GpuBackendPolicy::Auto);
    context.set_live_nonblocking(true);
    context.set_live_tick(4242);

    context
        .render_preview_cancellable_with_state(
            &state,
            scene_fps(&project),
            2000.0,
            64,
            36,
            &providers,
            &font_store,
            &cancel,
            1.0,
        )
        .expect("live render must not fail")
        .expect("live frame must render");

    assert_eq!(
        probe.blocking_fetches.load(Ordering::Relaxed),
        0,
        "the first lazily-created GPU pipeline must not use still-mode decoding"
    );
    assert!(
        probe.live_fetches.load(Ordering::Relaxed) > 0,
        "the first live frame must use the non-blocking provider path"
    );
    assert_eq!(probe.live_tick.load(Ordering::Relaxed), 4242);
}

/// A request cancelled before it starts yields no frame AND does no work —
/// in particular it never pays for GPU initialization, so a rapid scrub
/// cannot stack device acquisitions behind cancelled renders.
#[test]
fn cancelled_request_returns_no_frame_without_touching_the_gpu() {
    let p = project_with_clip();
    let state = project_to_state(&p);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(true));
    let mut ctx = PreviewRenderContext::new_with_gpu_policy(GpuBackendPolicy::Auto);
    let outcome = ctx
        .render_preview_cancellable_with_state(
            &state,
            scene_fps(&p),
            2000.0,
            64,
            36,
            &providers,
            &font_store,
            &cancel,
            1.0,
        )
        .expect("cancellation is not an error");
    assert!(outcome.is_none(), "a cancelled request must yield no frame");
    assert!(
        !ctx.gpu_initialization_attempted(),
        "a cancelled request must not pay for GPU initialization"
    );
}

/// Mid-session supersede on a GPU-enabled context: frame N renders, the
/// generation flag flips (seek / transport abort), and frame N+1 with that
/// flag must return `None` — the pixels an older generation produced can
/// never be handed back after a newer request took over.
#[test]
fn superseded_render_is_dropped_after_a_successful_frame() {
    let p = project_with_clip();
    let state = project_to_state(&p);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let mut ctx = PreviewRenderContext::new_with_gpu_policy(GpuBackendPolicy::Auto);

    let live = ctx
        .render_preview_cancellable_with_state(
            &state,
            scene_fps(&p),
            2000.0,
            64,
            36,
            &providers,
            &font_store,
            &cancel,
            1.0,
        )
        .unwrap()
        .expect("first, unflagged render must produce a frame");
    let backend_after_first = live.1.backend;
    assert!(
        ctx.backend_changed(backend_after_first),
        "the first report is always a change"
    );

    // The supersede: the same flag this render would have used is set.
    cancel.store(true, std::sync::atomic::Ordering::Release);
    let superseded = ctx
        .render_preview_cancellable_with_state(
            &state,
            scene_fps(&p),
            2066.0,
            64,
            36,
            &providers,
            &font_store,
            &cancel,
            1.0,
        )
        .expect("cancellation is not an error");
    assert!(
        superseded.is_none(),
        "a superseded render must drop its pixels, not return them"
    );
    assert!(
        ctx.gpu_init_elapsed_us().is_some(),
        "the first frame still ran and paid the one-time init"
    );
    assert!(
        !ctx.backend_changed(backend_after_first),
        "a dropped frame reports no backend transition"
    );
}

/// The transition log only speaks on flips: first report, then only when
/// the backend actually changes (CPU→GPU after init, GPU→CPU after a
/// fallback).
#[test]
fn backend_changed_reports_only_flips() {
    let mut ctx = PreviewRenderContext::new();
    assert!(
        ctx.backend_changed(PreviewBackend::Cpu),
        "the first report is always a change"
    );
    assert!(!ctx.backend_changed(PreviewBackend::Cpu));
    assert!(ctx.backend_changed(PreviewBackend::Gpu));
    assert!(!ctx.backend_changed(PreviewBackend::Gpu));
    assert!(ctx.backend_changed(PreviewBackend::Cpu));
}

#[test]
fn test_regression_gpu_backed_frame_with_empty_rgba_buffer() {
    let cancel = Arc::new(AtomicBool::new(false));
    let gpu_frame = RenderedFrame {
        width: 1920,
        height: 1080,
        rgba: Vec::new(),
        profile: ner_renderer::RenderingProfile::Rgba8Fast,
        texture: None,
        before_texture: None,
        device_generation: None,
    };
    let scaled = scale_rgba_to(&gpu_frame.rgba, 1920, 1080, 960, 540, &cancel);
    assert!(scaled.is_none(), "scale_rgba_to on empty buffer must return None safely without panic");

    let res = scale_rgba_cancellable(&gpu_frame.rgba, 1920, 1080, 960, 540, &cancel);
    assert!(res.is_err(), "scale_rgba_cancellable on empty buffer must bail with error, never panic");
}

#[test]
fn test_regression_cpu_backed_frame_with_valid_rgba_bytes() {
    let cancel = Arc::new(AtomicBool::new(false));
    let sw = 4;
    let sh = 4;
    let dw = 2;
    let dh = 2;
    let src: Vec<u8> = (0..(sw * sh * 4)).map(|i| (i % 256) as u8).collect();
    let res = scale_rgba_cancellable(&src, sw, sh, dw, dh, &cancel)
        .expect("valid CPU buffer must scale successfully")
        .expect("not cancelled");
    assert_eq!(res.width, dw);
    assert_eq!(res.height, dh);
    assert_eq!(res.rgba.len(), (dw * dh * 4) as usize);
}

#[test]
fn test_regression_empty_or_missing_frame_result() {
    let cancel = Arc::new(AtomicBool::new(false));
    let res = scale_rgba_cancellable(&[], 0, 0, 0, 0, &cancel)
        .expect("zero dimensions must succeed with empty frame")
        .expect("not cancelled");
    assert_eq!(res.width, 0);
    assert_eq!(res.height, 0);
    assert_eq!(res.rgba.len(), 0);

    let res2 = scale_rgba_to(&[], 0, 0, 0, 0, &cancel);
    assert!(res2.is_some());
    assert_eq!(res2.unwrap().len(), 0);
}

#[test]
fn test_regression_invalid_dimensions_and_insufficient_cpu_buffer_length() {
    let cancel = Arc::new(AtomicBool::new(false));
    let insufficient_src = vec![0u8; 10];
    let res = scale_rgba_cancellable(&insufficient_src, 100, 100, 50, 50, &cancel);
    assert!(res.is_err(), "insufficient length must bail with error, never panic");

    let scaled = scale_rgba_to(&insufficient_src, 100, 100, 50, 50, &cancel);
    assert!(scaled.is_none(), "scale_rgba_to on insufficient src must return None, never panic");

    let blank = scale_rgba(&insufficient_src, 100, 100, 50, 50);
    assert_eq!(blank.width, 50);
    assert_eq!(blank.height, 50);
    assert_eq!(blank.rgba.len(), 50 * 50 * 4);
}

#[test]
fn test_regression_preview_and_scrub_rendering_paths_gpu_contract() {
    let mut ctx = PreviewRenderContext::new();
    assert!(!ctx.is_readback_enabled());

    let p = project_with_clip();
    let state = project_to_state(&p);
    let cancel = Arc::new(AtomicBool::new(false));
    let providers = HashMap::new();
    let used = used_families_for(&state.clips);
    let font_store = Arc::new(build_font_store(&state.fonts, &used, &font_cache_dir()));

    let res = ctx.render_preview_cancellable_with_state(
        &state,
        30.0,
        0.0,
        96,
        54,
        &providers,
        &font_store,
        &cancel,
        1.0,
    );
    assert!(res.is_ok(), "scrub/preview render must not panic even when dimensions differ");
    let (rendered, _stages) = res.unwrap().expect("frame rendered");
    assert!(rendered.width > 0);
    assert!(rendered.height > 0);
}
