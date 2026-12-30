//! Typed mapping from `PipelineResult.segments` to editor caption-layer data.
//! Data mapping only: no project mutation, no SRT/VTT, no export (D-11).

use serde::Serialize;

use crate::error::CaptionError;
use crate::types::{AlignmentMethod, PipelineResult, Segment};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CaptionLayerWord {
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub score: f64,
    pub bold: bool,
    /// Downstream must know whether these boundaries were measured.
    pub alignment: AlignmentMethod,
    pub timing_confidence: Option<f32>,
    /// Stable 0-based speaker id; `None` = no diarization evidence.
    pub speaker: Option<u32>,
    /// Word is materially covered by a second speaker's turn.
    pub speaker_overlap: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CaptionLayer {
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub words: Vec<CaptionLayerWord>,
    /// Majority word-speaker id; `None` = no diarization evidence.
    pub speaker: Option<u32>,
}

impl From<&Segment> for CaptionLayer {
    fn from(seg: &Segment) -> Self {
        Self {
            text: seg.text.clone(),
            start: seg.start,
            end: seg.end,
            words: seg.words.iter().map(|w| CaptionLayerWord {
                text: w.word.clone(),
                start: w.start,
                end: w.end,
                score: w.score,
                bold: w.is_power,
                alignment: w.alignment,
                timing_confidence: w.timing_confidence,
                speaker: w.speaker,
                speaker_overlap: w.speaker_overlap,
            }).collect(),
            speaker: seg.speaker,
        }
    }
}

pub fn segments_to_caption_layers(result: &PipelineResult) -> Vec<CaptionLayer> {
    result.segments.iter().map(CaptionLayer::from).collect()
}

/// Fail-closed check before the editor publishes caption layers.
pub fn validate_layers(layers: &[CaptionLayer]) -> Result<(), CaptionError> {
    validate_layers_with_duration(layers, f64::MAX)
}

/// Publication boundary with the actual decoded source duration.
pub fn validate_layers_with_duration(layers: &[CaptionLayer], duration: f64) -> Result<(), CaptionError> {
    let segments: Vec<Segment> = layers.iter().map(|layer| Segment {
        text: layer.text.clone(), start: layer.start, end: layer.end, speaker: layer.speaker,
        words: layer.words.iter().map(|w| crate::types::Word {
            word: w.text.clone(), start: w.start, end: w.end, score: w.score,
            is_power: w.bold, alignment: w.alignment, timing_confidence: w.timing_confidence,
            speaker: w.speaker, speaker_overlap: w.speaker_overlap,
        }).collect(),
    }).collect();
    crate::alignment::validate::validate_timing(&segments, duration)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{PipelineMetrics, Word};
    use crate::error::ErrorCode;

    fn result() -> PipelineResult {
        PipelineResult::success(
            vec![Segment {
                text: "Hello world".into(), start: 0.0, end: 2.0, speaker: None,
                words: vec![
                    Word::new("Hello", 0.0, 1.0, 0.9),
                    Word {
                        word: "world".into(), start: 1.1, end: 2.0, score: 0.8, is_power: true,
                        alignment: AlignmentMethod::WhisperToken, timing_confidence: Some(0.94),
                        speaker: None, speaker_overlap: false,
                    },
                ],
            }],
            PipelineMetrics::default(), 2.0,
        )
    }

    #[test]
    fn t147_adapter_segments_to_caption_layers() {
        let layers = segments_to_caption_layers(&result());
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].words.len(), 2);
    }

    #[test]
    fn t148_adapter_is_power_maps_to_bold() {
        let layers = segments_to_caption_layers(&result());
        assert!(!layers[0].words[0].bold);
        assert!(layers[0].words[1].bold);
    }

    #[test]
    fn t149_adapter_timings_preserved() {
        let r = result();
        let layers = segments_to_caption_layers(&r);
        for (a, b) in r.segments[0].words.iter().zip(&layers[0].words) {
            assert_eq!(a.start, b.start);
            assert_eq!(a.end, b.end);
        }
        assert!(validate_layers(&layers).is_ok());
    }

    #[test]
    fn t150_adapter_no_srt_emitted() {
        let layers = segments_to_caption_layers(&result());
        let s = serde_json::to_string(&layers).unwrap();
        assert!(!s.contains("srt"));
        assert!(!s.contains("vtt"));
        let mut bad = layers;
        bad[0].words[1].start = 0.5; // overlap with previous word
        assert_eq!(validate_layers(&bad).unwrap_err().code, ErrorCode::AlignmentFailed);
    }
}
