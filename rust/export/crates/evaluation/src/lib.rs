pub mod animation_eval;

pub mod canonical;

pub mod clip_eval;
pub mod cursor_slots;
pub mod diag;
pub mod effect_domain;
pub mod effect_eval;
pub mod feature_registry;
pub mod grading;
pub mod keyframe_eval;
pub mod raster_scale;
pub mod recordly;
pub mod text_render_ir;
pub mod text_renderer;
pub mod transition_catalog;
pub mod transition_eval;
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
}

impl EvaluationEngine {
    pub fn new() -> Self {
        Self { cancel: None }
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

    fn evaluate_inner(&self, project: &ProjectState, ctx: &FrameContext) -> Option<EvaluatedFrame> {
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
        let mut clips: Vec<EvaluatedClip> = Vec::with_capacity(project.clips.len());
        for clip in &project.clips {
            if self.is_cancelled() {
                return None;
            }
            if let Some(evaluated) =
                clip_eval::evaluate_clip(project, clip, ctx, frame_idx, is_representative)
            {
                clips.push(evaluated);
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

        // Screen Recording post-pass: folds each recording's camera into the
        // transform the clip already carries (transitions included) and attaches
        // the overlay state. Must stay before the z-order sort.
        recordly::apply_screen_recording_pass(project, ctx, &mut clips);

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
