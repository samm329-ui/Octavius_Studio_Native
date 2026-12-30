//! Native deployable promptable segmentation and temporal propagation engine.
//!
//! Orchestrates live neural inference through SAM 2.1 Tiny (vision_encoder, mask_decoder,
//! memory_encoder, memory_attention) with automatic DirectML GPU acceleration and CPU fallback.

use std::path::{Path, PathBuf};
use std::collections::VecDeque;
use std::sync::Arc;

use crate::backend::{
    BackendCapabilities, SegmentationBackend, SegmentationRequest, SegmentationResult,
    TrackStatusReport, TrackingState,
};
use crate::error::{MaskError, MaskResult};
use crate::manifest::ModelManifest;
use crate::matte::{MatteFormat, MatteFrame};
use crate::preprocess::{
    preprocess_image_tensor, slice_and_resample_logits, PreprocessGeometry,
};
use crate::sam2_engine::Sam2Engine;
use crate::source::{PromptPolarity, SelectionPrompt};
use crate::time::MediaTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QualityMode {
    Fast,
    Balanced,
    HighQuality,
}

/// Native promptable segmentation and tracking engine.
#[derive(Clone)]
pub struct NativePromptSegmentationEngine {
    manifest: ModelManifest,
    #[allow(dead_code)]
    quality_mode: QualityMode,
    sam2_engine: Option<Arc<Sam2Engine>>,
    tracking_memory: Arc<std::sync::Mutex<TrackingMemory>>,
}

struct FrameMemory {
    tokens: Vec<f32>,
    position: Vec<f32>,
    pointer: Vec<f32>,
    index: usize,
}

#[derive(Default)]
struct TrackingMemory {
    seed: Option<FrameMemory>,
    recent: VecDeque<FrameMemory>,
    last_pts_us: Option<i64>,
    next_index: usize,
    total_frames: usize,
}

impl NativePromptSegmentationEngine {
    pub fn new(manifest: ModelManifest, quality: QualityMode) -> Self {
        Self { manifest, quality_mode: quality, sam2_engine: None, tracking_memory: Arc::new(std::sync::Mutex::new(TrackingMemory::default())) }
    }

    pub fn with_sam2(manifest: ModelManifest, quality: QualityMode, engine: Arc<Sam2Engine>) -> Self {
        Self { manifest, quality_mode: quality, sam2_engine: Some(engine), tracking_memory: Arc::new(std::sync::Mutex::new(TrackingMemory::default())) }
    }

    pub fn try_load_sam2(bundle_dir: &Path, prefer_gpu: bool) -> MaskResult<Self> {
        let engine = Sam2Engine::load_from_dir(bundle_dir, prefer_gpu)?;
        Ok(Self::with_sam2(ModelManifest::sam2_tiny_video(), QualityMode::HighQuality, Arc::new(engine)))
    }

    pub fn manifest(&self) -> &ModelManifest { &self.manifest }
    pub fn has_live_neural_engine(&self) -> bool { self.sam2_engine.is_some() }

    /// Set the length of this tracking run before seeding its memory bank.
    pub fn set_tracking_frame_count(&self, count: usize) -> MaskResult<()> {
        let mut memory = self.tracking_memory.lock().map_err(|_| MaskError::InvalidMatte("tracking memory poisoned".into()))?;
        *memory = TrackingMemory { total_frames: count, ..Default::default() };
        Ok(())
    }
}

impl Default for NativePromptSegmentationEngine {
    fn default() -> Self {
        let mut candidates = Vec::new();
        if let Some(path) = std::env::var_os("OCTAVIUS_SAM2_BUNDLE") {
            candidates.push(PathBuf::from(path));
        }
        #[cfg(debug_assertions)]
        {
            candidates.push(PathBuf::from("checkpoints/sam2.1-tiny-video-onnx"));
            candidates.push(PathBuf::from("../../checkpoints/sam2.1-tiny-video-onnx"));
        }
        if let Some(dir) = candidates.into_iter().find(|p| p.join("vision_encoder.onnx").exists()) {
            if let Ok(engine) = Self::try_load_sam2(&dir, true) { return engine; }
        }
        Self::new(ModelManifest::sam2_tiny_video(), QualityMode::Balanced)
    }
}

impl SegmentationBackend for NativePromptSegmentationEngine {
    fn backend_id(&self) -> &str {
        if self.sam2_engine.is_some() { "onnx:sam2.1-tiny-video" } else { "analytical:prompt-v1" }
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            supports_point_prompts: true, supports_negative_points: true,
            supports_box_prompts: true, supports_scribble_prompts: false,
            supports_text_prompts: false, supports_temporal_propagation: self.sam2_engine.is_some(),
            supports_gpu_acceleration: self.sam2_engine.as_ref().map_or(false, |e| e.directml_active),
        }
    }

    fn segment_frame(&self, req: &SegmentationRequest) -> MaskResult<SegmentationResult> {
        let (w, h) = (req.width, req.height);
        if w == 0 || h == 0 || req.image_rgba.len() < (w * h * 4) as usize {
            return Err(MaskError::InvalidMatte(format!("Invalid dimensions {}x{}", w, h)));
        }

        if self.sam2_engine.is_some() && (w < 64 || h < 64) {
            return Err(MaskError::UnsupportedOperation("neural segmentation requires at least 64x64 pixels".into()));
        }

        // Live Neural Path (SAM 2.1 Tiny Vision Encoder + Mask Decoder)
        if let Some(ref sam2) = self.sam2_engine {
            if w >= 64 && h >= 64 {
                let geom = PreprocessGeometry::new(w, h)?;
                let pixel_values = preprocess_image_tensor(req.image_rgba, w, h, &geom)?;
                let vision_feats = sam2.encode_image(pixel_values)?;

            let mut points = Vec::new();
            let mut labels = Vec::new();

            for prompt in req.prompts {
                match prompt {
                    SelectionPrompt::Point { position, polarity } => {
                        points.push(geom.map_viewer_to_model(position[0], position[1]));
                        labels.push(if *polarity == PromptPolarity::Positive { 1i32 } else { 0i32 });
                    }
                    SelectionPrompt::Box { bounds, .. } => {
                        points.push(geom.map_viewer_to_model(bounds[0], bounds[1]));
                        labels.push(2i32);
                        points.push(geom.map_viewer_to_model(bounds[0] + bounds[2], bounds[1] + bounds[3]));
                        labels.push(3i32);
                    }
                    _ => {}
                }
            }

            if points.is_empty() {
                return Err(MaskError::InvalidMatte("At least one point or box prompt is required".into()));
            }

            let decoded = sam2.decode_mask(&vision_feats.feats0, &vision_feats.feats1, &vision_feats.feats2_no_mem, &points, &labels)?;
            let alpha = slice_and_resample_logits(&decoded.low_res_mask, &geom)?;
            let (mut min_x, mut min_y, mut max_x, mut max_y, mut active) = (w as f32, h as f32, 0.0f32, 0.0f32, 0usize);
            for y in 0..h {
                for x in 0..w {
                    if alpha[(y * w + x) as usize] > 32 {
                        min_x = min_x.min(x as f32); min_y = min_y.min(y as f32);
                        max_x = max_x.max(x as f32); max_y = max_y.max(y as f32);
                        active += 1;
                    }
                }
            }
            let bounds_norm = if active > 0 { [min_x / w as f32, min_y / h as f32, max_x / w as f32, max_y / h as f32] } else { [0.0, 0.0, 0.0, 0.0] };

            let (tokens, position) = sam2.encode_memory(&vision_feats.feats2, &decoded.high_res_mask, decoded.object_score_logits[0])?;
            let mut memory = self.tracking_memory.lock().map_err(|_| MaskError::InvalidMatte("tracking memory poisoned".into()))?;
            memory.seed = Some(FrameMemory { tokens, position, pointer: decoded.object_pointer, index: 0 });
            memory.recent.clear();
            memory.last_pts_us = Some(req.reference_time.micros());
            memory.next_index = 1;

            return Ok(SegmentationResult {
                matte: MatteFrame { pts: req.reference_time, width: w, height: h, format: MatteFormat::R8Unorm, data: alpha, confidence: decoded.iou },
                confidence: decoded.iou,
                bounds_norm,
            });
            }
        }

        // Analytical fallback when neural checkpoints are not on disk
        self.analytical_segment_fallback(req)
    }

    fn propagate_track(
        &self, prev_matte: &MatteFrame, curr_image_rgba: &[u8], width: u32,
        height: u32, target_pts: MediaTime,
    ) -> MaskResult<(MatteFrame, TrackStatusReport)> {
        let sam2 = self.sam2_engine.as_ref().ok_or_else(|| MaskError::UnsupportedOperation(
            "temporal tracking requires a loaded neural backend".into()))?;
        let pixels = (width as usize).checked_mul(height as usize)
            .ok_or_else(|| MaskError::InvalidMatte("tracking dimensions overflow".into()))?;
        if width < 64 || height < 64 || prev_matte.width != width || prev_matte.height != height
            || prev_matte.data.len() != pixels || curr_image_rgba.len() != pixels.saturating_mul(4) {
            return Err(MaskError::InvalidMatte("tracking frame dimensions do not match".into()));
        }
        let mut memory = self.tracking_memory.lock()
            .map_err(|_| MaskError::InvalidMatte("tracking memory poisoned".into()))?;
        if memory.last_pts_us != Some(prev_matte.pts.micros()) {
            return Err(MaskError::InvalidMatte("tracking seed or previous frame is stale".into()));
        }
        let seed = memory.seed.as_ref()
            .ok_or_else(|| MaskError::InvalidMatte("tracking requires a neural seed".into()))?;
        let index = memory.next_index;
        let geom = PreprocessGeometry::new(width, height)?;
        let features = sam2.encode_image(preprocess_image_tensor(curr_image_rgba, width, height, &geom)?)?;
        // The conditioning frame occupies the first slot. Recent frames are
        // ordered newest first, with unused slots padded from the latest frame.
        let mut slots: Vec<&FrameMemory> = vec![seed];
        slots.extend(memory.recent.iter().rev().take(6));
        let newest = memory.recent.back().unwrap_or(seed);
        while slots.len() < 7 { slots.push(newest); }
        let mut bank = vec![0.0f32; 28736 * 64];
        let mut positions = vec![0.0f32; 28736 * 64];
        for (slot, frame) in slots.iter().enumerate() {
            if frame.tokens.len() != 4096 * 64 || frame.position.len() != 4096 * 64 || frame.pointer.len() != 256 {
                return Err(MaskError::InvalidMatte("invalid SAM2 memory shape".into()));
            }
            let base = slot * 4096 * 64;
            bank[base..base + 4096 * 64].copy_from_slice(&frame.tokens);
            let row = if frame.index == 0 { 6 } else { index.saturating_sub(frame.index).clamp(1, 6) - 1 };
            let temporal = sam2.temporal_position(row);
            for (i, value) in frame.position.iter().enumerate() {
                positions[base + i] = *value + temporal[i % 64];
            }
        }
        let mut pointers: Vec<&FrameMemory> = vec![seed];
        pointers.extend(memory.recent.iter().rev().take(15));
        let last_pointer = memory.recent.back().unwrap_or(seed);
        while pointers.len() < 16 { pointers.push(last_pointer); }
        let denominator = if memory.total_frames == 0 { 15.0 } else { memory.total_frames.clamp(2, 16) as f32 - 1.0 };
        let diffs: Vec<f32> = pointers.iter()
            .map(|frame| index.saturating_sub(frame.index) as f32 / denominator).collect();
        let pointer_pos = sam2.encode_pointer_tpos(&diffs)?;
        if pointer_pos.len() != 16 * 64 {
            return Err(MaskError::InvalidMatte("invalid SAM2 pointer position shape".into()));
        }
        for (slot, frame) in pointers.iter().enumerate() {
            let base = (7 * 4096 + slot * 4) * 64;
            bank[base..base + 256].copy_from_slice(&frame.pointer);
            for part in 0..4 {
                let dst = base + part * 64;
                positions[dst..dst + 64].copy_from_slice(&pointer_pos[slot * 64..(slot + 1) * 64]);
            }
        }
        let conditioned = sam2.memory_attention(&features.feats2_no_mem, &features.vision_pos_embed, &bank, &positions)?;
        let decoded = sam2.decode_mask(&features.feats0, &features.feats1, &conditioned, &[[0.0, 0.0]], &[-1])?;
        let mut alpha = slice_and_resample_logits(&decoded.low_res_mask, &geom)?;
        let active = alpha.iter().any(|&a| a > 32);
        let (state, confidence) = if decoded.object_score_logits[0] <= 0.0 || !active {
            alpha.fill(0);
            (TrackingState::Lost, 0.0)
        } else if decoded.iou < 0.25 {
            (TrackingState::Occluded, decoded.iou)
        } else if decoded.iou < 0.5 {
            (TrackingState::NeedsReview, decoded.iou)
        } else {
            (TrackingState::Tracking, decoded.iou)
        };
        let (tokens, position) = sam2.encode_memory_with_mode(
            &features.feats2, &decoded.high_res_mask, decoded.object_score_logits[0], false)?;
        memory.recent.push_back(FrameMemory { tokens, position, pointer: decoded.object_pointer, index });
        while memory.recent.len() > 15 { memory.recent.pop_front(); }
        memory.last_pts_us = Some(target_pts.micros());
        memory.next_index += 1;
        let matte = MatteFrame { pts: target_pts, width, height, format: MatteFormat::R8Unorm, data: alpha, confidence };
        let report = TrackStatusReport { state, confidence, frame_idx: index as u64, pts: target_pts, diagnostics: None };
        Ok((matte, report))
    }

}

impl NativePromptSegmentationEngine {
    fn analytical_segment_fallback(&self, req: &SegmentationRequest) -> MaskResult<SegmentationResult> {
        let (w, h) = (req.width as usize, req.height as usize);
        let mut pos = Vec::new();
        let mut neg = Vec::new();
        for prompt in req.prompts {
            if let SelectionPrompt::Point { position, polarity } = prompt {
                let p = (position[0] * w as f32, position[1] * h as f32);
                if *polarity == PromptPolarity::Positive { pos.push(p); } else { neg.push(p); }
            }
        }
        if pos.is_empty() { pos.push((w as f32 * 0.5, h as f32 * 0.5)); }

        // Sample foreground colors around positive prompts
        let mut fg_colors: Vec<[f32; 3]> = Vec::new();
        for &(px, py) in &pos {
            let (ix, iy) = (px.clamp(0.0, (w - 1) as f32) as usize, py.clamp(0.0, (h - 1) as f32) as usize);
            let idx = (iy * w + ix) * 4;
            if idx + 2 < req.image_rgba.len() {
                fg_colors.push([req.image_rgba[idx] as f32, req.image_rgba[idx + 1] as f32, req.image_rgba[idx + 2] as f32]);
            }
        }
        // Sample background colors around negative prompts or corners
        let mut bg_colors: Vec<[f32; 3]> = Vec::new();
        for &(nx, ny) in &neg {
            let (ix, iy) = (nx.clamp(0.0, (w - 1) as f32) as usize, ny.clamp(0.0, (h - 1) as f32) as usize);
            let idx = (iy * w + ix) * 4;
            if idx + 2 < req.image_rgba.len() {
                bg_colors.push([req.image_rgba[idx] as f32, req.image_rgba[idx + 1] as f32, req.image_rgba[idx + 2] as f32]);
            }
        }
        if bg_colors.is_empty() && req.image_rgba.len() >= w * h * 4 {
            for &(cx, cy) in &[(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
                let idx = (cy * w + cx) * 4;
                bg_colors.push([req.image_rgba[idx] as f32, req.image_rgba[idx + 1] as f32, req.image_rgba[idx + 2] as f32]);
            }
        }

        let radius = (w.min(h) as f32 * 0.22).clamp(40.0, 240.0);
        let two_s2 = 2.0 * radius * radius;
        let mut data = vec![0u8; w * h];

        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f32, y as f32);
                let p_aff = pos.iter().map(|&(px, py)| (-((fx - px).powi(2) + (fy - py).powi(2)) / two_s2).exp()).fold(0.0f32, f32::max);
                let n_aff = neg.iter().map(|&(nx, ny)| (-((fx - nx).powi(2) + (fy - ny).powi(2)) / (two_s2 * 0.5)).exp()).fold(0.0f32, f32::max);

                let color_score = if !fg_colors.is_empty() && req.image_rgba.len() >= (y * w + x + 1) * 4 {
                    let idx = (y * w + x) * 4;
                    let (pr, pg, pb) = (req.image_rgba[idx] as f32, req.image_rgba[idx + 1] as f32, req.image_rgba[idx + 2] as f32);
                    let min_d_fg = fg_colors.iter().map(|c| ((c[0] - pr).powi(2) + (c[1] - pg).powi(2) + (c[2] - pb).powi(2)).sqrt()).fold(f32::INFINITY, f32::min);
                    let min_d_bg = bg_colors.iter().map(|c| ((c[0] - pr).powi(2) + (c[1] - pg).powi(2) + (c[2] - pb).powi(2)).sqrt()).fold(f32::INFINITY, f32::min);
                    let sum = min_d_fg + min_d_bg;
                    if sum < 1.0 { 0.5 } else { (min_d_bg / sum).clamp(0.0, 1.0) }
                } else { 0.5 };

                let score = (p_aff * 0.85 + (color_score - 0.5) * 0.30 - n_aff * 1.5).clamp(0.0, 1.0);
                if score > 0.18 {
                    let alpha = ((score - 0.18) / 0.82 * 255.0).clamp(0.0, 255.0) as u8;
                    data[y * w + x] = alpha;
                }
            }
        }

        let norm_seeds: Vec<[f32; 2]> = pos.iter().map(|&(px, py)| [px / w as f32, py / h as f32]).collect();
        crate::geometry::select_connected_foreground(&mut data, req.width, req.height, &norm_seeds);

        let (mut min_x, mut min_y, mut max_x, mut max_y, mut active) = (w as f32, h as f32, 0.0f32, 0.0f32, 0usize);
        for y in 0..h {
            for x in 0..w {
                if data[y * w + x] > 32 {
                    min_x = min_x.min(x as f32); min_y = min_y.min(y as f32);
                    max_x = max_x.max(x as f32); max_y = max_y.max(y as f32);
                    active += 1;
                }
            }
        }

        let bounds_norm = if active > 0 {
            [min_x / w as f32, min_y / h as f32, max_x / w as f32, max_y / h as f32]
        } else { [0.0, 0.0, 1.0, 1.0] };

        Ok(SegmentationResult {
            matte: MatteFrame { pts: req.reference_time, width: req.width, height: req.height, format: MatteFormat::R8Unorm, data, confidence: 0.88 },
            confidence: 0.88,
            bounds_norm,
        })
    }

}
