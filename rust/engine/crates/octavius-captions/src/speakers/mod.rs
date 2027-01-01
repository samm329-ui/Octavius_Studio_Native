//! Speaker attribution: stable cluster ids, word-level assignment, and
//! overlapping-speech evidence. `Word.speaker`, `Word.speaker_overlap` and
//! `Segment.speaker` are owned exclusively by this module (repo rule §4).
//!
//! Speaker identity is always evidence-based: cluster ids come from a real
//! local diarization backend (see `speakrs_backend`) or are absent. Nothing in
//! this module fabricates speakers from token output or pauses.

use serde::{Deserialize, Serialize};

use crate::types::Segment;

/// Real local diarization backend (native CPU, no Python, no cloud).
#[cfg(feature = "backend-diarization")]
pub mod speakrs_backend;

/// How speaker evidence was obtained.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeakerMethod {
    /// No speaker evidence was produced (not requested or unavailable).
    #[default]
    None,
    /// Real local diarization (speakrs, pyannote community-1 style pipeline).
    LocalDiarization,
}

/// One diarized speaker turn in source-audio seconds. `speaker` is a stable
/// 0-based cluster id within one generation job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpeakerTurn {
    pub start_s: f64,
    pub end_s: f64,
    pub speaker: u32,
}

/// The diarization output handed to `assign_word_speakers`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpeakerAttribution {
    pub method: SpeakerMethod,
    #[serde(default)]
    pub turns: Vec<SpeakerTurn>,
}

impl SpeakerAttribution {
    #[must_use]
    pub fn unavailable() -> Self {
        Self { method: SpeakerMethod::None, turns: Vec::new() }
    }

    /// Number of distinct speakers actually present in the turns.
    #[must_use]
    pub fn speaker_count(&self) -> usize {
        let mut ids: Vec<u32> = self.turns.iter().map(|t| t.speaker).collect();
        ids.sort_unstable();
        ids.dedup();
        ids.len()
    }
}

/// A word whose window intersects at least this ratio as a *second* speaker's
/// turn is flagged as overlapping speech.
pub const OVERLAP_SECOND_RATIO: f64 = 0.25;

/// Assign stable speaker ids to every word and to the caption segment as a
/// whole. Clears any pre-existing speaker fields first (single owner rule);
/// with no usable attribution the result is "no speaker evidence", never a
/// fabricated id.
pub fn assign_word_speakers(segments: &mut [Segment], attribution: &SpeakerAttribution) {
    for segment in segments.iter_mut() {
        segment.speaker = None;
        for word in segment.words.iter_mut() {
            word.speaker = None;
            word.speaker_overlap = false;
        }
    }
    if attribution.method == SpeakerMethod::None || attribution.turns.is_empty() {
        return;
    }
    let turns = attribution.turns.as_slice();
    for segment in segments.iter_mut() {
        let mut counts: Vec<(u32, usize)> = Vec::new();
        for word in segment.words.iter_mut() {
            let (primary, overlap) = dominant_speaker(word.start, word.end, turns);
            if let Some(speaker) = primary {
                word.speaker = Some(speaker);
                word.speaker_overlap = overlap;
                if let Some(entry) = counts.iter_mut().find(|(id, _)| *id == speaker) {
                    entry.1 += 1;
                } else {
                    counts.push((speaker, 1));
                }
            }
        }
        segment.speaker = majority_speaker(&counts);
    }
}

/// The speaker whose turn covers the largest share of `[start, end]`. Ties
/// resolve to the lower id for determinism. The second return value is the
/// overlap flag: a *different* speaker also covers the window beyond
/// [`OVERLAP_SECOND_RATIO`].
#[must_use]
pub fn dominant_speaker(start: f64, end: f64, turns: &[SpeakerTurn]) -> (Option<u32>, bool) {
    let duration = (end - start).max(0.0);
    let mut coverage: Vec<(u32, f64)> = Vec::new();
    for turn in turns {
        let overlap = ((end.min(turn.end_s)) - (start.max(turn.start_s))).max(0.0);
        if overlap <= 0.0 {
            continue;
        }
        if let Some(entry) = coverage.iter_mut().find(|(id, _)| *id == turn.speaker) {
            entry.1 += overlap;
        } else {
            coverage.push((turn.speaker, overlap));
        }
    }
    if coverage.is_empty() {
        // Degenerate zero-length word: fall back to point containment.
        for turn in turns {
            if turn.start_s <= start && start <= turn.end_s {
                return (Some(turn.speaker), false);
            }
        }
        return (None, false);
    }
    // Deterministic tie-break: coverages within float noise of each other
    // are a tie and resolve to the lower id, never to subtraction order.
    coverage.sort_by(|a, b| {
        if (a.1 - b.1).abs() <= 1e-9 {
            a.0.cmp(&b.0)
        } else {
            b.1.total_cmp(&a.1)
        }
    });
    let best = coverage[0];
    let overlap = coverage.len() > 1
        && coverage[1].1 / duration >= OVERLAP_SECOND_RATIO
        && coverage[1].0 != best.0;
    (Some(best.0), overlap)
}

/// Strict majority by word count: the unique top count wins. A tie at the
/// top (e.g. a two-way split) has no majority and stays `None` — a caption
/// line must never be attributed to a speaker on a coin flip. Empty input
/// also stays `None` because there is no attributed-word evidence.
#[must_use]
fn majority_speaker(counts: &[(u32, usize)]) -> Option<u32> {
    let top = counts.iter().map(|(_, count)| *count).max()?;
    let winners: Vec<u32> = counts.iter().filter(|(_, count)| *count == top).map(|(id, _)| *id).collect();
    match winners.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::word::Word;

    fn turn(start: f64, end: f64, speaker: u32) -> SpeakerTurn {
        SpeakerTurn { start_s: start, end_s: end, speaker }
    }

    fn attribution(turns: Vec<SpeakerTurn>) -> SpeakerAttribution {
        SpeakerAttribution { method: SpeakerMethod::LocalDiarization, turns }
    }

    fn word(text: &str, start: f64, end: f64) -> Word {
        Word::new(text, start, end, 0.9)
    }

    fn segment(words: Vec<Word>) -> Segment {
        let end = words.iter().map(|w| w.end).fold(0.0_f64, f64::max);
        Segment { text: words.iter().map(|w| w.word.as_str()).collect::<Vec<_>>().join(" "),
            start: 0.0, end, words, speaker: None }
    }

    #[test]
    fn words_receive_the_speaker_of_their_turn() {
        let mut segments = vec![segment(vec![word("Hello", 0.1, 0.9), word("there", 1.2, 2.0)])];
        assign_word_speakers(&mut segments, &attribution(vec![turn(0.0, 1.0, 0), turn(1.1, 2.5, 1)]));
        assert_eq!(segments[0].words[0].speaker, Some(0));
        assert_eq!(segments[0].words[1].speaker, Some(1));
        assert_eq!(segments[0].speaker, None, "two-way split has no majority");
    }

    #[test]
    fn segment_speaker_is_a_stable_word_majority() {
        let mut segments = vec![segment(vec![
            word("a", 0.0, 0.5), word("b", 0.5, 1.0), word("c", 1.0, 1.5),
        ])];
        // Speaker 1 owns only "a"; speaker 0 owns "b" and "c" (2 of 3 words).
        assign_word_speakers(&mut segments,
            &attribution(vec![turn(0.0, 0.6, 1), turn(0.6, 2.0, 0), turn(2.0, 3.0, 0)]));
        assert_eq!(segments[0].speaker, Some(0));
        assert_eq!(segments[0].words[0].speaker, Some(1));
    }

    #[test]
    fn overlapping_turns_flag_words_and_ties_resolve_to_lower_id() {
        let mut segments = vec![segment(vec![word("both", 0.4, 0.6)])];
        assign_word_speakers(&mut segments, &attribution(vec![turn(0.0, 1.0, 1), turn(0.0, 1.0, 0)]));
        let w = &segments[0].words[0];
        assert!(w.speaker_overlap, "word covered by two speakers is overlap evidence");
        assert_eq!(w.speaker, Some(0), "equal coverage resolves to the lower id");
        assert_eq!(segments[0].speaker, Some(0));
    }

    #[test]
    fn a_minor_second_speaker_marks_overlap_without_flipping_the_id() {
        let mut segments = vec![segment(vec![word("cross", 0.9, 1.3)])];
        assign_word_speakers(&mut segments,
            &attribution(vec![turn(0.0, 1.2, 0), turn(1.0, 2.0, 1)]));
        let w = &segments[0].words[0];
        assert_eq!(w.speaker, Some(0));
        assert!(w.speaker_overlap);
    }

    #[test]
    fn a_small_tail_from_another_turn_is_not_overlap() {
        // Dominant speaker 0 covers 0.05s; speaker 1's tail is 0.01s of the
        // 0.06s word (~17%, below OVERLAP_SECOND_RATIO), so no overlap flag.
        let mut segments = vec![segment(vec![word("edge", 1.15, 1.21)])];
        assign_word_speakers(&mut segments, &attribution(vec![turn(0.0, 1.2, 0), turn(1.2, 2.0, 1)]));
        assert!(!segments[0].words[0].speaker_overlap);
        assert_eq!(segments[0].words[0].speaker, Some(0));
    }

    #[test]
    fn no_attribution_clears_every_speaker_field() {
        let mut segments = vec![segment(vec![word("old", 0.0, 1.0)])];
        segments[0].words[0].speaker = Some(7);
        segments[0].words[0].speaker_overlap = true;
        segments[0].speaker = Some(3);
        assign_word_speakers(&mut segments, &SpeakerAttribution::unavailable());
        assert_eq!(segments[0].words[0].speaker, None);
        assert!(!segments[0].words[0].speaker_overlap);
        assert_eq!(segments[0].speaker, None);
    }

    #[test]
    fn speaker_count_counts_distinct_ids() {
        let a = attribution(vec![turn(0.0, 1.0, 0), turn(1.0, 2.0, 1), turn(2.0, 3.0, 0)]);
        assert_eq!(a.speaker_count(), 2);
        assert_eq!(SpeakerAttribution::unavailable().speaker_count(), 0);
    }

    #[test]
    fn words_outside_every_turn_stay_unattributed() {
        let mut segments = vec![segment(vec![word("late", 9.0, 9.5)])];
        assign_word_speakers(&mut segments, &attribution(vec![turn(0.0, 1.0, 0)]));
        assert_eq!(segments[0].words[0].speaker, None);
        assert_eq!(segments[0].speaker, None, "no attributed words means no segment speaker");
    }
}
