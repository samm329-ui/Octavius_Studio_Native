//! Revision fencing, ProjectEpoch, TransactionReceipt idempotency,
//! server-issued transition approvals, and RAII batch-poisoning (Volume A §4.15–§4.18).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use octavius_core::command_registry::{command_capability, OperationClass};
use octavius_core::commands::EditorCommand;
use octavius_core::history::capture_clip_edit;
use octavius_core::history::finish_clip_edit;
use octavius_core::model::Project;
use octavius_core::reducer::reduce;

use crate::changed_slices::{audio_plan_changed, changed_slices, SLICE_PROJECT};
use crate::dispatch::Store;

pub const MAX_RECEIPTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionFence {
    pub epoch: Uuid,
    pub revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEnvelope {
    pub fence: RevisionFence,
    pub project: Project,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReceiptOutcome {
    Committed,
    NoOp,
    Rejected { reason: String },
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntityKind {
    Clip,
    Track,
    Effect,
    Keyframe,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdMapping {
    pub temporary_id: String,
    pub authoritative_id: String,
    pub entity_kind: EntityKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionReceipt {
    pub transaction: Uuid,
    pub command_tag: String,
    pub payload_digest: u64,
    pub base: RevisionFence,
    pub result: Option<RevisionFence>,
    pub outcome: ReceiptOutcome,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub id_mappings: Vec<IdMapping>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReceiptLookup {
    Found(TransactionReceipt),
    Unknown,
    IdReused { existing_digest: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingTransitionApproval {
    pub id: Uuid,
    pub base: RevisionFence,
    pub operation: String,
    pub transition_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("state diverged: expected {expected:?}, actual {actual:?}")]
    StateDiverged {
        expected: RevisionFence,
        actual: RevisionFence,
    },
    #[error("batch already in progress")]
    BatchInProgress,
    #[error("batch is poisoned and cannot publish")]
    BatchPoisoned,
    #[error("transition approval {0} not found")]
    ApprovalNotFound(Uuid),
    #[error("transition approval mismatch")]
    ApprovalMismatch,
    #[error("transaction id reused with different payload")]
    IdReused,
}

fn batch_payload_digest(commands: &[EditorCommand]) -> u64 {
    let mut hasher = DefaultHasher::new();
    commands.len().hash(&mut hasher);
    for command in commands {
        canonical_payload_digest(command).hash(&mut hasher);
    }
    hasher.finish()
}

fn canonical_payload_digest(cmd: &EditorCommand) -> u64 {
    let value = serde_json::to_value(cmd).unwrap_or(serde_json::Value::Null);
    let mut hasher = DefaultHasher::new();
    hash_json_canonical(&value, &mut hasher);
    hasher.finish()
}

fn hash_json_canonical(value: &serde_json::Value, hasher: &mut DefaultHasher) {
    match value {
        serde_json::Value::Null => 0u8.hash(hasher),
        serde_json::Value::Bool(b) => {
            1u8.hash(hasher);
            b.hash(hasher);
        }
        serde_json::Value::Number(n) => {
            2u8.hash(hasher);
            n.to_string().hash(hasher);
        }
        serde_json::Value::String(s) => {
            3u8.hash(hasher);
            s.hash(hasher);
        }
        serde_json::Value::Array(arr) => {
            4u8.hash(hasher);
            arr.len().hash(hasher);
            for item in arr {
                hash_json_canonical(item, hasher);
            }
        }
        serde_json::Value::Object(map) => {
            5u8.hash(hasher);
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            keys.len().hash(hasher);
            for k in keys {
                k.hash(hasher);
                if let Some(v) = map.get(k) {
                    hash_json_canonical(v, hasher);
                }
            }
        }
    }
}

impl Store {
    /// Apply a gesture under one store lock and one history boundary. Legacy
    /// open batches cannot be joined because they have no transaction owner.
    pub fn dispatch_batch_fenced(
        &mut self,
        tx_id: Uuid,
        expected: RevisionFence,
        commands: Vec<EditorCommand>,
    ) -> Result<TransactionReceipt, StoreError> {
        let digest = batch_payload_digest(&commands);
        const TAG: &str = "EDIT_GESTURE_BATCH";
        if let Some(receipt) = self.receipts.iter().find(|r| r.transaction == tx_id) {
            return if receipt.command_tag == TAG && receipt.payload_digest == digest && receipt.base == expected {
                Ok(receipt.clone())
            } else {
                Err(StoreError::IdReused)
            };
        }
        let actual = self.fence();
        if expected != actual {
            return Err(StoreError::StateDiverged { expected, actual });
        }
        self.assert_lineage_valid()?;
        if self.in_batch() {
            return Err(StoreError::BatchInProgress);
        }
        // History navigation and project lifecycle commands cannot be rolled
        // back with a content gesture. Reject them before touching the store.
        if commands.iter().any(|command| {
            let cap = command_capability(command);
            !matches!(cap.operation_class, OperationClass::Content | OperationClass::PersistentUi)
                || matches!(command, EditorCommand::Undo | EditorCommand::Redo
                    | EditorCommand::CopySelection { .. } | EditorCommand::PasteAtPlayhead { .. }
                    | EditorCommand::CutSelection { .. } | EditorCommand::PasteInsert { .. } | EditorCommand::EffectCopy { .. }
                    | EditorCommand::EffectCopyAll { .. } | EditorCommand::EffectPaste { .. })
        }) {
            let receipt = TransactionReceipt {
                transaction: tx_id, command_tag: TAG.to_string(), payload_digest: digest,
                base: expected, result: Some(actual), id_mappings: Vec::new(),
                outcome: ReceiptOutcome::Rejected { reason: "unsupported command in edit gesture".into() },
            };
            self.record_receipt(receipt.clone());
            return Ok(receipt);
        }
        let previous_changed = self.last_changed.clone();
        let previous_audio_revision = self.audio_revision;
        self.begin_batch();
        let mut changed = false;
        let valid = !commands.is_empty() && commands.into_iter().all(|command| {
            let text_edit = match &command {
                EditorCommand::EditText { clipId, edit } => Some((clipId.clone(), edit.clone())),
                _ => None,
            };
            if self.dispatch(command) {
                changed = true;
                return true;
            }
            // A multi-selection may already contain the requested value.
            // Only validated text no-ops may be skipped. Invalid edits still
            // reject the entire atomic gesture.
            if let Some((clip_id, edit)) = text_edit {
                return matches!(
                    octavius_core::reducer::semantic_text::edit_text_checked(&mut self.project, &clip_id, edit),
                    Ok(false)
                );
            }
            false
        });
        let applied = valid && changed;
        if applied {
            self.end_batch();
        } else {
            // The lock is held throughout. No other edit can be present in
            // this snapshot, and a rejected gesture does not advance fences.
            self.cancel_batch(true);
            self.revision = actual.revision;
            self.lineage_revision = actual.revision;
            self.audio_revision = previous_audio_revision;
            self.last_changed = previous_changed;
        }
        let receipt = TransactionReceipt {
            transaction: tx_id, command_tag: TAG.to_string(), payload_digest: digest,
            base: expected, result: Some(self.fence()), id_mappings: Vec::new(),
            outcome: if applied { ReceiptOutcome::Committed } else { ReceiptOutcome::NoOp },
        };
        self.record_receipt(receipt.clone());
        Ok(receipt)
    }

    /// Start a non-blocking task scope. Other edits remain available.
    pub fn begin_edit_scope(&mut self) -> Result<Uuid, StoreError> {
        if self.in_batch() { return Err(StoreError::BatchInProgress); }
        let id = Uuid::new_v4();
        self.edit_scopes.insert(id, crate::dispatch::EditScope {
            before: self.project.clone(), history: self.history.clone(), last: self.fence(), changed: false,
        });
        Ok(id)
    }

    /// Dispatch one atomic batch, advancing only the named scope's fence.
    pub fn dispatch_scoped_batch(&mut self, scope: Uuid, tx: Uuid, expected: RevisionFence,
        commands: Vec<EditorCommand>) -> Result<TransactionReceipt, StoreError> {
        let actual = self.fence();
        let Some(last) = self.edit_scopes.get(&scope).map(|s| s.last) else {
            return Err(StoreError::BatchInProgress);
        };
        if last != actual { return Err(StoreError::StateDiverged { expected: last, actual }); }
        let receipt = self.dispatch_batch_fenced(tx, expected, commands)?;
        if receipt.outcome == ReceiptOutcome::Committed {
            let fence = self.fence();
            if let Some(s) = self.edit_scopes.get_mut(&scope) { s.last = fence; s.changed = true; }
        }
        Ok(receipt)
    }

    /// Close only the named scope. A foreign revision prevents any restore or
    /// history rewrite, so cancellation can never erase another edit.
    pub fn finish_edit_scope(&mut self, id: Uuid, commit: bool)
        -> Result<Option<RevisionFence>, StoreError> {
        // Legacy batches do not advance the revision until they close. Never
        // restore a scope snapshot while one is open, even if its fence matches.
        if self.in_batch() {
            self.edit_scopes.remove(&id);
            return Err(StoreError::BatchInProgress);
        }
        let Some(scope) = self.edit_scopes.remove(&id) else { return Err(StoreError::BatchInProgress); };
        // An untouched scope has no history or project state to restore.
        if !scope.changed { return Ok(None); }
        let actual = self.fence();
        if scope.last != actual {
            return Err(StoreError::StateDiverged { expected: scope.last, actual });
        }
        self.history = scope.history;
        if scope.before == self.project {
            // A gesture may return to its starting value after several commits.
            // Discard its intermediate history entries and publish the new history.
            self.bump_revision(false);
            self.last_changed = vec![crate::changed_slices::SLICE_PROJECT.to_string()];
            return Ok(Some(self.fence()));
        }
        if commit {
            self.history.push(&scope.before);
            self.bump_revision(false);
            self.last_changed = vec![crate::changed_slices::SLICE_PROJECT.to_string()];
        } else {
            let ui = self.project.ui.clone();
            self.project = scope.before;
            self.project.ui = ui;
            self.bump_revision(true);
            self.last_changed = vec![crate::changed_slices::SLICE_PROJECT.to_string()];
        }
        Ok(Some(self.fence()))
    }

    pub fn epoch(&self) -> Uuid {
        self.epoch
    }

    pub fn fence(&self) -> RevisionFence {
        RevisionFence {
            epoch: self.epoch,
            revision: self.revision,
        }
    }

    pub fn envelope(&self) -> ProjectEnvelope {
        ProjectEnvelope {
            fence: self.fence(),
            project: self.project.clone(),
        }
    }

    pub fn is_batch_poisoned(&self) -> bool {
        self.batch_poisoned
    }

    pub fn poison_batch(&mut self) {
        if self.batch_depth > 0 {
            self.batch_poisoned = true;
        }
    }

    /// Resolve only the receipt for this exact batch request.
    pub fn batch_transaction_status(
        &self, tx_id: Uuid, base: RevisionFence, commands: &[EditorCommand],
    ) -> Result<ReceiptLookup, StoreError> {
        let Some(receipt) = self.receipts.iter().find(|r| r.transaction == tx_id) else {
            return Ok(ReceiptLookup::Unknown);
        };
        if receipt.command_tag != "EDIT_GESTURE_BATCH" ||
            receipt.base != base || receipt.payload_digest != batch_payload_digest(commands) {
            return Err(StoreError::IdReused);
        }
        Ok(ReceiptLookup::Found(receipt.clone()))
    }

    pub fn transaction_status(&self, tx_id: Uuid) -> ReceiptLookup {
        match self.receipts.iter().find(|r| r.transaction == tx_id) {
            Some(r) => ReceiptLookup::Found(r.clone()),
            None => ReceiptLookup::Unknown,
        }
    }

    fn record_receipt(&mut self, receipt: TransactionReceipt) {
        if self.receipts.len() >= MAX_RECEIPTS {
            self.receipts.pop_front();
        }
        self.receipts.push_back(receipt);
    }

    fn assert_lineage_valid(&self) -> Result<(), StoreError> {
        if self.revision != self.lineage_revision {
            return Err(StoreError::StateDiverged {
                expected: RevisionFence {
                    epoch: self.epoch,
                    revision: self.lineage_revision,
                },
                actual: self.fence(),
            });
        }
        Ok(())
    }

    /// Fenced, idempotent command dispatch enforcing `OperationClass` and `RevisionFence`.
    pub fn dispatch_fenced(
        &mut self,
        tx_id: Uuid,
        expected: RevisionFence,
        cmd: EditorCommand,
    ) -> Result<TransactionReceipt, StoreError> {
        let cap = command_capability(&cmd);
        let digest = canonical_payload_digest(&cmd);

        if let Some(existing) = self.receipts.iter().find(|r| r.transaction == tx_id) {
            if existing.command_tag == cap.wire
                && existing.payload_digest == digest
                && existing.base == expected
            {
                return Ok(existing.clone());
            }
            return Err(StoreError::IdReused);
        }

        let actual = self.fence();
        if expected != actual {
            return Err(StoreError::StateDiverged { expected, actual });
        }
        self.assert_lineage_valid()?;

        if self.batch_depth > 0 && self.batch_poisoned {
            return Err(StoreError::BatchPoisoned);
        }

        let pending_split_temp = match &cmd {
            EditorCommand::SplitClip {
                clipId,
                splitTimeMs,
                temporaryIds: Some(temp),
            } => self
                .project
                .clips
                .get(clipId)
                .map(|c| (c.track_id.clone(), *splitTimeMs, temp.clone(), self.project.clips.keys().cloned().collect::<std::collections::HashSet<String>>())),
            _ => None,
        };

        let applied = match cap.operation_class {
            OperationClass::TransportMirror | OperationClass::PersistentUi => {
                // Never push history and never bump content revision.
                reduce(&mut self.project, cmd)
            }
            OperationClass::NonUndoableContent => {
                let slices = changed_slices(&cmd);
                let audio_structural = audio_plan_changed(&cmd);
                let ok = reduce(&mut self.project, cmd);
                if ok && self.batch_depth == 0 {
                    self.bump_revision(audio_structural);
                    if !slices.is_empty() {
                        self.last_changed = slices;
                    }
                }
                ok
            }
            OperationClass::ProjectLifecycle => {
                let ok = reduce(&mut self.project, cmd);
                if ok {
                    self.epoch = Uuid::new_v4();
                    self.history = octavius_core::history::History::new();
                    self.clipboard.clear();
                    self.clipboard_keyframes.clear();
                    self.effect_clipboard.clear();
                    self.batch_depth = 0;
                    self.batch_before = None;
                    self.batch_checkpoints.clear();
                    self.batch_edits = None;
                    self.batch_poisoned = false;
                    self.receipts.clear();
                    self.pending_approvals.clear();
                    self.bump_revision(true);
                    self.last_changed = vec![SLICE_PROJECT.to_string()];
                }
                ok
            }
            OperationClass::Content => {
                if let Some(handled) = self.dispatch_store_local(&cmd) {
                    handled
                } else {
                    let slices = changed_slices(&cmd);
                    let audio_structural = audio_plan_changed(&cmd);
                    if self.batch_depth == 0 {
                        if let Some(capture) = capture_clip_edit(&self.project, &cmd) {
                            let ok = reduce(&mut self.project, cmd);
                            if ok {
                                if let Some(edit) = finish_clip_edit(&self.project, capture) {
                                    self.history.push_clip_edit(edit);
                                    self.bump_revision(audio_structural);
                                    if !slices.is_empty() {
                                        self.last_changed = slices;
                                    }
                                }
                            }
                            ok
                        } else {
                            let before = self.project.clone();
                            let ok = reduce(&mut self.project, cmd);
                            if ok {
                                self.history.push(&before);
                                self.bump_revision(audio_structural);
                                if !slices.is_empty() {
                                    self.last_changed = slices;
                                }
                            }
                            ok
                        }
                    } else {
                        self.dispatch(cmd)
                    }
                }
            }
        };

        let mut id_mappings = Vec::new();
        if applied {
            if let Some((track_id, split_ms, temp, before_keys)) = pending_split_temp {
                let mut left_id: Option<String> = None;
                let mut right_id: Option<String> = None;
                for (id, clip) in &self.project.clips {
                    if !before_keys.contains(id) && clip.track_id == track_id {
                        if (clip.display.to - split_ms).abs() < 1e-6 && left_id.is_none() {
                            left_id = Some(id.clone());
                        } else if (clip.display.from - split_ms).abs() < 1e-6 && right_id.is_none() {
                            right_id = Some(id.clone());
                        }
                    }
                }
                if let (Some(left_auth), Some(right_auth)) = (left_id, right_id) {
                    id_mappings.push(IdMapping {
                        temporary_id: temp.left,
                        authoritative_id: left_auth,
                        entity_kind: EntityKind::Clip,
                    });
                    id_mappings.push(IdMapping {
                        temporary_id: temp.right,
                        authoritative_id: right_auth,
                        entity_kind: EntityKind::Clip,
                    });
                }
            }
        }

        let receipt = TransactionReceipt {
            transaction: tx_id,
            command_tag: cap.wire.to_string(),
            payload_digest: digest,
            base: expected,
            result: Some(self.fence()),
            outcome: if applied {
                ReceiptOutcome::Committed
            } else {
                ReceiptOutcome::NoOp
            },
            id_mappings,
        };
        self.record_receipt(receipt.clone());
        Ok(receipt)
    }

    pub fn undo_fenced(&mut self, expected: RevisionFence) -> Result<RevisionFence, StoreError> {
        let actual = self.fence();
        if expected != actual {
            return Err(StoreError::StateDiverged { expected, actual });
        }
        self.assert_lineage_valid()?;
        if self.undo() {
            self.lineage_revision = self.revision;
        }
        Ok(self.fence())
    }

    pub fn redo_fenced(&mut self, expected: RevisionFence) -> Result<RevisionFence, StoreError> {
        let actual = self.fence();
        if expected != actual {
            return Err(StoreError::StateDiverged { expected, actual });
        }
        self.assert_lineage_valid()?;
        if self.redo() {
            self.lineage_revision = self.revision;
        }
        Ok(self.fence())
    }

    /// Roll back an active batch, restoring working state from committed state
    /// while **preserving** epoch, content revision, history, and valid approvals
    /// (Volume A Rev 3.7 §4.18.4).
    pub fn rollback_batch(&mut self) -> RevisionFence {
        if self.batch_depth > 0 {
            self.batch_depth = 0;
            self.batch_checkpoints.clear();
            self.batch_edits = None;
            self.batch_poisoned = false;
            self.batch_audio_structural = false;
            if let Some(before) = self.batch_before.take() {
                self.project = before;
            }
        }
        self.fence()
    }

    /// Replace the project at a lifecycle boundary (File Open / New / VCS restore).
    /// Rejects while a batch is open (`BatchInProgress`); otherwise advances the
    /// `ProjectEpoch`, clears history/approvals/receipts, and bumps revision.
    pub fn replace_project_lifecycle(&mut self, project: Project) -> Result<RevisionFence, StoreError> {
        if self.batch_depth > 0 {
            return Err(StoreError::BatchInProgress);
        }
        self.replace_project(project);
        Ok(self.fence())
    }

    /// Register a server-issued transition-removal approval bound to the current fence.
    pub fn issue_transition_approval(
        &mut self,
        operation: impl Into<String>,
        transition_ids: Vec<String>,
    ) -> Result<PendingTransitionApproval, StoreError> {
        let approval = PendingTransitionApproval {
            id: Uuid::new_v4(),
            base: self.fence(),
            operation: operation.into(),
            transition_ids,
        };
        self.pending_approvals.insert(approval.id, approval.clone());
        Ok(approval)
    }

    /// Validate and atomically consume a single-use transition-removal approval.
    pub fn consume_transition_approval(
        &mut self,
        approval_id: Uuid,
        expected: RevisionFence,
        operation: &str,
        transition_ids: &[String],
    ) -> Result<PendingTransitionApproval, StoreError> {
        let actual = self.fence();
        if expected != actual {
            return Err(StoreError::StateDiverged { expected, actual });
        }
        let Some(approval) = self.pending_approvals.get(&approval_id) else {
            return Err(StoreError::ApprovalNotFound(approval_id));
        };
        if approval.base != expected
            || approval.operation != operation
            || approval.transition_ids != transition_ids
        {
            return Err(StoreError::ApprovalMismatch);
        }
        Ok(self
            .pending_approvals
            .remove(&approval_id)
            .expect("verified approval present"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_text_batch_is_fenced_and_undoable() {
        use octavius_core::commands::{add_clip, add_track, TextEdit};
        use octavius_core::model::Track;
        use serde_json::json;
        let mut store = Store::new("text transaction");
        let track: Track = serde_json::from_value(json!({
            "id":"t","type":"text","group":"text","name":"T","order":0
        })).unwrap();
        assert!(store.dispatch(add_track(track)));
        let mut clip = octavius_core::reducer::text::make_text_clip("t", 0.0, false);
        clip.id = "c".into();
        assert!(store.dispatch(add_clip(clip, Some("t".into()))));
        let before = store.project.clips["c"].details.clone();
        let base = store.fence();
        let receipt = store.dispatch_batch_fenced(Uuid::new_v4(), base, vec![
            EditorCommand::EditText { clipId: "c".into(), edit: TextEdit::Properties {
                patch: json!({"color":"#123456","boxRadius":9}), target: None,
            }},
        ]).unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
        let after = store.project.clips["c"].details.clone();
        let undone = store.undo_fenced(receipt.result.unwrap()).unwrap();
        assert_eq!(store.project.clips["c"].details, before);
        store.redo_fenced(undone).unwrap();
        assert_eq!(store.project.clips["c"].details, after);
    }

    #[test]
    fn rejected_gesture_identity_cannot_be_reused_for_a_different_payload() {
        use octavius_core::commands::set_project_name;
        let mut store = Store::new("original");
        let base = store.fence();
        let id = Uuid::new_v4();
        let rejected = store.dispatch_batch_fenced(id, base, vec![EditorCommand::Undo]).unwrap();
        assert!(matches!(rejected.outcome, ReceiptOutcome::Rejected { .. }));
        assert_eq!(store.dispatch_batch_fenced(id, base, vec![EditorCommand::Undo]).unwrap(), rejected);
        assert_eq!(store.dispatch_batch_fenced(id, base, vec![set_project_name("changed")]), Err(StoreError::IdReused));
        assert_eq!(store.project.name, "original");
    }

    #[test]
    fn batch_status_is_bound_to_original_payload_and_fence() {
        use octavius_core::commands::set_project_name;
        let mut store = Store::new("original");
        let base = store.fence();
        let tx = Uuid::new_v4();
        let commands = vec![set_project_name("new")];
        assert_eq!(store.batch_transaction_status(tx, base, &commands), Ok(ReceiptLookup::Unknown));
        let receipt = store.dispatch_batch_fenced(tx, base, commands.clone()).unwrap();
        let after = store.fence();
        assert_eq!(store.batch_transaction_status(tx, base, &commands), Ok(ReceiptLookup::Found(receipt)));
        assert_eq!(store.batch_transaction_status(tx, after, &commands), Err(StoreError::IdReused));
        assert_eq!(store.batch_transaction_status(tx, base, &[set_project_name("other")]), Err(StoreError::IdReused));
        assert_eq!(store.fence(), after);
        assert_eq!(store.project.name, "new");
    }

    #[test]
    fn fenced_gesture_is_atomic_idempotent_and_undoable() {
        use octavius_core::commands::set_project_name;
        let mut store = Store::new("original");
        let base = store.fence();
        let failed = store.dispatch_batch_fenced(Uuid::new_v4(), base, vec![
            set_project_name("temporary"),
            EditorCommand::DeleteClip { clipIds: vec!["missing".into()] },
        ]).unwrap();
        assert_eq!(failed.outcome, ReceiptOutcome::NoOp);
        assert_eq!(store.project.name, "original");
        assert_eq!(store.fence(), base);
        let tx = Uuid::new_v4();
        let commands = vec![set_project_name("one"), set_project_name("two")];
        let accepted = store.dispatch_batch_fenced(tx, base, commands.clone()).unwrap();
        assert_eq!(accepted.outcome, ReceiptOutcome::Committed);
        assert_eq!(store.project.name, "two");
        assert_eq!(store.dispatch_batch_fenced(tx, base, commands).unwrap(), accepted);
        let undone = store.undo_fenced(accepted.result.unwrap()).unwrap();
        assert_eq!(store.project.name, "original");
        store.redo_fenced(undone).unwrap();
        assert_eq!(store.project.name, "two");
    }

    #[test]
    fn invalid_keyframe_rolls_back_preceding_effect_edit() {
        use octavius_core::commands::{add_clip, add_track};
        use octavius_core::model::{AppliedEffect, Track};
        use serde_json::json;
        let mut store = Store::new("keyframe rollback");
        let track: Track = serde_json::from_value(json!({
            "id":"t", "type":"text", "group":"text", "name":"T", "order":0
        })).unwrap();
        assert!(store.dispatch(add_track(track)));
        let mut clip = octavius_core::reducer::text::make_text_clip("t", 0.0, false);
        clip.id = "c".into();
        clip.applied_effects.push(AppliedEffect {
            id: "e".into(), kind: "brightness".into(),
            params: json!({"brightness":100}), enabled: true,
        });
        assert!(store.dispatch(add_clip(clip, Some("t".into()))));
        let before = serde_json::to_value(&store.project).unwrap();
        let fence = store.fence();
        let receipt = store.dispatch_batch_fenced(Uuid::new_v4(), fence, vec![
            EditorCommand::UpdateEffect {
                clipId: "c".into(), effectId: "e".into(), params: json!({"brightness":150}),
            },
            EditorCommand::SetKeyframeTrack {
                clipId: "c".into(), property: "effect.e.brightness".into(),
                track: json!({"valueTypeName":"number","keyframes":[{"time":0,"value":"bad"}]}),
            },
        ]).unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::NoOp);
        assert_eq!(store.fence(), fence);
        assert_eq!(serde_json::to_value(&store.project).unwrap(), before);
    }

    #[test]
    fn locked_linked_overwrite_rolls_back_the_preceding_move() {
        use octavius_core::commands::{add_clip, add_track};
        use octavius_core::model::{Clip, Track};
        use serde_json::json;

        let mut store = Store::new("locked overwrite");
        for (id, kind) in [("v1", "video"), ("a1", "audio")] {
            let track: Track = serde_json::from_value(json!({
                "id":id, "type":kind, "group":kind, "name":id, "order":0
            })).unwrap();
            assert!(store.dispatch(add_track(track)));
        }
        for (id, track, kind, start, end, group) in [
            ("base", "v1", "video", 0, 3000, Some("linked")),
            ("companion", "a1", "audio", 0, 3000, Some("linked")),
            ("mover", "v1", "video", 5000, 6000, None),
        ] {
            let clip: Clip = serde_json::from_value(json!({
                "id":id, "trackId":track, "type":kind, "name":id,
                "display":{"from":start,"to":end}, "trim":{"from":0,"to":end-start},
                "linkGroupId":group
            })).unwrap();
            assert!(store.dispatch(add_clip(clip, Some(track.into()))));
        }
        store.project.tracks.get_mut("a1").unwrap().locked = true;
        let before = serde_json::to_value(&store.project).unwrap();
        let fence = store.fence();
        let commands = vec![
            EditorCommand::MoveClip { clipId: "mover".into(), newStart: 1000.0, newTrackId: None },
            EditorCommand::ResolveOverwrite { clipIds: vec!["mover".into()] },
        ];
        let mut probe = store.project.clone();
        assert!(octavius_core::reduce(&mut probe, commands[0].clone()));
        assert_eq!(probe.clips["mover"].display.from, 1000.0);
        assert!(!octavius_core::reduce(&mut probe, commands[1].clone()));
        let receipt = store.dispatch_batch_fenced(Uuid::new_v4(), fence, commands).unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::NoOp);
        assert_eq!(store.fence(), fence);
        assert_eq!(serde_json::to_value(&store.project).unwrap(), before);
    }

    #[test]
    fn relink_row_asset_and_clip_share_one_undo_boundary() {
        use octavius_core::commands::{add_clip, add_track};
        use octavius_core::model::{Clip, Track, UploadedFile};
        use serde_json::json;
        let mut store = Store::new("relink");
        let upload: UploadedFile = serde_json::from_value(json!({
            "id":"row", "fileName":"old.mp4", "filePath":"old.mp4", "fileSize":1,
            "contentType":"video/mp4", "type":"video", "objectUrl":"old.mp4",
            "nativePath":"old.mp4", "status":"completed", "createdAt":0
        })).unwrap();
        store.project.uploads.push(upload);
        let track: Track = serde_json::from_value(json!({
            "id":"v1", "type":"video", "group":"video", "name":"V1", "order":0
        })).unwrap();
        let clip: Clip = serde_json::from_value(json!({
            "id":"clip", "trackId":"v1", "type":"video", "name":"Clip", "assetId":"row",
            "display":{"from":0,"to":1000}, "trim":{"from":0,"to":1000},
            "details":{"nativePath":"old.mp4","src":"old.mp4"}
        })).unwrap();
        store.dispatch(add_track(track));
        store.dispatch(add_clip(clip, Some("v1".into())));
        let commands: Vec<EditorCommand> = serde_json::from_value(json!([
            {"type":"UPDATE_UPLOAD","payload":{"id":"row","patch":{"nativePath":"new.mp4","filePath":"new.mp4","objectUrl":"new.mp4"}}},
            {"type":"ADD_MEDIA_ASSET","payload":{"asset":{"id":"row","name":"new.mp4","kind":"video","nativePath":"new.mp4","storageMode":"managed","contentHash":"abc"}}},
            {"type":"UPDATE_CLIP","payload":{"clipId":"clip","details":{"nativePath":"new.mp4","src":"new.mp4"}}}
        ])).unwrap();
        let base = store.fence();
        let receipt = store.dispatch_batch_fenced(Uuid::new_v4(), base, commands).unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
        assert_eq!(store.project.uploads[0].native_path.as_deref(), Some("new.mp4"));
        assert_eq!(store.project.clips["clip"].details["nativePath"], "new.mp4");
        assert!(store.project.media_assets.iter().any(|a| a.id == "row"));
        let undone = store.undo_fenced(receipt.result.unwrap()).unwrap();
        assert_eq!(store.project.uploads[0].native_path.as_deref(), Some("old.mp4"));
        assert_eq!(store.project.clips["clip"].details["nativePath"], "old.mp4");
        assert!(!store.project.media_assets.iter().any(|a| a.id == "row"));
        store.redo_fenced(undone).unwrap();
        assert_eq!(store.project.clips["clip"].details["nativePath"], "new.mp4");
    }

    #[test]
    fn audio_lab_asset_and_repoint_share_one_undo_boundary() {
        use octavius_core::commands::{add_clip, add_track};
        use octavius_core::model::{Clip, Track};
        let mut store = Store::new("lab");
        let track: Track = serde_json::from_value(serde_json::json!({
            "id": "a1", "type": "audio", "group": "audio", "name": "A1", "order": 0
        })).unwrap();
        let clip: Clip = serde_json::from_value(serde_json::json!({
            "id": "voice", "trackId": "a1", "type": "audio", "name": "Voice",
            "assetId": "original", "display": {"from": 5000, "to": 7000},
            "trim": {"from": 1000, "to": 3000},
            "details": {"nativePath": "original.wav"}
        })).unwrap();
        store.dispatch(add_track(track));
        store.dispatch(add_clip(clip, Some("a1".into())));
        let commands: Vec<EditorCommand> = serde_json::from_value(serde_json::json!([
            {"type": "ADD_MEDIA_ASSET", "payload": {"asset": {
                "id": "baked", "name": "Cleaned.wav", "kind": "audio",
                "nativePath": "cleaned.wav", "storageMode": "managed",
                "contentHash": "abc", "duration": 2.0
            }}},
            {"type": "UPDATE_CLIP", "payload": {
                "clipId": "voice", "assetId": "baked", "trim": {"from": 0, "to": 2000},
                "details": {"nativePath": "cleaned.wav"}
            }}
        ])).unwrap();
        let base = store.fence();
        let receipt = store.dispatch_batch_fenced(Uuid::new_v4(), base, commands).unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
        assert_eq!(store.project.clips["voice"].asset_id.as_deref(), Some("baked"));
        assert_eq!(store.project.clips["voice"].trim.from, 0.0);
        assert_eq!(store.project.clips["voice"].display.from, 5000.0);
        assert!(store.project.media_assets.iter().any(|a| a.id == "baked"));
        let undone = store.undo_fenced(receipt.result.unwrap()).unwrap();
        assert_eq!(store.project.clips["voice"].asset_id.as_deref(), Some("original"));
        assert_eq!(store.project.clips["voice"].trim.from, 1000.0);
        assert!(!store.project.media_assets.iter().any(|a| a.id == "baked"));
        store.redo_fenced(undone).unwrap();
        assert_eq!(store.project.clips["voice"].asset_id.as_deref(), Some("baked"));
    }

    #[test]
    fn returning_to_start_restores_history_without_an_extra_undo() {
        let mut store = Store::new("initial");
        assert!(store.dispatch(set_project_name("previous")));
        assert!(store.undo());
        let depth = store.history.depth();
        let redo = store.history.redo_depth();
        let scope = store.begin_edit_scope().unwrap();
        for name in ["temporary", "initial"] {
            let base = store.fence();
            let receipt = store.dispatch_scoped_batch(scope, Uuid::new_v4(), base, vec![set_project_name(name)]).unwrap();
            assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
        }
        assert!(store.finish_edit_scope(scope, true).unwrap().is_some());
        assert_eq!(store.project.name, "initial");
        assert_eq!(store.history.depth(), depth);
        assert_eq!(store.history.redo_depth(), redo);
        assert!(store.redo());
        assert_eq!(store.project.name, "previous");
    }

    #[test]
    fn scoped_cancel_never_restores_foreign_edits() {
        let mut store = Store::new("scope");
        let scope = store.begin_edit_scope().unwrap();
        let base = store.fence();
        let receipt = store.dispatch_scoped_batch(scope, Uuid::new_v4(), base, vec![set_project_name("owned")]).unwrap();
        assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
        assert!(store.dispatch(set_project_name("foreign")));
        assert!(matches!(store.finish_edit_scope(scope, false), Err(StoreError::StateDiverged { .. })));
        assert_eq!(store.project.name, "foreign");
        assert!(store.undo());
        assert_eq!(store.project.name, "owned");
    }

    #[test]
    fn scoped_cancel_cannot_overwrite_an_open_legacy_batch() {
        let mut store = Store::new("initial");
        let scope = store.begin_edit_scope().unwrap();
        let base = store.fence();
        store.dispatch_scoped_batch(scope, Uuid::new_v4(), base,
            vec![set_project_name("owned")]).unwrap();
        store.begin_batch();
        assert!(store.dispatch(set_project_name("other gesture")));
        assert_eq!(store.finish_edit_scope(scope, false), Err(StoreError::BatchInProgress));
        assert_eq!(store.project.name, "other gesture");
        store.end_batch();
        assert_eq!(store.project.name, "other gesture");
    }

    #[test]
    fn scoped_commit_groups_undo_and_cancel_restores_only_owned_work() {
        let mut store = Store::new("initial");
        let scope = store.begin_edit_scope().unwrap();
        for name in ["first", "second"] {
            let base = store.fence();
            let receipt = store.dispatch_scoped_batch(scope, Uuid::new_v4(), base, vec![set_project_name(name)]).unwrap();
            assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
        }
        assert!(store.finish_edit_scope(scope, true).unwrap().is_some());
        assert!(store.undo());
        assert_eq!(store.project.name, "initial");
        let scope = store.begin_edit_scope().unwrap();
        let base = store.fence();
        store.dispatch_scoped_batch(scope, Uuid::new_v4(), base, vec![set_project_name("temporary")]).unwrap();
        assert!(store.finish_edit_scope(scope, false).unwrap().is_some());
        assert_eq!(store.project.name, "initial");
    }

    #[test]
    fn fenced_gesture_never_joins_an_unowned_batch_or_stale_fence() {
        use octavius_core::commands::set_project_name;
        let mut store = Store::new("original");
        let base = store.fence();
        store.begin_batch();
        store.dispatch(set_project_name("other gesture"));
        assert_eq!(store.dispatch_batch_fenced(Uuid::new_v4(), base, vec![set_project_name("bad")]), Err(StoreError::BatchInProgress));
        assert_eq!(store.project.name, "other gesture");
        store.end_batch();
        assert!(matches!(store.dispatch_batch_fenced(Uuid::new_v4(), base, vec![set_project_name("stale")]), Err(StoreError::StateDiverged { .. })));
        assert_eq!(store.project.name, "other gesture");
    }
    use octavius_core::commands::{set_playhead, set_project_name};

    #[test]
    fn fenced_dispatch_enforces_operation_class_and_lineage() {
        let mut s = Store::new("alpha");
        let f0 = s.fence();

        // TransportMirror / PersistentUi do not bump revision or push history.
        let r_play = s
            .dispatch_fenced(Uuid::new_v4(), f0, set_playhead(250.0))
            .expect("playhead");
        assert_eq!(r_play.result, Some(f0));
        assert!(!s.can_undo());

        let r_zoom = s
            .dispatch_fenced(Uuid::new_v4(), f0, EditorCommand::SetZoom { zoom: 2.0 })
            .expect("zoom");
        assert_eq!(r_zoom.result, Some(f0));
        assert!(!s.can_undo());

        // Content bumps revision and pushes history.
        let r_a = s
            .dispatch_fenced(Uuid::new_v4(), f0, set_project_name("A"))
            .expect("A");
        let f1 = r_a.result.unwrap();
        assert_eq!(f1.revision, f0.revision + 1);
        assert!(s.can_undo());

        let f2 = s
            .dispatch_fenced(Uuid::new_v4(), f1, set_project_name("B"))
            .expect("B")
            .result
            .unwrap();
        let f3 = s
            .dispatch_fenced(Uuid::new_v4(), f2, set_project_name("C"))
            .expect("C")
            .result
            .unwrap();

        // Multi-undo / redo lineage test (Rev 3.1 §4.15.2).
        let f4 = s.undo_fenced(f3).expect("undo C");
        assert_eq!(s.project.name, "B");
        let f5 = s.undo_fenced(f4).expect("undo B");
        assert_eq!(s.project.name, "A");
        let f6 = s.redo_fenced(f5).expect("redo B");
        assert_eq!(s.project.name, "B");
        let f7 = s.redo_fenced(f6).expect("redo C");
        assert_eq!(s.project.name, "C");
        let _f8 = s
            .dispatch_fenced(Uuid::new_v4(), f7, set_project_name("D"))
            .expect("D");
        assert!(!s.can_redo());
    }

    #[test]
    fn receipts_are_idempotent_and_reject_id_reuse() {
        let mut s = Store::new("receipts");
        let f0 = s.fence();
        let tx = Uuid::new_v4();
        let first = s
            .dispatch_fenced(tx, f0, set_project_name("One"))
            .expect("first");
        let second = s
            .dispatch_fenced(tx, f0, set_project_name("One"))
            .expect("idempotent replay");
        assert_eq!(first, second);
        assert_eq!(s.fence().revision, f0.revision + 1);

        let err = s
            .dispatch_fenced(tx, f0, set_project_name("Different"))
            .unwrap_err();
        assert_eq!(err, StoreError::IdReused);
    }

    #[test]
    fn rollback_batch_preserves_epoch_while_lifecycle_replace_advances_it() {
        let mut s = Store::new("batch");
        let f0 = s.fence();
        let approval = s
            .issue_transition_approval("slip", vec!["t1".into()])
            .expect("approval");

        s.begin_batch();
        s.dispatch(set_project_name("Temp"));
        assert_eq!(
            s.replace_project_lifecycle(octavius_core::model::create_empty_project("New")),
            Err(StoreError::BatchInProgress)
        );

        let after_rb = s.rollback_batch();
        assert_eq!(after_rb, f0);
        assert_eq!(s.project.name, "batch");

        // Approval survived rollback and can be consumed once.
        let consumed = s
            .consume_transition_approval(approval.id, f0, "slip", &["t1".into()])
            .expect("consume");
        assert_eq!(consumed.id, approval.id);
        assert_eq!(
            s.consume_transition_approval(approval.id, f0, "slip", &["t1".into()]),
            Err(StoreError::ApprovalNotFound(approval.id))
        );

        // Lifecycle replacement advances epoch and clears approvals.
        let f_new = s
            .replace_project_lifecycle(octavius_core::model::create_empty_project("New"))
            .expect("replace");
        assert_ne!(f_new.epoch, f0.epoch);
    }

    #[test]
    fn split_receipt_maps_temporary_ids_and_atomic_delete_rejects_partial() {
        use octavius_core::commands::{
            add_clip, add_track, move_clip, set_selection, SplitTemporaryIds,
        };
        use octavius_core::model::{Clip, Track};

        let mut s = Store::new("g1-split");
        let track: Track = serde_json::from_value(serde_json::json!({
            "id": "t1",
            "type": "video",
            "group": "video",
            "name": "V1",
            "order": 0
        })).unwrap();
        let clip: Clip = serde_json::from_value(serde_json::json!({
            "id": "c1",
            "trackId": "t1",
            "type": "video",
            "name": "Clip 1",
            "display": { "from": 0.0, "to": 2000.0 },
            "trim": { "from": 0.0, "to": 2000.0 },
            "sourceDuration": 5.0
        })).unwrap();

        let f0 = s.fence();
        let r_tr = s.dispatch_fenced(Uuid::new_v4(), f0, add_track(track)).unwrap();
        let f1 = r_tr.result.unwrap();
        let r_cl = s.dispatch_fenced(Uuid::new_v4(), f1, add_clip(clip, Some("t1".into()))).unwrap();
        let f2 = r_cl.result.unwrap();

        let split_tx = Uuid::new_v4();
        let split_cmd = EditorCommand::SplitClip {
            clipId: "c1".into(),
            splitTimeMs: 1000.0,
            temporaryIds: Some(SplitTemporaryIds {
                left: "temp-left".into(),
                right: "temp-right".into(),
            }),
        };
        let r_split = s.dispatch_fenced(split_tx, f2, split_cmd.clone()).unwrap();
        assert_eq!(r_split.outcome, ReceiptOutcome::Committed);
        assert_eq!(r_split.id_mappings.len(), 2);
        let left_auth = r_split.id_mappings.iter().find(|m| m.temporary_id == "temp-left").unwrap().authoritative_id.clone();
        let right_auth = r_split.id_mappings.iter().find(|m| m.temporary_id == "temp-right").unwrap().authoritative_id.clone();
        assert_ne!(left_auth, "temp-left");
        assert_ne!(right_auth, "temp-right");
        assert!(s.project.clips.contains_key(&left_auth));
        assert!(s.project.clips.contains_key(&right_auth));

        // Idempotent retry returns the same id_mappings.
        let r_retry = s.dispatch_fenced(split_tx, f2, split_cmd).unwrap();
        assert_eq!(r_retry.id_mappings, r_split.id_mappings);

        // Select -> move -> atomic delete (partial missing fails atomically) -> valid delete -> undo.
        let f3 = r_split.result.unwrap();
        let f4 = s.dispatch_fenced(Uuid::new_v4(), f3, set_selection(vec![right_auth.clone()])).unwrap().result.unwrap();
        let f5 = s.dispatch_fenced(Uuid::new_v4(), f4, move_clip(&right_auth, 1500.0, None)).unwrap().result.unwrap();
        let r_bad_del = s.dispatch_fenced(Uuid::new_v4(), f5, EditorCommand::DeleteClip { clipIds: vec![left_auth.clone(), "missing".into()] }).unwrap();
        assert_eq!(r_bad_del.outcome, ReceiptOutcome::NoOp);
        assert!(s.project.clips.contains_key(&left_auth), "atomic delete must preserve left_auth when sibling id is missing");

        let f6 = r_bad_del.result.unwrap();
        let r_del = s.dispatch_fenced(Uuid::new_v4(), f6, EditorCommand::DeleteClip { clipIds: vec![left_auth.clone()] }).unwrap();
        assert_eq!(r_del.outcome, ReceiptOutcome::Committed);
        assert!(!s.project.clips.contains_key(&left_auth));

        let f7 = s.undo_fenced(r_del.result.unwrap()).unwrap();
        assert!(s.project.clips.contains_key(&left_auth));
        assert_eq!(s.envelope().fence, f7);
    }

}
