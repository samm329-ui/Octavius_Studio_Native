//! Caption word type and timing provenance.
//! Extracted from `types.rs` to keep both modules within the 320-line limit.

use serde::{Deserialize, Serialize};

/// How a word's time boundaries were obtained. Downstream systems MUST be
/// able to distinguish measured timing from an estimate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlignmentMethod {
    /// Boundaries came from real Whisper token timestamps.
    WhisperToken,
    /// Boundaries came from acoustic forced alignment (reserved, not linked).
    ForcedAlignment,
    /// Boundaries were evenly interpolated inside a known text window.
    Interpolated,
}

impl Default for AlignmentMethod {
    fn default() -> Self {
        // Backward compatibility: historical projects contained interpolated
        // timing only. Missing field => Interpolated, never "acoustic".
        Self::Interpolated
    }
}

impl AlignmentMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WhisperToken => "whisper_token",
            Self::ForcedAlignment => "forced_alignment",
            Self::Interpolated => "interpolated",
        }
    }
}

/// A single caption word with its timing and timing provenance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub word: String,
    pub start: f64,
    pub end: f64,
    /// Legacy quality score. Kept for schema compatibility; the evidence-based
    /// timing confidence lives in `timing_confidence`.
    pub score: f64,
    #[serde(default)]
    pub is_power: bool,
    #[serde(default)]
    pub alignment: AlignmentMethod,
    /// `None` means no inference evidence was available. Never default to 1.0.
    #[serde(default)]
    pub timing_confidence: Option<f32>,
    /// Stable 0-based speaker cluster id. `None` = no speaker evidence.
    /// Owned exclusively by `crate::speakers`.
    #[serde(default)]
    pub speaker: Option<u32>,
    /// Word window is materially covered by a second speaker's turn.
    /// Owned exclusively by `crate::speakers`.
    #[serde(default)]
    pub speaker_overlap: bool,
}

impl Word {
    pub fn new(word: impl Into<String>, start: f64, end: f64, score: f64) -> Self {
        Self {
            word: word.into(),
            start,
            end,
            score,
            is_power: false,
            alignment: AlignmentMethod::Interpolated,
            timing_confidence: None,
            speaker: None,
            speaker_overlap: false,
        }
    }

    /// A word with measured timing evidence.
    pub fn measured(
        word: impl Into<String>,
        start: f64,
        end: f64,
        confidence: Option<f32>,
    ) -> Self {
        Self {
            word: word.into(),
            start,
            end,
            score: confidence.unwrap_or(0.0) as f64,
            is_power: false,
            alignment: AlignmentMethod::WhisperToken,
            timing_confidence: confidence,
            speaker: None,
            speaker_overlap: false,
        }
    }

    #[must_use]
    pub fn is_acoustic(&self) -> bool {
        matches!(self.alignment, AlignmentMethod::WhisperToken | AlignmentMethod::ForcedAlignment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_word_defaults_to_interpolated_without_confidence() {
        let word = Word::new("hello", 0.0, 0.5, 0.9);
        assert_eq!(word.alignment, AlignmentMethod::Interpolated);
        assert_eq!(word.timing_confidence, None);
        assert!(!word.is_acoustic());
    }

    #[test]
    fn measured_word_never_claims_missing_confidence() {
        let word = Word::measured("hello", 0.0, 0.5, None);
        assert!(word.is_acoustic());
        assert_eq!(word.timing_confidence, None);
    }

    #[test]
    fn serde_defaults_preserve_old_projects() {
        let json = r#"{"word":"hello","start":0.0,"end":0.5,"score":0.9}"#;
        let word: Word = serde_json::from_str(json).unwrap();
        assert_eq!(word.alignment, AlignmentMethod::Interpolated);
        assert_eq!(word.timing_confidence, None);
    }
}
