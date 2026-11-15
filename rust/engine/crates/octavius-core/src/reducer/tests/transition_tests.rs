#![allow(non_snake_case)]

use super::super::*;
use super::helpers::*;
use crate::commands::*;
use crate::model::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// TS parity: a dust duration (`durationMs: 0.04`) formats as
/// `duration_ms=0.00` but would take the nonzero evaluation path — a
/// zero-width Shortened window that never renders. The TS reducer rejects
/// the whole command (`return state`, engine-core.ts:2409); the native
/// authority must refuse it too, leaving the stored duration untouched.
#[test]
fn update_transition_rejects_float_dust_duration_like_ts() {
    let mut p = transition_with_clips_fixture();
    assert!(!reduce(
        &mut p,
        EditorCommand::UpdateTransition {
            transitionId: "tr1".into(),
            changes: serde_json::json!({"durationMs":0.04}),
        }
    ));
    assert!(!reduce(
        &mut p,
        EditorCommand::UpdateTransition {
            transitionId: "tr1".into(),
            changes: serde_json::json!({"durationMs":0.0}),
        }
    ));
    let t = &p.transitions["tr1"];
    assert_eq!(
        t.duration_ms, 1000.0,
        "a rejected dust duration must leave the stored transition unchanged"
    );
}

/// A duration larger than the handles allow clamps to 2*min(left,right),
/// refreshes `handles`, and flags `warning` — exactly like TS
/// `UPDATE_TRANSITION` (engine-core.ts:2410-2417).
#[test]
fn update_transition_clamps_duration_to_handles_and_flags_warning() {
    let mut p = transition_with_clips_fixture();
    assert!(reduce(
        &mut p,
        EditorCommand::UpdateTransition {
            transitionId: "tr1".into(),
            changes: serde_json::json!({"durationMs":5000.0}),
        }
    ));
    let t = &p.transitions["tr1"];
    assert_eq!(t.duration_ms, 3000.0, "center max = 2 * min(2700, 1500)");
    assert!(t.handles.warning, "5000 > 3000 must flag the clamp");
    assert_eq!(t.handles.left_available_ms, 2700.0);
    assert_eq!(t.handles.right_available_ms, 1500.0);
    // A dust request that clamps inside the floor is refused, a real one
    // applies: the floor rejects only unplayable durations.
    assert!(reduce(
        &mut p,
        EditorCommand::UpdateTransition {
            transitionId: "tr1".into(),
            changes: serde_json::json!({"durationMs":500.0}),
        }
    ));
    assert_eq!(p.transitions["tr1"].duration_ms, 500.0);
}

/// TS `APPLY_TRANSITION` parity: sub-millisecond dust never stores a
/// transition (engine-core.ts:2322 `return state`), while a real — even
/// sub-frame — duration at or above 0.5ms still applies.
#[test]
fn apply_transition_rejects_sub_millisecond_dust_like_ts() {
    let mut p = transition_with_clips_fixture();
    p.transitions.clear();
    assert!(!reduce(
        &mut p,
        crate::commands::apply_transition(
            "a",
            Some("b".into()),
            "crossfade",
            0.04,
            HashMap::new(),
            None,
            None,
            None,
            None,
        ),
    ));
    assert!(p.transitions.is_empty(), "dust must never be stored");
    assert!(reduce(
        &mut p,
        crate::commands::apply_transition(
            "a",
            Some("b".into()),
            "crossfade",
            0.6,
            HashMap::new(),
            None,
            None,
            None,
            None,
        ),
    ));
    assert_eq!(p.transitions.len(), 1);
    assert_eq!(p.transitions.values().next().unwrap().duration_ms, 0.6);
}

#[test]
fn update_transition_shallow_patch_preserves_untouched_transition_fields() {
    let mut p = transition_with_clips_fixture();
    let t = crate::model::Transition {
        id: "tr1".into(),
        kind: "crossfade".into(),
        outgoing_clip_id: "a".into(),
        incoming_clip_id: Some("b".into()),
        placement: crate::model::TransitionPlacement::Between,
        duration_ms: 1000.0,
        alignment: crate::model::TransitionAlignment::Center,
        easing: crate::model::TransitionEasing::EaseInOut,
        params: [("speed".to_string(), serde_json::json!(1.0))]
            .into_iter()
            .collect(),
        reverse: false,
        handles: crate::model::TransitionHandles::default(),
    };
    p.transitions.insert("tr1".into(), t);
    assert!(reduce(
        &mut p,
        EditorCommand::UpdateTransition {
            transitionId: "tr1".into(),
            changes: serde_json::json!({"durationMs":2500.0,"easing":"ease-in"}),
        }
    ));
    let t = &p.transitions["tr1"];
    assert_eq!(t.duration_ms, 2500.0);
    assert_eq!(t.easing, crate::model::TransitionEasing::EaseIn);
    assert_eq!(t.kind, "crossfade");
    assert_eq!(t.outgoing_clip_id, "a");
}

/// THE CALLER OWNS THE TRANSITION ID.
///
/// The TS reducer used to mint `nanoid()` and this reducer minted
/// `uuid::Uuid::new_v4()` for the SAME logical transition. Two ids, one
/// transition: a `REMOVE_TRANSITION` carrying the TS id found nothing
/// here, the reducer returned false, the transition SURVIVED in the
/// native project, and the facade's decline reconcile brought it back in
/// the UI.
///
/// The id now travels on the wire and both sides adopt it.
#[test]
fn the_caller_owns_the_transition_id() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("a", 0.0, 2000.0),
            trackId: Some("t1".into()),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("b", 2000.0, 4000.0),
            trackId: Some("t1".into()),
        },
    );

    let id = "ts-minted-transition-id";
    assert!(reduce(
        &mut p,
        crate::commands::apply_transition_with_id(
            "a",
            Some("b".into()),
            "cross-dissolve",
            500.0,
            HashMap::new(),
            None,
            None,
            None,
            None,
            Some(id.into()),
        )
    ));
    assert!(
        p.transitions.contains_key(id),
        "the caller's id must be the id the project stores"
    );
    assert_eq!(
        p.transitions[id].id, id,
        "the transition itself must carry the caller's id"
    );

    // The removal the TS side sends MUST find it - this is the exact
    // call that used to be declined.
    assert!(
        reduce(
            &mut p,
            EditorCommand::RemoveTransition {
                transitionId: id.into(),
            }
        ),
        "removing by the caller's id must succeed"
    );
    assert!(!p.transitions.contains_key(id));
}

/// A caller that does not own an id still works: the reducer mints one.
#[test]
fn a_caller_without_an_id_still_gets_a_transition() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("a", 0.0, 2000.0),
            trackId: Some("t1".into()),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: clip("b", 2000.0, 4000.0),
            trackId: Some("t1".into()),
        },
    );
    assert!(reduce(
        &mut p,
        crate::commands::apply_transition(
            "a",
            Some("b".into()),
            "cross-dissolve",
            500.0,
            HashMap::new(),
            None,
            None,
            None,
            None,
        )
    ));
    assert_eq!(p.transitions.len(), 1, "the reducer minted an id");
}

#[test]
fn apply_transition_validates_duplicates_overlaps_and_clamps_like_ts() {
    let mut p = create_empty_project("t");
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: track("t1", 0),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddTrack {
            track: Track {
                id: "t2".into(),
                track_type: TrackType::Video,
                group: TrackGroup::Video,
                name: "V9".into(),
                order: 1,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                paired_track_id: None, format: None,
            solo: false,
            applied_effects: vec![],
            },
        },
    );
    let mut a = clip("a", 0.0, 2000.0);
    a.trim = TimeRange {
        from: 0.0,
        to: 3000.0,
    };
    let mut b = clip("b", 2000.0, 4000.0);
    b.trim = TimeRange {
        from: 1000.0,
        to: 3000.0,
    };
    let mut c = clip("c", 0.0, 1000.0);
    c.track_id = "t2".into();
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: a,
            trackId: Some("t1".into()),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: b,
            trackId: Some("t1".into()),
        },
    );
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: c,
            trackId: Some("t2".into()),
        },
    );

    assert!(reduce(
        &mut p,
        crate::commands::apply_transition(
            "a",
            Some("b".into()),
            "crossfade",
            500.0,
            HashMap::new(),
            None,
            None,
            None,
            None,
        )
    ));
    assert_eq!(p.transitions.len(), 1);
    let t = p.transitions.values().next().unwrap();
    assert_eq!(t.placement, crate::model::TransitionPlacement::Between);
    assert_eq!(t.duration_ms, 500.0);
    assert_eq!(
        (t.handles.left_available_ms, t.handles.right_available_ms),
        (1000.0, 1000.0)
    );
    assert!(!t.handles.warning);
    assert!(!reduce(
        &mut p,
        crate::commands::apply_transition(
            "a",
            Some("b".into()),
            "fade",
            200.0,
            HashMap::new(),
            None,
            None,
            None,
            None,
        )
    ));
    assert!(!reduce(
        &mut p,
        crate::commands::apply_transition(
            "a",
            Some("c".into()),
            "crossfade",
            200.0,
            HashMap::new(),
            None,
            None,
            None,
            None,
        )
    ));
    assert!(!reduce(
        &mut p,
        crate::commands::apply_transition(
            "a",
            None,
            "fade",
            1500.0,
            HashMap::new(),
            None,
            None,
            None,
            None,
        )
    ));

    let mut e = clip("e", 0.0, 100.0);
    e.trim = TimeRange {
        from: 0.0,
        to: 1000.0,
    };
    reduce(
        &mut p,
        EditorCommand::AddClip {
            clip: e,
            trackId: Some("t1".into()),
        },
    );
    assert!(reduce(
        &mut p,
        crate::commands::apply_transition(
            "e",
            None,
            "fade",
            500.0,
            HashMap::new(),
            None,
            None,
            None,
            None,
        )
    ));
    let clamped = p
        .transitions
        .values()
        .find(|t| t.outgoing_clip_id == "e")
        .unwrap();
    assert_eq!(clamped.placement, crate::model::TransitionPlacement::Out);
    assert_eq!(clamped.duration_ms, 100.0);
    assert!(clamped.handles.warning);
}
