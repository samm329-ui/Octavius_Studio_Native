//! Stage B — correlated edit → invalidation → rebuild → publish → first-frame
//! → canvas-observation chain.
//!
//! This feeds the EXISTING [`crate::preview_diag`] registry through
//! [`PreviewDiag::event`] and reuses its [`Correlation`] type verbatim. It does
//! not define a second correlation model or a second bounded ring. The chain is
//! keyed by the content `revision` (the cache era) and `generation` (the
//! supersession epoch), so events from different edits can never be read as
//! one causal chain.
//!
//! Cost: edits, invalidations, rebuilds and first-frame transitions are all
//! low-frequency lifecycle edges — exactly what the diagnostic event ring is
//! designed for. A per-revision atomic suppresses duplicate first-frame
//! events, so steady-state frames emit nothing here. No render/decode hot path
//! is touched.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::preview_diag::{Correlation, PreviewDiag, now_ms};

/// Master switch. Bounded by the registry's fixed ring even when on; the env
/// var makes the whole chain disableable without a rebuild.
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Last revision for which a "first-frame-sent" event was emitted.
static FIRST_FRAME_REV: AtomicU64 = AtomicU64::new(u64::MAX);

/// Whether Stage B edit tracing is enabled.
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Enable or disable Stage B edit tracing (bounded ring is always safe).
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

/// Initialise from the environment. `OCTAVIUS_EDIT_TRACE=0/off/false/no`
/// disables the chain; anything else leaves it on.
pub fn init_from_env() {
    let off = std::env::var("OCTAVIUS_EDIT_TRACE")
        .map(|v| {
            let v = v.to_ascii_lowercase();
            v == "0" || v == "off" || v == "false" || v == "no"
        })
        .unwrap_or(false);
    if off {
        set_enabled(false);
    }
}

/// The single correlation stamped on every event in one edit's chain.
pub fn chain_corr(revision: u64, generation: u64) -> Correlation {
    Correlation {
        generation,
        revision,
        at_ms: now_ms(),
        ..Default::default()
    }
}

/// `cold` = no snapshot had ever been published when the edit arrived;
/// `warm` = a previous snapshot existed (stale-while-revalidate applies).
fn thermal(cold: bool) -> &'static str {
    if cold { "cold" } else { "warm" }
}

/// A render-relevant content edit was dispatched.
pub fn trace_edit_dispatch(
    d: &PreviewDiag,
    before_revision: u64,
    after_revision: u64,
    generation: u64,
    cold: bool,
) {
    if !is_enabled() {
        return;
    }
    d.event(
        "edit",
        "dispatch",
        chain_corr(after_revision, generation),
        before_revision as i64,
        Some(thermal(cold).to_string()),
    );
}

/// Render caches were invalidated after a content edit.
pub fn trace_invalidation(d: &PreviewDiag, revision: u64, generation: u64, cold: bool) {
    if !is_enabled() {
        return;
    }
    d.event(
        "edit",
        "invalidate",
        chain_corr(revision, generation),
        0,
        Some(thermal(cold).to_string()),
    );
}

/// A snapshot rebuild started for the given expected revision.
pub fn trace_rebuild_start(d: &PreviewDiag, revision: u64, generation: u64) {
    if !is_enabled() {
        return;
    }
    d.event(
        "edit",
        "rebuild-start",
        chain_corr(revision, generation),
        0,
        None,
    );
}

/// A snapshot rebuild finished. `published` distinguishes a published result
/// from one discarded as stale; `elapsed_us` is the rebuild duration.
pub fn trace_rebuild_end(
    d: &PreviewDiag,
    revision: u64,
    generation: u64,
    elapsed_us: u64,
    published: bool,
) {
    if !is_enabled() {
        return;
    }
    d.event(
        "edit",
        if published {
            "rebuild-published"
        } else {
            "rebuild-discarded-stale"
        },
        chain_corr(revision, generation),
        elapsed_us as i64,
        None,
    );
}

/// The first ORPV frame carrying this content revision was actually sent to
/// the frontend canvas. Emits once per revision via an atomic compare.
pub fn trace_first_frame_sent(
    d: &PreviewDiag,
    revision: u64,
    generation: u64,
    frame_index: u64,
    transport_sequence: u64,
    time_us: i64,
) {
    if !is_enabled() {
        return;
    }
    let prev = FIRST_FRAME_REV.swap(revision, Ordering::AcqRel);
    if prev == revision {
        return;
    }
    let mut corr = chain_corr(revision, generation);
    corr.frame_index = frame_index;
    corr.transport_sequence = transport_sequence;
    corr.time_us = time_us;
    d.event("edit", "first-frame-sent", corr, 0, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TRACE_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn correlation_chain_carries_one_identity_with_cold_warm() {
        let _guard = TRACE_TEST_LOCK.lock().unwrap();
        set_enabled(true);
        let d = PreviewDiag::new();
        trace_edit_dispatch(&d, 4, 5, 9, true);
        trace_invalidation(&d, 5, 9, true);
        trace_rebuild_start(&d, 5, 9);
        trace_rebuild_end(&d, 5, 9, 1_234, true);
        trace_first_frame_sent(&d, 5, 9, 42, 7, 1_400_000);

        let events = d.events();
        let kinds: Vec<&str> = events.iter().map(|e| e.kind).collect();
        for kind in [
            "dispatch",
            "invalidate",
            "rebuild-start",
            "rebuild-published",
            "first-frame-sent",
        ] {
            assert!(kinds.contains(&kind), "missing chain event {kind}");
        }
        let first = events.iter().find(|e| e.kind == "dispatch").unwrap();
        assert_eq!(first.corr.revision, 5);
        assert_eq!(first.corr.generation, 9);
        assert_eq!(first.message.as_deref(), Some("cold"));
        assert_eq!(first.detail, 4); // before revision
        let frame = events.iter().find(|e| e.kind == "first-frame-sent").unwrap();
        assert_eq!(frame.corr.frame_index, 42);
        assert_eq!(frame.corr.transport_sequence, 7);
        assert_eq!(frame.corr.revision, 5);
    }

    #[test]
    fn first_frame_event_is_emitted_once_per_revision() {
        let _guard = TRACE_TEST_LOCK.lock().unwrap();
        set_enabled(true);
        let d = PreviewDiag::new();
        // Force a fresh dedup window with a revision unused by other tests.
        let rev = 9_001;
        trace_first_frame_sent(&d, rev, 1, 1, 1, 0);
        trace_first_frame_sent(&d, rev, 1, 2, 2, 0);
        trace_first_frame_sent(&d, rev, 1, 3, 3, 0);
        let count = d
            .events()
            .iter()
            .filter(|e| e.kind == "first-frame-sent" && e.corr.revision == rev)
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn disabled_tracing_emits_nothing() {
        let _guard = TRACE_TEST_LOCK.lock().unwrap();
        let d = PreviewDiag::new();
        set_enabled(false);
        trace_rebuild_start(&d, 9_002, 1);
        assert!(d.events().is_empty());
        set_enabled(true);
    }
}
