//! Real local diarization via `speakrs` (pyannote community-1 style pipeline).
//! Native Rust CPU inference: no Python, no ONNX Runtime, no cloud, no
//! network. The ESM/plugin-style `speakrs` pipeline loads verified model
//! files from the local model directory; every id it emits is a stable,
//! deterministic cluster id ("SPEAKER_00" → 0, first-seen order otherwise).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use speakrs::{ExecutionMode, OwnedDiarizationPipeline};

use crate::error::{CaptionError, ErrorCode};
use crate::inference::SpeakerDiarizer;

use super::{SpeakerAttribution, SpeakerMethod, SpeakerTurn};

/// Model files the CPU pipeline requires. Used for capability checks so a
/// missing install degrades instead of guessing.
pub const REQUIRED_MODEL_FILES: [&str; 10] = [
    "segmentation-3.0.safetensors",
    "wespeaker-multimask-tail.safetensors",
    "wespeaker-voxceleb-resnet34.min_num_samples.txt",
    "plda_lda.npy",
    "plda_mean1.npy",
    "plda_mean2.npy",
    "plda_mu.npy",
    "plda_phi.npy",
    "plda_psi.npy",
    "plda_tr.npy",
];

/// True when every file the CPU diarization pipeline needs is present.
#[must_use]
pub fn models_installed(models_dir: &Path) -> bool {
    REQUIRED_MODEL_FILES.iter().all(|f| models_dir.join(f).is_file())
}

/// speakrs-backed diarizer. `OwnedDiarizationPipeline` is `Send` but not
/// `Sync`; the `Mutex` makes the trait object `Sync` while serializing runs.
pub struct SpeakrsDiarizer {
    pipeline: Mutex<OwnedDiarizationPipeline>,
}

impl SpeakrsDiarizer {
    /// Load the verified model directory once per generation job.
    pub fn new(models_dir: &Path) -> Result<Self, CaptionError> {
        let pipeline = OwnedDiarizationPipeline::from_dir(PathBuf::from(models_dir), ExecutionMode::Cpu)
            .map_err(|e| {
                CaptionError::new(ErrorCode::AlignmentFailed, "diarize", format!("speakrs pipeline load failed: {e}"))
            })?;
        Ok(Self { pipeline: Mutex::new(pipeline) })
    }
}

impl SpeakerDiarizer for SpeakrsDiarizer {
    fn diarize(&self, samples: &[f32]) -> Result<SpeakerAttribution, CaptionError> {
        let mut pipeline = self.pipeline.lock().map_err(|_| {
            CaptionError::new(ErrorCode::AlignmentFailed, "diarize", "diarizer lock poisoned")
        })?;
        let result = pipeline.run(samples).map_err(|e| {
            CaptionError::new(ErrorCode::AlignmentFailed, "diarize", format!("diarization failed: {e}"))
        })?;
        Ok(attribution_from_speakrs_segments(&result.segments))
    }
}

/// Map speakrs turns to engine turns. Labels are normalized to stable u32 ids:
/// the numeric suffix when present, otherwise first-seen registry order. The
/// output is sorted by start time so downstream assignment is deterministic.
#[must_use]
pub fn attribution_from_speakrs_segments(segments: &[speakrs::segment::Segment]) -> SpeakerAttribution {
    let mut ids: BTreeMap<String, u32> = BTreeMap::new();
    let mut turns: Vec<SpeakerTurn> = segments
        .iter()
        .map(|segment| {
            let speaker = next_segment_id(&segment.speaker, &mut ids);
            SpeakerTurn { start_s: f64::from(segment.start), end_s: f64::from(segment.end), speaker }
        })
        .collect();
    turns.sort_by(|a, b| a.start_s.total_cmp(&b.start_s).then(a.speaker.cmp(&b.speaker)));
    SpeakerAttribution { method: SpeakerMethod::LocalDiarization, turns }
}

/// "SPEAKER_01" → 1; anything else registers under first-seen order starting
/// at 0 so unknown label shapes stay stable within one run.
fn next_segment_id(label: &str, ids: &mut BTreeMap<String, u32>) -> u32 {
    if let Some(rest) = label.rsplit_once('_').map(|(_, num)| num) {
        if let Ok(n) = rest.parse::<u32>() {
            return n;
        }
    }
    let next = u32::try_from(ids.len()).unwrap_or(u32::MAX);
    *ids.entry(label.to_string()).or_insert(next)
}
