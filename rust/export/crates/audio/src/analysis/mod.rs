//! Authoritative audio analysis.
//!
//! One entry point — [`analyze`] — turns decoded PCM into every measurement the
//! editor's analysis surfaces consume: sample levels, true peak, BS.1770
//! loudness (momentary / short-term / integrated / LRA), waveform envelopes at
//! several resolutions, one FFT spectrum, the stereo field and the clipping /
//! silence regions used by the timeline markers and auto-cut panel.
//!
//! Design rules:
//!
//! - **Pure and stateless.** No hidden caches, no globals, no threads: the
//!   caller decides when to re-run and what to keep. Re-analysis of an edited
//!   clip is therefore just another call, and it cannot block the audio callback
//!   because it never touches the playback session.
//! - **Nothing is re-rendered.** Analysis consumes PCM that was decoded for it
//!   (or the mixer's own output); it never asks the project to render again.
//! - **Sections are opt-in.** A caller that only wants waveform peaks does not
//!   pay for true-peak interpolation or K-weighting.
//! - **Typed absence.** Unsupported inputs return `None` fields rather than
//!   sentinel numbers (except `-inf` dB, which is the correct measurement for
//!   digital silence and is what every existing graph already handles).

pub mod channel_waveform;
pub mod detect;
pub mod loudness;
pub mod spectrum;
pub mod stereo;
pub mod waveform;

use serde::{Deserialize, Serialize};

pub use detect::{DetectionReport, DetectOptions, Region};
pub use loudness::{Loudness, TruePeak};
pub use spectrum::Spectrum;
pub use stereo::StereoReport;
pub use waveform::WaveformLevel;

/// Bumped whenever a numeric definition changes, so cached payloads on the
/// frontend side can be invalidated without guessing.
pub const ANALYSIS_VERSION: u32 = 2;

/// Decoded PCM in planar form (one `Vec` per channel, all the same length).
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub sample_rate: u32,
    pub channels: Vec<Vec<f32>>,
    pub frames: usize,
}

impl Pcm {
    pub fn new(sample_rate: u32, channels: Vec<Vec<f32>>) -> Self {
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        Self {
            sample_rate: sample_rate.max(1),
            channels,
            frames,
        }
    }

    /// De-interleave `channel_count`-channel PCM.
    pub fn from_interleaved(samples: &[f32], sample_rate: u32, channel_count: usize) -> Self {
        let ch = channel_count.max(1);
        if samples.is_empty() {
            return Self::new(sample_rate, vec![Vec::new(); ch]);
        }
        let frames = samples.len() / ch;
        let mut channels = vec![Vec::with_capacity(frames); ch];
        for frame in 0..frames {
            for (c, out) in channels.iter_mut().enumerate() {
                out.push(samples[frame * ch + c]);
            }
        }
        Self {
            sample_rate: sample_rate.max(1),
            channels,
            frames,
        }
    }

    /// Fallible de-interleave. The whole-file analysis path used `from_interleaved`
    /// above: for the 663 s fixture each planar channel is 127,273,614 bytes,
    /// and `Vec::with_capacity` aborts the process when that allocation fails.
    /// Return a typed error instead so the analysis command can fail loudly
    /// while the editor stays alive.
    pub fn try_from_interleaved(
        samples: &[f32],
        sample_rate: u32,
        channel_count: usize,
    ) -> anyhow::Result<Self> {
        let ch = channel_count.max(1);
        if samples.is_empty() {
            return Ok(Self::new(sample_rate, vec![Vec::new(); ch]));
        }
        let frames = samples.len() / ch;
        let mut channels = Vec::with_capacity(ch);
        for _ in 0..ch {
            let mut plane = Vec::new();
            if plane.try_reserve_exact(frames).is_err() {
                let bytes = frames.saturating_mul(std::mem::size_of::<f32>());
                ner_protocol::resource_pressure::record_allocation_pressure(
                    ner_protocol::resource_pressure::AllocationPressure {
                        tag: "audio_analysis_planar_pcm",
                        requested_bytes: bytes,
                    },
                );
                anyhow::bail!("audio analysis planar PCM allocation failed ({bytes} bytes)");
            }
            plane.resize(frames, 0.0);
            channels.push(plane);
        }
        for frame in 0..frames {
            for (c, out) in channels.iter_mut().enumerate() {
                out[frame] = samples[frame * ch + c];
            }
        }
        Ok(Self {
            sample_rate: sample_rate.max(1),
            channels,
            frames,
        })
    }

    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }

    pub fn duration_secs(&self) -> f64 {
        self.frames as f64 / self.sample_rate.max(1) as f64
    }
}

/// Which measurements to produce. Sections are opt-in; the defaults are the
/// cheap ones (levels + waveform) so a first paint stays fast.
///
/// Wire format is camelCase (matches every TS consumer of
/// `octavius_audio_analyze` — the Tauri shell maps the command's own
/// arguments, but NOT nested structs, which go through plain serde).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AnalysisOptions {
    /// Waveform columns in the finest level (0 = skip waveforms).
    pub waveform_buckets: usize,
    /// Extra pyramid levels (1 = finest level only).
    pub waveform_levels: usize,
    /// FFT size for the single spectrum (0 = skip). Must be a power of two.
    pub spectrum_fft_size: usize,
    /// Window centre in seconds; `None` = middle of the file.
    pub spectrum_position_sec: Option<f64>,
    pub loudness: bool,
    pub true_peak: bool,
    pub stereo: bool,
    pub detection: bool,
    pub detect: DetectOptions,
}

impl Default for AnalysisOptions {
    fn default() -> Self {
        Self {
            waveform_buckets: 1024,
            waveform_levels: 1,
            spectrum_fft_size: 0,
            spectrum_position_sec: None,
            loudness: false,
            true_peak: false,
            stereo: false,
            detection: false,
            detect: DetectOptions::default(),
        }
    }
}

impl AnalysisOptions {
    /// Everything the Analysis Drawer shows.
    pub fn full() -> Self {
        Self {
            waveform_buckets: 2048,
            waveform_levels: 3,
            spectrum_fft_size: 2048,
            loudness: true,
            true_peak: true,
            stereo: true,
            detection: true,
            ..Self::default()
        }
    }
}

/// Sample-peak and RMS levels, per channel and combined.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Levels {
    /// Loudest sample across all channels, dBFS (`-inf` for silence).
    pub peak_db: f64,
    /// RMS across all channels, dBFS.
    pub rms_db: f64,
    pub channel_peak_db: Vec<f64>,
    pub channel_rms_db: Vec<f64>,
}

fn db(x: f64) -> f64 {
    if x > 0.0 {
        20.0 * x.log10()
    } else {
        f64::NEG_INFINITY
    }
}

impl Levels {
    pub fn measure(pcm: &Pcm) -> Self {
        let mut channel_peak_db = Vec::with_capacity(pcm.channels.len());
        let mut channel_rms_db = Vec::with_capacity(pcm.channels.len());
        let mut peak = 0.0f64;
        let mut mean_squares = 0.0f64;
        for ch in &pcm.channels {
            let mut p = 0.0f64;
            let mut sum_sq = 0.0f64;
            for &s in ch {
                let a = (s as f64).abs();
                if a > p {
                    p = a;
                }
                sum_sq += (s as f64) * (s as f64);
            }
            let ms = if ch.is_empty() {
                0.0
            } else {
                sum_sq / ch.len() as f64
            };
            mean_squares += ms;
            peak = peak.max(p);
            channel_peak_db.push(db(p));
            channel_rms_db.push(db(ms.sqrt()));
        }
        let combined_ms = if pcm.channels.is_empty() {
            0.0
        } else {
            mean_squares / pcm.channels.len() as f64
        };
        Self {
            peak_db: db(peak),
            rms_db: db(combined_ms.sqrt()),
            channel_peak_db,
            channel_rms_db,
        }
    }
}

/// The full analysis payload. Optional sections are `None` when not requested
/// or not applicable (e.g. stereo on a mono source).
///
/// Wire format is camelCase, matching the TS `AudioAnalysisReport`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisReport {
    pub analysis_version: u32,
    pub sample_rate: u32,
    pub channel_count: usize,
    pub frames: usize,
    pub duration_secs: f64,
    pub levels: Levels,
    pub loudness: Option<Loudness>,
    pub true_peak: Option<TruePeak>,
    /// Waveform pyramid: index 0 is the finest level.
    pub waveform: Vec<WaveformLevel>,
    pub spectrum: Option<Spectrum>,
    pub stereo: Option<StereoReport>,
    pub detection: Option<DetectionReport>,
}

/// Decode a stored audio file into planar PCM through the mixer's existing
/// decoder chain (symphonia, then the shared ffmpeg fallback). No second
/// decoder: analysis sees exactly the samples playback and export see.
pub fn decode_file_to_pcm(path: &std::path::Path) -> anyhow::Result<Pcm> {
    // Only `decode_audio_file` is used, and it does not read the mixer's target
    // format — the source rate/channels come back untouched so the report
    // describes the file, not the export target.
    let mixer = crate::AudioMixer::new(48_000, 2);
    let decoded = mixer.decode_audio_file(path)?;
    Pcm::try_from_interleaved(
        &decoded.samples,
        decoded.sample_rate,
        decoded.channels.max(1) as usize,
    )
}

/// Decode an oversized audio file into a decimated PCM view in BOUNDED time
/// windows. Used by the waveform-bytes IPC path so a long clip never ships a
/// 100+ MiB WAV, base64-encodes it to 160+ MB, and makes the frontend decode
/// the whole clip again into JS Float32 arrays.
///
/// Decimation averages each group of `source_rate / target_rate` frames, so it
/// is a cheap anti-alias filter, not a raw stride. Peak memory is one window.
pub fn decode_file_to_decimated_pcm(
    path: &std::path::Path,
    target_rate: u32,
) -> anyhow::Result<(Vec<f32>, u32, usize)> {
    const MAX_WINDOW_MS: f64 = 32_000.0;
    const MAX_WINDOWS: usize = 4096;
    let mixer = crate::AudioMixer::new(48_000, 2);
    let mut out = Vec::new();
    let mut out_rate = target_rate.max(1);
    let mut out_channels = 2usize;
    let mut cursor_ms = 0.0f64;

    for _ in 0..MAX_WINDOWS {
        let (decoded, actual_start_ms) =
            mixer.decode_audio_range(path, cursor_ms, Some(cursor_ms + MAX_WINDOW_MS))?;
        if decoded.samples.is_empty() {
            break;
        }
        let rate = decoded.sample_rate.max(1);
        let channels = decoded.channels.max(1) as usize;
        let factor_u32 = (rate / target_rate.max(1)).max(1);
        let factor = factor_u32 as usize;
        out_rate = rate / factor_u32;
        out_channels = channels;
        let window_frames = (MAX_WINDOW_MS / 1000.0 * rate as f64).round() as usize;
        let lead_frames = ((cursor_ms - actual_start_ms).max(0.0) / 1000.0 * rate as f64)
            .round()
            .max(0.0) as usize;
        let start_sample = lead_frames.saturating_mul(channels);
        let end_sample = start_sample
            .saturating_add(window_frames.saturating_mul(channels))
            .min(decoded.samples.len());
        if start_sample >= end_sample {
            break;
        }
        let slice = &decoded.samples[start_sample..end_sample];
        let frames = slice.len() / channels;
        let produced = frames.div_ceil(factor).saturating_mul(channels);
        if out.try_reserve(produced).is_err() {
            anyhow::bail!("decimated audio allocation failed for {}", path.display());
        }
        for frame in (0..frames).step_by(factor) {
            for c in 0..channels {
                let mut sum = 0.0f32;
                let mut n = 0usize;
                for k in 0..factor {
                    if let Some(&sample) = slice.get((frame + k).saturating_mul(channels) + c) {
                        sum += sample;
                        n += 1;
                    }
                }
                out.push(if n > 0 { sum / n as f32 } else { 0.0 });
            }
        }
        let got_ms = frames as f64 / rate as f64 * 1000.0;
        if got_ms + 1.0 < MAX_WINDOW_MS {
            break;
        }
        cursor_ms += MAX_WINDOW_MS;
    }
    Ok((out, out_rate, out_channels))
}

/// Build a fine waveform envelope in BOUNDED time windows.
///
/// `decode_file_to_pcm` materialises the whole source as interleaved AND
/// planar `Vec<f32>`. For the 663 s stereo fixture that is ~254 MB per copy,
/// and Vec growth across 128 MiB aborted the editor
/// (`STATUS_STACK_BUFFER_OVERRUN`) during post-attach hydration. This path
/// reuses the SAME decoder chain via `decode_audio_range`, folds each window
/// straight into buckets, and keeps peak memory proportional to one window
/// (~32 s, ~12 MB) rather than to clip length. Bucket width is uniform, so the
/// cached level stays compatible with `slice_and_merge` at any zoom.
pub fn decode_file_to_waveform(
    path: &std::path::Path,
    buckets_per_sec: usize,
) -> anyhow::Result<(WaveformLevel, u32)> {
    const MAX_WINDOW_MS: f64 = 32_000.0;
    // 4096 windows × 32 s = 36 h of audio — a hard guard against a codec that
    // reports progress forever without advancing.
    const MAX_WINDOWS: usize = 4096;

    let mixer = crate::AudioMixer::new(48_000, 2);
    let mut buckets = Vec::new();
    let mut total_frames = 0usize;
    let mut frames_per_bucket = 1usize;
    let mut sample_rate = 48_000u32;
    let mut cursor_ms = 0.0f64;

    for _ in 0..MAX_WINDOWS {
        let (decoded, actual_start_ms) =
            mixer.decode_audio_range(path, cursor_ms, Some(cursor_ms + MAX_WINDOW_MS))?;
        if decoded.samples.is_empty() {
            break;
        }
        let rate = decoded.sample_rate.max(1);
        sample_rate = rate;
        let channels = decoded.channels.max(1) as usize;
        frames_per_bucket = (rate as f64 / buckets_per_sec.max(1) as f64)
            .round()
            .max(1.0) as usize;
        let window_frames = (MAX_WINDOW_MS / 1000.0 * rate as f64).round() as usize;

        // `decode_audio_range` seeks to `start - 250 ms` for coverage; drop
        // the leading overlap so adjacent windows never double-count samples.
        let lead_frames = ((cursor_ms - actual_start_ms).max(0.0) / 1000.0 * rate as f64)
            .round()
            .max(0.0) as usize;
        let start_sample = lead_frames.saturating_mul(channels);
        let end_sample = start_sample
            .saturating_add(window_frames.saturating_mul(channels))
            .min(decoded.samples.len());
        if start_sample >= end_sample {
            break;
        }
        let slice = &decoded.samples[start_sample..end_sample];
        let frames = slice.len() / channels;
        let columns = frames.div_ceil(frames_per_bucket).max(1);
        // Fold buckets straight from the decoded interleaved samples. The old
        // `Pcm::from_interleaved` made a planar copy (one infallible
        // 6,144,000-byte Vec per 32 s / 48 kHz channel) whose allocation
        // failure aborted the process under commit pressure.
        let level = waveform::waveform_level_interleaved(slice, channels, frames, columns);
        if buckets.try_reserve(level.buckets.len()).is_err() {
            anyhow::bail!("waveform bucket accumulation allocation failed");
        }
        buckets.extend(level.buckets);
        total_frames = total_frames.saturating_add(frames);

        // A short read is the real end of the source; do not seek again.
        let got_ms = frames as f64 / rate as f64 * 1000.0;
        if got_ms + 1.0 < MAX_WINDOW_MS {
            break;
        }
        cursor_ms += MAX_WINDOW_MS;
    }

    Ok((
        WaveformLevel {
            bucket_count: buckets.len(),
            frames_per_bucket,
            frames: total_frames,
            buckets,
        },
        sample_rate,
    ))
}

/// Decode only `[start_sec, end_sec)` into a fine waveform envelope.
///
/// The whole-file path above is correct but makes a full decode a prerequisite
/// for *any* window, so a 30 s window of a long track pays for the whole track.
/// This reads only the requested span, in ≤32 s windows, so peak memory stays
/// proportional to one window and independent of file length. `cancel` is
/// polled between windows so a superseded request stops promptly.
///
/// Returns the level, the sample rate, and the source time the first bucket
/// starts at. Bucket width is uniform (`round(rate / buckets_per_sec)`), so the
/// result is directly comparable to a window sliced from the whole-file level.
pub fn decode_range_to_waveform(
    path: &std::path::Path,
    start_sec: f64,
    end_sec: f64,
    buckets_per_sec: usize,
    cancel: &dyn Fn() -> bool,
) -> anyhow::Result<(WaveformLevel, u32, f64)> {
    const MAX_WINDOW_MS: f64 = 32_000.0;
    const MAX_WINDOWS: usize = 4096;

    let start_ms = start_sec.max(0.0) * 1000.0;
    let end_ms = end_sec.max(0.0) * 1000.0;
    if !(end_ms > start_ms) {
        anyhow::bail!("empty waveform range: {start_sec}..{end_sec}");
    }

    let mixer = crate::AudioMixer::new(48_000, 2);
    let mut buckets = Vec::new();
    let mut total_frames = 0usize;
    let mut frames_per_bucket = 1usize;
    let mut sample_rate = 48_000u32;
    let mut cursor_ms = start_ms;

    for _ in 0..MAX_WINDOWS {
        if cancel() {
            anyhow::bail!("waveform decode cancelled");
        }
        if cursor_ms + 1.0 >= end_ms {
            break;
        }
        let window_end_ms = (cursor_ms + MAX_WINDOW_MS).min(end_ms);
        let (decoded, actual_start_ms) =
            mixer.decode_audio_range(path, cursor_ms, Some(window_end_ms))?;
        if decoded.samples.is_empty() {
            break;
        }
        let rate = decoded.sample_rate.max(1);
        sample_rate = rate;
        let channels = decoded.channels.max(1) as usize;
        frames_per_bucket = (rate as f64 / buckets_per_sec.max(1) as f64)
            .round()
            .max(1.0) as usize;
        let wanted_ms = window_end_ms - cursor_ms;
        let window_frames = (wanted_ms / 1000.0 * rate as f64).round() as usize;

        // `decode_audio_range` seeks to `start - 250 ms` for coverage; drop the
        // leading overlap so adjacent windows never double-count samples.
        let lead_frames = ((cursor_ms - actual_start_ms).max(0.0) / 1000.0 * rate as f64)
            .round()
            .max(0.0) as usize;
        let start_sample = lead_frames.saturating_mul(channels);
        let end_sample = start_sample
            .saturating_add(window_frames.saturating_mul(channels))
            .min(decoded.samples.len());
        if start_sample >= end_sample {
            break;
        }
        let slice = &decoded.samples[start_sample..end_sample];
        let frames = slice.len() / channels;
        if frames == 0 {
            break;
        }
        let columns = frames.div_ceil(frames_per_bucket).max(1);
        let level = waveform::waveform_level_interleaved(slice, channels, frames, columns);
        if buckets.try_reserve(level.buckets.len()).is_err() {
            anyhow::bail!("waveform bucket accumulation allocation failed");
        }
        buckets.extend(level.buckets);
        total_frames = total_frames.saturating_add(frames);

        // Advance by what was actually consumed; a short read is the end of the
        // source (or of the requested range).
        let got_ms = frames as f64 / rate as f64 * 1000.0;
        if got_ms <= 0.0 {
            break;
        }
        if got_ms + 1.0 < wanted_ms {
            break;
        }
        cursor_ms += got_ms;
    }

    Ok((
        WaveformLevel {
            bucket_count: buckets.len(),
            frames_per_bucket,
            frames: total_frames,
            buckets,
        },
        sample_rate,
        start_ms / 1000.0,
    ))
}

/// Decode then analyse a stored file.
pub fn analyze_file(path: &std::path::Path, opts: &AnalysisOptions) -> anyhow::Result<AnalysisReport> {
    let pcm = decode_file_to_pcm(path)?;
    Ok(analyze(&pcm, opts))
}

/// Analyse decoded PCM. This is the only entry point the native shell needs.
pub fn analyze(pcm: &Pcm, opts: &AnalysisOptions) -> AnalysisReport {
    let levels = Levels::measure(pcm);

    let loudness = if opts.loudness && pcm.frames > 0 {
        Some(loudness::measure_loudness(
            &pcm.channels,
            pcm.frames,
            pcm.sample_rate,
        ))
    } else {
        None
    };

    let true_peak = if opts.true_peak && pcm.frames > 0 {
        Some(loudness::true_peak(&pcm.channels))
    } else {
        None
    };

    let waveform = if opts.waveform_buckets > 0 && pcm.frames > 0 {
        waveform::waveform_pyramid(
            &pcm.channels,
            pcm.frames,
            opts.waveform_buckets,
            opts.waveform_levels.max(1),
        )
    } else {
        Vec::new()
    };

    let spectrum = if opts.spectrum_fft_size > 0 && pcm.frames > 0 {
        let position = opts
            .spectrum_position_sec
            .unwrap_or_else(|| pcm.duration_secs() / 2.0);
        spectrum::spectrum_at_sec(
            &pcm.channels,
            pcm.frames,
            pcm.sample_rate,
            position,
            opts.spectrum_fft_size,
        )
    } else {
        None
    };

    let stereo = if opts.stereo && pcm.channels.len() >= 2 {
        stereo::stereo_report(&pcm.channels[0], &pcm.channels[1])
    } else {
        None
    };

    let detection = if opts.detection && pcm.frames > 0 {
        Some(detect::detect(
            &pcm.channels,
            pcm.frames,
            pcm.sample_rate,
            &opts.detect,
        ))
    } else {
        None
    };

    AnalysisReport {
        analysis_version: ANALYSIS_VERSION,
        sample_rate: pcm.sample_rate,
        channel_count: pcm.channels.len(),
        frames: pcm.frames,
        duration_secs: pcm.duration_secs(),
        levels,
        loudness,
        true_peak,
        waveform,
        spectrum,
        stereo,
        detection,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48_000;

    fn sine(frames: usize, hz: f64, amp: f64) -> Vec<f32> {
        (0..frames)
            .map(|i| {
                let t = i as f64 / SR as f64;
                (2.0 * std::f64::consts::PI * hz * t).sin() as f32 * amp as f32
            })
            .collect()
    }

    /// The wire contract consumed by `octavius_audio_analyze`'s TS client
    /// (`native-audio-analysis-client.ts`) is camelCase in both directions:
    /// camelCase options in, camelCase report out. The Tauri shell maps the
    /// command's own arguments, but NOT nested structs, which go through
    /// plain serde — this test pins that so the drawer never reads `undefined`.
    #[test]
    fn wire_format_is_camel_case_both_ways() {
        let opts_json = r#"{
            "waveformBuckets": 1024,
            "waveformLevels": 1,
            "spectrumFftSize": 4096,
            "spectrumPositionSec": null,
            "loudness": true,
            "truePeak": true,
            "stereo": true,
            "detection": false,
            "detect": {
                "clipThresholdDb": -0.3,
                "clipMinDurationSec": 0.003,
                "silenceThresholdDb": -45.0,
                "silenceMinDurationMs": 500.0,
                "maxRegions": 4096
            }
        }"#;
        let opts: AnalysisOptions = serde_json::from_str(opts_json).expect("camelCase options deserialize");
        assert_eq!(4096, opts.spectrum_fft_size);
        assert_eq!(1024, opts.waveform_buckets);
        assert!(opts.loudness && opts.true_peak && opts.stereo);

        let r = analyze(&pcm_fixture(), &AnalysisOptions::full());
        let out = serde_json::to_value(&r).expect("report serializes");
        assert_eq!(u64::from(ANALYSIS_VERSION), out["analysisVersion"].as_u64().expect("analysisVersion"));
        assert!(out["sampleRate"].is_u64());
        assert!(out["durationSecs"].is_f64());
        assert!(out["levels"]["peakDb"].is_number() || out["levels"]["peakDb"].is_null());
        assert!(out["loudness"]["loudnessRangeLu"].is_number());
        assert!(out["spectrum"]["binHz"].is_f64());
        assert_eq!(2048, out["spectrum"]["fftSize"].as_u64().unwrap());
        assert_eq!(1025, out["spectrum"]["binCount"].as_u64().unwrap());
        assert!(out["spectrum"]["zeroPadded"].is_boolean());
        assert!(out["waveform"][0]["bucketCount"].is_u64());
    }

    fn pcm_fixture() -> Pcm {
        let data = sine(SR as usize, 1000.0, 0.5);
        Pcm::new(SR, vec![data.clone(), data])
    }

    #[test]
    fn silence_fixture_is_measured_as_silence() {
        let pcm = Pcm::new(SR, vec![vec![0.0; SR as usize], vec![0.0; SR as usize]]);
        let r = analyze(&pcm, &AnalysisOptions::full());
        assert!(r.levels.peak_db.is_infinite() && r.levels.peak_db < 0.0);
        assert!(r.levels.rms_db.is_infinite());
        assert!((r.duration_secs - 1.0).abs() < 1e-9);
        assert_eq!(
            1,
            r.detection.as_ref().expect("detection").silence.len(),
            "1 s of digital silence is one silence region"
        );
        assert!(r
            .detection
            .as_ref()
            .expect("detection")
            .clipping
            .is_empty());
        assert!(r.waveform[0].buckets.iter().all(|b| b.peak == 0.0));
        // Mono width on a silent stereo field is 0, not a division by zero.
        assert_eq!(0.0, r.stereo.expect("stereo").width);
    }

    #[test]
    fn impulse_fixture_has_a_full_scale_peak_and_low_rms() {
        let frames = 4800;
        let mut data = vec![0.0f32; frames];
        data[1000] = 1.0;
        let pcm = Pcm::new(SR, vec![data]);
        let r = analyze(&pcm, &AnalysisOptions::default());
        assert!((r.levels.peak_db - 0.0).abs() < 1e-9);
        // RMS = sqrt(1/4800) → -36.8 dBFS.
        assert!((r.levels.rms_db + 36.8).abs() < 0.1, "{}", r.levels.rms_db);
        // The bucket containing the impulse must carry the peak.
        let bucket = r.waveform[0]
            .buckets
            .iter()
            .find(|b| b.peak > 0.5)
            .expect("impulse bucket");
        assert!((bucket.max - 1.0).abs() < 1e-6);
        assert_eq!(1, r.waveform[0].buckets.iter().filter(|b| b.peak > 0.0).count());
    }

    #[test]
    fn sine_fixture_matches_analytic_peak_and_rms() {
        let frames = SR as usize;
        let data = sine(frames, 1000.0, 0.5);
        let pcm = Pcm::new(SR, vec![data.clone(), data]);
        let r = analyze(
            &pcm,
            &AnalysisOptions {
                loudness: true,
                true_peak: true,
                ..AnalysisOptions::default()
            },
        );
        // Peak ≈ -6.02 dBFS (quantised by the sample grid, hence the tolerance).
        assert!((r.levels.peak_db + 6.02).abs() < 0.1, "{}", r.levels.peak_db);
        // RMS of a sine = A/√2 → -9.03 dBFS.
        assert!((r.levels.rms_db + 9.03).abs() < 0.1, "{}", r.levels.rms_db);
        assert_eq!(2, r.levels.channel_peak_db.len());
        let tp = r.true_peak.expect("true peak");
        assert!(
            tp.peak_dbtp > r.levels.peak_db - 1e-9,
            "true peak can never be below the sample peak"
        );
        assert!(
            (tp.peak_dbtp - r.levels.peak_db).abs() < 0.1,
            "a bin-centred 1 kHz tone has almost no ISP overshoot"
        );
        assert!(r.loudness.expect("loudness").integrated_lufs.is_finite());
    }

    #[test]
    fn stereo_fixture_reports_the_field() {
        let frames = SR as usize;
        let left = sine(frames, 440.0, 0.5);
        let right = sine(frames, 880.0, 0.5);
        let pcm = Pcm::new(SR, vec![left.clone(), left.clone()]);
        let mono_ish = analyze(&pcm, &AnalysisOptions::full());
        let s = mono_ish.stereo.expect("stereo");
        assert!(s.correlation > 0.999);
        assert!(s.width < 0.001);

        let pcm = Pcm::new(SR, vec![left, right]);
        let wide = analyze(&pcm, &AnalysisOptions::full()).stereo.expect("stereo");
        // Uncorrelated equal-power channels put mid and side at the same RMS,
        // which is the midpoint of the 0 (mono) … 1 (anti-phase) width scale.
        assert!(
            (wide.width - 0.5).abs() < 0.02,
            "independent channels sit at the width midpoint, got {}",
            wide.width
        );
        assert!(wide.correlation.abs() < 0.1);
    }

    #[test]
    fn clipping_fixture_is_reported() {
        let frames = 4800;
        let hard: Vec<f32> = (0..frames)
            .map(|i| if (i / 8) % 2 == 0 { 1.0 } else { -1.0 })
            .collect();
        let pcm = Pcm::new(SR, vec![hard]);
        let r = analyze(&pcm, &AnalysisOptions::full());
        let d = r.detection.expect("detection");
        assert_eq!(1, d.clipping.len(), "{:?}", d.clipping);
        assert!((d.clipping[0].duration_sec - 0.1).abs() < 1e-6);
    }

    #[test]
    fn optional_sections_are_absent_when_not_requested() {
        let pcm = Pcm::new(SR, vec![sine(1000, 440.0, 0.3)]);
        let r = analyze(
            &pcm,
            &AnalysisOptions {
                waveform_buckets: 0,
                waveform_levels: 0,
                spectrum_fft_size: 0,
                loudness: false,
                true_peak: false,
                stereo: false,
                detection: false,
                ..AnalysisOptions::default()
            },
        );
        assert!(r.loudness.is_none());
        assert!(r.true_peak.is_none());
        assert!(r.spectrum.is_none());
        assert!(r.stereo.is_none(), "mono has no stereo field");
        assert!(r.detection.is_none());
        assert!(r.waveform.is_empty());
        assert!(r.levels.peak_db.is_finite());
    }

    #[test]
    fn spectrum_section_is_requested_at_a_position() {
        let frames = SR as usize;
        let data = sine(frames, 2000.0, 1.0);
        let r = analyze(
            &Pcm::new(SR, vec![data]),
            &AnalysisOptions {
                spectrum_fft_size: 4096,
                spectrum_position_sec: Some(0.5),
                ..AnalysisOptions::default()
            },
        );
        let spec = r.spectrum.expect("spectrum");
        let (hz, _) = spec.dominant().expect("dominant");
        assert!((hz - 2000.0).abs() < spec.bin_hz);
        assert!((spec.start_sec - (0.5 - 4096.0 / 2.0 / SR as f64)).abs() < 1e-6);
    }

    #[test]
    fn interleaved_pcm_deinterleaves_in_frame_order() {
        let interleaved = [0.1f32, 0.2, 0.3, 0.4, 0.5, 0.6];
        let pcm = Pcm::from_interleaved(&interleaved, SR, 2);
        assert_eq!(3, pcm.frames);
        assert_eq!(vec![0.1, 0.3, 0.5], pcm.channels[0]);
        assert_eq!(vec![0.2, 0.4, 0.6], pcm.channels[1]);
        assert!((pcm.duration_secs() - 3.0 / SR as f64).abs() < 1e-12);
    }

    /// Performance/memory evidence for the acceptance report. Not a strict
    /// timing gate (host speed varies) — it prints throughput and guards only
    /// against pathological cost. Run with `--nocapture` to see the numbers.
    #[test]
    fn performance_report_for_sixty_seconds_of_stereo() {
        let frames = SR as usize * 60;
        let left = sine(frames, 440.0, 0.4);
        let right = sine(frames, 660.0, 0.4);
        let pcm = Pcm::new(SR, vec![left.clone(), right.clone()]);
        let audio_bytes = (left.len() + right.len()) * std::mem::size_of::<f32>();

        let t0 = std::time::Instant::now();
        let quick = analyze(&pcm, &AnalysisOptions::default());
        let quick_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = std::time::Instant::now();
        let full = analyze(&pcm, &AnalysisOptions::full());
        let full_ms = t1.elapsed().as_secs_f64() * 1000.0;

        let waveform_bytes: usize = full
            .waveform
            .iter()
            .map(|l| l.buckets.len() * std::mem::size_of::<waveform::PeakBucket>())
            .sum();
        let spectrum_bytes = full
            .spectrum
            .as_ref()
            .map(|s| s.magnitude_db.len() * std::mem::size_of::<f32>())
            .unwrap_or(0);
        println!(
            "analysis perf: 60 s stereo 48 kHz ({:.1} MiB PCM) — levels+waveform {:.0} ms, \
             full {:.0} ms; payload ≈ {:.0} KiB (waveform {:.0} KiB, spectrum {:.0} KiB); \
             true-peak interpolated {} samples",
            audio_bytes as f64 / (1024.0 * 1024.0),
            quick_ms,
            full_ms,
            (waveform_bytes + spectrum_bytes) as f64 / 1024.0,
            waveform_bytes as f64 / 1024.0,
            spectrum_bytes as f64 / 1024.0,
            full.true_peak.as_ref().map(|t| t.interpolated_samples).unwrap_or(0),
        );
        assert!(quick.waveform.len() == 1);
        assert!(quick_ms < 5_000.0, "levels+waveform took {quick_ms} ms");
        assert!(full_ms < 30_000.0, "full analysis took {full_ms} ms");
    }

    #[test]
    fn empty_pcm_produces_an_empty_report_instead_of_panicking() {
        let pcm = Pcm::new(SR, vec![Vec::new(), Vec::new()]);
        let r = analyze(&pcm, &AnalysisOptions::full());
        assert_eq!(0, r.frames);
        assert!(r.loudness.is_none(), "no frames → no loudness section");
        assert!(r.true_peak.is_none());
        assert!(r.waveform.is_empty());
        assert!(r.detection.is_none());
        assert!(r.levels.peak_db.is_infinite());
    }
}
