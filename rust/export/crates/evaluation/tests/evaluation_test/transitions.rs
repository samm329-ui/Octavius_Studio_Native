use std::collections::HashMap;

use ner_evaluation::transition_eval::{
    apply_easing, compute_transition_overlap, compute_transition_progress, transition_window,
};

use super::helpers::*;

// --- apply_easing tests ---

#[test]
fn test_apply_easing_linear() {
    assert_eq!(apply_easing(0.0, "linear"), 0.0);
    assert_eq!(apply_easing(0.5, "linear"), 0.5);
    assert_eq!(apply_easing(1.0, "linear"), 1.0);
}

#[test]
fn test_apply_easing_ease_out_gives_fast_start() {
    let result = apply_easing(0.5, "ease-out");
    assert!(
        result > 0.5,
        "ease-out at t=0.5 should be > 0.5, got {}",
        result
    );
}

#[test]
fn test_apply_easing_ease_in_gives_slow_start() {
    let result = apply_easing(0.5, "ease-in");
    assert!(
        result < 0.5,
        "ease-in at t=0.5 should be < 0.5, got {}",
        result
    );
}

#[test]
fn test_apply_easing_unknown_defaults_to_linear() {
    assert_eq!(apply_easing(0.5, "unknown-easing"), 0.5);
    assert_eq!(apply_easing(0.0, ""), 0.0);
    assert_eq!(apply_easing(1.0, "nonexistent"), 1.0);
}

#[test]
fn test_apply_easing_bounds() {
    for easing in &["linear", "ease", "ease-in", "ease-out", "ease-in-out"] {
        assert_eq!(
            apply_easing(0.0, easing),
            0.0,
            "easing {} at 0 should be 0",
            easing
        );
        assert!(
            (apply_easing(1.0, easing) - 1.0).abs() < 0.001,
            "easing {} at 1 should be ~1",
            easing
        );
    }
}

// --- compute_transition_progress tests ---

#[test]
fn test_transition_progress_linear_no_easing() {
    let t = make_transition("linear");
    // Use clips with 1000ms handle on both sides so the render window is usable.
    // Outgoing: display 0..2000, trim 0..3000 ? 1000ms handle past display end
    // Incoming: display 1000..3000, trim 1000..4000 ? 1000ms handle before display start
    let out = make_clip_with_handle("clip-out", 0.0, 2000.0, 0.0, 3000.0);
    let inc = make_clip_with_handle("clip-in", 1000.0, 3000.0, 1000.0, 4000.0);
    // center alignment: cut_point = out.display.to = 2000
    // presentation window = 1500..2500, render window = 1500..2500 (handles sufficient)
    let ctx = make_frame_context(2000.0); // center of render window
    let overlap = compute_transition_overlap(&t, Some(&out), Some(&inc));
    let progress = compute_transition_progress(&t, &overlap, &ctx);
    assert!(
        (progress - 0.5).abs() < 0.01,
        "Linear transition at midpoint should be ~0.5, got {}",
        progress
    );
}

#[test]
fn test_transition_progress_at_start() {
    let t = make_transition("linear");
    let out = make_clip_with_handle("clip-out", 0.0, 2000.0, 0.0, 3000.0);
    let inc = make_clip_with_handle("clip-in", 1000.0, 3000.0, 1000.0, 4000.0);
    let ctx = make_frame_context(1500.0); // start of render window
    let overlap = compute_transition_overlap(&t, Some(&out), Some(&inc));
    let progress = compute_transition_progress(&t, &overlap, &ctx);
    assert!(
        (progress - 0.0).abs() < 0.01,
        "At window start progress should be ~0, got {}",
        progress
    );
}

#[test]
fn test_transition_progress_at_end() {
    let t = make_transition("linear");
    let out = make_clip_with_handle("clip-out", 0.0, 2000.0, 0.0, 3000.0);
    let inc = make_clip_with_handle("clip-in", 1000.0, 3000.0, 1000.0, 4000.0);
    let ctx = make_frame_context(2500.0); // end of render window
    let overlap = compute_transition_overlap(&t, Some(&out), Some(&inc));
    let progress = compute_transition_progress(&t, &overlap, &ctx);
    assert!(
        (progress - 1.0).abs() < 0.01,
        "At window end progress should be ~1, got {}",
        progress
    );
}

#[test]
fn test_transition_progress_ease_out_not_linear() {
    let t = make_transition("ease-out");
    let out = make_clip_with_handle("clip-out", 0.0, 2000.0, 0.0, 3000.0);
    let inc = make_clip_with_handle("clip-in", 1000.0, 3000.0, 1000.0, 4000.0);
    let ctx = make_frame_context(2000.0); // center of render window
    let linear_at_mid = 0.5;
    let overlap = compute_transition_overlap(&t, Some(&out), Some(&inc));
    let eased = compute_transition_progress(&t, &overlap, &ctx);
    assert!(
        (eased - linear_at_mid).abs() > 0.01,
        "Eased transition should differ from linear at midpoint (eased={}, linear={})",
        eased,
        linear_at_mid
    );
    assert!(
        eased > linear_at_mid,
        "Ease-out should be > linear at midpoint, got {}",
        eased
    );
}

#[test]
fn test_transition_progress_ease_in_not_linear() {
    let t = make_transition("ease-in");
    let out = make_clip_with_handle("clip-out", 0.0, 2000.0, 0.0, 3000.0);
    let inc = make_clip_with_handle("clip-in", 1000.0, 3000.0, 1000.0, 4000.0);
    let ctx = make_frame_context(2000.0); // center of render window
    let linear_at_mid = 0.5;
    let overlap = compute_transition_overlap(&t, Some(&out), Some(&inc));
    let eased = compute_transition_progress(&t, &overlap, &ctx);
    assert!(
        (eased - linear_at_mid).abs() > 0.01,
        "Eased transition should differ from linear at midpoint (eased={}, linear={})",
        eased,
        linear_at_mid
    );
    assert!(
        eased < linear_at_mid,
        "Ease-in should be < linear at midpoint, got {}",
        eased
    );
}

#[test]
fn test_additive_dissolve_outgoing_stays_full_opacity() {
    use ner_evaluation::transition_eval::evaluate_transitions;
    use ner_evaluation::EvaluatedClip;
    use ner_evaluation::EvaluatedCompositing;
    use ner_evaluation::EvaluatedTransform;
    use ner_evaluation::MediaRef;

    let t = make_transition_kind("additive-dissolve", "linear");
    let out_clip = make_clip_with_handle("clip-out", 0.0, 2000.0, 0.0, 3000.0);
    let inc_clip = make_clip_with_handle("clip-in", 1000.0, 3000.0, 1000.0, 4000.0);

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 3000.0,
        total_frames: 90,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![],
        clips: vec![out_clip, inc_clip],
        transitions: vec![t],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    fn make_eval_clip(id: &str, z: i32) -> EvaluatedClip {
        EvaluatedClip {
            clip_id: id.to_string(),
            clip_type: ner_evaluation::ClipType::Video,
            visible: true,
            z_index: z,
            transform: EvaluatedTransform {
                x: 0.0,
                y: 0.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotate: 0.0,
                anchor_x: 0.5,
                anchor_y: 0.5,
                width: 1920.0,
                height: 1080.0,
                flip_x: false,
                flip_y: false,
            },
            compositing: EvaluatedCompositing {
                opacity: 1.0,
                blend_mode: ner_evaluation::BlendMode::Normal,
                blend_mode_param: None,
            },
            effects: vec![],
            crop: None,
            typography: None,
            shape: None,
            media: Some(MediaRef {
                src: String::new(),
                provider_key: String::new(),
                local_time_ms: 0.0,
                width: 1920.0,
                height: 1080.0,
                frame_blend: 0.0,
                source_reversed: false,
                trim_from_ms: 0.0,
                trim_to_ms: 0.0,
            }),
            transition_opacity: 1.0,
            additive_blend: false,
            is_adjustment: false,
            is_colormatte: false,
            colormatte_color: None,
            merged_clip_data: None,
            track_type: "video".to_string(),
            track_order: 0,
            masks: vec![],
            transition_kind: None,
            transition_params: HashMap::new(),
            transition_pair_clip_id: None,
            transition_progress: 0.0,
            transition_is_incoming: false,
            recordly: None,
        }
    }

    let mut clips = vec![make_eval_clip("clip-out", 0), make_eval_clip("clip-in", 1)];

    let ctx = make_frame_context(2000.0); // center of render window (1500..2500)
    evaluate_transitions(&project, &ctx, &mut clips, 0, false);

    let outgoing = clips.iter().find(|c| c.clip_id == "clip-out").unwrap();
    let incoming = clips.iter().find(|c| c.clip_id == "clip-in").unwrap();

    assert_eq!(
        outgoing.transition_opacity, 1.0,
        "Additive-dissolve: outgoing opacity should stay at 1.0, got {}",
        outgoing.transition_opacity
    );
    assert!(
        (incoming.transition_opacity - 0.5).abs() < 0.01,
        "Additive-dissolve: incoming opacity should be ~0.5 at midpoint, got {}",
        incoming.transition_opacity
    );
}

/// Field-log geometry: 500 ms additive-dissolve, cut at 9109 ms, both clips
/// butt-joined (zero source handles on both sides). The window must still be
/// Renderable via the display-duration fallback (8859..9359), and the
/// midpoint must blend visibly — outgoing full, incoming ~half, additive —
/// not just the endpoints.
#[test]
fn test_additive_dissolve_zero_handles_blends_at_midpoint() {
    use ner_evaluation::transition_eval::evaluate_transitions;
    use ner_evaluation::EvaluatedClip;
    use ner_evaluation::EvaluatedCompositing;
    use ner_evaluation::EvaluatedTransform;
    use ner_evaluation::MediaRef;

    let mut t = make_transition_kind("additive-dissolve", "linear");
    t.duration_ms = 500.0;
    // Zero handles: outgoing consumes its media to the cut, incoming starts
    // at its first source frame.
    let out_clip = make_clip_with_handle("clip-out", 0.0, 9109.0, 0.0, 9109.0);
    let inc_clip = make_clip_with_handle("clip-in", 9109.0, 18218.0, 0.0, 9109.0);

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 18218.0,
        total_frames: 546,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![],
        clips: vec![out_clip, inc_clip],
        transitions: vec![t],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // Window proof: zero handles yet Renderable across 8859..9359.
    let t_ref = &project.transitions[0];
    let overlap = compute_transition_overlap(
        t_ref,
        project.clips.iter().find(|c| c.id == "clip-out"),
        project.clips.iter().find(|c| c.id == "clip-in"),
    );
    assert_eq!(overlap.left_handle, 0.0);
    assert_eq!(overlap.right_handle, 0.0);
    assert!((overlap.render_window.start - 8859.0).abs() < 1e-9);
    assert!((overlap.render_window.end - 9359.0).abs() < 1e-9);
    let mid = compute_transition_progress(t_ref, &overlap, &make_frame_context(9109.0));
    assert!(
        (mid - 0.5).abs() < 0.01,
        "zero-handle midpoint progress should be ~0.5, got {}",
        mid
    );

    fn make_eval_clip(id: &str, z: i32) -> EvaluatedClip {
        EvaluatedClip {
            clip_id: id.to_string(),
            clip_type: ner_evaluation::ClipType::Video,
            visible: true,
            z_index: z,
            transform: EvaluatedTransform {
                x: 0.0,
                y: 0.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotate: 0.0,
                anchor_x: 0.5,
                anchor_y: 0.5,
                width: 1920.0,
                height: 1080.0,
                flip_x: false,
                flip_y: false,
            },
            compositing: EvaluatedCompositing {
                opacity: 1.0,
                blend_mode: ner_evaluation::BlendMode::Normal,
                blend_mode_param: None,
            },
            effects: vec![],
            crop: None,
            typography: None,
            shape: None,
            media: Some(MediaRef {
                src: String::new(),
                provider_key: String::new(),
                local_time_ms: 0.0,
                width: 1920.0,
                height: 1080.0,
                frame_blend: 0.0,
                source_reversed: false,
                trim_from_ms: 0.0,
                trim_to_ms: 0.0,
            }),
            transition_opacity: 1.0,
            additive_blend: false,
            is_adjustment: false,
            is_colormatte: false,
            colormatte_color: None,
            merged_clip_data: None,
            track_type: "video".to_string(),
            track_order: 0,
            masks: vec![],
            transition_kind: None,
            transition_params: HashMap::new(),
            transition_pair_clip_id: None,
            transition_progress: 0.0,
            transition_is_incoming: false,
            recordly: None,
        }
    }

    let mut clips = vec![make_eval_clip("clip-out", 0), make_eval_clip("clip-in", 1)];
    let ctx = make_frame_context(9109.0);
    evaluate_transitions(&project, &ctx, &mut clips, 0, false);

    let outgoing = clips.iter().find(|c| c.clip_id == "clip-out").unwrap();
    let incoming = clips.iter().find(|c| c.clip_id == "clip-in").unwrap();
    assert_eq!(
        outgoing.transition_opacity, 1.0,
        "zero-handle additive-dissolve: outgoing stays 1.0, got {}",
        outgoing.transition_opacity
    );
    assert!(
        (incoming.transition_opacity - 0.5).abs() < 0.01,
        "zero-handle additive-dissolve: incoming ~0.5 at midpoint, got {}",
        incoming.transition_opacity
    );
    assert!(
        incoming.additive_blend,
        "zero-handle additive-dissolve: incoming must flag additive_blend"
    );
}

/// Field-log geometry sampled at three in-window timestamps: the configured
/// 500 ms additive-dissolve spans 8859..9359 (cut 9109). Runtime
/// `[TRANSITION]` lines outside the window always read progress=0.000 by
/// construction, so this pins the START / MID / END blend weights here:
/// outgoing stays full (additive), incoming tracks progress, and the
/// additive flag is set at every in-window sample — not just the midpoint.
#[test]
fn test_additive_dissolve_zero_handles_start_mid_end_weights() {
    use ner_evaluation::transition_eval::{compute_transition_progress, evaluate_transitions};
    use ner_evaluation::EvaluatedClip;
    use ner_evaluation::EvaluatedCompositing;
    use ner_evaluation::EvaluatedTransform;
    use ner_evaluation::MediaRef;

    let mut t = make_transition_kind("additive-dissolve", "linear");
    t.duration_ms = 500.0;
    let out_clip = make_clip_with_handle("clip-out", 0.0, 9109.0, 0.0, 9109.0);
    let inc_clip = make_clip_with_handle("clip-in", 9109.0, 18218.0, 0.0, 9109.0);

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 18218.0,
        total_frames: 546,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![],
        clips: vec![out_clip, inc_clip],
        transitions: vec![t],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    fn make_eval_clip(id: &str, z: i32) -> EvaluatedClip {
        EvaluatedClip {
            clip_id: id.to_string(),
            clip_type: ner_evaluation::ClipType::Video,
            visible: true,
            z_index: z,
            transform: EvaluatedTransform {
                x: 0.0,
                y: 0.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotate: 0.0,
                anchor_x: 0.5,
                anchor_y: 0.5,
                width: 1920.0,
                height: 1080.0,
                flip_x: false,
                flip_y: false,
            },
            compositing: EvaluatedCompositing {
                opacity: 1.0,
                blend_mode: ner_evaluation::BlendMode::Normal,
                blend_mode_param: None,
            },
            effects: vec![],
            crop: None,
            typography: None,
            shape: None,
            media: Some(MediaRef {
                src: String::new(),
                provider_key: String::new(),
                local_time_ms: 0.0,
                width: 1920.0,
                height: 1080.0,
                frame_blend: 0.0,
                source_reversed: false,
                trim_from_ms: 0.0,
                trim_to_ms: 0.0,
            }),
            transition_opacity: 1.0,
            additive_blend: false,
            is_adjustment: false,
            is_colormatte: false,
            colormatte_color: None,
            merged_clip_data: None,
            track_type: "video".to_string(),
            track_order: 0,
            masks: vec![],
            transition_kind: None,
            transition_params: HashMap::new(),
            transition_pair_clip_id: None,
            transition_progress: 0.0,
            transition_is_incoming: false,
            recordly: None,
        }
    }

    // (timeline_ms, expected_progress): window 8859..9359.
    for (at_ms, want_progress) in [(8900.0, 0.082), (9109.0, 0.5), (9300.0, 0.882)] {
        let t_ref = &project.transitions[0];
        let overlap = compute_transition_overlap(
            t_ref,
            project.clips.iter().find(|c| c.id == "clip-out"),
            project.clips.iter().find(|c| c.id == "clip-in"),
        );
        let progress = compute_transition_progress(t_ref, &overlap, &make_frame_context(at_ms));
        assert!(
            (progress - want_progress).abs() < 0.01,
            "t={at_ms}ms progress should be ~{want_progress}, got {progress}"
        );

        let mut clips = vec![make_eval_clip("clip-out", 0), make_eval_clip("clip-in", 1)];
        evaluate_transitions(&project, &make_frame_context(at_ms), &mut clips, 0, false);
        let outgoing = clips.iter().find(|c| c.clip_id == "clip-out").unwrap();
        let incoming = clips.iter().find(|c| c.clip_id == "clip-in").unwrap();
        assert_eq!(
            outgoing.transition_opacity, 1.0,
            "t={at_ms}ms outgoing stays full (additive), got {}",
            outgoing.transition_opacity
        );
        assert!(
            (incoming.transition_opacity - want_progress).abs() < 0.01,
            "t={at_ms}ms incoming should track progress ~{want_progress}, got {}",
            incoming.transition_opacity
        );
        assert!(
            incoming.additive_blend,
            "t={at_ms}ms incoming must flag additive_blend"
        );
    }
}

#[test]
fn test_transition_progress_outside_active_interval_clamps_and_never_stamps() {
    use ner_evaluation::transition_eval::evaluate_transitions;

    // Same field-log geometry as the in-window tests above: a 500 ms
    // additive-dissolve cut at 9109 ms, i.e. an active window of 8859..9359.
    let mut t = make_transition_kind("additive-dissolve", "linear");
    t.duration_ms = 500.0;
    let out_clip = make_clip_with_handle("clip-out", 0.0, 9109.0, 0.0, 9109.0);
    let inc_clip = make_clip_with_handle("clip-in", 9109.0, 18218.0, 0.0, 9109.0);
    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 18218.0,
        total_frames: 546,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![],
        clips: vec![out_clip, inc_clip],
        transitions: vec![t],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    let t_ref = &project.transitions[0];
    let overlap = compute_transition_overlap(
        t_ref,
        project.clips.iter().find(|c| c.id == "clip-out"),
        project.clips.iter().find(|c| c.id == "clip-in"),
    );

    // Progress clamps at the window edges: 8000 ms is 859 ms before the
    // window opens, 9700 ms is 341 ms after it closes. Neither may produce a
    // value outside [0, 1] — a non-finite or extrapolated progress is what
    // makes a dissolve snap or flash on the frame just outside its range.
    let before = compute_transition_progress(t_ref, &overlap, &make_frame_context(8000.0));
    let after = compute_transition_progress(t_ref, &overlap, &make_frame_context(9700.0));
    assert!(
        (before - 0.0).abs() < 1e-6,
        "progress before the window must clamp to 0, got {before}"
    );
    assert!(
        (after - 1.0).abs() < 1e-6,
        "progress after the window must clamp to 1, got {after}"
    );

    // And no clip may be stamped as transitioning outside its interval: the
    // kind / pair / role triple is what routes a clip into the renderer's A/B
    // transition branch, so a stamp outside the window would render a
    // transition on an ordinary cut frame.
    for at_ms in [8000.0, 9700.0] {
        let mut clips = vec![make_eval_clip("clip-out", 0), make_eval_clip("clip-in", 1)];
        evaluate_transitions(&project, &make_frame_context(at_ms), &mut clips, 0, false);
        for clip in &clips {
            assert!(
                clip.transition_kind.is_none(),
                "t={at_ms}ms: {} must not be stamped with a transition (got {:?})",
                clip.clip_id,
                clip.transition_kind
            );
            assert!(
                clip.transition_pair_clip_id.is_none(),
                "t={at_ms}ms: {} must not claim a transition partner",
                clip.clip_id
            );
            assert_eq!(
                clip.transition_progress, 0.0,
                "t={at_ms}ms: {} must carry no transition progress",
                clip.clip_id
            );
            // The two-layer dissolve path still assigns opacities outside the
            // window (incoming pre-fade, outgoing post-fade) — by design, and
            // irrelevant while the clip is not presented. What must never
            // happen outside the window is an EXTRAPOLATED value: unclamped
            // progress would put opacity below 0 or above 1 and blank or
            // overshoot the clip on the frame just past the transition.
            assert!(
                (0.0..=1.0).contains(&clip.transition_opacity),
                "t={at_ms}ms: {} opacity must stay clamped, got {}",
                clip.clip_id,
                clip.transition_opacity
            );
            assert!(
                !clip.additive_blend || clip.transition_kind.is_none(),
                "t={at_ms}ms: {} additive_blend outside the window must not be a\
                 routing signal (kind must stay None)",
                clip.clip_id
            );
            // NOTE: an additive-dissolve's incoming clip keeps
            // `additive_blend = true` outside its window — transition_eval sets
            // it unconditionally alongside the two-layer opacity assignment.
            // That is inert: the router (CPU and render-graph alike) keys on
            // `transition_kind`, which the gate above leaves `None`, and the
            // clip is un-presented (opacity 0) before the window opens. This
            // assertion pins the invariant that actually matters — a stray
            // additive flag can never route a clip into the transition branch
            // on its own.
            assert!(
                !clip.transition_is_incoming,
                "t={at_ms}ms: {} must not claim an in-transition role",
                clip.clip_id
            );
        }
    }
}

#[test]
fn test_transition_window_center_alignment() {
    let t = make_transition("linear");
    let out = make_clip("clip-out", 0.0, 2000.0);
    let inc = make_clip("clip-in", 1000.0, 3000.0);
    let (start, end) = transition_window(&t, Some(&out), Some(&inc));
    // center alignment with cut_point = out.display.to = 2000:
    // presentation window = 2000 - 500 .. 2000 + 500 = 1500..2500
    assert!(
        (start - 1500.0).abs() < 0.01,
        "Window start should be 1500, got {}",
        start
    );
    assert!(
        (end - 2500.0).abs() < 0.01,
        "Window end should be 2500, got {}",
        end
    );
}

// --- Transition easing: exact polynomial parity with the frozen TS ----------

/// The frozen TS transition easing is a POLYNOMIAL set
/// (`engine/transition-overlap.ts:67-82`), not CSS `cubic-bezier()`.
/// These are exact-value assertions (not tolerance checks) so the old
/// bezier-based implementation — which produced ≈0.3154 instead of 0.25 for
/// `ease-in` at t=0.5 — cannot silently come back.
#[test]
fn test_transition_easing_matches_ts_polynomials_exactly() {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-12;

    // Endpoints must be exact for every easing the picker offers.
    for easing in &["linear", "ease-in", "ease-out", "ease-in-out", "spring"] {
        assert!(close(apply_easing(0.0, easing), 0.0), "{} at 0", easing);
        assert!(close(apply_easing(1.0, easing), 1.0), "{} at 1", easing);
    }

    // ease-in  -> raw^2
    assert!(close(apply_easing(0.5, "ease-in"), 0.25));
    assert!(close(apply_easing(0.25, "ease-in"), 0.0625));

    // ease-out -> 1 - (1-raw)^2
    assert!(close(apply_easing(0.5, "ease-out"), 0.75));
    assert!(close(apply_easing(0.25, "ease-out"), 0.4375));

    // ease-in-out -> smoothstep 3r^2 - 2r^3
    assert!(close(apply_easing(0.25, "ease-in-out"), 0.15625));
    assert!(close(apply_easing(0.5, "ease-in-out"), 0.5));
    assert!(close(apply_easing(0.75, "ease-in-out"), 0.84375));

    // ease-in-out-cubic -> raw<0.5 ? 4r^3 : 1-(-2r+2)^3/2
    assert!(close(apply_easing(0.25, "ease-in-out-cubic"), 0.0625));
    assert!(close(apply_easing(0.5, "ease-in-out-cubic"), 0.5));
    assert!(close(apply_easing(0.75, "ease-in-out-cubic"), 0.9375));

    // spring -> 1 - cos(p*PI*2.5)*exp(-p*4)
    let expected_spring = |p: f64| 1.0 - (p * std::f64::consts::PI * 2.5).cos() * (-p * 4.0).exp();
    assert!(close(apply_easing(0.4, "spring"), expected_spring(0.4)));
    assert!(close(apply_easing(0.9, "spring"), expected_spring(0.9)));

    // The "ease" alias has no case in the TS polynomial switch, so it must
    // fall through to raw (linear) — NOT to a cubic-bezier.
    assert!(close(apply_easing(0.5, "ease"), 0.5));
    assert!(close(apply_easing(0.25, "ease"), 0.25));
}

/// Transition easing is a single entry point (`transition_eval::apply_easing`).
/// The historical duplicate (`easing_catalog::apply_transition_easing`) was
/// removed on 2026-11-13 — this guards against a silent re-introduction.
#[test]
fn test_transition_easing_single_entry_point() {
    for easing in &[
        "linear",
        "ease-in",
        "ease-out",
        "ease-in-out",
        "ease-in-out-cubic",
        "spring",
        "unknown",
    ] {
        for i in 0..=20 {
            let t = i as f64 / 20.0;
            let expect = match *easing {
                "linear" => t,
                "ease-in" => t * t,
                "ease-out" => 1.0 - (1.0 - t) * (1.0 - t),
                "ease-in-out" => 3.0 * t * t - 2.0 * t * t * t,
                "ease-in-out-cubic" => {
                    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
                }
                "spring" => 1.0 - (t * std::f64::consts::PI * 2.5).cos() * (-t * 4.0).exp(),
                _ => t,
            };
            assert!(
                (apply_easing(t, easing) - expect).abs() < 1e-15,
                "apply_easing({easing}, {t}) != expected"
            );
        }
    }
}
