//! Whole-manifest refs publication protocol (M-5 Batch A).
//!
//! Every refs-bearing mutation funnels through [`publish_refs_transitions`],
//! which:
//!   1. verifies the freshly-loaded manifest against the durable before-image
//!      evidence (when supplied — see [`RefsEvidence`]),
//!   2. applies caller-supplied manifest mutations to one manifest value,
//!   3. bumps the manifest generation exactly once,
//!   4. sets `updated_by_txn = Some(<tx_id>)`,
//!   5. persists `RefsTransitionPrepared` with the target-image evidence
//!      (`target_manifest_hash`, `target_generation`,
//!      `target_updated_by_txn`, ordered typed transitions) BEFORE publication,
//!   6. atomically saves the manifest (generation CAS `old_gen + 1`),
//!   7. appends `RefsPublished` and one `RefsTransitionApplied` per transition
//!      (deterministic declared order).
//!
//! Refs recovery MUST classify publication from the durable evidence — never
//! from individual breadcrumbs. [`classify_refs_publication`] is that classifier.
//!
//! All refs publication happens under the repository lock; this module is
//! `pub(crate)` throughout.

use super::{TransactionEvent, TransactionEventKind};
use crate::canonical::canonical_json_hash;
use crate::repository::{RefsManifest, Repository};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

/// Durable before-image evidence for a transaction's whole refs publication,
/// persisted in the journal at begin time as a `RefsBeforeEvidence` event.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RefsBeforeEvidence {
    /// Complete before-image (including generation and updated_by_txn).
    pub before_manifest: Value,
    /// Canonical SHA-256 of `before_manifest` (deterministic hash-only evidence).
    pub before_manifest_hash: String,
    pub before_generation: u64,
    pub before_updated_by_txn: Option<String>,
}

impl RefsBeforeEvidence {
    /// Builds the durable before-image evidence for `manifest` — the exact
    /// snapshot of the refs state at the transaction's publication boundary.
    /// Public: used by crash-recovery fixtures in the integration suite to
    /// journal evidence-bearing transactions.
    pub fn from_manifest(manifest: &RefsManifest) -> std::io::Result<Self> {
        let before_manifest = manifest.to_value();
        Ok(Self {
            before_manifest: before_manifest.clone(),
            before_manifest_hash: crate::canonical::canonical_json_hash(&before_manifest)?,
            before_generation: manifest.generation,
            before_updated_by_txn: manifest.updated_by_txn.clone(),
        })
    }

    /// Journals this evidence as a `RefsBeforeEvidence` event for `txn_id`.
    /// Shared by `TransactionManager::begin` and the migration runner so the
    /// payload shape cannot drift between the two. Public for integration-suite
    /// crash fixtures.
    pub fn journal(
        repo_root: &Path,
        txn_id: &str,
        evidence: &Self,
    ) -> std::io::Result<()> {
        let seq = journal_next_seq(repo_root, txn_id)?;
        let event = TransactionEvent::new(seq, txn_id, TransactionEventKind::RefsBeforeEvidence, None, None, None)
            .with_payload(json!({
                "before_manifest": evidence.before_manifest,
                "before_manifest_hash": evidence.before_manifest_hash,
                "before_generation": evidence.before_generation,
                "before_updated_by_txn": evidence.before_updated_by_txn,
            }));
        TransactionEvent::append(repo_root, &event)
    }
}
/// Reads the durable before-image evidence for a transaction from its journal.
/// Returns `Ok(None)` if no evidence event exists (legacy transactions).
pub(crate) fn read_before_evidence(
    repo_root: &Path,
    txn_id: &str,
) -> std::io::Result<Option<RefsBeforeEvidence>> {
    let events = TransactionEvent::read_journal(repo_root, txn_id)?;
    let mut evidence: Option<RefsBeforeEvidence> = None;
    for e in events {
        if e.kind == TransactionEventKind::RefsBeforeEvidence {
            if let Some(p) = e.payload.as_ref() {
                let before_manifest = p.get("before_manifest").ok_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, "RefsBeforeEvidence carries no before_manifest")
                })?.clone();
                let before_manifest_hash = p.get("before_manifest_hash")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        std::io::Error::new(std::io::ErrorKind::InvalidData, "RefsBeforeEvidence carries no before_manifest_hash")
                    })?
                    .to_string();
                let before_generation = p.get("before_generation")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| {
                        std::io::Error::new(std::io::ErrorKind::InvalidData, "RefsBeforeEvidence carries no before_generation")
                    })?;
                let before_updated_by_txn = match p.get("before_updated_by_txn") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) => Some(s.clone()),
                    Some(_) => {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "RefsBeforeEvidence carries a non-string before_updated_by_txn",
                        ))
                    }
                };
                evidence = Some(RefsBeforeEvidence {
                    before_manifest,
                    before_manifest_hash,
                    before_generation,
                    before_updated_by_txn,
                });
            }
        }
    }
    Ok(evidence)
}

/// Reads the durable `RefsTransitionPrepared` payload journaled before
/// publication, if any. `Ok(None)` means no prepared evidence was journaled
/// (crash before publication completed, or legacy journals). Journal read
/// failure propagates — callers must not treat an unreadable journal as
/// "no evidence".
pub(crate) fn read_prepared_payload(
    repo_root: &Path,
    txn_id: &str,
) -> std::io::Result<Option<Value>> {
    let events = TransactionEvent::read_journal(repo_root, txn_id)?;
    let mut prepared: Option<Value> = None;
    for e in events {
        if e.kind == TransactionEventKind::RefsTransitionPrepared {
            if let Some(p) = e.payload.as_ref() {
                prepared = Some(p.clone());
            }
        }
    }
    Ok(prepared)
}

/// Marker prefix of the error returned when the refs manifest was DURABLY
/// published but the post-publication `RefsPublished`/`RefsTransitionApplied`
/// breadcrumb could not be journaled. This condition must NEVER route into
/// compensation (that would roll back a complete, durable publication); the
/// caller must transition the transaction to `RecoveryRequired`.
pub(crate) const REFS_PUBLISHED_BREADCRUMB_LOST: &str = "RefsPublishedBreadcrumbLost";

/// True when `error` reports the post-publication breadcrumb failure class
/// (durable publication happened; the breadcrumb did not).
pub(crate) fn is_breadcrumb_lost(error: &std::io::Error) -> bool {
    error.to_string().starts_with(REFS_PUBLISHED_BREADCRUMB_LOST)
}

/// Typed reference transition emitted per refs publication. The declared list
/// is persisted with `RefsTransitionPrepared` BEFORE the refs are written, and
/// is journaled one-per-transition after publication in the same index order.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RefsTransition {
    /// Stable per-transaction identity (uuid at prepare time).
    pub transition_id: String,
    /// 0-based index within the transaction's declared transition list.
    pub transition_index: u32,
    pub op: String,
    pub r#ref: Value,
    pub before: Value,
    pub after: Value,
}

/// Recovery-visible classification of the whole refs publication boundary.
/// Physical publication is classified ONLY by whole-manifest evidence —
/// never by counting breadcrumbs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefsPublicationClassification {
    /// Exact before-image observed; refs publication did not happen.
    NotPublished,
    /// Exact target-image observed; refs publication happened.
    Published,
    /// Neither image, hash/decode mismatch, or journals and filesystem disagree.
    Inconsistent,
}

fn journal_next_seq(repo_root: &Path, txn_id: &str) -> std::io::Result<u64> {
    let events = TransactionEvent::read_journal(repo_root, txn_id)?;
    Ok(events.iter().map(|e| e.seq + 1).max().unwrap_or(2))
}

fn append(root: &Path, tx_id: &str, kind: TransactionEventKind) -> std::io::Result<()> {
    let seq = journal_next_seq(root, tx_id)?;
    TransactionEvent::append(root, &TransactionEvent::new(seq, tx_id, kind, None, None, None))
}

fn append_with_payload(
    root: &Path,
    tx_id: &str,
    kind: TransactionEventKind,
    payload: Value,
) -> std::io::Result<()> {
    let seq = journal_next_seq(root, tx_id)?;
    TransactionEvent::append(
        root,
        &TransactionEvent::new(seq, tx_id, kind, None, None, None).with_payload(payload),
    )
}

/// Publishes the caller-supplied whole-manifest refs publication against the
/// repository at `repo_root`. `repo` short-circuits to interior calls.
pub(crate) fn publish_refs_transitions_on_path(
    repo_root: &Path,
    tx_id: &str,
    before: RefsManifest,
    transitions: Vec<RefsTransition>,
    before_evidence: Option<&RefsBeforeEvidence>,
    apply: impl FnOnce(&mut RefsManifest),
) -> std::io::Result<()> {
    // The `untracked_*` publications never registered an intent, so they are
    // invisible to the recovery inventory and to `check_recovery_required`.
    // Gate them here to at least serialize behind any pending recovery instead
    // of interleaving durable refs state during one. Real transactions are gated
    // by `begin` already; this is the backstop for pseudo-transactions.
    if tx_id.starts_with("untracked_") {
        crate::transaction::TransactionManager::check_recovery_required(repo_root)?;
    }
    // 1. verify the freshly-loaded manifest against the durable before-image.
    let old_generation = before.generation;
    let before_hash = before.canonical_hash()?;
    if let Some(ev) = before_evidence {
        let current_hash = before_hash.clone();
        if current_hash != ev.before_manifest_hash {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!(
                    "RefsBeforeImageMismatch: manifest drifted before publication \
                     (expected hash {}, found {}). Refusing to publish against an \
                     unverified manifest.",
                    ev.before_manifest_hash, current_hash
                ),
            ));
        }
    }

    // 2. construct the target image.
    let mut manifest = before;
    apply(&mut manifest);
    manifest.generation = old_generation + 1;
    manifest.updated_by_txn = Some(tx_id.to_string());

    let target_manifest_hash = manifest.canonical_hash()?;

    // 3. durable intent-to-publication breadcrumb: full target-image evidence
    //    persisted BEFORE refs are written.
    append_with_payload(
        repo_root,
        tx_id,
        TransactionEventKind::RefsTransitionPrepared,
        json!({
            "target_manifest_hash": target_manifest_hash,
            "target_generation": manifest.generation,
            "target_updated_by_txn": tx_id,
            "transitions": transitions,
        }),
    )?;

    // 4. Atomic whole-manifest publication (sole authoritative refs point).
    //    On-disk CAS: the save re-reads refs.json and requires the exact
    //    before-image (generation AND canonical hash) observed at load time.
    manifest.save_verified(repo_root, old_generation, &before_hash)?;

    // 5. Post-publication breadcrumbs. The publication is DURABLE at this
    //    point; a breadcrumb failure must never route into compensation.
    //    On failure, journal RecoveryRequired and return a marked error that
    //    compensation_error recognizes as "durable publication, lost
    //    breadcrumb" — the caller blocks mutations and recovery reconciles
    //    from the durable publication evidence.
    let breadcrumb_result = (|| -> std::io::Result<()> {
        #[cfg(test)]
        {
            if crate::transaction::refs_publication::test_faults::take_refs_published_append_failure(repo_root) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "injected RefsPublished append failure (M-5 fault seam)",
                ));
            }
        }
        append(repo_root, tx_id, TransactionEventKind::RefsPublished)?;
        for transition in &transitions {
            append_with_payload(
                repo_root,
                tx_id,
                TransactionEventKind::RefsTransitionApplied,
                serde_json::to_value(transition).map_err(|e| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, format!("serialize transition: {e}"))
                })?,
            )?;
        }
        Ok(())
    })();
    if let Err(breadcrumb_err) = breadcrumb_result {
        let msg = format!(
            "{REFS_PUBLISHED_BREADCRUMB_LOST}: refs manifest was durably published at generation {} \
             (updated_by_txn '{}') but the post-publication breadcrumb could not be journaled: {breadcrumb_err}. \
             Recovery must reconcile from the durable publication evidence; do not roll back.",
            manifest.generation,
            tx_id,
        );
        // The caller (compensation_error) journals the RecoveryRequired event with
        // proper error handling; this path only returns the marked error.
        return Err(std::io::Error::new(std::io::ErrorKind::Other, msg));
    }
    Ok(())
}

/// Publishes against a `Repository` handle.
pub(crate) fn publish_refs_transitions(
    repo: &Repository,
    tx_id: &str,
    before: RefsManifest,
    transitions: Vec<RefsTransition>,
    before_evidence: Option<&RefsBeforeEvidence>,
    apply: impl FnOnce(&mut RefsManifest),
) -> std::io::Result<()> {
    publish_refs_transitions_on_path(&repo.root, tx_id, before, transitions, before_evidence, apply)
}

/// Path-based call for in-place safety-pin helpers.
pub(crate) fn publish_refs_transitions_path(
    repo_root: &Path,
    tx_id: &str,
    before: RefsManifest,
    transitions: Vec<RefsTransition>,
    before_evidence: Option<&RefsBeforeEvidence>,
    apply: impl FnOnce(&mut RefsManifest),
) -> std::io::Result<()> {
    publish_refs_transitions_on_path(repo_root, tx_id, before, transitions, before_evidence, apply)
}

/// Classifies publication from durable evidence only — the before-image from
/// the transaction's `RefsBeforeEvidence` journal event and the target evidence
/// from the `RefsTransitionPrepared` journal event — against the current
/// manifest. Fail-closed: any missing or mismatching evidence yields a
/// non-`Published`/`NotPublished` outcome, never silent recovery.
///
/// Classification table:
/// - current == before-image                       -> `NotPublished`
///   (whether or not a `RefsTransitionPrepared` was journaled: the publication
///   never happened, so nothing may be restored and nothing may commit.)
/// - current == prepared target                     -> `Published`
/// - anything else (including missing before image, missing target evidence,
///   or hash mismatch)                              -> `Inconsistent`
pub fn classify_refs_publication(
    before_evidence: Option<&RefsBeforeEvidence>,
    prepared_payload: Option<&Value>,
    current_manifest: &RefsManifest,
) -> std::io::Result<RefsPublicationClassification> {
    let current_value = current_manifest.to_value();
    let current_hash = canonical_json_hash(&current_value)?;

    let before_hash = match before_evidence {
        Some(ev) => canonical_json_hash(&ev.before_manifest)?,
        // No before-image evidence at all: there is no honest way to prove
        // either outcome from durable state. Fail closed — never guess.
        None => return Ok(RefsPublicationClassification::Inconsistent),
    };
    if before_hash == current_hash {
        return Ok(RefsPublicationClassification::NotPublished);
    }
    match prepared_payload
        .and_then(|v| v.get("target_manifest_hash"))
        .and_then(Value::as_str)
    {
        Some(t) if t == current_hash => Ok(RefsPublicationClassification::Published),
        // Drifted from the before-image with no target evidence proving where
        // it landed (or contradicting the before-image): Inconsistent, never
        // a silent pass.
        _ => Ok(RefsPublicationClassification::Inconsistent),
    }
}

/// Fresh per-publication transition UUID.
pub fn refs_transition_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Test-only fault seam: lets a crate-internal witness make the post-publication
/// `RefsPublished` breadcrumb append fail deterministically for ONE repository
/// root. The publication itself is unaffected; only the breadcrumb fails.
/// Per-root, single-shot — each armed repository root is consumed exactly once,
/// and root identities are path-matched so unrelated concurrent tests never see it.
#[cfg(test)]
pub(crate) mod test_faults {
    use std::path::Path;
    use std::sync::Mutex;

    static REFS_PUBLISHED_APPEND_FAILS: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// Arm the fault for exactly `repo_root` (the publishing repository root).
    pub fn arm_refs_published_append_failure(repo_root: &Path) {
        REFS_PUBLISHED_APPEND_FAILS
            .lock()
            .unwrap()
            .push(repo_root.to_string_lossy().into_owned());
    }

    /// Consume the fault. Returns true only if `repo_root` was armed, and disarms
    /// it at that moment; other roots stay armed.
    pub fn take_refs_published_append_failure(repo_root: &Path) -> bool {
        let mut guard = REFS_PUBLISHED_APPEND_FAILS.lock().unwrap();
        let target = repo_root.to_string_lossy().into_owned();
        if let Some(pos) = guard.iter().position(|r| r == &target) {
            guard.remove(pos);
            true
        } else {
            false
        }
    }
}

/// For tests only: canonicalize a manifest value into its deterministic bytes.
#[cfg(test)]
pub fn canonical_manifest_bytes(value: &Value) -> std::io::Result<Vec<u8>> {
    crate::canonical::canonical_json_encode(value)
}

/// For tests only: parse a `RefsTransitionPrepared` payload into a typed list of
/// `RefsTransition` records, validating all mandatory fields.
#[cfg(test)]
pub fn parse_prepared_transitions(payload: &Value) -> std::io::Result<Vec<RefsTransition>> {
    let v = payload.get("transitions").ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "prepared payload carries no transitions list",
        )
    })?;
    serde_json::from_value(v.clone()).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, format!("parse transitions: {e}"))
    })
}
