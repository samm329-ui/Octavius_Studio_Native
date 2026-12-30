//! Real whisper.cpp transcription, enabled by the `backend-whisper` feature.
//! The model file is supplied by the Model Manager (verified before install).
//! Inference is fully offline: no network call occurs on this path.
//!
//! Token timestamps and token probabilities are read from whisper.cpp. Both
//! are OPTIONAL inference evidence: when they are absent or invalid the
//! engine falls back to explicitly labelled interpolation.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::alignment::evidence::RawToken;
use crate::error::{CaptionError, ErrorCode};
use crate::inference::{TimedTranscript, Transcriber};

pub struct WhisperTranscriber {
    state: Mutex<whisper_rs::WhisperState>,
    language: Option<String>,
    threads: i32,
    auto_detect: bool,
    cancel: Mutex<Option<Arc<AtomicBool>>>,
    model_name: String,
    eot_token: i32,
}

/// Available physical memory, when the operating system exposes it.
#[cfg(windows)]
fn available_memory_bytes() -> Option<u64> {
    #[repr(C)]
    struct MemoryStatus {
        length: u32, load: u32, total_phys: u64, available_phys: u64,
        total_page: u64, available_page: u64, total_virtual: u64,
        available_virtual: u64, available_extended: u64,
    }
    #[link(name = "kernel32")]
    extern "system" { fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32; }
    let mut status: MemoryStatus = unsafe { std::mem::zeroed() };
    status.length = std::mem::size_of::<MemoryStatus>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 { Some(status.available_phys) } else { None }
}

#[cfg(target_os = "linux")]
fn available_memory_bytes() -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = info.lines().find(|line| line.starts_with("MemAvailable:"))?;
    line.split_whitespace().nth(1)?.parse::<u64>().ok()?.checked_mul(1024)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn available_memory_bytes() -> Option<u64> { None }

fn validate_input(samples: &[f32], offset_s: f64) -> Result<(), CaptionError> {
    let finite = samples.iter().all(|sample| sample.is_finite());
    if samples.is_empty() || !finite || !offset_s.is_finite() || offset_s < 0.0 {
        tracing::warn!(samples = samples.len(), finite, offset_s, "invalid Whisper audio input");
        return Err(CaptionError::new(ErrorCode::InvalidAudio, "whisper", "empty or invalid audio input"));
    }
    Ok(())
}

/// Whisper's native time unit is 10 ms (centiseconds).
const TIME_UNIT_S: f64 = 0.01;

impl WhisperTranscriber {
    pub fn new(model_path: &Path, language: Option<&str>) -> Result<Self, CaptionError> {
        let model_name = model_path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        tracing::info!(model = %model_name, available_bytes = ?available_memory_bytes(), "initializing Whisper model");
        let path = model_path.to_str().ok_or_else(|| {
            CaptionError::new(ErrorCode::IoError, "whisper", "model path is not valid UTF-8")
        })?;
        let ctx = WhisperContext::new_with_params(path, WhisperContextParameters::default())
            .map_err(|e| CaptionError::new(
                ErrorCode::ModelNotInstalled, "whisper", format!("cannot load model: {e}"),
            ))?;
        let state = ctx.create_state().map_err(|e| CaptionError::new(
            ErrorCode::TranscriptionFailed, "whisper", format!("cannot create state: {e}"),
        ))?;
        let requested = language.map(str::trim).filter(|code| !code.is_empty());
        if let Some(code) = requested {
            if !crate::language::is_supported_language(code) {
                return Err(CaptionError::new(
                    ErrorCode::InvalidAudio,
                    "whisper",
                    format!("unsupported Whisper language code: {code}"),
                ));
            }
        }
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().min(8) as i32).unwrap_or(4);
        Ok(Self {
            state: Mutex::new(state),
            language: requested.map(str::to_string),
            threads,
            auto_detect: requested.is_none(),
            cancel: Mutex::new(None),
            model_name, eot_token: ctx.token_eot(),
        })
    }

    fn infer(&self, samples: &[f32], offset_s: f64) -> Result<TimedTranscript, CaptionError> {
        validate_input(samples, offset_s)?;
        let mut state = self.state.lock().map_err(|_| {
            CaptionError::new(ErrorCode::TranscriptionFailed, "whisper", "state lock poisoned")
        })?;
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_n_threads(self.threads);
        params.set_translate(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_special(false);
        params.set_language(self.language.as_deref());
        // EXPERIMENTAL in whisper-rs, but it is the only acoustic word-timing
        // source we have. Missing/zero values are handled downstream.
        params.set_token_timestamps(true);
        let cancel = self.cancel.lock().ok().and_then(|slot| slot.clone());
        if let Some(flag) = cancel.clone() {
            params.set_abort_callback_safe(move || flag.load(Ordering::SeqCst));
        }
        tracing::info!(model = %self.model_name, threads = self.threads, samples = samples.len(),
            duration_s = samples.len() as f64 / crate::types::AUDIO_SAMPLE_RATE as f64,
            finite = true, offset_s, available_bytes = ?available_memory_bytes(), "starting Whisper inference");
        let started = std::time::Instant::now();
        if let Err(error) = state.full(params, samples) {
            tracing::error!(model = %self.model_name, threads = self.threads, samples = samples.len(),
                elapsed_ms = started.elapsed().as_millis() as u64, available_bytes = ?available_memory_bytes(), error = %error,
                "Whisper inference failed");
            if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                return Err(CaptionError::new(ErrorCode::Cancelled, "whisper", "cancelled by user"));
            }
            return Err(CaptionError::new(ErrorCode::TranscriptionFailed, "whisper", format!("inference failed: {error}")));
        }
        let detected_language = if self.auto_detect {
            state.full_lang_id_from_state().ok()
                .and_then(|id| whisper_rs::get_lang_str(id))
                .map(str::to_string)
        } else {
            None
        };
        let n = state.full_n_segments().map_err(|e| CaptionError::new(
            ErrorCode::TranscriptionFailed, "whisper", format!("segment count failed: {e}"),
        ))?;

        let mut parts: Vec<String> = Vec::new();
        let mut raw_tokens: Vec<RawToken> = Vec::new();
        for i in 0..n {
            let text = state.full_get_segment_text_lossy(i).map_err(|e| CaptionError::new(
                ErrorCode::TranscriptionFailed, "whisper", format!("segment text failed: {e}"),
            ))?;
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
            let seg_start = state.full_get_segment_t0(i).unwrap_or(0) as f64 * TIME_UNIT_S + offset_s;
            let seg_end = state.full_get_segment_t1(i).unwrap_or(0) as f64 * TIME_UNIT_S + offset_s;
            let token_count = state.full_n_tokens(i).unwrap_or(0);
            let mut tokens = Vec::with_capacity(token_count.max(0) as usize);
            // Whisper tokens can split a UTF-8 character across token boundaries.
            // Decode the combined bytes before handing text to word alignment.
            let mut pending = Vec::<u8>::new();
            let mut pending_start = f64::INFINITY;
            let mut pending_end = f64::NEG_INFINITY;
            let mut pending_probability: Option<f32> = None;
            for j in 0..token_count {
                let data = match state.full_get_token_data(i, j) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if data.id >= self.eot_token { continue; }
                let bytes = match state.full_get_token_bytes(i, j) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if bytes.starts_with(b"<|") { continue; }
                let probability = if data.p.is_finite() && (0.0..=1.0).contains(&data.p) {
                    Some(data.p)
                } else {
                    None
                };
                let t0 = data.t0 as f64 * TIME_UNIT_S + offset_s;
                let t1 = data.t1 as f64 * TIME_UNIT_S + offset_s;
                if t1 > t0 && t0 >= seg_start - 0.02 && t1 <= seg_end + 0.02 {
                    pending_start = pending_start.min(t0);
                    pending_end = pending_end.max(t1);
                }
                if pending_probability.is_none() { pending_probability = probability; }
                pending.extend_from_slice(&bytes);
                if let Ok(text) = std::str::from_utf8(&pending) {
                    let (t0, t1) = if pending_end > pending_start {
                        (pending_start, pending_end)
                    } else {
                        (f64::NAN, f64::NAN)
                    };
                    tokens.push(RawToken { text: text.to_owned(), t0, t1, probability: pending_probability });
                    pending.clear();
                    pending_start = f64::INFINITY;
                    pending_end = f64::NEG_INFINITY;
                    pending_probability = None;
                }
            }
            raw_tokens.extend(tokens);
        }
        Ok(TimedTranscript {
            text: parts.join(" "),
            tokens: raw_tokens,
            start_s: offset_s,
            end_s: offset_s + samples.len() as f64 / crate::types::AUDIO_SAMPLE_RATE as f64,
            detected_language,
        })
    }
}

impl Transcriber for WhisperTranscriber {
    fn transcribe(&self, samples: &[f32]) -> Result<String, CaptionError> {
        Ok(self.infer(samples, 0.0)?.text)
    }

    fn set_cancel_flag(&self, flag: Arc<AtomicBool>) {
        if let Ok(mut slot) = self.cancel.lock() {
            *slot = Some(flag);
        }
    }

    fn transcribe_timed(
        &self,
        samples: &[f32],
        offset_s: f64,
    ) -> Result<TimedTranscript, CaptionError> {
        self.infer(samples, offset_s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_audio_is_rejected_before_inference() {
        assert!(validate_input(&[], 0.0).is_err());
        assert!(validate_input(&[f32::NAN], 0.0).is_err());
        assert!(validate_input(&[0.0], f64::INFINITY).is_err());
        assert!(validate_input(&[0.0], 0.0).is_ok());
    }

    #[test]
    fn language_codes_are_explicit() {
        assert!(crate::language::is_supported_language("en"));
        assert!(crate::language::is_supported_language("hi"));
        assert!(crate::language::is_supported_language("ja"));
        assert!(crate::language::is_supported_language("sw"));
        assert!(!crate::language::is_supported_language("hinglish"));
    }

    #[test]
    fn whisper_time_unit_is_ten_milliseconds() {
        assert!((TIME_UNIT_S - 0.01).abs() < f64::EPSILON);
    }
}
