pub mod animation_eval;

pub mod canonical;
mod clip_cache;

pub mod clip_eval;
pub mod cursor_slots;
mod dependency_view;
pub mod diag;
pub mod effect_domain;
pub mod effect_eval;
pub mod feature_registry;
pub mod grading;
pub mod interval_index;
pub mod keyframe_eval;
pub mod raster_scale;
pub mod text_render_ir;
pub mod text_renderer;
pub mod transition_catalog;
pub mod transition_eval;
#[cfg(test)]
mod typed_keyframe_tests;
pub mod types;
pub mod typography;
pub mod typography_eval;
pub mod word_animation;
pub mod word_resolve;

pub use types::*;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use ner_snapshot::ProjectState;
use tracing::info;

fn diag_enabled() -> bool {
    std::env::var("EXPORT_DIAG")
        .map(|v| v == "1")
        .unwrap_or(false)
}

fn should_log_frame(frame_idx: u64) -> bool {
    frame_idx == 0 || frame_idx % 15 == 0
}

pub struct EvaluationEngine {
    cancel: Option<Arc<AtomicBool>>,
    clip_cache: clip_cache::ClipEvaluationCache,
    /// One-entry revision-keyed interval-index snapshot (Phase 3 / 3A).
    /// The structural guard (clip/transition counts) turns a caller
    /// reusing a revision across different states into a rebuild, never
    /// a stale serve.
    index_cache: std::sync::Mutex<Option<CachedIndex>>,
    /// Rebuild counter (Increment 3A.1): lets tests prove that a changed
    /// state under the SAME revision forces a rebuild. Monotonic, never
    /// reset.
    index_builds: std::sync::atomic::AtomicU64,
}

struct CachedIndex {
    revision: u64,
    /// Exact structural signature of the state this index was built from.
    ///
    /// Captured once per revision to permit reuse across parameter-only edits.
    /// Debug builds also verify the signature on repeated calls.
    signature: Option<interval_index::IndexSignature>,
    index: Arc<interval_index::TimelineIntervalIndex>,
    changes: Option<Vec<interval_index::TimelineChangeDescriptor>>,
}

/// A borrow-bound evaluation view. Rust prevents mutation of the project for
/// the session's lifetime, so frame evaluation can reuse its verified index.
pub struct EvaluationSession<'a> {
    engine: &'a EvaluationEngine,
    project: &'a ProjectState,
    revision: u64,
    index: Arc<interval_index::TimelineIntervalIndex>,
    identity: u64,
}

impl EvaluationSession<'_> {
    pub fn evaluate(&self, ctx: &FrameContext) -> EvaluatedFrame {
        self.engine.evaluate_with_index(self.project, ctx, Some(self.revision),
            Some(Arc::clone(&self.index)), Some(self.identity))
            .expect("uncancelled evaluation cannot observe cancellation")
    }
}

impl EvaluationEngine {
    pub fn bind_snapshot<'a>(&'a self, project: &'a ProjectState, revision: u64) -> EvaluationSession<'a> {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let identity = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        EvaluationSession { engine: self, project, revision, index: self.index_for(project, revision), identity }
    }
    pub fn new() -> Self {
        Self {
            cancel: None,
            clip_cache: Default::default(),
            index_cache: std::sync::Mutex::new(None),
            index_builds: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Number of index builds so far. Diagnostic: tests (in this crate and
    /// downstream crates, where `cfg(test)` items of a dependency are not
    /// compiled) prove reuse vs rebuild with it.
    pub fn index_build_count(&self) -> u64 {
        self.index_builds.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Changes applied to the cached index for this revision. None means the
    /// full builder was used or the requested revision is no longer cached.
    pub fn timeline_changes_for(&self, revision: u64) -> Option<Vec<interval_index::TimelineChangeDescriptor>> {
        self.index_cache.lock().unwrap_or_else(|p| p.into_inner()).as_ref()
            .filter(|cached| cached.revision == revision)
            .and_then(|cached| cached.changes.clone())
    }

    /// Attach cooperative cancellation. The flag is checked between clips and
    /// before the transition pass, so a superseded preview request can abandon
    /// evaluation without waiting for every remaining clip.
    pub fn with_cancel_flag(mut self, cancel: Arc<AtomicBool>) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// Swap the cancellation flag on a reused engine (new generation). The
    /// engine itself is stateless — this is the only per-frame state it has.
    pub fn set_cancel_flag(&mut self, cancel: Arc<AtomicBool>) {
        self.cancel = Some(cancel);
    }

    fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(Ordering::Acquire))
    }

    pub fn evaluate(&self, project: &ProjectState, ctx: &FrameContext) -> EvaluatedFrame {
        self.evaluate_inner(project, ctx)
            .expect("uncancelled evaluation cannot observe cancellation")
    }

    /// Evaluate a frame unless cancellation was requested. `None` is a normal
    /// supersession signal, not a rendering failure: the caller should drop the
    /// partial result and serve the newer request.
    pub fn evaluate_cancellable(
        &self,
        project: &ProjectState,
        ctx: &FrameContext,
    ) -> Option<EvaluatedFrame> {
        self.evaluate_inner(project, ctx)
    }

    /// Evaluate with a caller-supplied project revision, reusing the
    /// interval index across frames of the SAME revision (Phase 3 / 3A).
    ///
    /// The revision is the caller's authority: pass a value that changes
    /// on every edit (the Store's revision, a snapshot id). The result is
    /// identical to [`Self::evaluate`]; the index only narrows which clips
    /// are handed to `clip_eval`, which still performs every exact check.
    ///
    /// # Identity contract
    ///
    /// One revision value must name exactly one immutable timeline state,
    /// for the lifetime of this engine's cache. Proven sources:
    /// - preview: `RenderSnapshot::revision`, bumped by
    ///   `SnapshotCache::invalidate` on edits (`note_preview_content_edit`),
    ///   history restore (undo/redo via `supersede_preview_for_history_restore`)
    ///   and project replacement/load (`invalidate_render_caches`);
    /// - export: a per-job value, because one `EvaluationEngine` is created
    ///   inside and confined to one export job over an immutable
    ///   `ProjectState`.
    /// A new revision is checked for an identical structural signature so
    /// parameter-only edits can retain the index. Debug builds additionally
    /// verify the signature on repeated calls. A
    /// mismatch warns and rebuilds.
    pub fn evaluate_indexed(
        &self,
        project: &ProjectState,
        ctx: &FrameContext,
        revision: u64,
    ) -> EvaluatedFrame {
        self.evaluate_with_revision(project, ctx, Some(revision))
            .expect("uncancelled evaluation cannot observe cancellation")
    }

    /// Cancellable form of [`Self::evaluate_indexed`].
    pub fn evaluate_indexed_cancellable(
        &self,
        project: &ProjectState,
        ctx: &FrameContext,
        revision: u64,
    ) -> Option<EvaluatedFrame> {
        self.evaluate_with_revision(project, ctx, Some(revision))
    }

    /// Reuse the immutable index across revisions only when its structural
    /// inputs match. Revisions can be reused by independent project snapshots,
    /// so verify the structural signature even when the numeric revision matches.
    fn index_for(
        &self,
        project: &ProjectState,
        revision: u64,
    ) -> Arc<interval_index::TimelineIntervalIndex> {
        let mut guard = self
            .index_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let signature = Some(interval_index::IndexSignature::of(project));
        if let Some(cached) = guard.as_mut() {
            if cached.signature == signature {
                if cached.revision != revision {
                    cached.changes = Some(Vec::new());
                }
                cached.revision = revision;
                return Arc::clone(&cached.index);
            }
            #[cfg(debug_assertions)]
            if cached.revision == revision {
                tracing::warn!(
                    revision,
                    "interval-index identity contract violated: same revision, \
                     different structure; rebuilding instead of serving stale"
                );
            }
            if cached.revision != revision {
                if let (Some(old), Some(new)) = (&cached.signature, &signature) {
                    if let Some((index, changes)) = cached.index.try_update(old, new, project) {
                        let index = Arc::new(index);
                        *cached = CachedIndex { revision, signature, index: Arc::clone(&index), changes: Some(changes) };
                        return index;
                    }
                }
            }
        }
        let index = Arc::new(interval_index::TimelineIntervalIndex::build(project));
        self.index_builds
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *guard = Some(CachedIndex {
            revision,
            signature,
            index: Arc::clone(&index),
            changes: None,
        });
        index
    }

    fn evaluate_inner(&self, project: &ProjectState, ctx: &FrameContext) -> Option<EvaluatedFrame> {
        self.evaluate_with_revision(project, ctx, None)
    }

    fn evaluate_with_revision(
        &self,
        project: &ProjectState,
        ctx: &FrameContext,
        revision: Option<u64>,
    ) -> Option<EvaluatedFrame> {
        let index = revision.map(|revision| self.index_for(project, revision));
        self.evaluate_with_index(project, ctx, revision, index, None)
    }

    fn evaluate_with_index(
        &self, project: &ProjectState, ctx: &FrameContext, revision: Option<u64>,
        index: Option<Arc<interval_index::TimelineIntervalIndex>>, session: Option<u64>,
    ) -> Option<EvaluatedFrame> {
        let frame_idx = ctx.frame_index;

        // SUBSYSTEM PROBE: Evaluation ENTER (frame 0 only)
        if frame_idx == 0 {
            tracing::info!("[DIAG] frame=0 EVALUATION ENTER");
        }

        let is_representative = frame_idx == 0 || frame_idx % 68 == 0;

        if is_representative {
            info!(
                "[EVAL] frame={} time_ms={:.2} total_clips={}",
                frame_idx,
                ctx.time_ms,
                project.clips.len()
            );
        }

        if self.is_cancelled() {
            return None;
        }
        // Reference path: every clip. Indexed path: the revision-keyed index's
        // candidate superset, in project order. Both hand the candidates to
        // the SAME `evaluate_clip`, so the exact result cannot differ.
        let candidates: Option<Vec<u32>> = index.as_ref().map(|index| index.active_candidates(ctx.time_ms));
        let mut clips: Vec<EvaluatedClip> = Vec::with_capacity(
            candidates
                .as_ref()
                .map_or(project.clips.len(), |c| c.len()),
        );
        {
            let mut push = |clip: &ner_snapshot::Clip| -> bool {
                if self.is_cancelled() {
                    return false;
                }
                let evaluate = || clip_eval::evaluate_clip_with_dependencies(
                    project, clip, ctx, frame_idx, is_representative,
                    index.as_ref().map(|index| index.dependencies()),
                );
                let evaluated = match (revision, index.as_ref()) {
                    (Some(revision), Some(index)) => self.clip_cache.evaluate(
                        project, clip, ctx, revision, index.dependencies(), session, evaluate,
                    ),
                    _ => evaluate(),
                };
                if let Some(evaluated) = evaluated {
                    clips.push(evaluated);
                }
                true
            };
            match &candidates {
                Some(indices) => {
                    for &i in indices {
                        if !push(&project.clips[i as usize]) {
                            return None;
                        }
                    }
                }
                None => {
                    for clip in &project.clips {
                        if !push(clip) {
                            return None;
                        }
                    }
                }
            }
        }

        if self.is_cancelled() {
            return None;
        }
        transition_eval::evaluate_transitions(
            project,
            ctx,
            &mut clips,
            frame_idx,
            is_representative,
        );

        clips.sort_by_key(|c| c.z_index);

        if is_representative {
            let visible_count = clips.iter().filter(|c| c.visible).count();
            let adjusted_count = clips.iter().filter(|c| c.is_adjustment).count();
            let colormatte_count = clips.iter().filter(|c| c.is_colormatte).count();
            let merged_count = clips
                .iter()
                .filter(|c| c.clip_type == ClipType::Merged)
                .count();
            info!(
                "[EVAL_SUMMARY] frame={} evaluated={} visible={} adjusted={} colormatte={} merged={}",
                frame_idx, clips.len(), visible_count, adjusted_count, colormatte_count, merged_count
            );
        }

        // Stage 6: Evaluation Summary (diag)
        if diag_enabled() && should_log_frame(frame_idx) {
            let visible: Vec<_> = clips.iter().filter(|c| c.visible).collect();
            let mut msg = format!(
                "Frame {} ({:.2}ms)\n  Active Clips: {}\n\n",
                frame_idx,
                ctx.time_ms,
                visible.len()
            );
            for clip in &visible {
                let effects: Vec<&str> = clip.effects.iter().map(|e| e.kind.as_str()).collect();
                msg.push_str(&format!(
                    "  {} [{}] track={} z={}\n    visible: {}\n    opacity: {:.2}\n    transition_opacity: {:.2}\n",
                    clip.clip_id,
                    match clip.clip_type {
                        ClipType::Video => "Video",
                        ClipType::Image => "Image",
                        ClipType::Text => "Text",
                        ClipType::Caption => "Caption",
                        ClipType::Audio => "Audio",
                        ClipType::Adjustment => "Adjustment",
                        ClipType::ColorMatte => "ColorMatte",
                        ClipType::Merged => "Merged",
                        ClipType::Shape => "Shape",
                        ClipType::MotionGraphic => "MotionGraphic",
                        ClipType::Illustration => "Illustration",
                        ClipType::Overlay => "Overlay",
                    },
                    clip.track_type, clip.z_index,
                    clip.visible, clip.compositing.opacity, clip.transition_opacity,
                ));
                if effects.is_empty() {
                    msg.push_str("    effects: none\n");
                } else {
                    msg.push_str(&format!("    effects: [{}]\n", effects.join(", ")));
                }
                if let Some(ref kind) = clip.transition_kind {
                    msg.push_str(&format!(
                        "    transition: {} progress={:.2}\n",
                        kind, clip.transition_progress,
                    ));
                }
            }
            info!("{}", msg);
        }

        // SUBSYSTEM PROBE: Evaluation EXIT (frame 0 only)
        if ctx.frame_index == 0 {
            let video_count = clips
                .iter()
                .filter(|c| c.clip_type == ClipType::Video)
                .count();
            let image_count = clips
                .iter()
                .filter(|c| c.clip_type == ClipType::Image)
                .count();
            let text_count = clips
                .iter()
                .filter(|c| c.clip_type == ClipType::Text || c.clip_type == ClipType::Caption)
                .count();
            let visible_count = clips.iter().filter(|c| c.visible).count();
            let effects_count: usize = clips.iter().map(|c| c.effects.len()).sum();
            let with_media = clips.iter().filter(|c| c.media.is_some()).count();
            tracing::info!(
                "[EVAL_DATA] frame=0 total={} visible={} video={} image={} text={} effects={} with_media={}",
                clips.len(), visible_count, video_count, image_count, text_count, effects_count, with_media
            );
            for clip in clips.iter().filter(|c| c.visible) {
                let media_info = match &clip.media {
                    Some(m) => format!("src={}", m.src),
                    None => "no_media".to_string(),
                };
                tracing::info!(
                    "[EVAL_CLIP] id={} type={:?} visible={} opacity={:.2} media=[{}]",
                    clip.clip_id,
                    clip.clip_type,
                    clip.visible,
                    clip.compositing.opacity,
                    media_info
                );
            }
            tracing::info!("[DIAG] frame=0 EVALUATION EXIT clips={}", clips.len());
        }

        if self.is_cancelled() {
            return None;
        }
        Some(EvaluatedFrame {
            time_ms: ctx.time_ms,
            frame_index: ctx.frame_index,
            clips,
            global_grading: grading::parse_global_grading(
                project.global_grading.enabled,
                &project.global_grading.params,
            ),
            // `ProjectState.background` is already resolved by the bridge
            // (`octavius-playback::project_to_state`) from the ROOT SEQUENCE,
            // which is the TS authority — `player.tsx:322`:
            //   const bgColor = useMemo(() => sequence?.background?.value || "#000000", ...)
            // and that value is what fills the program monitor.
            background_color: parse_hex_color(&project.background.value),
        })
    }
}

impl Default for EvaluationEngine {
    fn default() -> Self {
        Self::new()
    }
}
