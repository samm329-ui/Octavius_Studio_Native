//! Real-audio accuracy harness.
//!
//! Ignored by default: it needs (a) a verified GGUF installed through the
//! caption model manager and (b) a real speech WAV named in the fixture file.
//! Run:
//!   OCTAVIUS_EVAL_DATA_DIR=<app-data dir> cargo test --manifest-path rust/engine/Cargo.toml \
//!     -p octavius-captions --test eval_real_audio -- --ignored --nocapture
//!
//! This harness does NOT fabricate accuracy numbers. With no real audio it
//! prints "not measured" and passes; no WER/CER claim is made.

use std::path::Path;

use octavius_captions::{
    run_pipeline, CaptionOptions, EngineBundle, Language, PipelineConfig, Profile,
};

fn levenshtein(a: &[&str], b: &[&str]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            curr[j + 1] = (prev[j + 1] + 1)
                .min(curr[j] + 1)
                .min(prev[j] + usize::from(ca != cb));
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

fn char_levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            curr[j + 1] = (prev[j + 1] + 1)
                .min(curr[j] + 1)
                .min(prev[j] + usize::from(ca != cb));
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

fn normalize(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
#[ignore = "requires a verified GGUF model and real speech WAV fixtures"]
fn wer_cer_and_word_boundary_error() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/labelled_audio.json")).unwrap();
    assert_eq!(fixture["status"], "REFERENCE_ONLY");

    let data_dir = match std::env::var("OCTAVIUS_EVAL_DATA_DIR") {
        Ok(value) => std::path::PathBuf::from(value),
        Err(_) => {
            eprintln!("SKIP: OCTAVIUS_EVAL_DATA_DIR is not set — accuracy not measured");
            return;
        }
    };
    let engines = match EngineBundle::installed(Profile::Lite, &data_dir, Some("en")) {
        Ok(value) => value,
        Err(e) => {
            eprintln!("SKIP: no verified Lite model: {e} — accuracy not measured");
            return;
        }
    };

    // A caller with one real recording can point the first case at it via
    // OCTAVIUS_EVAL_AUDIO instead of editing the REFERENCE_ONLY fixture.
    let env_audio = std::env::var("OCTAVIUS_EVAL_AUDIO").ok().filter(|v| !v.is_empty());

    let mut measured = 0usize;
    for (index, case) in fixture["cases"].as_array().unwrap().iter().enumerate() {
        let audio = if index == 0 {
            env_audio.clone().unwrap_or_else(|| case["audio"].as_str().unwrap_or_default().to_string())
        } else {
            case["audio"].as_str().unwrap_or_default().to_string()
        };
        if audio.is_empty() || !Path::new(&audio).is_file() {
            eprintln!("SKIP case {}: no real WAV — accuracy not measured", case["id"]);
            continue;
        }
        let result = run_pipeline(
            Path::new(&audio),
            &CaptionOptions {
                target_lang: Language::En,
                requested_language: Some("en".to_string()),
                detect_speakers: false,
                intensity: octavius_captions::Intensity::Medium,
                profile: Profile::Lite,
                source_lang_override: None,
                data_dir: Some(data_dir.clone()),
                scoring_mode: octavius_captions::ScoringMode::KeywordOnly,
            },
            &engines,
            &PipelineConfig::default(),
            |_| {},
            || false,
        )
        .unwrap();

        let predicted: Vec<String> = result
            .segments
            .iter()
            .flat_map(|segment| segment.words.iter().map(|word| word.word.clone()))
            .collect();
        let predicted_normalized = normalize(&predicted.join(" "));
        let reference_normalized = normalize(case["reference_text"].as_str().unwrap_or_default());
        let pred_tokens: Vec<&str> = predicted_normalized.split_whitespace().collect();
        let ref_tokens: Vec<&str> = reference_normalized.split_whitespace().collect();
        let wer = if ref_tokens.is_empty() {
            f64::NAN
        } else {
            levenshtein(&pred_tokens, &ref_tokens) as f64 / ref_tokens.len() as f64
        };
        let cer = if reference_normalized.is_empty() {
            f64::NAN
        } else {
            char_levenshtein(&predicted_normalized, &reference_normalized) as f64
                / reference_normalized.chars().count() as f64
        };

        let mut boundary_error_ms = Vec::new();
        for reference_word in case["words"].as_array().unwrap() {
            let text = normalize(reference_word["text"].as_str().unwrap_or_default());
            let ref_start = reference_word["start"].as_f64().unwrap_or(0.0);
            let ref_end = reference_word["end"].as_f64().unwrap_or(0.0);
            let best = result
                .segments
                .iter()
                .flat_map(|segment| segment.words.iter())
                .filter(|word| normalize(&word.word) == text)
                .map(|word| ((word.start - ref_start).abs() + (word.end - ref_end).abs()) * 500.0)
                .fold(f64::INFINITY, f64::min);
            if best.is_finite() {
                boundary_error_ms.push(best);
            }
        }
        let mean_boundary_ms = if boundary_error_ms.is_empty() {
            f64::NAN
        } else {
            boundary_error_ms.iter().sum::<f64>() / boundary_error_ms.len() as f64
        };
        let acoustic_ratio = if predicted.is_empty() {
            0.0
        } else {
            let acoustic = result
                .segments
                .iter()
                .flat_map(|segment| segment.words.iter())
                .filter(|word| word.is_acoustic())
                .count();
            acoustic as f64 / predicted.len() as f64
        };

        println!(
            "case={} wer={wer:.4} cer={cer:.4} boundary_error_ms_mean={mean_boundary_ms:.1} acoustic_word_ratio={acoustic_ratio:.3}",
            case["id"]
        );
        measured += 1;
    }
    if measured == 0 {
        eprintln!("NOT MEASURED: no real speech fixtures; no accuracy claim is made");
    }
}
