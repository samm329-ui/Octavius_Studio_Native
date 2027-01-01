//! Alignment quality validation (source `alignment_validator.py`).
//! Timing validation is mandatory before publication. Confidence scoring is separate.

use crate::config::PipelineConfig;
use crate::types::{AdaptiveThresholds, Segment};
use crate::error::{CaptionError, ErrorCode};

pub fn validate_timing(segments: &[Segment], duration: f64) -> Result<(), CaptionError> {
    let invalid = |message: &str| CaptionError::new(ErrorCode::AlignmentFailed, "timing", message);
    if !duration.is_finite() || duration < 0.0 {
        return Err(invalid("invalid source duration"));
    }
    let mut previous_segment_end = 0.0;
    for segment in segments {
        if !segment.start.is_finite() || !segment.end.is_finite()
            || segment.start < previous_segment_end || segment.end <= segment.start
            || segment.end > duration {
            return Err(invalid("invalid segment bounds or source duration exceeded"));
        }
        if !segment.text.trim().is_empty() && segment.words.is_empty() {
            return Err(invalid("segment has no timed words"));
        }
        let mut previous_end = segment.start;
        for word in &segment.words {
            if !word.start.is_finite() || !word.end.is_finite()
                || word.start < previous_end || word.end <= word.start
                || word.end > segment.end || !(0.0..=1.0).contains(&word.score)
                || word.timing_confidence.is_some_and(|p| !p.is_finite() || !(0.0..=1.0).contains(&p)) {
                return Err(invalid("invalid word bounds, ordering, or confidence"));
            }
            previous_end = word.end;
        }
        previous_segment_end = segment.end;
    }
    Ok(())
}

pub fn validate_alignment(
    segments: &[Segment],
    thresholds: &AdaptiveThresholds,
    cfg: &PipelineConfig,
) -> bool {
    if segments.is_empty() { return false; }
    let scores: Vec<f64> = segments.iter()
        .flat_map(|s| s.words.iter().map(|w| w.score))
        .collect();
    if scores.is_empty() { return false; }
    let avg = scores.iter().sum::<f64>() / scores.len() as f64;
    let low = scores.iter().filter(|s| **s < cfg.values.align_word_threshold).count();
    let ratio = low as f64 / scores.len() as f64;
    avg >= thresholds.align_avg && ratio <= cfg.values.align_low_ratio_max
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Word;

    fn cfg() -> PipelineConfig { PipelineConfig::default() }
    fn th() -> AdaptiveThresholds { AdaptiveThresholds { dual_score: 0.8, align_avg: 0.65, confidence: 0.5 } }
    fn seg(scores: &[f64]) -> Segment {
        Segment {
            text: "x".into(), start: 0.0, end: 1.0, speaker: None,
            words: scores.iter().map(|s| Word::new("x", 0.0, 0.1, *s)).collect(),
        }
    }

    #[test]
    fn t048_validate_pass() {
        assert!(validate_alignment(&[seg(&[0.9, 0.8, 0.7])], &th(), &cfg()));
    }

    #[test]
    fn t049_validate_low_avg() {
        assert!(!validate_alignment(&[seg(&[0.3, 0.3])], &th(), &cfg()));
    }

    #[test]
    fn t050_validate_low_ratio() {
        assert!(!validate_alignment(&[seg(&[0.9, 0.9, 0.9, 0.9, 0.4, 0.4])], &th(), &cfg()));
    }

    #[test]
    fn t051_validate_empty() {
        assert!(!validate_alignment(&[], &th(), &cfg()));
    }

    #[test]
    fn t052_validate_no_word_scores() {
        assert!(!validate_alignment(&[seg(&[])], &th(), &cfg()));
    }

    #[test]
    fn rejects_invalid_timing_and_source_overrun() {
        let good = Segment { text: "a b".into(), start: 0.0, end: 1.0, speaker: None,
            words: vec![Word::new("a", 0.0, 0.4, 0.9), Word::new("b", 0.5, 1.0, 0.9)] };
        assert!(validate_timing(&[good.clone()], 1.0).is_ok());
        assert!(validate_timing(&[good.clone()], 0.9).is_err());
        for (start, end) in [(f64::NAN, 1.0), (0.5, f64::INFINITY), (0.5, 0.5),
            (0.3, 0.8), (0.5, 1.1), (-0.1, 0.8)] {
            let mut bad = good.clone();
            bad.words[1].start = start;
            bad.words[1].end = end;
            assert!(validate_timing(&[bad], 1.0).is_err());
        }
        assert!(validate_timing(&[good], f64::NAN).is_err());
    }
}
