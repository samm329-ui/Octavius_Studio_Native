//! N7 transition chain: command → reducer → bridge → ner overlap / progress /
//! easing evaluation → pixels.
//!
//! Proves `clip A → transition → clip B → preview` through the real
//! `EditorCommand`s for source-defined kinds: duration, progress, easing,
//! direction, overlap, insertion, removal, replacement, edge placements,
//! and alignment windows.

use octavius_core::model::{Clip, ClipType, Project, TimeRange, Track, TrackGroup, TrackType};

fn matte(id: &str, color: &str, from: f64, to: f64, canvas_w: u32, canvas_h: u32) -> Clip {
    Clip {
        id: id.to_string(),
        // Typed IMAGE, not ColorMatte: `apply_transition` and the TS reducer
        // it mirrors (`engine-core.ts` `isVisualTransitionTarget`) accept
        // video/image only — a matte fixture could not receive a transition at
        // all, which silently disabled this module's nine tests (they all
        // failed on the very first `apply_transition` returning false).
        // Pixels come from the synthetic solid provider below, keyed by
        // `details.src`, exactly like the scene-parity fixtures.
        clip_type: ClipType::Image,
        track_id: "v1".to_string(),
        asset_id: None,
        name: id.to_string(),
        display: TimeRange { from, to },
        trim: TimeRange {
            from: 0.0,
            to: to - from,
        },
        transform: Default::default(),
        details: serde_json::json!({
            "src": format!("tc-{id}"),
            // Media box == the project canvas, so a solid frame covers the
            // whole raster and the channel-mean assertions read the clip's
            // colour rather than the background's. The empty project's
            // canvas is PORTRAIT (1080×1920) — a hard-coded landscape box
            // would cover only part of the raster and every "pure A/B"
            // mean would fall short.
            "width": canvas_w,
            "height": canvas_h,
            "color": color,
        }),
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
    }
}

/// Canvas dimensions of the fixture project (the empty project's default
/// canvas — portrait), shared by the clip media boxes and the solid provider
/// so a fixture solid covers the whole raster. Not `#[cfg(test)]`: the
/// fixture builders below compile in the ordinary lib build too.
fn canvas_dims(p: &Project) -> (u32, u32) {
    let state = crate::scene::project_to_state(p);
    (state.width.max(1), state.height.max(1))
}

/// Butt-joined red A[0,1000] + blue B[1000,2000] on one track.
pub fn cut_project() -> Project {
    let mut p = octavius_core::model::create_empty_project("n7");
    let (cw, ch) = canvas_dims(&p);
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
    p.clips
        .insert("a".to_string(), matte("a", "#ff0000", 0.0, 1000.0, cw, ch));
    p.clips.insert(
        "b".to_string(),
        matte("b", "#0000ff", 1000.0, 2000.0, cw, ch),
    );
    p
}

#[cfg(test)]
fn channel_means(project: &Project, time_ms: f64) -> (u64, u64) {
    let out = render(project, time_ms);
    let n = out.len() / 4;
    let r = out.chunks_exact(4).map(|px| px[0] as u64).sum::<u64>() / n as u64;
    let b = out.chunks_exact(4).map(|px| px[2] as u64).sum::<u64>() / n as u64;
    (r, b)
}

/// Synthetic solid-colour source for the fixture clips: one per `details.src`,
/// painted the colour named in that clip's `details.color`. No files, no
/// ffmpeg — deterministic pixels for the blend assertions.
#[cfg(test)]
struct SolidProvider {
    rgba: [u8; 4],
    width: u32,
    height: u32,
}

#[cfg(test)]
impl ner_decoder::FrameProvider for SolidProvider {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn get_frame(&self, time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
        // Full-canvas solid: the composite destination box is the decoded
        // frame size times the clip scale (renderer `composite_clip`), so a
        // frame smaller than the canvas would paint only a patch of it —
        // every channel-mean assertion would read a background-weighted mix.
        let mut data = vec![0u8; (self.width * self.height * 4) as usize];
        for px in data.chunks_exact_mut(4) {
            px.copy_from_slice(&self.rgba);
        }
        Ok(ner_decoder::VideoFrame {
            width: self.width,
            height: self.height,
            data,
            pts_ms: time_ms,
            synthetic: false,
        })
    }
}

/// Provider map for every media-backed fixture clip in `project`, keyed by
/// `details.src` (the key the evaluator and renderer both look up).
#[cfg(test)]
fn solid_providers(
    project: &Project,
) -> std::collections::HashMap<String, std::sync::Arc<dyn ner_decoder::FrameProvider>> {
    fn parse(color: &str) -> [u8; 4] {
        let hex = color.trim_start_matches('#');
        let v = u32::from_str_radix(hex, 16).unwrap_or(0x00_00_00);
        [
            ((v >> 16) & 0xff) as u8,
            ((v >> 8) & 0xff) as u8,
            (v & 0xff) as u8,
            255,
        ]
    }
    let mut out = std::collections::HashMap::new();
    let (w, h) = canvas_dims(project);
    for clip in project.clips.values() {
        let (Some(src), Some(color)) = (
            clip.details.get("src").and_then(|v| v.as_str()),
            clip.details.get("color").and_then(|v| v.as_str()),
        ) else {
            continue;
        };
        out.insert(
            src.to_string(),
            std::sync::Arc::new(SolidProvider {
                rgba: parse(color),
                width: w,
                height: h,
            }) as std::sync::Arc<dyn ner_decoder::FrameProvider>,
        );
    }
    out
}

/// One fixture render at `time_ms`, through the same monitor entry point the
/// tests used before the fixture became media-backed.
#[cfg(test)]
fn render(project: &Project, time_ms: f64) -> Vec<u8> {
    let providers = solid_providers(project);
    super::scene::render_monitor_with_providers(project, time_ms, 64, 36, &providers)
        .expect("fixture must render")
        .rgba
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::evaluate_scene;
    use octavius_core::commands::{
        apply_effect, apply_transition, remove_transition, update_transition,
    };
    use octavius_core::model::{TransitionAlignment, TransitionEasing, TransitionPlacement};
    use octavius_core::reducer::reduce;
    use std::collections::HashMap;

    fn between_fade(p: &mut Project, duration_ms: f64) -> bool {
        reduce(
            p,
            apply_transition(
                "a",
                Some("b".to_string()),
                "fade",
                duration_ms,
                HashMap::new(),
                Some(TransitionAlignment::Center),
                Some(TransitionEasing::Linear),
                Some(false),
                Some(TransitionPlacement::Between),
            ),
        )
    }

    #[test]
    fn dissolve_progress_moves_pixels_from_a_to_b() {
        let mut p = cut_project();
        assert!(between_fade(&mut p, 500.0));
        // Center 500ms window on the 1000 cut: 750..1250.
        let (r0, b0) = channel_means(&p, 500.0);
        assert!(r0 > 200 && b0 < 50, "before window: pure A");
        let (r1, b1) = channel_means(&p, 1000.0);
        assert!(r1 > 50 && b1 > 50, "mid window: blend of A+B");
        let (r2, b2) = channel_means(&p, 1500.0);
        assert!(r2 < 50 && b2 > 200, "after window: pure B");
        // Monotonic handoff across the window.
        let mid1 = channel_means(&p, 875.0);
        let mid2 = channel_means(&p, 1125.0);
        assert!(mid1.0 > mid2.0 && mid1.1 < mid2.1);
    }

    #[test]
    fn duration_change_moves_the_actual_transition_interval() {
        let mut p = cut_project();
        between_fade(&mut p, 500.0);
        // t=1200: under the 750..1250 window p=0.9 (barely A); under the
        // widened 500..1500 window p=0.7 (real blend).
        let before = render(&p, 1200.0);
        let id = p.transitions.values().next().unwrap().id.clone();
        assert!(reduce(
            &mut p,
            update_transition(&id, serde_json::json!({"durationMs": 1000.0}))
        ));
        let after = render(&p, 1200.0);
        assert_ne!(before, after);
        let (r, b) = channel_means(&p, 1200.0);
        assert!(r > 10 && b > 10, "inside widened window: blend");
    }

    #[test]
    fn easing_changes_progress_at_the_same_timestamp() {
        let mut p = cut_project();
        reduce(
            &mut p,
            apply_transition(
                "a",
                Some("b".to_string()),
                "wipe",
                400.0,
                HashMap::new(),
                Some(TransitionAlignment::Center),
                Some(TransitionEasing::Linear),
                Some(false),
                Some(TransitionPlacement::Between),
            ),
        );
        // Raw 0.25 into the 800..1200 window.
        let linear = evaluate_scene(&p, 900.0);
        let lp = linear
            .clips
            .iter()
            .find(|c| c.transition_kind.as_deref() == Some("wipe"))
            .map(|c| c.transition_progress)
            .unwrap();
        assert!((lp - 0.25).abs() < 0.02, "linear progress is raw: {lp}");
        let id = p.transitions.values().next().unwrap().id.clone();
        reduce(
            &mut p,
            update_transition(&id, serde_json::json!({"easing": "ease-in-out"})),
        );
        let eased = evaluate_scene(&p, 900.0);
        let ep = eased
            .clips
            .iter()
            .find(|c| c.transition_kind.as_deref() == Some("wipe"))
            .map(|c| c.transition_progress)
            .unwrap();
        // Exact parity assertion: TS `ease-in-out` is the smoothstep
        // `3r^2 - 2r^3` (transition-overlap.ts:73). At r = 0.25 that is
        // exactly 0.15625 — a tolerance this tight would have failed under the
        // old CSS cubic-bezier approximation (≈0.129).
        assert!(
            (ep - 0.15625).abs() < 1e-6,
            "ease-in-out(0.25) must equal the TS smoothstep 0.15625: {ep}"
        );
        assert!(ep < lp);
    }

    #[test]
    fn direction_param_mirrors_wipe_output() {
        let mut p = cut_project();
        let mut left_params: HashMap<String, serde_json::Value> = HashMap::new();
        left_params.insert("direction".to_string(), serde_json::json!(0.0));
        reduce(
            &mut p,
            apply_transition(
                "a",
                Some("b".to_string()),
                "wipe",
                400.0,
                left_params,
                Some(TransitionAlignment::Center),
                Some(TransitionEasing::Linear),
                Some(false),
                Some(TransitionPlacement::Between),
            ),
        );
        let left = render(&p, 1000.0);
        let id = p.transitions.values().next().unwrap().id.clone();
        reduce(
            &mut p,
            update_transition(&id, serde_json::json!({"params": {"direction": 1.0}})),
        );
        let right = render(&p, 1000.0);
        assert_ne!(left, right);
        // Mirrored: left-half red mean with direction 0 equals right-half
        // red mean with direction 1 (same boundary, opposite side).
        fn half_red(rgba: &[u8], w: u32, h: u32, left_half: bool) -> u64 {
            let mut sum = 0u64;
            let mut n = 0u64;
            for y in 0..h {
                for x in 0..w {
                    if (x < w / 2) != left_half {
                        continue;
                    }
                    sum += rgba[((y * w + x) * 4) as usize] as u64;
                    n += 1;
                }
            }
            sum / n
        }
        assert_eq!(
            half_red(&left, 64, 36, true),
            half_red(&right, 64, 36, false)
        );
    }

    #[test]
    fn transition_reverse_preserves_endpoint_continuity_and_inverts_wipe_playback() {
        let mut p = cut_project();
        reduce(
            &mut p,
            apply_transition(
                "a",
                Some("b".to_string()),
                "wipe",
                400.0,
                HashMap::new(),
                Some(TransitionAlignment::Center),
                Some(TransitionEasing::Linear),
                Some(false),
                Some(TransitionPlacement::Between),
            ),
        );
        // Transition window is [800ms, 1200ms]
        // 1. Forward playback endpoint continuity:
        let (r_start_fwd, b_start_fwd) = channel_means(&p, 800.0);
        let (r_end_fwd, b_end_fwd) = channel_means(&p, 1200.0);
        assert!(
            r_start_fwd > 200 && b_start_fwd < 50,
            "start must be pure Clip A (Red): ({r_start_fwd}, {b_start_fwd})"
        );
        assert!(
            r_end_fwd < 50 && b_end_fwd > 200,
            "end must be pure Clip B (Blue): ({r_end_fwd}, {b_end_fwd})"
        );

        let mid_fwd = render(&p, 1000.0);

        // Update transition to reverse: true
        let id = p.transitions.values().next().unwrap().id.clone();
        reduce(
            &mut p,
            update_transition(&id, serde_json::json!({"reverse": true})),
        );

        // 2. Reverse playback endpoint continuity: must strictly preserve endpoints (no flashing/jumping to B at t=800)
        let (r_start_rev, b_start_rev) = channel_means(&p, 800.0);
        let (r_end_rev, b_end_rev) = channel_means(&p, 1200.0);
        assert!(
            r_start_rev > 200 && b_start_rev < 50,
            "reversed start must still be pure Clip A (Red): ({r_start_rev}, {b_start_rev})"
        );
        assert!(
            r_end_rev < 50 && b_end_rev > 200,
            "reversed end must still be pure Clip B (Blue): ({r_end_rev}, {b_end_rev})"
        );

        let mid_rev = render(&p, 1000.0);

        // 3. Mid-frame spatial inversion: forward wipe sweeps left-to-right, reversed wipe sweeps right-to-left
        assert_ne!(
            mid_fwd, mid_rev,
            "reversed wipe must invert spatial sweep at mid-frame"
        );

        // 4. Angular wipe (linear-wipe) playback reversal
        let mut p_lw = cut_project();
        reduce(
            &mut p_lw,
            apply_transition(
                "a",
                Some("b".to_string()),
                "linear-wipe",
                400.0,
                HashMap::from([("angle".to_string(), serde_json::json!(0.0))]),
                Some(TransitionAlignment::Center),
                Some(TransitionEasing::Linear),
                Some(false),
                Some(TransitionPlacement::Between),
            ),
        );
        let mid_lw_fwd = render(&p_lw, 1000.0);
        let id_lw = p_lw.transitions.values().next().unwrap().id.clone();
        reduce(
            &mut p_lw,
            update_transition(&id_lw, serde_json::json!({"reverse": true})),
        );
        let (r_lw_0, b_lw_0) = channel_means(&p_lw, 800.0);
        let (r_lw_1, b_lw_1) = channel_means(&p_lw, 1200.0);
        assert!(
            r_lw_0 > 200 && b_lw_0 < 50,
            "linear-wipe rev start must be pure Red"
        );
        assert!(
            r_lw_1 < 50 && b_lw_1 > 200,
            "linear-wipe rev end must be pure Blue"
        );
        let mid_lw_rev = render(&p_lw, 1000.0);
        assert_ne!(
            mid_lw_fwd, mid_lw_rev,
            "linear-wipe reverse must invert sweep angle"
        );

        // 5. Vendor motion (panel_wipe) playback reversal
        let mut p_pw = cut_project();
        reduce(
            &mut p_pw,
            apply_transition(
                "a",
                Some("b".to_string()),
                "panel_wipe",
                400.0,
                HashMap::from([("direction".to_string(), serde_json::json!(3.0))]),
                Some(TransitionAlignment::Center),
                Some(TransitionEasing::Linear),
                Some(false),
                Some(TransitionPlacement::Between),
            ),
        );
        let mid_pw_fwd = render(&p_pw, 1000.0);
        let id_pw = p_pw.transitions.values().next().unwrap().id.clone();
        reduce(
            &mut p_pw,
            update_transition(&id_pw, serde_json::json!({"reverse": true})),
        );
        let (r_pw_0, b_pw_0) = channel_means(&p_pw, 800.0);
        let (r_pw_1, b_pw_1) = channel_means(&p_pw, 1200.0);
        assert!(
            r_pw_0 > 200 && b_pw_0 < 50,
            "panel_wipe rev start must be pure Red"
        );
        assert!(
            r_pw_1 < 50 && b_pw_1 > 200,
            "panel_wipe rev end must be pure Blue"
        );
        let mid_pw_rev = render(&p_pw, 1000.0);
        assert_ne!(
            mid_pw_fwd, mid_pw_rev,
            "panel_wipe reverse must invert motion vector"
        );
    }

    #[test]
    fn removal_restores_the_hard_cut_and_replacement_changes_output() {
        let mut p = cut_project();
        between_fade(&mut p, 500.0);
        let faded = render(&p, 1000.0);
        let id = p.transitions.values().next().unwrap().id.clone();
        assert!(reduce(&mut p, remove_transition(&id)));
        assert!(p.transitions.is_empty());
        let (r, b) = channel_means(&p, 1000.0);
        // t=1000 is B's first instant ([from,to) half-open): pure blue.
        assert!(r < 50 && b > 200, "hard cut restored");
        // Replace with a wipe at the same junction: different mid pixels.
        reduce(
            &mut p,
            apply_transition(
                "a",
                Some("b".to_string()),
                "wipe",
                500.0,
                HashMap::new(),
                Some(TransitionAlignment::Center),
                Some(TransitionEasing::Linear),
                Some(false),
                Some(TransitionPlacement::Between),
            ),
        );
        let wiped = render(&p, 1000.0);
        assert_ne!(faded, wiped);
    }

    #[test]
    fn edge_out_transition_fades_to_black() {
        let mut p = cut_project();
        reduce(
            &mut p,
            apply_transition(
                "b",
                None,
                "fade",
                400.0,
                HashMap::new(),
                Some(TransitionAlignment::Center),
                Some(TransitionEasing::Linear),
                Some(false),
                Some(TransitionPlacement::Out),
            ),
        );
        // OUT window: last 400ms of B (1600..2000) against black.
        let lum = |t: f64| {
            let out = render(&p, t);
            let n = out.len() / 4;
            out.chunks_exact(4).map(|px| px[2] as u64).sum::<u64>() / n as u64
        };
        assert!(lum(1500.0) > 200, "before OUT window: pure B");
        assert!(lum(1990.0) < lum(1500.0) / 2, "OUT tail fades toward black");
    }

    #[test]
    fn alignment_start_and_end_shift_the_window() {
        let mut p = cut_project();
        between_fade(&mut p, 400.0);
        let id = p.transitions.values().next().unwrap().id.clone();
        // Center 400ms → 800..1200: t=700 is pure A.
        let (r, _) = channel_means(&p, 700.0);
        assert!(r > 200);
        // Start/end alignments extend into incoming/outgoing media, so they
        // need real handles (canonical rule — zero-handle start/end is
        // unrenderable in TS too): B pre-roll 500, A post-roll 500.
        p.clips.get_mut("b").unwrap().trim.from = 500.0;
        p.clips.get_mut("a").unwrap().trim.to = 1500.0;
        reduce(
            &mut p,
            update_transition(&id, serde_json::json!({"alignment": "start"})),
        );
        let (r2, b2) = channel_means(&p, 1300.0);
        assert!(r2 > 10 && b2 > 10, "start window covers 1300");
        // End alignment → window 600..1000: t=700 now blends.
        reduce(
            &mut p,
            update_transition(&id, serde_json::json!({"alignment": "end"})),
        );
        let (r3, b3) = channel_means(&p, 700.0);
        assert!(r3 > 10 && b3 > 10, "end window covers 700");
    }

    #[test]
    fn evaluation_order_effects_then_transition_per_runtime_authority() {
        // §11 (source-derived, not assumed): the runtime authority
        // `ner-evaluation` runs the chain in
        //   clip_eval (source/transform/compositing + per-clip EFFECTS,
        //   `clip_eval.rs:163` effects from `clip.effects`)
        //   → transition pass (`evaluate_transitions` mutates opacity /
        //   Transition-node state AFTER clip eval, `lib.rs:65`)
        //   → z-sort → renderer (effects applied to the clip's own pixels
        //   BEFORE compositing; `transition_opacity` attenuates the
        //   composited result, `renderer/lib.rs:1353`).
        // Proof: one evaluated clip carries BOTH an effect stack and an
        // attenuated transition opacity at the same time — the effect was
        // evaluated on the clip, the transition then wrapped it.
        let mut p = cut_project();
        between_fade(&mut p, 500.0);
        // Mid-gray-red matte so brightness 150% is strictly below clipping
        // (the clamped #ff0000 would hide the delta). Mutate only `color`:
        // replacing `details` wholesale would drop `src` (un-keying the
        // solid provider — clip a would paint nothing) and the media box.
        p.clips
            .get_mut("a")
            .unwrap()
            .details
            .as_object_mut()
            .unwrap()
            .insert("color".to_string(), serde_json::json!("#800000"));
        reduce(
            &mut p,
            apply_effect(
                "a",
                "brightness",
                serde_json::json!({"brightness": 150}),
                Some("e1".into()),
            ),
        );
        let frame = evaluate_scene(&p, 1000.0);
        let a = frame.clips.iter().find(|c| c.clip_id == "a").unwrap();
        assert_eq!(a.effects.len(), 1, "effects evaluated inside clip pass");
        assert_eq!(a.effects[0].kind, "brightness");
        assert!(
            a.transition_kind.is_some() && a.transition_progress > 0.0 && a.transition_progress < 1.0,
            "paired transition applied after effects"
        );
        let (r, b) = channel_means(&p, 1000.0);
        // Same cut + same fade, but no effect: the evaluated effect must
        // raise the attenuated A channel.
        let plain = {
            let mut q = cut_project();
            between_fade(&mut q, 500.0);
            q.clips
                .get_mut("a")
                .unwrap()
                .details
                .as_object_mut()
                .unwrap()
                .insert("color".to_string(), serde_json::json!("#800000"));
            q
        };
        let (rp, bp) = channel_means(&plain, 1000.0);
        assert!(
            r > rp,
            "the evaluated effect changes the transitioned frame: {r} vs {rp} (blue {b} vs {bp})"
        );
    }

    #[test]
    fn registry_kinds_resolve_through_aliases_in_evaluation() {
        // Canonical alias kinds evaluate (getTransitionDef parity).
        for kind in [
            "cross-dissolve",
            "fade",
            "iris-round",
            "circle",
            "slide",
            "push",
        ] {
            assert!(
                octavius_core::transitions::transition_by_kind(kind).is_some(),
                "registry must resolve {kind}"
            );
        }
        let mut p = cut_project();
        reduce(
            &mut p,
            apply_transition(
                "a",
                Some("b".to_string()),
                "cross-dissolve",
                400.0,
                HashMap::new(),
                Some(TransitionAlignment::Center),
                Some(TransitionEasing::Linear),
                Some(false),
                Some(TransitionPlacement::Between),
            ),
        );
        // Stored kind stays verbatim; evaluation normalizes like the TS
        // preview (cross-dissolve renders on the dissolve path).
        let (r, b) = channel_means(&p, 1000.0);
        assert!(r > 50 && b > 50, "aliased kind blends mid-window");
    }
}
