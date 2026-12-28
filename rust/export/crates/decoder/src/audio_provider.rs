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
    let (sample_rate, channels, codec) = probe_audio_geometry_cached(path, audio_stream)?;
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
        let mut cmd = StdCommand::new(&ffmpeg);
        crate::ffmpeg::no_window::no_window(&mut cmd);
        cmd.arg("-hide_banner").arg("-loglevel").arg("error");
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
            .stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| anyhow::anyhow!("failed to spawn persistent ffmpeg audio decoder: {e}"))?;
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
        use std::io::Read as _;
        let ch = usize::from(self.channels).max(1);
        let frame_bytes = ch * std::mem::size_of::<f32>();
        let mut out = Vec::with_capacity(want_frames.saturating_mul(ch));

        // 1. Serve any overlapping prefix straight from trailing history.
        if want_start < self.next_frame {
            let skip = (want_start.saturating_sub(self.history_start_frame)) as usize;
            let hist_frames = self.history.len() / ch;
            let avail = hist_frames.saturating_sub(skip);
            let take = avail.min(want_frames);
            let sample_lo = skip * ch;
            let sample_hi = sample_lo + take * ch;
            for i in sample_lo..sample_hi {
                out.push(self.history[i]);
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
                let n = self.stdout.read(&mut chunk_slice[got..want_b])?;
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
            for c in chunk_slice[..usable].chunks_exact(4) {
                self.history.push_back(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
            }
            self.next_frame = self.next_frame.saturating_add(frames_read as u64);
            self.trim_history(ch);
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
                let n = self.stdout.read(&mut chunk_slice[got..want_b])?;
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
            for c in chunk_slice[..usable].chunks_exact(4) {
                let s = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                out.push(s);
                self.history.push_back(s);
            }
            self.next_frame = self.next_frame.saturating_add(frames_read as u64);
            self.trim_history(ch);
            remaining_frames = remaining_frames.saturating_sub(frames_read);
        }
        self.last_used = std::time::Instant::now();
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

impl Drop for PersistentFfmpegDecoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static PERSISTENT_AUDIO_POOL: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<AudioSourceKey, PersistentFfmpegDecoder>>,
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

    // Extract or spawn OUTSIDE the pool lock so concurrent streams (A1, A2,
    // waveform) do not block each other on pipe I/O.
    let mut decoder = {
        let mut pool = PERSISTENT_AUDIO_POOL.lock().unwrap_or_else(|p| p.into_inner());
        let existing = pool.remove(&key);
        match existing {
            Some(d) if d.covers_start(want_start) => d,
            Some(stale) => {
                drop(stale);
                PersistentFfmpegDecoder::spawn(path, audio_stream, sample_rate, channels, codec, start_sec)?
            }
            None => {
                PersistentFfmpegDecoder::spawn(path, audio_stream, sample_rate, channels, codec, start_sec)?
            }
        }
    };

    let result = decoder.read_frames(want_start, want_frames, cancel);
    match result {
        Ok(samples) if !samples.is_empty() => {
            if !decoder.eof {
                let mut pool = PERSISTENT_AUDIO_POOL.lock().unwrap_or_else(|p| p.into_inner());
                while pool.len() >= MAX_PERSISTENT_DECODERS {
                    let victim = pool
                        .iter()
                        .min_by_key(|(_, d)| d.last_used)
                        .map(|(k, _)| k.clone());
                    let Some(victim) = victim else { break };
                    pool.remove(&victim);
                }
                pool.insert(key, decoder);
            }
            Ok(Some(DecodedAudio { sample_rate, channels, data: samples }))
        }
        Ok(_) => Ok(None),
        Err(e) => {
            // Drop desynced/cancelled decoder; propagate cancellation immediately.
            drop(decoder);
            if cancel() {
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
