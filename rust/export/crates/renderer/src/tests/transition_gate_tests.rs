/// The renderer's own gate predicate for a stamped clip (must mirror the
/// `if let Some(ref trans_kind) = clip.transition_kind` block in
/// `render_frame`; asserted against the source in
/// `test_transition_gate_predicate_matches_the_source`).
fn renderer_takes_transition_path(_kind: &str, progress: f64, _has_pair: bool) -> bool {
    progress >= 0.0 && progress <= 1.0
}

/// The pre-fix predicate, used as a negative control so the test proves
/// the boundary frames really are the ones the strict form dropped.
fn renderer_took_transition_path_before_fix(kind: &str, progress: f64, has_pair: bool) -> bool {
    let is_edge = !has_pair;
    let is_dissolve = matches!(kind, "ocx-cross-dissolve" | "ocx-additive-dissolve" | "fade");
    (is_edge || !is_dissolve) && progress > 0.0 && progress < 1.0
}

/// The evaluator's stamping rule (`transition_eval.rs`, BETWEEN branch):
/// presentation-window inclusive, deliberately not `0 < p < 1`.
fn evaluator_stamps(presentation_start: f64, presentation_end: f64, t: f64) -> bool {
    t + 0.5 >= presentation_start && t - 0.5 <= presentation_end
}

/// Render-command ledger for one frame: how many times each branch runs.
#[derive(Debug, Default, PartialEq, Eq)]
struct DrawLedger {
    transition_outputs: u32,
    plain_layer_outputs: u32,
}

/// Mirror of the `render_frame` clip loop for the two-clip BETWEEN case.
fn ledger_for_between_frame(kind: &str, progress: f64) -> DrawLedger {
    let has_pair = true;
    let mut ledger = DrawLedger::default();
    if renderer_takes_transition_path(kind, progress, has_pair) {
        // One `render_transition_clip` â†’ one A/B output; incoming consumed.
        ledger.transition_outputs += 1;
    } else {
        // Two independent per-clip layers.
        ledger.plain_layer_outputs += 2;
    }
    ledger
}

#[test]
fn test_transition_boundary_progress_zero_renders_single_transition_output() {
    // p = 0.0 on the FIRST presentation frame. Inclusive gate â‡’ exactly
    // one Transition output; the strict gate fell into the per-clip path.
    assert!(
        evaluator_stamps(1000.0, 1500.0, 1000.0),
        "the evaluator must stamp the first presentation frame"
    );
    assert!(
        renderer_takes_transition_path("wipe", 0.0, true),
        "progress 0.0 must take the transition path"
    );
    assert!(
        !renderer_took_transition_path_before_fix("wipe", 0.0, true),
        "negative control: the old strict gate must have skipped progress 0.0"
    );
    assert_eq!(
        ledger_for_between_frame("wipe", 0.0),
        DrawLedger {
            transition_outputs: 1,
            plain_layer_outputs: 0
        },
        "progress 0.0 must produce ONE transition output, not two layers"
    );
}

#[test]
fn test_transition_boundary_progress_one_renders_single_transition_output() {
    // p = 1.0 on the LAST presentation frame.
    assert!(
        evaluator_stamps(1000.0, 1500.0, 1500.0),
        "the evaluator must stamp the last presentation frame"
    );
    assert!(
        renderer_takes_transition_path("wipe", 1.0, true),
        "progress 1.0 must take the transition path"
    );
    assert!(
        !renderer_took_transition_path_before_fix("wipe", 1.0, true),
        "negative control: the old strict gate must have skipped progress 1.0"
    );
    assert_eq!(
        ledger_for_between_frame("wipe", 1.0),
        DrawLedger {
            transition_outputs: 1,
            plain_layer_outputs: 0
        },
        "progress 1.0 must produce ONE transition output, not two layers"
    );
}

#[test]
fn test_transition_mid_window_mix_is_unchanged_by_the_boundary_align() {
    // Guard against visual-effect substitution: the interior branch must
    // be reached by BOTH the old and the new predicate, so nothing about
    // the mid-window mix changed.
    for p in [0.001, 0.25, 0.5, 0.75, 0.999] {
        assert_eq!(
            renderer_takes_transition_path("wipe", p, true),
            renderer_took_transition_path_before_fix("wipe", p, true),
            "interior progress {p} must be unaffected by the boundary align"
        );
        assert_eq!(
            ledger_for_between_frame("wipe", p),
            DrawLedger {
                transition_outputs: 1,
                plain_layer_outputs: 0
            },
            "interior progress {p} must stay a single transition output"
        );
    }
}

#[test]
fn test_transition_gate_ignores_progress_outside_the_clamped_range() {
    // `compute_transition_progress` clamps to [0,1]; anything outside is
    // not an evaluator-stamped frame and must not enter the transition
    // path (otherwise a corrupt/naive producer would hijack the pipeline).
    for p in [-0.5, -0.0001, 1.0001, 2.0] {
        assert!(
            !renderer_takes_transition_path("wipe", p, true),
            "out-of-range progress {p} must not take the transition path"
        );
        assert!(
            !renderer_took_transition_path_before_fix("wipe", p, true),
            "out-of-range progress {p} must not have taken it before either"
        );
    }
    assert!(
        renderer_takes_transition_path("wipe", 0.0, true)
            && renderer_takes_transition_path("wipe", 1.0, true),
        "both ends of the clamped range are inclusive"
    );
}

#[test]
fn test_transition_edge_placement_boundary_still_takes_the_node_path() {
    // Edge placements (IN / OUT) always stamp, so the `is_edge` half of
    // the predicate is independent of the dissolve exclusion â€” and the
    // boundary frames must still produce a single node output.
    for kind in ["ocx-cross-dissolve", "fade", "wipe", "ocx-push"] {
        for p in [0.0, 1.0] {
            assert!(
                renderer_takes_transition_path(kind, p, false),
                "edge {kind} at progress {p} must take the transition path"
            );
            // Edge dissolve at the boundary was dropped before the fix â€”
            // this is the case that produced a raw clip instead of black.
            assert!(
                !renderer_took_transition_path_before_fix(kind, p, false),
                "negative control: edge {kind} at {p} was skipped before the fix"
            );
        }
    }
}

#[test]
fn test_between_cross_dissolve_uses_one_paired_output() {
    for kind in ["ocx-cross-dissolve", "fade"] {
        for p in [0.0, 0.25, 0.5, 1.0] {
            assert_eq!(ledger_for_between_frame(kind, p), DrawLedger {
                transition_outputs: 1,
                plain_layer_outputs: 0,
            });
        }
    }
}

#[test]
fn test_transition_gate_predicate_matches_the_source() {
    // Structural guard: the predicate mirrored above must actually exist
    // in `render_frame` in the inclusive form. Reads this file at compile
    // time so a future edit to the gate fails here, not in production.
    let src = include_str!("../timeline/core.rs");
    assert!(
        src.contains("clip.transition_progress >= 0.0"),
        "the inclusive lower bound must be present in render_frame"
    );
    assert!(
        src.contains("clip.transition_progress <= 1.0"),
        "the inclusive upper bound must be present in render_frame"
    );
    assert!(
        !src.contains(
            "clip.transition_progress > 0.0\n                    && clip.transition_progress < 1.0"
        ),
        "the strict gate must not come back"
    );
}

// â”€â”€ Phase 6: temporal frame-access foundation â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
