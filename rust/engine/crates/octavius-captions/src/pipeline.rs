//! In-process orchestrator. Reduced source sequence: no video extraction,
//! no renderer, no temp files, no export (D-11/D-12).

use std::path::Path;

use crate::alignment::evidence::{
    align_sentences_with_evidence, dedupe_and_make_monotonic, reconstruct_words, WordEvidence,
};
use crate::alignment::validate::{validate_alignment, validate_timing};
use crate::audio::{apply_fade, decode_wav, overlap_chunk};
use crate::config::PipelineConfig;
use crate::error::CaptionError;
use crate::inference::EngineBundle;
use crate::language::{detect_language, is_supported_language, legacy_language};
use crate::llm::refine::refine_transcript;
use crate::observability::{ChunkLog, PipelineLogger};
use crate::power::detect::detect_power_words;
use crate::quality_validate::{validate_chunk, QualityInput};
use crate::quality::{adaptive_thresholds, measure_audio_quality_safe};
use crate::scoring::confidence::determine_confidence_threshold;
use crate::scoring::dual::compute_dual_score;
use crate::scoring::lm_check::lightweight_lm_check;
use crate::text::filler::remove_fillers;
use crate::text::hallucination::check_hallucination;
use crate::text::merge::merge_chunks;
use crate::text::sentences::split_sentences_v2;
use crate::types::{
    CaptionOptions, Language, LlmMode, PipelineResult, ProgressEvent, ProgressPhase, TimedText,
};

fn round3(v: f64) -> f64 { (v * 1000.0).round() / 1000.0 }

/// Run the caption engine on timeline audio. The caller owns placement of
/// `result.segments` as caption layers; no other artifact is produced.
pub fn run_pipeline(
    audio_path: &Path,
    options: &CaptionOptions,
    engines: &EngineBundle,
    cfg: &PipelineConfig,
    mut progress: impl FnMut(ProgressEvent),
    cancel: impl Fn() -> bool,
) -> Result<PipelineResult, CaptionError> {
    let requested_language = options.requested_language.as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .map(str::to_ascii_lowercase);
    if let Some(code) = requested_language.as_deref() {
        if !is_supported_language(code) {
            return Err(CaptionError::new(
                crate::error::ErrorCode::InvalidAudio,
                "language",
                format!("unsupported language code: {code}"),
            ));
        }
    }
    let mut logger = PipelineLogger::new(
        audio_path.file_name().and_then(|n| n.to_str()).unwrap_or("audio")
    );
    logger.start_run();

    macro_rules! emit {
        ($phase:expr, $stage:expr, $pct:expr) => {{
            let e = ProgressEvent::new($phase, $stage, $pct);
            progress(e);
        }};
    }

    macro_rules! fail {
        ($e:expr) => {{
            let e = $e;
            emit!(ProgressPhase::Failed, "Failed", -1);
            logger.end_run(Some(e.message.clone()));
            return Err(e);
        }};
    }

    emit!(ProgressPhase::Init, "Initializing via Audio Analyzer", 5);

    let audio = match decode_wav(audio_path) {
        Ok(a) => a,
        Err(e) => fail!(e),
    };
    let audio_duration_s = audio.duration_s();

    emit!(ProgressPhase::Quality, "Estimating Audio Quality", 10);
    let metrics = measure_audio_quality_safe(&audio.samples, audio.sample_rate);
    let adaptive = adaptive_thresholds(metrics.snr_db, metrics.speech_rate, cfg);
    let is_strict = metrics.snr_db < 10.0;

    let mut warnings: Vec<String> = Vec::new();

    // Speaker diarization is optional and explicitly requested. A missing
    // backend or model install never fails caption generation: it surfaces
    // as a visible warning so the user can see what did not run.
    let mut speaker_attribution = crate::speakers::SpeakerAttribution::unavailable();
    if options.detect_speakers {
        emit!(ProgressPhase::Quality, "Detecting Speakers", 12);
        if cancel() {
            fail!(CaptionError::new(crate::error::ErrorCode::Cancelled, "diarize", "cancelled by user"));
        }
        match engines.diarizer.as_deref() {
            Some(d) => match d.diarize(&audio.samples) {
                Ok(a) => speaker_attribution = a,
                Err(e) => warnings.push(format!("speaker_detection_failed:{}", e.message)),
            },
            None => warnings.push("speaker_detection_unavailable".to_string()),
        }
        if speaker_attribution.method == crate::speakers::SpeakerMethod::LocalDiarization
            && speaker_attribution.speaker_count() == 0
        {
            warnings.push("speaker_detection_found_no_speakers".to_string());
        }
    }

    emit!(ProgressPhase::Chunking, "Chunking Audio", 15);
    let mut chunks = overlap_chunk(&audio, is_strict);
    let total = chunks.len();
    // Acoustic evidence collected per chunk, in source-media time.
    let mut word_evidence: Vec<WordEvidence> = Vec::new();
    let mut previous_final_text: Option<String> = None;
    let mut detected_languages: Vec<String> = Vec::new();

    for (i, chunk) in chunks.iter_mut().enumerate() {
        if cancel() {
            fail!(CaptionError::new(crate::error::ErrorCode::Cancelled, "chunk", "cancelled by user"));
        }
        let pct = 15 + ((i as f64 / total.max(1) as f64) * 50.0) as i32;
        emit!(ProgressPhase::Chunk, format!("Processing Chunk {}/{}", i + 1, total), pct);

        if let Err(e) = apply_fade(&mut chunk.samples, audio.sample_rate, 50) { fail!(e); }

        let timed = match engines.transcriber.transcribe_timed(&chunk.samples, chunk.start_time) {
            Ok(t) => t,
            Err(e) => fail!(e),
        };
        // Token times are already in source-media time; reconstruct BPE pieces
        // into words within this chunk's source window.
        let evidence = dedupe_and_make_monotonic(reconstruct_words(
            &timed.tokens,
            0.0,
            chunk.start_time,
            chunk.end_time,
        ));
        word_evidence.extend(evidence.iter().cloned());
        let raw_text = timed.text.trim().to_string();
        chunk.raw_text = Some(raw_text.clone());
        if raw_text.trim().is_empty() {
            // B-13: empty transcript chunks are appended but never logged.
            continue;
        }

        // Detection is evidence, never a copy of the request. Whisper supplies
        // an independent code when auto-detection ran; otherwise the script
        // detector is a clearly limited fallback for the legacy prompt path.
        let fallback = detect_language(
            &raw_text.split_whitespace().map(str::to_string).collect::<Vec<_>>(),
        );
        let detected_code = timed.detected_language.as_deref()
            .filter(|code| is_supported_language(code))
            .map(str::to_string)
            .unwrap_or_else(|| fallback.as_str().to_string());
        let detected = legacy_language(&detected_code);
        if fallback == Language::Hinglish && !detected_languages.iter().any(|c| c == "hinglish") {
            detected_languages.push("hinglish".to_string());
        }
        if !detected_languages.iter().any(|c| c == &detected_code) {
            detected_languages.push(detected_code.clone());
        }
        chunk.language = Some(detected);

        let clean = remove_fillers(&raw_text);
        let mode = if is_strict { LlmMode::Critical } else { LlmMode::Normal };
        let mut refined = match refine_transcript(&clean, detected, mode, options.target_lang, cfg, engines.refiner.as_ref()) {
            Ok(t) => t,
            Err(e) => fail!(e),
        };

        if options.target_lang != Language::Hinglish && !check_hallucination(&clean, &refined) {
            refined = clean.clone();
        }

        // Evidence-based gate: unlike the old constant-score gate this can
        // actually reject a chunk. Missing evidence is a warning, not a pass.
        let quality_target = requested_language.as_deref()
            .map(legacy_language)
            .unwrap_or(detected);
        let quality = validate_chunk(&QualityInput {
            raw_text: &raw_text,
            final_text: &refined,
            evidence: &evidence,
            chunk_start: chunk.start_time,
            chunk_end: chunk.end_time,
            detected,
            target: quality_target,
            previous_final_text: previous_final_text.as_deref(),
        });
        warnings.extend(quality.warnings().iter().cloned());
        let (score, final_text) = if quality.is_rejected() {
            (0.0f64, String::new())
        } else {
            let lm = lightweight_lm_check(&refined, Some(detected.detected_name()));
            let threshold = determine_confidence_threshold(&refined, &adaptive, cfg);
            let score = if lm > 0.9 {
                lm
            } else {
                compute_dual_score(&clean, &refined, cfg, options.scoring_mode)
            };
            let final_text = if score >= threshold {
                refined.clone()
            } else if score >= cfg.values.min_score_fallback {
                clean.clone()
            } else {
                String::new()
            };
            (score, final_text)
        };
        chunk.score = score;
        chunk.final_text = Some(final_text.clone());
        previous_final_text = Some(final_text.clone());

        logger.log_chunk(ChunkLog {
            index: i,
            lang: detected_code.clone(),
            raw: clean,
            refined,
            final_text,
            score,
        });
    }

    emit!(ProgressPhase::Merge, "Merging Timelines", 70);
    let merged = merge_chunks(&chunks);

    emit!(ProgressPhase::Sentences, "Splitting Sentences", 80);
    let evidence = dedupe_and_make_monotonic(word_evidence);
    let mut segments = Vec::new();
    let mut previous_end: f64 = 0.0;
    for seg in &merged.segments {
        if cancel() {
            fail!(CaptionError::new(crate::error::ErrorCode::Cancelled, "sentences", "cancelled by user"));
        }
        let sentences = split_sentences_v2(
            &seg.text, &[], is_strict,
            cfg.values.sentence_max_words, cfg.values.sentence_max_words_strict,
        );
        // Chunk windows may overlap. Never reuse already published time.
        let start = seg.start.max(previous_end);
        let end = seg.end.min(audio_duration_s);
        let aligned = if evidence.is_empty() {
            // With no acoustic anchors the configured aligner owns the fallback.
            // Divide by word count rather than treating sentences as equal length.
            let total = sentences.iter().map(|s| s.split_whitespace().count()).sum::<usize>();
            let mut count = 0;
            let windows: Vec<TimedText> = sentences.iter().filter_map(|text| {
                let n = text.split_whitespace().count();
                if n == 0 { return None; }
                let a = start + (end - start) * count as f64 / total as f64;
                count += n;
                let b = if count == total { end } else { start + (end - start) * count as f64 / total as f64 };
                Some(TimedText { text: text.clone(), start: a, end: b })
            }).collect();
            match engines.aligner.align(&windows, audio_duration_s) {
                Ok(s) => s,
                Err(e) => fail!(e),
            }
        } else {
            align_sentences_with_evidence(&sentences, start, end, &evidence)
        };
        if let Some(last) = aligned.last() { previous_end = last.end; }
        segments.extend(aligned);
    }

    emit!(ProgressPhase::Align, "Word-Level Alignment", 85);
    emit!(ProgressPhase::Validate, "Validating Alignments", 90);
    if let Err(e) = validate_timing(&segments, audio_duration_s) { fail!(e); }
    let timing_valid = validate_alignment(&segments, &adaptive, cfg);
    if !timing_valid {
        warnings.push("alignment_quality_below_threshold".to_string());
    }
    let interpolated = segments.iter()
        .flat_map(|segment| segment.words.iter())
        .filter(|word| word.alignment == crate::types::AlignmentMethod::Interpolated)
        .count();
    if interpolated > 0 {
        warnings.push(format!("interpolated_word_timing:{interpolated}"));
    }
    if requested_language.is_none() && detected_languages.is_empty() {
        warnings.push("language_detection_unavailable".to_string());
    }
    if segments.is_empty() {
        warnings.push("no_caption_segments".to_string());
    }

    emit!(ProgressPhase::Power, "Analyzing Power Words", 92);
    detect_power_words(&mut segments, options.intensity, cfg);

    // Only a requested diarization run gets its own progress phase; the
    // default (no-speakers) sequence stays reference-identical (D-11).
    if options.detect_speakers {
        emit!(ProgressPhase::Power, "Assigning Speakers", 95);
    }
    crate::speakers::assign_word_speakers(&mut segments, &speaker_attribution);
    let overlap_words = segments.iter()
        .flat_map(|segment| segment.words.iter())
        .filter(|word| word.speaker_overlap)
        .count();
    if overlap_words > 0 {
        warnings.push(format!("overlapping_speech:{overlap_words}"));
    }
    let speaker_count = if options.detect_speakers
        && speaker_attribution.method == crate::speakers::SpeakerMethod::LocalDiarization
    {
        Some(speaker_attribution.speaker_count())
    } else {
        None
    };

    emit!(ProgressPhase::Complete, "Completed", 100);
    // End the run on success as well as on failure: without this the duration
    // metric is always 0 and JSONL logging never runs for a successful job.
    logger.end_run(None);
    let summary = logger.summary();
    warnings.sort();
    warnings.dedup();
    let detected_language = detected_languages.iter()
        .find(|code| *code != "hinglish")
        .cloned();
    let mixed = detected_languages.len() > 1
        || detected_languages.iter().any(|code| code == "hinglish");
    let result = PipelineResult::success(segments, summary, audio_duration_s)
        .with_language_evidence(
            requested_language,
            detected_language,
            detected_languages,
            mixed,
        )
        .with_speaker_count(speaker_count)
        .with_warnings(warnings);
    debug_assert!(result.has_no_export_fields());
    Ok(result)
}
