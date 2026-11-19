//! Stage B instrumentation tests: the edit chain is emitted at the real sites
//! and cold/warm sessions are distinguishable in the correlated events.

use crate::preview_diag::PreviewDiag;
use crate::preview_edit_trace::{
    set_enabled, trace_edit_dispatch, trace_first_frame_sent, trace_invalidation,
    trace_rebuild_end, trace_rebuild_start,
};

#[test]
fn edit_chain_hooks_exist_at_the_real_sites() {
    let dispatch = include_str!("../commands/dispatch.rs");
    assert!(dispatch.contains("trace_edit_dispatch("));
    assert!(dispatch.contains("is_render_relevant(&changed)"));

    let core = include_str!("../state/core.rs");
    assert!(core.contains("trace_invalidation("));
    assert_eq!(
        core.matches("trace_invalidation(").count(),
        2,
        "both hard and soft invalidation edges must be traced"
    );

    let rebuilder = include_str!("../preview_loop/warmer_and_rebuilder.rs");
    assert!(rebuilder.contains("trace_rebuild_start("));
    assert!(rebuilder.contains("trace_rebuild_end("));

    let delivery = include_str!("../preview_loop/delivery.rs");
    assert!(delivery.contains("trace_first_frame_sent("));
    assert!(delivery.contains("StreamSend::Sent"));
}

#[test]
fn cold_and_warm_sessions_are_distinguishable() {
    set_enabled(true);
    let d = PreviewDiag::new();
    trace_edit_dispatch(&d, 1, 2, 7, true); // cold
    trace_invalidation(&d, 2, 7, false); // warm
    let events = d.events();
    let dispatch = events.iter().find(|e| e.kind == "dispatch").unwrap();
    let invalidation = events.iter().find(|e| e.kind == "invalidate").unwrap();
    assert_eq!(dispatch.message.as_deref(), Some("cold"));
    assert_eq!(invalidation.message.as_deref(), Some("warm"));
    // Same chain identity across both edges.
    assert_eq!(dispatch.corr.revision, invalidation.corr.revision);
    assert_eq!(dispatch.corr.generation, invalidation.corr.generation);
}

#[test]
fn full_chain_shares_one_revision_and_generation() {
    set_enabled(true);
    let d = PreviewDiag::new();
    let rev = 9_100;
    let gen = 31;
    trace_rebuild_start(&d, rev, gen);
    trace_rebuild_end(&d, rev, gen, 2_000, true);
    trace_first_frame_sent(&d, rev, gen, 10, 4, 333_000);
    let events = d.events();
    for e in events
        .iter()
        .filter(|e| e.corr.revision == rev && e.kind != "first-frame-sent")
    {
        assert_eq!(e.corr.generation, gen);
    }
    let frame = events
        .iter()
        .find(|e| e.kind == "first-frame-sent" && e.corr.revision == rev)
        .expect("first-frame event must be present");
    assert_eq!(frame.corr.generation, gen);
    assert_eq!(frame.corr.frame_index, 10);
    assert_eq!(frame.corr.transport_sequence, 4);
}
