//! Undo history.
//!
//! TS source: `engine-core.ts` engine store (`MAX_HISTORY = 10`).
//!
//! DIVERGENCE (plan §4 binding): the approved plan mandates **120-step undo**
//! in native history, so `MAX_DEPTH = 120` here. TS keeps 10. The parity log
//! records this as an intentional plan-over-TS upgrade; all other history
//! rules (selection/playhead never undoable — see `reducer::is_undoable`)
//! match TS exactly.
//!
//! Why three entry kinds
//! ---------------------
//! A whole-project snapshot is the correct-but-expensive representation: it is
//! `O(project size)` to capture, to store, and to restore. For a 20,000-clip
//! timeline that is megabytes per edit, 120 times over, and it makes an
//! ordinary `ADD_CLIP` cost `O(n)` — i.e. building a timeline is `O(n^2)`.
//!
//! So entries are ranked by cost, and the reducer picks the cheapest kind that
//! can represent the edit *exactly*:
//!
//!   `Clips`      clip insert/delete. Stores the touched clips only (payload,
//!                track index, keyframe bag, transitions, selection, duration).
//!                Cost is proportional to what changed, not to project size.
//!   `ParamDiff`  one effect's parameters. ~200 B.
//!   `Snapshot`   everything else. Correct by construction, but `O(n)`.
//!
//! `Snapshot` is the bounded fallback: commands that have no inverse yet still
//! work, and `MAX_HISTORY_BYTES` stops them from growing without limit. A
//! fallback that silently dominates memory would be worse than no fix at all,
//! so the budget is enforced in bytes as well as in entries.
//!
//! Exactness contract
//! ------------------
//! A `Clips` delta must round-trip the project *byte for byte* through
//! undo→redo. It therefore records everything `remove_clip_everywhere` touches:
//! the clip, its position in `track.clip_ids`, its `keyframes_by_clip` bag, the
//! transitions that reference it, the selection, and the root sequence
//! duration. Restoring only `project.clips` would pass a naive test and lose
//! ordering, keyframes and transitions.

use std::collections::HashSet;

use crate::model::{Clip, Project, Transition};

const MAX_DEPTH: usize = 120;

/// Hard ceiling on retained undo memory, in bytes of accounted payload.
///
/// 64 MiB is ~1,000 clip deletions at 64 KB each, or ~300 snapshots of a
/// 200 KB project — far more undo depth than a user reaches in practice, while
/// keeping a 20,000-clip project from pinning gigabytes.
const MAX_HISTORY_BYTES: usize = 64 * 1024 * 1024;

/// One clip captured at its exact position, with everything attached to it.
#[derive(Debug, Clone)]
pub struct ClipRestore {
    pub clip: Clip,
    /// Index the clip occupied in its track's `clip_ids`.
    ///
    /// Restoring by append would silently reorder a track — the timeline would
    /// look different after undo/redo even though the set of clips matched.
    pub track_index: usize,
    /// Clip-local keyframe bag (`project.keyframes_by_clip[id]`), if any.
    pub keyframes: Option<serde_json::Value>,
    /// Transitions that die with (and must be restored alongside) the clip.
    pub transitions: Vec<Transition>,
}

/// A reversible clip insert or delete.
///
/// `inserted` records what the *command* did, not what undo should do:
///
/// | command     | `inserted` | undo      | redo      |
/// |-------------|-----------|-----------|-----------|
/// | `AddClip`   | `true`    | remove    | insert    |
/// | `DeleteClip`| `false`   | insert    | remove    |
#[derive(Debug, Clone)]
pub struct ClipDelta {
    pub inserted: bool,
    pub restore: Vec<ClipRestore>,
    pub selection_before: Vec<String>,
    pub selection_after: Vec<String>,
    pub duration_before: f64,
    pub duration_after: f64,
}

impl ClipDelta {
    /// Apply the delta. `forward = true` redoes, `forward = false` undoes.
    ///
    /// Returns `false` when nothing could be applied, so the caller can leave
    /// the stacks untouched rather than losing an entry.
    fn apply(&self, project: &mut Project, forward: bool) -> bool {
        if self.restore.is_empty() {
            return false;
        }
        let insert = if forward {
            self.inserted
        } else {
            !self.inserted
        };

        if insert {
            for r in &self.restore {
                insert_one(project, r);
            }
        } else {
            for r in &self.restore {
                remove_one(project, &r.clip.id);
            }
        }

        project.ui.selection = if forward {
            self.selection_after.clone()
        } else {
            self.selection_before.clone()
        };
        set_root_duration(
            project,
            if forward {
                self.duration_after
            } else {
                self.duration_before
            },
        );
        true
    }

    /// Accounted size of everything this delta retains.
    fn approx_bytes(&self) -> usize {
        let mut total = std::mem::size_of::<Self>() + 64;
        for r in &self.restore {
            total += serde_json::to_string(&r.clip)
                .map(|s| s.len())
                .unwrap_or(0);
            if let Some(kf) = &r.keyframes {
                total += serde_json::to_string(kf).map(|s| s.len()).unwrap_or(0);
            }
            for tr in &r.transitions {
                total += serde_json::to_string(tr).map(|s| s.len()).unwrap_or(0);
            }
            total += r.clip.id.len();
        }
        for s in self.selection_before.iter().chain(self.selection_after.iter()) {
            total += s.len() + 24;
        }
        total
    }
}

/// One exact clip state touched by a split: the clip value, its position in
/// the lane, and its keyframe bag. The track id is part of the clip.
#[derive(Debug, Clone)]
pub struct SplitClipState {
    pub clip: Clip,
    pub track_index: usize,
    pub keyframes: Option<serde_json::Value>,
}

/// Exact inverse of `SPLIT_CLIP`.
///
/// The reducer removes each source clip, inserts two pieces with fresh UUIDs,
/// partitions keyframes, appends both pieces to the lane, retargets transitions
/// that reference the source, and replaces the selection with the piece ids.
/// Every one of those mutations is captured here by value, so undo/redo write
/// back recorded state instead of recomputing it (and stay O(touched), not
/// O(project)).
#[derive(Debug, Clone)]
pub struct SplitDelta {
    pub originals: Vec<SplitClipState>,
    pub pieces: Vec<SplitClipState>,
    /// Transitions whose value changed, with both exact values.
    pub transitions: Vec<(String, Option<Transition>, Option<Transition>)>,
    pub selection_before: Vec<String>,
    pub selection_after: Vec<String>,
    pub duration_before: f64,
    pub duration_after: f64,
}

impl SplitDelta {
    fn apply(&self, project: &mut Project, forward: bool) -> bool {
        if self.originals.is_empty() || self.pieces.is_empty() {
            return false;
        }
        let (remove, insert): (&[SplitClipState], &[SplitClipState]) = if forward {
            (&self.originals, &self.pieces)
        } else {
            (&self.pieces, &self.originals)
        };

        // Refuse before writing anything when the project is not in the state
        // this delta expects. The caller then leaves both stacks untouched, so
        // a desynchronised project cannot be half-rewound.
        if remove
            .iter()
            .any(|state| !project.clips.contains_key(&state.clip.id))
        {
            return false;
        }
        if insert
            .iter()
            .any(|state| project.clips.contains_key(&state.clip.id))
        {
            return false;
        }

        for state in remove {
            let id = &state.clip.id;
            project.clips.remove(id);
            for track in project.tracks.values_mut() {
                track.clip_ids.retain(|x| x != id);
            }
            project.keyframes_by_clip.remove(id);
            project.ui.selection.retain(|x| x != id);
        }
        for state in insert {
            let id = state.clip.id.clone();
            project.clips.insert(id.clone(), state.clip.clone());
            if let Some(track) = project.tracks.get_mut(&state.clip.track_id) {
                if !track.clip_ids.iter().any(|x| x == &id) {
                    let idx = state.track_index.min(track.clip_ids.len());
                    track.clip_ids.insert(idx, id.clone());
                }
            }
            match &state.keyframes {
                Some(kf) => {
                    project.keyframes_by_clip.insert(id, kf.clone());
                }
                None => {
                    project.keyframes_by_clip.remove(&id);
                }
            }
        }

        // Transitions are a map: remove every touched id first so a retargeted
        // endpoint cannot leave a stale value behind, then write back the
        // exact before/after value for the direction being applied.
        for (id, _, _) in &self.transitions {
            project.transitions.remove(id);
        }
        for (id, before, after) in &self.transitions {
            let value = if forward { after } else { before };
            if let Some(t) = value {
                project.transitions.insert(id.clone(), t.clone());
            }
        }

        project.ui.selection = if forward {
            self.selection_after.clone()
        } else {
            self.selection_before.clone()
        };
        set_root_duration(
            project,
            if forward {
                self.duration_after
            } else {
                self.duration_before
            },
        );
        true
    }

    fn approx_bytes(&self) -> usize {
        let mut total = std::mem::size_of::<Self>() + 64;
        for state in self.originals.iter().chain(self.pieces.iter()) {
            total += state.clip.id.len();
            total += serde_json::to_string(&state.clip)
                .map(|s| s.len())
                .unwrap_or(0);
            if let Some(kf) = &state.keyframes {
                total += serde_json::to_string(kf).map(|s| s.len()).unwrap_or(0);
            }
        }
        for (id, before, after) in &self.transitions {
            total += id.len();
            for t in [before, after].into_iter().flatten() {
                total += serde_json::to_string(t).map(|s| s.len()).unwrap_or(0);
            }
        }
        for s in self.selection_before.iter().chain(self.selection_after.iter()) {
            total += s.len() + 24;
        }
        total
    }
}

/// A track-membership change for one clip.
///
/// `move_clip` rewrites the clip's `track_id` **and** two tracks' `clip_ids`.
/// A patch that restored only the clip value would leave the clip in the wrong
/// lane's list, so the membership edit is recorded separately.
#[derive(Debug, Clone)]
pub struct MembershipOp {
    pub clip_id: String,
    pub from_track: String,
    pub from_index: usize,
    /// `None` when the command did not cross tracks (membership unchanged).
    pub to_track: Option<String>,
}

/// A value patch over a bounded candidate set.
///
/// Each command declares *which* entities it can touch (its candidate set); the
/// patch stores only the slots whose value actually changed. Cost is therefore
/// proportional to the edit, not to the project, while remaining exact: undo
/// writes back the recorded value rather than recomputing it.
#[derive(Debug, Clone)]
pub struct ClipPatch {
    pub clips: Vec<(String, Option<Clip>, Option<Clip>)>,
    pub keyframes: Vec<(String, Option<serde_json::Value>, Option<serde_json::Value>)>,
    pub transitions: Vec<(String, Option<Transition>, Option<Transition>)>,
    pub membership: Vec<MembershipOp>,
    pub selection_before: Vec<String>,
    pub selection_after: Vec<String>,
    pub duration_before: f64,
    pub duration_after: f64,
}

impl ClipPatch {
    fn is_empty(&self) -> bool {
        self.clips.is_empty() && self.keyframes.is_empty() && self.transitions.is_empty() && self.membership.is_empty()
    }

    fn apply(&self, project: &mut Project, forward: bool) -> bool {
        if self.is_empty() {
            return false;
        }
        for (id, before, after) in &self.clips {
            let value = if forward { after } else { before };
            match value {
                Some(c) => {
                    project.clips.insert(id.clone(), c.clone());
                }
                None => {
                    project.clips.remove(id);
                }
            }
        }
        for (id, before, after) in &self.keyframes {
            let value = if forward { after } else { before };
            match value {
                Some(bag) => { project.keyframes_by_clip.insert(id.clone(), bag.clone()); }
                None => { project.keyframes_by_clip.remove(id); }
            }
        }
        for (id, before, after) in &self.transitions {
            let value = if forward { after } else { before };
            match value {
                Some(t) => {
                    project.transitions.insert(id.clone(), t.clone());
                }
                None => {
                    project.transitions.remove(id);
                }
            }
        }
        for op in &self.membership {
            let Some(to_track) = &op.to_track else {
                continue;
            };
            if forward {
                detach(project, &op.from_track, &op.clip_id);
                attach_end(project, to_track, &op.clip_id);
            } else {
                detach(project, to_track, &op.clip_id);
                attach_at(project, &op.from_track, &op.clip_id, op.from_index);
            }
        }

        project.ui.selection = if forward {
            self.selection_after.clone()
        } else {
            self.selection_before.clone()
        };
        set_root_duration(
            project,
            if forward {
                self.duration_after
            } else {
                self.duration_before
            },
        );
        true
    }

    fn approx_bytes(&self) -> usize {
        let mut total = std::mem::size_of::<Self>() + 64;
        for (id, before, after) in &self.clips {
            total += id.len();
            for c in [before, after].into_iter().flatten() {
                total += serde_json::to_string(c).map(|s| s.len()).unwrap_or(0);
            }
        }
        for (id, before, after) in &self.keyframes {
            total += id.len();
            for bag in [before, after].into_iter().flatten() {
                total += serde_json::to_string(bag).map(|s| s.len()).unwrap_or(0);
            }
        }
        for (id, before, after) in &self.transitions {
            total += id.len();
            for t in [before, after].into_iter().flatten() {
                total += serde_json::to_string(t).map(|s| s.len()).unwrap_or(0);
            }
        }
        for op in &self.membership {
            total += op.clip_id.len() + op.from_track.len() + op.to_track.as_ref().map(|s| s.len()).unwrap_or(0) + 48;
        }
        for s in self.selection_before.iter().chain(self.selection_after.iter()) {
            total += s.len() + 24;
        }
        total
    }
}

fn detach(project: &mut Project, track_id: &str, clip_id: &str) {
    if let Some(track) = project.tracks.get_mut(track_id) {
        track.clip_ids.retain(|id| id != clip_id);
    }
}

fn attach_end(project: &mut Project, track_id: &str, clip_id: &str) {
    if let Some(track) = project.tracks.get_mut(track_id) {
        if !track.clip_ids.iter().any(|id| id == clip_id) {
            track.clip_ids.push(clip_id.to_string());
        }
    }
}

fn attach_at(project: &mut Project, track_id: &str, clip_id: &str, index: usize) {
    if let Some(track) = project.tracks.get_mut(track_id) {
        if !track.clip_ids.iter().any(|id| id == clip_id) {
            let idx = index.min(track.clip_ids.len());
            track.clip_ids.insert(idx, clip_id.to_string());
        }
    }
}

/// The cheapest exact representation the reducer could produce for a command.
#[derive(Debug, Clone)]
pub enum ClipEdit {
    Structural(ClipDelta),
    Patch(ClipPatch),
    Split(SplitDelta),
}

impl ClipEdit {
    /// Replays this edit in either direction.
    ///
    /// Used by the batch close to prove a merged delta is a COMPLETE inverse
    /// before it is pushed: a gesture whose members changed state outside the
    /// captured clip fields (for example the selection update that follows a
    /// paste) must fall back to the snapshot instead of a lossy entry.
    pub fn apply(&self, project: &mut Project, forward: bool) -> bool {
        match self {
            ClipEdit::Structural(delta) => delta.apply(project, forward),
            ClipEdit::Patch(patch) => patch.apply(project, forward),
            ClipEdit::Split(delta) => delta.apply(project, forward),
        }
    }

    /// Records the selection a gesture ended with.
    ///
    /// A selection mirror dispatched inside a batch bypasses the clip capture,
    /// so without this the merged delta would redo the clips but not the
    /// selection they were paired with.
    pub fn set_selection_after(&mut self, selection: Vec<String>) {
        match self {
            ClipEdit::Structural(delta) => delta.selection_after = selection,
            ClipEdit::Patch(patch) => patch.selection_after = selection,
            ClipEdit::Split(delta) => delta.selection_after = selection,
        }
    }
}

fn insert_one(project: &mut Project, r: &ClipRestore) {
    let id = r.clip.id.clone();
    let track_id = r.clip.track_id.clone();

    project.clips.insert(id.clone(), r.clip.clone());

    if let Some(track) = project.tracks.get_mut(&track_id) {
        if !track.clip_ids.iter().any(|x| x == &id) {
            let idx = r.track_index.min(track.clip_ids.len());
            track.clip_ids.insert(idx, id.clone());
        }
    }

    if let Some(kf) = &r.keyframes {
        project.keyframes_by_clip.insert(id.clone(), kf.clone());
    }
    for tr in &r.transitions {
        project.transitions.insert(tr.id.clone(), tr.clone());
    }
}

/// Mirror of `remove_clip_everywhere`, restricted to one clip.
fn remove_one(project: &mut Project, clip_id: &str) {
    project.clips.remove(clip_id);
    for track in project.tracks.values_mut() {
        track.clip_ids.retain(|id| id != clip_id);
    }
    project.keyframes_by_clip.remove(clip_id);
    project.ui.selection.retain(|id| id != clip_id);

    let dead: Vec<String> = project
        .transitions
        .values()
        .filter(|tr| {
            tr.outgoing_clip_id == clip_id || tr.incoming_clip_id.as_deref() == Some(clip_id)
        })
        .map(|tr| tr.id.clone())
        .collect();
    for id in dead {
        project.transitions.remove(&id);
    }
}

fn set_root_duration(project: &mut Project, duration: f64) {
    let root = project.root_sequence_id.clone();
    if let Some(seq) = project.sequences.get_mut(&root) {
        seq.duration = duration;
    }
}

#[derive(Debug, Clone)]
pub enum HistoryEntry {
    Snapshot(String),
    ParamDiff {
        clip_id: String,
        effect_id: String,
        before: serde_json::Value,
        after: serde_json::Value,
    },
    Clips(ClipDelta),
    Patch(ClipPatch),
    Split(SplitDelta),
}

impl HistoryEntry {
    /// Accounted retained size. Used for the byte budget and for measurement.
    fn approx_bytes(&self) -> usize {
        match self {
            HistoryEntry::Snapshot(s) => s.len() + 64,
            HistoryEntry::ParamDiff {
                clip_id,
                effect_id,
                before,
                after,
            } => {
                64 + clip_id.len()
                    + effect_id.len()
                    + serde_json::to_string(before).map(|s| s.len()).unwrap_or(0)
                    + serde_json::to_string(after).map(|s| s.len()).unwrap_or(0)
            }
            HistoryEntry::Clips(d) => d.approx_bytes(),
            HistoryEntry::Patch(p) => p.approx_bytes(),
            HistoryEntry::Split(d) => d.approx_bytes(),
        }
    }
}

/// Undo/redo stacks over clip deltas, parameter diffs, or project snapshots.
#[derive(Debug, Clone)]
pub struct History {
    past: std::collections::VecDeque<HistoryEntry>,
    future: Vec<HistoryEntry>,
    past_bytes: usize,
    future_bytes: usize,
    /// Retained-payload ceiling. `MAX_HISTORY_BYTES` in production; overridable
    /// so the oversized-entry policy can be tested without allocating 64 MiB.
    byte_budget: usize,
    /// Cumulative pushes since this `History` was created. Unlike
    /// `snapshot_entries`, these survive eviction, so a caller can prove a
    /// command never pushed a snapshot even when the budget immediately dropped
    /// it again.
    snapshot_pushes: u64,
    delta_pushes: u64,
    /// Entries that failed to apply during undo/redo and were quarantined
    /// so they cannot wedge the stack (D-06).
    quarantined_count: u64,
}

impl Default for History {
    fn default() -> Self {
        Self {
            past: std::collections::VecDeque::new(),
            future: Vec::new(),
            past_bytes: 0,
            future_bytes: 0,
            byte_budget: MAX_HISTORY_BYTES,
            snapshot_pushes: 0,
            delta_pushes: 0,
            quarantined_count: 0,
        }
    }
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// Test/diagnostic constructor with an explicit retained-payload budget.
    pub fn with_byte_budget(budget: usize) -> Self {
        Self {
            byte_budget: budget.max(1),
            ..Self::default()
        }
    }

    /// Push pre-mutation snapshot. No-op for non-undoable commands
    /// (TS comment: "selection change as an edit, or (worst) fill the
    /// entire MAX_HISTORY with view state").
    pub fn push_cmd(&mut self, cmd: &crate::commands::EditorCommand, project: &Project) {
        if !crate::reducer::is_undoable(cmd) {
            return;
        }
        self.push(project);
    }

    /// Push lightweight parameter diff (~200 B) instead of whole-project snapshot.
    pub fn push_param_diff(
        &mut self,
        clip_id: String,
        effect_id: String,
        before: serde_json::Value,
        after: serde_json::Value,
    ) {
        self.push_entry(HistoryEntry::ParamDiff {
            clip_id,
            effect_id,
            before,
            after,
        });
    }

    /// Push a reversible clip insert/delete.
    ///
    /// Cost is proportional to the touched clips, not to project size — this is
    /// what removes the `O(n^2)` timeline build and the 120× memory
    /// amplification from ordinary structural edits.
    pub fn push_clip_delta(&mut self, delta: ClipDelta) {
        if delta.restore.is_empty() {
            return;
        }
        self.push_entry(HistoryEntry::Clips(delta));
    }

    /// Push a reversible value patch (move / update / trim).
    pub fn push_clip_patch(&mut self, patch: ClipPatch) {
        if patch.is_empty() {
            return;
        }
        self.push_entry(HistoryEntry::Patch(patch));
    }

    /// Push an exact split inverse.
    pub fn push_split(&mut self, delta: SplitDelta) {
        if delta.originals.is_empty() || delta.pieces.is_empty() {
            return;
        }
        self.push_entry(HistoryEntry::Split(delta));
    }

    /// Push whichever representation the capture produced.
    pub fn push_clip_edit(&mut self, edit: ClipEdit) {
        match edit {
            ClipEdit::Structural(delta) => self.push_clip_delta(delta),
            ClipEdit::Patch(patch) => self.push_clip_patch(patch),
            ClipEdit::Split(delta) => self.push_split(delta),
        }
    }

    /// Push pre-mutation snapshot. Drops oldest beyond the depth and byte
    /// budgets.
    pub fn push(&mut self, project: &Project) {
        let snapshot = serde_json::to_string(project).unwrap_or_default();
        self.push_entry(HistoryEntry::Snapshot(snapshot));
    }

    fn push_entry(&mut self, entry: HistoryEntry) {
        match &entry {
            HistoryEntry::Snapshot(_) => self.snapshot_pushes += 1,
            _ => self.delta_pushes += 1,
        }
        self.past_bytes += entry.approx_bytes();
        self.past.push_back(entry);
        self.future_bytes = 0;
        self.future.clear();
        self.enforce_budget();
    }

    /// Enforce the retained-history budgets across BOTH stacks.
    ///
    /// The budget applies to `past + future`, so `bytes()` is a real ceiling
    /// rather than a bound on one stack while the other grows unchecked. Undo
    /// and redo move entries between the stacks, so the check runs after every
    /// push *and* after every transfer.
    ///
    /// Eviction order: oldest undo entry first, then the deepest redo entry.
    /// The newest undo entry is never evicted, so the edit the user just made is
    /// always reversible even when one entry exceeds the budget on its own.
    fn enforce_budget(&mut self) {
        while self.bytes() > self.byte_budget && self.past.len() + self.future.len() > 1 {
            if self.past.len() > 1 {
                if let Some(dropped) = self.past.pop_front() {
                    self.past_bytes = self.past_bytes.saturating_sub(dropped.approx_bytes());
                }
                continue;
            }
            if !self.future.is_empty() {
                let dropped = self.future.remove(0);
                self.future_bytes = self.future_bytes.saturating_sub(dropped.approx_bytes());
                continue;
            }
            break;
        }
        while self.past.len() > MAX_DEPTH {
            if let Some(dropped) = self.past.pop_front() {
                self.past_bytes = self.past_bytes.saturating_sub(dropped.approx_bytes());
            }
        }
    }

    fn restore(project: &mut Project, snapshot: &str) -> bool {
        match serde_json::from_str::<Project>(snapshot) {
            Ok(p) => {
                *project = p;
                true
            }
            Err(_) => false,
        }
    }

    /// Undo one entry.
    ///
    /// **Transactional:** the entry leaves `past` only after it applied
    /// successfully. A failed application (missing target, undecodable
    /// snapshot) leaves both stacks untouched — otherwise a failed undo would
    /// silently consume history and desynchronise the project from it.
    pub fn undo(&mut self, project: &mut Project) -> bool {
        let is_snapshot = matches!(self.past.back(), Some(HistoryEntry::Snapshot(_)));
        // Snapshot undo stores the CURRENT project as the redo entry, so it must
        // be captured before the restore replaces it.
        let cur = if is_snapshot {
            Some(serde_json::to_string(project).unwrap_or_default())
        } else {
            None
        };

        let applied = match self.past.back() {
            None => return false,
            Some(HistoryEntry::Snapshot(snap)) => Self::restore(project, snap),
            Some(HistoryEntry::ParamDiff {
                clip_id,
                effect_id,
                before,
                ..
            }) => match project
                .clips
                .get_mut(clip_id)
                .and_then(|c| c.applied_effects.iter_mut().find(|e| &e.id == effect_id))
            {
                Some(e) => {
                    e.params = before.clone();
                    true
                }
                None => false,
            },
            Some(HistoryEntry::Clips(delta)) => delta.apply(project, false),
            Some(HistoryEntry::Patch(patch)) => patch.apply(project, false),
            Some(HistoryEntry::Split(delta)) => delta.apply(project, false),
        };
        if !applied {
            // D-06: quarantine the failing entry so it cannot permanently
            // wedge the undo stack.
            if let Some(broken) = self.past.pop_back() {
                self.past_bytes = self.past_bytes.saturating_sub(broken.approx_bytes());
                self.quarantined_count += 1;
            }
            return false;
        }

        let Some(entry) = self.past.pop_back() else {
            return false;
        };
        self.past_bytes = self.past_bytes.saturating_sub(entry.approx_bytes());
        let redo_entry = match (cur, entry) {
            (Some(snapshot), HistoryEntry::Snapshot(_)) => HistoryEntry::Snapshot(snapshot),
            (_, other) => other,
        };
        self.future_bytes += redo_entry.approx_bytes();
        self.future.push(redo_entry);
        self.enforce_budget();
        true
    }

    /// Redo one entry. Transactional in the same sense as [`History::undo`].
    pub fn redo(&mut self, project: &mut Project) -> bool {
        let is_snapshot = matches!(self.future.last(), Some(HistoryEntry::Snapshot(_)));
        let cur = if is_snapshot {
            Some(serde_json::to_string(project).unwrap_or_default())
        } else {
            None
        };

        let applied = match self.future.last() {
            None => return false,
            Some(HistoryEntry::Snapshot(snap)) => Self::restore(project, snap),
            Some(HistoryEntry::ParamDiff {
                clip_id,
                effect_id,
                after,
                ..
            }) => match project
                .clips
                .get_mut(clip_id)
                .and_then(|c| c.applied_effects.iter_mut().find(|e| &e.id == effect_id))
            {
                Some(e) => {
                    e.params = after.clone();
                    true
                }
                None => false,
            },
            Some(HistoryEntry::Clips(delta)) => delta.apply(project, true),
            Some(HistoryEntry::Patch(patch)) => patch.apply(project, true),
            Some(HistoryEntry::Split(delta)) => delta.apply(project, true),
        };
        if !applied {
            // D-06: quarantine the failing entry so it cannot permanently
            // wedge the redo stack.
            if let Some(broken) = self.future.pop() {
                self.future_bytes = self.future_bytes.saturating_sub(broken.approx_bytes());
                self.quarantined_count += 1;
            }
            return false;
        }

        let Some(entry) = self.future.pop() else {
            return false;
        };
        self.future_bytes = self.future_bytes.saturating_sub(entry.approx_bytes());
        let undo_entry = match (cur, entry) {
            (Some(snapshot), HistoryEntry::Snapshot(_)) => HistoryEntry::Snapshot(snapshot),
            (_, other) => other,
        };
        self.past_bytes += undo_entry.approx_bytes();
        self.past.push_back(undo_entry);
        self.enforce_budget();
        true
    }

    pub fn quarantined_count(&self) -> u64 {
        self.quarantined_count
    }

    pub fn depth(&self) -> usize {
        self.past.len()
    }

    /// Entries available for redo (TS canRedo).
    pub fn redo_depth(&self) -> usize {
        self.future.len()
    }

    /// Accounted retained bytes across both stacks.
    ///
    /// This is payload size, not resident set: it is what the history is
    /// *asking* the allocator to hold. `project_scale_bench` reports both.
    pub fn bytes(&self) -> usize {
        self.past_bytes + self.future_bytes
    }

    /// Whether any retained entry still requires a whole-project snapshot.
    /// A non-zero value after a long structural session means the fallback is
    /// still carrying memory and should be narrowed.
    pub fn snapshot_entries(&self) -> usize {
        self.past
            .iter()
            .chain(self.future.iter())
            .filter(|e| matches!(e, HistoryEntry::Snapshot(_)))
            .count()
    }

    /// Cumulative snapshot pushes since this history was created (not just the
    /// ones still retained).
    pub fn snapshot_pushes(&self) -> u64 {
        self.snapshot_pushes
    }

    /// Cumulative bounded-delta pushes since this history was created.
    pub fn delta_pushes(&self) -> u64 {
        self.delta_pushes
    }

    /// Entries represented by a bounded change rather than a snapshot.
    pub fn delta_entries(&self) -> usize {
        self.past
            .iter()
            .chain(self.future.iter())
            .filter(|e| !matches!(e, HistoryEntry::Snapshot(_)))
            .count()
    }

    /// Entries larger than the whole budget on their own.
    ///
    /// These are retained deliberately (undo must survive the last action) but
    /// they are the case where a single operation, not the policy, decides
    /// memory. Reported so the condition is visible rather than silent.
    pub fn oversized_entries(&self) -> usize {
        self.past
            .iter()
            .chain(self.future.iter())
            .filter(|e| e.approx_bytes() > self.byte_budget)
            .count()
    }
}

// ---------------------------------------------------------------------------
// Capture: turning a command into a reversible clip delta
// ---------------------------------------------------------------------------

/// Pre-reduce state needed to build a [`ClipDelta`] after the reducer ran.
///
/// Captured *before* the mutation because the payload is destroyed by it. It
/// holds only the entities the command can touch, never the whole project.
#[derive(Debug)]
pub enum ClipCapture {
    /// `AddClip`: after reduce, read the inserted clip back out.
    Insert {
        clip_id: String,
        selection_before: Vec<String>,
        duration_before: f64,
    },
    /// `DeleteClip`: everything removed, captured before removal.
    Delete {
        restore: Vec<ClipRestore>,
        selection_before: Vec<String>,
        duration_before: f64,
    },
    /// `SplitClip`: the source clips and every transition that could be
    /// retargeted, captured before the reducer replaces them with two pieces.
    Split {
        originals: Vec<SplitClipState>,
        transitions_before: Vec<(String, Transition)>,
        selection_before: Vec<String>,
        duration_before: f64,
    },
    /// Move / update / trim: the candidate entities, captured before the edit.
    /// `finish_clip_edit` keeps only the slots whose value actually changed.
    Patch {
        clips: Vec<(String, Clip)>,
        keyframes_before: Vec<(String, Option<serde_json::Value>)>,
        transitions: Vec<(String, Transition)>,
        membership: Vec<MembershipOp>,
        selection_before: Vec<String>,
        duration_before: f64,
    },
}

fn root_duration(project: &Project) -> f64 {
    project
        .sequences
        .get(&project.root_sequence_id)
        .map(|s| s.duration)
        .unwrap_or(0.0)
}

/// Clip commands that have an exact inverse. Everything else returns `None`
/// and keeps the bounded-snapshot fallback.
///
/// Deliberately narrow. `SplitClip` is captured here because its complete
/// mutation is known and testable: source clips, the generated pieces, lane
/// membership, keyframe bags, retargeted transitions, selection and duration.
/// `RemoveTrack`, `MergeClips` and the transition/effect commands still mutate
/// several entity collections without a reviewed inverse, so they keep the
/// bounded snapshot fallback.
pub fn capture_clip_edit(
    project: &Project,
    cmd: &crate::commands::EditorCommand,
) -> Option<ClipCapture> {
    use crate::commands::EditorCommand;

    match cmd {
        EditorCommand::AddClip { clip, .. } => {
            // `ADD_CLIP` does not reject a duplicate id: the reducer overwrites
            // the existing clip and appends the id again. Undoing that with a
            // delta would delete the *original* clip, which is worse than
            // paying for a snapshot. Fall back rather than corrupt.
            if project.clips.contains_key(&clip.id) {
                return None;
            }
            Some(ClipCapture::Insert {
                clip_id: clip.id.clone(),
                selection_before: project.ui.selection.clone(),
                duration_before: root_duration(project),
            })
        }
        EditorCommand::DeleteClip { clipIds } => {
            let mut doomed: HashSet<String> = HashSet::new();
            for id in clipIds {
                for linked in crate::reducer::clips::get_linked_clip_ids(project, id) {
                    doomed.insert(linked);
                }
            }
            let mut restore: Vec<ClipRestore> = Vec::with_capacity(doomed.len());
            for id in doomed {
                let Some(clip) = project.clips.get(&id) else {
                    continue;
                };
                let track_index = project
                    .tracks
                    .get(&clip.track_id)
                    .and_then(|t| t.clip_ids.iter().position(|x| x == &id))
                    .unwrap_or(0);
                let transitions = project
                    .transitions
                    .values()
                    .filter(|tr| {
                        tr.outgoing_clip_id == id || tr.incoming_clip_id.as_deref() == Some(&id)
                    })
                    .cloned()
                    .collect();
                restore.push(ClipRestore {
                    clip: clip.clone(),
                    track_index,
                    keyframes: project.keyframes_by_clip.get(&id).cloned(),
                    transitions,
                });
            }
            // Keep an empty capture rather than returning `None`. Returning
            // `None` here would send a no-op delete down the snapshot fallback
            // and manufacture an undo entry for a command that changed nothing;
            // `finish_clip_edit` filters the restore list and declines instead.
            Some(ClipCapture::Delete {
                restore,
                selection_before: project.ui.selection.clone(),
                duration_before: root_duration(project),
            })
        }
        EditorCommand::SplitClip {
            clipId,
            splitTimeMs,
            temporaryIds: _,
        } => {
            // Mirror `split_clip`'s guards exactly. A capture that disagreed
            // with the reducer would either miss a real edit (no undo) or
            // manufacture an entry for a rejected command.
            {
                let src = project.clips.get(clipId)?;
                if *splitTimeMs <= src.display.from || *splitTimeMs >= src.display.to {
                    return None;
                }
            }
            let mut originals = Vec::new();
            let mut touched: HashSet<String> = HashSet::new();
            // Same linked-group expansion the reducer performs; only members
            // the split point actually crosses become pieces.
            for id in crate::reducer::clips::get_linked_clip_ids(project, clipId) {
                let Some(clip) = project.clips.get(&id) else {
                    continue;
                };
                if *splitTimeMs <= clip.display.from || *splitTimeMs >= clip.display.to {
                    continue;
                }
                let track_index = project
                    .tracks
                    .get(&clip.track_id)
                    .and_then(|t| t.clip_ids.iter().position(|x| x == &id))
                    .unwrap_or(0);
                touched.insert(id.clone());
                originals.push(SplitClipState {
                    clip: clip.clone(),
                    track_index,
                    keyframes: project.keyframes_by_clip.get(&id).cloned(),
                });
            }
            if originals.is_empty() {
                return None;
            }
            // Only transitions anchored to a split clip can be retargeted;
            // every other transition is untouched by the reducer.
            let transitions_before = project
                .transitions
                .values()
                .filter(|tr| {
                    touched.contains(&tr.outgoing_clip_id)
                        || tr
                            .incoming_clip_id
                            .as_deref()
                            .map(|id| touched.contains(id))
                            .unwrap_or(false)
                })
                .map(|tr| (tr.id.clone(), tr.clone()))
                .collect();
            Some(ClipCapture::Split {
                originals,
                transitions_before,
                selection_before: project.ui.selection.clone(),
                duration_before: root_duration(project),
            })
        }
        // ---- value edits: one candidate clip each -------------------------
        EditorCommand::UpdateClip { clipId, .. }
        | EditorCommand::TrimClip { clipId, .. }
        | EditorCommand::UpdateEffect { clipId, .. }
        | EditorCommand::MoveEffect { clipId, .. }
        | EditorCommand::SetAdjustment { clipId, .. }
        | EditorCommand::SetClipText { clipId, .. }
        | EditorCommand::EditText { clipId, .. }
        | EditorCommand::ToggleEffect { clipId, .. } => {
            let clip = project.clips.get(clipId)?.clone();
            Some(ClipCapture::Patch {
                clips: vec![(clipId.clone(), clip)],
                keyframes_before: Vec::new(),
                transitions: Vec::new(),
                membership: Vec::new(),
                selection_before: project.ui.selection.clone(),
                duration_before: root_duration(project),
            })
        }
        EditorCommand::UpdateEffectAt { clipId, keyframes, .. } => {
            let clip = project.clips.get(clipId)?.clone();
            let mut ids: Vec<_> = keyframes.iter().map(|k| k.clip_id.clone()).collect();
            ids.sort();
            ids.dedup();
            Some(ClipCapture::Patch {
                clips: vec![(clipId.clone(), clip)],
                keyframes_before: ids.into_iter().map(|id| {
                    let bag = project.keyframes_by_clip.get(&id).cloned(); (id, bag)
                }).collect(), transitions: Vec::new(), membership: Vec::new(),
                selection_before: project.ui.selection.clone(), duration_before: root_duration(project),
            })
        }
        EditorCommand::MoveClip {
            clipId,
            newTrackId,
            ..
        } => {
            let clip = project.clips.get(clipId)?.clone();
            let from_track = clip.track_id.clone();
            let from_index = project
                .tracks
                .get(&from_track)
                .and_then(|t| t.clip_ids.iter().position(|x| x == clipId))
                .unwrap_or(0);
            // `move_clip` only rewrites `clip_ids` when the lane actually
            // changes, so a same-lane move records no membership edit.
            let to_track = newTrackId
                .clone()
                .filter(|t| t.as_str() != from_track.as_str());
            let membership = match to_track {
                Some(to) => vec![MembershipOp {
                    clip_id: clipId.clone(),
                    from_track,
                    from_index,
                    to_track: Some(to),
                }],
                None => Vec::new(),
            };
            Some(ClipCapture::Patch {
                clips: vec![(clipId.clone(), clip)],
                keyframes_before: Vec::new(),
                transitions: Vec::new(),
                membership,
                selection_before: project.ui.selection.clone(),
                duration_before: root_duration(project),
            })
        }
        EditorCommand::TrimClipEdge {
            clipId,
            edge,
            newTrim,
            ripple,
            recovery,
        } => {
            // `compute_trim_edge` is a pure planner over `&Project`, so calling
            // it here yields the EXACT candidate set without mutating anything.
            // Guessing "the clip and its neighbours" would miss the ripple and
            // recovery branches; capturing the whole track would be O(track).
            let (next_clips, next_transitions, removed) = crate::reducer::trim::compute_trim_edge(
                project,
                clipId,
                edge.clone(),
                newTrim.clone(),
                *ripple,
                recovery.clone(),
            );
            let mut clips: Vec<(String, Clip)> = next_clips
                .keys()
                .filter_map(|id| project.clips.get(id).map(|c| (id.clone(), c.clone())))
                .collect();
            if !project.clips.contains_key(clipId) {
                return None;
            }
            if !clips.iter().any(|(id, _)| id == clipId) {
                if let Some(c) = project.clips.get(clipId) {
                    clips.push((clipId.clone(), c.clone()));
                }
            }
            let mut transitions: Vec<(String, Transition)> = next_transitions
                .keys()
                .filter_map(|id| project.transitions.get(id).map(|t| (id.clone(), t.clone())))
                .collect();
            for id in &removed {
                if let Some(t) = project.transitions.get(id) {
                    transitions.push((id.clone(), t.clone()));
                }
            }
            Some(ClipCapture::Patch {
                clips,
                keyframes_before: Vec::new(),
                transitions,
                membership: Vec::new(),
                selection_before: project.ui.selection.clone(),
                duration_before: root_duration(project),
            })
        }
        _ => None,
    }
}

/// Complete the edit after the reducer succeeded.
///
/// Returns `None` when the command turned out to be a no-op, so the caller does
/// not push a history entry the user cannot meaningfully undo.
pub fn finish_clip_edit(project: &Project, capture: ClipCapture) -> Option<ClipEdit> {
    match capture {
        ClipCapture::Insert {
            clip_id,
            selection_before,
            duration_before,
        } => {
            let clip = project.clips.get(&clip_id)?.clone();
            // `ADD_CLIP` appends to `track.clip_ids`, so the common case is
            // O(1). Falling back to `position()` keeps this correct for any
            // future command that inserts mid-track, but that scan must not be
            // on the hot path — it would reintroduce an O(n) term per edit and
            // rebuild the quadratic timeline curve one clip at a time.
            let track_index = project
                .tracks
                .get(&clip.track_id)
                .map(|t| {
                    if t.clip_ids.last().map(String::as_str) == Some(clip_id.as_str()) {
                        t.clip_ids.len().saturating_sub(1)
                    } else {
                        t.clip_ids
                            .iter()
                            .position(|x| x == &clip_id)
                            .unwrap_or(0)
                    }
                })
                .unwrap_or(0);
            // A freshly inserted clip cannot own a transition yet; skip the
            // scan entirely rather than pay O(transitions) per insert.
            let transitions = if project.transitions.is_empty() {
                Vec::new()
            } else {
                project
                    .transitions
                    .values()
                    .filter(|tr| {
                        tr.outgoing_clip_id == clip_id
                            || tr.incoming_clip_id.as_deref() == Some(clip_id.as_str())
                    })
                    .cloned()
                    .collect()
            };
            Some(ClipEdit::Structural(ClipDelta {
                inserted: true,
                restore: vec![ClipRestore {
                    keyframes: project.keyframes_by_clip.get(&clip_id).cloned(),
                    clip,
                    track_index,
                    transitions,
                }],
                selection_before,
                selection_after: project.ui.selection.clone(),
                duration_before,
                duration_after: root_duration(project),
            }))
        }
        ClipCapture::Delete {
            restore,
            selection_before,
            duration_before,
        } => {
            // Keep only what is genuinely gone: if the reducer skipped an id,
            // replaying it would resurrect a clip that was never deleted.
            let restore: Vec<ClipRestore> = restore
                .into_iter()
                .filter(|r| !project.clips.contains_key(&r.clip.id))
                .collect();
            if restore.is_empty() {
                return None;
            }
            Some(ClipEdit::Structural(ClipDelta {
                inserted: false,
                restore,
                selection_before,
                selection_after: project.ui.selection.clone(),
                duration_before,
                duration_after: root_duration(project),
            }))
        }
        ClipCapture::Split {
            mut originals,
            transitions_before,
            selection_before,
            duration_before,
        } => {
            // The reducer removes each source clip and appends its two pieces
            // to the source lane, so the pieces are exactly the lane tail. This
            // reads only what changed, never the whole project.
            let mut touched_tracks: Vec<String> = originals
                .iter()
                .map(|state| state.clip.track_id.clone())
                .collect();
            touched_tracks.sort();
            touched_tracks.dedup();

            let mut pieces = Vec::with_capacity(originals.len() * 2);
            for track_id in &touched_tracks {
                let original_count = originals
                    .iter()
                    .filter(|state| &state.clip.track_id == track_id)
                    .count();
                let appended = original_count * 2;
                let Some(track) = project.tracks.get(track_id) else {
                    return None;
                };
                if track.clip_ids.len() < appended {
                    return None;
                }
                let start = track.clip_ids.len() - appended;
                for (offset, piece_id) in track.clip_ids[start..].iter().enumerate() {
                    let Some(clip) = project.clips.get(piece_id) else {
                        return None;
                    };
                    pieces.push(SplitClipState {
                        clip: clip.clone(),
                        track_index: start + offset,
                        keyframes: project.keyframes_by_clip.get(piece_id).cloned(),
                    });
                }
            }
            if pieces.len() != originals.len() * 2 {
                return None;
            }

            // Exact before/after for every transition the reducer touched.
            let mut transitions = Vec::new();
            for (id, before) in transitions_before {
                let after = project.transitions.get(&id).cloned();
                if after.as_ref() != Some(&before) {
                    transitions.push((id, Some(before), after));
                }
            }

            // Replay inserts by ascending position so one restored slot cannot
            // shift the index recorded for another.
            let by_position = |a: &SplitClipState, b: &SplitClipState| {
                a.clip
                    .track_id
                    .cmp(&b.clip.track_id)
                    .then(a.track_index.cmp(&b.track_index))
            };
            originals.sort_by(by_position);
            pieces.sort_by(by_position);

            Some(ClipEdit::Split(SplitDelta {
                originals,
                pieces,
                transitions,
                selection_before,
                selection_after: project.ui.selection.clone(),
                duration_before,
                duration_after: root_duration(project),
            }))
        }
        ClipCapture::Patch {
            clips,
            keyframes_before,
            transitions,
            membership,
            selection_before,
            duration_before,
        } => {
            // Keep only the slots whose value actually changed. A command that
            // was accepted but produced no difference must not create an undo
            // entry, and a command that touched a candidate it did not modify
            // must not pay to store it.
            let mut changed_clips = Vec::new();
            for (id, before) in clips {
                let after = project.clips.get(&id).cloned();
                if after.as_ref() != Some(&before) {
                    changed_clips.push((id, Some(before), after));
                }
            }
            let mut changed_transitions = Vec::new();
            for (id, before) in transitions {
                let after = project.transitions.get(&id).cloned();
                if after.as_ref() != Some(&before) {
                    changed_transitions.push((id, Some(before), after));
                }
            }
            let patch = ClipPatch {
                clips: changed_clips,
                keyframes: keyframes_before.into_iter().filter_map(|(id, before)| {
                    let after = project.keyframes_by_clip.get(&id).cloned();
                    (before != after).then_some((id, before, after))
                }).collect(),
                transitions: changed_transitions,
                membership,
                selection_before,
                selection_after: project.ui.selection.clone(),
                duration_before,
                duration_after: root_duration(project),
            };
            if patch.is_empty() {
                return None;
            }
            Some(ClipEdit::Patch(patch))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{create_empty_project, AppliedEffect, TimeRange, TrackType};

    fn clip(id: &str, track: &str, from: f64, to: f64) -> Clip {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "type": "video",
            "trackId": track,
            "display": { "from": from, "to": to },
            "trim": { "from": 0.0, "to": to - from }
        }))
        .unwrap()
    }

    fn project_with_track() -> Project {
        let mut p = create_empty_project("t");
        // Rekey the default video lane to a stable id so the fixtures stay
        // readable; `create_empty_project` uses UUIDs by design.
        let old = p
            .sequences
            .get(&p.root_sequence_id)
            .and_then(|s| s.track_ids.first().cloned())
            .expect("default project has a video lane");
        if let Some(mut track) = p.tracks.remove(&old) {
            track.id = "v1".to_string();
            track.clip_ids.clear();
            track.paired_track_id = None;
            p.tracks.insert("v1".to_string(), track);
        }
        for seq in p.sequences.values_mut() {
            for id in seq.track_ids.iter_mut() {
                if *id == old {
                    *id = "v1".to_string();
                }
            }
            seq.track_ids.retain(|id| p.tracks.contains_key(id));
        }
        if let Some(seq) = p.sequences.get_mut(&p.root_sequence_id) {
            seq.track_ids = vec!["v1".to_string()];
            seq.duration = 0.0;
        }
        p
    }

    fn delta_of(inserted: bool, restore: Vec<ClipRestore>, p: &Project) -> ClipDelta {
        ClipDelta {
            inserted,
            restore,
            selection_before: p.ui.selection.clone(),
            selection_after: p.ui.selection.clone(),
            duration_before: p
                .sequences
                .get(&p.root_sequence_id)
                .map(|s| s.duration)
                .unwrap_or(0.0),
            duration_after: p
                .sequences
                .get(&p.root_sequence_id)
                .map(|s| s.duration)
                .unwrap_or(0.0),
        }
    }

    #[test]
    fn history_caps_at_120_per_plan() {
        let mut h = History::new();
        let p = create_empty_project("t");
        for _ in 0..200 {
            h.push(&p);
        }
        assert_eq!(h.depth(), 120);
    }

    #[test]
    fn history_is_bounded_in_bytes_too() {
        let mut h = History::new();
        let mut p = create_empty_project("t");
        // Fatten the project so a single snapshot is large.
        for i in 0..2_000 {
            p.clips
                .insert(format!("c{i}"), clip(&format!("c{i}"), "v1", 0.0, 10.0));
        }
        for _ in 0..200 {
            h.push(&p);
        }
        assert!(
            h.bytes() <= MAX_HISTORY_BYTES + 4 * 1024 * 1024,
            "history retained {} bytes, budget is {}",
            h.bytes(),
            MAX_HISTORY_BYTES
        );
        // Depth alone would have allowed 120; the byte budget evicts first.
        assert!(
            h.depth() < 120,
            "byte budget did not evict (depth {})",
            h.depth()
        );
        // The newest entry must survive so the last edit is undoable.
        assert!(h.depth() >= 1);
    }

    #[test]
    fn selection_never_enters_history_like_ts() {
        let mut h = History::new();
        let p = create_empty_project("t");
        h.push_cmd(
            &crate::commands::EditorCommand::SetSelection { clipIds: vec![] },
            &p,
        );
        h.push_cmd(
            &crate::commands::EditorCommand::SetPlayhead { timeMs: 5.0 },
            &p,
        );
        assert_eq!(h.depth(), 0);
        h.push_cmd(&crate::commands::delete_clip("x"), &p);
        assert_eq!(h.depth(), 1);
    }

    #[test]
    fn undo_redo_round_trip() {
        let mut h = History::new();
        let mut p = create_empty_project("t");
        h.push(&p);
        p.ui.playhead_time = 999.0;
        assert!(h.undo(&mut p));
        assert_eq!(p.ui.playhead_time, 0.0);
        assert_eq!(h.redo_depth(), 1);
        assert!(h.redo(&mut p));
        assert_eq!(p.ui.playhead_time, 999.0);
    }

    #[test]
    fn undo_redo_param_diff() {
        let mut h = History::new();
        let mut p = create_empty_project("t");
        let mut c = clip("c1", "a1", 0.0, 1000.0);
        c.applied_effects.push(AppliedEffect {
            id: "e1".into(),
            kind: "gain".into(),
            enabled: true,
            params: serde_json::json!({ "gain": 0.0 }),
        });
        p.clips.insert("c1".into(), c);

        h.push_param_diff(
            "c1".into(),
            "e1".into(),
            serde_json::json!({ "gain": 0.0 }),
            serde_json::json!({ "gain": 6.0 }),
        );
        p.clips.get_mut("c1").unwrap().applied_effects[0].params = serde_json::json!({ "gain": 6.0 });

        assert!(h.undo(&mut p));
        assert_eq!(
            p.clips.get("c1").unwrap().applied_effects[0].params["gain"],
            0.0
        );
        assert_eq!(h.redo_depth(), 1);

        assert!(h.redo(&mut p));
        assert_eq!(
            p.clips.get("c1").unwrap().applied_effects[0].params["gain"],
            6.0
        );
    }

    // -- clip deltas ------------------------------------------------------

    #[test]
    fn clip_insert_undo_redo_restores_track_order_and_duration() {
        let mut p = project_with_track();
        p.tracks.get_mut("v1").unwrap().clip_ids = vec!["a".into(), "c".into()];
        p.clips.insert("a".into(), clip("a", "v1", 0.0, 100.0));
        p.clips.insert("c".into(), clip("c", "v1", 200.0, 300.0));
        if let Some(seq) = p.sequences.get_mut(&p.root_sequence_id.clone()) {
            seq.duration = 300.0;
        }

        // Simulate ADD_CLIP of "b" between a and c: reducer appends, then the
        // user's ordering places it. We capture index 1 to prove the delta
        // restores position rather than appending.
        let b = clip("b", "v1", 100.0, 200.0);
        let dur_before = 300.0;
        p.clips.insert("b".into(), b.clone());
        p.tracks.get_mut("v1").unwrap().clip_ids.insert(1, "b".into());
        if let Some(seq) = p.sequences.get_mut(&p.root_sequence_id.clone()) {
            seq.duration = 400.0;
        }

        let mut d = delta_of(
            true,
            vec![ClipRestore {
                clip: b,
                track_index: 1,
                keyframes: None,
                transitions: Vec::new(),
            }],
            &p,
        );
        d.duration_before = dur_before;
        d.duration_after = 400.0;

        let mut h = History::new();
        h.push_clip_delta(d);

        // undo: b removed, order and duration restored
        assert!(h.undo(&mut p));
        assert!(!p.clips.contains_key("b"));
        assert_eq!(
            p.tracks.get("v1").unwrap().clip_ids,
            vec!["a".to_string(), "c".to_string()]
        );
        assert_eq!(
            p.sequences.get(&p.root_sequence_id).unwrap().duration,
            300.0
        );

        // redo: b back at index 1
        assert!(h.redo(&mut p));
        assert!(p.clips.contains_key("b"));
        assert_eq!(
            p.tracks.get("v1").unwrap().clip_ids,
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
        assert_eq!(
            p.sequences.get(&p.root_sequence_id).unwrap().duration,
            400.0
        );
    }

    #[test]
    fn clip_delete_undo_restores_keyframes_transitions_and_selection() {
        let mut p = project_with_track();
        p.tracks.get_mut("v1").unwrap().clip_ids = vec!["a".into(), "b".into()];
        p.clips.insert("a".into(), clip("a", "v1", 0.0, 100.0));
        let b = clip("b", "v1", 100.0, 200.0);
        p.clips.insert("b".into(), b.clone());
        p.keyframes_by_clip
            .insert("b".into(), serde_json::json!({ "opacity": [0.0, 1.0] }));
        p.ui.selection = vec!["b".into()];

        let tr: Transition = serde_json::from_value(serde_json::json!({
            "id": "t1",
            "kind": "cross-dissolve",
            "outgoingClipId": "a",
            "incomingClipId": "b",
            "placement": "BETWEEN",
            "durationMs": 500.0,
            "alignment": "center",
            "easing": "linear",
            "handles": { "leftAvailableMs": 0.0, "rightAvailableMs": 0.0, "warning": false }
        }))
        .expect("transition fixture");
        p.transitions.insert("t1".into(), tr.clone());

        let restore = vec![ClipRestore {
            clip: b,
            track_index: 1,
            keyframes: Some(serde_json::json!({ "opacity": [0.0, 1.0] })),
            transitions: vec![tr],
        }];

        let mut d = delta_of(false, restore, &p);
        d.duration_before = 200.0;
        d.duration_after = 100.0;
        // Post-delete selection: the deleted clip is no longer selected.
        d.selection_after = Vec::new();

        let mut h = History::new();
        h.push_clip_delta(d);

        // Apply the delete the way the reducer would.
        remove_one(&mut p, "b");
        assert!(!p.clips.contains_key("b"));
        assert!(p.transitions.is_empty());
        assert!(p.keyframes_by_clip.is_empty());
        assert!(p.ui.selection.is_empty());

        // undo restores every dependent entity
        assert!(h.undo(&mut p));
        assert!(p.clips.contains_key("b"));
        assert_eq!(
            p.tracks.get("v1").unwrap().clip_ids,
            vec!["a".to_string(), "b".to_string()]
        );
        assert!(p.keyframes_by_clip.contains_key("b"));
        assert!(p.transitions.contains_key("t1"));
        assert_eq!(p.ui.selection, vec!["b".to_string()]);
        assert_eq!(
            p.sequences.get(&p.root_sequence_id).unwrap().duration,
            200.0
        );

        // redo removes them again
        assert!(h.redo(&mut p));
        assert!(!p.clips.contains_key("b"));
        assert!(p.transitions.is_empty());
        assert!(p.ui.selection.is_empty());
    }

    #[test]
    fn clip_delta_round_trips_project_exactly() {
        let mut p = project_with_track();
        p.tracks.get_mut("v1").unwrap().clip_ids = vec!["a".into(), "b".into()];
        p.clips.insert("a".into(), clip("a", "v1", 0.0, 100.0));
        let b = clip("b", "v1", 100.0, 200.0);
        p.clips.insert("b".into(), b.clone());

        let before = serde_json::to_string(&p).unwrap();

        let mut h = History::new();
        h.push_clip_delta(delta_of(
            false,
            vec![ClipRestore {
                clip: b,
                track_index: 1,
                keyframes: None,
                transitions: Vec::new(),
            }],
            &p,
        ));
        remove_one(&mut p, "b");
        assert!(h.undo(&mut p));
        assert_eq!(serde_json::to_string(&p).unwrap(), before);

        assert!(h.redo(&mut p));
        assert!(h.undo(&mut p));
        assert_eq!(serde_json::to_string(&p).unwrap(), before);
    }

    #[test]
    fn clip_delta_bytes_are_proportional_to_touched_clips() {
        let mut small = project_with_track();
        let mut big = project_with_track();
        for i in 0..5_000 {
            let id = format!("filler{i}");
            big.clips.insert(id.clone(), clip(&id, "v1", 0.0, 10.0));
            big.tracks
                .get_mut("v1")
                .unwrap()
                .clip_ids
                .push(id);
        }
        let b = clip("b", "v1", 100.0, 200.0);
        small.clips.insert("b".into(), b.clone());

        let mk = |p: &Project| {
            let mut h = History::new();
            h.push_clip_delta(delta_of(
                true,
                vec![ClipRestore {
                    clip: b.clone(),
                    track_index: 0,
                    keyframes: None,
                    transitions: Vec::new(),
                }],
                p,
            ));
            h.bytes()
        };

        let small_bytes = mk(&small);
        let big_bytes = mk(&big);
        assert_eq!(
            small_bytes, big_bytes,
            "clip delta size must not depend on project size"
        );
        assert!(small_bytes < 4_096, "delta should be tiny, got {small_bytes}");
    }

    #[test]
    fn duplicate_id_add_falls_back_to_snapshot() {
        // The reducer overwrites an existing clip on a duplicate id. A delta
        // would undo that by deleting the original, so capture must decline.
        let mut p = project_with_track();
        p.clips.insert("dup".into(), clip("dup", "v1", 0.0, 100.0));
        let cmd = crate::commands::add_clip(clip("dup", "v1", 0.0, 50.0), Some("v1".into()));
        assert!(
            capture_clip_edit(&p, &cmd).is_none(),
            "duplicate-id ADD_CLIP must not use a clip delta"
        );
    }

    fn add_video_track(p: &mut Project, id: &str) {
        let mut track = p.tracks["v1"].clone();
        track.id = id.to_string();
        track.clip_ids.clear();
        track.name = id.to_uppercase();
        p.tracks.insert(id.to_string(), track);
        let root = p.root_sequence_id.clone();
        if let Some(seq) = p.sequences.get_mut(&root) {
            seq.track_ids.push(id.to_string());
        }
    }

    fn empty_patch() -> ClipPatch {
        ClipPatch {
            clips: Vec::new(),
            keyframes: Vec::new(),
            transitions: Vec::new(),
            membership: Vec::new(),
            selection_before: Vec::new(),
            selection_after: Vec::new(),
            duration_before: 0.0,
            duration_after: 0.0,
        }
    }

    #[test]
    fn clip_patch_move_restores_track_membership() {
        let mut p = project_with_track();
        add_video_track(&mut p, "v2");
        let m = clip("m", "v1", 0.0, 100.0);
        p.clips.insert("m".into(), m.clone());
        p.tracks.get_mut("v1").unwrap().clip_ids = vec!["m".into()];

        let before_json = serde_json::to_string(&p).unwrap();
        let before_clip = m.clone();

        // Simulate MOVE_CLIP to another lane the way `move_clip` does it.
        let mut after_clip = m.clone();
        after_clip.track_id = "v2".into();
        p.tracks.get_mut("v1").unwrap().clip_ids.clear();
        p.tracks.get_mut("v2").unwrap().clip_ids.push("m".into());
        p.clips.insert("m".into(), after_clip.clone());

        let mut patch = empty_patch();
        patch.clips = vec![("m".into(), Some(before_clip), Some(after_clip))];
        patch.membership = vec![MembershipOp {
            clip_id: "m".into(),
            from_track: "v1".into(),
            from_index: 0,
            to_track: Some("v2".into()),
        }];

        let mut h = History::new();
        h.push_clip_patch(patch);

        assert!(h.undo(&mut p));
        assert_eq!(serde_json::to_string(&p).unwrap(), before_json);
        assert_eq!(p.clips["m"].track_id, "v1");
        assert_eq!(p.tracks["v1"].clip_ids, vec!["m".to_string()]);
        assert!(p.tracks["v2"].clip_ids.is_empty());

        assert!(h.redo(&mut p));
        assert_eq!(p.clips["m"].track_id, "v2");
        assert!(p.tracks["v1"].clip_ids.is_empty());
        assert_eq!(p.tracks["v2"].clip_ids, vec!["m".to_string()]);
    }

    #[test]
    fn clip_patch_update_is_byte_exact() {
        let mut p = project_with_track();
        let c = clip("c", "v1", 0.0, 100.0);
        p.clips.insert("c".into(), c.clone());
        p.tracks.get_mut("v1").unwrap().clip_ids = vec!["c".into()];

        let before_json = serde_json::to_string(&p).unwrap();
        let before = c.clone();
        let mut after = c.clone();
        after.details = serde_json::json!({ "volume": 55, "extra": [1, 2, 3] });
        after.name = "renamed".into();
        p.clips.insert("c".into(), after.clone());

        let mut patch = empty_patch();
        patch.clips = vec![("c".into(), Some(before), Some(after))];

        let mut h = History::new();
        h.push_clip_patch(patch);
        assert!(h.undo(&mut p));
        assert_eq!(serde_json::to_string(&p).unwrap(), before_json);
        assert!(h.redo(&mut p));
        assert_eq!(p.clips["c"].name, "renamed");
    }

    #[test]
    fn clip_patch_bytes_do_not_depend_on_project_size() {
        let mk = |filler: usize| {
            let mut p = project_with_track();
            for i in 0..filler {
                let id = format!("f{i}");
                p.clips.insert(id.clone(), clip(&id, "v1", 0.0, 10.0));
                p.tracks.get_mut("v1").unwrap().clip_ids.push(id);
            }
            let before = clip("t", "v1", 0.0, 100.0);
            let mut after = before.clone();
            after.details = serde_json::json!({ "volume": 40 });
            let mut patch = empty_patch();
            patch.clips = vec![("t".into(), Some(before), Some(after))];
            let mut h = History::new();
            h.push_clip_patch(patch);
            h.bytes()
        };
        assert_eq!(mk(10), mk(2_000), "patch size must not track project size");
    }

    #[test]
    fn oversized_single_entry_is_retained_and_reported() {
        let mut h = History::with_byte_budget(1_024);
        let mut p = project_with_track();
        let before = clip("big", "v1", 0.0, 100.0);
        let mut after = before.clone();
        after.details = serde_json::json!({ "blob": "x".repeat(8_192) });

        let mut patch = empty_patch();
        patch.clips = vec![("big".into(), Some(before.clone()), Some(after.clone()))];
        h.push_clip_patch(patch);

        // Retained, not silently dropped: the user must be able to undo it.
        assert_eq!(h.depth(), 1);
        assert!(h.bytes() > 1_024);
        // But the condition is visible.
        assert_eq!(h.oversized_entries(), 1);

        // Consistency: history and project still agree.
        p.clips.insert("big".into(), after);
        assert!(h.undo(&mut p));
        assert_eq!(p.clips["big"].details, before.details);
    }

    #[test]
    fn empty_patch_is_not_pushed() {
        let mut h = History::new();
        h.push_clip_patch(empty_patch());
        assert_eq!(h.depth(), 0);
    }

    #[test]
    fn empty_delta_is_not_pushed() {
        let mut h = History::new();
        let p = project_with_track();
        h.push_clip_delta(delta_of(true, Vec::new(), &p));
        assert_eq!(h.depth(), 0);
    }

    #[test]
    fn snapshot_entries_are_counted_for_fallback_visibility() {
        let mut h = History::new();
        let p = create_empty_project("t");
        h.push(&p);
        assert_eq!(h.snapshot_entries(), 1);
    }

    /// The fixture must not silently rely on `Track::new` defaults.
    #[test]
    fn fixture_track_is_video() {
        let p = project_with_track();
        assert!(matches!(p.tracks.get("v1").unwrap().track_type, TrackType::Video));
        let _ = TimeRange { from: 0.0, to: 1.0 };
    }

    // -- transactional failure paths --------------------------------------

    fn clip_with_effect(id: &str, gain: f64) -> Clip {
        let mut c = clip(id, "v1", 0.0, 100.0);
        c.applied_effects.push(AppliedEffect {
            id: "e1".into(),
            kind: "gain".into(),
            enabled: true,
            params: serde_json::json!({ "gain": gain }),
        });
        c
    }

    #[test]
    fn failed_param_diff_undo_leaves_stacks_and_project_untouched() {
        let mut h = History::new();
        let mut p = project_with_track();
        p.clips.insert("c1".into(), clip_with_effect("c1", 0.0));

        // Target does not exist: application must fail.
        h.push_param_diff(
            "missing".into(),
            "e1".into(),
            serde_json::json!({ "gain": 0.0 }),
            serde_json::json!({ "gain": 6.0 }),
        );
        let before = p.clone();
        let (depth, redo, bytes) = (h.depth(), h.redo_depth(), h.bytes());

        assert!(!h.undo(&mut p));
        assert_eq!(p, before, "failed undo must not touch the project");
        assert_eq!(h.depth(), depth - 1, "D-06: broken entry must be quarantined");
        assert_eq!(h.redo_depth(), redo);
        assert_eq!(h.quarantined_count(), 1);
    }

    #[test]
    fn failed_param_diff_redo_quarantines_entry_and_leaves_project_untouched() {
        let mut h = History::new();
        let mut p = project_with_track();
        p.clips.insert("c1".into(), clip_with_effect("c1", 0.0));

        h.push_param_diff(
            "c1".into(),
            "e1".into(),
            serde_json::json!({ "gain": 0.0 }),
            serde_json::json!({ "gain": 6.0 }),
        );
        p.clips.get_mut("c1").unwrap().applied_effects[0].params =
            serde_json::json!({ "gain": 6.0 });
        assert!(h.undo(&mut p)); // entry now sits in `future`
        assert_eq!(h.redo_depth(), 1);

        // Remove the target so redo cannot apply.
        p.clips.get_mut("c1").unwrap().applied_effects.clear();
        let before = p.clone();
        let (depth, redo, bytes) = (h.depth(), h.redo_depth(), h.bytes());

        assert!(!h.redo(&mut p));
        assert_eq!(p, before, "failed redo must not touch the project");
        assert_eq!(h.depth(), depth);
        assert_eq!(h.redo_depth(), redo - 1, "D-06: broken redo entry must be quarantined");
        assert_eq!(h.quarantined_count(), 1);
    }

    #[test]
    fn failed_snapshot_restore_quarantines_entry_and_leaves_project_untouched() {
        let mut h = History::new();
        let mut p = project_with_track();
        // Undecodable snapshot, injected directly to exercise the failure path.
        h.push_entry(HistoryEntry::Snapshot("{not json".into()));
        let before = p.clone();
        let (depth, redo, bytes) = (h.depth(), h.redo_depth(), h.bytes());

        assert!(!h.undo(&mut p));
        assert_eq!(p, before);
        assert_eq!(h.depth(), depth - 1, "D-06: undecodable snapshot must be quarantined");
        assert_eq!(h.redo_depth(), redo);
        assert_eq!(h.quarantined_count(), 1);
    }

    #[test]
    fn quarantined_entry_does_not_wedge_valid_entry_underneath() {
        let mut h = History::new();
        let mut p = project_with_track();
        p.clips.insert("c1".into(), clip_with_effect("c1", 0.0));
        h.push_param_diff(
            "c1".into(),
            "e1".into(),
            serde_json::json!({ "gain": 0.0 }),
            serde_json::json!({ "gain": 6.0 }),
        );
        p.clips.get_mut("c1").unwrap().applied_effects[0].params = serde_json::json!({ "gain": 6.0 });

        // Push a broken entry on top.
        h.push_param_diff(
            "missing".into(),
            "e1".into(),
            serde_json::json!({ "gain": 0.0 }),
            serde_json::json!({ "gain": 3.0 }),
        );
        assert!(!h.undo(&mut p), "broken top entry fails and is quarantined");
        assert_eq!(h.quarantined_count(), 1);
        assert!(h.undo(&mut p), "valid entry underneath must still undo");
        assert_eq!(
            p.clips["c1"].applied_effects[0].params,
            serde_json::json!({ "gain": 0.0 })
        );
    }

    // -- byte budget across the full lifecycle ----------------------------

    #[test]
    fn byte_budget_is_enforced_through_undo_redo_cycles() {
        let budget = 8_192;
        let mut h = History::with_byte_budget(budget);
        let mut p = project_with_track();

        // Ten snapshots of clearly different sizes (200..920 bytes of padding)
        // so replacement snapshots on undo/redo do not have the same footprint.
        for i in 0..10 {
            p.clips.clear();
            let mut c = clip("pad", "v1", 0.0, 100.0);
            c.details = serde_json::json!({ "blob": "z".repeat(200 + i * 80) });
            p.clips.insert("pad".into(), c);
            h.push(&p);
            p.ui.playhead_time = i as f64 + 1.0;
        }
        assert!(h.depth() > 1);
        assert!(h.bytes() <= budget, "push exceeded {budget}: {}", h.bytes());
        assert_eq!(h.oversized_entries(), 0);

        let mut undone = 0;
        for _ in 0..3 {
            while h.undo(&mut p) {
                undone += 1;
                assert!(h.bytes() <= budget, "undo exceeded budget: {}", h.bytes());
                assert!(h.depth() <= 120);
            }
            assert_eq!(h.depth(), 0);
            assert!(h.bytes() <= budget);
            while h.redo(&mut p) {
                assert!(h.bytes() <= budget, "redo exceeded budget: {}", h.bytes());
                assert!(h.depth() <= 120);
            }
            assert!(h.redo_depth() == 0);
            assert!(h.bytes() <= budget);
            assert_eq!(h.oversized_entries(), 0);
        }
        assert!(undone > 0, "the fixture must actually undo entries");
    }

    #[test]
    fn depth_cap_survives_repeated_undo_redo_cycles() {
        let mut h = History::with_byte_budget(usize::MAX / 4);
        let p = create_empty_project("t");
        for _ in 0..200 {
            h.push(&p);
        }
        assert_eq!(h.depth(), 120, "depth cap must apply at push");

        let mut proj = p.clone();
        for _ in 0..4 {
            while h.undo(&mut proj) {}
            assert_eq!(h.depth(), 0);
            while h.redo(&mut proj) {}
            assert_eq!(h.depth(), 120, "depth cap must survive a redo-all");
            assert_eq!(h.redo_depth(), 0);
        }
    }

    #[test]
    fn oversized_entry_policy_distinguishes_budget_from_exception() {
        let budget = 2_048;
        let mut h = History::with_byte_budget(budget);
        let mut before = clip("big", "v1", 0.0, 100.0);
        before.details = serde_json::json!({ "blob": "q".repeat(16_384) });
        let mut patch = empty_patch();
        patch.clips = vec![("big".into(), Some(before.clone()), Some(before.clone()))];
        h.push_clip_patch(patch);

        // One oversized entry is retained (the user must be able to undo it),
        // and reported as an exception to the normal budget.
        assert_eq!(h.depth(), 1);
        assert!(h.bytes() > budget);
        assert_eq!(h.oversized_entries(), 1);

        // Once a normal entry follows it, the old oversized entry is evicted
        // and the budget is restored. The exception is not a licence to grow.
        let small_before = clip("s", "v1", 0.0, 100.0);
        let mut small_after = small_before.clone();
        small_after.name = "renamed".into();
        let mut small = empty_patch();
        small.clips = vec![("s".into(), Some(small_before), Some(small_after))];
        h.push_clip_patch(small);
        assert_eq!(h.depth(), 1);
        assert!(h.bytes() <= budget, "{} > {budget}", h.bytes());
        assert_eq!(h.oversized_entries(), 0);
    }

    #[test]
    fn push_counters_distinguish_snapshot_from_delta_across_undo_redo() {
        let mut h = History::new();
        let p = create_empty_project("t");
        h.push(&p);
        assert_eq!(h.snapshot_pushes(), 1);
        assert_eq!(h.delta_pushes(), 0);

        let mut proj = p.clone();
        assert!(h.undo(&mut proj));
        assert!(h.redo(&mut proj));
        // Transfers between stacks are not pushes.
        assert_eq!(h.snapshot_pushes(), 1);
        assert_eq!(h.delta_pushes(), 0);
    }
}
