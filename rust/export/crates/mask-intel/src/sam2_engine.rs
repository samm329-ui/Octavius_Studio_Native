//! High-performance SAM 2.1 Tiny video neural inference engine.
//!
//! Orchestrates the verified 5-graph pipeline (vision_encoder, mask_decoder,
//! memory_encoder, memory_attention, pointer_tpos) with DirectML and CPU fallback.

use std::path::Path;
use std::sync::Arc;

use ort::{SessionOutputs, Tensor};

use crate::error::{MaskError, MaskResult};
use crate::ort_sys::{map_ort_err, NativeOrtSession, OrtContext};

pub struct VisionFeatures {
    pub feats0: Vec<f32>,           // [1, 32, 256, 256] = 2,097,152 f32
    pub feats1: Vec<f32>,           // [1, 64, 128, 128] = 1,048,576 f32
    pub feats2: Vec<f32>,           // [1, 256, 64, 64] = 1,048,576 f32
    pub feats2_no_mem: Vec<f32>,    // [1, 256, 64, 64]
    pub vision_pos_embed: Vec<f32>, // [1, 256, 64, 64]
}

pub struct DecodedMask {
    pub high_res_mask: Vec<f32>,   // [1, 1, 1024, 1024] = 1,048,576 f32
    pub low_res_mask: Vec<f32>,    // [1, 1, 256, 256] = 65,536 f32
    pub iou: f32,
    pub object_score_logits: [f32; 1],
    pub object_pointer: Vec<f32>,  // [1, 1, 256]
}

pub struct Sam2Engine {
    vision_encoder: NativeOrtSession,
    mask_decoder: NativeOrtSession,
    memory_encoder: NativeOrtSession,
    memory_attention: NativeOrtSession,
    pointer_tpos: NativeOrtSession,
    _ctx: Arc<OrtContext>,
    temporal_positions: [[f32; 64]; 7],
    pub directml_active: bool,
}

fn extract_f32_vec(outputs: &SessionOutputs<'_>, name: &str) -> MaskResult<Vec<f32>> {
    let (_, slice) = outputs
        .get(name)
        .ok_or_else(|| MaskError::InvalidMatte(format!("Missing ONNX output tensor '{name}'")))?
        .try_extract_raw_tensor::<f32>()
        .map_err(map_ort_err)?;
    Ok(slice.to_vec())
}

impl Sam2Engine {
    pub fn load_from_dir(bundle_dir: &Path, prefer_gpu: bool) -> MaskResult<Self> {
        use crate::manifest::{ModelInstallState, ModelPackManager, Sam2VideoBundleManifest};
        let manifest = Sam2VideoBundleManifest::sam2_1_tiny();
        for (artifact, state) in ModelPackManager::new(bundle_dir).check_bundle(&manifest) {
            if state != ModelInstallState::Ready {
                return Err(MaskError::InvalidMatte(format!("unverified SAM2 artifact {}: {state:?}", artifact.file_name)));
            }
        }
        let constants = std::fs::read(bundle_dir.join("constants.json")).map_err(MaskError::Io)?;
        let constants: serde_json::Value = serde_json::from_slice(&constants)
            .map_err(|e| MaskError::InvalidMatte(format!("invalid SAM2 constants: {e}")))?;
        let rows: Vec<Vec<f32>> = serde_json::from_value(
            constants["memory_temporal_positional_encoding"].clone())
            .map_err(|e| MaskError::InvalidMatte(format!("invalid SAM2 temporal positions: {e}")))?;
        let rows: Vec<[f32; 64]> = rows.into_iter().map(|row| row.try_into()
            .map_err(|_| MaskError::InvalidMatte("invalid SAM2 temporal position width".into())))
            .collect::<MaskResult<_>>()?;
        let temporal_positions: [[f32; 64]; 7] = rows.try_into()
            .map_err(|_| MaskError::InvalidMatte("invalid SAM2 temporal position count".into()))?;
        let ctx = OrtContext::load()?;
        let (vision_encoder, dml0) = ctx.create_session(&bundle_dir.join("vision_encoder.onnx"), prefer_gpu)?;
        let (mask_decoder, dml1) = ctx.create_session(&bundle_dir.join("mask_decoder.onnx"), prefer_gpu)?;
        let (memory_encoder, dml2) = ctx.create_session(&bundle_dir.join("memory_encoder.onnx"), prefer_gpu)?;
        let (memory_attention, dml3) = ctx.create_session(&bundle_dir.join("memory_attention.onnx"), prefer_gpu)?;
        let (pointer_tpos, dml4) = ctx.create_session(&bundle_dir.join("pointer_tpos.onnx"), prefer_gpu)?;

        let directml_active = dml0 && dml1 && dml2 && dml3 && dml4;

        Ok(Self {
            vision_encoder,
            mask_decoder,
            memory_encoder,
            memory_attention,
            pointer_tpos,
            _ctx: ctx,
            temporal_positions,
            directml_active,
        })
    }

    pub fn temporal_position(&self, row: usize) -> &[f32; 64] {
        &self.temporal_positions[row]
    }

    /// Encode normalized 1024x1024 image tensor [1, 3, 1024, 1024].
    pub fn encode_image(&self, pixel_values: Vec<f32>) -> MaskResult<VisionFeatures> {
        if pixel_values.len() != 3 * 1024 * 1024 {
            return Err(MaskError::InvalidMatte("pixel_values must be 3x1024x1024".into()));
        }

        let in_val = Tensor::from_array(([1usize, 3, 1024, 1024], pixel_values)).map_err(map_ort_err)?;
        let outputs = self
            .vision_encoder
            .session
            .run(ort::inputs!["pixel_values" => in_val].map_err(map_ort_err)?)
            .map_err(map_ort_err)?;

        Ok(VisionFeatures {
            feats0: extract_f32_vec(&outputs, "feats0")?,
            feats1: extract_f32_vec(&outputs, "feats1")?,
            feats2: extract_f32_vec(&outputs, "feats2")?,
            feats2_no_mem: extract_f32_vec(&outputs, "feats2_no_mem")?,
            vision_pos_embed: extract_f32_vec(&outputs, "vision_pos_embed")?,
        })
    }

    /// Decode mask from prompt points (positive = 1, negative = 0) and conditioning features.
    pub fn decode_mask(
        &self,
        feats0: &[f32],
        feats1: &[f32],
        feats2_cond: &[f32],
        points: &[[f32; 2]],
        labels: &[i32],
    ) -> MaskResult<DecodedMask> {
        let n = points.len();
        if n == 0 || n != labels.len() {
            return Err(MaskError::InvalidMatte("Points and labels count mismatch".into()));
        }

        let mut pts_flat = Vec::with_capacity(n * 2);
        for p in points {
            pts_flat.push(p[0]);
            pts_flat.push(p[1]);
        }

        let val_f0 = Tensor::from_array(([1usize, 32, 256, 256], feats0.to_vec())).map_err(map_ort_err)?;
        let val_f1 = Tensor::from_array(([1usize, 64, 128, 128], feats1.to_vec())).map_err(map_ort_err)?;
        let val_f2 = Tensor::from_array(([1usize, 256, 64, 64], feats2_cond.to_vec())).map_err(map_ort_err)?;
        let val_pts = Tensor::from_array(([1usize, 1, n, 2], pts_flat)).map_err(map_ort_err)?;
        let val_lbls = Tensor::from_array(([1usize, 1, n], labels.to_vec())).map_err(map_ort_err)?;

        let outputs = self
            .mask_decoder
            .session
            .run(
                ort::inputs![
                    "feats0" => val_f0,
                    "feats1" => val_f1,
                    "feats2_cond" => val_f2,
                    "input_points" => val_pts,
                    "input_labels" => val_lbls,
                ]
                .map_err(map_ort_err)?,
            )
            .map_err(map_ort_err)?;

        let low_res = extract_f32_vec(&outputs, "low_res_mask")?;
        let high_res = extract_f32_vec(&outputs, "high_res_mask")?;
        let iou_vec = extract_f32_vec(&outputs, "iou")?;
        let score_vec = extract_f32_vec(&outputs, "object_score_logits")?;
        let object_pointer = extract_f32_vec(&outputs, "object_pointer")?;

        let iou = *iou_vec
            .first()
            .ok_or_else(|| MaskError::InvalidMatte("Empty 'iou' output tensor".into()))?;
        let score = *score_vec
            .first()
            .ok_or_else(|| MaskError::InvalidMatte("Empty 'object_score_logits' output tensor".into()))?;

        Ok(DecodedMask {
            high_res_mask: high_res,
            low_res_mask: low_res,
            iou,
            object_score_logits: [score],
            object_pointer,
        })
    }

    /// Encode temporal memory features from reference high-res mask.
    pub fn encode_memory(
        &self,
        feats2: &[f32],
        high_res_mask: &[f32],
        score_logits: f32,
    ) -> MaskResult<(Vec<f32>, Vec<f32>)> {
        self.encode_memory_with_mode(feats2, high_res_mask, score_logits, true)
    }

    pub fn encode_memory_with_mode(
        &self, feats2: &[f32], high_res_mask: &[f32], score_logits: f32, binarize: bool,
    ) -> MaskResult<(Vec<f32>, Vec<f32>)> {
        let val_f2 = Tensor::from_array(([1usize, 256, 64, 64], feats2.to_vec())).map_err(map_ort_err)?;
        let val_mask =
            Tensor::from_array(([1usize, 1, 1024, 1024], high_res_mask.to_vec())).map_err(map_ort_err)?;
        let val_score = Tensor::from_array(([1usize, 1], vec![score_logits])).map_err(map_ort_err)?;
        let val_bin = Tensor::from_array((Vec::<usize>::new(), vec![if binarize { 1.0f32 } else { 0.0f32 }])).map_err(map_ort_err)?;

        let outputs = self
            .memory_encoder
            .session
            .run(
                ort::inputs![
                    "feats2" => val_f2,
                    "high_res_mask" => val_mask,
                    "object_score_logits" => val_score,
                    "binarize" => val_bin,
                ]
                .map_err(map_ort_err)?,
            )
            .map_err(map_ort_err)?;

        let mem_tokens = extract_f32_vec(&outputs, "memory_tokens")?;
        let mem_pos = extract_f32_vec(&outputs, "memory_pos")?;
        Ok((mem_tokens, mem_pos))
    }

    /// Cross-attend current frame features against recurrent memory bank.
    pub fn memory_attention(
        &self,
        curr_feats_no_mem: &[f32],
        curr_pos_embed: &[f32],
        bank_memory: &[f32],
        bank_pos: &[f32],
    ) -> MaskResult<Vec<f32>> {
        let mem_len = bank_memory.len() / 64;
        if curr_feats_no_mem.len() != 4096 * 256 || curr_pos_embed.len() != 4096 * 256
            || bank_memory.len() != 28736 * 64 || bank_pos.len() != bank_memory.len() {
            return Err(MaskError::InvalidMatte("invalid SAM2 attention tensor shape".into()));
        }
        // Transpose [1, 256, 64, 64] (C=256, T=4096) -> [4096, 1, 256] (T=4096, C=256)
        let mut f_curr = vec![0.0f32; 4096 * 256];
        for t in 0..4096 {
            for c in 0..256 {
                f_curr[t * 256 + c] = curr_feats_no_mem[c * 4096 + t];
            }
        }

        let val_f = Tensor::from_array(([4096usize, 1, 256], f_curr)).map_err(map_ort_err)?;
        let mut f_pos = vec![0.0f32; 4096 * 256];
        for t in 0..4096 {
            for c in 0..256 { f_pos[t * 256 + c] = curr_pos_embed[c * 4096 + t]; }
        }
        let val_p = Tensor::from_array(([4096usize, 1, 256], f_pos)).map_err(map_ort_err)?;
        let val_mem = Tensor::from_array(([mem_len, 1, 64], bank_memory.to_vec())).map_err(map_ort_err)?;
        let val_mpos = Tensor::from_array(([mem_len, 1, 64], bank_pos.to_vec())).map_err(map_ort_err)?;

        let outputs = self
            .memory_attention
            .session
            .run(
                ort::inputs![
                    "current_vision_features" => val_f,
                    "current_vision_position_embeddings" => val_p,
                    "memory" => val_mem,
                    "memory_pos" => val_mpos,
                ]
                .map_err(map_ort_err)?,
            )
            .map_err(map_ort_err)?;

        let cond_raw = extract_f32_vec(&outputs, "conditioned_feats")?;
        if cond_raw.len() < 4096 * 256 {
            return Err(MaskError::InvalidMatte(format!(
                "conditioned_feats too short: {} < {}",
                cond_raw.len(),
                4096 * 256
            )));
        }

        // The exported graph already returns [1, 256, 64, 64] in channel-first order.
        Ok(cond_raw)
    }

    /// Generate temporal positional encodings for object pointers.
    pub fn encode_pointer_tpos(&self, normalized_diffs: &[f32]) -> MaskResult<Vec<f32>> {
        let n = normalized_diffs.len();
        let val_in = Tensor::from_array(([n], normalized_diffs.to_vec())).map_err(map_ort_err)?;
        let outputs = self
            .pointer_tpos
            .session
            .run(ort::inputs!["normalized_diffs" => val_in].map_err(map_ort_err)?)
            .map_err(map_ort_err)?;

        extract_f32_vec(&outputs, "pointer_pos")
    }
}
