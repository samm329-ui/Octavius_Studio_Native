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
use octavius_core::history::History;
use octavius_core::model::{create_empty_project, AppliedEffect, Clip, Project};
use octavius_core::reducer::{is_undoable, reduce};

use crate::changed_slices::{changed_slices, SLICE_PROJECT};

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
    /// TS `hooks/use-effect-clipboard.ts` buffer: copies of copied effects.
    /// Pasting assigns FRESH ids and forces `enabled`, mirroring TS paste.
    pub effect_clipboard: Vec<AppliedEffect>,
    batch_depth: usize,
    batch_before: Option<Project>,
    /// Lock 3 revision counter: bumped once per applied content mutation
    /// (dispatch / batch close / undo / redo / restore / project swap).
    /// Transport-only mirrors never bump it. The shell publishes it with
    /// `octavius://project-changed` so React mirrors know when to re-read.
    revision: u64,
    /// Lock 3 changed slices for the LAST mutation that bumped `revision`.
    /// Over-approximated from the command variant (see [`changed_slices`]);
    /// `["project"]` for the whole-project mutations (load / undo / redo /
    /// restore) and for a batch, whose member commands are not retained.
    last_changed: Vec<String>,
}

impl Store {
    pub fn new(name: &str) -> Self {
        Self {
            project: create_empty_project(name),
            history: History::new(),
            clipboard: Vec::new(),
            effect_clipboard: Vec::new(),
            batch_depth: 0,
            batch_before: None,
            revision: 0,
            last_changed: Vec::new(),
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
        if !is_undoable(&cmd) {
            let slices = changed_slices(&cmd);
            let applied = reduce(&mut self.project, cmd);
            if applied {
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
                self.revision += 1;
                self.last_changed = slices;
            } else {
                self.last_changed = vec![SLICE_PROJECT.to_string()];
            }
            return true;
        }
        let before = self.project.clone();
        let slices = changed_slices(&cmd);
        if !reduce(&mut self.project, cmd) {
            return false;
        }
        if self.batch_depth == 0 {
            self.history.push(&before);
            self.revision += 1;
            self.last_changed = slices;
        } else {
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
    fn dispatch_store_local(&mut self, cmd: &EditorCommand) -> Option<bool> {
        match cmd {
            EditorCommand::CopySelection { clipIds } => Some(self.copy_to_clipboard(clipIds)),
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
            new_ids.push(id);
        }
        if !new_ids.is_empty() {
            self.dispatch(octavius_core::commands::set_selection(new_ids));
        }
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
        if self.batch_depth == 0 {
            self.history.push(&before);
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
        self.batch_depth -= 1;
        if self.batch_depth == 0 {
            if let Some(before) = self.batch_before.take() {
                if before != self.project {
                    let mut diff_pushed = false;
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
                                let mut diff_eff: Option<(&AppliedEffect, &AppliedEffect)> = None;
                                for (be, ae) in b_clip.applied_effects.iter().zip(&a_clip.applied_effects) {
                                    if be != ae {
                                        if diff_eff.is_some() {
                                            diff_eff = None;
                                            break;
                                        }
                                        diff_eff = Some((be, ae));
                                    }
                                }
                                if let Some((be, ae)) = diff_eff {
                                    if be.id == ae.id && be.kind == ae.kind && be.enabled == ae.enabled {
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
                    if !diff_pushed {
                        self.history.push(&before);
                    }
                    self.revision += 1;
                    // A gesture spans arbitrary commands; report the whole
                    // project rather than guess the union of member slices.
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
        self.batch_depth = 0;
        if restore {
            if let Some(before) = self.batch_before.take() {
                self.project = before;
                self.revision += 1;
                self.last_changed = vec![SLICE_PROJECT.to_string()];
            }
        } else {
            self.batch_before = None;
        }
    }

    /// Opaque state snapshot for batch abort (TS `snapshot()`).
    pub fn snapshot(&self) -> Project {
        self.project.clone()
    }

    pub fn in_batch(&self) -> bool {
        self.batch_depth > 0
    }

    /// TS `engineStore.undo()` / `redo()` (called directly, never dispatched
    /// as `UNDO` / `REDO` commands — see main.slint shortcut wiring).
    /// A successful restore rewrites state, so it bumps the Lock 3 revision.
    pub fn undo(&mut self) -> bool {
        let ok = self.history.undo(&mut self.project);
        if ok {
            self.revision += 1;
            self.last_changed = vec![SLICE_PROJECT.to_string()];
        }
        ok
    }

    pub fn redo(&mut self) -> bool {
        let ok = self.history.redo(&mut self.project);
        if ok {
            self.revision += 1;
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
    pub fn replace_project(&mut self, project: Project) {
        self.project = project;
        self.history = History::new();
        self.clipboard.clear();
        self.effect_clipboard.clear();
        self.batch_depth = 0;
        self.batch_before = None;
        self.revision += 1;
        self.last_changed = vec![SLICE_PROJECT.to_string()];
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
        let mut s = Store::new("t");
        let tracks = serde_json::json!({
            "mask.m1.a": { "keyframes": [{ "time": 0.0, "value": 1.0 }] },
            "mask.m1.b": { "keyframes": [{ "time": 0.0, "value": 0.0 }] },
            "mask.m1.c": { "keyframes": [{ "time": 0.0, "value": 0.0 }] },
            "mask.m1.d": { "keyframes": [{ "time": 0.0, "value": 1.0 }] },
            "mask.m1.tx": { "keyframes": [{ "time": 0.0, "value": 12.0 }] },
            "mask.m1.ty": { "keyframes": [{ "time": 0.0, "value": 7.0 }] },
        });
        let before = s.project.keyframes_by_clip.clone();
        assert!(s.dispatch(set_keyframe_tracks("c1", tracks)));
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
}
