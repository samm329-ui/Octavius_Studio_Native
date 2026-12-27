//! Transition compositing: dual-side warm, buffer render, and the A/B mix.
//!
//! Split mechanically out of the former single `timeline/composite.rs` so that
//! no source file exceeds the project's 400-line limit. Signatures and body
//! text are unchanged from the original file — only the file boundary moved,
//! because `composite_clip` (see `super::media`) had grown past the cap and
//! the overlay work for screen recordings is added there.

use crate::*;
use anyhow::Result;
use ner_decoder::FrameProvider;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::debug;

impl TimelineRenderer {
    /// Non-blocking stream positioning for one transition side (see the
    /// dual-side warm in `render_transition_clip`). No-op for clips without
    /// media, non-video clips, unknown sources, and providers without a peek
    /// leg — the authoritative fetch below owns all failure accounting.
    pub(crate) fn warm_transition_side(
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
        clip: &EvaluatedClip,
    ) {
        if !matches!(clip.clip_type, ClipType::Video | ClipType::Image) {
            return;
        }
        let Some(media) = clip.media.as_ref() else {
            return;
        };
        if let Some(provider) = providers.get(&media.src) {
            // Non-blocking by trait contract (spawn-if-uncovered, never
            // wait); any returned frame is intentionally dropped.
            let _ = provider.try_get_frame(media.local_time_ms);
        }
    }

    pub(crate) fn render_transition_clip(
        &self,
        canvas: &mut [u8],
        outgoing: &EvaluatedClip,
        incoming: Option<&EvaluatedClip>,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        is_representative: bool,
        timings: &mut RasterStageTimings,
    ) -> Result<()> {
        let progress = outgoing.transition_progress;
        let kind = outgoing.transition_kind.as_ref().unwrap();
        let params = &outgoing.transition_params;

        // Transition dual-side warm (transition-stall fix): the outgoing
        // tail and the incoming head are fetched SEQUENTIALLY below on the
        // render-critical path, and the second side's stream is typically
        // cold — first touched at the overlap — so its spawn+wait lands
        // inside the frame budget serially after the first side's fetch.
        // Position both streams NOW via the non-blocking peek (spawn if
        // uncovered, never wait): the blocking fetches below then find live
        // covering streams. The frames themselves are still fetched below;
        // this only removes the cold-stream penalty from the critical path.
        Self::warm_transition_side(providers, outgoing);
        if let Some(incoming) = incoming {
            Self::warm_transition_side(providers, incoming);
        }

        // Render outgoing clip into a temp buffer (full canvas size)
        if self.is_cancelled() {
            return self.cancelled();
        }
        let mut buf_a =
            try_zeroed_rgba("cpu_transition_buf_a", rgba8_len(self.width, self.height)?)?;
        self.render_clip_to_buffer(
            &mut buf_a,
            outgoing,
            providers,
            frame_idx,
            is_representative,
            timings,
        )?;

        // Render incoming clip into a temp buffer (or blank if no incoming)
        let mut buf_b =
            try_zeroed_rgba("cpu_transition_buf_b", rgba8_len(self.width, self.height)?)?;
        if let Some(incoming) = incoming {
            self.render_clip_to_buffer(
                &mut buf_b,
                incoming,
                providers,
                frame_idx,
                is_representative,
                timings,
            )?;
        } else {
            // Edge placement (IN / OUT): the second side is OPAQUE BLACK,
            // mirroring the preview's WebGL compositor -- never transparent.
            for px in buf_b.chunks_exact_mut(4) {
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
                px[3] = 255;
            }
        }

        // Edge IN: the clip is the INCOMING side (black -> clip). Swap so
        // input_a = black, input_b = clip before the shader runs.
        if outgoing.transition_is_incoming {
            std::mem::swap(&mut buf_a, &mut buf_b);
        }

        // Apply the transition effect to produce the composited result.
        // Kinds needing buffer-wide sampling (whip/cross-zoom/
        // band-slide) render via the frame-level port; the rest per-pixel.
        if self.is_cancelled() {
            return self.cancelled();
        }
        let w = self.width as usize;
        let h = self.height as usize;
        if is_frame_level_transition(kind) {
            if !apply_transition_frame(kind, progress, params, &buf_a, &buf_b, canvas, w, h) {
                // Unreachable (is_frame_level_transition gates the same set),
                // but keep the never-fail contract: per-pixel fallback.
                for y in 0..h {
                    for x in 0..w {
                        let idx = ((y * w + x) * 4) as usize;
                        let (r, g, b, a) = apply_transition_pixel(
                            kind,
                            progress,
                            params,
                            buf_a[idx],
                            buf_a[idx + 1],
                            buf_a[idx + 2],
                            buf_a[idx + 3],
                            buf_b[idx],
                            buf_b[idx + 1],
                            buf_b[idx + 2],
                            buf_b[idx + 3],
                            x,
                            y,
                            w,
                            h,
                        );
                        canvas[idx] = r;
                        canvas[idx + 1] = g;
                        canvas[idx + 2] = b;
                        canvas[idx + 3] = a;
                    }
                }
            }
        } else {
            for y in 0..h {
                for x in 0..w {
                    let idx = ((y * w + x) * 4) as usize;
                    if idx + 3 >= buf_a.len() || idx + 3 >= buf_b.len() || idx + 3 >= canvas.len() {
                        continue;
                    }
                    let (r, g, b, a) = apply_transition_pixel(
                        kind,
                        progress,
                        params,
                        buf_a[idx],
                        buf_a[idx + 1],
                        buf_a[idx + 2],
                        buf_a[idx + 3],
                        buf_b[idx],
                        buf_b[idx + 1],
                        buf_b[idx + 2],
                        buf_b[idx + 3],
                        x,
                        y,
                        w,
                        h,
                    );
                    if matches!(kind.as_str(), "ocx-cross-dissolve" | "fade") {
                        let (r, g, b, a) = composite_blend(
                            canvas[idx] as f64 / 255.0,
                            canvas[idx + 1] as f64 / 255.0,
                            canvas[idx + 2] as f64 / 255.0,
                            canvas[idx + 3] as f64 / 255.0,
                            r as f64 / 255.0, g as f64 / 255.0,
                            b as f64 / 255.0, a as f64 / 255.0,
                            outgoing.compositing.blend_mode,
                            outgoing.compositing.blend_mode_param.unwrap_or(0.0),
                        );
                        canvas[idx] = (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                        canvas[idx + 1] = (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                        canvas[idx + 2] = (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                        canvas[idx + 3] = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    } else {
                        canvas[idx..idx + 4].copy_from_slice(&[r, g, b, a]);
                    }
                }
            }
        }

        if is_representative {
            debug!(
                "[TRANSITION_CPU] frame={} kind={} progress={:.2} outgoing={} incoming={}",
                frame_idx,
                kind,
                progress,
                outgoing.clip_id,
                incoming.map(|c| c.clip_id.as_str()).unwrap_or("none"),
            );
        }

        Ok(())
    }

    /// Render a single clip into an isolated buffer (used by transitions).
    pub(crate) fn render_clip_to_buffer(
        &self,
        buffer: &mut [u8],
        clip: &EvaluatedClip,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        is_representative: bool,
        timings: &mut RasterStageTimings,
    ) -> Result<()> {
        match clip.clip_type {
            ClipType::Video | ClipType::Image => {
                self.render_media_clip(
                    buffer,
                    clip,
                    providers,
                    frame_idx,
                    is_representative,
                    timings,
                )?;
            }
            ClipType::ColorMatte => {
                self.render_colormatte(buffer, clip, frame_idx, is_representative)?;
            }
            ClipType::Shape => {
                self.render_shape(buffer, clip, frame_idx, is_representative)?;
            }
            ClipType::Text | ClipType::Caption => {
                self.render_text_clip(buffer, clip, frame_idx, is_representative);
            }
            _ => {}
        }
        Ok(())
    }
}
