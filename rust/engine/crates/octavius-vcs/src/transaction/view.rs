//! Derived `TransactionView` computed by folding append-only events over intent (§10.8).
//!
//! Replaying the journal is deterministic and idempotent.
//! No code reads status directly from disk; status is always folded from the event stream.

use super::event::{TransactionEvent, TransactionEventKind};
use super::intent::TransactionIntent;
use super::types::{PublicationStage, TransactionStatus};
use std::io;

/// Legal `(current, next)` status transitions. Everything else is rejected at
/// the fold so corrupted/tampered journals cannot silently canonicalize into
/// a terminal state nobody authorized. Idempotent re-recording of the same
/// status (duplicate events) is always legal.
fn is_legal_transition(current: TransactionStatus, next: TransactionStatus) -> bool {
    use TransactionStatus::*;
    if current == next {
        return true;
    }
    match current {
        // Once terminal, no further status event may change the story.
        Committed | RolledBack => false,
        Pending => matches!(next, Committed | RolledBack | Conflict | RecoveryRequired),
        Conflict => matches!(next, Committed | RolledBack | RecoveryRequired),
        RecoveryRequired => matches!(next, Committed | RolledBack | Conflict),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionView {
    pub intent: TransactionIntent,
    pub status: TransactionStatus,
    pub publication_stage: PublicationStage,
    pub compensation_started: bool,
    pub compensation_completed: bool,
    pub compensated_by_txn_id: Option<String>,
    pub compensation_of: Option<String>,
    pub last_seq: u64,
}

impl TransactionView {
    /// Folds an event stream over the immutable intent.
    pub fn fold(events: &[TransactionEvent], intent: &TransactionIntent) -> io::Result<Self> {
        let mut status = TransactionStatus::Pending;
        let mut publication_stage = PublicationStage::NotStarted;
        let mut compensation_started = false;
        let mut compensation_completed = false;
        let mut compensated_by_txn_id = None;
        let mut compensation_of = intent.compensates_txn_id.clone();
        let mut last_seq = 0u64;

        for event in events {
            if event.txn_id != intent.id {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "Journal event txn_id '{}' mismatch with intent '{}'",
                        event.txn_id, intent.id
                    ),
                ));
            }

            // Verify seq monotonicity (duplicate seq allowed only for idempotent duplicate events)
            if event.seq < last_seq {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "Non-monotonic sequence in transaction journal: {} < {}",
                        event.seq, last_seq
                    ),
                ));
            }
            last_seq = event.seq;

            match event.kind {
                TransactionEventKind::Pending => {
                    status = fail_closed_step(status, TransactionStatus::Pending)?;
                }
                TransactionEventKind::Committed => {
                    status = fail_closed_step(status, TransactionStatus::Committed)?;
                }
                TransactionEventKind::RolledBack => {
                    status = fail_closed_step(status, TransactionStatus::RolledBack)?;
                    if let Some(ref comp) = event.compensated_by_txn_id {
                        compensated_by_txn_id = Some(comp.clone());
                    }
                }
                TransactionEventKind::Conflict => {
                    status = fail_closed_step(status, TransactionStatus::Conflict)?;
                }
                TransactionEventKind::RecoveryRequired => {
                    status = fail_closed_step(status, TransactionStatus::RecoveryRequired)?;
                }
                TransactionEventKind::Resolved => {
                    status = fail_closed_step(status, TransactionStatus::Committed)?;
                }
                TransactionEventKind::Abandoned => {
                    status = fail_closed_step(status, TransactionStatus::RolledBack)?;
                }
                TransactionEventKind::CompensationStarted => {
                    compensation_started = true;
                    if let Some(ref orig) = event.compensates_txn_id {
                        compensation_of = Some(orig.clone());
                    }
                }
                TransactionEventKind::CompensationCompleted => {
                    // A completion with no recorded start is impossible in an
                    // honest journal; treat it as evidence of tampering or a
                    // lost `CompensationStarted` breadcrumb and block, never
                    // accept it as authoritative.
                    if !compensation_started {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Journal records CompensationCompleted with no preceding CompensationStarted \
                             (corrupt or tampered journal); refusing to fold it as authoritative",
                        ));
                    }
                    compensation_completed = true;
                    if let Some(ref comp) = event.compensated_by_txn_id {
                        compensated_by_txn_id = Some(comp.clone());
                    }
                    if let Some(ref orig) = event.compensates_txn_id {
                        compensation_of = Some(orig.clone());
                    }
                }
                TransactionEventKind::RefsBeforeEvidence => {
                    // Persistent evidence — no fold semantics.
                }
                TransactionEventKind::RefsTransitionPrepared => {
                    // Evidence breadcrumb — no fold semantics; publication facts come from refs.
                    publication_stage = publication_stage.max(PublicationStage::RefsPublished);
                }
                TransactionEventKind::RefsTransitionApplied => {
                    // Audit breadcrumb after publication — no fold semantics.
                    publication_stage = publication_stage.max(PublicationStage::RefsPublished);
                }
                TransactionEventKind::RefsPublished => {
                    publication_stage = publication_stage.max(PublicationStage::RefsPublished);
                }
                TransactionEventKind::WorkingFileStaged => {
                    publication_stage = publication_stage.max(PublicationStage::WorkingFileStaged);
                }
                TransactionEventKind::WorkingFileSwapped => {
                    publication_stage = publication_stage.max(PublicationStage::WorkingFileSwapped);
                }
                TransactionEventKind::Verified => {
                    publication_stage = publication_stage.max(PublicationStage::Verified);
                }
            }
        }

        Ok(Self {
            intent: intent.clone(),
            status,
            publication_stage,
            compensation_started,
            compensation_completed,
            compensated_by_txn_id,
            compensation_of,
            last_seq,
        })
    }
}

fn fail_closed_step(
    current: TransactionStatus,
    next: TransactionStatus,
) -> io::Result<TransactionStatus> {
    if !is_legal_transition(current, next) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "Illegal transaction status transition {current:?} -> {next:?} in journal (corrupt or tampered journal); refusing to fold it as authoritative"
            ),
        ));
    }
    Ok(next)
}
