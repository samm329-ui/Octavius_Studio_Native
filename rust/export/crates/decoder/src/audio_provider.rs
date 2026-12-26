use super::*;
use anyhow::{Context, Result};
use std::path::Path;
use std::process::Command as StdCommand;
use std::process::Stdio;
use symphonia::core::audio::{AudioBufferRef, Signal, SignalSpec};
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use tracing::{debug, info, warn};

/// Decoded buffers are authoritative when container codec parameters omit or
/// misreport the channel layout. Reject midstream changes rather than treating
/// interleaved samples as a different number of source frames.
pub fn observe_decoded_audio_geometry(
    buffer: &AudioBufferRef<'_>, geometry: &mut Option<SignalSpec>,
) -> Result<()> {
    let spec = *buffer.spec();
    anyhow::ensure!(spec.rate > 0 && spec.channels.count() > 0, "invalid decoded audio geometry");
    if let Some(previous) = geometry {
        anyhow::ensure!(*previous == spec, "decoded audio geometry changed midstream");
    } else {
        *geometry = Some(spec);
    }
    Ok(())
}

// ─── AudioProvider (symphonia, with an ffmpeg fallback) ──────────────────────

pub struct AudioProvider {
    decoded: DecodedAudio,
}

impl AudioProvider {
    pub fn open(path: &Path) -> Result<Self> {
        info!("Decoding audio: {}", path.display());
        // symphonia is in-process and fast, and it covers WAV, AIFF, FLAC, MP3,
        // AAC, MP4/M4A, Ogg (Vorbis/Opus/FLAC/Speex) and Musepack. It does NOT
        // carry demuxers or decoders for ASF/WMA, Dolby AC-3/E-AC-3, DTS,
        // TrueHD, AMR, Monkey's Audio, Sun AU or MIDI — all of which are in the
        // format registry and all of which ffmpeg reads. So symphonia is the
        // fast path and ffmpeg is the general path, exactly as the image decoder
        // is layered. Neither is a gate.
        match Self::open_symphonia(path) {
            Ok(provider) => Ok(provider),
            Err(symphonia_err) => {
                debug!(
                    "symphonia could not decode {} ({symphonia_err:#}); retrying via ffmpeg",
                    path.display()
                );
                let decoded = decode_audio_via_ffmpeg(path).with_context(|| {
                    format!(
                        "Failed to open audio: {} (in-process decoder: {symphonia_err:#})",
                        path.display()
                    )
                })?;
                Ok(Self { decoded })
            }
        }
    }

    fn open_symphonia(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path)
            .with_context(|| format!("Failed to open audio: {}", path.display()))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .context("Failed to probe audio format")?;
        let mut format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.sample_rate.is_some())
            .context("No audio track found")?;
        let track_id = track.id;
        let codec_params = track.codec_params.clone();
        let mut decoder: Box<dyn Decoder> = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .context("Failed to create audio decoder")?;
        let mut all_samples: Vec<f32> = Vec::new();
        let mut geometry = None;

        loop {
            let packet = match format.next_packet() {
                Ok(p) => p,
                Err(symphonia::core::errors::Error::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break
                }
                Err(e) => {
                    warn!("Audio read error: {}", e);
                    break;
                }
            };
            if packet.track_id() != track_id { continue; }
            match decoder.decode(&packet) {
                Ok(audio_buf) => {
                    observe_decoded_audio_geometry(&audio_buf, &mut geometry)?;
                    extract_samples(&audio_buf, &mut all_samples)?;
                }
                Err(e) => {
                    warn!("Audio decode error: {}", e);
                }
            }
        }

        let spec = geometry.context("No decoded audio frames")?;
        let sample_rate = spec.rate;
        let channels = u16::try_from(spec.channels.count()).context("too many audio channels")?;
        let duration_secs = all_samples.len() as f64 / (sample_rate as f64 * channels as f64);
        info!(
            "Audio decoded: {}Hz, {}ch, {:.1}s",
            sample_rate, channels, duration_secs
        );
        Ok(Self {
            decoded: DecodedAudio {
                sample_rate,
                channels,
                data: all_samples,
            },
        })
    }

    pub fn decoded(&self) -> &DecodedAudio {
        &self.decoded
    }
}

/// Decode any audio file ffmpeg can read into interleaved `f32` PCM.
///
/// This is the general audio decoder, used as the fallback when symphonia
/// cannot handle the container or codec. It is what makes the whole audio
/// registry editable rather than "recognised but silent":
///
/// - ffmpeg's container set covers ASF (`.wma`), Matroska, MPEG-TS, MXF, MP4,
///   Ogg, FLV, VOB and every other container in `formats::AUDIO_EXTENSIONS`.
/// - ffmpeg's decoder set covers AC-3, E-AC-3, DTS, TrueHD, WMA Pro/Lossless,
///   AMR, A-law, mu-law, PCM variants and every lossless codec in the registry.
///
/// Audio is decoded to `f32le` on stdout rather than through a temp file, which
/// keeps this single-shot with no temp-path or cleanup concerns, and `-vn`
/// guarantees only the audio stream is taken even for files that also carry a
/// picture track.
/// Wedge bound for one whole-file ffmpeg audio decode (see call site).
const AUDIO_DECODE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

pub fn decode_audio_via_ffmpeg(path: &Path) -> Result<DecodedAudio> {
    let ffmpeg = find_ffmpeg()?;

    // Geometry first: raw PCM carries no header, so the sample rate and channel
    // count have to come from the container's own header.
    let (sample_rate, channels) = probe_audio_geometry(path, 0)?;

    let mut cmd = StdCommand::new(&ffmpeg);
    crate::ffmpeg::no_window::no_window(&mut cmd);
    let mut child = cmd
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-vn")
        .arg("-map")
        .arg("0:a:0")
        .arg("-f")
        .arg("f32le")
        .arg("-acodec")
        .arg("pcm_f32le")
        .arg("pipe:1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("failed to spawn ffmpeg for audio decode: {e}"))?;

    // Concurrent stderr drain + bounded stdout collection with a
    // deadline (see collect_piped_child_output): reading stdout to EOF
    // before touching stderr deadlocked whenever ffmpeg emitted more
    // than a pipe buffer of diagnostics. Whole-file decode runs far
    // faster than realtime; 300s is a generous wedge bound, not a
    // quality limit. No cancel token exists at this sync layer, so
    // the timeout is the operative bound (the collector supports
    // cancellation for future callers).
    let (raw, status, stderr_text) = crate::ffmpeg::collect_piped_child_output(
        &mut child,
        Vec::new(),
        4 * 1024 * 1024 * 1024,
        AUDIO_DECODE_TIMEOUT,
        &|| false,
        "audio-decode",
        path,
    )
    .context("failed to collect ffmpeg audio decode output")?;

    let frame_bytes = std::mem::size_of::<f32>();
    if raw.len() < frame_bytes {
        let detail = if stderr_text.trim().is_empty() {
            format!("ffmpeg produced no audio samples (status {status})")
        } else {
            format!("ffmpeg produced no audio samples: {}", stderr_text.trim())
        };
        return Err(anyhow::anyhow!(detail));
    }
    // Drop a trailing partial sample rather than reading past the buffer.
    let usable = raw.len() - (raw.len() % frame_bytes);
    let samples: Vec<f32> = raw[..usable]
        .chunks_exact(frame_bytes)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();

    let duration_secs = samples.len() as f64 / (sample_rate as f64 * channels as f64);
    info!(
        "Audio decoded via ffmpeg: {}Hz, {}ch, {:.1}s",
        sample_rate, channels, duration_secs
    );
    Ok(DecodedAudio {
        sample_rate,
        channels,
        data: samples,
    })
}

/// Range-aware sibling of [`decode_audio_via_ffmpeg`]. It seeks in the input
/// (`-ss` before `-i`) and bounds the output (`-t`), so decoding a 30-second
/// window of a multi-hour recording does not materialise the whole file.
///
/// `-ss` before `-i` is ffmpeg's accurate transcode seek: it decodes and
/// discards until the target instead of starting at the nearest keyframe.
pub fn decode_audio_range_via_ffmpeg(
    path: &Path,
    start_sec: f64,
    duration_sec: Option<f64>,
) -> Result<DecodedAudio> {
    decode_audio_range_via_ffmpeg_on_stream(path, start_sec, duration_sec, 0)
}

/// Decode an explicitly selected audio-stream ordinal (0 is the first audio
/// stream). Probe and output mapping must refer to the same stream.
pub fn decode_audio_range_via_ffmpeg_on_stream(
    path: &Path,
    start_sec: f64,
    duration_sec: Option<f64>,
    audio_stream: usize,
) -> Result<DecodedAudio> {
    decode_audio_range_via_ffmpeg_cancellable(path, start_sec, duration_sec, audio_stream, &|| false)
}

pub fn decode_audio_range_via_ffmpeg_cancellable(
    path: &Path, start_sec: f64, duration_sec: Option<f64>, audio_stream: usize,
    cancel: &dyn Fn() -> bool,
) -> Result<DecodedAudio> {
    anyhow::ensure!(!cancel(), "audio decode cancelled");
    let ffmpeg = find_ffmpeg()?;
    let (sample_rate, channels) = probe_audio_geometry(path, audio_stream)?;

    let mut cmd = StdCommand::new(&ffmpeg);
    crate::ffmpeg::no_window::no_window(&mut cmd);
    cmd.arg("-hide_banner").arg("-loglevel").arg("error");
    if start_sec > 0.0 {
        cmd.arg("-ss").arg(format!("{start_sec:.6}"));
    }
    cmd.arg("-i").arg(path);
    if let Some(duration) = duration_sec {
        if duration > 0.0 {
            // The pinned FFmpeg can stop at the previous codec packet boundary
            // with -t. Trim decoded samples instead so short ranges retain their
            // requested frame count whenever the source contains those frames.
            let frames = (duration * f64::from(sample_rate)).round() as u64;
            cmd.arg("-af").arg(format!("atrim=end_sample={frames}"));
        }
    }
    let mut child = cmd
        .arg("-vn")
        .arg("-map")
        .arg(format!("0:a:{audio_stream}"))
        .arg("-f")
        .arg("f32le")
        .arg("-acodec")
        .arg("pcm_f32le")
        .arg("pipe:1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("failed to spawn ffmpeg for audio range decode: {e}"))?;

    let (raw, status, stderr_text) = crate::ffmpeg::collect_piped_child_output(
        &mut child,
        Vec::new(),
        4 * 1024 * 1024 * 1024,
        AUDIO_DECODE_TIMEOUT,
        cancel,
        "audio-range-decode",
        path,
    )
    .context("failed to collect ffmpeg audio range decode output")?;

    let frame_bytes = std::mem::size_of::<f32>();
    let usable = raw.len() - (raw.len() % frame_bytes);
    if usable < frame_bytes {
        let detail = if stderr_text.trim().is_empty() {
            format!("ffmpeg produced no audio samples for range (status {status})")
        } else {
            format!(
                "ffmpeg produced no audio samples for range: {}",
                stderr_text.trim()
            )
        };
        return Err(anyhow::anyhow!(detail));
    }
    let samples: Vec<f32> = raw[..usable]
        .chunks_exact(frame_bytes)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let duration_secs = samples.len() as f64 / (sample_rate as f64 * channels as f64);
    debug!(
        "Audio range decoded via ffmpeg: {}Hz, {}ch, {:.1}s at {:.3}s",
        sample_rate, channels, duration_secs, start_sec
    );
    Ok(DecodedAudio {
        sample_rate,
        channels,
        data: samples,
    })
}

/// Read an audio stream's sample rate and channel count with ffprobe.
///
/// Falls back to the container's first stream, and to 48 kHz stereo when even
/// that is absent, because the resampler downstream can fix a rate but cannot
/// invent a channel count.
fn probe_audio_geometry(path: &Path, audio_stream: usize) -> Result<(u32, u16)> {
    let ffprobe = find_ffprobe()?;
    let mut cmd = StdCommand::new(&ffprobe);
    crate::ffmpeg::no_window::no_window(&mut cmd);
    let output = cmd
        .arg("-v")
        .arg("error")
        .arg("-print_format")
        .arg("json")
        .arg("-show_streams")
        .arg("-select_streams")
        .arg(format!("a:{audio_stream}"))
        .arg(path)
        .output()
        .map_err(|e| anyhow::anyhow!("failed to run ffprobe on {}: {e}", path.display()))?;

    if !output.status.success() {
        return Err(anyhow::anyhow!(
            "ffprobe found no audio stream in {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|e| {
        anyhow::anyhow!(
            "ffprobe returned malformed JSON for {}: {e}",
            path.display()
        )
    })?;

    let stream = parsed
        .get("streams")
        .and_then(|s| s.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow::anyhow!("{} has no audio stream", path.display()))?;

    let sample_rate = stream
        .get("sample_rate")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|r| *r > 0)
        .unwrap_or(48000);
    let channels = stream
        .get("channels")
        .and_then(serde_json::Value::as_u64)
        .filter(|c| *c > 0)
        .unwrap_or(2) as u16;

    Ok((sample_rate, channels))
}

fn extract_samples(audio_buf: &AudioBufferRef, out: &mut Vec<f32>) -> Result<()> {
    match audio_buf {
        AudioBufferRef::F32(buf) => {
            let ch_count = buf.spec().channels.count();
            let frames = buf.frames();
            for f in 0..frames {
                for ch in 0..ch_count {
                    out.push(buf.chan(ch)[f]);
                }
            }
        }
        AudioBufferRef::F64(buf) => {
            let ch_count = buf.spec().channels.count();
            let frames = buf.frames();
            for f in 0..frames {
                for ch in 0..ch_count {
                    out.push(buf.chan(ch)[f] as f32);
                }
            }
        }
        AudioBufferRef::S32(buf) => {
            let ch_count = buf.spec().channels.count();
            let frames = buf.frames();
            for f in 0..frames {
                for ch in 0..ch_count {
                    out.push(buf.chan(ch)[f] as f32 / i32::MAX as f32);
                }
            }
        }
        AudioBufferRef::S16(buf) => {
            let ch_count = buf.spec().channels.count();
            let frames = buf.frames();
            for f in 0..frames {
                for ch in 0..ch_count {
                    out.push(buf.chan(ch)[f] as f32 / i16::MAX as f32);
                }
            }
        }
        _ => {
            anyhow::bail!("Unsupported decoded audio format");
        }
    }
    Ok(())
}
