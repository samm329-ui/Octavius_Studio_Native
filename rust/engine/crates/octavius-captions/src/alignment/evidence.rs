//! Whisper token timing evidence → word-level timing.
//!
//! This module never invents acoustic timing. If a token has no usable t0/t1,
//! the resulting word is explicitly marked `Interpolated` with `None`
//! confidence. Measured and estimated boundaries are never conflated.

use crate::types::{Segment, TimedText, Word};

/// A neutral token record. The whisper.cpp adapter converts its own token data
/// into this shape; no whisper-rs type leaks into the engine.
#[derive(Clone, Debug, PartialEq)]
pub struct RawToken {
    pub text: String,
    /// Token start in the transcriber's local timebase (seconds).
    pub t0: f64,
    /// Token end in the transcriber's local timebase (seconds).
    pub t1: f64,
    /// Per-token probability supplied by inference, if available.
    pub probability: Option<f32>,
}

/// Reconstructed word with genuine timing evidence.
#[derive(Clone, Debug, PartialEq)]
pub struct WordEvidence {
    pub text: String,
    pub start_s: f64,
    pub end_s: f64,
    pub confidence: Option<f32>,
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

pub fn normalize_word(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_special(token: &str) -> bool {
    let t = token.trim();
    (t.starts_with("<|") && t.ends_with("|>")) || t.starts_with("<|")
}

/// Reassemble BPE/subword tokens into words. A token beginning with whitespace
/// starts a new word; punctuation and continuation pieces attach to the
/// current word. Untimed pieces contribute text only. A word is emitted as
/// evidence only when at least one of its pieces has valid timing.
pub fn reconstruct_words(
    tokens: &[RawToken],
    offset_s: f64,
    segment_start_s: f64,
    segment_end_s: f64,
) -> Vec<WordEvidence> {
    let mut out: Vec<WordEvidence> = Vec::new();
    let mut current: Option<WordEvidence> = None;

    let flush = |current: &mut Option<WordEvidence>, out: &mut Vec<WordEvidence>| {
        if let Some(word) = current.take() {
            if !normalize_word(&word.text).is_empty()
                && word.start_s.is_finite() && word.end_s.is_finite() && word.end_s > word.start_s {
                out.push(word);
            }
        }
    };

    for token in tokens {
        if is_special(&token.text) {
            continue;
        }
        let start = token.t0 + offset_s;
        let end = token.t1 + offset_s;
        if start.is_finite() && end.is_finite() && end > start
            && (start < segment_start_s - 0.02 || end > segment_end_s + 0.02) {
            flush(&mut current, &mut out);
            continue;
        }
        let timed = start.is_finite() && end.is_finite() && end > start
            && start >= segment_start_s - 0.02 && end <= segment_end_s + 0.02;
        if token.text.trim().is_empty() {
            flush(&mut current, &mut out);
            continue;
        }
        let starts_new = token.text.starts_with(char::is_whitespace)
            || current.is_none();
        if starts_new {
            flush(&mut current, &mut out);
            current = Some(WordEvidence {
                text: token.text.trim().to_string(),
                start_s: if timed { round3(start) } else { f64::NAN },
                end_s: if timed { round3(end) } else { f64::NAN },
                confidence: if timed { token.probability.filter(|p| p.is_finite() && (0.0..=1.0).contains(p)) } else { None },
            });
        } else if let Some(word) = current.as_mut() {
            word.text.push_str(token.text.trim());
            if timed {
                word.start_s = if word.start_s.is_finite() { word.start_s.min(round3(start)) } else { round3(start) };
                word.end_s = if word.end_s.is_finite() { word.end_s.max(round3(end)) } else { round3(end) };
            }
            if !timed { continue; }
            if let (Some(existing), Some(p)) = (word.confidence.as_mut(), token.probability) {
                if p.is_finite() && (0.0..=1.0).contains(&p) {
                    *existing = (*existing + p) / 2.0;
                }
            } else if let Some(p) = token.probability {
                if p.is_finite() && (0.0..=1.0).contains(&p) {
                    word.confidence = Some(p);
                }
            }
        }
    }
    flush(&mut current, &mut out);
    out
}

/// Collapse overlap-duplicated words and enforce monotonic boundaries.
pub fn dedupe_and_make_monotonic(words: Vec<WordEvidence>) -> Vec<WordEvidence> {
    let mut sorted = words;
    sorted.sort_by(|a, b| a.start_s.total_cmp(&b.start_s).then(a.end_s.total_cmp(&b.end_s)));
    let mut out: Vec<WordEvidence> = Vec::with_capacity(sorted.len());
    for mut word in sorted {
        if !word.start_s.is_finite() || !word.end_s.is_finite() { continue; }
        word.start_s = round3(word.start_s);
        word.end_s = round3(word.end_s);
        if word.end_s <= word.start_s {
            continue;
        }
        if let Some(prev) = out.last() {
            if normalize_word(&prev.text) == normalize_word(&word.text)
                && (word.start_s - prev.start_s).abs() < 0.08
            {
                continue; // duplicate from a chunk overlap
            }
            // Do not change measured boundaries and then label them acoustic.
            // Conflicting evidence is discarded; alignment may interpolate it.
            if word.start_s < prev.end_s { continue; }
        }
        out.push(word);
    }
    out
}

/// Explicit estimated fallback. Boundaries are evenly distributed and the
/// caller must never present them as acoustic.
pub fn interpolate_words(text: &str, start: f64, end: f64) -> Vec<WordEvidence> {
    let raw: Vec<&str> = text.split_whitespace().collect();
    if raw.is_empty() || end <= start {
        return Vec::new();
    }
    let step = (end - start) / raw.len() as f64;
    raw.iter()
        .enumerate()
        .map(|(i, word)| WordEvidence {
            text: (*word).to_string(),
            start_s: round3(start + i as f64 * step),
            end_s: if i + 1 == raw.len() {
                round3(end)
            } else {
                round3(start + (i + 1) as f64 * step)
            },
            confidence: None,
        })
        .collect()
}

/// Align all sentences within the original source window. Sentence splitting
/// supplies text boundaries only. Acoustic anchors determine timing boundaries.
pub fn align_sentences_with_evidence(
    sentences: &[String],
    start: f64,
    end: f64,
    evidence: &[WordEvidence],
) -> Vec<Segment> {
    let expected: Vec<&str> = sentences.iter().flat_map(|s| s.split_whitespace()).collect();
    if expected.is_empty() { return Vec::new(); }
    let mut words: Vec<Option<Word>> = vec![None; expected.len()];
    let mut audit = tracing::enabled!(target: "caption_timing_audit", tracing::Level::DEBUG)
        .then(|| vec![(-1_i64, start, end, 0_usize); expected.len()]);
    let mut cursor = start;
    let mut evidence_index = 0;
    let mut unmatched_since_anchor = false;
    for (i, raw) in expected.iter().enumerate() {
        let key = normalize_word(raw);
        let found = evidence.iter().enumerate().skip(evidence_index).find(|(_, c)| {
            !key.is_empty()
                && (!unmatched_since_anchor || c.start_s > cursor)
                && c.start_s.is_finite() && c.end_s.is_finite()
                && c.start_s >= cursor && c.end_s <= end && c.end_s > c.start_s
                && normalize_word(&c.text) == key
        });
        if let Some((index, candidate)) = found {
            words[i] = Some(Word::measured(*raw, candidate.start_s, candidate.end_s, candidate.confidence));
            if let Some(trace) = audit.as_mut() {
                trace[i] = (index as i64, candidate.start_s, candidate.end_s, 0);
            }
            cursor = candidate.end_s;
            evidence_index = index + 1;
            unmatched_since_anchor = false;
        } else {
            unmatched_since_anchor = true;
        }
    }
    // Leave room for trailing text when the final anchor reaches the window end.
    if unmatched_since_anchor && cursor >= end {
        if let Some(last_anchor) = words.iter().rposition(Option::is_some) {
            words[last_anchor] = None;
            if let Some(trace) = audit.as_mut() { trace[last_anchor] = (-1, start, end, 0); }
        }
    }
    // Interpolate each unmatched run between its neighboring acoustic anchors.
    let mut i = 0;
    let mut left = start;
    while i < words.len() {
        if let Some(w) = &words[i] {
            left = w.end;
            i += 1;
            continue;
        }
        let first = i;
        while i < words.len() && words[i].is_none() { i += 1; }
        let right = if i < words.len() { words[i].as_ref().unwrap().start } else { end };
        let step = (right - left).max(0.0) / (i - first) as f64;
        for j in first..i {
            let s = left + (j - first) as f64 * step;
            let e = if j + 1 == i { right } else { left + (j + 1 - first) as f64 * step };
            words[j] = Some(Word::new(expected[j], s, e, 0.0));
            if let Some(trace) = audit.as_mut() { trace[j] = (-1, left, right, i - first); }
        }
    }
    if let Some(trace) = audit {
        for (index, ((anchor_index, span_start, span_end, run_length), word)) in
            trace.iter().zip(words.iter()).enumerate() {
            let word = word.as_ref().unwrap();
            let key = normalize_word(expected[index]);
            let matching_candidates = evidence.iter().filter(|e| normalize_word(&e.text) == key && !key.is_empty()).count();
            tracing::debug!(target: "caption_timing_audit",
                word_index = index as u64,
                window_start = start, window_end = end, anchor_index = *anchor_index,
                span_start = *span_start, span_end = *span_end, run_length = *run_length as u64,
                matching_candidates = matching_candidates as u64,
                start_s = word.start, end_s = word.end,
                "word timing"
            );
        }
    }
    let mut words = words.into_iter().map(Option::unwrap);
    sentences.iter().filter_map(|text| {
        let part: Vec<Word> = words.by_ref().take(text.split_whitespace().count()).collect();
        if part.is_empty() { return None; }
        Some(Segment {
            text: text.clone(),
            speaker: None,
            start: part.first().unwrap().start,
            end: part.last().unwrap().end,
            words: part,
        })
    }).collect()
}

/// Align independently supplied source windows.
pub fn align_with_evidence(timed_texts: &[TimedText], evidence: &[WordEvidence]) -> Vec<Segment> {
    timed_texts.iter().flat_map(|text| {
        align_sentences_with_evidence(&[text.text.clone()], text.start, text.end, evidence)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::AlignmentMethod;

    fn timed(text: &str, start: f64, end: f64) -> TimedText {
        TimedText { text: text.to_string(), start, end }
    }

    fn evidence(text: &str, start: f64, end: f64) -> WordEvidence {
        WordEvidence {
            text: text.to_string(),
            start_s: start,
            end_s: end,
            confidence: Some(0.91),
        }
    }

    #[test]
    fn measured_token_outside_sentence_window_is_preserved() {
        let texts = vec![
            timed("one two", 0.0, 1.0),
            timed("three four", 1.0, 2.0),
        ];
        let evidence = vec![
            evidence("one", 0.02, 0.30),
            evidence("two", 0.32, 0.60),
            // Deliberately beyond the provisional first window and inside the
            // second: the word still belongs to the second sentence, and the
            // timing must remain measured.
            evidence("three", 1.22, 1.55),
            evidence("four", 1.57, 1.90),
        ];
        let segments = align_with_evidence(&texts, &evidence);
        let words = &segments[1].words;
        assert_eq!(words[0].start, 1.22);
        assert_eq!(words[0].end, 1.55);
        assert_eq!(words[0].alignment, AlignmentMethod::WhisperToken);
        assert_eq!(words[0].timing_confidence, Some(0.91));
        assert_eq!(segments[1].start, 1.22);
        assert_eq!(segments[1].end, 1.90);
        assert_eq!(words[1].start, 1.57);
    }

    #[test]
    fn unmatched_word_is_labelled_interpolated() {
        let segments = align_with_evidence(
            &[timed("one missing", 0.0, 1.0)],
            &[evidence("one", 0.1, 0.4)],
        );
        let words = &segments[0].words;
        assert_eq!(words[0].alignment, AlignmentMethod::WhisperToken);
        assert_eq!(words[1].alignment, AlignmentMethod::Interpolated);
        assert_eq!(words[1].timing_confidence, None);
    }
}
