//! Native action-dispatch bridge — N3.5.
//!
//! TS authority: `engine-core.ts` `EngineStore.dispatch`: pre-mutation history
//! push (skipping `SET_EXPORT_STATE` / `SET_SELECTION` / `SET_PLAYHEAD` /
//! `UNDO` / `REDO` via `is_undoable`), then reducer, then subscribers
//! re-render. This [`Store`] is the native equivalent: Slint callbacks
//! dispatch [`EditorCommand`]s here; the desktop shell re-projects `project`
//! onto the window via `apply_state` after every dispatch (the subscriber
//! step). There is exactly one command architecture — the UI never duplicates
//! reducer logic.
//!
//! Panel visibility / active-tool view state stays in [`AppState`](crate::app_state::AppState)
//! (the React-context equivalent, not engine commands); only engine mutations
//! flow through [`Store::dispatch`].

use octavius_core::commands::EditorCommand;
use octavius_core::history::{
    capture_clip_edit, finish_clip_edit, ClipEdit, History,
};
use octavius_core::model::{create_empty_project, AppliedEffect, Clip, Project};
use octavius_core::reducer::reduce;
use octavius_core::command_registry::command_semantics;

use crate::changed_slices::{audio_plan_changed, changed_slices, SLICE_PROJECT};

/// State at entry to a nested legacy batch. The outer snapshot remains owned
/// by the outer batch until it closes.
#[derive(Debug)]
pub(crate) struct BatchCheckpoint {
    project: Project,
    edits: Option<Vec<ClipEdit>>,
    audio_structural: bool,
}

/// A task checkpoint. Commands commit normally; rollback is permitted only
/// while the native revision chain contains exclusively this scope's edits.
#[derive(Debug)]
pub(crate) struct EditScope {
    pub before: Project,
    pub history: History,
    pub last: crate::dispatch_fenced::RevisionFence,
    pub changed: bool,
}

/// Engine store: project + undo history with TS-exact dispatch ordering.
///
/// TS authority: `engine-core.ts` `EngineStore` — reducer no-change returns
/// before history, per-dispatch push only outside batches, `beginBatch` /
/// `endBatch` collapsing a gesture into one undo entry, `cancelBatch` for
/// abort-with-restore (curve editor Revert; native drag-Esc uses it too).
#[derive(Debug)]
pub struct Store {
    pub project: Project,
    pub history: History,
    /// TS `timeline/clip-clipboard.ts` module buffer: deep copies of copied
    /// clips (ids reassigned at paste). Lives on the store so every native
    /// emitter (menu, shortcut, context menu) shares one clipboard.
    pub clipboard: Vec<Clip>,
    /// Keyframe bags keyed by source clip id for clips in `clipboard` (TL-N13).
    pub(crate) clipboard_keyframes: std::collections::HashMap<String, serde_json::Value>,
    /// TS `hooks/use-effect-clipboard.ts` buffer: copies of copied effects.
    /// Pasting assigns FRESH ids and forces `enabled`, mirroring TS paste.
    pub effect_clipboard: Vec<AppliedEffect>,
    pub(crate) edit_scopes: std::collections::HashMap<uuid::Uuid, EditScope>,
    pub(crate) batch_depth: usize,
    pub(crate) batch_before: Option<Project>,
    pub(crate) batch_checkpoints: Vec<BatchCheckpoint>,
    /// Bounded edits accumulated for the current gesture.
    ///
    /// `Some` while every undoable member so far has an exact inverse; `None`
    /// once a member cannot be represented that way, which forces the
    /// whole-project snapshot at close. The fallback is explicit rather than
    /// silent so a gesture never silently becomes O(project) *and* wrong.
    pub(crate) batch_edits: Option<Vec<ClipEdit>>,
    /// Lock 3 revision counter: bumped once per applied content mutation
    /// (dispatch / batch close / undo / redo / restore / project swap).
    /// Transport-only mirrors never bump it. The shell publishes it with
    /// `octavius://project-changed` so React mirrors know when to re-read.
    pub(crate) revision: u64,
    /// Audio-plan structure revision. Bumped only when a mutation can change
    /// the clip/effect/transition topology (or source identity), never by a
    /// volume/effect-param/keyframe update that the active audio session
    /// already accepted live. The shell publishes this alongside `revision`.
    pub(crate) audio_revision: u64,
    /// Lock 3 changed slices for the LAST mutation that bumped `revision`.
    /// Over-approximated from the command variant (see [`changed_slices`]);
    /// `["project"]` for the whole-project mutations (load / undo / redo /
    /// restore) and for a batch, whose member commands are not retained.
    pub(crate) last_changed: Vec<String>,
    pub(crate) epoch: uuid::Uuid,
    pub(crate) lineage_revision: u64,
    pub(crate) batch_poisoned: bool,
    /// Member audio structure flag while a gesture batch is open. Continuous
    /// parameter batches stay off the audio-rebuild path.
    pub(crate) batch_audio_structural: bool,
    pub(crate) receipts: std::collections::VecDeque<crate::dispatch_fenced::TransactionReceipt>,
    pub(crate) pending_approvals:
        std::collections::HashMap<uuid::Uuid, crate::dispatch_fenced::PendingTransitionApproval>,
}

impl Store {
    pub fn new(name: &str) -> Self {
        Self {
            project: create_empty_project(name),
            history: History::new(),
            clipboard: Vec::new(),
            clipboard_keyframes: std::collections::HashMap::new(),
            effect_clipboard: Vec::new(),
            edit_scopes: std::collections::HashMap::new(),
            batch_depth: 0,
            batch_before: None,
            batch_checkpoints: Vec::new(),
            batch_edits: None,
            batch_audio_structural: false,
            revision: 0,
            audio_revision: 0,
            last_changed: Vec::new(),
            epoch: uuid::Uuid::new_v4(),
            lineage_revision: 0,
            batch_poisoned: false,
            receipts: std::collections::VecDeque::new(),
            pending_approvals: std::collections::HashMap::new(),
        }
    }

    /// Test helper: a store whose project has the cold-open V1/A1 pair removed,
    /// so a test can lay out exactly the tracks it declares.
    ///
    /// `Store::new` now cold-opens with the TS `createEmptyProject` track pair
    /// (V1+A1, mutually paired) — which is correct product behaviour, but it
    /// means tests that add their own `v1`/`a1` would otherwise end up with
    /// duplicates. This helper restores the previous "no lanes" starting point
    /// for geometry/lane-count assertions.
    #[cfg(test)]
    pub fn new_without_default_lanes(name: &str) -> Self {
        let mut s = Self::new(name);
        s.project.tracks.clear();
        for seq in s.project.sequences.values_mut() {
            seq.track_ids.clear();
        }
        s
    }

    /// TS `EngineStore.dispatch`: history-excluded commands reduce directly;
    /// others snapshot pre-mutation state and push only when the reducer
    /// actually changed something (`next === state` returns early in TS).
    /// Inside a batch, per-dispatch pushes are suspended — `end_batch`
    /// records one entry for the whole gesture.
    pub fn dispatch(&mut self, cmd: EditorCommand) -> bool {
        if let Some(handled) = self.dispatch_store_local(&cmd) {
            return handled;
        }
        if !command_semantics(&cmd).history.is_undoable() {
            let slices = changed_slices(&cmd);
            // A selection mirror inside a batch bypasses the clip capture; keep
            // the pending merged delta complete by recording the selection the
            // gesture ended with (otherwise redo restores clips but not the
            // selection PASTE set).
            let selection_mirror = matches!(&cmd, EditorCommand::SetSelection { .. });
            let applied = reduce(&mut self.project, cmd);
            if applied {
                if selection_mirror {
                    if let Some(edits) = self.batch_edits.as_mut() {
                        if let Some(last) = edits.last_mut() {
                            last.set_selection_after(self.project.ui.selection.clone());
                        }
                    }
                }
                self.record_slices(slices);
            }
            return applied;
        }
        if let EditorCommand::UpdateEffect {
            clipId,
            effectId,
            ..
        } = &cmd
        {
            let cid = clipId.clone();
            let eid = effectId.clone();
            let before_params = self.project.clips.get(&cid).and_then(|c| {
                c.applied_effects
                    .iter()
                    .find(|e| e.id == eid)
                    .map(|e| e.params.clone())
            });
            let slices = changed_slices(&cmd);
            if !reduce(&mut self.project, cmd) {
                return false;
            }
            if self.batch_depth == 0 {
                if let Some(before) = before_params {
                    let after = self
                        .project
                        .clips
                        .get(&cid)
                        .and_then(|c| {
                            c.applied_effects
                                .iter()
                                .find(|e| e.id == eid)
                                .map(|e| e.params.clone())
                        })
                        .unwrap_or_default();
                    self.history.push_param_diff(
                        cid,
                        eid,
                        before,
                        after,
                    );
                } else {
                    self.history.push(&self.project);
                }
                self.bump_revision(false);
                self.last_changed = slices;
            } else {
                // An applied effect update inside a batch has no
                // batch-compatible inverse yet. If the accumulator survived, a
                // gesture of `MoveClip → UpdateEffect` would merge the clip
                // patch and push it, silently dropping the effect change from
                // undo. Invalidate the accumulator so `end_batch` falls back to
                // the snapshot it already holds.
                self.batch_edits = None;
                self.last_changed = vec![SLICE_PROJECT.to_string()];
            }
            return true;
        }
        let slices = changed_slices(&cmd);
        let audio_structural = audio_plan_changed(&cmd)
            || volume_eligibility_changed(&self.project, &cmd);
        if self.batch_depth > 0 && audio_structural {
            self.batch_audio_structural = true;
        }
        if self.batch_depth == 0 {
            // Cheapest exact representation first. A clip insert/delete keeps
            // only the touched clips, so an ordinary structural edit costs
            // O(touched) instead of O(project) — this is what removes the
            // quadratic timeline build and the 120x snapshot amplification.
            if let Some(capture) = capture_clip_edit(&self.project, &cmd) {
                if !reduce(&mut self.project, cmd) {
                    return false;
                }
                if let Some(edit) = finish_clip_edit(&self.project, capture) {
                    self.history.push_clip_edit(edit);
                    self.bump_revision(audio_structural);
                    self.last_changed = slices;
                }
                // If the command reduced but changed nothing (e.g. deleting an
                // id that is not present), no undo entry is manufactured: the
                // user cannot meaningfully replay a no-op.
                return true;
            }
            let before = self.project.clone();
            if !reduce(&mut self.project, cmd) {
                return false;
            }
            self.history.push(&before);
            self.bump_revision(audio_structural);
            self.last_changed = slices;
        } else {
            if let Some(capture) = capture_clip_edit(&self.project, &cmd) {
                if !reduce(&mut self.project, cmd) {
                    return false;
                }
                if let Some(edit) = finish_clip_edit(&self.project, capture) {
                    // Once a member has invalidated the accumulator (e.g. an
                    // applied UPDATE_EFFECT), later members must NOT recreate
                    // it — that would silently turn a mixed gesture back into
                    // a clip-only delta and lose the earlier change on undo.
                    if let Some(edits) = self.batch_edits.as_mut() {
                        edits.push(edit);
                    }
                }
                // Inside a batch the member commands are not retained, so the
                // batch as a whole reports the whole-project slice at close.
                self.last_changed = vec![SLICE_PROJECT.to_string()];
                return true;
            }
            // A member without an exact inverse: the gesture can no longer be
            // represented as bounded edits, so `end_batch` must fall back to
            // the snapshot it already holds. Invalidate only after the reducer
            // confirms the command actually applied, so a failed member does
            // not force an unnecessary snapshot.
            if !reduce(&mut self.project, cmd) {
                return false;
            }
            self.batch_edits = None;
            // Inside a batch the member commands are not retained, so the
            // batch as a whole reports the whole-project slice at close.
            self.last_changed = vec![SLICE_PROJECT.to_string()];
        }
        true
    }

    /// Record the changed slices for a mutation that just bumped the revision.
    fn record_slices(&mut self, slices: Vec<String>) {
        if !slices.is_empty() {
            self.last_changed = slices;
        }
    }

    /// Store-local commands (§10.1): their buffers live on `Store`, not in
    /// project state — TS keeps `clip-clipboard.ts` module-level and the effect
    /// clipboard inside `use-effect-clipboard.ts`, so the reducer cannot own
    /// them. Handled here, before the reducer/history path. Returns `Some`
    /// when the command was consumed.
    pub(crate) fn dispatch_store_local(&mut self, cmd: &EditorCommand) -> Option<bool> {
        match cmd {
            EditorCommand::CopySelection { clipIds } => Some(self.copy_to_clipboard(clipIds)),
            EditorCommand::PasteInsert { playheadMs } => Some(self.paste_insert(*playheadMs)),
            EditorCommand::PasteAtPlayhead { playheadMs } => {
                Some(self.paste_from_clipboard(*playheadMs))
            }
            EditorCommand::CutSelection { clipIds } => Some(self.cut_to_clipboard(clipIds)),
            EditorCommand::EffectCopy { clipId, effectIds } => {
                Some(self.copy_effects_to_clipboard(clipId, Some(effectIds)))
            }
            EditorCommand::EffectCopyAll { clipId } => {
                Some(self.copy_effects_to_clipboard(clipId, None))
            }
            EditorCommand::EffectPaste { clipId } => {
                Some(self.paste_effects_from_clipboard(clipId))
            }
            _ => None,
        }
    }

    /// `COPY_SELECTION`: buffer deep copies of `clip_ids` (empty ⇒ current
    /// selection). Returns whether anything was buffered.
    pub fn copy_to_clipboard(&mut self, clip_ids: &[String]) -> bool {
        let ids: Vec<String> = if clip_ids.is_empty() {
            self.project.ui.selection.clone()
        } else {
            clip_ids.to_vec()
        };
        self.clipboard = ids
            .iter()
            .filter_map(|id| self.project.clips.get(id).cloned())
            .collect();
        self.clipboard_keyframes.clear();
        for c in &self.clipboard {
            if let Some(kf) = self.project.keyframes_by_clip.get(&c.id) {
                self.clipboard_keyframes.insert(c.id.clone(), kf.clone());
            }
        }
        !self.clipboard.is_empty()
    }

    /// `PASTE_AT_PLAYHEAD`: offset = playhead − min(from), fresh ids, link
    /// groups stripped, same source lanes, new clips selected.
    ///
    /// **ONE history entry** — the whole fan-out runs inside a batch. TS writes
    /// N entries today; batching is a shared-contract fix (ledger §10.1 + I.6).
    pub fn paste_from_clipboard(&mut self, playhead_override: Option<f64>) -> bool {
        if self.clipboard.is_empty() {
            return false;
        }
        let playhead = playhead_override.unwrap_or(self.project.ui.playhead_time);
        let buffered = self.clipboard.clone();
        let buffered_kfs = self.clipboard_keyframes.clone();
        // TL-D4/B9: paste lands on the source lanes; refuse when any is locked
        // (the per-item ADD_CLIP would be declined anyway, but then this would
        // still report success and select phantom ids).
        if buffered
            .iter()
            .any(|c| self.project.tracks.get(&c.track_id).is_some_and(|t| t.locked))
        {
            return false;
        }
        let min_from = buffered
            .iter()
            .map(|c| c.display.from)
            .fold(f64::INFINITY, f64::min);
        let offset = playhead - min_from;

        self.begin_batch();
        let mut new_ids = Vec::with_capacity(buffered.len());
        for src in &buffered {
            let mut clip = src.clone();
            let id = uuid::Uuid::new_v4().to_string();
            clip.id = id.clone();
            clip.display = octavius_core::model::TimeRange {
                from: (src.display.from + offset).max(0.0),
                to: (src.display.from + offset).max(0.0) + src.duration_ms(),
            };
            clip.link_group_id = None;
            let track_id = src.track_id.clone();
            self.dispatch(octavius_core::commands::add_clip(clip, Some(track_id)));
            if let Some(kf) = buffered_kfs.get(&src.id) {
                if let Some(tracks_obj) = kf.as_object() {
                    if !tracks_obj.is_empty() {
                        self.dispatch(EditorCommand::SetKeyframeTracks {
                            clipId: id.clone(),
                            tracks: serde_json::Value::Object(tracks_obj.clone()),
                        });
                    }
                }
            }
            new_ids.push(id);
        }
        if !new_ids.is_empty() {
            self.dispatch(octavius_core::commands::set_selection(new_ids));
        }
        self.end_batch();
        true
    }

    /// Insert the native clipboard as one timeline block and one history entry.
    pub fn paste_insert(&mut self, playhead_override: Option<f64>) -> bool {
        if self.clipboard.is_empty() { return false; }
        let at = playhead_override.unwrap_or(self.project.ui.playhead_time);
        if !at.is_finite() || at < 0.0 || self.project.clips.values().any(|c|
            c.display.from < at && c.display.to > at) { return false; }
        let min = self.clipboard.iter().map(|c| c.display.from).fold(f64::INFINITY, f64::min);
        let max = self.clipboard.iter().map(|c| c.display.to).fold(f64::NEG_INFINITY, f64::max);
        let mut mappings = Vec::new();
        let clips: Vec<_> = self.clipboard.iter().map(|src| {
            let mut c = src.clone();
            c.id = uuid::Uuid::new_v4().to_string();
            c.display.from = at + src.display.from - min;
            c.display.to = at + src.display.to - min;
            c.link_group_id = None;
            mappings.push((src.id.clone(), c.id.clone()));
            c
        }).collect();
        self.begin_batch();
        let applied = self.dispatch(EditorCommand::InsertClipBlock { clips, atMs: at, durationMs: max - min });
        if !applied { self.cancel_batch(true); return false; }
        for (old, new) in &mappings {
            if let Some(tracks) = self.clipboard_keyframes.get(old).cloned() {
                self.dispatch(EditorCommand::SetKeyframeTracks { clipId: new.clone(), tracks });
            }
        }
        self.dispatch(EditorCommand::SetSelection { clipIds: mappings.into_iter().map(|(_, id)| id).collect() });
        self.end_batch();
        true
    }

    /// `CUT_SELECTION`: copy, then delete through the transition-aware path.
    pub fn cut_to_clipboard(&mut self, clip_ids: &[String]) -> bool {
        if !self.copy_to_clipboard(clip_ids) {
            return false;
        }
        let ids: Vec<String> = if clip_ids.is_empty() {
            self.project.ui.selection.clone()
        } else {
            clip_ids.to_vec()
        };
        self.dispatch(EditorCommand::DeleteClip { clipIds: ids })
    }

    /// `EFFECT_COPY` / `EFFECT_COPY_ALL`: buffer deep copies of the named
    /// effects (None ⇒ every effect on the clip). Not undoable — TS keeps the
    /// buffer outside engine state.
    pub fn copy_effects_to_clipboard(
        &mut self,
        clip_id: &str,
        effect_ids: Option<&Vec<String>>,
    ) -> bool {
        let Some(clip) = self.project.clips.get(clip_id) else {
            return false;
        };
        self.effect_clipboard = match effect_ids {
            Some(ids) => clip
                .applied_effects
                .iter()
                .filter(|e| ids.iter().any(|id| id == &e.id))
                .cloned()
                .collect(),
            None => clip.applied_effects.clone(),
        };
        !self.effect_clipboard.is_empty()
    }

    /// `EFFECT_PASTE`: append buffered effects with FRESH ids, force-enabled,
    /// `__preset` stripped (mirrors the TS paste semantics). One history entry.
    pub fn paste_effects_from_clipboard(&mut self, clip_id: &str) -> bool {
        if self.effect_clipboard.is_empty() || !self.project.clips.contains_key(clip_id) {
            return false;
        }
        let buffered = self.effect_clipboard.clone();
        let mut appended = Vec::with_capacity(buffered.len());
        for src in &buffered {
            let mut effect = src.clone();
            effect.id = uuid::Uuid::new_v4().to_string();
            effect.enabled = true;
            if let Some(obj) = effect.params.as_object_mut() {
                obj.remove("__preset");
            }
            appended.push(effect);
        }
        let before = self.project.clone();
        let Some(clip) = self.project.clips.get_mut(clip_id) else {
            return false;
        };
        clip.applied_effects.extend(appended);
        if self.batch_depth > 0 {
            self.batch_audio_structural = true;
        }
        if self.batch_depth == 0 {
            self.history.push(&before);
            self.bump_revision(true);
            self.last_changed = vec![SLICE_PROJECT.to_string()];
        }
        true
    }

    /// TS `EngineStore.dispatch(cmd, { skipHistory: true })`: reduce without
    /// any history interaction. Transport paths (`SET_PLAYING`,
    /// scrub-pause, clock mirror) use this — TS passes `skipHistory` at
    /// every one of those call sites, so playing/pausing/seeking never
    /// burns undo entries.
    pub fn dispatch_transient(&mut self, cmd: EditorCommand) -> bool {
        reduce(&mut self.project, cmd)
    }

    /// TS `beginBatch`: outermost call snapshots pre-gesture state.
    pub fn begin_batch(&mut self) {
        if self.batch_depth == 0 {
            self.batch_before = Some(self.project.clone());
            self.batch_edits = Some(Vec::new());
            self.batch_audio_structural = false;
        } else {
            self.batch_checkpoints.push(BatchCheckpoint {
                project: self.project.clone(),
                edits: self.batch_edits.clone(),
                audio_structural: self.batch_audio_structural,
            });
        }
        self.batch_depth += 1;
    }

    /// TS `endBatch`: innermost close pushes ONE entry when the gesture
    /// changed state, and always clears the redo future via `History::push`.
    /// A pushed gesture bumps the Lock 3 revision exactly once.
    pub fn end_batch(&mut self) {
        if self.batch_depth == 0 {
            return;
        }
        if self.batch_poisoned {
            self.rollback_batch();
            return;
        }
        self.batch_depth -= 1;
        if self.batch_depth > 0 {
            self.batch_checkpoints.pop();
        }
        if self.batch_depth == 0 {
            if let Some(before) = self.batch_before.take() {
                if before != self.project {
                    let mut diff_pushed = false;

                    // Preferred: the gesture was made entirely of reversible
                    // clip edits, so one merged entry reproduces it with
                    // memory proportional to the touched clips.
                    if let Some(edits) = self.batch_edits.take() {
                        if let Some(merged) = merge_clip_edits(edits) {
                            // A merged delta is only a complete inverse if
                            // replaying it forward reproduces the gesture
                            // exactly. A member that changed state outside the
                            // captured clip fields (e.g. the selection update
                            // after PASTE) leaves it incomplete, so fall back to
                            // the snapshot instead of pushing a lossy entry.
                            let mut replay = before.clone();
                            if merged.apply(&mut replay, true) && replay == self.project {
                                self.history.push_clip_edit(merged);
                                diff_pushed = true;
                            }
                        }
                    }

                    if !diff_pushed {
                        if before.clips.len() == self.project.clips.len() {
                            let mut diff_clip: Option<(&String, &Clip, &Clip)> = None;
                            for (id, b_clip) in &before.clips {
                                if let Some(a_clip) = self.project.clips.get(id) {
                                    if b_clip != a_clip {
                                        if diff_clip.is_some() {
                                            diff_clip = None;
                                            break;
                                        }
                                        diff_clip = Some((id, b_clip, a_clip));
                                    }
                                } else {
                                    diff_clip = None;
                                    break;
                                }
                            }
                            if let Some((cid, b_clip, a_clip)) = diff_clip {
                                if b_clip.applied_effects.len() == a_clip.applied_effects.len() {
                                    let mut diff_eff: Option<(&AppliedEffect, &AppliedEffect)> =
                                        None;
                                    for (be, ae) in b_clip
                                        .applied_effects
                                        .iter()
                                        .zip(&a_clip.applied_effects)
                                    {
                                        if be != ae {
                                            if diff_eff.is_some() {
                                                diff_eff = None;
                                                break;
                                            }
                                            diff_eff = Some((be, ae));
                                        }
                                    }
                                    if let Some((be, ae)) = diff_eff {
                                        if be.id == ae.id
                                            && be.kind == ae.kind
                                            && be.enabled == ae.enabled
                                        {
                                            // A single changed effect is only a
                                            // complete inverse when NOTHING
                                            // else changed. A move plus an
                                            // effect update also has exactly
                                            // one changed clip and one changed
                                            // effect, but a ParamDiff would
                                            // silently leave the move applied.
                                            // Verify by replaying the candidate
                                            // diff against the pre-gesture
                                            // snapshot before trusting it.
                                            let mut candidate = before.clone();
                                            let replayed = candidate
                                                .clips
                                                .get_mut(cid)
                                                .and_then(|c| {
                                                    c.applied_effects
                                                        .iter_mut()
                                                        .find(|e| e.id == ae.id)
                                                })
                                                .map(|e| e.params = ae.params.clone());
                                            if replayed.is_some() && candidate == self.project {
                                                self.history.push_param_diff(
                                                    cid.clone(),
                                                    ae.id.clone(),
                                                    be.params.clone(),
                                                    ae.params.clone(),
                                                );
                                                diff_pushed = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if !diff_pushed {
                            // Bounded fallback: correct for any gesture, but
                            // O(project). `History` caps it in bytes so it
                            // cannot quietly become the dominant cost.
                            self.history.push(&before);
                        }
                    }
                    // A gesture spans arbitrary commands; report the whole
                    // project rather than guess the union of member slices.
                    // Audio structure is remembered per member so a volume
                    // drag does not rebuild the mix.
                    let audio_structural = self.batch_audio_structural;
                    self.bump_revision(audio_structural);
                    self.last_changed = vec![SLICE_PROJECT.to_string()];
                }
            }
        }
    }

    /// TS `cancelBatch(restore)`: abort without a history entry, optionally
    /// rolling state back (native drag-Esc path). A restore rewrites state,
    /// so it bumps the Lock 3 revision.
    pub fn cancel_batch(&mut self, restore: bool) {
        if self.batch_depth == 0 {
            return;
        }
        // A nested cancellation must never consume the outer batch's snapshot.
        self.batch_depth -= 1;
        if self.batch_depth > 0 {
            if let Some(checkpoint) = self.batch_checkpoints.pop() {
                if restore && self.project != checkpoint.project {
                    self.project = checkpoint.project;
                    self.bump_revision(true);
                    self.last_changed = vec![SLICE_PROJECT.to_string()];
                    self.batch_edits = checkpoint.edits;
                    self.batch_audio_structural = checkpoint.audio_structural;
                } else if restore {
                    self.batch_edits = checkpoint.edits;
                    self.batch_audio_structural = checkpoint.audio_structural;
                }
            }
            return;
        }
        if restore {
            if let Some(before) = self.batch_before.take() {
                self.project = before;
                self.bump_revision(true);
                self.last_changed = vec![SLICE_PROJECT.to_string()];
            }
        } else if self.batch_depth == 0 {
            self.batch_before = None;
        }
        if self.batch_depth == 0 {
            self.batch_edits = None;
            self.batch_audio_structural = false;
        }
    }

    /// Opaque state snapshot for batch abort (TS `snapshot()`).
    pub fn snapshot(&self) -> Project {
        self.project.clone()
    }

    /// Synchronous helper invariant checks while the caller holds the Store lock.
    pub fn batch_depth(&self) -> usize {
        self.batch_depth
    }

    pub fn in_batch(&self) -> bool {
        self.batch_depth > 0
    }

    /// TS `engineStore.undo()` / `redo()` (called directly, never dispatched
    /// as `UNDO` / `REDO` commands — see main.slint shortcut wiring).
    /// A successful restore rewrites state, so it bumps the Lock 3 revision.
    pub fn undo(&mut self) -> bool {
        if self.batch_depth > 0 {
            return false;
        }
        let ok = self.history.undo(&mut self.project);
        if ok {
            self.bump_revision(true);
            self.last_changed = vec![SLICE_PROJECT.to_string()];
        }
        ok
    }

    pub fn redo(&mut self) -> bool {
        if self.batch_depth > 0 {
            return false;
        }
        let ok = self.history.redo(&mut self.project);
        if ok {
            self.bump_revision(true);
            self.last_changed = vec![SLICE_PROJECT.to_string()];
        }
        ok
    }

    pub fn can_undo(&self) -> bool {
        self.history.depth() > 0
    }

    pub fn can_redo(&self) -> bool {
        self.history.redo_depth() > 0
    }

    /// Lock 3 revision: how many content mutations this store has applied.
    /// Transport-only mirrors never bump it, so a changed value means the
    /// project JSON the last `get_project` returned is stale.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Audio-plan structure revision. Continuous parameters do not advance
    /// this while they do advance [`Store::revision`].
    pub fn audio_revision(&self) -> u64 {
        self.audio_revision
    }

    /// Lock 3 changed slices for the last revision bump.
    ///
    /// Read together with [`Store::revision`]: the shell reads both under one
    /// lock so the pair is never torn (a revision with another mutation's
    /// slices). Empty until the first content mutation.
    pub fn last_changed(&self) -> Vec<String> {
        if self.last_changed.is_empty() {
            vec![SLICE_PROJECT.to_string()]
        } else {
            self.last_changed.clone()
        }
    }

    /// Swap in a freshly loaded project (File Open / New): history belongs
    /// to the previous file, so it is dropped along with both clipboards,
    /// and the revision bumps so mirrors re-read unconditionally.
    pub fn replace_project(&mut self, mut project: Project) {
        let quarantined = octavius_core::effects::quarantine_unsupported_effects(&mut project);
        if quarantined > 0 {
            eprintln!("[project] disabled {quarantined} unsupported effects; original parameters retained");
        }
        self.project = project;
        self.edit_scopes.clear();
        self.history = History::new();
        self.clipboard.clear();
        self.effect_clipboard.clear();
        self.batch_depth = 0;
        self.batch_before = None;
        self.batch_checkpoints.clear();
        self.batch_edits = None;
        self.batch_poisoned = false;
        self.epoch = uuid::Uuid::new_v4();
        self.receipts.clear();
        self.pending_approvals.clear();
        self.bump_revision(true);
        self.last_changed = vec![SLICE_PROJECT.to_string()];
    }

    /// Bump the content revision and, for audio-plan structure changes, the
    /// independent audio-structure watermark the shell publishes.
    pub(crate) fn bump_revision(&mut self, audio_structural: bool) {
        self.revision += 1;
        self.lineage_revision = self.revision;
        if audio_structural {
            self.audio_revision += 1;
        }
    }
}

/// True when an `UpdateClip` moves a clip's static volume across zero (or
/// changes keyframe presence on `volume`), so a previously excluded silent
/// voice is immediately re-included in the native audio session (and vice
/// versa). Continuous >0 volume drags remain non-structural.
fn volume_eligibility_changed(project: &Project, cmd: &EditorCommand) -> bool {
    let EditorCommand::UpdateClip { clipId, details, .. } = cmd else {
        return false;
    };
    let Some(new_vol) = details
        .as_ref()
        .and_then(|d| d.get("volume"))
        .and_then(|v| v.as_f64())
    else {
        return false;
    };
    let old_vol = project
        .clips
        .get(clipId)
        .and_then(|c| c.details.get("volume"))
        .and_then(|v| v.as_f64())
        .unwrap_or(100.0);
    (old_vol <= 0.0) != (new_vol <= 0.0)
}

/// Collapse a gesture's per-command bounded edits into one reversible entry.
///
/// Returns `None` when the members cannot be expressed as one entry — mixed
/// structural and value edits, opposite insert/delete directions, or the same
/// clip moved twice (whose net membership change is not the first `from` plus
/// the last `to`). The caller then falls back to the snapshot it already holds,
/// so a gesture is never silently mis-replayed.
fn merge_clip_edits(edits: Vec<ClipEdit>) -> Option<ClipEdit> {
    use std::collections::HashMap;

    let mut iter = edits.into_iter();
    let first = iter.next()?;

    match first {
        ClipEdit::Structural(first_delta) => {
            let inserted = first_delta.inserted;
            let mut restore = first_delta.restore;
            let selection_before = first_delta.selection_before;
            let duration_before = first_delta.duration_before;
            let mut selection_after = first_delta.selection_after;
            let mut duration_after = first_delta.duration_after;

            for edit in iter {
                let ClipEdit::Structural(delta) = edit else {
                    return None;
                };
                if delta.inserted != inserted {
                    return None;
                }
                restore.extend(delta.restore);
                selection_after = delta.selection_after;
                duration_after = delta.duration_after;
            }
            if restore.is_empty() {
                return None;
            }
            Some(ClipEdit::Structural(octavius_core::history::ClipDelta {
                inserted,
                restore,
                selection_before,
                selection_after,
                duration_before,
                duration_after,
            }))
        }
        ClipEdit::Patch(first_patch) => {
            let mut clips = first_patch.clips;
            let mut keyframes = first_patch.keyframes;
            let mut transitions = first_patch.transitions;
            let mut membership = first_patch.membership;
            let selection_before = first_patch.selection_before;
            let duration_before = first_patch.duration_before;
            let mut selection_after = first_patch.selection_after;
            let mut duration_after = first_patch.duration_after;

            let mut clip_index: HashMap<String, usize> = clips
                .iter()
                .enumerate()
                .map(|(i, (id, _, _))| (id.clone(), i))
                .collect();
            let mut tr_index: HashMap<String, usize> = transitions
                .iter()
                .enumerate()
                .map(|(i, (id, _, _))| (id.clone(), i))
                .collect();
            let mut keyframe_index: HashMap<String, usize> = keyframes.iter().enumerate()
                .map(|(i, (id, _, _))| (id.clone(), i)).collect();
            let mut moved: std::collections::HashSet<String> =
                membership.iter().map(|m| m.clip_id.clone()).collect();

            for edit in iter {
                let ClipEdit::Patch(patch) = edit else {
                    return None;
                };
                for (id, before, after) in patch.clips {
                    match clip_index.get(&id) {
                        Some(&i) => clips[i].2 = after,
                        None => {
                            clip_index.insert(id.clone(), clips.len());
                            clips.push((id, before, after));
                        }
                    }
                }
                for (id, before, after) in patch.keyframes {
                    match keyframe_index.get(&id) {
                        Some(&i) => keyframes[i].2 = after,
                        None => {
                            keyframe_index.insert(id.clone(), keyframes.len());
                            keyframes.push((id, before, after));
                        }
                    }
                }
                for (id, before, after) in patch.transitions {
                    match tr_index.get(&id) {
                        Some(&i) => transitions[i].2 = after,
                        None => {
                            tr_index.insert(id.clone(), transitions.len());
                            transitions.push((id, before, after));
                        }
                    }
                }
                for op in patch.membership {
                    // Moving the same clip twice in one gesture has no simple
                    // net representation; decline rather than guess.
                    if !moved.insert(op.clip_id.clone()) {
                        return None;
                    }
                    membership.push(op);
                }
                selection_after = patch.selection_after;
                duration_after = patch.duration_after;
            }

            Some(ClipEdit::Patch(octavius_core::history::ClipPatch {
                clips,
                keyframes,
                transitions,
                membership,
                selection_before,
                selection_after,
                duration_before,
                duration_after,
            }))
        }
        ClipEdit::Split(split) => {
            // A gesture containing a split is only representable compactly when
            // the split is its sole member. A later member may reference the
            // generated piece ids, which would need an id-remapping contract
            // this merge does not have; fall back to the batch snapshot instead
            // of guessing.
            if iter.next().is_some() {
                return None;
            }
            Some(ClipEdit::Split(split))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::TimelineMetrics;
    use octavius_core::commands::{add_clip, set_playhead, set_selection, EditorCommand};
    use octavius_core::model::{Clip, ClipType, TimeRange, Track, TrackGroup, TrackType};

    /// Mutating dispatch pushes a history entry and mutates (N3.5 bridge).
    #[test]
    fn dispatch_mutating_command_pushes_history_and_mutates() {
        let mut s = Store::new("t");
        assert!(!s.can_undo());
        let before = s.project.ui.zoom;
        assert!(s.dispatch(EditorCommand::SetZoom { zoom: before + 1.0 }));
        assert_eq!(s.project.ui.zoom, before + 1.0);
        assert!(s.can_undo());
    }

    /// TS exclusion: playhead moves never fill history.
    #[test]
    fn dispatch_playhead_skips_history_per_ts() {
        let mut s = Store::new("t");
        assert!(s.dispatch(set_playhead(500.0)));
        assert_eq!(s.project.ui.playhead_time, 500.0);
        assert!(!s.can_undo());
    }

    /// TS exclusion: selection changes never fill history.
    #[test]
    fn dispatch_selection_skips_history_per_ts() {
        let mut s = Store::new("t");
        assert!(s.dispatch(set_selection(vec!["c1".to_string()])));
        assert!(!s.can_undo());
    }

    /// Undo restores the exact pre-dispatch snapshot (edit then seek then
    /// undo: the seek is view state, the edit is what undo reverts).
    #[test]
    fn undo_restores_pre_dispatch_snapshot() {
        let mut s = Store::new("t");
        let (zoom0, play0) = (s.project.ui.zoom, s.project.ui.playhead_time);
        s.dispatch(EditorCommand::SetZoom { zoom: zoom0 + 1.0 });
        s.dispatch(set_playhead(750.0));
        assert!(s.undo());
        assert_eq!(s.project.ui.zoom, zoom0);
        assert_eq!(s.project.ui.playhead_time, play0);
        assert!(!s.can_undo());
        assert!(s.can_redo());
    }

    /// One mask-tracking run writes six affine channels; the atomic command
    /// must cost ONE history entry so a single undo reverts the whole affine
    /// instead of leaving a half-rewound one.
    #[test]
    fn a_tracking_run_is_one_undo_entry() {
        use octavius_core::commands::set_keyframe_tracks;
        let mut s = seeded();
        let tracks = serde_json::json!({
            "mask.m1.a": { "keyframes": [{ "time": 0.0, "value": 1.0 }] },
            "mask.m1.b": { "keyframes": [{ "time": 0.0, "value": 0.0 }] },
            "mask.m1.c": { "keyframes": [{ "time": 0.0, "value": 0.0 }] },
            "mask.m1.d": { "keyframes": [{ "time": 0.0, "value": 1.0 }] },
            "mask.m1.tx": { "keyframes": [{ "time": 0.0, "value": 12.0 }] },
            "mask.m1.ty": { "keyframes": [{ "time": 0.0, "value": 7.0 }] },
        });
        let before = s.project.keyframes_by_clip.clone();
        assert!(s.dispatch(set_keyframe_tracks("a", tracks)));
        assert!(s.can_undo());
        assert!(s.undo());
        assert_eq!(s.project.keyframes_by_clip, before);
        assert!(!s.can_undo(), "six channels must not leave six entries");
    }

    /// The Slint ruler-seek path: lanes-local px → metrics → playhead command
    /// → reduced state. Mirrors the `on_seek` handler in the desktop shell.
    #[test]
    fn seek_path_maps_px_through_metrics_into_playhead() {
        let mut s = Store::new("t");
        let m = TimelineMetrics::new(s.project.ui.zoom, s.project.ui.scroll_x);
        let ms = m.screen_x_to_ms(100.0);
        assert!(s.dispatch(set_playhead(ms)));
        assert_eq!(s.project.ui.playhead_time, ms.max(0.0));
        // Seeks stay out of history even on the wired path.
        assert!(!s.can_undo());
    }

    /// Transport never burns history (TS `skipHistory` at every transport
    /// call site): play/pause/stop/seek leave `can_undo` untouched.
    #[test]
    fn dispatch_transient_skips_history_like_ts_transport() {
        use octavius_core::commands::set_playing;
        let mut s = Store::new("t");
        assert!(s.dispatch_transient(set_playing(true)));
        assert!(s.project.ui.is_playing);
        assert!(!s.can_undo());
        assert!(s.dispatch_transient(set_playing(false)));
        assert!(!s.project.ui.is_playing);
        assert!(!s.can_undo());
    }

    /// TS `beginBatch/endBatch`: a gesture of N dispatches collapses into one
    /// undo entry; a single undo restores the pre-gesture state.
    #[test]
    fn batch_collapses_gesture_into_one_history_entry() {
        let mut s = Store::new("t");
        s.begin_batch();
        assert!(s.in_batch());
        s.dispatch(EditorCommand::SetZoom { zoom: 2.0 });
        s.dispatch(set_playhead(500.0));
        s.dispatch(EditorCommand::SetZoom { zoom: 3.0 });
        // Playhead is excluded; the two zooms share one entry.
        s.end_batch();
        assert!(!s.in_batch());
        assert_eq!(s.history.depth(), 1);
        assert!(s.undo());
        assert_eq!(s.history.depth(), 0);
    }

    /// TS `endBatch` pushes when the batch changed state — even for
    /// history-excluded commands (reference inequality, not undoability).
    #[test]
    fn batch_with_only_view_changes_still_pushes_per_ts() {
        let mut s = Store::new("t");
        s.begin_batch();
        s.dispatch(set_playhead(100.0));
        s.end_batch();
        assert_eq!(s.history.depth(), 1);
    }

    /// Empty gesture preserves the redo future (parity with TS `endBatch`,
    /// which clears `future` only when the batch changed state). Decision
    /// recorded 2026-09-20: an earlier "redo-future edge" note suspected a
    /// divergence, but both sides are conditional — this test pins it.
    #[test]
    fn empty_batch_preserves_redo_future() {
        let mut s = Store::new("t");
        assert!(s.dispatch(EditorCommand::SetZoom { zoom: 2.0 }));
        assert!(s.undo());
        assert!(s.can_redo());
        s.begin_batch();
        s.end_batch();
        assert!(s.can_redo(), "a no-change batch must not burn redo");
        assert!(s.redo());
        assert_eq!(s.project.ui.zoom, 2.0);
    }

    /// Nested batches collapse to the outermost close.
    #[test]
    fn nested_batches_close_once() {
        let mut s = Store::new("t");
        s.begin_batch();
        s.begin_batch();
        s.dispatch(EditorCommand::SetZoom { zoom: 2.0 });
        s.end_batch();
        assert!(s.in_batch());
        assert_eq!(s.history.depth(), 0);
        s.end_batch();
        assert_eq!(s.history.depth(), 1);
    }

    /// TS `cancelBatch(restore)`: abort without entry, state rolled back.
    #[test]
    fn cancel_batch_restores_without_history() {
        let mut s = Store::new("t");
        let before = s.snapshot();
        s.begin_batch();
        s.dispatch(EditorCommand::SetZoom { zoom: 2.0 });
        s.cancel_batch(true);
        assert_eq!(s.project, before);
        assert_eq!(s.history.depth(), 0);
        assert!(!s.in_batch());
    }

    // -----------------------------------------------------------------------
    // D10 measurement: keyframe gesture history fragmentation (2026-12-09)
    // -----------------------------------------------------------------------

    fn add_kf(s: &mut Store) -> f64 {
        assert!(s.dispatch(EditorCommand::KeyframeAdd {
            clipId: "a".into(),
            property: "transform.x".into(),
            timeMs: 0.0,
            value: serde_json::json!(0.0),
            interpolation: None,
            keyframeId: Some("k1".into()),
        }));
        s.history.depth() as f64
    }

    fn move_kf(s: &mut Store, time_ms: f64) {
        assert!(s.dispatch(EditorCommand::KeyframeMove {
            clipId: "a".into(),
            property: "transform.x".into(),
            keyframeId: "k1".into(),
            timeMs: time_ms,
        }));
    }

    fn kf_time(s: &Store) -> f64 {
        s.project.keyframes_by_clip["a"]["transform.x"]["keyframes"][0]["time"]
            .as_f64()
            .unwrap()
    }

    /// D10 measurement 1: N keyframe moves WITHOUT a native batch create N
    /// undo units - one undo steps back a single move, not the gesture.
    #[test]
    fn unbatched_keyframe_moves_create_one_history_entry_each() {
        let mut s = seeded();
        add_kf(&mut s);
        let base = s.history.depth();
        const N: usize = 10;
        for i in 1..=N {
            move_kf(&mut s, (i * 10) as f64);
        }
        assert_eq!(s.history.depth(), base + N, "each move is its own undo unit");
        // One undo steps back exactly one move: the gesture is fragmented.
        assert!(s.undo());
        assert_eq!(kf_time(&s), 90.0);
    }

    /// D10 measurement 2: the SAME N moves inside a native batch collapse to
    /// ONE undo unit; one undo restores the pre-gesture state, redo the final.
    #[test]
    fn batched_keyframe_moves_collapse_to_one_undo_unit() {
        let mut s = seeded();
        add_kf(&mut s);
        let base = s.history.depth();
        let before = s.project.clone();
        const N: usize = 10;
        s.begin_batch();
        for i in 1..=N {
            move_kf(&mut s, (i * 10) as f64);
        }
        s.end_batch();
        assert_eq!(s.history.depth(), base + 1, "the gesture is ONE undo unit");
        assert!(s.undo());
        assert_eq!(s.project.keyframes_by_clip, before.keyframes_by_clip);
        assert_eq!(kf_time(&s), 0.0);
        assert!(s.redo());
        assert_eq!(kf_time(&s), 100.0);
    }

    /// Reducer no-change dispatches push no history (TS `next === state`).
    /// Native `UNDO`/`REDO` are reducer no-ops like their TS counterparts.
    #[test]
    fn noop_dispatch_pushes_no_history() {
        let mut s = Store::new("t");
        assert!(!s.dispatch(EditorCommand::Undo));
        assert_eq!(s.history.depth(), 0);
    }

    // -----------------------------------------------------------------------
    // Lock 3 revision contract (2026-09-20)
    // -----------------------------------------------------------------------

    /// Content mutations bump the revision exactly once; transport-only
    /// mirrors (non-undoable reducer paths) never do.
    #[test]
    fn revision_bumps_once_per_content_mutation() {
        let mut s = Store::new("t");
        assert_eq!(s.revision(), 0);
        assert!(s.dispatch(set_playhead(500.0)));
        assert_eq!(s.revision(), 0, "transport mirrors must not bump");
        assert!(s.dispatch(EditorCommand::SetZoom { zoom: 2.0 }));
        assert_eq!(s.revision(), 1);
        assert!(!s.dispatch(EditorCommand::Undo));
        assert_eq!(s.revision(), 1, "no-op dispatches must not bump");
    }

    /// A batched gesture (e.g. native paste) bumps exactly once at close,
    /// not once per inner dispatch; an empty batch never bumps.
    #[test]
    fn revision_bumps_once_per_batch() {
        let mut s = Store::new("t");
        s.begin_batch();
        s.dispatch(EditorCommand::SetZoom { zoom: 2.0 });
        s.dispatch(EditorCommand::SetZoom { zoom: 3.0 });
        assert_eq!(s.revision(), 0, "inner dispatches must not bump mid-batch");
        s.end_batch();
        assert_eq!(s.revision(), 1);
        s.begin_batch();
        s.end_batch();
        assert_eq!(s.revision(), 1, "empty batch must not bump");
    }

    /// Undo / redo / restore-each bump; a project swap clears history and
    /// bumps so mirrors re-read unconditionally.
    #[test]
    fn revision_tracks_undo_redo_restore_and_swap() {
        let mut s = Store::new("t");
        assert!(s.dispatch(EditorCommand::SetZoom { zoom: 2.0 }));
        assert!(s.undo());
        assert_eq!(s.revision(), 2);
        assert!(s.redo());
        assert_eq!(s.revision(), 3);
        s.begin_batch();
        s.dispatch(EditorCommand::SetZoom { zoom: 9.0 });
        s.cancel_batch(true);
        assert_eq!(s.revision(), 4);
        let fresh = create_empty_project("fresh");
        s.replace_project(fresh);
        assert_eq!(s.revision(), 5);
        assert!(!s.can_undo(), "a swapped project owns no history");
        assert!(!s.can_redo());
    }

    // -----------------------------------------------------------------------
    // §10.1 store-local clipboard commands (2026-09-18)
    // -----------------------------------------------------------------------

    fn mk_track(id: &str, order: i32) -> Track {
        Track {
            id: id.into(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: id.into(),
            order,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        }
    }

    fn mk_clip(id: &str, track_id: &str, from: f64, to: f64) -> Clip {
        Clip {
            id: id.into(),
            clip_type: ClipType::Video,
            track_id: track_id.into(),
            asset_id: None,
            name: id.into(),
            display: TimeRange { from, to },
            trim: TimeRange {
                from: 0.0,
                to: to - from,
            },
            transform: Default::default(),
            details: serde_json::json!({"volume": 100}),
            applied_effects: vec![],
            effect_ids: vec![],
            keyframe_ids: vec![],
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

    fn seeded() -> Store {
        let mut s = Store::new_without_default_lanes("t");
        s.dispatch(EditorCommand::AddTrack {
            track: mk_track("v1", 0),
        });
        s.dispatch(add_clip(
            mk_clip("a", "v1", 0.0, 1000.0),
            Some("v1".to_string()),
        ));
        s.dispatch(add_clip(
            mk_clip("b", "v1", 2000.0, 3000.0),
            Some("v1".to_string()),
        ));
        s.history = octavius_core::history::History::new();
        s
    }

    /// H.2: copy → paste writes exactly ONE history entry, offsets to the
    /// playhead, strips link groups, and re-selects the pasted clips.
    #[test]
    fn copy_paste_cut_round_trip_single_history_entry() {
        let mut s = seeded();
        s.dispatch(set_selection(vec!["a".to_string()]));
        assert!(s.dispatch(EditorCommand::CopySelection {
            clipIds: vec!["a".to_string()]
        }));
        assert_eq!(s.clipboard.len(), 1);

        let h0 = s.history.depth();
        s.dispatch(set_playhead(5000.0));
        assert!(s.dispatch(EditorCommand::PasteAtPlayhead { playheadMs: None }));
        assert_eq!(s.history.depth(), h0 + 1, "paste is ONE undo entry");

        let pasted: Vec<&octavius_core::model::Clip> = s
            .project
            .clips
            .values()
            .filter(|c| c.id != "a" && c.id != "b")
            .collect();
        assert_eq!(pasted.len(), 1);
        assert!(pasted[0].link_group_id.is_none());
        assert_eq!(s.project.ui.selection, vec![pasted[0].id.clone()]);

        // One undo removes the whole paste (the batching contract).
        assert!(s.undo());
        assert_eq!(s.project.clips.len(), 2);
    }

    /// Empty clipboard is a no-op and never touches history.
    #[test]
    fn paste_with_empty_clipboard_is_a_noop() {
        let mut s = seeded();
        assert!(!s.dispatch(EditorCommand::PasteAtPlayhead { playheadMs: None }));
        assert_eq!(s.history.depth(), 0);
        assert_eq!(s.project.clips.len(), 2);
    }

    /// `playheadMs` overrides the store playhead (native-only convenience).
    #[test]
    fn paste_playhead_override_is_honoured() {
        let mut s = seeded();
        s.dispatch(EditorCommand::CopySelection {
            clipIds: vec!["a".to_string()],
        });
        s.dispatch(EditorCommand::PasteAtPlayhead {
            playheadMs: Some(7000.0),
        });
        let pasted = s
            .project
            .clips
            .values()
            .find(|c| c.id != "a" && c.id != "b")
            .unwrap();
        assert_eq!(pasted.display.from, 7000.0);
    }

    /// TL-D4/B9: paste refuses when a source lane is locked, and works again
    /// after unlocking (the per-item ADD_CLIP would be declined anyway, but
    /// paste must not report success and select phantom ids).
    #[test]
    fn paste_refuses_a_locked_source_lane() {
        let mut s = seeded();
        let track_id = s.project.clips["a"].track_id.clone();
        assert!(s.dispatch(EditorCommand::CopySelection {
            clipIds: vec!["a".to_string()]
        }));
        s.project.tracks.get_mut(&track_id).unwrap().locked = true;
        let before = s.project.clips.len();
        assert!(!s.dispatch(EditorCommand::PasteAtPlayhead { playheadMs: None }));
        assert_eq!(s.project.clips.len(), before, "nothing may be pasted");

        s.project.tracks.get_mut(&track_id).unwrap().locked = false;
        assert!(s.dispatch(EditorCommand::PasteAtPlayhead { playheadMs: None }));
        assert!(s.project.clips.len() > before, "paste works after unlock");
    }

    /// Copy with an explicit id list ignores the current selection; cut removes
    /// exactly what it buffered.
    #[test]
    fn copy_and_cut_use_the_explicit_id_list() {
        let mut s = seeded();
        s.dispatch(set_selection(vec!["b".to_string()]));
        assert!(s.dispatch(EditorCommand::CopySelection {
            clipIds: vec!["a".to_string()]
        }));
        assert_eq!(s.clipboard.len(), 1);
        assert_eq!(s.clipboard[0].id, "a");

        assert!(s.dispatch(EditorCommand::CutSelection {
            clipIds: vec!["a".to_string()]
        }));
        assert!(!s.project.clips.contains_key("a"));
        assert!(s.project.clips.contains_key("b"));
        assert_eq!(s.clipboard.len(), 1);
    }

    /// §10.1 EFFECT_COPY / COPY_ALL / PASTE: fresh ids, force-enabled,
    /// `__preset` stripped.
    #[test]
    fn effect_clipboard_paste_reassigns_ids_and_strips_preset() {
        use octavius_core::model::AppliedEffect;
        let mut s = seeded();
        let clip = s.project.clips.get_mut("a").unwrap();
        clip.applied_effects.push(AppliedEffect {
            id: "e1".into(),
            kind: "blur".into(),
            params: serde_json::json!({"radius": 4.0, "__preset": "soft"}),
            enabled: false,
        });
        s.history = octavius_core::history::History::new();

        assert!(s.dispatch(EditorCommand::EffectCopy {
            clipId: "a".into(),
            effectIds: vec!["e1".into()],
        }));
        assert_eq!(s.effect_clipboard.len(), 1);

        let h0 = s.history.depth();
        assert!(s.dispatch(EditorCommand::EffectPaste { clipId: "b".into() }));
        assert_eq!(s.history.depth(), h0 + 1);

        let pasted = &s.project.clips["b"].applied_effects;
        assert_eq!(pasted.len(), 1);
        assert_ne!(pasted[0].id, "e1", "fresh id");
        assert!(pasted[0].enabled, "paste force-enables");
        assert!(
            pasted[0].params.get("__preset").is_none(),
            "__preset stripped"
        );
        assert_eq!(pasted[0].kind, "blur");
        // The source clip is untouched.
        assert_eq!(s.project.clips["a"].applied_effects.len(), 1);
    }

    /// COPY_ALL buffers every effect on the clip; pasting into a missing clip
    /// is a guarded no-op.
    #[test]
    fn effect_copy_all_and_missing_target_guard() {
        use octavius_core::model::AppliedEffect;
        let mut s = seeded();
        let clip = s.project.clips.get_mut("a").unwrap();
        for (id, kind) in [("e1", "blur"), ("e2", "invert")] {
            clip.applied_effects.push(AppliedEffect {
                id: id.into(),
                kind: kind.into(),
                params: serde_json::json!({}),
                enabled: true,
            });
        }
        assert!(s.dispatch(EditorCommand::EffectCopyAll { clipId: "a".into() }));
        assert_eq!(s.effect_clipboard.len(), 2);
        assert!(!s.dispatch(EditorCommand::EffectPaste {
            clipId: "missing".into()
        }));
        assert!(!s.dispatch(EditorCommand::EffectCopyAll {
            clipId: "missing".into()
        }));
    }

    /// Store-local commands never enter project history on their own.
    #[test]
    fn copy_does_not_push_history() {
        let mut s = seeded();
        s.dispatch(EditorCommand::CopySelection {
            clipIds: vec!["a".to_string()],
        });
        assert_eq!(s.history.depth(), 0);
    }

    // -- clip-delta history (S1/S2) ---------------------------------------

    /// Structural clip edits must use the delta path, not a project snapshot.
    /// This is the whole point of S1/S2: if a snapshot sneaks back in, the
    /// `O(n^2)` build and the 120x memory amplification return with it.
    #[test]
    fn structural_clip_edits_never_push_snapshots() {
        let mut s = Store::new_without_default_lanes("t");
        s.dispatch(EditorCommand::AddTrack {
            track: mk_track("v1", 0),
        });
        s.history = octavius_core::history::History::new();

        for k in 0..50 {
            let id = format!("c{k}");
            assert!(s.dispatch(add_clip(
                mk_clip(&id, "v1", k as f64 * 1_000.0, k as f64 * 1_000.0 + 900.0),
                Some("v1".to_string()),
            )));
        }

        assert_eq!(s.history.depth(), 50);
        assert_eq!(
            s.history.snapshot_entries(),
            0,
            "ADD_CLIP fell back to a whole-project snapshot"
        );
        // 50 clip deltas are kilobytes, not 50 project copies.
        assert!(
            s.history.bytes() < 64 * 1024,
            "history retained {} bytes for 50 inserts",
            s.history.bytes()
        );
    }

    /// Undo of an insert must restore the track's clip ordering, not append.
    #[test]
    fn add_clip_undo_restores_track_order_and_duration() {
        let mut s = seeded();
        let track_ids_before = s.project.tracks["v1"].clip_ids.clone();
        let duration_before = s.project.sequences[&s.project.root_sequence_id].duration;

        assert!(s.dispatch(add_clip(
            mk_clip("m", "v1", 1200.0, 1800.0),
            Some("v1".to_string())
        )));
        assert_eq!(
            s.project.tracks["v1"].clip_ids,
            vec!["a".to_string(), "b".to_string(), "m".to_string()]
        );

        assert!(s.undo());
        assert!(!s.project.clips.contains_key("m"));
        assert_eq!(s.project.tracks["v1"].clip_ids, track_ids_before);
        assert_eq!(
            s.project.sequences[&s.project.root_sequence_id].duration,
            duration_before
        );

        assert!(s.redo());
        assert!(s.project.clips.contains_key("m"));
        assert_eq!(
            s.project.tracks["v1"].clip_ids,
            vec!["a".to_string(), "b".to_string(), "m".to_string()]
        );
    }

    /// Delete + undo must restore the clip, its track slot, and selection.
    #[test]
    fn delete_clip_undo_restores_clip_and_selection() {
        let mut s = seeded();
        s.dispatch(set_selection(vec!["b".to_string()]));
        let json_before = serde_json::to_string(&s.project).unwrap();

        assert!(s.dispatch(EditorCommand::DeleteClip {
            clipIds: vec!["b".to_string()]
        }));
        assert!(!s.project.clips.contains_key("b"));
        assert!(s.project.ui.selection.is_empty());
        assert_eq!(s.history.snapshot_entries(), 0);

        assert!(s.undo());
        assert_eq!(serde_json::to_string(&s.project).unwrap(), json_before);

        assert!(s.redo());
        assert!(!s.project.clips.contains_key("b"));
    }

    /// A paste is a batch of inserts; it must collapse to ONE delta entry and
    /// undo as a unit.
    #[test]
    fn paste_is_one_merged_clip_delta() {
        let mut s = seeded();
        s.dispatch(set_selection(vec!["a".to_string(), "b".to_string()]));
        assert!(s.dispatch(EditorCommand::CopySelection {
            clipIds: vec!["a".to_string(), "b".to_string()]
        }));
        let h0 = s.history.depth();
        let clips_before = s.project.clips.len();

        assert!(s.dispatch(EditorCommand::PasteAtPlayhead { playheadMs: Some(9_000.0) }));

        assert_eq!(s.history.depth(), h0 + 1, "paste must be one entry");
        assert_eq!(
            s.history.snapshot_entries(),
            0,
            "paste fell back to a snapshot"
        );
        assert_eq!(s.project.clips.len(), clips_before + 2);

        assert!(s.undo());
        assert_eq!(s.project.clips.len(), clips_before);
        assert!(s.can_redo());
        assert!(s.redo());
        assert_eq!(s.project.clips.len(), clips_before + 2);
    }

    /// History memory must not scale with project size for structural edits.
    #[test]
    fn clip_delta_history_does_not_scale_with_project_size() {
        let build = |filler: usize| {
            let mut s = Store::new_without_default_lanes("t");
            s.dispatch(EditorCommand::AddTrack {
                track: mk_track("v1", 0),
            });
            s.history = octavius_core::history::History::new();
            for k in 0..filler {
                s.dispatch(add_clip(
                    mk_clip(&format!("f{k}"), "v1", k as f64, k as f64 + 1.0),
                    Some("v1".to_string()),
                ));
            }
            s.history = octavius_core::history::History::new();
            s.dispatch(add_clip(
                mk_clip("target", "v1", 5_000.0, 6_000.0),
                Some("v1".to_string()),
            ));
            s.history.bytes()
        };

        let small = build(10);
        let big = build(2_000);
        assert_eq!(
            small, big,
            "one clip insert must cost the same whether the project has 10 or 2,000 clips"
        );
        assert!(small < 4_096, "single clip delta was {small} bytes");
    }

    // -- value-patch history: move / update / trim -------------------------

    fn seeded_two_lanes() -> Store {
        let mut s = Store::new_without_default_lanes("t");
        s.dispatch(EditorCommand::AddTrack { track: mk_track("v1", 0) });
        s.dispatch(EditorCommand::AddTrack { track: mk_track("v2", 1) });
        s.dispatch(add_clip(mk_clip("a", "v1", 0.0, 1_000.0), Some("v1".into())));
        s.dispatch(add_clip(mk_clip("b", "v1", 2_000.0, 3_000.0), Some("v1".into())));
        s.history = octavius_core::history::History::new();
        s
    }

    #[test]
    fn move_clip_undo_restores_track_membership() {
        let mut s = seeded_two_lanes();
        let before = s.project.clone();

        assert!(s.dispatch(octavius_core::commands::move_clip(
            "a",
            500.0,
            Some("v2".to_string())
        )));
        assert_eq!(s.project.clips["a"].track_id, "v2");
        assert!(s.project.tracks["v1"].clip_ids.iter().all(|id| id != "a"));
        assert!(s.project.tracks["v2"].clip_ids.contains(&"a".to_string()));
        assert_eq!(s.history.snapshot_entries(), 0, "MOVE_CLIP must not snapshot");

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
        assert_eq!(s.project.clips["a"].track_id, "v1");

        assert!(s.redo());
        assert_eq!(s.project.clips["a"].track_id, "v2");
        assert!(s.project.tracks["v2"].clip_ids.contains(&"a".to_string()));
    }

    #[test]
    fn update_clip_undo_redo_is_byte_exact() {
        let mut s = seeded_two_lanes();
        let before = s.project.clone();

        assert!(s.dispatch(EditorCommand::UpdateClip {
            clipId: "a".into(),
            details: Some(serde_json::json!({ "volume": 42 })),
            transform: None,
            display: None,
            trim: None,
            name: Some("renamed".into()),
            appliedEffects: None,
            assetId: None,
        }));
        assert_eq!(s.history.snapshot_entries(), 0, "UPDATE_CLIP must not snapshot");
        assert_ne!(s.project.clone(), before);

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);

        assert!(s.redo());
        assert_eq!(s.project.clips["a"].name, "renamed");
        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
    }

    /// Stage 1: continuous parameter updates advance content revision but not
    /// the audio-structure watermark; deleting the clip advances both.
    #[test]
    fn audio_revision_moves_only_for_structural_audio_edits() {
        let mut s = seeded_two_lanes();
        let content_before = s.revision();
        let audio_before = s.audio_revision();

        let volume_only = EditorCommand::UpdateClip {
            clipId: "a".into(),
            details: Some(serde_json::json!({ "volume": 42 })),
            transform: None,
            display: None,
            trim: None,
            name: None,
            appliedEffects: None,
            assetId: None,
        };
        assert!(s.dispatch(volume_only));
        assert!(s.revision() > content_before);
        assert_eq!(
            s.audio_revision(),
            audio_before,
            "a live volume update must not invalidate the audio plan"
        );

        let content_after_volume = s.revision();
        assert!(s.dispatch(EditorCommand::DeleteClip {
            clipIds: vec!["a".into()],
        }));
        assert!(s.revision() > content_after_volume);
        assert_eq!(
            s.audio_revision(),
            audio_before + 1,
            "deleting a clip is a structural audio change"
        );
    }

    #[test]
    fn parameter_batch_keeps_audio_revision_while_structural_batch_moves_it() {
        let mut s = seeded_two_lanes();
        let audio_before = s.audio_revision();
        s.begin_batch();
        assert!(s.dispatch(EditorCommand::UpdateClip {
            clipId: "a".into(),
            details: Some(serde_json::json!({ "volume": 55 })),
            transform: None,
            display: None,
            trim: None,
            name: None,
            appliedEffects: None,
            assetId: None,
        }));
        s.end_batch();
        assert_eq!(
            s.audio_revision(),
            audio_before,
            "a continuous gesture must not rebuild the mix"
        );

        let audio_before_structural = s.audio_revision();
        s.begin_batch();
        assert!(s.dispatch(EditorCommand::UpdateClip {
            clipId: "a".into(),
            details: Some(serde_json::json!({ "volume": 55 })),
            transform: None,
            display: None,
            trim: None,
            name: None,
            appliedEffects: None,
            assetId: None,
        }));
        assert!(s.dispatch(EditorCommand::DeleteClip {
            clipIds: vec!["a".into()],
        }));
        s.end_batch();
        assert_eq!(
            s.audio_revision(),
            audio_before_structural + 1,
            "a gesture containing a structural edit must rebuild once"
        );
    }

    #[test]
    fn update_clip_asset_id_repoints_and_rejects_empty() {
        let mut s = seeded_two_lanes();
        assert_eq!(s.project.clips["a"].asset_id, None);
        assert!(s.dispatch(EditorCommand::UpdateClip {
            clipId: "a".into(),
            details: None,
            transform: None,
            display: None,
            trim: None,
            name: None,
            appliedEffects: None,
            assetId: Some("baked-asset-1".into()),
        }));
        assert_eq!(s.project.clips["a"].asset_id.as_deref(), Some("baked-asset-1"));
        // Empty repoint fails closed: previous identity stays.
        assert!(!s.dispatch(EditorCommand::UpdateClip {
            clipId: "a".into(),
            details: None,
            transform: None,
            display: None,
            trim: None,
            name: None,
            appliedEffects: None,
            assetId: Some(String::new()),
        }));
        assert_eq!(s.project.clips["a"].asset_id.as_deref(), Some("baked-asset-1"));
    }

    #[test]
    fn trim_clip_undo_is_byte_exact() {
        let mut s = seeded_two_lanes();
        let before = s.project.clone();

        assert!(s.dispatch(octavius_core::commands::trim_clip(
            "b",
            TimeRange { from: 2_200.0, to: 3_000.0 },
            None
        )));
        assert_eq!(s.history.snapshot_entries(), 0, "TRIM_CLIP must not snapshot");

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
        assert!(s.redo());
        assert_eq!(s.project.clips["b"].display.from, 2_200.0);
    }

    #[test]
    fn trim_clip_edge_undo_is_byte_exact() {
        let mut s = seeded_two_lanes();
        let before = s.project.clone();

        assert!(s.dispatch(octavius_core::commands::trim_clip_edge(
            "a",
            octavius_core::commands::TrimEdge::Right,
            TimeRange { from: 0.0, to: 700.0 },
            None,
            None
        )));
        assert_eq!(
            s.history.snapshot_entries(),
            0,
            "TRIM_CLIP_EDGE must not snapshot"
        );
        assert_ne!(s.project.clone(), before);

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
    }

    #[test]
    fn repeated_undo_redo_is_stable() {
        let mut s = seeded_two_lanes();
        s.dispatch(octavius_core::commands::move_clip("a", 100.0, None));
        let after_move = s.project.clone();
        let base = {
            assert!(s.undo());
            let j = s.project.clone();
            assert!(s.redo());
            j
        };
        assert_eq!(s.project.clone(), after_move);

        for _ in 0..10 {
            assert!(s.undo());
            assert_eq!(s.project.clone(), base);
            assert!(s.redo());
            assert_eq!(s.project.clone(), after_move);
        }
    }

    #[test]
    fn failed_commands_create_no_history() {
        let mut s = seeded_two_lanes();
        let h0 = s.history.depth();

        // Missing clip.
        assert!(!s.dispatch(octavius_core::commands::move_clip(
            "nope",
            0.0,
            None
        )));
        assert_eq!(s.history.depth(), h0);

        // Delete of an id that is not present declines (C6 / TL-N01).
        assert!(!s.dispatch(EditorCommand::DeleteClip {
            clipIds: vec!["nope".into()]
        }));
        assert_eq!(s.history.depth(), h0, "no-op delete must not push");
    }

    #[test]
    fn mixed_batch_falls_back_to_snapshot_and_still_undoes() {
        let mut s = seeded_two_lanes();
        let before = s.project.clone();
        let h0 = s.history.depth();

        // A gesture that inserts AND moves: not representable as one clip
        // delta or one patch, so it must take the snapshot fallback.
        s.begin_batch();
        s.dispatch(add_clip(mk_clip("c", "v1", 5_000.0, 6_000.0), Some("v1".into())));
        s.dispatch(octavius_core::commands::move_clip("a", 300.0, None));
        s.end_batch();

        assert_eq!(s.history.depth(), h0 + 1, "gesture is one entry");
        assert_eq!(s.history.snapshot_entries(), 1, "mixed batch must snapshot");

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
    }

    #[test]
    fn clip_with_effects_and_keyframes_round_trips() {
        let mut s = seeded_two_lanes();
        s.dispatch(octavius_core::commands::apply_effect(
            "a",
            "gain",
            serde_json::json!({ "gain": 3.0 }),
            Some("e1".into()),
        ));
        s.dispatch(EditorCommand::SetKeyframeTrack {
            clipId: "a".into(),
            property: "opacity".into(),
            track: serde_json::json!({ "keyframes": [{ "time": 0.0, "value": 1.0 }] }),
        });
        s.history = octavius_core::history::History::new();
        let before = s.project.clone();

        assert!(s.dispatch(EditorCommand::DeleteClip {
            clipIds: vec!["a".into()]
        }));
        assert!(!s.project.keyframes_by_clip.contains_key("a"));

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
        assert_eq!(s.project.clips["a"].applied_effects.len(), 1);
        assert!(s.project.keyframes_by_clip.contains_key("a"));
    }

    #[test]
    fn linked_group_delete_undo_restores_all_siblings() {
        let mut s = seeded_two_lanes();
        s.dispatch(EditorCommand::LinkClips {
            clipIds: vec!["a".into(), "b".into()],
        });
        s.history = octavius_core::history::History::new();
        let before = s.project.clone();

        // Deleting one member deletes the whole linked group.
        assert!(s.dispatch(EditorCommand::DeleteClip {
            clipIds: vec!["a".into()]
        }));
        assert!(!s.project.clips.contains_key("a"));
        assert!(!s.project.clips.contains_key("b"));

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
        assert!(s.project.clips.contains_key("a"));
        assert!(s.project.clips.contains_key("b"));
    }

    #[test]
    fn clips_on_different_tracks_round_trip() {
        let mut s = seeded_two_lanes();
        s.dispatch(add_clip(mk_clip("x", "v2", 0.0, 500.0), Some("v2".into())));
        s.history = octavius_core::history::History::new();
        let before = s.project.clone();

        assert!(s.dispatch(EditorCommand::DeleteClip {
            clipIds: vec!["a".into(), "x".into()]
        }));
        assert_eq!(s.project.clips.len(), 1);

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
        assert_eq!(s.project.tracks["v1"].clip_ids, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(s.project.tracks["v2"].clip_ids, vec!["x".to_string()]);
    }

    #[test]
    fn snapshot_fallback_is_reported_for_unconverted_commands() {
        let mut s = seeded_two_lanes();
        s.history = octavius_core::history::History::new();
        // CLONE_CLIP has no reviewed inverse yet: it must still work, via the
        // bounded fallback, and that must be visible.
        assert!(s.dispatch(EditorCommand::CloneClip {
            clipId: "a".into()
        }));
        assert_eq!(s.history.depth(), 1);
        assert_eq!(s.history.snapshot_entries(), 1);
        assert_eq!(s.history.delta_entries(), 0);
        assert_eq!(s.history.snapshot_pushes(), 1);
        assert_eq!(s.history.delta_pushes(), 0);
    }

    // -- effect updates in a gesture ---------------------------------------

    fn seeded_with_effect() -> Store {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(octavius_core::commands::apply_effect(
            "a",
            "gain",
            serde_json::json!({ "gain": 1.0 }),
            Some("fx".into()),
        )));
        s.history = octavius_core::history::History::new();
        s
    }

    fn assert_effect_gain(s: &Store, expected: f64) {
        let e = s.project.clips["a"]
            .applied_effects
            .iter()
            .find(|e| e.id == "fx")
            .expect("effect must exist");
        assert_eq!(e.params["gain"], expected);
    }

    /// A gesture that moves a clip and then updates an effect must undo both.
    /// UPDATE_EFFECT has no batch-compatible inverse yet, so it invalidates the
    /// bounded accumulator and forces the existing batch snapshot.
    #[test]
    fn move_then_update_effect_in_batch_undoes_both() {
        let mut s = seeded_with_effect();
        let before = s.project.clone();

        s.begin_batch();
        assert!(s.dispatch(octavius_core::commands::move_clip("a", 500.0, None)));
        assert!(s.dispatch(octavius_core::commands::update_effect_params(
            "a",
            "fx",
            serde_json::json!({ "gain": 9.0 })
        )));
        s.end_batch();

        assert_eq!(s.history.depth(), 1, "gesture must be one history entry");
        assert_eq!(
            s.history.snapshot_entries(),
            1,
            "effect update must force the batch snapshot fallback"
        );
        assert_effect_gain(&s, 9.0);
        assert_eq!(s.project.clips["a"].display.from, 500.0);

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
        assert_effect_gain(&s, 1.0);
        assert_eq!(s.project.clips["a"].display.from, 0.0);
    }

    /// Reverse ordering must behave identically: the effect change cannot be
    /// dropped just because it came first and a patch came second.
    #[test]
    fn update_effect_then_move_in_batch_undoes_both() {
        let mut s = seeded_with_effect();
        let before = s.project.clone();

        s.begin_batch();
        assert!(s.dispatch(octavius_core::commands::update_effect_params(
            "a",
            "fx",
            serde_json::json!({ "gain": 9.0 })
        )));
        assert!(s.dispatch(octavius_core::commands::move_clip("a", 500.0, None)));
        s.end_batch();

        assert_eq!(s.history.depth(), 1, "gesture must be one history entry");
        assert_eq!(
            s.history.snapshot_entries(),
            1,
            "effect update must force the batch snapshot fallback"
        );
        assert_effect_gain(&s, 9.0);
        assert_eq!(s.project.clips["a"].display.from, 500.0);

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
        assert_effect_gain(&s, 1.0);
        assert_eq!(s.project.clips["a"].display.from, 0.0);
    }

    /// A failed UPDATE_EFFECT is not applied, so it must NOT invalidate the
    /// accumulator: an unrelated move in the same gesture stays bounded.
    #[test]
    fn failed_update_effect_does_not_invalidate_batch() {
        let mut s = seeded_with_effect();

        s.begin_batch();
        assert!(s.dispatch(octavius_core::commands::move_clip("a", 500.0, None)));
        assert!(!s.dispatch(octavius_core::commands::update_effect_params(
            "a",
            "missing-effect",
            serde_json::json!({ "gain": 9.0 })
        )));
        s.end_batch();

        assert_eq!(s.history.depth(), 1);
        assert_eq!(
            s.history.snapshot_entries(),
            0,
            "a failed effect update must not force a snapshot"
        );
        assert_eq!(s.history.delta_entries(), 1);
    }

    /// An effect-only gesture is still representable as a bounded ParamDiff.
    #[test]
    fn effect_only_batch_uses_param_diff_and_round_trips() {
        let mut s = seeded_with_effect();
        let before = s.project.clone();

        s.begin_batch();
        assert!(s.dispatch(octavius_core::commands::update_effect_params(
            "a",
            "fx",
            serde_json::json!({ "gain": 9.0 })
        )));
        s.end_batch();

        assert_eq!(s.history.depth(), 1);
        assert_eq!(s.history.snapshot_entries(), 0);
        assert_eq!(s.history.delta_entries(), 1, "pure effect change stays bounded");
        assert_effect_gain(&s, 9.0);

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
        assert_effect_gain(&s, 1.0);

        assert!(s.redo());
        assert_effect_gain(&s, 9.0);
        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
    }

    /// Repeated undo/redo must not degrade a mixed snapshot entry.
    #[test]
    fn mixed_effect_and_move_batch_survives_repeated_undo_redo() {
        let mut s = seeded_with_effect();
        let before = s.project.clone();

        s.begin_batch();
        assert!(s.dispatch(octavius_core::commands::move_clip("a", 500.0, None)));
        assert!(s.dispatch(octavius_core::commands::update_effect_params(
            "a",
            "fx",
            serde_json::json!({ "gain": 9.0 })
        )));
        s.end_batch();

        assert_eq!(s.history.depth(), 1);
        assert_eq!(s.history.snapshot_entries(), 1);
        let changed = s.project.clone();

        for _ in 0..6 {
            assert!(s.undo());
            assert_eq!(s.project.clone(), before);
            assert!(s.redo());
            assert_eq!(s.project.clone(), changed);
        }
    }

    /// Delete is the richest delta path: membership, keyframes, transitions,
    /// selection and root duration must all come back together.
    #[test]
    fn delete_undo_restores_every_attached_piece_of_project_state() {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(add_clip(
            mk_clip("x", "v2", 0.0, 9_000.0),
            Some("v2".into())
        )));
        assert!(s.dispatch(octavius_core::commands::apply_effect(
            "a",
            "gain",
            serde_json::json!({ "gain": 2.0 }),
            Some("fx".into())
        )));
        assert!(s.dispatch(EditorCommand::SetKeyframeTrack {
            clipId: "a".into(),
            property: "opacity".into(),
            track: serde_json::json!({ "keyframes": [{ "time": 0.0, "value": 1.0 }] }),
        }));
        assert!(s.dispatch(octavius_core::commands::apply_transition_with_id(
            "a",
            Some("b".into()),
            "cross-dissolve",
            500.0,
            Default::default(),
            None,
            None,
            None,
            Some(octavius_core::model::TransitionPlacement::Between),
            Some("tr".into())
        )));
        assert!(s.project.transitions.contains_key("tr"));
        assert!(s.dispatch(set_selection(vec!["a".into(), "x".into()])));
        assert!(s
            .project
            .sequences
            .get(&s.project.root_sequence_id.clone())
            .unwrap()
            .duration
            > 0.0);

        s.history = octavius_core::history::History::new();
        let before = s.project.clone();

        assert!(s.dispatch(EditorCommand::DeleteClip {
            clipIds: vec!["a".into(), "x".into()]
        }));
        assert!(!s.project.clips.contains_key("a"));
        assert!(!s.project.clips.contains_key("x"));
        assert!(!s.project.keyframes_by_clip.contains_key("a"));
        assert!(s.project.transitions.is_empty());
        assert!(s.project.ui.selection.is_empty());
        assert_eq!(s.history.snapshot_entries(), 0);

        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
        assert!(s.project.keyframes_by_clip.contains_key("a"));
        assert!(s.project.transitions.contains_key("tr"));
        assert_eq!(s.project.tracks["v1"].clip_ids, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(s.project.tracks["v2"].clip_ids, vec!["x".to_string()]);

        assert!(s.redo());
        assert!(!s.project.clips.contains_key("a"));
        assert!(!s.project.clips.contains_key("x"));
        assert!(s.project.clips.contains_key("b"), "untouched clip must stay");
        assert!(s.undo());
        assert_eq!(s.project.clone(), before);
    }

    // -- split history: compact inverse over the reducer's real mutations ----

    #[test]
    fn split_clip_uses_compact_delta_and_round_trips() {
        let mut s = seeded_two_lanes();
        let before = s.project.clone();

        assert!(s.dispatch(octavius_core::commands::split_clip("a", 500.0)));
        assert_eq!(s.history.depth(), 1);
        assert_eq!(
            s.history.snapshot_entries(),
            0,
            "SPLIT_CLIP must not push a project snapshot"
        );
        assert_eq!(s.history.delta_entries(), 1);
        assert_eq!(s.history.snapshot_pushes(), 0);
        assert_eq!(s.history.delta_pushes(), 1);

        assert!(!s.project.clips.contains_key("a"));
        assert_eq!(s.project.clips.len(), 3, "one clip became two pieces");
        assert_eq!(s.project.ui.selection.len(), 2);
        let after = s.project.clone();

        assert!(s.undo());
        assert_eq!(s.project, before);
        assert!(s.redo());
        assert_eq!(s.project, after);
        assert!(s.undo());
        assert_eq!(s.project, before);
        assert!(s.redo());
        assert_eq!(s.project, after);
    }

    #[test]
    fn split_clip_undo_restores_keyframes_transitions_and_duration() {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(EditorCommand::SetKeyframeTrack {
            clipId: "a".into(),
            property: "opacity".into(),
            track: serde_json::json!({ "keyframes": [
                { "id": "k1", "time": 100.0, "value": 1.0 },
                { "id": "k2", "time": 800.0, "value": 0.25 }
            ] }),
        }));
        assert!(s.dispatch(octavius_core::commands::apply_transition_with_id(
            "a",
            Some("b".into()),
            "cross-dissolve",
            500.0,
            Default::default(),
            None,
            None,
            None,
            Some(octavius_core::model::TransitionPlacement::Between),
            Some("tr".into()),
        )));
        s.history = octavius_core::history::History::new();
        let before = s.project.clone();
        let duration_before = s.project.sequences[&s.project.root_sequence_id].duration;

        assert!(s.dispatch(octavius_core::commands::split_clip("a", 500.0)));
        assert_eq!(s.history.snapshot_entries(), 0);
        // The transition follows the surviving right half.
        assert_ne!(s.project.transitions["tr"].outgoing_clip_id, "a");
        let after = s.project.clone();

        assert!(s.undo());
        assert_eq!(s.project, before);
        assert_eq!(s.project.transitions["tr"].outgoing_clip_id, "a");
        assert_eq!(
            s.project.sequences[&s.project.root_sequence_id].duration,
            duration_before
        );
        assert!(s.project.keyframes_by_clip.contains_key("a"));

        assert!(s.redo());
        assert_eq!(s.project, after);
        assert!(s.undo());
        assert_eq!(s.project, before);
    }

    #[test]
    fn split_linked_group_across_tracks_round_trips() {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(add_clip(
            mk_clip("c", "v2", 0.0, 1_000.0),
            Some("v2".into())
        )));
        assert!(s.dispatch(EditorCommand::LinkClips {
            clipIds: vec!["a".into(), "c".into()]
        }));
        s.history = octavius_core::history::History::new();
        let before = s.project.clone();

        assert!(s.dispatch(octavius_core::commands::split_clip("a", 500.0)));
        assert_eq!(s.history.snapshot_entries(), 0);
        assert!(!s.project.clips.contains_key("a"));
        assert!(!s.project.clips.contains_key("c"));
        assert_eq!(s.project.clips.len(), 5, "b plus four pieces");
        assert_eq!(s.project.ui.selection.len(), 4);
        // A multi-clip split assigns fresh left/right link groups.
        let groups: std::collections::HashSet<String> = s
            .project
            .ui
            .selection
            .iter()
            .filter_map(|id| s.project.clips[id].link_group_id.clone())
            .collect();
        assert_eq!(groups.len(), 2);
        let after = s.project.clone();

        assert!(s.undo());
        assert_eq!(s.project, before);
        assert!(s.project.clips["a"].link_group_id == s.project.clips["c"].link_group_id);

        assert!(s.redo());
        assert_eq!(s.project, after);
        assert!(s.undo());
        assert_eq!(s.project, before);
    }

    #[test]
    fn sequential_splits_on_multiple_tracks_undo_in_order() {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(add_clip(
            mk_clip("c", "v2", 0.0, 1_000.0),
            Some("v2".into())
        )));
        s.history = octavius_core::history::History::new();
        let before = s.project.clone();

        assert!(s.dispatch(octavius_core::commands::split_clip("a", 500.0)));
        let after_first = s.project.clone();
        assert!(s.dispatch(octavius_core::commands::split_clip("c", 400.0)));
        let after_second = s.project.clone();

        assert_eq!(s.history.depth(), 2);
        assert_eq!(s.history.snapshot_entries(), 0);
        assert_eq!(s.history.delta_entries(), 2);

        assert!(s.undo());
        assert_eq!(s.project, after_first);
        assert!(s.undo());
        assert_eq!(s.project, before);
        assert!(s.redo());
        assert_eq!(s.project, after_first);
        assert!(s.redo());
        assert_eq!(s.project, after_second);
    }

    #[test]
    fn split_history_does_not_scale_with_project_size() {
        let run = |filler: usize| {
            let mut s = seeded_two_lanes();
            for k in 0..filler {
                let id = format!("f{k}");
                assert!(s.dispatch(add_clip(
                    mk_clip(&id, "v2", k as f64 * 10.0, k as f64 * 10.0 + 5.0),
                    Some("v2".into())
                )));
            }
            s.history = octavius_core::history::History::new();
            assert!(s.dispatch(octavius_core::commands::split_clip("a", 500.0)));
            assert_eq!(s.history.snapshot_entries(), 0);
            s.history.bytes()
        };

        let small = run(0);
        let big = run(1_000);
        assert_eq!(
            small, big,
            "one split must cost the same whether the project has 2 or 1,002 clips"
        );
        assert!(small < 16 * 1024, "split delta was {small} bytes");
    }

    #[test]
    fn failed_split_is_a_noop_and_creates_no_history() {
        let mut s = seeded_two_lanes();
        let before = s.project.clone();
        assert!(!s.dispatch(octavius_core::commands::split_clip("a", 5_000.0)));
        assert!(!s.dispatch(octavius_core::commands::split_clip(
            "missing", 500.0
        )));
        assert_eq!(s.history.depth(), 0);
        assert_eq!(s.project, before);
    }

    #[test]
    fn failed_split_undo_leaves_stacks_and_project_untouched() {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(octavius_core::commands::split_clip("a", 500.0)));

        // Desynchronise the project: one expected piece is gone, so the delta
        // must refuse before writing anything.
        let piece = s.project.ui.selection[0].clone();
        s.project.clips.remove(&piece);
        let before = s.project.clone();
        let (depth, redo, bytes) = (s.history.depth(), s.history.redo_depth(), s.history.bytes());

        assert!(!s.undo());
        assert_eq!(s.project, before);
        assert_eq!(s.history.depth(), depth - 1);
        assert_eq!(s.history.redo_depth(), redo);
        assert_eq!(s.history.quarantined_count(), 1);
    }

    #[test]
    fn failed_split_redo_leaves_stacks_and_project_untouched() {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(octavius_core::commands::split_clip("a", 500.0)));
        assert!(s.undo());

        // The source clip redo expects is gone.
        s.project.clips.remove("a");
        let before = s.project.clone();
        let (depth, redo, bytes) = (s.history.depth(), s.history.redo_depth(), s.history.bytes());

        assert!(!s.redo());
        assert_eq!(s.project, before);
        assert_eq!(s.history.depth(), depth);
        assert_eq!(s.history.redo_depth(), redo - 1);
        assert_eq!(s.history.quarantined_count(), 1);
    }

    #[test]
    fn split_entry_is_reported_and_retained_under_a_tiny_budget() {
        let mut s = seeded_two_lanes();
        let before = s.project.clone();
        s.history = octavius_core::history::History::with_byte_budget(1);

        assert!(s.dispatch(octavius_core::commands::split_clip("a", 500.0)));
        assert_eq!(s.history.depth(), 1);
        assert!(s.history.bytes() > 1);
        assert_eq!(s.history.oversized_entries(), 1);
        assert_eq!(s.history.snapshot_pushes(), 0);

        assert!(s.undo());
        assert_eq!(s.project, before);
    }

    #[test]
    fn d04_undo_and_redo_declined_during_open_batch() {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(octavius_core::commands::move_clip("a", 100.0, None)));
        s.begin_batch();
        assert!(!s.undo(), "D-04: undo must decline while batch_depth > 0");
        assert!(!s.redo(), "D-04: redo must decline while batch_depth > 0");
        s.end_batch();
        assert!(s.undo(), "undo succeeds once batch closes");
    }

    #[test]
    fn hist01_history_policy_is_consumed_from_command_semantics() {
        use octavius_core::command_registry::{
            command_semantics, HistoryPolicy, IdentityPolicy,
        };
        let move_cmd = octavius_core::commands::move_clip("a", 100.0, None);
        assert_eq!(command_semantics(&move_cmd).history, HistoryPolicy::Undoable);
        assert_eq!(command_semantics(&move_cmd).identity, IdentityPolicy::Preserve);
        assert_eq!(
            command_semantics(&octavius_core::commands::split_clip("a", 500.0)).identity,
            IdentityPolicy::CreateAndDelete
        );

        let mut s = seeded_two_lanes();
        let (rev0, depth0) = (s.revision(), s.history.depth());

        // Committed content mutation: exactly one history entry and one revision.
        assert!(s.dispatch(move_cmd));
        assert_eq!(s.history.depth(), depth0 + 1);
        assert_eq!(s.revision(), rev0 + 1);
        let after = s.project.clone();

        // Undo / redo restore exact states.
        assert!(s.undo());
        assert_eq!(s.history.depth(), depth0);
        assert!(s.redo());
        assert_eq!(s.project, after);
        assert_eq!(s.history.depth(), depth0 + 1);

        // Rejected command: no history, no revision.
        let (rev1, depth1) = (s.revision(), s.history.depth());
        assert!(!s.dispatch(octavius_core::commands::move_clip("missing", 10.0, None)));
        assert_eq!(s.history.depth(), depth1, "a rejected command must not push history");
        assert_eq!(s.revision(), rev1, "a rejected command must not bump revision");
    }

    #[test]
    fn hist01_clear_all_is_undoable_and_restores_project() {
        let mut s = seeded_two_lanes();
        let before = s.project.clone();
        let (rev0, depth0) = (s.revision(), s.history.depth());

        assert!(s.dispatch(octavius_core::commands::EditorCommand::ClearAll));
        assert!(s.project.clips.is_empty(), "ClearAll must remove every clip");
        // Identity policy is Delete; history policy is independently Undoable.
        assert_eq!(s.revision(), rev0 + 1, "ClearAll must bump the revision once");
        assert_eq!(s.history.depth(), depth0 + 1, "ClearAll must push one history entry");

        assert!(s.undo());
        assert_eq!(s.project, before, "undo must restore the cleared project exactly");
        assert_eq!(s.history.depth(), depth0);
    }

    #[test]
    fn hist01_content_families_have_one_entry_and_exact_undo_redo() {
        fn mk_upload(id: &str) -> octavius_core::model::UploadedFile {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "fileName": "clip.mp4",
                "filePath": "C:/tmp/clip.mp4",
                "fileSize": 10,
                "contentType": "video/mp4",
                "type": "video",
                "objectUrl": "C:/tmp/clip.mp4",
                "status": "ready",
                "createdAt": 0
            }))
            .unwrap()
        }
        type Step = fn(&mut Store);
        type Op = fn(&mut Store) -> bool;
        let none: Step = |_| {};
        let adjacent_pair: Step = |s| {
            assert!(s.dispatch(octavius_core::commands::move_clip(
                "b",
                1_000.0,
                None
            )));
        };
        let adjacent_with_transition: Step = |s| {
            assert!(s.dispatch(octavius_core::commands::move_clip(
                "b",
                1_000.0,
                None
            )));
            assert!(s.dispatch(octavius_core::commands::apply_transition(
                "a",
                Some("b".into()),
                "crossDissolve",
                200.0,
                std::collections::HashMap::new(),
                None,
                None,
                None,
                None,
            )));
        };
        let keyframe_added: Step = |s| {
            assert!(s.dispatch(EditorCommand::KeyframeAdd {
                clipId: "a".into(),
                property: "opacity".into(),
                timeMs: 500.0,
                value: serde_json::json!(0.5),
                interpolation: None,
                keyframeId: Some("kf1".into()),
            }));
        };
        let effect_applied: Step = |s| {
            assert!(s.dispatch(octavius_core::commands::apply_effect(
                "a",
                "brightness",
                serde_json::json!({ "amount": 10.0 }),
                None,
            )));
        };
        let upload_added: Step = |s| {
            assert!(s.dispatch(EditorCommand::AddUpload {
                upload: mk_upload("u1")
            }));
        };
        let copied: Step = |s| {
            assert!(s.dispatch(EditorCommand::CopySelection {
                clipIds: vec!["a".into()]
            }));
        };
        let cases: Vec<(&str, Step, Op)> = vec![
            // Clip mutations.
            ("split", none, |s| {
                s.dispatch(octavius_core::commands::split_clip("a", 500.0))
            }),
            ("move", none, |s| {
                s.dispatch(octavius_core::commands::move_clip("a", 100.0, None))
            }),
            ("delete", none, |s| {
                s.dispatch(EditorCommand::DeleteClip {
                    clipIds: vec!["a".into()],
                })
            }),
            ("update_clip", none, |s| {
                s.dispatch(EditorCommand::UpdateClip {
                    clipId: "a".into(),
                    details: Some(serde_json::json!({ "volume": 42 })),
                    transform: None,
                    display: None,
                    trim: None,
                    name: None,
                    appliedEffects: None,
                    assetId: None,
                })
            }),
            ("trim", none, |s| {
                s.dispatch(octavius_core::commands::trim_clip(
                    "a",
                    octavius_core::model::TimeRange {
                        from: 0.0,
                        to: 500.0,
                    },
                    None,
                ))
            }),
            ("link", none, |s| {
                s.dispatch(octavius_core::commands::link_clips(vec![
                    "a".into(),
                    "b".into(),
                ]))
            }),
            // Tracks.
            ("track_add", none, |s| {
                s.dispatch(EditorCommand::AddTrack {
                    track: mk_track("v3", 2),
                })
            }),
            ("track_remove", none, |s| {
                s.dispatch(EditorCommand::RemoveTrack {
                    trackId: "v2".into(),
                })
            }),
            ("track_update", none, |s| {
                s.dispatch(octavius_core::commands::update_track(
                    "v1",
                    Some(true),
                    None,
                    None,
                    None,
                    None,
                ))
            }),
            // Keyframes.
            ("keyframe_add", none, |s| {
                s.dispatch(EditorCommand::KeyframeAdd {
                    clipId: "a".into(),
                    property: "opacity".into(),
                    timeMs: 500.0,
                    value: serde_json::json!(0.5),
                    interpolation: None,
                    keyframeId: Some("kf2".into()),
                })
            }),
            ("keyframe_remove", keyframe_added, |s| {
                s.dispatch(EditorCommand::KeyframeRemove {
                    clipId: "a".into(),
                    property: "opacity".into(),
                    keyframeId: "kf1".into(),
                })
            }),
            // Transitions.
            ("transition_apply", adjacent_pair, |s| {
                s.dispatch(octavius_core::commands::apply_transition(
                    "a",
                    Some("b".into()),
                    "crossDissolve",
                    200.0,
                    std::collections::HashMap::new(),
                    None,
                    None,
                    None,
                    None,
                ))
            }),
            ("transition_remove", adjacent_with_transition, |s| {
                let id = s
                    .project
                    .transitions
                    .keys()
                    .next()
                    .cloned()
                    .expect("setup must create a transition");
                s.dispatch(octavius_core::commands::remove_transition(&id))
            }),
            // Effects.
            ("effect_apply", none, |s| {
                s.dispatch(octavius_core::commands::apply_effect(
                    "a",
                    "brightness",
                    serde_json::json!({ "amount": 10.0 }),
                    None,
                ))
            }),
            ("effect_remove", effect_applied, |s| {
                let id = s.project.clips["a"].applied_effects[0].id.clone();
                s.dispatch(octavius_core::commands::remove_effect("a", &id))
            }),
            // Media / uploads.
            ("upload_add", none, |s| {
                s.dispatch(EditorCommand::AddUpload {
                    upload: mk_upload("u2"),
                })
            }),
            ("upload_remove", upload_added, |s| {
                s.dispatch(EditorCommand::RemoveUpload { id: "u1".into() })
            }),
            // Clipboard content.
            ("paste", copied, |s| {
                s.dispatch(EditorCommand::PasteAtPlayhead { playheadMs: None })
            }),
            ("cut", none, |s| {
                s.dispatch(EditorCommand::CutSelection {
                    clipIds: vec!["a".into()],
                })
            }),
        ];
        for (name, setup, op) in cases {
            let mut s = seeded_two_lanes();
            setup(&mut s);
            let before = s.project.clone();
            let (rev0, depth0) = (s.revision(), s.history.depth());

            assert!(op(&mut s), "{name} must apply");
            let after = s.project.clone();
            assert_ne!(after, before, "{name} must change the project");
            assert_eq!(s.revision(), rev0 + 1, "{name}: exactly one revision bump");
            assert_eq!(s.history.depth(), depth0 + 1, "{name}: exactly one history entry");

            assert!(s.undo(), "{name}: undo must apply");
            assert_eq!(s.project, before, "{name}: undo must restore the exact prior state");
            assert!(s.redo(), "{name}: redo must apply");
            assert_eq!(s.project, after, "{name}: redo must restore the exact edited state");
        }
    }

    /// PA-12 rejection/no-op semantics through the real dispatch path: a
    /// rejected command never bumps the revision or history and an unchanged
    /// write reports false. HIST-01 closed the former limitation where an arm
    /// returned true for a missing target (REMOVE_EFFECT, UPDATE_MARKER).
    #[test]
    fn hist01_rejections_and_noops_are_recorded() {
        let mut s = seeded_two_lanes();
        let (rev0, depth0) = (s.revision(), s.history.depth());
        let before = s.project.clone();

        // Rejections: unknown clip id for each content family.
        assert!(!s.dispatch(octavius_core::commands::split_clip("missing", 100.0)));
        assert!(!s.dispatch(octavius_core::commands::move_clip("missing", 100.0, None)));
        assert!(!s.dispatch(octavius_core::commands::apply_effect(
            "missing",
            "brightness",
            serde_json::json!({}),
            None,
        )));
        assert!(!s.dispatch(EditorCommand::KeyframeAdd {
            clipId: "missing".into(),
            property: "opacity".into(),
            timeMs: 0.0,
            value: serde_json::json!(1.0),
            interpolation: None,
            keyframeId: Some("kf-x".into()),
        }));
        assert!(!s.dispatch(EditorCommand::RemoveMarker { id: "missing".into() }));
        assert_eq!(s.revision(), rev0, "rejections must not bump the revision");
        assert_eq!(s.history.depth(), depth0, "rejections must not add history");
        assert_eq!(s.project, before, "rejections must not mutate the project");

        // Rejected duplicate effect id: the SAME command (same effect id)
        // dispatched twice; the second is rejected by the reducer.
        let duplicate = octavius_core::commands::apply_effect(
            "a",
            "brightness",
            serde_json::json!({ "amount": 10.0 }),
            None,
        );
        assert!(s.dispatch(duplicate.clone()));
        let (rev1, depth1) = (s.revision(), s.history.depth());
        let after_apply = s.project.clone();
        assert!(!s.dispatch(duplicate));
        assert_eq!(s.revision(), rev1);
        assert_eq!(s.history.depth(), depth1);
        assert_eq!(s.project, after_apply);

        // HIST-01: REMOVE_EFFECT for a missing id is a no-op (false), so no
        // revision bump and no undo entry.
        let (rev_r, depth_r) = (s.revision(), s.history.depth());
        let before_remove = s.project.clone();
        assert!(!s.dispatch(octavius_core::commands::remove_effect(
            "a",
            "no-such-effect"
        )));
        assert_eq!(s.project, before_remove);
        assert_eq!(s.revision(), rev_r);
        assert_eq!(s.history.depth(), depth_r);

        // Successful write then identical rewrite: the second is a no-op (false).
        let track = serde_json::json!({ "keyframes": [], "property": "opacity" });
        assert!(s.dispatch(EditorCommand::SetKeyframeTrack {
            clipId: "a".into(),
            property: "opacity".into(),
            track: track.clone(),
        }));
        let (rev2, depth2) = (s.revision(), s.history.depth());
        assert!(!s.dispatch(EditorCommand::SetKeyframeTrack {
            clipId: "a".into(),
            property: "opacity".into(),
            track,
        }));
        assert_eq!(s.revision(), rev2);
        assert_eq!(s.history.depth(), depth2);

        // HIST-01: UPDATE_MARKER on a missing id is a no-op (false), so no
        // revision bump and no undo entry.
        let (rev3, depth3) = (s.revision(), s.history.depth());
        let before_marker = s.project.clone();
        assert!(!s.dispatch(EditorCommand::UpdateMarker {
            id: "missing".into(),
            updates: serde_json::json!({ "name": "x" }),
        }));
        assert_eq!(s.project, before_marker);
        assert_eq!(s.revision(), rev3);
        assert_eq!(s.history.depth(), depth3);
    }

    // -----------------------------------------------------------------------
    // HIST-01: no-op arms must not manufacture undo entries (2026-12-22)
    // -----------------------------------------------------------------------

    /// A no-op dispatch must report false, leave the project byte-identical,
    /// and cost neither a revision bump nor a history entry.
    fn assert_noop<F>(s: &mut Store, name: &str, op: F)
    where
        F: FnOnce(&mut Store) -> bool,
    {
        let before = s.project.clone();
        let (rev0, depth0) = (s.revision(), s.history.depth());
        assert!(!op(s), "{name}: a no-op must report false");
        assert_eq!(s.project, before, "{name}: a no-op must not mutate the project");
        assert_eq!(s.revision(), rev0, "{name}: a no-op must not bump the revision");
        assert_eq!(s.history.depth(), depth0, "{name}: a no-op must not push history");
    }

    /// A real change costs exactly one revision and one history entry, and
    /// undo/redo restore the exact states.
    fn assert_one_entry<F>(s: &mut Store, name: &str, op: F)
    where
        F: FnOnce(&mut Store) -> bool,
    {
        let before = s.project.clone();
        let (rev0, depth0) = (s.revision(), s.history.depth());
        assert!(op(s), "{name}: the change must apply");
        let after = s.project.clone();
        assert_ne!(after, before, "{name}: the change must mutate the project");
        assert_eq!(s.revision(), rev0 + 1, "{name}: exactly one revision bump");
        assert_eq!(s.history.depth(), depth0 + 1, "{name}: exactly one history entry");
        assert!(s.undo(), "{name}: undo must apply");
        assert_eq!(s.project, before, "{name}: undo must restore the exact prior state");
        assert!(s.redo(), "{name}: redo must apply");
        assert_eq!(s.project, after, "{name}: redo must restore the exact edited state");
    }

    /// REMOVE_EFFECT: unknown clip / missing instance are no-ops (TS returns
    /// the same state, reducer.ts:1387-1389); removing a present effect is one
    /// undoable entry.
    #[test]
    fn hist01_remove_effect_noop_and_change() {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(octavius_core::commands::apply_effect(
            "a",
            "brightness",
            serde_json::json!({ "amount": 10.0 }),
            None,
        )));
        let effect_id = s.project.clips["a"].applied_effects[0].id.clone();

        assert_noop(&mut s, "remove_effect(missing clip)", |s| {
            s.dispatch(octavius_core::commands::remove_effect(
                "missing",
                &effect_id,
            ))
        });
        assert_noop(&mut s, "remove_effect(missing effect)", |s| {
            s.dispatch(octavius_core::commands::remove_effect(
                "a",
                "no-such-effect",
            ))
        });
        assert_one_entry(&mut s, "remove_effect", |s| {
            s.dispatch(octavius_core::commands::remove_effect("a", &effect_id))
        });
        assert!(s.project.clips["a"].applied_effects.is_empty());
    }

    /// UPDATE_MARKER: missing id and an identical patch are no-ops; a real
    /// field change is one undoable entry.
    #[test]
    fn hist01_update_marker_noop_and_change() {
        let mut s = seeded_two_lanes();
        let marker: octavius_core::model::TimelineMarker =
            serde_json::from_value(serde_json::json!({
                "id": "m1",
                "timeMs": 100.0,
                "label": "Cue",
                "color": "color1",
                "type": "marker"
            }))
            .unwrap();
        assert!(s.dispatch(EditorCommand::AddMarker { marker }));

        assert_noop(&mut s, "update_marker(missing id)", |s| {
            s.dispatch(octavius_core::commands::update_marker(
                "missing",
                serde_json::json!({ "label": "x" }),
            ))
        });
        assert_noop(&mut s, "update_marker(identical value)", |s| {
            s.dispatch(octavius_core::commands::update_marker(
                "m1",
                serde_json::json!({ "label": "Cue" }),
            ))
        });
        assert_one_entry(&mut s, "update_marker", |s| {
            s.dispatch(octavius_core::commands::update_marker(
                "m1",
                serde_json::json!({ "label": "Renamed", "timeMs": 250.0 }),
            ))
        });
        assert_eq!(s.project.timeline_markers[0].label, "Renamed");
        assert_eq!(s.project.timeline_markers[0].time_ms, 250.0);
    }

    /// RENAME_FOLDER: missing id and an identical name are no-ops; a real
    /// rename is one undoable entry.
    #[test]
    fn hist01_rename_folder_noop_and_change() {
        let mut s = seeded_two_lanes();
        let folder: octavius_core::model::ProjectFolder =
            serde_json::from_value(serde_json::json!({
                "id": "f1",
                "name": "Media",
                "createdAt": 0
            }))
            .unwrap();
        assert!(s.dispatch(EditorCommand::AddFolder { folder }));

        assert_noop(&mut s, "rename_folder(missing id)", |s| {
            s.dispatch(octavius_core::commands::rename_folder("missing", "x"))
        });
        assert_noop(&mut s, "rename_folder(identical name)", |s| {
            s.dispatch(octavius_core::commands::rename_folder("f1", "Media"))
        });
        assert_one_entry(&mut s, "rename_folder", |s| {
            s.dispatch(octavius_core::commands::rename_folder("f1", "Renamed"))
        });
        assert_eq!(s.project.folders[0].name, "Renamed");
    }

    /// UPDATE_UPLOAD: missing id and an identical patch are no-ops; a real
    /// field change is one undoable entry.
    #[test]
    fn hist01_update_upload_noop_and_change() {
        let mut s = seeded_two_lanes();
        let upload: octavius_core::model::UploadedFile =
            serde_json::from_value(serde_json::json!({
                "id": "u1",
                "fileName": "clip.mp4",
                "filePath": "C:/tmp/clip.mp4",
                "fileSize": 10,
                "contentType": "video/mp4",
                "type": "video",
                "objectUrl": "C:/tmp/clip.mp4",
                "status": "ready",
                "createdAt": 0
            }))
            .unwrap();
        assert!(s.dispatch(EditorCommand::AddUpload { upload }));

        assert_noop(&mut s, "update_upload(missing id)", |s| {
            s.dispatch(octavius_core::commands::update_upload(
                "missing",
                serde_json::json!({ "status": "done" }),
            ))
        });
        assert_noop(&mut s, "update_upload(identical value)", |s| {
            s.dispatch(octavius_core::commands::update_upload(
                "u1",
                serde_json::json!({ "status": "ready" }),
            ))
        });
        assert_one_entry(&mut s, "update_upload", |s| {
            s.dispatch(octavius_core::commands::update_upload(
                "u1",
                serde_json::json!({ "status": "done", "progress": 55.0 }),
            ))
        });
        assert_eq!(s.project.uploads[0].status, "done");
        assert_eq!(s.project.uploads[0].progress, 55.0);
    }

    /// Clipboard copy is store-local: no project change, no revision, no
    /// history entry.
    #[test]
    fn hist01_clipboard_copy_is_store_local() {
        let mut s = seeded_two_lanes();
        let (rev0, depth0) = (s.revision(), s.history.depth());
        let before = s.project.clone();
        assert!(s.dispatch(EditorCommand::CopySelection {
            clipIds: vec!["a".into()],
        }));
        assert_eq!(s.clipboard.len(), 1);
        assert_eq!(s.project, before);
        assert_eq!(s.revision(), rev0);
        assert_eq!(s.history.depth(), depth0);
    }

    /// E5: proxy attach/toggle/detach are undoable project commands; an
    /// unknown asset, a missing proxy and an identical write are all rejected
    /// or no-ops; the original media identity is never touched.
    #[test]
    fn proxy_commands_are_undoable_and_reject_invalid_associations() {
        use octavius_core::model::{MediaAsset, MediaProxy, MediaProxyStatus};
        let mut s = seeded_two_lanes();
        let original_hash = "b".repeat(64);
        let asset: MediaAsset = serde_json::from_value(serde_json::json!({
            "id": "m1",
            "name": "m.mp4",
            "kind": "video",
            "nativePath": "C:/media/m.mp4",
            "contentHash": original_hash,
            "storageMode": "managed",
        }))
        .unwrap();
        assert!(s.dispatch(octavius_core::commands::add_media_asset(asset)));

        let proxy = MediaProxy {
            proxy_asset_id: "p1".into(),
            blob_hash: "a".repeat(64),
            path: "C:/p/proxies/m1.mp4".into(),
            width: 1280,
            height: 720,
            profile_id: "h264-mp4-yuv420p-720p-crf20".into(),
            generator_version: 1,
            source_content_hash: Some(original_hash.clone()),
            active: false,
            status: MediaProxyStatus::Ready,
        };

        // Attach: exactly one revision and one history entry, exact undo/redo.
        let before = s.project.clone();
        let (rev0, depth0) = (s.revision(), s.history.depth());
        assert!(s.dispatch(octavius_core::commands::attach_proxy("m1", proxy.clone())));
        assert_eq!(s.revision(), rev0 + 1);
        assert_eq!(s.history.depth(), depth0 + 1);
        assert_eq!(s.project.media_assets[0].proxy.as_ref(), Some(&proxy));
        assert!(s.undo());
        assert_eq!(s.project, before, "undo restores the exact prior state");
        assert!(s.redo());
        assert_eq!(s.project.media_assets[0].proxy.as_ref(), Some(&proxy));

        // An identical re-attach is a no-op: no revision, no history entry.
        let (rev1, depth1) = (s.revision(), s.history.depth());
        assert!(!s.dispatch(octavius_core::commands::attach_proxy("m1", proxy.clone())));
        assert_eq!(s.revision(), rev1);
        assert_eq!(s.history.depth(), depth1);

        // Toggle: one entry; the same value again is a no-op.
        assert!(s.dispatch(octavius_core::commands::set_proxy_active("m1", true)));
        assert!(s.project.media_assets[0].proxy.as_ref().unwrap().active);
        let (rev2, depth2) = (s.revision(), s.history.depth());
        assert!(!s.dispatch(octavius_core::commands::set_proxy_active("m1", true)));
        assert_eq!(s.revision(), rev2);
        assert_eq!(s.history.depth(), depth2);

        // Detach: removes the reference; a second detach is rejected.
        assert!(s.dispatch(octavius_core::commands::detach_proxy("m1")));
        assert!(s.project.media_assets[0].proxy.is_none());
        assert!(!s.dispatch(octavius_core::commands::detach_proxy("m1")));

        // Unknown asset / no attached proxy: rejected without state change.
        let (rev3, depth3) = (s.revision(), s.history.depth());
        assert!(!s.dispatch(octavius_core::commands::attach_proxy("missing", proxy.clone())));
        assert!(!s.dispatch(octavius_core::commands::set_proxy_active("missing", true)));
        assert!(!s.dispatch(octavius_core::commands::set_proxy_active("m1", true)));
        assert_eq!(s.revision(), rev3);
        assert_eq!(s.history.depth(), depth3);

        // Original media identity is untouched by any proxy operation.
        let asset = &s.project.media_assets[0];
        assert_eq!(asset.native_path.as_deref(), Some("C:/media/m.mp4"));
        assert_eq!(asset.content_hash.as_deref(), Some(original_hash.as_str()));
    }

    #[test]
    fn d09_paste_effects_bumps_revision_and_last_changed() {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(octavius_core::commands::apply_effect(
            "a",
            "brightness",
            serde_json::json!({"amount": 10.0}),
            None,
        )));
        let rev_before = s.revision();
        assert!(s.copy_effects_to_clipboard("a", None));
        assert!(s.paste_effects_from_clipboard("a"));
        assert_eq!(s.revision(), rev_before + 1, "D-09: paste_effects must bump revision");
        assert!(!s.last_changed().is_empty());
    }

    #[test]
    fn tl_n06_cancel_batch_decrements_one_level() {
        let mut s = seeded_two_lanes();
        s.begin_batch();
        s.begin_batch();
        assert_eq!(s.batch_depth, 2);
        s.cancel_batch(false);
        assert_eq!(s.batch_depth, 1, "TL-N06: inner cancel_batch decrements one level");
        s.cancel_batch(false);
        assert_eq!(s.batch_depth, 0);
    }

    #[test]
    fn nested_cancel_preserves_outer_batch_and_its_history() {
        use octavius_core::commands::set_project_name;
        let mut store = Store::new("original");
        store.begin_batch();
        assert!(store.dispatch(set_project_name("outer")));
        store.begin_batch();
        assert!(store.dispatch(set_project_name("inner")));
        store.cancel_batch(true);
        assert_eq!(store.project.name, "outer");
        assert!(store.in_batch());
        store.end_batch();
        assert!(store.undo());
        assert_eq!(store.project.name, "original");
        assert!(store.redo());
        assert_eq!(store.project.name, "outer");
    }

    #[test]
    fn tl_n13_copy_paste_preserves_keyframe_tracks() {
        let mut s = seeded_two_lanes();
        assert!(s.dispatch(octavius_core::commands::set_keyframe_track(
            "a",
            "opacity",
            serde_json::json!({
                "property": "opacity",
                "defaultValue": 100,
                "keyframes": [{"id": "k1", "time": 0, "value": 50, "interpolation": "linear"}]
            })
        )));
        assert!(s.copy_to_clipboard(&["a".into()]));
        assert!(s.paste_from_clipboard(Some(2000.0)));
        let pasted_id = s.project.ui.selection[0].clone();
        assert_ne!(pasted_id, "a");
        assert!(
            s.project.keyframes_by_clip.get(&pasted_id).and_then(|v| v.get("opacity")).is_some(),
            "TL-N13: pasted clip must retain keyframe tracks"
        );
    }

    #[test]
    fn paste_insert_fenced_is_one_undoable_native_edit() {
        let mut store = seeded_two_lanes();
        assert!(store.copy_to_clipboard(&["a".into()]));
        let before = store.project.clone();
        let receipt = store.dispatch_fenced(uuid::Uuid::new_v4(), store.fence(),
            EditorCommand::PasteInsert { playheadMs: Some(1000.0) }).unwrap();
        assert!(matches!(receipt.outcome, crate::dispatch_fenced::ReceiptOutcome::Committed));
        let pasted = store.project.ui.selection[0].clone();
        assert_ne!(pasted, "a");
        assert_eq!(store.project.clips[&pasted].display.from, 1000.0);
        assert_eq!(store.project.clips["b"].display.from, 3000.0);
        let after = store.project.clone();
        assert!(store.undo());
        assert_eq!(store.project, before);
        assert!(store.redo());
        assert_eq!(store.project, after);
    }

    #[test]
    fn animated_effect_gesture_restores_parameters_and_keyframes() {
        use octavius_core::commands::EffectKeyframeEdit;
        use octavius_core::model::AppliedEffect;
        use serde_json::json;
        let mut store = seeded_two_lanes();
        assert!(store.dispatch(EditorCommand::ApplyEffect {
            clipId: "a".into(), effect: AppliedEffect {
                id: "fx".into(), kind: "brightness".into(), params: json!({"brightness": 100}), enabled: true,
            },
        }));
        let before = store.project.clone();
        store.begin_batch();
        for value in [120, 140] {
            assert!(store.dispatch(EditorCommand::UpdateEffectAt {
                clipId: "a".into(), effectId: "fx".into(), params: json!({"brightness": value}),
                keyframes: vec![EffectKeyframeEdit { clip_id: "a".into(),
                    property: "effect.fx.brightness".into(), time_ms: 100.0, value: json!(value) }],
            }));
        }
        store.end_batch();
        let after = store.project.clone();
        assert!(store.undo());
        assert_eq!(store.project, before);
        assert!(store.redo());
        assert_eq!(store.project, after);
    }
}
