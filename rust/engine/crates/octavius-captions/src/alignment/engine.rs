//! Word alignment. Source used WhisperX; target uses whisper.cpp word
//! timestamps when available and this deterministic bounded fallback otherwise
//! (source `aligner.py` precomputed-bounds and even-distribution paths).

use crate::error::{CaptionError, ErrorCode};
use crate::types::{Segment, TimedText, Word};

fn round3(v: f64) -> f64 { (v * 1000.0).round() / 1000.0 }

/// Deterministic word timing inside known token windows (source dict-token path).
pub fn align_text(tokens: &[TimedText], duration: f64) -> Vec<Segment> {
    if tokens.is_empty() { return Vec::new(); }
    let mut out = Vec::with_capacity(tokens.len());
    for t in tokens {
        let start = round3(t.start);
        let end = round3(t.end).min(duration);
        let raw_words: Vec<&str> = t.text.split_whitespace().collect();
        let words = if raw_words.is_empty() {
            Vec::new()
        } else {
            let step = (end - start) / raw_words.len() as f64;
            raw_words.iter().enumerate().map(|(i, w)| {
                let s = round3(start + i as f64 * step);
                let e = if i + 1 == raw_words.len() { end } else { round3(start + (i + 1) as f64 * step) };
                Word::new(*w, s, e, 1.0)
            }).collect()
        };
        out.push(Segment { text: t.text.clone(), start, end, words, speaker: None });
    }
    out
}

/// Source plain-token path: distribute the full duration evenly.
pub fn align_plain_tokens(tokens: &[String], duration: f64) -> Vec<Segment> {
    if tokens.is_empty() { return Vec::new(); }
    let step = duration / tokens.len() as f64;
    tokens.iter().enumerate().map(|(i, text)| {
        let start = round3(i as f64 * step);
        let end = round3(((i + 1) as f64 * step).min(duration));
        let mut seg = align_text(&[TimedText { text: text.clone(), start, end }], duration);
        if let Some(s) = seg.first_mut() { s.start = start; s.end = end; }
        seg.pop().unwrap_or(Segment { text: text.clone(), start, end, words: Vec::new(), speaker: None })
    }).collect()
}

/// Engine-backed alignment with typed error propagation (B: fatal alignment error).
pub fn align_text_checked<F>(
    tokens: &[TimedText],
    duration: f64,
    engine: F,
) -> Result<Vec<Segment>, CaptionError>
where
    F: Fn(&[TimedText], f64) -> Result<Vec<Segment>, CaptionError>,
{
    if tokens.is_empty() { return Ok(Vec::new()); }
    engine(tokens, duration).map_err(|e| {
        CaptionError::new(ErrorCode::AlignmentFailed, "align", e.message).with_source(e.stage)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tt(text: &str, start: f64, end: f64) -> TimedText {
        TimedText { text: text.into(), start, end }
    }

    #[test]
    fn t110_align_dict_tokens_preserve_bounds() {
        let out = align_text(&[tt("hello world", 1.23456, 2.34567)], 10.0);
        assert_eq!(out[0].start, 1.235);
        assert_eq!(out[0].end, 2.346);
        assert_eq!(out[0].words.len(), 2);
    }

    #[test]
    fn t111_align_plain_tokens_even_distribution() {
        let out = align_plain_tokens(&["a".into(), "b".into(), "c".into()], 9.0);
        assert_eq!(out.iter().map(|s| s.start).collect::<Vec<_>>(), vec![0.0, 3.0, 6.0]);
        assert_eq!(out.iter().map(|s| s.end).collect::<Vec<_>>(), vec![3.0, 6.0, 9.0]);
    }

    #[test]
    fn t112_align_empty_tokens() {
        assert!(align_text(&[], 10.0).is_empty());
        assert!(align_plain_tokens(&[], 10.0).is_empty());
    }

    #[test]
    fn t113_align_word_scores_present() {
        let out = align_text(&[tt("one two three", 0.0, 3.0)], 3.0);
        assert!(out[0].words.iter().all(|w| (0.0..=1.0).contains(&w.score)));
    }

    #[test]
    fn t114_align_engine_error_propagates() {
        let err = align_text_checked(&[tt("x", 0.0, 1.0)], 1.0, |_, _| {
            Err(CaptionError::new(ErrorCode::AlignmentFailed, "engine", "boom"))
        }).unwrap_err();
        assert_eq!(err.code, ErrorCode::AlignmentFailed);
        assert_eq!(err.stage, "align");
    }
}
