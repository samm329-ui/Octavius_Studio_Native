use super::*;
use anyhow::{Context, Result};
use std::path::Path;
use std::process::Command as StdCommand;
use std::process::Stdio;
use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use tracing::{debug, info, warn};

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
        let codec_params = track.codec_params.clone();
        let sample_rate = codec_params.sample_rate.unwrap_or(48000);
        let channels = codec_params.channels.map(|c| c.count() as u16).unwrap_or(2);
        let mut decoder: Box<dyn Decoder> = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .context("Failed to create audio decoder")?;
        let mut all_samples: Vec<f32> = Vec::new();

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
            match decoder.decode(&packet) {
                Ok(audio_buf) => extract_samples(&audio_buf, &mut all_samples),
                Err(e) => {
                    warn!("Audio decode error: {}", e);
                }
            }
        }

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
pub fn decode_audio_via_ffmpeg(path: &Path) -> Result<DecodedAudio> {
    let ffmpeg = find_ffmpeg()?;

    // Geometry first: raw PCM carries no header, so the sample rate and channel
    // count have to come from the container's own header.
    let (sample_rate, channels) = probe_audio_geometry(path)?;

    let mut cmd = StdCommand::new(&ffmpeg);
    crate::ffmpeg::no_window::no_window(&mut cmd);
    let mut child = cmd
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-vn")
        .arg("-f")
        .arg("f32le")
        .arg("-acodec")
        .arg("pcm_f32le")
        .arg("pipe:1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("failed to spawn ffmpeg for audio decode: {e}"))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("ffmpeg produced no stdout"))?;
    let stderr = child.stderr.take();

    let mut raw: Vec<u8> = Vec::new();
    {
        use std::io::Read;
        let _ = (&mut stdout)
            .take(4 * 1024 * 1024 * 1024u64)
            .read_to_end(&mut raw);
    }

    let status = child
        .wait()
        .map_err(|e| anyhow::anyhow!("failed to wait for ffmpeg audio decode: {e}"))?;

    let mut stderr_text = String::new();
    if let Some(mut e) = stderr {
        use std::io::Read as _;
        let _ = e.read_to_string(&mut stderr_text);
    }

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

/// Read an audio stream's sample rate and channel count with ffprobe.
///
/// Falls back to the container's first stream, and to 48 kHz stereo when even
/// that is absent, because the resampler downstream can fix a rate but cannot
/// invent a channel count.
fn probe_audio_geometry(path: &Path) -> Result<(u32, u16)> {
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
        .arg("a:0")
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

fn extract_samples(audio_buf: &AudioBufferRef, out: &mut Vec<f32>) {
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
            warn!("Unsupported audio format");
        }
    }
}
