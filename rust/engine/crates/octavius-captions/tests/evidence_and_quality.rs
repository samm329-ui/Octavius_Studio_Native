//! Phase 2 regression tests: token→word reconstruction, timing provenance,
//! and a quality validator that can actually reject unreliable output.

use octavius_captions::alignment::evidence::{
    align_sentences_with_evidence, align_with_evidence, dedupe_and_make_monotonic, interpolate_words, reconstruct_words,
    RawToken, WordEvidence,
};

#[test]
fn interpolation_uses_fixed_sentence_width() {
    let out = align_sentences_with_evidence(&["one two three four".into()], 0.0, 4.0, &[]);
    let bounds: Vec<_> = out[0].words.iter().map(|w| (w.start, w.end)).collect();
    assert_eq!(bounds, vec![(0.0, 1.0), (1.0, 2.0), (2.0, 3.0), (3.0, 4.0)]);
    assert!(out[0].words.iter().all(|w| w.alignment == AlignmentMethod::Interpolated));
}

#[test]
fn measured_anchors_cross_estimated_sentence_boundaries() {
    let ev = vec![evidence("one", 0.1, 0.5, Some(0.9)),
        evidence("three", 2.5, 3.0, Some(0.8)), evidence("four", 3.1, 3.8, None)];
    let out = align_sentences_with_evidence(&["one two".into(), "three four".into()], 0.0, 4.0, &ev);
    assert_eq!(out[0].words[0].alignment, AlignmentMethod::WhisperToken);
    assert_eq!(out[0].words[1].start, 0.5);
    assert_eq!(out[0].words[1].end, 2.5);
    assert_eq!(out[1].words[0].start, 2.5);
    assert_eq!(out[1].words[1].timing_confidence, None);
}

#[test]
fn repeated_words_consume_distinct_evidence_in_order() {
    let ev = vec![evidence("go", 0.0, 0.3, None), evidence("go", 0.5, 0.8, None)];
    let out = align_sentences_with_evidence(&["go go".into()], 0.0, 1.0, &ev);
    assert_eq!(out[0].words[0].start, 0.0);
    assert_eq!(out[0].words[1].start, 0.5);
    assert!(out[0].words.iter().all(|w| w.is_acoustic()));
}

#[test]
fn untimed_subword_text_does_not_break_word_reconstruction() {
    let tokens = vec![token(" bright", 0.1, 0.5, Some(0.9)),
        token("ness", f64::NAN, f64::NAN, None),
        token(" next", 0.7, 1.0, Some(0.8))];
    let words = reconstruct_words(&tokens, 0.0, 0.0, 1.0);
    assert_eq!(words[0].text, "brightness");
    assert_eq!((words[0].start_s, words[0].end_s), (0.1, 0.5));
    assert_eq!(words[1].text, "next");
}
use octavius_captions::quality_validate::{validate_chunk, QualityInput, QualityVerdict};
use octavius_captions::{AlignmentMethod, Language, TimedText};

fn token(text: &str, t0: f64, t1: f64, p: Option<f32>) -> RawToken {
    RawToken { text: text.to_string(), t0, t1, probability: p }
}

fn evidence(text: &str, start: f64, end: f64, confidence: Option<f32>) -> WordEvidence {
    WordEvidence { text: text.to_string(), start_s: start, end_s: end, confidence }
}

fn input<'a>(
    raw: &'a str,
    final_text: &'a str,
    evidence: &'a [WordEvidence],
) -> QualityInput<'a> {
    QualityInput {
        raw_text: raw,
        final_text,
        evidence,
        chunk_start: 0.0,
        chunk_end: 10.0,
        detected: Language::En,
        target: Language::En,
        previous_final_text: None,
    }
}

#[test]
fn t201_genuine_token_to_word_reconstruction() {
    let tokens = vec![
        token(" The", 0.10, 0.26, Some(0.98)),
        token(" future", 0.26, 0.72, Some(0.97)),
        token(" belongs", 0.72, 1.12, Some(0.96)),
        token(" to", 1.12, 1.24, Some(0.99)),
        token(" creators", 1.24, 1.85, Some(0.95)),
    ];
    let words = dedupe_and_make_monotonic(reconstruct_words(&tokens, 0.0, 0.0, 2.0));
    assert_eq!(words.len(), 5);
    assert_eq!(words[0].text, "The");
    assert_eq!(words[4].text, "creators");
    assert!((words[4].end_s - 1.85).abs() < 1e-9);
    assert!(words.iter().all(|w| w.confidence.is_some()));
}

#[test]
fn t202_punctuation_attaches_to_previous_word() {
    let tokens = vec![
        token("Hello", 0.0, 0.3, Some(0.9)),
        token(",", 0.3, 0.32, Some(0.9)),
        token(" world", 0.32, 0.7, Some(0.9)),
        token(".", 0.7, 0.72, Some(0.9)),
    ];
    let words = reconstruct_words(&tokens, 0.0, 0.0, 1.0);
    assert_eq!(words.len(), 2);
    assert_eq!(words[0].text, "Hello,");
    assert_eq!(words[1].text, "world.");
}

#[test]
fn t203_subword_tokens_reassemble_into_one_word() {
    let tokens = vec![
        token(" The", 0.0, 0.2, Some(0.9)),
        token(" future", 0.2, 0.5, Some(0.9)),
        token(" is", 0.5, 0.7, Some(0.9)),
        token(" br", 0.7, 0.9, Some(0.9)),
        token("ight", 0.9, 1.2, Some(0.9)),
    ];
    let words = reconstruct_words(&tokens, 0.0, 0.0, 2.0);
    assert_eq!(words.len(), 4);
    assert_eq!(words[3].text, "bright");
    assert!((words[3].start_s - 0.7).abs() < 1e-9);
    assert!((words[3].end_s - 1.2).abs() < 1e-9);
}

#[test]
fn t204_chunk_overlap_duplicates_are_removed() {
    let words = vec![
        evidence("future", 1.0, 1.4, Some(0.9)),
        evidence("future", 1.03, 1.42, Some(0.9)),
        evidence("belongs", 1.5, 1.9, Some(0.9)),
    ];
    let deduped = dedupe_and_make_monotonic(words);
    assert_eq!(deduped.len(), 2);
    assert_eq!(deduped[0].text, "future");
    assert_eq!(deduped[1].text, "belongs");
}

#[test]
fn t205_timing_is_monotonic_after_reconstruction() {
    let words = vec![
        evidence("a", 0.0, 0.5, Some(0.9)),
        evidence("b", 0.4, 0.8, Some(0.9)),
        evidence("c", 0.7, 1.2, Some(0.9)),
    ];
    let fixed = dedupe_and_make_monotonic(words);
    for pair in fixed.windows(2) {
        assert!(pair[1].start_s >= pair[0].end_s);
    }
}

#[test]
fn t206_invalid_timestamps_are_dropped() {
    let tokens = vec![
        token("bad", 0.5, 0.5, Some(0.9)),
        token("outside", 20.0, 21.0, Some(0.9)),
        token("good", 1.0, 1.4, Some(0.9)),
    ];
    let words = reconstruct_words(&tokens, 0.0, 0.0, 2.0);
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].text, "good");
}

#[test]
fn t207_missing_timing_metadata_yields_no_evidence() {
    let tokens = vec![token("future", 0.0, 0.0, Some(0.99))];
    assert!(reconstruct_words(&tokens, 0.0, 0.0, 2.0).is_empty());
}

#[test]
fn t208_interpolated_fallback_is_labelled() {
    let timed = vec![TimedText {
        text: "The future belongs".to_string(),
        start: 0.0,
        end: 3.0,
    }];
    let segments = align_with_evidence(&timed, &[]);
    assert_eq!(segments[0].words.len(), 3);
    assert!(segments[0]
        .words
        .iter()
        .all(|w| w.alignment == AlignmentMethod::Interpolated && w.timing_confidence.is_none()));
    assert_eq!(interpolate_words("a b", 0.0, 1.0).len(), 2);
}

#[test]
fn t209_confidence_unavailable_is_never_promoted() {
    let tokens = vec![token(" future", 0.0, 0.5, None)];
    let words = reconstruct_words(&tokens, 0.0, 0.0, 1.0);
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].confidence, None);
    let timed = vec![TimedText { text: "future".to_string(), start: 0.0, end: 0.5 }];
    let segments = align_with_evidence(&timed, &words);
    assert_eq!(segments[0].words[0].timing_confidence, None);
    assert_eq!(segments[0].words[0].score, 0.0);
    assert_eq!(segments[0].words[0].alignment, AlignmentMethod::WhisperToken);
}

#[test]
fn t210_quality_validator_rejects_unreliable_result() {
    let bad = vec![evidence("x", 0.0, 0.2, Some(0.1))];
    let mut bad_input = input("x x x x x x", "x x x x x x", &bad);
    bad_input.evidence = &[];
    let verdict = validate_chunk(&bad_input);
    assert!(verdict.is_rejected());
    assert!(verdict.warnings().iter().any(|w| w.contains("repetitive_transcript")));

    let invalid = vec![evidence("a", 2.0, 1.0, Some(0.9))];
    let verdict = validate_chunk(&input("a", "a", &invalid));
    assert!(verdict.is_rejected());
}

#[test]
fn t211_quality_validator_reports_warnings() {
    let text = "The future belongs to creators.";
    let verdict = validate_chunk(&input(text, text, &[]));
    match verdict {
        QualityVerdict::AcceptWithWarnings(w) => {
            assert!(w.iter().any(|x| x == "no_asr_confidence_evidence"));
            assert!(w.iter().any(|x| x == "timing_is_interpolated"));
        }
        other => panic!("expected warnings, got {other:?}"),
    }
}

#[test]
fn t212_quality_validator_accepts_genuine_evidence() {
    let text = "The future belongs to creators";
    let words = vec![
        evidence("The", 0.0, 0.2, Some(0.98)),
        evidence("future", 0.2, 0.6, Some(0.97)),
        evidence("belongs", 0.6, 1.0, Some(0.96)),
        evidence("to", 1.0, 1.2, Some(0.99)),
        evidence("creators", 1.2, 1.8, Some(0.95)),
    ];
    assert_eq!(validate_chunk(&input(text, text, &words)), QualityVerdict::Accept);
}
