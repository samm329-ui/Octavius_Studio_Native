//! Opt-in diagnostic for a local recording. Runs the production pipeline once.
#![cfg(feature = "backend-whisper")]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use octavius_captions::alignment::evidence::{
    dedupe_and_make_monotonic, normalize_word, reconstruct_words, WordEvidence,
};
use octavius_captions::inference::{
    whisper::WhisperTranscriber, DeterministicAligner, IdentityRefiner,
};
use octavius_captions::{
    run_pipeline, AlignmentMethod, CaptionError, CaptionOptions, EngineBundle, Language,
    PipelineConfig, TimedTranscript, Transcriber,
};
use serde_json::{json, Value};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};

struct CaptureTranscriber {
    inner: WhisperTranscriber,
    evidence: Arc<Mutex<Vec<WordEvidence>>>,
    chunks: Arc<Mutex<Vec<Value>>>,
}

impl Transcriber for CaptureTranscriber {
    fn transcribe(&self, samples: &[f32]) -> Result<String, CaptionError> {
        self.inner.transcribe(samples)
    }

    fn transcribe_timed(&self, samples: &[f32], offset: f64) -> Result<TimedTranscript, CaptionError> {
        let t = self.inner.transcribe_timed(samples, offset)?;
        let words = dedupe_and_make_monotonic(reconstruct_words(&t.tokens, 0.0, t.start_s, t.end_s));
        self.chunks.lock().unwrap().push(json!({
            "start": t.start_s, "end": t.end_s, "tokens": t.tokens.len(),
            "untimed_tokens": t.tokens.iter().filter(|x| !x.t0.is_finite() || !x.t1.is_finite() || x.t1 <= x.t0).count(),
            "reconstructed_words": words.len(), "text": t.text,
            "token_evidence": t.tokens.iter().map(|x| json!({
                "text": x.text, "start": x.t0, "end": x.t1, "confidence": x.probability
            })).collect::<Vec<_>>()
        }));
        self.evidence.lock().unwrap().extend(words);
        Ok(t)
    }
}

#[derive(Default)]
struct Fields(BTreeMap<String, Value>);
impl Visit for Fields {
    fn record_f64(&mut self, f: &Field, v: f64) { self.0.insert(f.name().into(), json!(v)); }
    fn record_i64(&mut self, f: &Field, v: i64) { self.0.insert(f.name().into(), json!(v)); }
    fn record_u64(&mut self, f: &Field, v: u64) { self.0.insert(f.name().into(), json!(v)); }
    fn record_str(&mut self, f: &Field, v: &str) { self.0.insert(f.name().into(), json!(v)); }
    fn record_debug(&mut self, f: &Field, v: &dyn std::fmt::Debug) {
        self.0.insert(f.name().into(), json!(format!("{v:?}")));
    }
}

struct AuditSubscriber(Arc<Mutex<Vec<Value>>>);
impl tracing::Subscriber for AuditSubscriber {
    fn enabled(&self, m: &tracing::Metadata<'_>) -> bool { m.target() == "caption_timing_audit" }
    fn new_span(&self, _: &Attributes<'_>) -> Id { Id::from_u64(1) }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut fields = Fields::default();
        event.record(&mut fields);
        self.0.lock().unwrap().push(json!(fields.0));
    }
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

#[test]
#[ignore = "requires local recording, model and audit output path"]
fn audit_word_timing() {
    let wav = std::path::PathBuf::from(std::env::var_os("OCTAVIUS_CAPTION_TEST_WAVS").expect("one WAV path required"));
    let model = std::path::PathBuf::from(std::env::var_os("OCTAVIUS_CAPTION_TEST_MODEL").expect("model path required"));
    let output = std::path::PathBuf::from(std::env::var_os("OCTAVIUS_CAPTION_AUDIT_OUTPUT").expect("output path required"));
    let language = Language::parse(&std::env::var("OCTAVIUS_CAPTION_TEST_LANG").unwrap_or_else(|_| "hi".into())).unwrap();
    let audio = octavius_captions::audio::decode_wav(&wav).unwrap();
    let evidence = Arc::new(Mutex::new(Vec::new()));
    let chunks = Arc::new(Mutex::new(Vec::new()));
    let trace = Arc::new(Mutex::new(Vec::new()));
    let engines = EngineBundle {
        transcriber: Box::new(CaptureTranscriber {
            inner: WhisperTranscriber::new(&model, Some(language.as_str())).unwrap(),
            evidence: evidence.clone(), chunks: chunks.clone(),
        }),
        aligner: Box::new(DeterministicAligner), refiner: Box::new(IdentityRefiner),
        diarizer: None,
    };
    let options = CaptionOptions { target_lang: language, requested_language: Some(language.as_str().into()), ..CaptionOptions::default() };
    let result = tracing::subscriber::with_default(AuditSubscriber(trace.clone()), || {
        run_pipeline(&wav, &options, &engines, &PipelineConfig::default(), |_| {}, || false)
    }).unwrap();
    let evidence = dedupe_and_make_monotonic(evidence.lock().unwrap().clone());
    let trace = trace.lock().unwrap();
    let mut rows = Vec::new();
    let rate = audio.sample_rate as f64;
    for (sentence, segment) in result.segments.iter().enumerate() {
        for word in &segment.words {
            let index = rows.len();
            let start = ((word.start * rate) as usize).min(audio.samples.len());
            let end = ((word.end * rate) as usize).min(audio.samples.len()).max(start);
            let rms = if end > start {
                (audio.samples[start..end].iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / (end - start) as f64).sqrt()
            } else { 0.0 };
            let key = normalize_word(&word.word);
            let candidates: Vec<Value> = evidence.iter().enumerate()
                .filter(|(_, e)| !key.is_empty() && normalize_word(&e.text) == key)
                .map(|(i, e)| json!({"index": i, "start": e.start_s, "end": e.end_s, "confidence": e.confidence})).collect();
            let event = trace.get(index).cloned().unwrap_or(Value::Null);
            let trace_matches = event["start_s"].as_f64().is_some_and(|v| (v - word.start).abs() < 1e-8)
                && event["end_s"].as_f64().is_some_and(|v| (v - word.end).abs() < 1e-8);
            rows.push(json!({
                "index": index, "sentence": sentence, "sentence_start": segment.start,
                "sentence_end": segment.end, "word": word.word, "start": word.start, "end": word.end,
                "duration_ms": (word.end - word.start) * 1000.0,
                "method": if word.alignment == AlignmentMethod::WhisperToken { "whisper_token" } else { "interpolated" },
                "rms": rms, "trace_matches": trace_matches, "alignment_trace": event,
                "same_text_evidence": candidates
            }));
        }
    }
    let report = json!({
        "duration_s": result.audio_duration_s, "chunks": *chunks.lock().unwrap(),
        "evidence": evidence.iter().enumerate().map(|(i,e)| json!({
            "index": i, "text": e.text, "start": e.start_s, "end": e.end_s, "confidence": e.confidence
        })).collect::<Vec<_>>(), "words": rows,
        "note": "RMS indicates signal energy only. It cannot verify word boundaries or speech identity."
    });
    std::fs::write(output, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    assert!(!rows_are_empty(&report), "no output words");
    println!("timing audit wrote {} words", report["words"].as_array().unwrap().len());
}

fn rows_are_empty(report: &Value) -> bool { report["words"].as_array().unwrap().is_empty() }

/// Replay the captured evidence without loading a model or changing the pipeline.
/// The counterfactual excludes only chunks rejected by the existing quality gate.
#[test]
#[ignore = "requires an expanded timing audit JSON"]
fn replay_saved_timing_evidence() {
    use octavius_captions::alignment::evidence::{align_sentences_with_evidence, RawToken};
    use octavius_captions::quality_validate::{validate_chunk, QualityInput};
    use octavius_captions::text::filler::remove_fillers;
    let path = std::env::var_os("OCTAVIUS_CAPTION_AUDIT_INPUT").expect("audit JSON required");
    let report: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let chunks = report["chunks"].as_array().unwrap();
    let rows = report["words"].as_array().unwrap();
    let mut all = Vec::new();
    let mut accepted = Vec::new();
    for (i, chunk) in chunks.iter().enumerate() {
        let start = chunk["start"].as_f64().unwrap();
        let end = chunk["end"].as_f64().unwrap();
        let tokens: Vec<RawToken> = chunk["token_evidence"].as_array().unwrap().iter().map(|t| RawToken {
            text: t["text"].as_str().unwrap().into(),
            t0: t["start"].as_f64().unwrap_or(f64::NAN),
            t1: t["end"].as_f64().unwrap_or(f64::NAN),
            probability: t["confidence"].as_f64().map(|v| v as f32),
        }).collect();
        let evidence = dedupe_and_make_monotonic(reconstruct_words(&tokens, 0.0, start, end));
        let raw = chunk["text"].as_str().unwrap();
        let clean = remove_fillers(raw);
        let verdict = validate_chunk(&QualityInput {
            raw_text: raw, final_text: &clean, evidence: &evidence,
            chunk_start: start, chunk_end: end, detected: Language::Hi,
            target: Language::Hi, previous_final_text: None,
        });
        println!("chunk={i} evidence={} verdict={verdict:?}", evidence.len());
        all.extend(evidence.iter().cloned());
        if !verdict.is_rejected() { accepted.extend(evidence); }
    }
    let all = dedupe_and_make_monotonic(all);
    let accepted = dedupe_and_make_monotonic(accepted);
    let first = &rows[0]["alignment_trace"];
    let start = first["window_start"].as_f64().unwrap();
    let end = first["window_end"].as_f64().unwrap();
    assert!(rows.iter().all(|r| r["alignment_trace"]["window_start"].as_f64() == Some(start)
        && r["alignment_trace"]["window_end"].as_f64() == Some(end)), "replay expects one source window");
    let mut sentences = Vec::<String>::new();
    for row in rows {
        let n = row["sentence"].as_u64().unwrap() as usize;
        while sentences.len() <= n { sentences.push(String::new()); }
        if !sentences[n].is_empty() { sentences[n].push(' '); }
        sentences[n].push_str(row["word"].as_str().unwrap());
    }
    let mut replay = Vec::new();
    for (label, evidence) in [("original", &all), ("accepted_chunks_only", &accepted)] {
        let aligned = align_sentences_with_evidence(&sentences, start, end, evidence);
        let words: Vec<_> = aligned.iter().flat_map(|s| &s.words).collect();
        let measured = words.iter().filter(|w| w.is_acoustic()).count();
        let short = words.iter().filter(|w| w.end - w.start < 0.020).count();
        println!("{label}: evidence={} measured={measured} interpolated={} under_20ms={short}",
            evidence.len(), words.len() - measured);
        replay.push(json!({"label": label, "words": words.iter().map(|w| json!({
            "word": w.word, "start": w.start, "end": w.end, "measured": w.is_acoustic()
        })).collect::<Vec<_>>()}));
        if label == "original" {
            assert_eq!(words.len(), rows.len());
            assert!(words.iter().zip(rows).all(|(w, r)|
                (w.start - r["start"].as_f64().unwrap()).abs() < 1e-8
                && (w.end - r["end"].as_f64().unwrap()).abs() < 1e-8), "replay differs from capture");
        }
    }
    if let Some(path) = std::env::var_os("OCTAVIUS_CAPTION_AUDIT_REPLAY_OUTPUT") {
        std::fs::write(path, serde_json::to_vec_pretty(&replay).unwrap()).unwrap();
    }
}
