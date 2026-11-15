//! Transaction manager protecting VCS operations across references and project state (§10.8).
//!
//! Submodules:
//! - `types`: Core enums and snapshot data structures
//! - `intent`: Immutable `TransactionIntent` written once
//! - `event`: Append-only `TransactionEvent` journal (`.events.jsonl`)
//! - `view`: Derived `TransactionView` folded from event stream
//! - `staging`: Out-of-place staging object and atomic working-file swap
//! - `lock`: OS-level exclusive repository lock
//! - `recovery`: Step 0 / Step 1 crash recovery and post-publication resolution
//! - `manager`: High-level lifecycle coordinator

pub mod conflict;
pub mod event;
pub mod intent;
pub mod lock;
pub mod manager;
pub mod recovery;
pub mod refs_publication;
pub mod staging;
pub mod types;
pub mod view;

pub use conflict::ConflictResolver;
pub use event::{TransactionEvent, TransactionEventKind};
pub use intent::TransactionIntent;
pub use lock::RepoLock;
pub use manager::{TransactionManager, TransactionRecord};
pub use recovery::RecoveryEngine;
pub(crate) use refs_publication::{
    classify_refs_publication, refs_transition_id, read_before_evidence, read_prepared_payload, is_breadcrumb_lost,
    RefsBeforeEvidence, RefsPublicationClassification, RefsTransition,
};
pub(crate) use crate::repository::refs_manifest::is_projection_sync_lost;
/// Marker prefix of a marked error returned when refs were durably published but
/// the `Committed` journal event could not be appended. This class must reach
/// `compensation_error` unchanged (never rolled back) — the durable publication
/// is the committed state.
pub(crate) const REFS_PUBLISHED_COMMIT_LOST: &str = "RefsPublishedCommitLost";
/// True when `error` reports the `RefsPublishedCommitLost` marker (durable
/// publication landed; the `Committed` event did not).
pub(crate) fn is_commit_lost(error: &std::io::Error) -> bool {
    error.to_string().starts_with(REFS_PUBLISHED_COMMIT_LOST)
}
pub use staging::StagingManager;
pub use types::{
    PostPublicationResolution, PublicationStage, RecoveryPolicy, RefsManifestSnapshot,
    TransactionKind, TransactionStatus, TransactionType, WorkingSnapshot,
};
pub use view::TransactionView;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::Repository;
    use tempfile::tempdir;

    #[test]
    fn transaction_lifecycle_and_rollback() {
        let dir = tempdir().unwrap();
        let repo = Repository::open_or_init(dir.path(), "test_proj").unwrap();

        // 1. Begin
        let tx = TransactionManager::begin(
            &repo,
            TransactionType::SaveVersion,
            serde_json::json!({"test": true}),
            Some("target_hash_placeholder".to_string()),
        )
        .unwrap();
        assert_eq!(tx.status, TransactionStatus::Pending);

        // Verify intent is written and event journal has Pending
        let view = TransactionManager::load_view(&repo.root, &tx.tx_id).unwrap();
        assert_eq!(view.status, TransactionStatus::Pending);

        // 2. Rollback
        let rolled = TransactionManager::rollback(&repo, tx, "Test failure").unwrap();
        assert_eq!(rolled.status, TransactionStatus::RolledBack);

        // Verify folded view reflects RolledBack
        let view_after = TransactionManager::load_view(&repo.root, &rolled.tx_id).unwrap();
        assert_eq!(view_after.status, TransactionStatus::RolledBack);
    }

    fn dummy_snapshot() -> crate::transaction::RefsManifestSnapshot {
        use std::collections::HashMap;
        crate::transaction::RefsManifestSnapshot {
            head: crate::repository::refs_manifest::HeadRef {
                branch: Some("main".into()),
                detached_commit: None,
            },
            branches: HashMap::new(),
            branch_meta: HashMap::new(),
            milestones: HashMap::new(),
            milestone_meta: HashMap::new(),
            safety: HashMap::new(),
        }
    }

    fn dummy_intent(id: &str) -> crate::transaction::TransactionIntent {
        use super::*;
        let before = WorkingSnapshot::default();
        crate::transaction::TransactionIntent {
            id: id.into(),
            operation: TransactionType::SaveVersion,
            before: before.clone(),
            target: before,
            target_project_staging_ref: "target".into(),
            target_project_hash: "target_hash".into(),
            working_temp_ref: None,
            refs_generation_before: 1,
            refs_generation_target: 2,
            refs_before: dummy_snapshot(),
            refs_target: dummy_snapshot(),
            kind: TransactionKind::Forward,
            compensates_txn_id: None,
            recovery_policy: RecoveryPolicy::CompleteTarget,
            metadata: serde_json::json!({}),
            created_at_ms: 0,
        }
    }

    fn evt(seq: u64, txn_id: &str, kind: super::event::TransactionEventKind) -> super::event::TransactionEvent {
        super::event::TransactionEvent {
            seq,
            txn_id: txn_id.into(),
            kind,
            compensates_txn_id: None,
            compensated_by_txn_id: None,
            note: None,
            payload: None,
            timestamp_ms: 0,
        }
    }

    #[test]
    fn fold_rejects_illegal_status_transition_after_terminal() {
        use super::event::TransactionEventKind as K;
        use super::view::TransactionView;

        let intent = dummy_intent("tx_t_fold_illegal");
        let events = vec![
            evt(1, &intent.id, K::Pending),
            evt(2, &intent.id, K::RolledBack),
            evt(3, &intent.id, K::Committed),
        ];
        let err = TransactionView::fold(&events, &intent).unwrap_err();
        assert!(
            err.to_string().contains("Illegal transaction status transition"),
            "{err}"
        );
    }

    #[test]
    fn fold_rejects_unmatched_compensation_completion() {
        use super::event::TransactionEventKind as K;
        use super::view::TransactionView;

        let intent = dummy_intent("tx_t_fold_unmatched");
        let events = vec![evt(1, &intent.id, K::Pending), evt(2, &intent.id, K::CompensationCompleted)];
        let err = TransactionView::fold(&events, &intent).unwrap_err();
        assert!(err.to_string().contains("CompensationCompleted"), "{err}");
    }

    #[test]
    fn fold_accepts_conflict_then_resolved_and_matched_compensation() {
        use super::event::TransactionEventKind as K;
        use super::view::TransactionView;

        let intent = dummy_intent("tx_t_fold_legal");
        let legal = vec![evt(1, &intent.id, K::Pending), evt(2, &intent.id, K::Conflict), evt(3, &intent.id, K::Resolved)];
        let view = TransactionView::fold(&legal, &intent).unwrap();
        assert_eq!(view.status, TransactionStatus::Committed);

        let matched = vec![
            evt(1, &intent.id, K::Pending),
            evt(2, &intent.id, K::Conflict),
            evt(3, &intent.id, K::CompensationStarted),
            evt(4, &intent.id, K::CompensationCompleted),
            evt(5, &intent.id, K::RecoveryRequired),
        ];
        let view = TransactionView::fold(&matched, &intent).unwrap();
        assert_eq!(view.status, TransactionStatus::RecoveryRequired);
        assert!(view.compensation_completed);
    }
}
