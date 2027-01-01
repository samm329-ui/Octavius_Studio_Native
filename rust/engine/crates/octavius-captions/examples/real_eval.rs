//! Manual real-audio smoke harness (not part of the test suite).
//!
//! Requires a verified GGUF installed through the caption model manager and
//! a real speech WAV. Run from `rust/engine`:
//!   OCTAVIUS_EVAL_DATA_DIR=<app-data dir> OCTAVIUS_EVAL_AUDIO=<speech.wav> \
//!     cargo run -p octavius-captions --features backend-whisper --example real_eval
//!
//! Prints detected language, warnings and the acoustic-word count. It makes
//! no accuracy claim by itself; WER/CER scoring lives in
//! `tests/eval_real_audio.rs` (ignored by default).

use std::path::Path;

use octavius_captions::{
    run_pipeline, CaptionOptions, EngineBundle, Intensity, Language, PipelineConfig, Profile,
    ScoringMode,
};

fn main() {
    let model_dir = std::env::var("OCTAVIUS_EVAL_DATA_DIR").expect("OCTAVIUS_EVAL_DATA_DIR");
    let audio = std::env::var("OCTAVIUS_EVAL_AUDIO").expect("OCTAVIUS_EVAL_AUDIO");
    let engines = EngineBundle::installed(Profile::Lite, Path::new(&model_dir), Some("en"))
        .expect("verified Whisper model");
    let result = run_pipeline(
        Path::new(&audio),
        &CaptionOptions {
            target_lang: Language::En,
            requested_language: Some("en".to_string()),
            detect_speakers: false,
            intensity: Intensity::Medium,
            profile: Profile::Lite,
            source_lang_override: None,
            data_dir: Some(model_dir.into()),
            scoring_mode: ScoringMode::KeywordOnly,
        },
        &engines,
        &PipelineConfig::default(),
        |_| {},
        || false,
    )
    .expect("pipeline");
    let words: Vec<_> = result.segments.iter().flat_map(|segment| segment.words.iter()).collect();
    println!("segments={} words={}", result.segments.len(), words.len());
    println!("text={}", result.segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" "));
    println!("detected={:?}", result.detected_language);
    println!("warnings={:?}", result.warnings);
    println!(
        "acoustic_words={}",
        words.iter().filter(|word| word.is_acoustic()).count()
    );
}
