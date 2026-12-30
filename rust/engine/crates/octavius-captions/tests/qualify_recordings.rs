//! Opt-in production-path timing check for local 16 kHz mono PCM WAV files.
//! Set OCTAVIUS_CAPTION_TEST_WAVS to a platform path list and
//! OCTAVIUS_CAPTION_TEST_MODEL to the local Whisper model file.
#![cfg(feature = "backend-whisper")]

use std::path::PathBuf;

use octavius_captions::inference::{
    whisper::WhisperTranscriber, DeterministicAligner, IdentityRefiner,
};
use octavius_captions::{
    run_pipeline, AlignmentMethod, CaptionOptions, EngineBundle, Language, PipelineConfig,
};

#[test]
#[ignore = "requires explicitly supplied local recordings and Whisper model"]
fn qualify_local_recordings() {
    let model = PathBuf::from(std::env::var_os("OCTAVIUS_CAPTION_TEST_MODEL").expect("model path required"));
    let paths: Vec<_> = std::env::split_paths(
        &std::env::var_os("OCTAVIUS_CAPTION_TEST_WAVS").expect("WAV path list required"),
    ).collect();
    assert!(!paths.is_empty());
    let language = Language::parse(&std::env::var("OCTAVIUS_CAPTION_TEST_LANG").unwrap_or_else(|_| "en".into()))
        .expect("unsupported language");
    let engines = EngineBundle {
        transcriber: Box::new(WhisperTranscriber::new(&model, Some(language.as_str())).expect("load local Whisper model")),
        aligner: Box::new(DeterministicAligner),
        refiner: Box::new(IdentityRefiner),
        diarizer: None,
    };
    let options = CaptionOptions { target_lang: language, requested_language: Some(language.as_str().into()), ..CaptionOptions::default() };
    let mut failures = 0;
    for (index, path) in paths.iter().enumerate() {
        match run_pipeline(path, &options, &engines, &PipelineConfig::default(), |_| {}, || false) {
            Ok(result) => {
                let words: Vec<_> = result.segments.iter().flat_map(|s| &s.words).collect();
                let interpolated = words.iter().filter(|w| w.alignment == AlignmentMethod::Interpolated).count();
                let violations = words.iter().filter(|w| !w.start.is_finite() || !w.end.is_finite()
                    || w.start < 0.0 || w.end <= w.start || w.end > result.audio_duration_s).count();
                let mut durations: Vec<_> = words.iter().map(|w| w.end - w.start).collect();
                durations.sort_by(f64::total_cmp);
                let percentile = |p: f64| durations.get(((durations.len().saturating_sub(1)) as f64 * p).round() as usize).copied().unwrap_or(0.0);
                println!("case={index} duration_s={:.3} words={} interpolated={interpolated} violations={violations} word_duration_p50={:.3} p95={:.3} last_end={:.3}",
                    result.audio_duration_s, words.len(), percentile(0.5), percentile(0.95),
                    result.segments.last().map_or(0.0, |s| s.end));
                if violations > 0 { failures += 1; }
            }
            Err(e) => {
                eprintln!("case={index} failed: {e}");
                failures += 1;
            }
        }
    }
    assert_eq!(failures, 0, "one or more recordings failed");
}
