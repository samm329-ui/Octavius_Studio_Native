//! Explicit recovery and resolution paths for Conflict and RecoveryRequired transactions (§10.8, §15.8).

use super::event::{TransactionEvent, TransactionEventKind};
use super::manager::TransactionManager;
use super::staging::StagingManager;
use super::types::TransactionStatus;
use crate::canonical::canonicalize_project;
use crate::repository::{RefsManifest, Repository};
use octavius_core::model::Project;
use std::fs;
use std::io;

pub struct ConflictResolver;

/// Appends a `RecoveryRequired` diagnostic to `txn_id`'s journal, preserving any
/// append failure in the returned `io::Error` rather than swallowing it to stderr only.
fn append_recovery_required_or_enrich(
    repo_root: &std::path::Path,
    seq: u64,
    txn_id: &str,
    note: &str,
    err_msg: &str,
) -> io::Error {
    let event = TransactionEvent::new(
        seq,
        txn_id,
        TransactionEventKind::RecoveryRequired,
        None,
        None,
        Some(note.to_string()),
    );
    match TransactionEvent::append(repo_root, &event) {
        Ok(()) => io::Error::new(io::ErrorKind::Other, err_msg.to_string()),
        Err(append_err) => {
            eprintln!(
                "octavius-vcs: additionally, journal append for RecoveryRequired failed for transaction '{}': {append_err}. \
                 The repository may not be self-describing as blocked; reconcile manually before any mutation or GC.",
                txn_id
            );
            io::Error::new(
                io::ErrorKind::Other,
                format!(
                    "{err_msg}; additionally, journal append for RecoveryRequired failed: {append_err}. \
                     Reconcile manually before any mutation or GC."
                ),
            )
        }
    }
}

impl ConflictResolver {
    /// Explicitly abandons a conflicted transaction, restoring the pre-transaction state
    /// at a monotonic new generation (`generation + 1`) and cleaning up staging only afterward.
    /// The restore is published through the shared refs publication funnel: before-image
    /// verification, `RefsTransitionPrepared` journaled before the write, CAS on the
    /// on-disk manifest, restored-image verification afterward. A restore is refused
    /// when the current manifest is neither the transaction's before nor its target
    /// image — an unrelated publication is never overwritten by an abandon.
    pub fn abandon_conflict(repo: &Repository, txn_id: &str) -> io::Result<()> {
        let _lock = crate::transaction::RepoLock::acquire(&repo.root, "conflict_abandon")?;
        let view = TransactionManager::load_view(&repo.root, txn_id)?;
        if !view.status.blocks_mutations() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Transaction '{txn_id}' is not in a blocking state ({:?})", view.status),
            ));
        }

        let current = RefsManifest::load(&repo.root)?;

        // Classify the transaction's own publication before deciding what may be restored.
        let before_evidence = crate::transaction::read_before_evidence(&repo.root, txn_id)?;
        let prepared = crate::transaction::read_prepared_payload(&repo.root, txn_id)?;
        let classification = crate::transaction::classify_refs_publication(
            before_evidence.as_ref(),
            prepared.as_ref(),
            &current,
        )?;

        if matches!(classification, crate::transaction::RefsPublicationClassification::Inconsistent) {
            let reason = "AbandonRefused: abandon refused — current refs state is neither the exact before-image nor the exact target-image of the conflicted transaction; refusing to overwrite an unrelated publication. Reconcile explicitly (resolve_conflict, or inspect the journal) before abandoning.";
            return Err(append_recovery_required_or_enrich(
                &repo.root,
                view.last_seq + 1,
                txn_id,
                reason,
                "RecoveryRequired: abandon refused — current refs state is neither the exact before-image nor the exact target-image of the conflicted transaction; refusing to overwrite an unrelated publication. Reconcile explicitly (resolve_conflict, or inspect the journal) before abandoning.",
            ));
        }

        // The abandon restore is its OWN funnel publication with its own journal
        // and evidence; the original transaction's evidence is used only for the
        // classification gate against overwriting an unrelated manifest.
        let abandon_id = format!("abandon_{txn_id}");
        let abandon_before = crate::transaction::RefsBeforeEvidence::from_manifest(&current)?;
        crate::transaction::RefsBeforeEvidence::journal(&repo.root, &abandon_id, &abandon_before)?;

        let transition = crate::transaction::RefsTransition {
            transition_id: crate::transaction::refs_transition_id(),
            transition_index: 0,
            op: "conflict_abandon_restore".to_string(),
            r#ref: serde_json::json!({"scope": "whole_manifest"}),
            before: current.to_value(),
            after: view.intent.refs_before
                .to_manifest(current.generation + 1, Some(abandon_id.clone()))
                .to_value(),
        };
        if let Err(funnel_err) = crate::transaction::refs_publication::publish_refs_transitions_path(
            &repo.root,
            &abandon_id,
            current,
            vec![transition],
            Some(&abandon_before),
            |m| {
                *m = view
                    .intent
                    .refs_before
                    .to_manifest(m.generation + 1, Some(abandon_id.clone()))
            },
        ) {
            // The abandon restore itself has durably published (or journal-semantics broke);
            // never let it escape without marking the repository as blocked.
            if crate::transaction::is_projection_sync_lost(&funnel_err)
                || crate::transaction::is_breadcrumb_lost(&funnel_err)
            {
                // Reload and reclassify to report the precise state to the journal
                // rather than an opaque marker-matched class.
                let observed = match RefsManifest::load(&repo.root) {
                    Ok(m) => {
                        let cls = crate::transaction::classify_refs_publication(
                            crate::transaction::read_before_evidence(&repo.root, &abandon_id).ok().flatten().as_ref(),
                            crate::transaction::read_prepared_payload(&repo.root, &abandon_id).ok().flatten().as_ref(),
                            &m,
                        )
                        .map(|c| format!("{c:?}"))
                        .unwrap_or_else(|_| "classification-failed".to_string());
                        format!("current refs image classification {cls}")
                    }
                    Err(e) => format!("refs manifest unreadable: {e}"),
                };
                let note = format!(
                    "AbandonRefused: refs were durably published but the abandon did not complete ({observed}); {funnel_err}"
                );
                return Err(append_recovery_required_or_enrich(
                    &repo.root,
                    view.last_seq + 1,
                    txn_id,
                    &note,
                    &note,
                ));
            }
            return Err(funnel_err);
        }

        // Verify the restored image by reload and re-classification of the abandon journal.
        let restored = RefsManifest::load(&repo.root)?;
        let after_classification = crate::transaction::classify_refs_publication(
            crate::transaction::read_before_evidence(&repo.root, &abandon_id)?.as_ref(),
            crate::transaction::read_prepared_payload(&repo.root, &abandon_id)?.as_ref(),
            &restored,
        )?;
        if after_classification != crate::transaction::RefsPublicationClassification::Published {
            let note = "AbandonRefused: restored refs image failed post-publication verification; the repository is blocked.";
            let err_msg = "RecoveryRequired: restored refs image failed post-publication verification; the repository is blocked.";
            return Err(append_recovery_required_or_enrich(
                &repo.root,
                view.last_seq + 1,
                &view.intent.id,
                note,
                err_msg,
            ));
        }

        // Restore working file if a recovery object or staging before exists
        let working_path = repo.project_dir.join(format!("{}.octavius", repo.meta.project_id));
        let recovery_path = repo.root.join("recovery").join(format!("before_{txn_id}.octavius"));
        if recovery_path.exists() {
            let bytes = fs::read(&recovery_path)?;
            let temp_path = StagingManager::working_temp_path(&working_path, &format!("abandon_{txn_id}"));
            fs::write(&temp_path, &bytes)?;
            StagingManager::atomic_swap_working_file(&temp_path, &working_path)?;
        }

        // Append Abandoned event to journal
        let next_seq = view.last_seq + 1;
        let event = TransactionEvent::new(
            next_seq,
            txn_id,
            TransactionEventKind::Abandoned,
            None,
            None,
            Some("Explicitly abandoned by user recovery".to_string()),
        );
        TransactionEvent::append(&repo.root, &event)?;

        // Staging is deleted ONLY AFTER state has been restored and marked terminal
        StagingManager::clean_staging(&repo.root, txn_id);
        Ok(())
    }

    /// Explicitly resolves a conflicted transaction by supplying the validated target project,
    /// completing target installation, advancing journal, and cleaning up staging.
    pub fn resolve_conflict(
        repo: &Repository,
        txn_id: &str,
        resolved_project: &Project,
    ) -> io::Result<()> {
        let _lock = crate::transaction::RepoLock::acquire(&repo.root, "resolve_conflict")?;
        let view = TransactionManager::load_view(&repo.root, txn_id)?;
        if view.status != TransactionStatus::Conflict {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Transaction '{txn_id}' is not in Conflict state ({:?})", view.status),
            ));
        }

        // Validate relationship closure
        crate::relationships::validate_project_relationships(resolved_project)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("Invalid resolution: {}", e)))?;

        let (canonical_bytes, snap_hash) = canonicalize_project(resolved_project)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        // The resolution is user-supplied by design (tests as spec:
        // conflict_isolation_test supplies a project whose hash is NOT the
        // intent target). Do NOT gate on intent target hash here — but do
        // record whether it matched, so a later auditor can tell an exact
        // rescue from an arbitrary re-install.
        let matches_intent_target = !view.intent.target_project_hash.trim().is_empty()
            && snap_hash.eq_ignore_ascii_case(view.intent.target_project_hash.trim());

        // Write verified staging object
        let staging_path = StagingManager::write_staging(&repo.root, txn_id, &canonical_bytes, &snap_hash)?;
        let working_path = repo.project_dir.join(format!("{}.octavius", repo.meta.project_id));
        let temp_path = StagingManager::working_temp_path(&working_path, txn_id);

        StagingManager::materialize_working_temp(&staging_path, &temp_path, &snap_hash)?;
        StagingManager::atomic_swap_working_file(&temp_path, &working_path)?;

        let manifest = RefsManifest::load(&repo.root)?;
        manifest.sync_projections(&repo.root)?;

        // Append Resolved event to journal
        let next_seq = view.last_seq + 1;
        let event = TransactionEvent::new(
            next_seq,
            txn_id,
            TransactionEventKind::Resolved,
            None,
            None,
            Some(format!(
                "Explicitly resolved with validated target project (hash={snap_hash}, matches_intent_target={matches_intent_target})"
            )),
        );
        TransactionEvent::append(&repo.root, &event)?;

        StagingManager::clean_staging(&repo.root, txn_id);
        Ok(())
    }
}
