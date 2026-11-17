use crate::*;
use anyhow::Result;
use ner_decoder::FrameProvider;
use ner_evaluation::text_renderer::FontStore;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tracing::debug;

impl TimelineRenderer {
    /// Fetch the decoded frame at `time_ms` for `src` through the shared
    /// temporal cache. On a miss this runs a blocking provider decode —
    /// temporal effects are the one caller that legitimately needs a frame
    /// the sequential scan has not reached yet (or has already passed).
    /// Frames are normalized by the CALLER (this returns the provider's
    /// native size so analysis code can pick its own working scale).
    pub(crate) fn temporal_frame(
        &self,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
        src: &str,
        time_ms: f64,
    ) -> Option<ner_decoder::VideoFrame> {
        let provider = providers.get(src)?;
        // Clamp to the source duration when the provider knows it (same
        // hold-last-frame semantic as the sequential media path).
        let dur = provider.duration_ms();
        let t = if dur > 0.0 {
            time_ms.max(0.0).min(dur)
        } else {
            time_ms.max(0.0)
        };
        let key = (src.to_string(), t.round() as i64);
        let mut cache = self
            .temporal_frame_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(hit) = cache.get(&key) {
            return Some(hit);
        }
        drop(cache);
        // Live playback never blocks on a temporal neighbour: peek only, and
        // treat a miss tolerantly (the primary frame is untouched by
        // construction, so no underrun is recorded here).
        if self.is_live_nonblocking() {
            let frame = provider
                .try_get_frame(t)
                .filter(|frame| ner_decoder::is_usable_frame(frame))?;
            let mut cache = self
                .temporal_frame_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            cache.put(key, frame.clone());
            return Some(frame);
        }
        let frame = provider
            .get_frame(t)
            .ok()
            // A fabricated or malformed frame must never enter the temporal
            // cache: treat it exactly like a fetch miss (tolerant neighbour
            // path).
            .filter(|frame| ner_decoder::is_usable_frame(frame))?;
        let mut cache = self
            .temporal_frame_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        cache.put(key, frame.clone());
        Some(frame)
    }
}

// â”€â”€â”€ Diagnostic capture (gated by NATIVE_DIAG env var) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

pub(crate) fn is_diag_enabled() -> bool {
    std::env::var("NATIVE_DIAG").is_ok()
}

pub(crate) fn diag_capture_rgba(data: &[u8], width: u32, height: u32, label: &str, suffix: &str) {
    if !is_diag_enabled() {
        return;
    }
    let dir = Path::new("diag_dump");
    let _ = std::fs::create_dir_all(dir);
    let rgba_path = dir.join(format!("{}_{}_{}x{}.rgba", label, suffix, width, height));
    let _ = std::fs::write(&rgba_path, data);

    let n = data.len() / 4;
    let mut r_min = 255u8;
    let mut r_max = 0u8;
    let mut r_sum = 0u64;
    let mut g_min = 255u8;
    let mut g_max = 0u8;
    let mut g_sum = 0u64;
    let mut b_min = 255u8;
    let mut b_max = 0u8;
    let mut b_sum = 0u64;
    let mut a_min = 255u8;
    let mut a_max = 0u8;
    let mut a_sum = 0u64;
    for chunk in data.chunks(4) {
        let (r, g, b, a) = (chunk[0], chunk[1], chunk[2], chunk[3]);
        r_min = r_min.min(r);
        r_max = r_max.max(r);
        r_sum += r as u64;
        g_min = g_min.min(g);
        g_max = g_max.max(g);
        g_sum += g as u64;
        b_min = b_min.min(b);
        b_max = b_max.max(b);
        b_sum += b as u64;
        a_min = a_min.min(a);
        a_max = a_max.max(a);
        a_sum += a as u64;
    }
    let nf = n as f64;
    debug!(
        "[DIAG] {} {} {}x{} R({}-{})/G({}-{})/B({}-{})/A({}-{}) mean=({:.0},{:.0},{:.0},{:.0})",
        label,
        suffix,
        width,
        height,
        r_min,
        r_max,
        g_min,
        g_max,
        b_min,
        b_max,
        a_min,
        a_max,
        r_sum as f64 / nf,
        g_sum as f64 / nf,
        b_sum as f64 / nf,
        a_sum as f64 / nf,
    );
}

impl TimelineRenderer {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            font_store: std::sync::Arc::new(FontStore::new()),
            matte_provider: None,
            cancel: None,
            temporal_frame_cache: std::sync::Mutex::new(TemporalFrameCache::new(
                TEMPORAL_CACHE_CAPACITY,
            )),
            fetch_failures: std::sync::Mutex::new(Vec::new()),
            live_nonblocking: std::sync::atomic::AtomicBool::new(false),
            live_underruns: std::sync::Mutex::new(0),
            live_tick: std::sync::atomic::AtomicU64::new(0),
        }
    }

    pub fn with_font_store(mut self, font_store: std::sync::Arc<FontStore>) -> Self {
        self.font_store = font_store;
        self
    }

    /// Attach cooperative cancellation. The flag is checked between clips and
    /// between decode/effects/composite stages, so superseded work stops at the
    /// next stage boundary instead of running to completion.
    pub fn with_cancel_flag(mut self, cancel: Arc<AtomicBool>) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// Swap the font store on a reused renderer (snapshot fonts changed).
    pub fn set_font_store(&mut self, font_store: Arc<FontStore>) {
        self.font_store = font_store;
    }

    /// Attach the matte provider used by mask entries that carry a matte.
    pub fn set_matte_provider(
        &mut self,
        provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>,
    ) {
        self.matte_provider = provider;
    }

    /// Resolve every matte reference in a mask stack exactly once, before any
    /// pixel loop. Fails loudly for missing/invalid frames under the default
    /// policy; never substitutes geometry for a matte entry.
    pub(crate) fn resolve_mask_stack<'a>(
        &self,
        masks: &'a [Mask],
    ) -> Result<ResolvedMaskStack<'a>> {
        Ok(ResolvedMaskStack::new(
            masks,
            self.matte_provider.as_deref(),
        )?)
    }

    /// Swap the cancellation flag on a reused renderer (new generation).
    pub fn set_cancel_flag(&mut self, cancel: Arc<AtomicBool>) {
        self.cancel = Some(cancel);
    }

    /// Enable/disable live non-blocking frame acquisition. The live worker
    /// sets this true so primary fetches never wait on FFmpeg; paused
    /// stills and export leave it false for exact-frame behavior.
    pub fn set_live_nonblocking(&self, live: bool) {
        self.live_nonblocking
            .store(live, std::sync::atomic::Ordering::Release);
    }

    pub(crate) fn is_live_nonblocking(&self) -> bool {
        self.live_nonblocking
            .load(std::sync::atomic::Ordering::Acquire)
    }

    /// Store the render worker's per-tick counter for correlated logging.
    pub fn set_live_tick(&self, tick: u64) {
        self.live_tick
            .store(tick, std::sync::atomic::Ordering::Release);
    }

    pub(crate) fn live_tick(&self) -> u64 {
        self.live_tick.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Record one live underrun (non-blocking miss during live playback).
    pub(crate) fn record_live_underrun(&self) {
        if let Ok(mut n) = self.live_underruns.lock() {
            *n += 1;
        }
    }

    /// Drain the current frame's live-underrun count (clears the record).
    pub fn take_live_underruns(&self) -> u64 {
        self.live_underruns
            .lock()
            .map(|mut n| std::mem::replace(&mut *n, 0))
            .unwrap_or_default()
    }

    /// Record one failed primary fetch. Called from the media path only —
    /// never for optional neighbours.
    ///
    /// `node_id` is empty on the CPU path (no graph nodes); the GPU path
    /// supplies the Media node id so a shared-`src` transition attributes the
    /// miss to the node that actually failed.
    pub(crate) fn record_fetch_failure(
        &self,
        clip_id: &str,
        node_id: &str,
        src: &str,
        local_time_ms: f64,
        reason: FrameFetchFailureReason,
    ) {
        if let Ok(mut failures) = self.fetch_failures.lock() {
            failures.push(FrameFetchFailure {
                clip_id: clip_id.to_string(),
                node_id: node_id.to_string(),
                src: src.to_string(),
                local_time_ms,
                reason,
            });
        }
    }

    /// Drain the current frame's fetch failures (clears the record). The
    /// still path calls this after every render and fails loudly on
    /// provider-present failures; the worker and export ignore it (their
    /// policies are unchanged) — the record is cleared at the next frame
    /// start either way, so it never grows across frames.
    pub fn take_fetch_failures(&self) -> Vec<FrameFetchFailure> {
        self.fetch_failures
            .lock()
            .map(|mut failures| std::mem::take(&mut *failures))
            .unwrap_or_default()
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(Ordering::Acquire))
    }

    pub(crate) fn cancelled<T>(&self) -> Result<T> {
        Err(PreviewRenderCancelled::Cancelled.into())
    }

    pub fn render_frame(
        &self,
        evaluated: &EvaluatedFrame,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
    ) -> Result<RenderedFrame> {
        self.render_frame_timed(evaluated, providers)
            .map(|(rendered, _)| rendered)
    }

    /// [`render_frame`] additionally reporting per-stage wall times. Same
    /// pixels; the only difference is the returned [`RasterStageTimings`].
    pub fn render_frame_timed(
        &self,
        evaluated: &EvaluatedFrame,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
    ) -> Result<(RenderedFrame, RasterStageTimings)> {
        // A new frame owns a new failure record: drain any undrained record
        // from a caller that ignores it (worker/export) so one frame's
        // failures can never leak into the next frame's verdict.
        self.take_fetch_failures();
        self.take_live_underruns();
        let mut timings = RasterStageTimings::default();
        // Diagnostic only: canvas alloc + background fill.
        let setup_t0 = std::time::Instant::now();
        let mut canvas = vec![0u8; rgba8_len(self.width, self.height)?];

        // Fill scene background (opaque) so text antialiasing composites correctly.
        if let Some(rgba) = evaluated.background_color {
            for px in canvas.chunks_exact_mut(4) {
                px[0] = rgba[0];
                px[1] = rgba[1];
                px[2] = rgba[2];
                px[3] = 255;
            }
        }
        timings.other_us += setup_t0.elapsed().as_micros() as u64;

        let frame_idx = evaluated.frame_index;
        let is_representative =
            frame_idx == 0 || frame_idx % 68 == 0 || frame_idx == evaluated.clips.len() as u64;

        if is_representative {
            debug!(
                "[RENDER_FRAME] frame={} time_ms={:.2} evaluated_clips={}",
                frame_idx,
                evaluated.time_ms,
                evaluated.clips.len()
            );
        }

        let mut rendered_count = 0u32;
        let mut effects_executed = 0u32;
        let mut text_layers = 0u32;
        let mut transitions_active = 0u32;
        // Diagnostic only: full-canvas checksum, computed ONLY when the
        // `[FRAME_SUMMARY]` line that consumes it will actually be emitted.
        //
        // This used to run unconditionally on every frame. `pixel_checksum`
        // walks the whole RGBA buffer, so at a 1920x1080 sequence that is 8.3 MB
        // of memory traffic per pass, on every rendered frame, for a value read
        // by nothing but the representative-frame log.
        //
        // It is deliberately NOT added to `timings.other_us` any more: it is
        // diagnostic cost, not raster cost, and folding it into `other_us`
        // would keep contaminating the steady-state percentile we measure
        // against the 33.3 ms budget with the one frame in ~68 that still
        // pays for it.
        let checksum_before = is_representative.then(|| pixel_checksum(&canvas));

        // Track clip IDs already consumed by a non-dissolve transition pair
        // (mirrors the render-graph builder's consumed_by_transition set).
        let mut consumed_by_transition: std::collections::HashSet<&str> =
            std::collections::HashSet::new();

        if self.is_cancelled() {
            return self.cancelled();
        }
        for clip in &evaluated.clips {
            if self.is_cancelled() {
                return self.cancelled();
            }
            if !clip.visible {
                continue;
            }

            // Skip clips already consumed by a non-dissolve transition pair
            if consumed_by_transition.contains(clip.clip_id.as_str()) {
                continue;
            }

            if clip.transition_opacity < 1.0 {
                transitions_active += 1;
            }

            // â”€â”€ Non-dissolve transition handling â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
            // If this clip has a transition_kind set (push, slide, wipe, etc.),
            // render both the outgoing and incoming clips into temp buffers,
            // apply the transition effect, and composite the result as a
            // single layer. This mirrors the render-graph builder's Transition
            // node pairing.
            //
            // Edge placements (IN/OUT) stamp transition_kind for ALL kinds —
            // including dissolves — because the second side is opaque black
            // (never the project background), so they must go through the
            // node path here too. BETWEEN dissolves are never stamped.
            if let Some(ref trans_kind) = clip.transition_kind {
                let is_edge = clip.transition_pair_clip_id.is_none();
                let is_dissolve = matches!(
                    trans_kind.as_str(),
                    "cross-dissolve" | "additive-dissolve" | "fade"
                );
                // Boundary-INCLUSIVE, matching the evaluator.
                //
                // `transition_eval.rs` stamps `transition_kind` for the whole
                // presentation window on purpose (its `in_window` check is
                // `t + 0.5 >= pw.start && t - 0.5 <= pw.end`, deliberately not
                // `0 < p < 1`) so that the exact start/end frames still produce
                // a single A/B Transition output. `compute_transition_progress`
                // clamps to [0,1], so p is exactly 0.0 or 1.0 on those frames.
                //
                // The previous strict `> 0.0 && < 1.0` therefore dropped
                // exactly the frames the evaluator exists to include: both
                // clips fell through to normal per-clip rendering, producing
                // TWO separate composite layers where the contract requires one
                // (the visual at p=0/1 is A/B alone, but the pipeline must stay
                // A/B → single output). Inclusive bounds keep the interior
                // branch byte-identical and only restore the boundary frames.
                // No float `==`: p is already clamped, so `>= 0.0` / `<= 1.0`
                // is the whole condition.
                if (is_edge || !is_dissolve)
                    && clip.transition_progress >= 0.0
                    && clip.transition_progress <= 1.0
                {
                    // Find the paired incoming clip
                    let paired = clip
                        .transition_pair_clip_id
                        .as_ref()
                        .and_then(|id| evaluated.clips.iter().find(|c| c.clip_id == *id));

                    if let Some(paired) = paired {
                        consumed_by_transition.insert(paired.clip_id.as_str());
                    }

                    self.render_transition_clip(
                        &mut canvas,
                        clip,
                        paired,
                        providers,
                        frame_idx,
                        is_representative,
                        &mut timings,
                    )?;
                    rendered_count += 1;
                    transitions_active += 1;
                    continue;
                }
            }

            if is_representative {
                let effect_kinds: Vec<&str> =
                    clip.effects.iter().map(|e| e.kind.as_str()).collect();
                let typo_summary = clip
                    .typography
                    .as_ref()
                    .map(|t| format!("text_words={} font_size={:.0}", t.words.len(), t.font_size))
                    .unwrap_or_else(|| "none".to_string());
                debug!(
                    "[RENDER_CLIP] frame={} clip={} type={:?} z={} opacity={:.2} transition_opacity={:.2} effects={} [{}] crop={} typography=[{}]",
                    frame_idx, clip.clip_id, clip.clip_type, clip.z_index,
                    clip.compositing.opacity, clip.transition_opacity,
                    clip.effects.len(), effect_kinds.join(","),
                    clip.crop.is_some(), typo_summary
                );
            }

            if clip.is_colormatte {
                // Diagnostic only: leaf arm cost (see `RasterStageTimings`).
                let arm_t0 = std::time::Instant::now();
                self.render_colormatte(&mut canvas, clip, frame_idx, is_representative)?;
                timings.other_us += arm_t0.elapsed().as_micros() as u64;
                rendered_count += 1;
                if is_representative {
                    let color = clip.colormatte_color.unwrap_or([0, 0, 0, 255]);
                    debug!(
                        "[COLOR_MATTE] frame={} clip={} color=({},{},{},{}) opacity={:.2}",
                        frame_idx,
                        clip.clip_id,
                        color[0],
                        color[1],
                        color[2],
                        color[3],
                        clip.compositing.opacity
                    );
                }
                continue;
            }

            if clip.clip_type == ClipType::Shape {
                // Diagnostic only: leaf arm cost (see `RasterStageTimings`).
                let arm_t0 = std::time::Instant::now();
                self.render_shape(&mut canvas, clip, frame_idx, is_representative)?;
                timings.other_us += arm_t0.elapsed().as_micros() as u64;
                rendered_count += 1;
                if is_representative {
                    let color = clip
                        .shape
                        .as_ref()
                        .map(|s| s.fill)
                        .unwrap_or([0, 0, 0, 255]);
                    debug!(
                        "[SHAPE] frame={} clip={} color=({},{},{},{}) opacity={:.2} radius={:.2}",
                        frame_idx,
                        clip.clip_id,
                        color[0],
                        color[1],
                        color[2],
                        color[3],
                        clip.compositing.opacity,
                        clip.shape
                            .as_ref()
                            .map(|s| s.border_radius_norm)
                            .unwrap_or(0.0)
                    );
                }
                continue;
            }

            if clip.is_adjustment {
                // Diagnostic only: leaf arm cost (see `RasterStageTimings`).
                let arm_t0 = std::time::Instant::now();
                self.render_adjustment_layer(&mut canvas, clip, frame_idx, is_representative)?;
                timings.other_us += arm_t0.elapsed().as_micros() as u64;
                rendered_count += 1;
                if is_representative {
                    debug!(
                        "[ADJUSTMENT] frame={} clip={} effects={} opacity={:.2}",
                        frame_idx,
                        clip.clip_id,
                        clip.effects.len(),
                        clip.compositing.opacity
                    );
                }
                continue;
            }

            if clip.clip_type == ClipType::Merged {
                self.render_merged_clip(
                    &mut canvas,
                    clip,
                    providers,
                    frame_idx,
                    is_representative,
                )?;
                rendered_count += 1;
                if is_representative {
                    let child_count = clip.merged_clip_data.as_ref().map(|e| e.len()).unwrap_or(0);
                    debug!(
                        "[COMPOUND] frame={} clip={} children={}",
                        frame_idx, clip.clip_id, child_count
                    );
                }
                continue;
            }

            match clip.clip_type {
                ClipType::Video | ClipType::Image => {
                    self.render_media_clip(
                        &mut canvas,
                        clip,
                        providers,
                        frame_idx,
                        is_representative,
                        &mut timings,
                    )?;
                    rendered_count += 1;
                    effects_executed += clip.effects.len() as u32;
                }
                ClipType::Text | ClipType::Caption => {
                    // Diagnostic only: leaf arm cost (see `RasterStageTimings`).
                    let arm_t0 = std::time::Instant::now();
                    self.render_text_clip(&mut canvas, clip, frame_idx, is_representative);
                    timings.other_us += arm_t0.elapsed().as_micros() as u64;
                    rendered_count += 1;
                    text_layers += 1;
                }
                _ => {}
            }
        }

        // Diagnostic only: full-canvas checksum, gated like the one above and
        // deliberately taken BEFORE global grading, so `changed=` still reports
        // "did compositing alter the canvas" rather than "did grading alter it".
        if self.is_cancelled() {
            return self.cancelled();
        }
        let checksum_after = is_representative.then(|| pixel_checksum(&canvas));

        // Global color grading — full-frame post pass after compositing,
        // matching the preview's `globalGrading` shader output.
        if evaluated.global_grading.enabled {
            // Diagnostic only.
            let g_t0 = std::time::Instant::now();
            grading::apply_global_grading(
                &mut canvas,
                self.width,
                self.height,
                &evaluated.global_grading,
            );
            timings.grading_us += g_t0.elapsed().as_micros() as u64;
        }

        // Clip-visibility accounting, always on: a cheap integer pass that
        // lets the preview `done` line distinguish "nothing expected visible"
        // from "visible clips never reached the canvas" (black-frame signal).
        // Audio is excluded from `visible`: the evaluator keeps audio clips
        // for the mixer (audible, never painted), and counting them would
        // false-positive every audio-only frame.
        timings.evaluated_clips = evaluated.clips.len() as u32;
        timings.visible_clips = evaluated
            .clips
            .iter()
            .filter(|c| c.visible && !matches!(c.clip_type, ClipType::Audio))
            .count() as u32;
        timings.rendered_clips = rendered_count;

        if is_representative {
            // Both checksums are `Some` here by construction — they are gated on
            // this same flag. `{:?}` rather than a `unwrap_or_default` so that
            // drift in that gating shows up in the log instead of being
            // papered over with a plausible-looking zero.
            debug!(
                "[FRAME_SUMMARY] frame={} visible_clips={} rendered_clips={} effects_executed={} text_layers={} transitions_active={} checksum_before={:?} checksum_after={:?} changed={}",
                frame_idx, timings.visible_clips, rendered_count, effects_executed,
                text_layers, transitions_active, checksum_before, checksum_after,
                checksum_before != checksum_after
            );
        }

        Ok((
            RenderedFrame {
                width: self.width,
                height: self.height,
                rgba: canvas,
                texture: None,
                before_texture: None,
                device_generation: None,
            },
            timings,
        ))
    }
}
