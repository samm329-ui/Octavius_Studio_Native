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

/// Preserve container timestamp gaps when producing sequential PCM.
pub const AUDIO_TIMESTAMP_FILTER: &str = "aresample=async=1:min_hard_comp=0.000001:first_pts=0";

/// Append a decoded packet on its source-frame timeline. Container packet
/// timestamps can contain gaps or overlaps even when the codec emits a fixed
/// number of samples. Concatenation alone shifts all following source ranges.
pub fn append_timed_audio_packet(
    samples: &mut Vec<f32>, origin_frame: u64, packet_frame: Option<u64>,
    rate: u32, channels: usize, tolerance_frames: u64,
    append: impl FnOnce(&mut Vec<f32>) -> Result<()>,
) -> Result<()> {
    anyhow::ensure!(channels > 0 && rate > 0, "invalid audio geometry");
    let expected = origin_frame.saturating_add((samples.len() / channels) as u64);
    let actual = packet_frame.unwrap_or(expected);
    let gap = actual.saturating_sub(expected);
    if gap > tolerance_frames {
        // Reject corrupt timestamps rather than allocating an unbounded gap.
        anyhow::ensure!(gap <= u64::from(rate) * 60, "audio timestamp gap exceeds 60 seconds");
        let additional = usize::try_from(gap)?.checked_mul(channels)
            .context("audio timestamp gap overflow")?;
        samples.try_reserve(additional).context("cannot allocate audio timestamp gap")?;
        samples.resize(samples.len() + additional, 0.0);
        debug!(gap_frames = gap, "preserving audio timestamp gap");
    }
    let overlap = if expected.saturating_sub(actual) > tolerance_frames {
        expected - actual
    } else { 0 };
    let before = samples.len();
    append(samples)?;
    let available = (samples.len() - before) / channels;
    let discard = usize::try_from(overlap).unwrap_or(usize::MAX).min(available) * channels;
    if discard > 0 {
        let end = samples.len();
        samples.copy_within(before + discard..end, before);
        samples.truncate(end - discard);
    }
    Ok(())
}

/// Timestamp quantization can be coarser than a sample in some containers.
pub fn audio_timestamp_tolerance(time_base: Option<symphonia::core::units::TimeBase>, rate: u32) -> u64 {
    time_base.map(|tb| {
        let t = tb.calc_time(1);
        ((t.seconds as f64 + t.frac) * f64::from(rate)).ceil() as u64
    }).unwrap_or(1).max(1)
}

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
        // AAC priming differs between the two demuxer/decoder paths.
        // Use the qualified FFmpeg origin until packet trim is preserved here.
        anyhow::ensure!(track.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_AAC,
            "AAC requires the priming-aware FFmpeg decoder");
        let track_id = track.id;
        let codec_params = track.codec_params.clone();
        let time_base = codec_params.time_base;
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
                    let spec = audio_buf.spec();
                    let rate = spec.rate;
                    let channels = spec.channels.count();
                    let packet_frame = time_base.map(|tb| {
                        let t = tb.calc_time(packet.ts());
                        ((t.seconds as f64 + t.frac) * f64::from(rate)).round() as u64
                    });
                    append_timed_audio_packet(
                        &mut all_samples, 0, packet_frame, rate, channels,
                        audio_timestamp_tolerance(time_base, rate),
                        |out| extract_samples(&audio_buf, out),
                    )?;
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

/// Wedge bound for one whole-file ffmpeg audio decode (see call site).
const AUDIO_DECODE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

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
    let (sample_rate, channels, _) = probe_audio_geometry(path, 0)?;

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
        .arg("-af")
        .arg(AUDIO_TIMESTAMP_FILTER)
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

/// Range-aware sibling of [`decode_audio_via_ffmpeg`]. AAC seeks with a
/// decoder warm-up interval before sample trimming. This keeps repeated
/// window requests bounded even for long recordings.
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
    anyhow::ensure!(start_sec.is_finite() && start_sec >= 0.0, "invalid audio start");
    anyhow::ensure!(duration_sec.is_none_or(|d| d.is_finite() && d >= 0.0), "invalid audio duration");
    let (sample_rate, channels, codec) = {
        let _stage = crate::audio_stage_trace::stage("ffmpeg_geometry_probe_or_cache");
        probe_audio_geometry_cached(path, audio_stream)?
    };
    if duration_sec == Some(0.0) {
        return Ok(DecodedAudio { sample_rate, channels, data: Vec::new() });
    }
    // Try the persistent stateful FFmpeg pipe for bounded range requests so
    // sequential playback windows (including ±250ms padding overlaps) and
    // sequential waveform tiles reuse one decoder instead of spawning
    // ffprobe+ffmpeg on every window.
    if let Some(duration) = duration_sec {
        if let Some(decoded) = try_decode_range_persistent(
            path, audio_stream, sample_rate, channels, codec.as_deref(),
            start_sec, duration, cancel,
        )? {
            return Ok(decoded);
        }
    }
    decode_audio_range_oneshot_ffmpeg(
        path, audio_stream, sample_rate, channels, codec.as_deref(),
        start_sec, duration_sec, cancel,
    )
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct AudioSourceKey {
    canonical: std::path::PathBuf,
    len: u64,
    mtime_ns: u128,
    audio_stream: usize,
}

impl AudioSourceKey {
    fn from_path(path: &Path, audio_stream: usize) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        Some(Self { canonical, len: meta.len(), mtime_ns, audio_stream })
    }
}

type GeometryTuple = (u32, u16, Option<String>);
const MAX_GEOMETRY_CACHE: usize = 64;
const MAX_PERSISTENT_DECODERS: usize = 8;
// Retain 1.0 s of trailing PCM so overlapping ±250 ms window padding is served
// from memory on sequential windows with zero seek or subprocess respawn.
const PERSISTENT_HISTORY_SECS: f64 = 1.0;
const PERSISTENT_MAX_SKIP_SECS: f64 = 1.0;

static GEOMETRY_CACHE: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<AudioSourceKey, (u64, GeometryTuple)>>,
> = std::sync::LazyLock::new(Default::default);
static GEOMETRY_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn probe_audio_geometry_cached(path: &Path, audio_stream: usize) -> Result<GeometryTuple> {
    let key = AudioSourceKey::from_path(path, audio_stream);
    if let Some(ref k) = key {
        if let Ok(mut cache) = GEOMETRY_CACHE.lock() {
            if let Some((seq, geom)) = cache.get_mut(k) {
                *seq = GEOMETRY_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return Ok(geom.clone());
            }
        }
    }
    let geom = probe_audio_geometry(path, audio_stream)?;
    if let Some(k) = key {
        if let Ok(mut cache) = GEOMETRY_CACHE.lock() {
            if cache.len() >= MAX_GEOMETRY_CACHE {
                if let Some(oldest) = cache.iter().min_by_key(|(_, (s, _))| *s).map(|(k, _)| k.clone()) {
                    cache.remove(&oldest);
                }
            }
            let seq = GEOMETRY_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            cache.insert(k, (seq, geom.clone()));
        }
    }
    Ok(geom)
}

struct PersistentFfmpegDecoder {
    child: std::process::Child,
    stdout: std::io::BufReader<std::process::ChildStdout>,
    sample_rate: u32,
    channels: u16,
    /// Absolute source frame index of the next sample to read from `stdout`.
    next_frame: u64,
    /// Absolute source frame index of the first frame retained in `history`.
    history_start_frame: u64,
    /// Trailing interleaved f32 PCM frames (capped at `history_cap_frames`).
    history: std::collections::VecDeque<f32>,
    history_cap_frames: usize,
    eof: bool,
    last_used: std::time::Instant,
    lifecycle_trace: Option<crate::audio_stage_trace::lifecycle::Identity>,
}

#[derive(Debug, thiserror::Error)]
#[error("incomplete FFmpeg audio window: expected {expected} frames, received {received}")]
struct IncompleteAudioWindow {
    expected: usize,
    received: usize,
}

fn ensure_complete_audio_window(expected: usize, channels: usize, samples: usize) -> Result<()> {
    anyhow::ensure!(channels > 0, "invalid audio channel count");
    if samples != expected.saturating_mul(channels) {
        return Err(IncompleteAudioWindow { expected, received: samples / channels }.into());
    }
    Ok(())
}

impl PersistentFfmpegDecoder {
    fn spawn(
        path: &Path,
        audio_stream: usize,
        sample_rate: u32,
        channels: u16,
        codec: Option<&str>,
        target_start_sec: f64,
    ) -> Result<Self> {
        let _stage = crate::audio_stage_trace::stage("ffmpeg_persistent_spawn");
        let ffmpeg = find_ffmpeg()?;
        // Keep the full validated AAC preroll on discontinuous seeks; the win
        // comes from reusing this live decoder sequentially instead of
        // respawning and re-preroll-decoding every 5 s window.
        const AAC_PREROLL_SEC: f64 = 2.0;
        let aac_trim = codec == Some("aac") && target_start_sec > 0.0;
        let seek_sec = if aac_trim {
            (target_start_sec.floor() - AAC_PREROLL_SEC).max(0.0)
        } else {
            target_start_sec
        };
        crate::audio_stage_trace::detail(|| serde_json::json!({
            "kind": "ffmpeg_spawn_request", "target_sec": target_start_sec,
            "input_seek_sec": seek_sec, "codec": codec, "stream": audio_stream,
            "sample_rate": sample_rate, "channels": channels, "aac_preroll": aac_trim
        }));
        let lifecycle_trace = crate::audio_stage_trace::lifecycle::capture();
        if let Some(id) = lifecycle_trace.as_ref() {
            crate::audio_stage_trace::lifecycle::event(id, None, "spawn_request",
                serde_json::json!({"target_sec": target_start_sec, "input_seek_sec": seek_sec}));
        }
        let mut cmd = StdCommand::new(&ffmpeg);
        crate::ffmpeg::no_window::no_window(&mut cmd);
        cmd.arg("-hide_banner").arg("-loglevel").arg(if lifecycle_trace.is_some() { "debug" } else { "error" });
        if lifecycle_trace.is_some() { cmd.arg("-debug_ts"); }
        if seek_sec > 0.0 {
            cmd.arg("-ss").arg(format!("{seek_sec:.6}"));
        }
        cmd.arg("-i").arg(path)
            .arg("-af").arg(AUDIO_TIMESTAMP_FILTER)
            .arg("-vn")
            .arg("-map").arg(format!("0:a:{audio_stream}"))
            .arg("-f").arg("f32le")
            .arg("-acodec").arg("pcm_f32le")
            .arg("pipe:1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(if lifecycle_trace.is_some() { Stdio::piped() } else { Stdio::null() });
        let mut child = cmd
            .spawn()
            .map_err(|e| anyhow::anyhow!("failed to spawn persistent ffmpeg audio decoder: {e}"))?;
        if let Some(id) = lifecycle_trace.as_ref() {
            let pid = child.id();
            crate::audio_stage_trace::lifecycle::event(id, Some(pid), "spawn_returned", serde_json::json!({}));
            let stderr = child.stderr.take().context("diagnostic ffmpeg stderr missing")?;
            let reader_id = id.clone();
            if let Err(e) = std::thread::Builder::new().name("ffmpeg-diagnostic".into())
                .spawn(move || crate::audio_stage_trace::lifecycle::drain_stderr(stderr, reader_id, pid)) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e).context("start ffmpeg diagnostic reader");
            }
        }
        let _ = crate::streaming::process::contain_child_process(child.id());
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("persistent ffmpeg stdout missing"))?;
        let seek_frame = (seek_sec * f64::from(sample_rate)).round() as u64;
        let history_cap_frames = ((PERSISTENT_HISTORY_SECS * f64::from(sample_rate)).round() as usize).max(1);
        Ok(Self {
            child,
            stdout: std::io::BufReader::with_capacity(64 * 1024, stdout),
            sample_rate,
            channels,
            next_frame: seek_frame,
            history_start_frame: seek_frame,
            history: std::collections::VecDeque::new(),
            history_cap_frames,
            eof: false,
            last_used: std::time::Instant::now(),
            lifecycle_trace,
        })
    }

    fn covers_start(&self, want_frame: u64) -> bool {
        let max_forward = (PERSISTENT_MAX_SKIP_SECS * f64::from(self.sample_rate)).round() as u64;
        want_frame >= self.history_start_frame && want_frame <= self.next_frame.saturating_add(max_forward)
    }

    fn read_frames(
        &mut self,
        want_start: u64,
        want_frames: usize,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Vec<f32>> {
        let ch = usize::from(self.channels).max(1);
        let frame_bytes = ch * std::mem::size_of::<f32>();
        let mut trace = PipeTrace::new(want_start, want_frames, self.child.id());
        let mut out = Vec::with_capacity(want_frames.saturating_mul(ch));

        // 1. Serve any overlapping prefix straight from trailing history.
        if want_start < self.next_frame {
            let skip = (want_start.saturating_sub(self.history_start_frame)) as usize;
            let hist_frames = self.history.len() / ch;
            let avail = hist_frames.saturating_sub(skip);
            let take = avail.min(want_frames);
            let sample_lo = skip * ch;
            let sample_hi = sample_lo + take * ch;
            let copy_start = trace.as_ref().map(|_| std::time::Instant::now());
            if let Some(t) = trace.as_mut() {
                t.history_frames = take;
                if take > 0 { t.first_output_ms = Some(t.start.elapsed().as_secs_f64() * 1000.0); }
            }
            for i in sample_lo..sample_hi {
                out.push(self.history[i]);
            }
            if let (Some(t), Some(start)) = (trace.as_mut(), copy_start) {
                t.copy_ms += start.elapsed().as_secs_f64() * 1000.0;
            }
        }

        // 2. Advance pipe forward to `want_start` (for preroll / small gaps).
        let cur_target = want_start.saturating_add((out.len() / ch) as u64);
        let mut chunk = vec![0u8; 16384 * frame_bytes.min(32)];
        let chunk_usable = chunk.len() - (chunk.len() % frame_bytes);
        let chunk_slice = &mut chunk[..chunk_usable];

        while !self.eof && self.next_frame < cur_target {
            anyhow::ensure!(!cancel(), "audio decode cancelled");
            let rem_frames = (cur_target - self.next_frame) as usize;
            let want_b = (rem_frames * frame_bytes).min(chunk_slice.len());
            let mut got = 0usize;
            while got < want_b {
                anyhow::ensure!(!cancel(), "audio decode cancelled");
                let n = read_audio_chunk(&mut self.stdout, &mut chunk_slice[got..want_b], &mut trace, cancel)?;
                if n == 0 {
                    self.eof = true;
                    break;
                }
                got += n;
            }
            let usable = got - (got % frame_bytes);
            if usable == 0 {
                break;
            }
            let frames_read = usable / frame_bytes;
            let copy_start = trace.as_ref().map(|_| std::time::Instant::now());
            if let Some(t) = trace.as_mut() { t.skipped_frames += frames_read; }
            for c in chunk_slice[..usable].chunks_exact(4) {
                self.history.push_back(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
            }
            self.next_frame = self.next_frame.saturating_add(frames_read as u64);
            self.trim_history(ch);
            if let (Some(t), Some(start)) = (trace.as_mut(), copy_start) {
                t.copy_ms += start.elapsed().as_secs_f64() * 1000.0;
            }
        }

        // 3. Read remaining requested frames.
        let need_more = want_frames.saturating_sub(out.len() / ch);
        let mut remaining_frames = need_more;
        while !self.eof && remaining_frames > 0 {
            anyhow::ensure!(!cancel(), "audio decode cancelled");
            let want_b = (remaining_frames * frame_bytes).min(chunk_slice.len());
            let mut got = 0usize;
            while got < want_b {
                anyhow::ensure!(!cancel(), "audio decode cancelled");
                let n = read_audio_chunk(&mut self.stdout, &mut chunk_slice[got..want_b], &mut trace, cancel)?;
                if n == 0 {
                    self.eof = true;
                    break;
                }
                got += n;
            }
            let usable = got - (got % frame_bytes);
            if usable == 0 {
                break;
            }
            let frames_read = usable / frame_bytes;
            let copy_start = trace.as_ref().map(|_| std::time::Instant::now());
            if let Some(t) = trace.as_mut() {
                if t.first_output_ms.is_none() {
                    t.first_output_ms = Some(t.start.elapsed().as_secs_f64() * 1000.0);
                }
                t.output_frames += frames_read;
            }
            for c in chunk_slice[..usable].chunks_exact(4) {
                let s = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                out.push(s);
                self.history.push_back(s);
            }
            self.next_frame = self.next_frame.saturating_add(frames_read as u64);
            self.trim_history(ch);
            if let (Some(t), Some(start)) = (trace.as_mut(), copy_start) {
                t.copy_ms += start.elapsed().as_secs_f64() * 1000.0;
            }
            remaining_frames = remaining_frames.saturating_sub(frames_read);
        }
        self.last_used = std::time::Instant::now();
        // A short read may contain valid samples but cannot fulfill this
        // positioned window. Never publish its decoder or report it complete.
        anyhow::ensure!(!cancel(), "audio decode cancelled");
        ensure_complete_audio_window(want_frames, ch, out.len())?;
        if let Some(t) = trace.as_mut() { t.completed = true; }
        Ok(out)
    }

    fn trim_history(&mut self, ch: usize) {
        let max_samples = self.history_cap_frames.saturating_mul(ch);
        if self.history.len() > max_samples {
            let excess = self.history.len() - max_samples;
            self.history.drain(..excess);
            self.history_start_frame = self
                .history_start_frame
                .saturating_add((excess / ch) as u64);
        }
    }
}

// Aggregate Read calls rather than logging each chunk. BufReader may satisfy a
// call from its own buffer, so these durations are not kernel pipe-wait times.
struct PipeTrace {
    lifecycle: Option<crate::audio_stage_trace::lifecycle::Identity>,
    pid: u32,
    start: std::time::Instant,
    want_start: u64,
    want_frames: usize,
    history_frames: usize,
    skipped_frames: usize,
    output_frames: usize,
    calls: u64,
    bytes: usize,
    read_ms: f64,
    max_read_ms: f64,
    copy_ms: f64,
    first_byte_ms: Option<f64>,
    first_output_ms: Option<f64>,
    chunks: Vec<(f64, usize)>,
    last_chunk_ms: Option<f64>,
    max_chunk_gap_ms: f64,
    eof: bool,
    completed: bool,
}
impl PipeTrace {
    fn new(want_start: u64, want_frames: usize, pid: u32) -> Option<Self> {
        crate::audio_stage_trace::active().then(|| Self {
            lifecycle: crate::audio_stage_trace::lifecycle::capture(), pid,
            start: std::time::Instant::now(), want_start, want_frames,
            history_frames: 0, skipped_frames: 0, output_frames: 0, calls: 0,
            bytes: 0, read_ms: 0.0, max_read_ms: 0.0, copy_ms: 0.0,
            first_byte_ms: None, first_output_ms: None, eof: false, completed: false,
            chunks: Vec::new(), last_chunk_ms: None, max_chunk_gap_ms: 0.0,
        })
    }
}
impl Drop for PipeTrace {
    fn drop(&mut self) {
        if let Some(id) = self.lifecycle.as_ref() {
            crate::audio_stage_trace::lifecycle::event(id, Some(self.pid), "pipe_read_finished",
                serde_json::json!({"completed": self.completed, "bytes": self.bytes,
                    "output_frames": self.output_frames, "elapsed_ms": self.start.elapsed().as_secs_f64() * 1000.0}));
        }
        crate::audio_stage_trace::detail(|| serde_json::json!({
            "kind": "ffmpeg_pipe", "requested_start_frame": self.want_start,
            "requested_frames": self.want_frames, "history_frames": self.history_frames,
            "discarded_frames": self.skipped_frames, "output_frames": self.output_frames,
            "read_calls": self.calls, "read_bytes": self.bytes, "read_wall_ms": self.read_ms,
            "max_read_wall_ms": self.max_read_ms, "pcm_copy_wall_ms": self.copy_ms,
            "first_byte_ms": self.first_byte_ms, "first_requested_output_ms": self.first_output_ms,
            "first_read_chunks": self.chunks, "last_chunk_ms": self.last_chunk_ms,
            "max_chunk_gap_ms": self.max_chunk_gap_ms,
            "eof": self.eof, "completed": self.completed,
            "total_ms": self.start.elapsed().as_secs_f64() * 1000.0
        }));
    }
}
// A single owner reads each child stdout. Check readiness before a synchronous
// read so a silent child cannot prevent cancellation from being observed.
// Buffered bytes must be consumed first, since they are no longer in the OS pipe.
trait AudioPipe: std::io::Read {
    // None means the writer closed; Some(0) means no bytes are ready yet.
    fn available(&self) -> std::io::Result<Option<usize>>;
}

impl AudioPipe for std::io::BufReader<std::process::ChildStdout> {
    fn available(&self) -> std::io::Result<Option<usize>> {
        if !self.buffer().is_empty() {
            return Ok(Some(self.buffer().len()));
        }
        pipe_available(self.get_ref())
    }
}

#[cfg(windows)]
fn pipe_available(pipe: &std::process::ChildStdout) -> std::io::Result<Option<usize>> {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PeekNamedPipe(handle: *mut c_void, buffer: *mut c_void, size: u32,
            read: *mut u32, available: *mut u32, remaining: *mut u32) -> i32;
    }
    let mut available = 0;
    // The child stdout handle is an anonymous pipe. No other thread reads it.
    let ok = unsafe {
        PeekNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut(), 0,
            std::ptr::null_mut(), &mut available, std::ptr::null_mut())
    };
    if ok != 0 {
        return Ok(Some(available as usize));
    }
    let error = std::io::Error::last_os_error();
    // ERROR_BROKEN_PIPE / ERROR_NO_DATA after the writer closes.
    if matches!(error.raw_os_error(), Some(109 | 232)) {
        Ok(None)
    } else {
        Err(error)
    }
}

#[cfg(unix)]
fn pipe_available(pipe: &std::process::ChildStdout) -> std::io::Result<Option<usize>> {
    use std::os::unix::io::AsRawFd;
    let mut fd = libc::pollfd { fd: pipe.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    // poll with zero timeout only observes readiness. A read on a pipe with
    // POLLHUP also returns immediately, including the final EOF.
    let result = unsafe { libc::poll(&mut fd, 1, 0) };
    if result < 0 {
        return Err(std::io::Error::last_os_error());
    }
    if fd.revents & libc::POLLNVAL != 0 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid audio pipe"));
    }
    Ok(Some(if fd.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
        usize::MAX
    } else { 0 }))
}

#[cfg(not(any(windows, unix)))]
fn pipe_available(_: &std::process::ChildStdout) -> std::io::Result<Option<usize>> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "audio pipe polling unavailable"))
}

fn read_cancellable<R: AudioPipe>(
    reader: &mut R, buf: &mut [u8], cancel: &dyn Fn() -> bool,
) -> std::io::Result<usize> {
    if buf.is_empty() { return Ok(0); }
    loop {
        if cancel() {
            return Err(std::io::Error::other("audio decode cancelled"));
        }
        let available = match reader.available() {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        match available {
            None => return Ok(0),
            Some(0) => std::thread::sleep(std::time::Duration::from_millis(5)),
            Some(n) => {
                if cancel() {
                    return Err(std::io::Error::other("audio decode cancelled"));
                }
                let limit = n.min(buf.len());
                return reader.read(&mut buf[..limit]);
            }
        }
    }
}

fn read_audio_chunk<R: AudioPipe>(
    reader: &mut R, buf: &mut [u8], trace: &mut Option<PipeTrace>,
    cancel: &dyn Fn() -> bool,
) -> std::io::Result<usize> {
    if let Some(t) = trace.as_mut() {
        let start = std::time::Instant::now();
        let result = read_cancellable(reader, buf, cancel);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        t.calls += 1;
        t.read_ms += ms;
        t.max_read_ms = t.max_read_ms.max(ms);
        if let Ok(n) = result {
            t.bytes += n;
            if n > 0 {
                let at = t.start.elapsed().as_secs_f64() * 1000.0;
                if let Some(last) = t.last_chunk_ms {
                    t.max_chunk_gap_ms = t.max_chunk_gap_ms.max(at - last);
                }
                t.last_chunk_ms = Some(at);
                if t.chunks.len() < 16 { t.chunks.push((at, n)); }
            }
            if n > 0 && t.first_byte_ms.is_none() {
                t.first_byte_ms = Some(t.start.elapsed().as_secs_f64() * 1000.0);
                if let Some(id) = t.lifecycle.as_ref() {
                    crate::audio_stage_trace::lifecycle::event(id, Some(t.pid), "first_pcm_read",
                        serde_json::json!({"elapsed_ms": t.first_byte_ms, "bytes": n}));
                }
            }
            if n == 0 { t.eof = true; }
        }
        result
    } else {
        read_cancellable(reader, buf, cancel)
    }
}

impl Drop for PersistentFfmpegDecoder {
    fn drop(&mut self) {
        let pid = self.child.id();
        let trace = self.lifecycle_trace.as_ref();
        if let Some(id) = trace {
            let state = self.child.try_wait();
            crate::audio_stage_trace::lifecycle::event(id, Some(pid), "pre_termination_status",
                serde_json::json!({"result": format!("{state:?}")}));
        }
        let requested = std::time::Instant::now();
        {
            let _stage = crate::audio_stage_trace::stage("ffmpeg_child_terminate");
            let result = self.child.kill();
            if let Some(id) = trace {
                crate::audio_stage_trace::lifecycle::event(id, Some(pid), "termination_result",
                    serde_json::json!({"ok": result.is_ok(), "error": result.as_ref().err().map(|e|
                        serde_json::json!({"message": e.to_string(), "os_code": e.raw_os_error()}))}));
            }
        }
        {
            let _stage = crate::audio_stage_trace::stage("ffmpeg_child_wait_exit");
            let result = self.child.wait();
            if let Some(id) = trace {
                crate::audio_stage_trace::lifecycle::event(id, Some(pid), "wait_result",
                    serde_json::json!({"elapsed_since_termination_ms": requested.elapsed().as_secs_f64() * 1000.0,
                        "exit_code": result.as_ref().ok().and_then(|s| s.code()),
                        "status": result.as_ref().ok().map(|s| format!("{s:?}")),
                        "error": result.as_ref().err().map(|e|
                            serde_json::json!({"message": e.to_string(), "os_code": e.raw_os_error()}))}));
            }
        }
    }
}

// Only idle decoders live in the pool. A checkout exclusively owns its
// decoder until publication. Newer checkouts revoke older publication rights.
struct DecoderPool<T> {
    idle: std::collections::HashMap<AudioSourceKey, T>,
    owners: std::collections::HashMap<AudioSourceKey, std::sync::Arc<()>>,
}

impl<T> Default for DecoderPool<T> {
    fn default() -> Self {
        Self { idle: Default::default(), owners: Default::default() }
    }
}

struct DecoderLease<T> {
    pool: std::sync::Arc<std::sync::Mutex<DecoderPool<T>>>,
    key: AudioSourceKey,
    identity: std::sync::Arc<()>,
}

impl<T> DecoderLease<T> {
    fn checkout(
        pool: &std::sync::Arc<std::sync::Mutex<DecoderPool<T>>>,
        key: AudioSourceKey,
    ) -> (Self, Option<T>) {
        let identity = std::sync::Arc::new(());
        let existing = {
            let lock_stage = crate::audio_stage_trace::stage("ffmpeg_pool_lock_wait");
            let mut state = pool.lock().unwrap_or_else(|p| p.into_inner());
            drop(lock_stage);
            let _hold_stage = crate::audio_stage_trace::stage("ffmpeg_pool_lock_hold");
            state.owners.insert(key.clone(), identity.clone());
            state.idle.remove(&key)
        };
        (Self { pool: pool.clone(), key, identity }, existing)
    }

    // Return displaced or rejected items for destruction outside the mutex.
    fn publish(&self, item: T, last_used: impl Fn(&T) -> std::time::Instant) -> Vec<T> {
        let mut retired = Vec::new();
        {
            let lock_stage = crate::audio_stage_trace::stage("ffmpeg_pool_lock_wait");
            let mut state = self.pool.lock().unwrap_or_else(|p| p.into_inner());
            drop(lock_stage);
            let _hold_stage = crate::audio_stage_trace::stage("ffmpeg_pool_lock_hold");
            let current = state.owners.get(&self.key)
                .is_some_and(|owner| std::sync::Arc::ptr_eq(owner, &self.identity));
            if !current {
                retired.push(item);
            } else {
                if let Some(old) = state.idle.remove(&self.key) {
                    retired.push(old);
                }
                while state.idle.len() >= MAX_PERSISTENT_DECODERS {
                    let victim = state.idle.iter()
                        .min_by_key(|(_, d)| last_used(d))
                        .map(|(k, _)| k.clone());
                    let Some(victim) = victim else { break; };
                    if let Some(old) = state.idle.remove(&victim) {
                        retired.push(old);
                    }
                }
                if let Some(old) = state.idle.insert(self.key.clone(), item) {
                    retired.push(old);
                }
            }
        }
        retired
    }
}

impl<T> Drop for DecoderLease<T> {
    fn drop(&mut self) {
        let mut state = self.pool.lock().unwrap_or_else(|p| p.into_inner());
        if state.owners.get(&self.key)
            .is_some_and(|owner| std::sync::Arc::ptr_eq(owner, &self.identity))
        {
            state.owners.remove(&self.key);
        }
    }
}

static PERSISTENT_AUDIO_POOL: std::sync::LazyLock<
    std::sync::Arc<std::sync::Mutex<DecoderPool<PersistentFfmpegDecoder>>>,
> = std::sync::LazyLock::new(Default::default);

fn try_decode_range_persistent(
    path: &Path,
    audio_stream: usize,
    sample_rate: u32,
    channels: u16,
    codec: Option<&str>,
    start_sec: f64,
    duration_sec: f64,
    cancel: &dyn Fn() -> bool,
) -> Result<Option<DecodedAudio>> {
    let Some(key) = AudioSourceKey::from_path(path, audio_stream) else {
        return Ok(None);
    };
    let want_start = (start_sec * f64::from(sample_rate)).round() as u64;
    let want_frames = (duration_sec * f64::from(sample_rate)).round() as usize;
    if want_frames == 0 {
        return Ok(Some(DecodedAudio { sample_rate, channels, data: Vec::new() }));
    }

    // Process shutdown, spawning, and pipe reads happen outside the mutex.
    let (lease, existing) = DecoderLease::checkout(&PERSISTENT_AUDIO_POOL, key);
    let reusable = match existing {
        Some(d) if d.covers_start(want_start) => Some(d),
        Some(stale) => {
            let _stage = crate::audio_stage_trace::stage("ffmpeg_stale_decoder_shutdown");
            drop(stale);
            None
        }
        None => None,
    };
    anyhow::ensure!(!cancel(), "audio decode cancelled");
    let mut decoder = match reusable {
        Some(d) => d,
        None => PersistentFfmpegDecoder::spawn(
            path, audio_stream, sample_rate, channels, codec, start_sec,
        )?,
    };
    // A cancellation during synchronous spawn must retire the new child.
    anyhow::ensure!(!cancel(), "audio decode cancelled");

    let result = {
        let mut stage = crate::audio_stage_trace::stage("ffmpeg_pipe_read_and_pcm_copy");
        if let Some(s) = stage.as_mut() { s.start_child(&decoder.child); }
        let result = decoder.read_frames(want_start, want_frames, cancel);
        if let Some(s) = stage.as_mut() { s.finish_child(&decoder.child); }
        result
    };
    match result {
        Ok(samples) if !samples.is_empty() => {
            anyhow::ensure!(!cancel(), "audio decode cancelled");
            if !decoder.eof {
                let retired = lease.publish(decoder, |d| d.last_used);
                drop(retired);
            }
            Ok(Some(DecodedAudio { sample_rate, channels, data: samples }))
        }
        Ok(_) => Ok(None),
        Err(e) => {
            // Drop desynced/cancelled decoder; propagate cancellation immediately.
            drop(decoder);
            if cancel() || e.is::<IncompleteAudioWindow>() {
                return Err(e);
            }
            debug!("persistent ffmpeg audio decoder failed; falling back to oneshot: {e:#}");
            Ok(None)
        }
    }
}

fn decode_audio_range_oneshot_ffmpeg(
    path: &Path,
    audio_stream: usize,
    sample_rate: u32,
    channels: u16,
    codec: Option<&str>,
    start_sec: f64,
    duration_sec: Option<f64>,
    cancel: &dyn Fn() -> bool,
) -> Result<DecodedAudio> {
    let ffmpeg = find_ffmpeg()?;
    // Decode a preroll before the requested AAC position. Seeking directly
    // to the boundary can omit decoder overlap/priming. Decoding from zero
    // on every window makes a long clip progressively more expensive.
    const AAC_PREROLL_SEC: f64 = 2.0;
    let aac_trim = codec.as_deref() == Some("aac") && start_sec > 0.0;
    let seek_sec = if aac_trim {
        (start_sec.floor() - AAC_PREROLL_SEC).max(0.0)
    } else {
        start_sec
    };

    let mut cmd = StdCommand::new(&ffmpeg);
    crate::ffmpeg::no_window::no_window(&mut cmd);
    cmd.arg("-hide_banner").arg("-loglevel").arg("error");
    if seek_sec > 0.0 {
        cmd.arg("-ss").arg(format!("{seek_sec:.6}"));
    }
    cmd.arg("-i").arg(path);
    // Preserve source timestamps, including container gaps, before trimming.
    let mut filter = String::from(AUDIO_TIMESTAMP_FILTER);
    if aac_trim {
        let start = ((start_sec - seek_sec) * f64::from(sample_rate)).round() as u64;
        filter.push_str(&format!(",atrim=start_sample={start}"));
        if let Some(duration) = duration_sec {
            let count = (duration * f64::from(sample_rate)).round() as u64;
            filter.push_str(&format!(":end_sample={}", start.saturating_add(count)));
        }
        filter.push_str(",asetpts=PTS-STARTPTS");
    } else if let Some(duration) = duration_sec {
        let frames = (duration * f64::from(sample_rate)).round() as u64;
        filter.push_str(&format!(",atrim=end_sample={frames}"));
    }
    cmd.arg("-af").arg(filter);
    let spawn_stage = crate::audio_stage_trace::stage("ffmpeg_oneshot_spawn");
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
    drop(spawn_stage);

    let (raw, status, stderr_text) = {
        let mut stage = crate::audio_stage_trace::stage("ffmpeg_oneshot_collect");
        if let Some(s) = stage.as_mut() { s.start_child(&child); }
        let result = crate::ffmpeg::collect_piped_child_output(
            &mut child,
            Vec::new(),
            4 * 1024 * 1024 * 1024,
            AUDIO_DECODE_TIMEOUT,
            cancel,
            "audio-range-decode",
            path,
        );
        if let Some(s) = stage.as_mut() { s.finish_child(&child); }
        result.context("failed to collect ffmpeg audio range decode output")?
    };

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
    if let Some(duration) = duration_sec {
        let expected = (duration * f64::from(sample_rate)).round() as usize;
        ensure_complete_audio_window(expected, usize::from(channels), samples.len())?;
        anyhow::ensure!(!cancel(), "audio decode cancelled");
    }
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
fn probe_audio_geometry(path: &Path, audio_stream: usize) -> Result<(u32, u16, Option<String>)> {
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

    let codec = stream.get("codec_name").and_then(|v| v.as_str()).map(str::to_owned);
    Ok((sample_rate, channels, codec))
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


#[cfg(test)]
mod timed_packet_tests {
    use super::*;

    #[test]
    fn preserves_gap_and_trims_overlapping_packet_frames() {
        let mut samples = Vec::new();
        append_timed_audio_packet(&mut samples, 0, Some(0), 1000, 2, 1, |out| {
            out.extend_from_slice(&[1.0, 1.0, 2.0, 2.0]); Ok(())
        }).unwrap();
        append_timed_audio_packet(&mut samples, 0, Some(5), 1000, 2, 1, |out| {
            out.extend_from_slice(&[3.0, 3.0, 4.0, 4.0]); Ok(())
        }).unwrap();
        append_timed_audio_packet(&mut samples, 0, Some(6), 1000, 2, 0, |out| {
            out.extend_from_slice(&[8.0, 8.0, 9.0, 9.0]); Ok(())
        }).unwrap();
        assert_eq!(samples, vec![1.0, 1.0, 2.0, 2.0, 0.0, 0.0, 0.0, 0.0,
            0.0, 0.0, 3.0, 3.0, 4.0, 4.0, 9.0, 9.0]);
    }
}


#[cfg(all(test, any(windows, unix)))]
mod cancellable_pipe_tests {
    use super::*;
    use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
    use std::time::{Duration, Instant};

    // A real child keeps stdout open after writing, reproducing a stalled
    // FFmpeg pipe without depending on media, codecs, or timing of decoding.
    fn fixture(bytes: &[u8], keep_open: bool) -> PersistentFfmpegDecoder {
        #[cfg(windows)]
        let mut cmd = {
            let mut cmd = StdCommand::new("powershell.exe");
            crate::ffmpeg::no_window::no_window(&mut cmd);
            let values = bytes.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
            let write = if bytes.is_empty() { String::new() } else {
                format!("$s=[Console]::OpenStandardOutput(); $b=[byte[]]@({values}); $s.Write($b,0,$b.Length); $s.Flush();")
            };
            let sleep = if keep_open { "Start-Sleep -Seconds 30" } else { "" };
            cmd.args(["-NoProfile", "-NonInteractive", "-Command", &format!("{write} {sleep}")]);
            cmd
        };
        #[cfg(unix)]
        let mut cmd = {
            let mut cmd = StdCommand::new("sh");
            let octal = bytes.iter().map(|b| format!("\\{b:03o}")).collect::<String>();
            let sleep = if keep_open { "exec sleep 30" } else { "" };
            cmd.args(["-c", &format!("printf '{octal}'; {sleep}")]);
            cmd
        };
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let stdout = std::io::BufReader::with_capacity(64 * 1024, child.stdout.take().unwrap());
        PersistentFfmpegDecoder {
            child, stdout, sample_rate: 48_000, channels: 2, next_frame: 0,
            history_start_frame: 0, history: Default::default(), history_cap_frames: 48_000,
            eof: false, last_used: Instant::now(), lifecycle_trace: None,
        }
    }

    fn wait_for_data(decoder: &PersistentFfmpegDecoder) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match decoder.stdout.available().unwrap() {
                Some(n) if n > 0 => return,
                None => panic!("fixture closed before writing"),
                _ => {}
            }
            assert!(Instant::now() < deadline, "fixture did not write");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn cancel_stalled(mut decoder: PersistentFfmpegDecoder, start: u64) {
        let flag = Arc::new(AtomicBool::new(false));
        let trigger = flag.clone();
        let worker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            trigger.store(true, Ordering::Release);
        });
        let started = Instant::now();
        let result = decoder.read_frames(start, 4, &|| flag.load(Ordering::Acquire));
        let elapsed = started.elapsed();
        worker.join().unwrap();
        assert!(result.unwrap_err().to_string().contains("cancelled"));
        assert!(elapsed < Duration::from_secs(2), "read remained blocked: {elapsed:?}");
        assert_eq!(decoder.next_frame, 0);
    }

    #[test]
    fn cancellation_without_incoming_bytes() {
        cancel_stalled(fixture(&[], true), 0);
    }

    #[test]
    fn cancellation_after_partial_pcm() {
        let decoder = fixture(&[1, 2, 3], true);
        wait_for_data(&decoder);
        cancel_stalled(decoder, 0);
    }

    #[test]
    fn cancellation_during_preroll() {
        let decoder = fixture(&[0; 8], true);
        wait_for_data(&decoder);
        cancel_stalled(decoder, 100);
    }

    #[test]
    fn complete_pcm_is_bit_exact_and_short_eof_is_rejected() {
        let samples = [0.25f32, -0.5, 1.0, 0.0, -0.125, 0.75, 0.5, -1.0];
        let bytes: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut decoder = fixture(&bytes, false);
        assert_eq!(decoder.read_frames(0, 4, &|| false).unwrap(), samples);
        let mut short = fixture(&bytes[..8], false);
        let error = short.read_frames(0, 4, &|| false).unwrap_err();
        assert!(error.is::<IncompleteAudioWindow>());
        assert!(ensure_complete_audio_window(4, 2, 8).is_ok());
        assert!(ensure_complete_audio_window(4, 2, 7).is_err());
    }

    #[test]
    fn cancellation_cannot_replace_a_newer_decoder() {
        let pool: Arc<std::sync::Mutex<DecoderPool<PersistentFfmpegDecoder>>> = Default::default();
        let key = AudioSourceKey {
            canonical: "pipe-fixture".into(), len: 1, mtime_ns: 1, audio_stream: 0,
        };
        let (old, _) = DecoderLease::checkout(&pool, key.clone());
        let mut decoder = fixture(&[], true);
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            let result = decoder.read_frames(0, 4, &|| worker_cancel.load(Ordering::Acquire));
            assert!(result.is_err());
            drop(decoder); // Never publish a partially consumed decoder.
            drop(old);
        });
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let (new, _) = DecoderLease::checkout(&pool, key.clone());
        assert!(new.publish(fixture(&[], true), |d| d.last_used).is_empty());
        cancel.store(true, Ordering::Release);
        worker.join().unwrap();
        drop(new);
        let (_, current) = DecoderLease::checkout(&pool, key);
        assert!(current.is_some());
        drop(current);
    }
}

#[cfg(test)]
mod decoder_pool_tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    type Pool = Arc<Mutex<DecoderPool<TestDecoder>>>;
    struct TestDecoder {
        id: usize,
        used: Instant,
        on_drop: Option<Box<dyn FnOnce() + Send>>,
    }
    impl Drop for TestDecoder {
        fn drop(&mut self) {
            if let Some(f) = self.on_drop.take() { f(); }
        }
    }
    fn key(n: usize) -> AudioSourceKey {
        AudioSourceKey {
            canonical: std::path::PathBuf::from(format!("test-source-{n}")),
            len: 1, mtime_ns: 1, audio_stream: 0,
        }
    }
    fn decoder(id: usize) -> TestDecoder {
        TestDecoder { id, used: Instant::now() + Duration::from_millis(id as u64), on_drop: None }
    }
    fn publish(lease: &DecoderLease<TestDecoder>, d: TestDecoder) -> Vec<TestDecoder> {
        lease.publish(d, |d| d.used)
    }

    #[test]
    fn newer_checkout_revokes_older_publication_even_after_newer_finishes() {
        let pool: Pool = Default::default();
        let (old, _) = DecoderLease::checkout(&pool, key(1));
        let (new, _) = DecoderLease::checkout(&pool, key(1));
        assert!(publish(&new, decoder(2)).is_empty());
        drop(new);
        let rejected = publish(&old, decoder(1));
        assert_eq!(rejected[0].id, 1);
        drop(rejected);
        drop(old);
        let (_, current) = DecoderLease::checkout(&pool, key(1));
        assert_eq!(current.unwrap().id, 2);
    }

    #[test]
    fn cancelled_checkout_cannot_publish_or_remove_a_newer_owner() {
        let pool: Pool = Default::default();
        let (old, _) = DecoderLease::checkout(&pool, key(1));
        let (new, _) = DecoderLease::checkout(&pool, key(1));
        drop(old);
        assert!(publish(&new, decoder(2)).is_empty());
        drop(new);
        let (cancelled, _) = DecoderLease::checkout(&pool, key(2));
        drop(cancelled);
        assert!(!pool.lock().unwrap().owners.contains_key(&key(2)));
    }

    #[test]
    fn eviction_and_rejected_items_are_destroyed_outside_the_mutex() {
        let pool: Pool = Default::default();
        let check = |id| {
            let weak = Arc::downgrade(&pool);
            let mut d = decoder(id);
            d.on_drop = Some(Box::new(move || {
                if let Some(pool) = weak.upgrade() {
                    assert!(pool.try_lock().is_ok(), "decoder dropped under pool lock");
                }
            }));
            d
        };
        for id in 0..=MAX_PERSISTENT_DECODERS {
            let (lease, _) = DecoderLease::checkout(&pool, key(id));
            let retired = publish(&lease, check(id));
            if id == MAX_PERSISTENT_DECODERS {
                assert_eq!(retired.len(), 1);
                assert_eq!(retired[0].id, 0);
            }
            drop(retired);
        }
        assert_eq!(pool.lock().unwrap().idle.len(), MAX_PERSISTENT_DECODERS);
        let (old, _) = DecoderLease::checkout(&pool, key(20));
        let (new, _) = DecoderLease::checkout(&pool, key(20));
        drop(publish(&old, check(20)));
        drop(publish(&new, check(21)));
    }

    #[test]
    fn slow_retirement_does_not_block_unrelated_checkout() {
        let pool: Pool = Default::default();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let worker_pool = pool.clone();
        let worker = std::thread::spawn(move || {
            let (old, _) = DecoderLease::checkout(&worker_pool, key(1));
            let (_new, _) = DecoderLease::checkout(&worker_pool, key(1));
            let mut d = decoder(1);
            d.on_drop = Some(Box::new(move || {
                started_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            }));
            drop(publish(&old, d));
        });
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let available = pool.try_lock().is_ok();
        release_tx.send(()).unwrap();
        worker.join().unwrap();
        assert!(available, "retirement held the pool mutex");
    }

    // Deterministic fake-spawn barriers exercise the production lease protocol.
    // A session replacement signals cancellation through the caller's predicate.
    #[test]
    fn project_replacement_during_spawn_rejects_old_owner() {
        let pool: Pool = Default::default();
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (resume_tx, resume_rx) = std::sync::mpsc::channel();
        let worker_pool = pool.clone();
        let worker_cancel = cancelled.clone();
        let worker = std::thread::spawn(move || {
            let (lease, _) = DecoderLease::checkout(&worker_pool, key(1));
            started_tx.send(()).unwrap();
            resume_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            // The production path checks cancellation after synchronous spawn.
            let spawned = decoder(1);
            if worker_cancel.load(std::sync::atomic::Ordering::Acquire) {
                drop(spawned);
            } else {
                drop(publish(&lease, spawned));
            }
        });
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        cancelled.store(true, std::sync::atomic::Ordering::Release);
        let (new, _) = DecoderLease::checkout(&pool, key(1));
        assert!(publish(&new, decoder(2)).is_empty());
        drop(new);
        resume_tx.send(()).unwrap();
        worker.join().unwrap();
        let (_, current) = DecoderLease::checkout(&pool, key(1));
        assert_eq!(current.unwrap().id, 2);
    }

    #[test]
    fn newer_request_wins_when_older_spawn_finishes_last() {
        let pool: Pool = Default::default();
        let (old, _) = DecoderLease::checkout(&pool, key(1));
        let (new, _) = DecoderLease::checkout(&pool, key(1));
        assert!(publish(&new, decoder(2)).is_empty());
        drop(new);
        assert_eq!(publish(&old, decoder(1))[0].id, 1);
        drop(old);
        let (_, current) = DecoderLease::checkout(&pool, key(1));
        assert_eq!(current.unwrap().id, 2);
    }

    #[test]
    fn simultaneous_same_source_publication_is_owned_by_latest_checkout() {
        let pool: Pool = Default::default();
        let first = DecoderLease::checkout(&pool, key(1)).0;
        let second = DecoderLease::checkout(&pool, key(1)).0;
        let worker = std::thread::spawn(move || drop(publish(&first, decoder(1))));
        assert!(publish(&second, decoder(2)).is_empty());
        worker.join().unwrap();
        drop(second);
        let (_, current) = DecoderLease::checkout(&pool, key(1));
        assert_eq!(current.unwrap().id, 2);
    }

    #[test]
    fn sustained_concurrent_checkout_eviction_stays_bounded() {
        let pool: Pool = Default::default();
        let mut workers = Vec::new();
        for worker in 0..4 {
            let pool = pool.clone();
            workers.push(std::thread::spawn(move || {
                for i in 0..200 {
                    let (lease, old) = DecoderLease::checkout(&pool, key((i + worker) % 12));
                    drop(old);
                    drop(publish(&lease, decoder(worker * 200 + i)));
                }
            }));
        }
        for worker in workers { worker.join().unwrap(); }
        let state = pool.lock().unwrap();
        assert!(state.idle.len() <= MAX_PERSISTENT_DECODERS);
        assert!(state.owners.is_empty());
    }

    #[test]
    fn cancelled_spawn_and_rejected_publication_retire_outside_lock() {
        let pool: Pool = Default::default();
        let (old, _) = DecoderLease::checkout(&pool, key(1));
        let (new, _) = DecoderLease::checkout(&pool, key(1));
        let mut d = decoder(1);
        let weak = Arc::downgrade(&pool);
        d.on_drop = Some(Box::new(move || {
            assert!(weak.upgrade().unwrap().try_lock().is_ok());
        }));
        drop(publish(&old, d));
        assert!(publish(&new, decoder(2)).is_empty());
    }


    // Opt-in integration smoke test using an existing local audio fixture.
    #[test]
    #[ignore = "requires OCTAVIUS_FFMPEG_TRACE_FIXTURE and bundled FFmpeg"]
    fn lifecycle_trace_real_ffmpeg_smoke() {
        let path = std::path::PathBuf::from(std::env::var_os("OCTAVIUS_FFMPEG_TRACE_FIXTURE")
            .expect("set OCTAVIUS_FFMPEG_TRACE_FIXTURE to a 48 kHz stereo WAV"));
        let _context = crate::audio_stage_trace::begin("lifecycle-smoke", 0, 0, 1);
        let a = try_decode_range_persistent(&path, 0, 48_000, 2, Some("pcm_s16le"), 2.0, 0.1, &|| false)
            .unwrap().unwrap();
        assert_eq!(a.data.len(), 4_800 * 2);
        let b = try_decode_range_persistent(&path, 0, 48_000, 2, Some("pcm_s16le"), 8.0, 0.1, &|| false)
            .unwrap().unwrap();
        assert_eq!(b.data.len(), 4_800 * 2);
        // Remove the idle decoder so its termination is observed in this test.
        let key = AudioSourceKey::from_path(&path, 0).unwrap();
        let (_, decoder) = DecoderLease::checkout(&PERSISTENT_AUDIO_POOL, key);
        drop(decoder);
    }

}
