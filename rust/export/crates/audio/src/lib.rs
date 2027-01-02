pub mod analysis;
pub mod automation;
mod downmix;
pub mod dsp;
pub mod master_limiter;
pub mod probe;
#[cfg(test)]
mod probe_tests;
pub mod rack;
pub mod range_effects;

use anyhow::{Context, Result};
use downmix::to_stereo;
use ner_protocol::snapshot::{ExportClip, ExportSnapshot};
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};
use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use tracing::{debug, info, warn};

// Auto deliberately rejects AAC in Symphonia for priming correctness. Remember
// only that explicit rejection, never arbitrary probe/decode failures. The
// fingerprint is checked again before insertion and on every lookup.
#[derive(Clone, PartialEq, Eq)]
struct AacProbeKey {
    path: PathBuf,
    len: u64,
    modified: SystemTime,
    requested_stream: Option<usize>,
}
fn aac_probe_key(path: &Path, stream: Option<usize>) -> Option<AacProbeKey> {
    let meta = std::fs::metadata(path).ok()?;
    Some(AacProbeKey { path: path.to_path_buf(), len: meta.len(),
        modified: meta.modified().ok()?, requested_stream: stream })
}
fn aac_probe_cache() -> &'static Mutex<std::collections::VecDeque<(AacProbeKey, usize)>> {
    static CACHE: std::sync::OnceLock<Mutex<std::collections::VecDeque<(AacProbeKey, usize)>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}
fn cached_aac_stream(key: &AacProbeKey) -> Option<usize> {
    let cache = aac_probe_cache().lock().unwrap_or_else(|p| p.into_inner());
    cache.iter().find(|(k, _)| k == key).map(|(_, stream)| *stream)
}
fn remember_aac_stream(key: AacProbeKey, stream: usize) {
    let mut cache = aac_probe_cache().lock().unwrap_or_else(|p| p.into_inner());
    if cache.iter().any(|(k, _)| k == &key) { return; }
    if cache.len() >= 64 { cache.pop_front(); }
    cache.push_back((key, stream));
}

// ─── Decoded Audio Cache (Phase 4: 128 MB LRU budget for 8 GB baseline) ──────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedCacheStats {
    pub hits: usize,
    pub misses: usize,
    pub entries: usize,
    pub bytes: usize,
}

static CACHE_HITS: AtomicUsize = AtomicUsize::new(0);
static CACHE_MISSES: AtomicUsize = AtomicUsize::new(0);

struct DecodedCacheEntry {
    fingerprint: (SystemTime, u64),
    data: Arc<DecodedAudioData>,
    /// ACTUAL retained allocation: `samples.capacity() * size_of::<f32>()`.
    /// Not `len * 4` — a Vec can retain spare capacity far above its len,
    /// and the allocation is what lives in RAM.
    retained_bytes: usize,
    last_access: Instant,
}

/// The process-wide decoded-PCM cache plus its RAII accounting.
///
/// Scope: ONE global instance per process (`DECODED_AUDIO_CACHE`), fixed
/// `MAX_CACHE_BYTES` budget, independent of the global pressure hard
/// ceiling (but every growth consults `request_memory_admission`). The
/// `SubsystemAccounting` is a field, so an instance used in tests returns
/// its bytes on drop; the production static lives for the process and
/// therefore never drops.
struct DecodedAudioCache {
    entries: HashMap<PathBuf, DecodedCacheEntry>,
    accounting: ner_protocol::resource_pressure::SubsystemAccounting,
}

impl DecodedAudioCache {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::DecodedAudioCache,
            ),
        }
    }

    fn retained_bytes(&self) -> usize {
        self.entries.values().map(|e| e.retained_bytes).sum()
    }

    fn sync_accounting(&self) {
        self.accounting.set(self.retained_bytes() as u64);
    }

    /// Cached PCM for `path` at the matching fingerprint; a hit refreshes
    /// LRU recency and returns a DEEP CLONE (consumer-owned, never the
    /// cached allocation itself).
    fn lookup(&mut self, path: &Path, fingerprint: (SystemTime, u64)) -> Option<DecodedAudioData> {
        let entry = self.entries.get_mut(path)?;
        if entry.fingerprint != fingerprint {
            return None;
        }
        entry.last_access = Instant::now();
        Some((*entry.data).clone())
    }

    /// Insert or replace one decoded buffer. Same-key replacement counts only
    /// the latest allocation (the old entry leaves the total first). Evicts
    /// oldest-first until the byte budget holds. Returns false (no mutation)
    /// when the single allocation exceeds the budget.
    fn insert_decoded(
        &mut self,
        path: PathBuf,
        fingerprint: (SystemTime, u64),
        decoded: &DecodedAudioData,
    ) -> bool {
        self.insert_data(path, fingerprint, Arc::new(decoded.clone()))
    }

    /// Insert an already-owned buffer. The accounted size is the capacity
    /// of the allocation actually stored in this entry — a `Vec` clone owns
    /// its own allocation sized for the elements it holds, so the caller's
    /// source buffer capacity is NOT what is retained.
    fn insert_data(
        &mut self,
        path: PathBuf,
        fingerprint: (SystemTime, u64),
        data: Arc<DecodedAudioData>,
    ) -> bool {
        let retained = data.samples.capacity() * std::mem::size_of::<f32>();
        if retained > MAX_CACHE_BYTES {
            return false;
        }
        self.entries.remove(&path);
        self.evict_lru_to(MAX_CACHE_BYTES.saturating_sub(retained));
        self.entries.insert(
            path,
            DecodedCacheEntry {
                fingerprint,
                data,
                retained_bytes: retained,
                last_access: Instant::now(),
            },
        );
        self.sync_accounting();
        true
    }

    /// Evict least-recently-used entries until retained bytes ≤ target.
    /// Returns the bytes released. Used by the 128 MiB budget on insert and
    /// by the pressure reclaimer.
    fn evict_lru_to(&mut self, target_bytes: usize) -> usize {
        let before = self.retained_bytes();
        while self.retained_bytes() > target_bytes {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.last_access)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.entries.remove(&oldest);
        }
        let released = before - self.retained_bytes();
        self.sync_accounting();
        released
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.accounting.set(0);
    }
}

static DECODED_AUDIO_CACHE: std::sync::LazyLock<Mutex<DecodedAudioCache>> =
    std::sync::LazyLock::new(|| {
        // Registered once for the process lifetime (no guard: the cache is a
        // static). The reclaimer locks the cache; no code path calls
        // admission while holding that lock, so this cannot self-deadlock.
        let _ = ner_protocol::resource_pressure::register_reclaimer(
            "decoded_audio_cache",
            reclaim_decoded_audio,
        );
        Mutex::new(DecodedAudioCache::new())
    });

const MAX_CACHE_BYTES: usize = 128 * 1024 * 1024; // 128 MB

/// Retained-byte target for a pressure tier: Normal keeps the full budget,
/// Elevated halves it, Critical quarters it.
fn reclaim_target_bytes(tier: ner_protocol::resource_pressure::ResourcePressureTier) -> usize {
    use ner_protocol::resource_pressure::ResourcePressureTier;
    match tier {
        ResourcePressureTier::Normal => MAX_CACHE_BYTES,
        ResourcePressureTier::Elevated => MAX_CACHE_BYTES / 2,
        ResourcePressureTier::Critical => MAX_CACHE_BYTES / 4,
    }
}

/// Registered pressure reclaimer: evict LRU PCM down to the tier target and
/// report the released bytes. Deliberately performs NO admission call (that
/// would recurse into `enforce_pressure_policy`).
fn reclaim_decoded_audio(tier: ner_protocol::resource_pressure::ResourcePressureTier) -> u64 {
    let Ok(mut guard) = DECODED_AUDIO_CACHE.lock() else {
        return 0;
    };
    guard.evict_lru_to(reclaim_target_bytes(tier)) as u64
}

/// Cache `decoded` for `path` after reserving the clone's allocation.
/// Rejection leaves existing entries and accounting untouched.
fn cache_decoded_into(
    cache: &Mutex<DecodedAudioCache>,
    path: PathBuf,
    fingerprint: (SystemTime, u64),
    decoded: &DecodedAudioData,
) -> bool {
    // A clone allocates its own samples. Reserve the full allocation before
    // cloning, including replacement races, and retain the permit through insert.
    let Some(bytes) = decoded.samples.len().checked_mul(std::mem::size_of::<f32>()) else {
        return false;
    };
    if bytes > MAX_CACHE_BYTES {
        return false;
    }
    let Some(_permit) = ner_protocol::resource_pressure::try_reserve_foreground(bytes as u64) else {
        return false;
    };
    let data = Arc::new(decoded.clone());
    if data.samples.capacity().saturating_mul(std::mem::size_of::<f32>()) > bytes {
        return false;
    }
    match cache.lock() {
        Ok(mut guard) => guard.insert_data(path, fingerprint, data),
        Err(_) => false,
    }
}

fn cache_decoded(path: PathBuf, fingerprint: (SystemTime, u64), decoded: &DecodedAudioData) {
    let _ = cache_decoded_into(&DECODED_AUDIO_CACHE, path, fingerprint, decoded);
}

/// True when a Symphonia track carries audio codec parameters.
///
/// `default_track()` returns the first track regardless of kind, which for
/// MP4/MOV/WebM is often the video track — creating an audio decoder for it
/// fails and the clip plays silent (A1). Audio tracks are the ones with a
/// channel layout / sample rate.
fn is_audio_track(track: &symphonia::core::formats::Track) -> bool {
    track.codec_params.channels.is_some() || track.codec_params.sample_rate.is_some()
}

/// Choose a decodable audio track: the format's default when it really is
/// audio, otherwise the first audio track. `None` means the container has no
/// audio stream (a valid video-only file).
fn select_audio_track(
    tracks: &[symphonia::core::formats::Track],
    default_id: Option<u32>,
) -> Option<&symphonia::core::formats::Track> {
    if let Some(id) = default_id {
        if let Some(track) = tracks
            .iter()
            .find(|track| track.id == id && is_audio_track(track))
        {
            return Some(track);
        }
    }
    tracks.iter().find(|track| is_audio_track(track))
}

/// Reserve room for `frames * channels` samples before appending a decoded
/// packet. `try_reserve` reports allocation failure as an error we can return;
/// plain `Vec::push` growth aborts the process on failure, which is exactly
/// the `STATUS_STACK_BUFFER_OVERRUN` signature seen with long clips.
fn reserve_pcm(out: &mut Vec<f32>, frames: usize, channels: usize) -> Result<()> {
    let additional = frames
        .checked_mul(channels)
        .ok_or_else(|| anyhow::anyhow!("audio PCM sample count overflow"))?;
    if out.try_reserve(additional).is_err() {
        let requested = additional.saturating_mul(std::mem::size_of::<f32>());
        let pressure = ner_protocol::resource_pressure::AllocationPressure {
            tag: "audio_pcm_decode",
            requested_bytes: requested,
        };
        ner_protocol::resource_pressure::record_allocation_pressure(pressure);
        return Err(pressure.into());
    }
    Ok(())
}

pub fn decoded_cache_stats() -> DecodedCacheStats {
    let hits = CACHE_HITS.load(Ordering::Relaxed);
    let misses = CACHE_MISSES.load(Ordering::Relaxed);
    let (entries, bytes) = if let Ok(guard) = DECODED_AUDIO_CACHE.lock() {
        (guard.entries.len(), guard.retained_bytes())
    } else {
        (0, 0)
    };
    DecodedCacheStats {
        hits,
        misses,
        entries,
        bytes,
    }
}

pub fn clear_decoded_cache() {
    if let Ok(mut guard) = DECODED_AUDIO_CACHE.lock() {
        guard.clear();
    }
    CACHE_HITS.store(0, Ordering::Relaxed);
    CACHE_MISSES.store(0, Ordering::Relaxed);
}

/// AU-3: one clip whose audio could not be rendered (asset missing or
/// undecodable). Audio-only clips land in `failures` (the export must
/// fail naming them); audio embedded in video clips lands in `warnings`
/// (named degradation, export continues) — silent gaps are not allowed.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioClipFailure {
    pub clip_id: String,
    pub src: String,
    pub reason: String,
}

impl AudioClipFailure {
    pub fn describe(&self) -> String {
        format!("clip {} ({}): {}", self.clip_id, self.src, self.reason)
    }
}

fn record_audio_clip_issue(
    failures: &mut Vec<AudioClipFailure>,
    warnings: &mut Vec<AudioClipFailure>,
    is_video: bool,
    clip_id: &str,
    src: &str,
    reason: String,
) {
    let failure = AudioClipFailure {
        clip_id: clip_id.to_string(),
        src: src.to_string(),
        reason,
    };
    if is_video {
        warnings.push(failure);
    } else {
        failures.push(failure);
    }
}

/// A successful probe with no audio streams identifies normal silent footage.
/// A failed probe must preserve the original decode warning.
pub fn confirmed_video_without_audio(path: &Path) -> bool {
    let Ok(ffprobe) = ner_decoder::find_ffprobe() else { return false };
    let Ok(result) = std::process::Command::new(ffprobe)
        .args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0"])
        .arg(path).output() else { return false };
    result.status.success() && result.stdout.iter().all(u8::is_ascii_whitespace)
}

/// Mixed audio output with PCM samples.
#[derive(Debug, Clone)]
pub struct MixedAudio {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
    pub duration_secs: f64,
    /// Audio-only clips that could not be rendered (AU-3) — fatal.
    pub failures: Vec<AudioClipFailure>,
    /// Video-embedded audio that could not be rendered (AU-3) — named
    /// warnings; the export continues with those gaps identified.
    pub warnings: Vec<AudioClipFailure>,
}

/// Maximum target-rate frames rendered per streaming window (PRA-02):
/// 5 s at 48 kHz. A stereo window buffer is 240_000 × 2 × 4 B ≈ 1.9 MB;
/// per-voice decode/resample chunks are far smaller. Peak audio memory is
/// therefore O(window), independent of timeline duration.
pub const AUDIO_EXPORT_WINDOW_FRAMES: usize = 240_000;

/// Adaptive export audio window (Phase 7): smaller windows under pressure
/// bound mixer/voice buffering tighter (60k frames ≈ 1.25 s at 48 kHz);
/// never above the historical cap. Sample-accurate continuity is
/// window-size independent (voices pull sequentially across windows).
pub fn adaptive_audio_window_frames(
    tier: ner_protocol::resource_pressure::ResourcePressureTier,
) -> usize {
    use ner_protocol::resource_pressure::ResourcePressureTier;
    match tier {
        ResourcePressureTier::Normal => AUDIO_EXPORT_WINDOW_FRAMES,
        ResourcePressureTier::Elevated => AUDIO_EXPORT_WINDOW_FRAMES / 2,
        ResourcePressureTier::Critical => AUDIO_EXPORT_WINDOW_FRAMES / 4,
    }
}

/// Source frames buffered per decode/resample chunk inside a clip voice.
const AUDIO_STREAM_SOURCE_CHUNK_FRAMES: usize = 16_384;

/// Outcome accounting for [`AudioMixer::render_audio_streaming`].
#[derive(Debug, Clone, PartialEq)]
pub struct StreamingAudioStats {
    /// Virtual samples emitted to the sink (post window-slice).
    pub frames_written: u64,
    /// Number of sink calls made.
    pub windows: u64,
    /// Total virtual stream length (before window slicing).
    pub total_virtual_samples: u64,
    /// Reference-semantics duration: max clip end in seconds (no tail).
    pub duration_secs: f64,
    /// Audio-only clips that could not be rendered (AU-3) — fatal.
    pub failures: Vec<AudioClipFailure>,
    /// Video-embedded audio that could not be rendered (AU-3) — warnings.
    pub warnings: Vec<AudioClipFailure>,
}

/// Sequential source reader for one clip: Symphonia packets decoded in
/// order (bounded by the caller's chunk size). Containers Symphonia
/// cannot probe fall back to a bounded ffmpeg pipe decode (Phase 6.1) —
/// still windowed, never whole-file. A source neither decoder can read
/// fails the open explicitly (fail-closed); there is no whole-clip
/// materialization path left in streaming playback/export.
enum SourceKind {
    Symphonia {
        reader: Box<dyn symphonia::core::formats::FormatReader>,
        decoder: Box<dyn Decoder>,
        track_id: u32,
        time_base: Option<symphonia::core::units::TimeBase>,
        source_frame: u64,
        buffer: std::collections::VecDeque<f32>,
        eof: bool,
    },
    FfmpegPipe {
        child: std::process::Child,
        stdout: std::process::ChildStdout,
        stderr_drain: Option<std::thread::JoinHandle<Vec<u8>>>,
        buffer: std::collections::VecDeque<f32>,
        eof: bool,
    },
}

struct SourceReader {
    kind: SourceKind,
    sample_rate: u32,
    channels: u16,
}

impl SourceReader {
    fn open(_mixer: &AudioMixer, path: &Path) -> Result<Self> {
        Self::open_on_stream(path, None)
    }

    fn open_on_stream(path: &Path, stream: Option<usize>) -> Result<Self> {
        let selected_stream = std::cell::Cell::new(stream);
        match Self::open_symphonia(path, stream, &selected_stream) {
            Ok(reader) => Ok(reader),
            Err(symphonia_err) => {
                debug!(
                    "streaming source {} not symphonia-readable ({symphonia_err:#}); bounded ffmpeg pipe fallback",
                    path.display()
                );
                Self::open_ffmpeg_pipe_on_stream(path, selected_stream.get().unwrap_or(0)).map_err(|pipe_err| {
                    anyhow::anyhow!(
                        "audio source {} cannot be decoded in bounded streaming mode \
                         (symphonia: {symphonia_err:#}; ffmpeg pipe: {pipe_err:#})",
                        path.display()
                    )
                })
            }
        }
    }

    /// Bounded fallback decoder (Phase 6.1): ffmpeg decodes the source to
    /// raw f32le at its NATIVE rate/channels on stdout; samples are pulled
    /// in caller-bounded chunks exactly like the Symphonia path, so a
    /// multi-hour exotic-container clip never materializes in RAM.
    /// Fails explicitly when the source yields no samples at all.
    fn open_ffmpeg_pipe(path: &Path) -> Result<Self> {
        Self::open_ffmpeg_pipe_on_stream(path, 0)
    }

    fn open_ffmpeg_pipe_on_stream(path: &Path, stream: usize) -> Result<Self> {
        let (sample_rate, channels) = Self::probe_ffmpeg_params(path, stream)?;
        let ffmpeg = ner_decoder::find_ffmpeg()
            .context("ffmpeg not found for bounded audio fallback decode")?;
        let mut cmd = std::process::Command::new(&ffmpeg);
        cmd.arg("-v")
            .arg("error")
            .arg("-i")
            .arg(path)
            .args([
                "-map", &format!("0:a:{stream}"),
                "-af", ner_decoder::AUDIO_TIMESTAMP_FILTER,
                "-f",
                "f32le",
                "-acodec",
                "pcm_f32le",
                "-ac",
                &channels.to_string(),
                "-ar",
                &sample_rate.to_string(),
                "pipe:1",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = cmd
            .spawn()
            .with_context(|| format!("failed to spawn ffmpeg pipe decoder for {path:?}"))?;
        // Hard-exit containment where the host registered it (best-effort;
        // Drop below kills + reaps on every graceful path).
        match ner_decoder::streaming::process::contain_child_process(child.id()) {
            ner_decoder::streaming::process::ContainmentOutcome::Failed => {
                warn!(
                    "audio pipe decoder {} could not be assigned to kill-on-job-close containment",
                    child.id()
                );
            }
            ner_decoder::streaming::process::ContainmentOutcome::Assigned
            | ner_decoder::streaming::process::ContainmentOutcome::NoHook => {}
        }
        let stdout = child
            .stdout
            .take()
            .context("ffmpeg pipe decoder stdout not piped")?;
        let mut stderr = child.stderr.take();
        let stderr_drain = std::thread::Builder::new()
            .name("audio-ffmpeg-stderr".into())
            .spawn(move || {
                use std::io::Read as _;
                // Bounded tail: keep only the last 8 KiB for diagnostics.
                let mut tail: std::collections::VecDeque<u8> = std::collections::VecDeque::new();
                let mut buf = [0u8; 8192];
                if let Some(ref mut s) = stderr {
                    loop {
                        match s.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                tail.extend(&buf[..n]);
                                while tail.len() > 8192 {
                                    tail.pop_front();
                                }
                            }
                        }
                    }
                }
                tail.into_iter().collect::<Vec<u8>>()
            })
            .ok();
        let mut reader = Self {
            kind: SourceKind::FfmpegPipe {
                child,
                stdout,
                stderr_drain,
                buffer: std::collections::VecDeque::new(),
                eof: false,
            },
            sample_rate,
            channels,
        };
        // Probe one chunk now: a source yielding nothing is an explicit
        // unsupported-format failure, not a silent empty voice. Probed
        // samples stay in the buffer (nothing is consumed or lost).
        let probed_empty = match &mut reader.kind {
            SourceKind::FfmpegPipe {
                stdout,
                buffer,
                eof,
                ..
            } => {
                Self::fill_pipe(stdout, buffer, eof, channels as usize, 8192)?;
                buffer.is_empty()
            }
            SourceKind::Symphonia { .. } => unreachable!("pipe reader just constructed"),
        };
        if probed_empty {
            let stderr_tail = reader.kill_pipe_and_collect_stderr();
            anyhow::bail!(
                "ffmpeg pipe decoder produced no samples{}",
                if stderr_tail.is_empty() {
                    String::new()
                } else {
                    format!(": {}", String::from_utf8_lossy(&stderr_tail).trim())
                }
            );
        }
        Ok(reader)
    }

    fn probe_ffmpeg_params(path: &Path, stream: usize) -> Result<(u32, u16)> {
        let ffprobe = ner_decoder::find_ffprobe()
            .context("ffprobe not found for bounded audio fallback decode")?;
        let out = std::process::Command::new(&ffprobe)
            .arg("-v")
            .arg("error")
            .arg("-select_streams")
            .arg(format!("a:{stream}"))
            .arg("-show_entries")
            .arg("stream=sample_rate,channels")
            .arg("-of")
            .arg("default=noprint_wrappers=1")
            .arg(path)
            .output()
            .with_context(|| format!("failed to run ffprobe on {path:?}"))?;
        if !out.status.success() {
            anyhow::bail!(
                "ffprobe failed for {path:?}: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut sample_rate: Option<u32> = None;
        let mut channels: Option<u16> = None;
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("sample_rate=") {
                sample_rate = v.trim().parse().ok();
            } else if let Some(v) = line.strip_prefix("channels=") {
                channels = v.trim().parse().ok();
            }
        }
        match (sample_rate, channels) {
            (Some(sr), Some(ch)) if sr > 0 && ch > 0 => Ok((sr, ch)),
            _ => anyhow::bail!(
                "ffprobe reported no usable audio stream in {path:?}: {}",
                text.trim()
            ),
        }
    }

    /// Top the pipe buffer up to `max_frames` frames (bounded read), at
    /// EOF fewer. Partial trailing samples at EOF are dropped (truncation).
    fn fill_pipe(
        stdout: &mut std::process::ChildStdout,
        buffer: &mut std::collections::VecDeque<f32>,
        eof: &mut bool,
        channels: usize,
        max_frames: usize,
    ) -> Result<()> {
        use std::io::Read as _;
        let ch = channels.max(1);
        while buffer.len() < max_frames * ch && !*eof {
            let need = (max_frames * ch - buffer.len()) * 4;
            let mut bytes = vec![0u8; need];
            let mut filled = 0usize;
            while filled < need {
                match stdout.read(&mut bytes[filled..]) {
                    Ok(0) => {
                        *eof = true;
                        break;
                    }
                    Ok(n) => filled += n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e).context("ffmpeg pipe decoder read failed"),
                }
            }
            for chunk in bytes[..filled].chunks_exact(4) {
                buffer.push_back(f32::from_le_bytes([
                    chunk[0], chunk[1], chunk[2], chunk[3],
                ]));
            }
            if *eof {
                break;
            }
        }
        Ok(())
    }

    fn kill_pipe_and_collect_stderr(&mut self) -> Vec<u8> {
        if let SourceKind::FfmpegPipe {
            child, stderr_drain, ..
        } = &mut self.kind
        {
            let _ = child.kill();
            let _ = child.wait();
            return stderr_drain
                .take()
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
        }
        Vec::new()
    }

    fn open_symphonia(
        path: &Path,
        stream: Option<usize>,
        selected_stream: &std::cell::Cell<Option<usize>>,
    ) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("Failed to open audio file: {path:?}"))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
            .context("Failed to probe audio format")?;
        let mut format_reader = probed.format;
        let track = match stream {
            Some(index) => format_reader.tracks().iter().filter(|t| is_audio_track(t)).nth(index),
            None => select_audio_track(
                format_reader.tracks(),
                format_reader.default_track().map(|track| track.id),
            ),
        }.context("No requested audio track found")?;
        let track_id = track.id;
        selected_stream.set(format_reader.tracks().iter().filter(|t| is_audio_track(t)).position(|t| t.id == track_id));
        // Match the qualified AAC decoder used by playback and waveform
        // analysis. Symphonia's AAC output can differ at seek boundaries.
        anyhow::ensure!(track.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_AAC,
            "AAC requires the priming-aware FFmpeg decoder");
        let codec_params = track.codec_params.clone();
        let decoder: Box<dyn Decoder> = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .context("Failed to create decoder")?;
        let sample_rate = codec_params.sample_rate.unwrap_or(44100);
        let channels = codec_params.channels.map(|c| c.count() as u16).unwrap_or(2);
        Ok(Self {
            kind: SourceKind::Symphonia {
                reader: format_reader,
                decoder,
                track_id,
                time_base: codec_params.time_base,
                source_frame: 0,
                buffer: std::collections::VecDeque::new(),
                eof: false,
            },
            sample_rate,
            channels,
        })
    }

    /// Next interleaved source-rate frames (fewer only at EOF).
    fn next_frames(&mut self, mixer: &AudioMixer, max_frames: usize) -> Result<Vec<f32>> {
        let ch = self.channels.max(1) as usize;
        match &mut self.kind {
            SourceKind::FfmpegPipe {
                stdout,
                buffer,
                eof,
                ..
            } => {
                Self::fill_pipe(stdout, buffer, eof, ch, max_frames)?;
                let take = (max_frames * ch).min(buffer.len());
                Ok(buffer.drain(..take).collect())
            }
            SourceKind::Symphonia {
                reader,
                decoder,
                track_id,
                time_base,
                source_frame,
                buffer,
                eof,
            } => {
                while buffer.len() < max_frames * ch && !*eof {
                    let packet = match reader.next_packet() {
                        Ok(p) => p,
                        Err(symphonia::core::errors::Error::IoError(ref e))
                            if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                        {
                            *eof = true;
                            break;
                        }
                        Err(e) => {
                            warn!("Error reading audio packet while streaming: {e}");
                            *eof = true;
                            break;
                        }
                    };
                    if packet.track_id() != *track_id {
                        continue;
                    }
                    match decoder.decode(&packet) {
                        Ok(audio_buf) => {
                            let mut decoded = Vec::new();
                            let packet_frame = time_base.map(|tb| {
                                let t = tb.calc_time(packet.ts());
                                ((t.seconds as f64 + t.frac) * f64::from(self.sample_rate)).round() as u64
                            });
                            ner_decoder::append_timed_audio_packet(
                                &mut decoded, *source_frame, packet_frame, self.sample_rate, ch,
                                ner_decoder::audio_timestamp_tolerance(*time_base, self.sample_rate),
                                |out| mixer.extract_samples(&audio_buf, out),
                            )?;
                            *source_frame = source_frame.saturating_add((decoded.len() / ch) as u64);
                            buffer.extend(decoded);
                        }
                        Err(symphonia::core::errors::Error::DecodeError(ref msg)) => {
                            warn!("Decode error while streaming: {msg}");
                        }
                        Err(e) => {
                            warn!("Error decoding while streaming: {e}");
                            *eof = true;
                            break;
                        }
                    }
                }
                let take = (max_frames * ch).min(buffer.len());
                Ok(buffer.drain(..take).collect())
            }
        }
    }
}

impl Drop for SourceReader {
    fn drop(&mut self) {
        // Reap the ffmpeg pipe child on every path (voice end, error,
        // cancel): kill + wait + join the bounded stderr drain so no
        // decoder process or thread outlives its voice.
        if let SourceKind::FfmpegPipe {
            child, stderr_drain, ..
        } = &mut self.kind
        {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(h) = stderr_drain.take() {
                let _ = h.join();
            }
        }
    }
}

/// Chunked dry-audio generator for one clip (PRA-02): source decode →
/// target-rate resample (rubato streaming, persistent state) → trim skip,
/// yielding interleaved target-rate frames in bounded chunks. This mirrors
/// steps 1–2 of `render_audio`'s per-clip leg without materializing the
/// whole clip (or timeline) in RAM.
struct DryGen {
    reader: SourceReader,
    resampler: Option<rubato::SincFixedIn<f32>>,
    out: std::collections::VecDeque<f32>,
    trim_skip_samples: usize,
    src_eof: bool,
    drained: bool,
    rs_flushed: u64,
    target_channels: usize,
}

impl DryGen {
    fn new(mixer: &AudioMixer, path: &Path, trim_offset_secs: f64, stream: Option<usize>) -> Result<Self> {
        let reader = SourceReader::open_on_stream(path, stream)?;
        let src_rate = reader.sample_rate;
        let src_channels = reader.channels.max(1) as usize;
        let resampler = if src_rate != mixer.target_sample_rate {
            use rubato::{
                Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType,
                WindowFunction,
            };
            let params = SincInterpolationParameters {
                sinc_len: 256,
                f_cutoff: 0.95,
                interpolation: SincInterpolationType::Linear,
                oversampling_factor: 256,
                window: WindowFunction::BlackmanHarris2,
            };
            let ratio = mixer.target_sample_rate as f64 / src_rate as f64;
            Some(
                SincFixedIn::<f32>::new(
                    ratio,
                    2.0,
                    params,
                    AUDIO_STREAM_SOURCE_CHUNK_FRAMES,
                    src_channels,
                )
                .context("Failed to create streaming resampler")?,
            )
        } else {
            None
        };
        let trim_skip_samples =
            ((trim_offset_secs.max(0.0) * mixer.target_sample_rate as f64) as usize) * src_channels;
        Ok(Self {
            reader,
            resampler,
            out: std::collections::VecDeque::new(),
            trim_skip_samples,
            src_eof: false,
            drained: false,
            rs_flushed: 0,
            target_channels: src_channels,
        })
    }

    fn append_target(&mut self, interleaved: &[f32]) {
        let skip = self.trim_skip_samples.min(interleaved.len());
        self.trim_skip_samples -= skip;
        self.out.extend(&interleaved[skip..]);
    }

    fn append_resampled(&mut self, channels: &[Vec<f32>]) {
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let mut interleaved: Vec<f32> = Vec::with_capacity(frames * self.target_channels);
        for i in 0..frames {
            for ch in channels.iter() {
                interleaved.push(ch[i]);
            }
        }
        self.append_target(&interleaved);
    }

    /// One fetch/resample step. Returns true when the step consumed input
    /// or produced output (caller loops until its target is met or the
    /// stream is drained); false only when drained.
    fn step(&mut self, mixer: &AudioMixer) -> Result<bool> {
        use rubato::Resampler;
        if self.drained {
            return Ok(false);
        }
        if self.src_eof {
            match &mut self.resampler {
                Some(rs) => {
                    // Bounded flush: the sinc delay is finite, so draining
                    // more than delay + one chunk can only be zero-padding
                    // silence. Cap it hard — an unbounded None-feed loop
                    // here previously hung the renderer.
                    let flush_cap =
                        rs.output_delay() as u64 + AUDIO_STREAM_SOURCE_CHUNK_FRAMES as u64;
                    if self.rs_flushed > flush_cap {
                        self.drained = true;
                        return Ok(true);
                    }
                    let drained_out = rs
                        .process_partial(None::<&[Vec<f32>]>, None)
                        .context("Streaming resample drain failed")?;
                    let frames = drained_out.iter().map(|c| c.len()).min().unwrap_or(0);
                    self.rs_flushed += frames as u64;
                    if frames == 0 {
                        self.drained = true;
                    } else {
                        self.append_resampled(&drained_out);
                    }
                    Ok(true)
                }
                None => {
                    self.drained = true;
                    Ok(true)
                }
            }
        } else {
            let chunk = self
                .reader
                .next_frames(mixer, AUDIO_STREAM_SOURCE_CHUNK_FRAMES)?;
            if chunk.is_empty() {
                self.src_eof = true;
                return Ok(true);
            }
            match &mut self.resampler {
                Some(rs) => {
                    let ch = self.target_channels;
                    let frames = chunk.len() / ch;
                    let mut deinterleaved: Vec<Vec<f32>> =
                        vec![Vec::with_capacity(frames); ch];
                    for frame in chunk.chunks(ch) {
                        for (c, &s) in frame.iter().enumerate() {
                            if c < ch {
                                deinterleaved[c].push(s);
                            }
                        }
                    }
                    let out = rs
                        .process_partial(Some(&deinterleaved), None)
                        .context("Streaming resample failed")?;
                    self.append_resampled(&out);
                }
                None => self.append_target(&chunk),
            }
            Ok(true)
        }
    }

    /// Next interleaved target-rate frames (fewer only at EOF). Tops the
    /// output buffer up to `max_frames` by stepping decode/resample until
    /// enough frames exist or the stream drains (PRA-02 hang fix: the
    /// previous fill-only-when-empty loop spun forever on partial buffers).
    fn next_interleaved(&mut self, mixer: &AudioMixer, max_frames: usize) -> Result<Vec<f32>> {
        let ch = self.target_channels;
        while self.out.len() < max_frames * ch && !self.drained {
            if !self.step(mixer)? {
                break;
            }
        }
        let take = (max_frames * ch).min(self.out.len());
        Ok(self.out.drain(..take).collect())
    }
}

/// Stateful effective-rate stage over interleaved target-rate frames,
/// mirroring `apply_effective_rate` / `apply_playback_rate` sample-for-
/// sample (128-frame block evaluation for variable rates, `f * rate`
/// positioning for static rates) with a bounded lookahead buffer.
struct RateStage {
    dry: DryGen,
    channels: usize,
    needs_rate: bool,
    static_rate: f64,
    static_pr: f64,
    static_tr_pct: f64,
    rate_auto: Option<crate::automation::ParamAutomation>,
    tr_auto: Option<crate::automation::ParamAutomation>,
    sr: f64,
    in_buf: std::collections::VecDeque<f32>,
    in_fed: u64,
    in_eof: bool,
    src_pos: f64,
    out_index: u64,
}

impl RateStage {
    #[allow(clippy::too_many_arguments)]
    fn new(
        mixer: &AudioMixer,
        path: &Path,
        trim_offset_secs: f64,
        stream: Option<usize>,
        static_pr: f64,
        static_tr_pct: f64,
        rate_auto: Option<crate::automation::ParamAutomation>,
        tr_auto: Option<crate::automation::ParamAutomation>,
    ) -> Result<Self> {
        let dry = DryGen::new(mixer, path, trim_offset_secs, stream)?;
        let channels = dry.target_channels;
        let needs_rate = (((static_tr_pct / 100.0) * static_pr.max(0.0)).max(0.0625) - 1.0).abs()
            > 1e-9
            || rate_auto.is_some()
            || tr_auto.is_some();
        let static_rate = ((static_tr_pct / 100.0) * static_pr.max(0.0)).max(0.0625);
        Ok(Self {
            dry,
            channels,
            needs_rate,
            static_rate,
            static_pr,
            static_tr_pct,
            rate_auto,
            tr_auto,
            sr: mixer.target_sample_rate as f64,
            in_buf: std::collections::VecDeque::new(),
            in_fed: 0,
            in_eof: false,
            src_pos: 0.0,
            out_index: 0,
        })
    }

    /// Absolute frame `idx` from the input buffer, filling to `idx + 1`.
    fn ensure_frame(&mut self, mixer: &AudioMixer, idx: u64) -> Result<bool> {
        let ch = self.channels;
        while self.in_fed <= idx && !self.in_eof {
            let chunk = self.dry.next_interleaved(mixer, 8192)?;
            if chunk.is_empty() {
                self.in_eof = true;
                break;
            }
            self.in_fed += (chunk.len() / ch) as u64;
            self.in_buf.extend(chunk);
        }
        Ok(self.in_fed > idx)
    }

    fn frame_at(&self, idx: u64) -> Option<Vec<f32>> {
        let ch = self.channels;
        let buffered_start = self.in_fed - (self.in_buf.len() / ch) as u64;
        if idx < buffered_start {
            return None;
        }
        let off = ((idx - buffered_start) as usize) * ch;
        if off + ch > self.in_buf.len() {
            return None;
        }
        // Direct indexing: the buffer keeps a consumed prefix between
        // threshold drains (see drop_before), so an iterator skip would
        // rescan up to the drain threshold on every frame.
        Some((0..ch).map(|i| self.in_buf[off + i]).collect())
    }

    fn drop_before(&mut self, frame: u64) {
        let ch = self.channels;
        let buffered_start = self.in_fed - (self.in_buf.len() / ch) as u64;
        if frame <= buffered_start {
            return;
        }
        let drop = (((frame - buffered_start) as usize) * ch).min(self.in_buf.len());
        // Draining a VecDeque front is O(buffer len); doing it per frame
        // moved ~64 KiB per output frame. Drain only once a full chunk
        // has been consumed (or at the tail): frame_at derives the front
        // from in_fed - len, so a logically-dropped prefix is invisible
        // to every reader and the values are unchanged.
        if drop >= 16_384 || drop == self.in_buf.len() {
            self.in_buf.drain(..drop);
        }
    }

    /// Next post-rate interleaved frame, exactly as the whole-buffer rate
    /// stages would emit it.
    fn next_frame(&mut self, mixer: &AudioMixer) -> Result<Option<Vec<f32>>> {
        let ch = self.channels;
        if !self.needs_rate {
            if !self.ensure_frame(mixer, self.out_index)? {
                return Ok(None);
            }
            let frame = self.frame_at(self.out_index);
            self.out_index += 1;
            self.drop_before(self.out_index);
            return Ok(frame);
        }
        let variable = self.rate_auto.is_some() || self.tr_auto.is_some();
        if variable {
            // Rate is sampled once per 128 output-frame block (reference).
            let block_start = (self.out_index / 128) * 128;
            let t_ms = block_start as f64 / self.sr * 1000.0;
            let pr = self
                .rate_auto
                .as_ref()
                .map(|a| a.value_at(t_ms))
                .unwrap_or(self.static_pr)
                .max(0.01);
            let tr_pct = self
                .tr_auto
                .as_ref()
                .map(|a| a.value_at(t_ms))
                .unwrap_or(self.static_tr_pct);
            let rate = ((tr_pct / 100.0) * pr).max(0.0625);
            let i0 = self.src_pos.floor() as u64;
            if !self.ensure_frame(mixer, i0 + 1)? {
                return Ok(None);
            }
            if self.in_eof && (self.src_pos as u64) >= self.in_fed.saturating_sub(1) {
                return Ok(None);
            }
            let a = self
                .frame_at(i0)
                .ok_or_else(|| anyhow::anyhow!("rate stage lookahead missing"))?;
            let b = self
                .frame_at(i0 + 1)
                .unwrap_or_else(|| a.clone());
            let u = (self.src_pos - i0 as f64) as f32;
            let out: Vec<f32> = a
                .iter()
                .zip(b.iter())
                .map(|(&x, &y)| x + (y - x) * u)
                .collect();
            self.src_pos += rate;
            self.out_index += 1;
            self.drop_before(i0);
            let _ = ch;
            Ok(Some(out))
        } else {
            // Static rate: position is f * rate (multiplication, not
            // accumulation — identical to apply_playback_rate).
            let src = self.out_index as f64 * self.static_rate;
            let i0 = src.floor() as u64;
            if !self.ensure_frame(mixer, i0 + 1)? && !self.in_eof {
                return Ok(None);
            }
            if !self.in_eof && !self.ensure_frame(mixer, i0 + 1)? {
                return Ok(None);
            }
            if self.in_eof {
                let total = self.in_fed;
                if total == 0 {
                    return Ok(None);
                }
                let out_total = ((total as f64) / self.static_rate).floor() as u64;
                if self.out_index >= out_total {
                    return Ok(None);
                }
                let a = self
                    .frame_at(i0)
                    .or_else(|| self.frame_at(total - 1))
                    .ok_or_else(|| anyhow::anyhow!("rate stage frame missing at EOF"))?;
                let b = self.frame_at(i0 + 1).unwrap_or_else(|| a.clone());
                let u = (src - i0 as f64) as f32;
                self.out_index += 1;
                let out: Vec<f32> = a
                    .iter()
                    .zip(b.iter())
                    .map(|(&x, &y)| x + (y - x) * u)
                    .collect();
                return Ok(Some(out));
            }
            let a = self
                .frame_at(i0)
                .ok_or_else(|| anyhow::anyhow!("rate stage lookahead missing"))?;
            let b = self
                .frame_at(i0 + 1)
                .ok_or_else(|| anyhow::anyhow!("rate stage lookahead missing"))?;
            let u = (src - i0 as f64) as f32;
            let out: Vec<f32> = a
                .iter()
                .zip(b.iter())
                .map(|(&x, &y)| x + (y - x) * u)
                .collect();
            self.out_index += 1;
            self.drop_before(i0);
            Ok(Some(out))
        }
    }
}

/// One clip's dry stereo pair stream (rate stage → sequential pairing,
/// replicating `to_stereo`: mono replicated, otherwise consecutive
/// interleaved samples paired in order).
struct DryVoice {
    rate: RateStage,
    channels: usize,
    pending: Option<f32>,
    pairs: std::collections::VecDeque<(f32, f32)>,
}

impl DryVoice {
    #[allow(clippy::too_many_arguments)]
    fn new(
        mixer: &AudioMixer,
        path: &Path,
        trim_offset_secs: f64,
        stream: Option<usize>,
        static_pr: f64,
        static_tr_pct: f64,
        rate_auto: Option<crate::automation::ParamAutomation>,
        tr_auto: Option<crate::automation::ParamAutomation>,
    ) -> Result<Self> {
        let rate = RateStage::new(
            mixer,
            path,
            trim_offset_secs,
            stream,
            static_pr,
            static_tr_pct,
            rate_auto,
            tr_auto,
        )?;
        let channels = rate.channels;
        Ok(Self {
            rate,
            channels,
            pending: None,
            pairs: std::collections::VecDeque::new(),
        })
    }

    fn next_pair(&mut self, mixer: &AudioMixer) -> Result<Option<(f32, f32)>> {
        if let Some(p) = self.pairs.pop_front() {
            return Ok(Some(p));
        }
        loop {
            let Some(frame) = self.rate.next_frame(mixer)? else {
                return Ok(match self.pending.take() {
                    Some(v) if self.channels == 1 => Some((v, v)),
                    _ => None,
                });
            };
            if self.channels == 1 {
                return Ok(frame.first().map(|&s| (s, s)));
            }
            for s in frame {
                match self.pending.take() {
                    None => self.pending = Some(s),
                    Some(l) => self.pairs.push_back((l, s)),
                }
            }
            if let Some(p) = self.pairs.pop_front() {
                return Ok(Some(p));
            }
        }
    }
}

/// One range-effect attachment with its persistent rack (built lazily at
/// the range start, exactly as the reference builds one rack per range).
struct RangeVoice {
    effect: ner_protocol::snapshot::Effect,
    start_frame: u64,
    end_frame: u64,
    ramp: usize,
    rack: Option<rack::Rack>,
}

/// One audible clip as a sequential pull voice: dry generation (decode →
/// resample → trim → rate → stereo) → rack → range effects → volume →
/// fades, with all state carried across windows. Stage order and math
/// mirror `render_audio`'s per-clip leg exactly.
struct ClipVoice {
    dry: DryVoice,
    produced: u64,
    mix_len: u64,
    effective_duration: f64,
    start_secs: f64,
    start_sample: usize,
    track_id: String,
    tail_seconds: f64,
    rack: Option<rack::Rack>,
    ranges: Vec<RangeVoice>,
    volume_auto: Option<crate::automation::ParamAutomation>,
    static_volume: f64,
    /// F-08: static clip pan from details.pan (preview applies it via
    /// `apply_pan` after volume; export must match — see set_clip_pan).
    pan: f64,
    fade_in_ms: f64,
    fade_out_ms: f64,
    clip_id: String,
}

/// Audio-track visibility is the header's audio-output enable switch.
/// Video visibility affects the picture and leaves embedded audio unchanged.
fn audio_track_state(snapshot: &ExportSnapshot, track_id: &str) -> (bool, bool) {
    snapshot.tracks.iter().find(|track| track.id == track_id)
        .map(|track| (track.muted || (track.track_type == "audio" && track.hidden), track.solo))
        .unwrap_or((false, false))
}

/// Match the export mixer's track and clip eligibility before allocating
/// playback preparation slots. Video visibility does not mute its audio.
/// A clip whose static volume is zero with no volume automation and no
/// enabled audio effect produces guaranteed silence and is skipped so muted
/// companion-extracted video clips never consume decode or prep budget.
pub fn clip_may_contribute_audio(snapshot: &ExportSnapshot, clip: &ExportClip) -> bool {
    if clip.clip_type != "audio" && clip.clip_type != "video" {
        return false;
    }
    let (muted, solo) = audio_track_state(snapshot, &clip.track_id);
    if muted || (!solo && snapshot.tracks.iter().any(|t| t.solo)) {
        return false;
    }
    if let Some(vol) = clip.details.get("volume").and_then(|v| v.as_f64()) {
        if vol.is_finite() && vol <= 0.0 {
            let has_volume_auto = snapshot
                .keyframes_by_clip
                .get(&clip.id)
                .and_then(|tracks| tracks.get("volume"))
                .is_some_and(|track| !track.keyframes.is_empty());
            let has_enabled_effect = clip.applied_effects.iter().any(|e| e.enabled);
            if !has_volume_auto && !has_enabled_effect {
                return false;
            }
        }
    }
    true
}

/// Zero-based ordinal among audio streams, as stored by source patching.
/// Older clips have no selection and retain the decoder's default behavior.
fn clip_audio_stream_ordinal(clip: &ExportClip) -> Option<usize> {
    clip.details.get("audioStreamOrdinal")
        .and_then(|v| v.as_u64())
        .and_then(|v| usize::try_from(v).ok())
}

impl ClipVoice {
    fn new(
        mixer: &AudioMixer,
        snapshot: &ExportSnapshot,
        clip: &ner_protocol::snapshot::ExportClip,
        assets_dir: &Path,
        failures: &mut Vec<AudioClipFailure>,
        warnings: &mut Vec<AudioClipFailure>,
        range_end_virtual: Option<u64>,
        skipped_floor: &mut u64,
    ) -> Result<Option<Self>> {
        let is_video = clip.clip_type == "video";
        if clip.clip_type != "audio" && !is_video {
            return Ok(None);
        }
        let any_solo = snapshot.tracks.iter().any(|t| t.solo);
        let track_state = audio_track_state(snapshot, &clip.track_id);
        if track_state.0 {
            return Ok(None);
        }
        if any_solo && !track_state.1 {
            return Ok(None);
        }
        let Some(src_str) = clip.details.get("src").and_then(|v| v.as_str()) else {
            if !is_video {
                warnings.push(AudioClipFailure {
                    clip_id: clip.id.clone(),
                    src: "<missing>".to_string(),
                    reason: "clip has no media source (missing src)".to_string(),
                });
            }
            return Ok(None);
        };
        let native = clip
            .details
            .get("nativePath")
            .or_else(|| clip.details.get("native_path"))
            .and_then(|v| v.as_str());
        let Some(asset_path) = ner_decoder::resolve_media_path(src_str, native, assets_dir)
        else {
            if is_video {
                debug!("Video has no resolvable audio source: {src_str}");
            } else {
                warn!("Audio asset not found: {src_str}");
            }
            record_audio_clip_issue(
                failures,
                warnings,
                is_video,
                &clip.id,
                src_str,
                "asset not found".to_string(),
            );
            return Ok(None);
        };

        let trim_offset_secs = clip.trim.from.max(0.0) / 1000.0;
        let static_pr: f64 = clip
            .details
            .get("playbackRate")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0);
        let static_tr_pct: f64 = clip
            .details
            .get("timeRemap")
            .and_then(|v| v.as_f64())
            .unwrap_or(100.0);
        let static_effective = ((static_tr_pct / 100.0) * static_pr.max(0.0)).max(0.0625);

        // Pre-pass: count post-rate frames and accumulate measurements.
        // A decode failure here skips the clip, exactly as the reference
        // skips unreadable clips (never a partial voice).
        let mut dry = match DryVoice::new(
            mixer,
            &asset_path,
            trim_offset_secs,
            clip_audio_stream_ordinal(clip),
            static_pr,
            static_tr_pct,
            rack::automation_helpers::playback_rate_automation(snapshot, clip),
            rack::automation_helpers::time_remap_automation(snapshot, clip),
        ) {
            Ok(d) => d,
            Err(e) => {
                if is_video && confirmed_video_without_audio(&asset_path) { return Ok(None); }
                if is_video {
                    debug!("Video has no decodable audio {src_str}: {e:#}");
                } else {
                    warn!("Failed to decode audio {src_str}: {e}");
                }
                record_audio_clip_issue(
                    failures,
                    warnings,
                    is_video,
                    &clip.id,
                    src_str,
                    format!("decode failed: {e}"),
                );
                return Ok(None);
            }
        };
        let sr = mixer.target_sample_rate as f64;
        // Post-range clip: starts at/after the export range end, so no
        // sample (and no causal rack tail) can land inside the range.
        // Skip the measurement decode entirely; the header-open and
        // asset-resolution failures above still record exactly as
        // before. The caller floors the total length by the skipped
        // start so range slicing keeps its exact end.
        if let Some(range_end) = range_end_virtual {
            let ch = mixer.target_channels.max(1) as u64;
            let stride: u64 = if ch == 1 { 1 } else { 2 };
            let start_sample = ((clip.display.from / 1000.0) * sr) as u64;
            if start_sample.saturating_mul(stride) >= range_end {
                if start_sample > *skipped_floor {
                    *skipped_floor = start_sample;
                }
                return Ok(None);
            }
        }
        let mut post_rate_len: u64 = 0;
        let mut peak_l = 0.0f32;
        let mut peak_r = 0.0f32;
        let mut lufs = rack::StreamingLufs::new(sr);
        loop {
            match dry.next_pair(mixer) {
                Ok(Some((l, r))) => {
                    peak_l = peak_l.max(l.abs());
                    peak_r = peak_r.max(r.abs());
                    lufs.push(l, r);
                    post_rate_len += 1;
                }
                Ok(None) => break,
                Err(e) => {
                    if is_video {
                        debug!("Video has no decodable audio {src_str}: {e:#}");
                    } else {
                        warn!("Failed to decode audio {src_str}: {e}");
                    }
                    return Ok(None);
                }
            }
        }

        let source_duration_secs =
            (clip.trim.to - clip.trim.from) / 1000.0 / static_effective;
        let trimmed_duration_secs = post_rate_len as f64 / sr;
        let effective_duration = source_duration_secs.min(trimmed_duration_secs);
        let max_mix = (effective_duration * sr).floor() as u64;
        let mix_len = post_rate_len.min(max_mix);

        // Effect list + measurement injection (stats from the pre-pass,
        // identical quantities to the whole-buffer measurement).
        let mut owned: Vec<ner_protocol::snapshot::Effect> = clip
            .applied_effects
            .iter()
            .filter(|e| e.enabled)
            .filter(|e| !is_video || rack::is_supported_kind(&e.kind))
            .cloned()
            .collect();
        let peak = peak_l.max(peak_r);
        let peak_db = 20.0 * (peak.max(1e-6) as f64).log10();
        let peak_l_db = 20.0 * (peak_l.max(1e-6) as f64).log10();
        let peak_r_db = 20.0 * (peak_r.max(1e-6) as f64).log10();
        let measured_lufs = lufs.finish();
        for e in owned.iter_mut() {
            if e.kind == "normalize" && !e.params.contains_key("__measuredPeakDb") {
                e.params
                    .insert("__measuredPeakDb".into(), serde_json::json!(peak_db));
            }
            if e.kind == "normalize" && !e.params.contains_key("__measuredPeakL") {
                e.params
                    .insert("__measuredPeakL".into(), serde_json::json!(peak_l_db));
            }
            if e.kind == "normalize" && !e.params.contains_key("__measuredPeakR") {
                e.params
                    .insert("__measuredPeakR".into(), serde_json::json!(peak_r_db));
            }
            if e.kind == "loudness-normalize" && !e.params.contains_key("__measuredLufs") {
                if measured_lufs.is_finite() {
                    e.params
                        .insert("__measuredLufs".into(), serde_json::json!(measured_lufs));
                }
            }
        }
        let (mut rack, tail_seconds) = if owned.is_empty() {
            (None, 0.0)
        } else {
            let built = rack::build_rack(
                &owned,
                &clip.id,
                &|e: &ner_protocol::snapshot::Effect| {
                    rack::EffectAutomation::collect(
                        Some(&snapshot.keyframes_by_clip),
                        &clip.id,
                        &e.id,
                        &e.params,
                    )
                },
            )
            .map_err(|e| anyhow::anyhow!(e))?;
            let tail = built.tail_seconds(sr);
            (Some(built), tail)
        };

        // Range-effect voices (persistent racks, built lazily at range start).
        let mut ranges = Vec::new();
        for re in crate::range_effects::parse_range_effects(clip)
            .into_iter()
            .filter(|r| r.enabled)
        {
            if is_video && !rack::is_supported_kind(&re.kind) {
                continue;
            }
            let start_frame = (((re.start_ms / 1000.0) * sr).floor() as u64).min(post_rate_len);
            let end_frame = (((re.end_ms / 1000.0) * sr).round() as u64).min(post_rate_len);
            if end_frame <= start_frame {
                continue;
            }
            let ramp = (((end_frame - start_frame) / 4) as usize).min(256);
            ranges.push(RangeVoice {
                effect: ner_protocol::snapshot::Effect {
                    id: re.id,
                    kind: re.kind,
                    params: re.params,
                    enabled: true,
                },
                start_frame,
                end_frame,
                ramp,
                rack: None,
            });
        }

        let volume_auto = rack::automation_helpers::volume_automation(snapshot, clip);
        let static_volume: f64 = clip
            .details
            .get("volume")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0);
        let pan: f64 = clip
            .details
            .get("pan")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let fade_in_ms = clip
            .details
            .get("fadeInMs")
            .or_else(|| clip.details.get("fade_in_ms"))
            .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
            .unwrap_or(0.0)
            .max(0.0);
        let fade_out_ms = clip
            .details
            .get("fadeOutMs")
            .or_else(|| clip.details.get("fade_out_ms"))
            .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
            .unwrap_or(0.0)
            .max(0.0);

        // Main-pass dry generator (fresh decode; deterministic).
        let dry = DryVoice::new(
            mixer,
            &asset_path,
            trim_offset_secs,
            clip_audio_stream_ordinal(clip),
            static_pr,
            static_tr_pct,
            rack::automation_helpers::playback_rate_automation(snapshot, clip),
            rack::automation_helpers::time_remap_automation(snapshot, clip),
        )?;
        let start_secs = clip.display.from / 1000.0;
        let start_sample = (start_secs * sr) as usize;
        Ok(Some(Self {
            dry,
            produced: 0,
            mix_len,
            effective_duration,
            start_secs,
            start_sample,
            track_id: clip.track_id.clone(),
            tail_seconds,
            rack,
            ranges,
            volume_auto,
            static_volume,
            pan,
            fade_in_ms,
            fade_out_ms,
            clip_id: clip.id.clone(),
        }))
    }

    /// Generate up to `max_frames` post-stage stereo frames (bounded by
    /// `mix_len`), applying rack → range → volume → fades in reference
    /// order with absolute clip-local origins.
    fn gen_chunk(
        &mut self,
        mixer: &AudioMixer,
        snapshot: &ExportSnapshot,
        max_frames: usize,
    ) -> Result<(Vec<f32>, Vec<f32>)> {
        let sr = mixer.target_sample_rate as f64;
        let want = (max_frames as u64).min(self.mix_len.saturating_sub(self.produced));
        if want == 0 {
            return Ok((Vec::new(), Vec::new()));
        }
        let mut l: Vec<f32> = Vec::with_capacity(want as usize);
        let mut r: Vec<f32> = Vec::with_capacity(want as usize);
        while (l.len() as u64) < want {
            match self.dry.next_pair(mixer)? {
                Some((a, b)) => {
                    l.push(a);
                    r.push(b);
                }
                None => break,
            }
        }
        if l.is_empty() {
            return Ok((l, r));
        }
        let origin = self.produced;
        if let Some(built_rack) = &mut self.rack {
            let mut buf = rack::StereoBuf { l, r };
            built_rack
                .process_block(&mut buf, sr, origin)
                .map_err(|e| anyhow::anyhow!(e))?;
            l = buf.l;
            r = buf.r;
        }
        // Range effects (persistent per-range racks, equal-power edges).
        for rv in &mut self.ranges {
            let chunk_lo = origin;
            let chunk_hi = origin + l.len() as u64;
            let ov_lo = chunk_lo.max(rv.start_frame);
            let ov_hi = chunk_hi.min(rv.end_frame);
            if ov_lo >= ov_hi {
                continue;
            }
            if rv.rack.is_none() {
                let clip_id = self.clip_id.clone();
                let effect = rv.effect.clone();
                let built = rack::build_rack(
                    std::slice::from_ref(&effect),
                    &clip_id,
                    &|e: &ner_protocol::snapshot::Effect| {
                        rack::EffectAutomation::collect(
                            Some(&snapshot.keyframes_by_clip),
                            &clip_id,
                            &e.id,
                            &e.params,
                        )
                    },
                )
                .map_err(|e| anyhow::anyhow!(e))?;
                rv.rack = Some(built);
            }
            let sub_lo = (ov_lo - chunk_lo) as usize;
            let sub_hi = (ov_hi - chunk_lo) as usize;
            let mut sub = rack::StereoBuf {
                l: l[sub_lo..sub_hi].to_vec(),
                r: r[sub_lo..sub_hi].to_vec(),
            };
            rv.rack
                .as_mut()
                .expect("rack just built")
                .process_block(&mut sub, sr, ov_lo)
                .map_err(|e| anyhow::anyhow!(e))?;
            let total = rv.end_frame - rv.start_frame;
            for (i, idx) in (ov_lo..ov_hi).enumerate() {
                let rel = idx - rv.start_frame;
                let from_end = total - 1 - rel;
                let mut scale = 1.0f32;
                let mut cosf = 1.0f32;
                if rv.ramp > 0 && rel < rv.ramp as u64 {
                    let t = (rel + 1) as f32 / (rv.ramp + 1) as f32;
                    scale *= (t * std::f32::consts::FRAC_PI_2).sin();
                    cosf = (t * std::f32::consts::FRAC_PI_2).cos();
                }
                if rv.ramp > 0 && from_end < rv.ramp as u64 {
                    let t = (from_end + 1) as f32 / (rv.ramp + 1) as f32;
                    scale *= (t * std::f32::consts::FRAC_PI_2).sin();
                    cosf = (t * std::f32::consts::FRAC_PI_2).cos();
                }
                let wet_l = sub.l[i] * scale;
                let wet_r = sub.r[i] * scale;
                if (rv.ramp > 0 && rel < rv.ramp as u64) || (rv.ramp > 0 && from_end < rv.ramp as u64) {
                    l[sub_lo + i] = l[sub_lo + i] * cosf + wet_l;
                    r[sub_lo + i] = r[sub_lo + i] * cosf + wet_r;
                } else {
                    l[sub_lo + i] = wet_l;
                    r[sub_lo + i] = wet_r;
                }
            }
        }
        rack::automation_helpers::apply_volume_block(
            &mut l,
            &mut r,
            origin,
            self.static_volume,
            self.volume_auto.as_ref(),
            sr,
        );
        // F-08: static clip pan, same placement as preview (after volume,
        // before fades). No-op at center.
        rack::automation_helpers::apply_pan(&mut l, &mut r, self.pan);
        if self.fade_in_ms > 0.0 || self.fade_out_ms > 0.0 {
            rack::automation_helpers::apply_fades_block(
                &mut l,
                &mut r,
                origin,
                self.mix_len,
                self.fade_in_ms,
                self.fade_out_ms,
                sr,
            );
        }
        self.produced += l.len() as u64;
        Ok((l, r))
    }

    /// Fill the portion of `[win_start, win_end)` (absolute timeline
    /// frames) this voice overlaps in the track window buffers, generating
    /// and discarding any skipped head so stateful stages stay aligned.
    fn fill_window(
        &mut self,
        mixer: &AudioMixer,
        snapshot: &ExportSnapshot,
        tl: &mut [f32],
        tr: &mut [f32],
        win_start: u64,
        win_end: u64,
        cancel: &dyn Fn() -> bool,
    ) -> Result<()> {
        let start = self.start_sample as u64;
        let need_lo = start.max(win_start);
        let need_hi = (start + self.mix_len).min(win_end);
        if need_lo >= need_hi {
            return Ok(());
        }
        let local_lo = need_lo - start;
        while self.produced < local_lo {
            if cancel() {
                anyhow::bail!("export cancelled while streaming audio");
            }
            let n = ((local_lo - self.produced) as usize).min(8192);
            let (l, _) = self.gen_chunk(mixer, snapshot, n)?;
            if l.is_empty() {
                return Ok(());
            }
        }
        while self.produced < need_hi - start {
            if cancel() {
                anyhow::bail!("export cancelled while streaming audio");
            }
            let n = ((need_hi - start - self.produced) as usize).min(8192);
            let before = self.produced;
            let (l, r) = self.gen_chunk(mixer, snapshot, n)?;
            if l.is_empty() {
                break;
            }
            let base = (start + before - win_start) as usize;
            for (i, (&lv, &rv)) in l.iter().zip(r.iter()).enumerate() {
                tl[base + i] += lv;
                tr[base + i] += rv;
            }
        }
        Ok(())
    }
}

/// Audio mixer that decodes, resamples, and mixes audio tracks.
pub struct AudioMixer {
    target_sample_rate: u32,
    target_channels: u16,
}

impl AudioMixer {
    /// Probe the same default audio stream selected by the range decoder.
    /// Fall back to the FFmpeg geometry probe for unsupported containers.
    pub fn probe_decode_geometry(path: &Path) -> Result<(u32, u16)> {
        let probe = || -> Result<(u32, u16)> {
            let file = File::open(path)?;
            let stream = MediaSourceStream::new(Box::new(file), Default::default());
            let mut hint = Hint::new();
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                hint.with_extension(ext);
            }
            let probed = symphonia::default::get_probe().format(
                &hint, stream, &FormatOptions::default(), &MetadataOptions::default(),
            )?;
            let reader = probed.format;
            let track = select_audio_track(reader.tracks(), reader.default_track().map(|t| t.id))
                .context("no audio track")?;
            let rate = track.codec_params.sample_rate.context("unknown audio rate")?;
            let channels = track.codec_params.channels.context("unknown audio channels")?.count();
            let channels = u16::try_from(channels).context("too many audio channels")?;
            anyhow::ensure!(rate > 0 && channels > 0, "invalid audio geometry");
            Ok((rate, channels))
        };
        probe().or_else(|_| SourceReader::probe_ffmpeg_params(path, 0))
    }

    pub fn new(target_sample_rate: u32, target_channels: u16) -> Self {
        Self {
            target_sample_rate,
            target_channels,
        }
    }

    /// Render all audio from the snapshot into a single mixed output.
    pub fn render_audio(&self, snapshot: &ExportSnapshot, assets_dir: &Path) -> Result<MixedAudio> {
        // The mix is a WHOLE-TIMELINE render: the cost scales with project
        // length, so it is the number that decides whether "press play" can
        // be instantaneous. It is measured here, at the one place that knows
        // the whole cost.
        let mix_started = std::time::Instant::now();
        let mut all_l: Vec<f32> = Vec::new();
        let mut all_r: Vec<f32> = Vec::new();
        let mut max_duration_secs: f64 = 0.0;
        let mut tail_seconds: f64 = 0.0;
        let any_solo = snapshot.tracks.iter().any(|t| t.solo);
        // Per-track accumulation buffers (the track-chain scope boundary).
        let mut per_track: std::collections::HashMap<String, (Vec<f32>, Vec<f32>)> =
            std::collections::HashMap::new();
        // AU-3: audible clips that cannot be rendered are collected by
        // name (audio-only = fatal failures, video-embedded = warnings)
        // instead of vanishing into silent gaps.
        let mut failures: Vec<AudioClipFailure> = Vec::new();
        let mut warnings: Vec<AudioClipFailure> = Vec::new();

        for clip in &snapshot.clips {
            // Video clips contribute their EMBEDDED audio: that is the only
            // sound a screen recording has, and the preview plays it too.
            // When the user extracts audio from a video, the video's volume
            // becomes 0 and the extracted companion audio clip carries the
            // sound — so the video's own contribution is silence here, not a
            // duplicate. Pictures and procedural clips have no audio.
            let is_video = clip.clip_type == "video";
            if clip.clip_type != "audio" && !is_video {
                continue;
            }

            // Muted tracks never mix; soloed isolation never mixes silent
            // tracks. Mute always wins over solo.
            let track_state = audio_track_state(snapshot, &clip.track_id);
            if track_state.0 {
                continue;
            }
            if any_solo && !track_state.1 {
                continue;
            }

            if clip.details.get("src").and_then(|v| v.as_str()).is_none() && !is_video {
                warnings.push(AudioClipFailure {
                    clip_id: clip.id.clone(),
                    src: "<missing>".to_string(),
                    reason: "clip has no media source (missing src)".to_string(),
                });
            }
            if let Some(src) = clip.details.get("src") {
                if let Some(src_str) = src.as_str() {
                    // One shared interpretation with the video providers
                    // (`ner_decoder::resolve_media_path`): `nativePath` first,
                    // then asset-protocol URLs, content hashes, file URLs and
                    // paths. Joining an asset URL against the assets dir (the
                    // old behavior) produced garbage that mixed as silence.
                    let native = clip
                        .details
                        .get("nativePath")
                        .or_else(|| clip.details.get("native_path"))
                        .and_then(|v| v.as_str());
                    let Some(asset_path) =
                        ner_decoder::resolve_media_path(src_str, native, assets_dir)
                    else {
                        if is_video {
                            debug!("Video has no resolvable audio source: {src_str}");
                        } else {
                            warn!("Audio asset not found: {src_str}");
                        }
                        record_audio_clip_issue(
                            &mut failures,
                            &mut warnings,
                            is_video,
                            &clip.id,
                            src_str,
                            "asset not found".to_string(),
                        );
                        continue;
                    };

                    let decoded = match clip_audio_stream_ordinal(clip) {
                        Some(stream) => self.decode_audio_range_on_stream_with_policy(
                            &asset_path, 0.0, None, AudioDecoderPolicy::Auto, stream,
                        ).map(|(audio, _, _)| audio),
                        None => self.decode_audio_file(&asset_path),
                    };
                    match decoded {
                        Ok(decoded) => {
                            debug!(
                                "Decoded audio: {} ({} Hz, {} ch, {:.2}s)",
                                src_str,
                                decoded.sample_rate,
                                decoded.channels,
                                decoded.duration_secs
                            );

                            let samples = decoded.samples.clone();
                            let channels = decoded.channels.max(1);

                            // 1. Resample to target rate first (rack math is sr-agnostic but timing is not).
                            let samples = if decoded.sample_rate != self.target_sample_rate {
                                self.resample(&samples, decoded.sample_rate, channels)?
                            } else {
                                samples
                            };

                            // 2. Trim offset BEFORE rate manipulation (source-time domain).
                            let trim_offset_secs = (clip.trim.from.max(0.0)) / 1000.0;
                            let trim_samples = (trim_offset_secs * self.target_sample_rate as f64)
                                as usize
                                * channels as usize;
                            let trimmed: Vec<f32> = if trim_samples < samples.len() {
                                samples[trim_samples..].to_vec()
                            } else {
                                Vec::new()
                            };

                            // 3. Effective rate: (timeRemap/100) * playbackRate — static or keyframed.
                            // Mirrors preview effectivePlaybackRate (video.tsx:742, audio.tsx:31).
                            let static_pr: f64 = clip
                                .details
                                .get("playbackRate")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(1.0);
                            let static_tr_pct: f64 = clip
                                .details
                                .get("timeRemap")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(100.0);
                            let static_effective =
                                ((static_tr_pct / 100.0) * static_pr.max(0.0)).max(0.0625);
                            let rate_auto =
                                rack::automation_helpers::playback_rate_automation(snapshot, clip);
                            let tr_auto =
                                rack::automation_helpers::time_remap_automation(snapshot, clip);
                            let needs_resample = (static_effective - 1.0).abs() > 1e-9
                                || rate_auto.is_some()
                                || tr_auto.is_some();
                            let rated = if needs_resample {
                                rack::automation_helpers::apply_effective_rate(
                                    &trimmed,
                                    channels,
                                    static_pr,
                                    static_tr_pct,
                                    rate_auto.as_ref(),
                                    tr_auto.as_ref(),
                                    self.target_sample_rate as f64,
                                )
                            } else {
                                trimmed
                            };

                            // 4. Deinterleave to planar stereo (mono → replicated).
                            let mut stereo = to_stereo(&rated, channels)?;

                            // 5. Effect rack (contract §5–§14): enabled effects in
                            //    clip order, automation from keyframesByClip.
                            // Video clips also carry VISUAL effects (blur,
                            // crop, colour, …). Only the audio rack's kinds
                            // apply to their sound; forwarding a visual kind
                            // would hard-fail the whole mix.
                            let mut owned: Vec<ner_protocol::snapshot::Effect> = clip
                                .applied_effects
                                .iter()
                                .filter(|e| e.enabled)
                                .filter(|e| !is_video || rack::is_supported_kind(&e.kind))
                                .cloned()
                                .collect();
                            if !owned.is_empty() {
                                // Measurement-driven effects: inject measured
                                // values as `__` params (TS host contract).
                                inject_measurements(&mut owned, &stereo, self.target_sample_rate);
                                tracing::debug!(
                                    target: "native_preview",
                                    "[NATIVE-PREVIEW][AUDIO] clip={} rack processing kinds={:?}",
                                    clip.id,
                                    owned.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
                                );
                                let mut rack = rack::build_rack(
                                    &owned,
                                    &clip.id,
                                    &|e: &ner_protocol::snapshot::Effect| {
                                        rack::EffectAutomation::collect(
                                            Some(&snapshot.keyframes_by_clip),
                                            &clip.id,
                                            &e.id,
                                            &e.params,
                                        )
                                    },
                                )
                                .map_err(|e| anyhow::anyhow!(e))?;
                                let mut buf = rack::StereoBuf {
                                    l: stereo.0,
                                    r: stereo.1,
                                };
                                rack.process(&mut buf, self.target_sample_rate as f64)
                                    .map_err(|e| anyhow::anyhow!(e))?;
                                stereo = (buf.l, buf.r);

                                // Tail padding is the MAX across clips (contract §16).
                                let tail = rack.tail_seconds(self.target_sample_rate as f64);
                                if tail > tail_seconds {
                                    tail_seconds = tail;
                                }
                            }

                            // 5b. Time-windowed ("range") effects: same
                            // placement as clip-level effects, applied only
                            // to their window(s) of this clip instance.
                            crate::range_effects::apply_range_effects(
                                &mut stereo.0,
                                &mut stereo.1,
                                clip,
                                snapshot,
                                self.target_sample_rate as f64,
                                is_video,
                            )
                            .map_err(|e| anyhow::anyhow!(e))?;

                            // 6. Clip volume (static or keyframed, percent → linear).
                            let volume_auto =
                                rack::automation_helpers::volume_automation(snapshot, clip);
                            let volume: f64 = clip
                                .details
                                .get("volume")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(1.0);
                            let (mut l, mut r) = rack::automation_helpers::apply_volume(
                                stereo.0,
                                stereo.1,
                                volume,
                                volume_auto.as_ref(),
                                self.target_sample_rate as f64,
                            );

                            // F-08: static clip pan from details.pan — preview
                            // applies it after volume (audio_session render_clip);
                            // export previously ignored it entirely.
                            if let Some(pan) = clip.details.get("pan").and_then(|v| v.as_f64()) {
                                rack::automation_helpers::apply_pan(&mut l, &mut r, pan);
                            }

                            // 7. Bound contribution to the timeline window.
                            let source_duration_secs =
                                (clip.trim.to - clip.trim.from) / 1000.0 / static_effective;
                            let trimmed_duration_secs =
                                (l.len() as f64) / self.target_sample_rate as f64;
                            let effective_duration =
                                source_duration_secs.min(trimmed_duration_secs);
                            let max_mix = (effective_duration * self.target_sample_rate as f64)
                                .floor() as usize;

                            let mix_len = l.len().min(max_mix);

                            // G-C: Audio fades (fadeInMs / fadeOutMs): linear ramp gain across the clip's effective window.
                            let fade_in_ms = clip
                                .details
                                .get("fadeInMs")
                                .or_else(|| clip.details.get("fade_in_ms"))
                                .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
                                .unwrap_or(0.0)
                                .max(0.0);
                            let fade_out_ms = clip
                                .details
                                .get("fadeOutMs")
                                .or_else(|| clip.details.get("fade_out_ms"))
                                .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
                                .unwrap_or(0.0)
                                .max(0.0);

                            if (fade_in_ms > 0.0 || fade_out_ms > 0.0) && mix_len > 0 {
                                rack::automation_helpers::apply_fades(
                                    &mut l[..mix_len],
                                    &mut r[..mix_len],
                                    fade_in_ms,
                                    fade_out_ms,
                                    self.target_sample_rate as f64,
                                );
                            }

                            let clip_start_secs = clip.display.from / 1000.0;
                            let (tl, tr) = per_track.entry(clip.track_id.clone()).or_default();
                            self.mix_stereo(
                                tl,
                                tr,
                                &l[..mix_len],
                                &r[..mix_len],
                                clip_start_secs,
                            );

                            let clip_end = clip_start_secs + effective_duration;
                            if clip_end > max_duration_secs {
                                max_duration_secs = clip_end;
                            }
                        }
                        Err(e) => {
                            if is_video && confirmed_video_without_audio(&asset_path) { continue; }
                            if is_video {
                                // Silent footage is normal (b-roll, muted
                                // captures): the clip adds nothing.
                                debug!("Video has no decodable audio {}: {e:#}", src_str);
                            } else {
                                warn!("Failed to decode audio {}: {}", src_str, e);
                            }
                            record_audio_clip_issue(
                                &mut failures,
                                &mut warnings,
                                is_video,
                                &clip.id,
                                src_str,
                                format!("decode failed: {e}"),
                            );
                        }
                    }
                }
            }
        }

        // ─── Track scope: post-mix insert chain per track ─────────────────
        // Deterministic order: track.order, then id. Each track accumulates
        // independently of clip ordering (clips are iterated in snapshot
        // order); the chain sees the track's full mix including fades.
        let mut track_tail_seconds: f64 = 0.0;
        let mut track_order: Vec<&ner_protocol::snapshot::ExportTrack> =
            snapshot.tracks.iter().collect();
        track_order.sort_by(|a, b| a.order.cmp(&b.order).then(a.id.cmp(&b.id)));
        for track in track_order {
            let Some((tl, tr)) = per_track.remove(&track.id) else {
                continue; // silent track: a chain on silence is identity
            };
            if tl.is_empty() {
                continue;
            }
            let enabled: Vec<ner_protocol::snapshot::Effect> = track
                .effects
                .iter()
                .filter(|e| e.is_enabled())
                .cloned()
                .collect();
            let (mut l, mut r) = (tl, tr);
            if !enabled.is_empty() {
                // Owner key for the track-scope automation lanes. The keyframe
                // bag is keyed by owner; clip and track owners share the bag.
                let owner = format!("track:{}", track.id);
                let mut rack = rack::build_rack(
                    &enabled,
                    &owner,
                    &|e: &ner_protocol::snapshot::Effect| {
                        rack::EffectAutomation::collect(
                            Some(&snapshot.keyframes_by_clip),
                            &owner,
                            &e.id,
                            &e.params,
                        )
                    },
                )
                .map_err(|e| anyhow::anyhow!(e))?;
                let tail = rack.tail_seconds(self.target_sample_rate as f64);
                if tail > track_tail_seconds {
                    track_tail_seconds = tail;
                }
                let mut buf = rack::StereoBuf { l, r };
                rack.process(&mut buf, self.target_sample_rate as f64)
                    .map_err(|e| anyhow::anyhow!(e))?;
                l = buf.l;
                r = buf.r;
            }
            if track.format.as_deref() == Some("mono") {
                for i in 0..l.len() {
                    let m = 0.5 * (l[i] + r[i]);
                    l[i] = m;
                    r[i] = m;
                }
            }
            self.mix_stereo(&mut all_l, &mut all_r, &l, &r, 0.0);
        }

        // Clips on a track_id with no matching ExportTrack entry in the snapshot
        // (e.g. legacy/partial snapshots and fixtures with empty `tracks`) still
        // carry audio. Dropping that buffer renders pure silence — a silent
        // data-loss regression introduced with the track-scope boundary. These
        // clips get no insert chain (there is no track to read one from) and
        // mix straight to the master, in deterministic track-id order.
        if !per_track.is_empty() {
            let mut orphan_ids: Vec<String> = per_track.keys().cloned().collect();
            orphan_ids.sort();
            for track_id in orphan_ids {
                if let Some((l, r)) = per_track.remove(&track_id) {
                    if l.is_empty() {
                        continue;
                    }
                    warn!(
                        "Audio clip(s) reference track '{track_id}' which has no matching \
                         ExportTrack; mixing without a track insert chain"
                    );
                    self.mix_stereo(&mut all_l, &mut all_r, &l, &r, 0.0);
                }
            }
        }
        tail_seconds += track_tail_seconds;

        // Tail padding: the max tail across all clips' racks so reverb/delay
        // ring out past the last clip (contract §16) — computed during mixing.
        let total_samples =
            ((max_duration_secs + tail_seconds) * self.target_sample_rate as f64) as usize;
        // P0-5: mono targets get ONE sample per frame (the L/R mean). The
        // old code always sized/interleaved stereo pairs and then declared
        // `channels: 1`, so mono exports played back garbled at half speed.
        let frames = total_samples.max(all_l.len());
        let channel_samples = frames * self.target_channels as usize;

        let master_volume = snapshot.master_volume.clamp(0.0, 4.0);
        let mut samples: Vec<f32> = vec![0.0f32; channel_samples];
        if self.target_channels == 1 {
            for i in 0..all_l.len() {
                samples[i] = (all_l[i] + all_r[i]) * 0.5 * master_volume;
            }
        } else {
            for i in 0..all_l.len() {
                let base = i * 2;
                if base + 1 < samples.len() {
                    // Contract §16: pure summation, NO per-sample soft clip.
                    samples[base] = all_l[i] * master_volume;
                    samples[base + 1] = all_r[i] * master_volume;
                }
            }
        }
        master_limiter::MasterTruePeakLimiter::new(
            self.target_channels as usize,
            self.target_sample_rate,
            master_limiter::MasterLimiterConfig::default(),
        )
        .process_interleaved_offline(&mut samples);

        info!(
            "Mixed audio: {} samples, {} Hz, {} ch, {:.2}s (tail {:.2}s)",
            samples.len(),
            self.target_sample_rate,
            self.target_channels,
            max_duration_secs,
            tail_seconds
        );

        // The mix cost, into the shared performance registry: mixes and the
        // microseconds each one took. A report can then say "audio mix: 3
        // mixes, 7.9 s total" instead of leaving the play-latency mystery
        // unattributed.
        ner_protocol::perf::perf().audio_mixed(
            mix_started.elapsed().as_micros() as u64,
            samples.len() as u64,
        );

        // Stage 15: Audio mix log (diag)
        if std::env::var("EXPORT_DIAG")
            .map(|v| v == "1")
            .unwrap_or(false)
        {
            let track_count = snapshot
                .clips
                .iter()
                .filter(|c| c.clip_type == "audio")
                .count();
            tracing::info!(
                "[AUDIO] Mixing Complete\n  Audio Tracks: {}\n  Sample Rate: {} Hz\n  Channels: {}\n  Total Samples: {}\n  Duration: {:.2}s",
                track_count, self.target_sample_rate, self.target_channels, samples.len(), max_duration_secs,
            );
        }

        Ok(MixedAudio {
            sample_rate: self.target_sample_rate,
            channels: self.target_channels,
            samples,
            duration_secs: max_duration_secs,
            failures,
            warnings,
        })
    }

    /// PRA-02 streaming render: mathematically the same mix as
    /// [`Self::render_audio`] (same stage order, same per-sample math,
    /// persistent rack state across windows), but PCM is produced and
    /// emitted one bounded window at a time — peak audio memory is
    /// O(window), independent of timeline duration. `on_window` receives
    /// interleaved f32 samples in the reference `MixedAudio.samples`
    /// layout for the requested export frame range (including the
    /// reference's channel-count slicing semantics). Rendering always
    /// processes from timeline 0 so stateful effects are identical;
    /// windows outside the range are processed and discarded.
    pub fn render_audio_streaming(
        &self,
        snapshot: &ExportSnapshot,
        assets_dir: &Path,
        export_range: Option<(u64, u64, u32, u32)>,
        window_frames: usize,
        cancel: &dyn Fn() -> bool,
        on_window: &mut dyn FnMut(&[f32]) -> Result<()>,
    ) -> Result<StreamingAudioStats> {
        let sr = self.target_sample_rate as f64;
        let channels = self.target_channels.max(1) as usize;
        let window_frames = window_frames.max(1);
        // Nominal (unclamped) export-range end in virtual samples — the
        // same formula the range slice below applies, minus the
        // total-length clamp. Voices starting at/after it cannot
        // contribute samples to the range (see ClipVoice::new).
        let rate_hz = self.target_sample_rate.max(1) as u64;
        let range_end_virtual: Option<u64> = export_range.map(|(start_frame, end_frame, fps_num, fps_den)| {
            // EA-02: exact integer sample math — frames * den * rate / num.
            let num = u64::from(fps_num.max(1));
            let den = u64::from(fps_den.max(1));
            let end = end_frame.max(start_frame.max(1));
            ((end as u128 * den as u128 * rate_hz as u128 / num as u128) as u64)
                .saturating_mul(channels as u64)
        });
        let mut skipped_floor: u64 = 0;

        // ── Build voices (pre-pass per clip: frame count + measurements) ──
        struct TrackGroup {
            track_id: String,
            meta: Option<ner_protocol::snapshot::ExportTrack>,
            voices: Vec<ClipVoice>,
            rack: Option<rack::Rack>,
            rack_active_until: u64,
        }
        let mut group_order: Vec<String> = Vec::new();
        let mut groups: std::collections::HashMap<String, TrackGroup> =
            std::collections::HashMap::new();
        let mut clip_tail = 0.0f64;
        let mut max_duration_secs = 0.0f64;
        let mut all_l_len: u64 = 0;
        // AU-3: per-clip render failures/warnings collected during voice
        // construction and reported on the stats (never silent gaps).
        let mut failures: Vec<AudioClipFailure> = Vec::new();
        let mut warnings: Vec<AudioClipFailure> = Vec::new();
        for clip in &snapshot.clips {
            let Some(voice) =
                ClipVoice::new(self, snapshot, clip, assets_dir, &mut failures, &mut warnings, range_end_virtual, &mut skipped_floor)?
            else {
                continue;
            };
            let clip_end = voice.start_secs + voice.effective_duration;
            if clip_end > max_duration_secs {
                max_duration_secs = clip_end;
            }
            if voice.tail_seconds > clip_tail {
                clip_tail = voice.tail_seconds;
            }
            let end_sample = voice.start_sample as u64 + voice.mix_len;
            if end_sample > all_l_len {
                all_l_len = end_sample;
            }
            if !groups.contains_key(&voice.track_id) {
                let meta = snapshot
                    .tracks
                    .iter()
                    .find(|t| t.id == voice.track_id)
                    .cloned();
                group_order.push(voice.track_id.clone());
                groups.insert(
                    voice.track_id.clone(),
                    TrackGroup {
                        track_id: voice.track_id.clone(),
                        meta,
                        voices: Vec::new(),
                        rack: None,
                        rack_active_until: 0,
                    },
                );
            }
            let group = groups.get_mut(&voice.track_id).expect("group just inserted");
            if end_sample > group.rack_active_until {
                group.rack_active_until = end_sample;
            }
            group.voices.push(voice);
        }

        // Track insert chains (built upfront so tails are known), exactly as
        // the whole-timeline reference builds them after accumulation.
        let mut track_tail = 0.0f64;
        for group in groups.values_mut() {
            let Some(meta) = group.meta.clone() else { continue };
            let enabled: Vec<ner_protocol::snapshot::Effect> = meta
                .effects
                .iter()
                .filter(|e| e.is_enabled())
                .cloned()
                .collect();
            if enabled.is_empty() {
                continue;
            }
            let owner = format!("track:{}", group.track_id);
            let built = rack::build_rack(
                &enabled,
                &owner,
                &|e: &ner_protocol::snapshot::Effect| {
                    rack::EffectAutomation::collect(
                        Some(&snapshot.keyframes_by_clip),
                        &owner,
                        &e.id,
                        &e.params,
                    )
                },
            )
            .map_err(|e| anyhow::anyhow!(e))?;
            let tail = built.tail_seconds(sr);
            if tail > track_tail {
                track_tail = tail;
            }
            group.rack = Some(built);
        }

        // Master order: tracks by (order, id), then orphans by track id —
        // the reference summation order, preserved per sample.
        let mut master_order: Vec<String> = Vec::new();
        let mut sorted_tracks: Vec<&ner_protocol::snapshot::ExportTrack> =
            snapshot.tracks.iter().collect();
        sorted_tracks.sort_by(|a, b| a.order.cmp(&b.order).then(a.id.cmp(&b.id)));
        for t in &sorted_tracks {
            if groups.contains_key(&t.id) {
                master_order.push(t.id.clone());
            }
        }
        let mut orphan_ids: Vec<String> = group_order
            .iter()
            .filter(|id| !snapshot.tracks.iter().any(|t| &t.id == *id))
            .cloned()
            .collect();
        orphan_ids.sort();
        master_order.extend(orphan_ids);

        let tail_seconds = clip_tail + track_tail;
        let mut total_frames = ((max_duration_secs + tail_seconds) * sr) as u64;
        // Skipped post-range voices still bounded the old total length;
        // floor by their starts so the range slice end is unchanged.
        if skipped_floor > all_l_len {
            all_l_len = skipped_floor;
        }
        // When an explicit In/Out export_range is requested on a timeline with
        // audio clips, ensure `total_frames` covers at least `end_frame`
        // (silence-padded beyond `all_l_len`) so audio duration matches the
        // exported video window even in silent tails or post-clip ranges.
        if let Some((start_frame, end_frame, fps_num, fps_den)) = export_range {
            if snapshot.clips.iter().any(|c| c.clip_type == "audio") {
                let num = u64::from(fps_num.max(1)) as u128;
                let den = u64::from(fps_den.max(1)) as u128;
                let rate = rate_hz as u128;
                let end = end_frame.max(start_frame + 1);
                let range_end_frames = ((end as u128 * den * rate) / num) as u64;
                if range_end_frames > total_frames {
                    total_frames = range_end_frames;
                }
            }
        }
        // P0-5: virtual samples per frame — mono emits the L/R mean (1 per
        // frame); stereo emits pairs. Range math below is in these units.
        let stride: u64 = if channels == 1 { 1 } else { 2 };
        let total_virtual = total_frames
            .saturating_mul(channels as u64)
            .max(all_l_len.saturating_mul(stride));
        let (range_start, range_end) = match export_range {
            Some((start_frame, end_frame, fps_num, fps_den)) => {
                // EA-02: exact integer sample math (floor semantics match the
                // previous float truncation at integer rates).
                let num = u64::from(fps_num.max(1)) as u128;
                let den = u64::from(fps_den.max(1)) as u128;
                let rate = rate_hz as u128;
                let ch = channels as u128;
                let s = if start_frame > 0 {
                    ((start_frame as u128 * den * rate / num) * ch) as usize
                } else {
                    0
                };
                let end = end_frame.max(start_frame + 1);
                let e = (((end as u128 * den * rate / num) * ch) as usize).min(total_virtual as usize);
                let s = s.min(e);
                (s as u64, e as u64)
            }
            None => (0, total_virtual),
        };
        let master_volume = snapshot.master_volume.clamp(0.0, 4.0) as f32;

        let mut stats = StreamingAudioStats {
            frames_written: 0,
            windows: 0,
            total_virtual_samples: total_virtual,
            duration_secs: max_duration_secs,
            failures,
            warnings,
        };
        if total_frames == 0 || range_start >= range_end {
            return Ok(stats);
        }

        let limiter_ch = if channels == 1 { 1 } else { 2 };
        let mut master_limiter = master_limiter::MasterTruePeakLimiter::new(
            limiter_ch,
            self.target_sample_rate,
            master_limiter::MasterLimiterConfig::default(),
        );
        let mut limiter_warmup = master_limiter.lookahead_frames();
        let mut emitted_frame: u64 = 0;
        let mut chunk: Vec<f32> = Vec::with_capacity(window_frames.saturating_mul(stride as usize));
        let mut out_frame = [0.0f32; 2];

        let mut win_start = 0u64;
        while win_start < total_frames {
            if cancel() {
                anyhow::bail!("export cancelled while streaming audio");
            }
            let win_end = (win_start + window_frames as u64).min(total_frames);
            let win_len = (win_end - win_start) as usize;
            let mut master_l = vec![0.0f32; win_len];
            let mut master_r = vec![0.0f32; win_len];

            for track_id in &master_order {
                let Some(group) = groups.get_mut(track_id) else { continue };
                let mut tl = vec![0.0f32; win_len];
                let mut tr = vec![0.0f32; win_len];
                for voice in &mut group.voices {
                    voice.fill_window(self, snapshot, &mut tl, &mut tr, win_start, win_end, cancel)?;
                }
                if let Some(built_rack) = &mut group.rack {
                    if win_start < group.rack_active_until {
                        let mut buf = rack::StereoBuf { l: tl, r: tr };
                        built_rack
                            .process_block(&mut buf, sr, win_start)
                            .map_err(|e| anyhow::anyhow!(e))?;
                        tl = buf.l;
                        tr = buf.r;
                    }
                }
                if group
                    .meta
                    .as_ref()
                    .and_then(|m| m.format.as_deref())
                    == Some("mono")
                {
                    for i in 0..win_len {
                        let m = 0.5 * (tl[i] + tr[i]);
                        tl[i] = m;
                        tr[i] = m;
                    }
                }
                for i in 0..win_len {
                    master_l[i] += tl[i];
                    master_r[i] += tr[i];
                }
            }

            // Push this window through the master true-peak limiter and emit
            // any limited frames whose virtual samples fall inside [range_start, range_end).
            chunk.clear();
            for li in 0..win_len {
                let frame = win_start + li as u64;
                let (in_l, in_r) = if frame < all_l_len {
                    if channels == 1 {
                        let m = (master_l[li] + master_r[li]) * 0.5 * master_volume;
                        (m, 0.0)
                    } else {
                        (master_l[li] * master_volume, master_r[li] * master_volume)
                    }
                } else {
                    (0.0, 0.0)
                };
                if limiter_ch == 1 {
                    master_limiter.push_frame(&[in_l], &mut out_frame[..1]);
                } else {
                    master_limiter.push_frame(&[in_l, in_r], &mut out_frame[..2]);
                }
                if limiter_warmup > 0 {
                    limiter_warmup -= 1;
                } else {
                    let f_virt = emitted_frame.saturating_mul(stride);
                    for c in 0..stride {
                        let v = f_virt + c;
                        if v >= range_start && v < range_end {
                            chunk.push(out_frame[c as usize]);
                        }
                    }
                    emitted_frame += 1;
                }
            }
            if !chunk.is_empty() {
                stats.frames_written += chunk.len() as u64;
                stats.windows += 1;
                on_window(&chunk)?;
            }
            win_start = win_end;
        }

        // Flush the limiter's lookahead tail at end-of-stream so total emitted
        // frames equal `total_frames` with zero missing or duplicated samples.
        let tail_frames = master_limiter.lookahead_frames();
        if tail_frames > 0 {
            chunk.clear();
            let zero_in = [0.0f32; 2];
            for _ in 0..tail_frames {
                if limiter_ch == 1 {
                    master_limiter.push_frame(&zero_in[..1], &mut out_frame[..1]);
                } else {
                    master_limiter.push_frame(&zero_in[..2], &mut out_frame[..2]);
                }
                if limiter_warmup > 0 {
                    limiter_warmup -= 1;
                } else {
                    let f_virt = emitted_frame.saturating_mul(stride);
                    for c in 0..stride {
                        let v = f_virt + c;
                        if v >= range_start && v < range_end {
                            chunk.push(out_frame[c as usize]);
                        }
                    }
                    emitted_frame += 1;
                }
            }
            if !chunk.is_empty() {
                stats.frames_written += chunk.len() as u64;
                stats.windows += 1;
                on_window(&chunk)?;
            }
        }
        Ok(stats)
    }

    /// Decode one stored audio file to interleaved PCM (symphonia first, the
    /// shared ffmpeg fallback second). Public so `analysis` can reuse this one
    /// decoder chain instead of growing a second one.
    ///
    /// Phase 4: Caches decoded PCM by file path and (mtime, len) fingerprint in
    /// `DECODED_AUDIO_CACHE` under a 128 MB LRU budget. Subsequent accesses (or
    /// parameter-update re-renders) hit the cache in < 0.05 ms without I/O.
    pub fn decode_audio_file(&self, path: &Path) -> Result<DecodedAudioData> {
        let path_buf = path.to_path_buf();
        let fingerprint = std::fs::metadata(path).ok().and_then(|m| {
            let mtime = m.modified().ok()?;
            let len = m.len();
            Some((mtime, len))
        });

        if let Some(fp) = fingerprint {
            if let Ok(mut guard) = DECODED_AUDIO_CACHE.lock() {
                if let Some(data) = guard.lookup(&path_buf, fp) {
                    CACHE_HITS.fetch_add(1, Ordering::Relaxed);
                    return Ok(data);
                }
            }
        }
        CACHE_MISSES.fetch_add(1, Ordering::Relaxed);

        let decoded = self.decode_audio_file_uncached(path)?;
        if let Some(fp) = fingerprint {
            cache_decoded(path_buf, fp, &decoded);
        }

        Ok(decoded)
    }

    fn decode_audio_file_uncached(&self, path: &Path) -> Result<DecodedAudioData> {
        let selected_stream = std::cell::Cell::new(None);
        let symphonia_err = match self.decode_audio_file_symphonia(path, &selected_stream, true) {
            Ok(decoded) if !decoded.samples.is_empty() => return Ok(decoded),
            Ok(_) => "in-process decoder produced no samples".to_string(),
            Err(e) => format!("{e:#}"),
        };
        debug!(
            "symphonia could not decode {} ({symphonia_err}); retrying via ffmpeg",
            path.display()
        );
        let decoded = ner_decoder::decode_audio_range_via_ffmpeg_on_stream(
            path, 0.0, None, selected_stream.get().unwrap_or(0),
        ).with_context(|| {
            format!(
                "Failed to decode audio {} (in-process decoder: {symphonia_err})",
                path.display()
            )
        })?;
        let duration_secs = if decoded.sample_rate > 0 && decoded.channels > 0 {
            decoded.data.len() as f64 / (decoded.sample_rate as f64 * decoded.channels as f64)
        } else {
            0.0
        };
        Ok(DecodedAudioData {
            sample_rate: decoded.sample_rate,
            channels: decoded.channels,
            samples: decoded.data,
            duration_secs,
        })
    }

    fn decode_audio_file_symphonia(
        &self, path: &Path, selected_stream: &std::cell::Cell<Option<usize>>,
        require_qualified_origin: bool,
    ) -> Result<DecodedAudioData> {
        let file = File::open(path)
            .with_context(|| format!("Failed to open audio file: {}", path.display()))?;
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

        let mut format_reader = probed.format;

        let track = select_audio_track(
            format_reader.tracks(),
            format_reader.default_track().map(|track| track.id),
        )
        .context("No audio tracks found")?;
        let track_id = track.id;
        selected_stream.set(format_reader.tracks().iter().filter(|t| is_audio_track(t))
            .position(|t| t.id == track_id));
        if require_qualified_origin {
            anyhow::ensure!(track.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_AAC,
                "AAC requires the priming-aware FFmpeg decoder");
        }
        let codec_params = track.codec_params.clone();
        let time_base = codec_params.time_base;

        let mut decoder: Box<dyn Decoder> = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .context("Failed to create decoder")?;

        let mut samples: Vec<f32> = Vec::new();
        let mut geometry = None;

        loop {
            let packet = match format_reader.next_packet() {
                Ok(p) => p,
                Err(symphonia::core::errors::Error::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break
                }
                Err(e) => {
                    warn!("Error reading audio packet: {}", e);
                    break;
                }
            };

            if packet.track_id() != track_id {
                continue;
            }

            match decoder.decode(&packet) {
                Ok(audio_buf) => {
                    ner_decoder::observe_decoded_audio_geometry(&audio_buf, &mut geometry)?;
                    let spec = audio_buf.spec();
                    let rate = spec.rate;
                    let packet_frame = time_base.map(|tb| {
                        let t = tb.calc_time(packet.ts());
                        ((t.seconds as f64 + t.frac) * f64::from(rate)).round() as u64
                    });
                    ner_decoder::append_timed_audio_packet(
                        &mut samples, 0, packet_frame, rate, spec.channels.count(),
                        ner_decoder::audio_timestamp_tolerance(time_base, rate),
                        |out| self.extract_samples(&audio_buf, out),
                    )?;
                }
                Err(symphonia::core::errors::Error::DecodeError(ref msg)) => {
                    warn!("Decode error: {}", msg);
                }
                Err(e) => {
                    warn!("Error decoding audio: {}", e);
                    break;
                }
            }
        }

        let spec = geometry.context("No decoded audio frames")?;
        let sample_rate = spec.rate;
        let channels = u16::try_from(spec.channels.count()).context("too many audio channels")?;
        let duration_secs = if sample_rate > 0 {
            samples.len() as f64 / (sample_rate as f64 * channels as f64)
        } else {
            0.0
        };

        Ok(DecodedAudioData {
            sample_rate,
            channels,
            samples,
            duration_secs,
        })
    }

    /// Decode only the `[start_ms, end_ms]` source range of an audio file when
    /// bounded (avoiding full-file PCM materialization for short subclips of
    /// long media). Returns `(DecodedAudioData, actual_start_ms)`.
    ///
    /// A1: Symphonia first, then the shared FFmpeg fallback. Containers it
    /// cannot probe (TS/AVI) or whose first track is video used to fail into
    /// silence; the fallback now seeks into the source and decodes only the
    /// requested window, then trims it to the exact sample boundary.
    pub fn decode_audio_range(
        &self,
        path: &Path,
        start_ms: f64,
        end_ms: Option<f64>,
    ) -> Result<(DecodedAudioData, f64)> {
        let (audio, start, _) = self.decode_audio_range_with_policy(
            path, start_ms, end_ms, AudioDecoderPolicy::Auto,
        )?;
        Ok((audio, start))
    }

    /// Diagnostic selection uses the same decoders as normal playback.
    /// Forced modes never silently fall back to the other implementation.
    pub fn decode_audio_range_with_policy(
        &self,
        path: &Path,
        start_ms: f64,
        end_ms: Option<f64>,
        policy: AudioDecoderPolicy,
    ) -> Result<(DecodedAudioData, f64, AudioDecodeReport)> {
        self.decode_audio_range_selected(path, start_ms, end_ms, policy, None, &|| false)
    }

    /// Compare backends using the same zero-based audio-stream ordinal.
    pub fn decode_audio_range_on_stream_with_policy(
        &self,
        path: &Path,
        start_ms: f64,
        end_ms: Option<f64>,
        policy: AudioDecoderPolicy,
        audio_stream: usize,
    ) -> Result<(DecodedAudioData, f64, AudioDecodeReport)> {
        self.decode_audio_range_selected(path, start_ms, end_ms, policy, Some(audio_stream), &|| false)
    }

    /// Range decoding with cooperative cancellation, including FFmpeg child cleanup.
    pub fn decode_audio_range_cancellable(
        &self, path: &Path, start_ms: f64, end_ms: f64, cancel: &dyn Fn() -> bool,
    ) -> Result<(DecodedAudioData, f64)> {
        let (audio, start, _) = self.decode_audio_range_selected(
            path, start_ms, Some(end_ms), AudioDecoderPolicy::Auto, None, cancel,
        )?;
        Ok((audio, start))
    }

    pub fn decode_audio_range_selected(
        &self, path: &Path, start_ms: f64, end_ms: Option<f64>,
        policy: AudioDecoderPolicy, audio_stream: Option<usize>, cancel: &dyn Fn() -> bool,
    ) -> Result<(DecodedAudioData, f64, AudioDecodeReport)> {
        anyhow::ensure!(!cancel(), "audio decode cancelled");
        let selected_stream = std::cell::Cell::new(audio_stream);
        let aac_rejected = std::cell::Cell::new(false);
        let report = |backend: &'static str, fallback_reason| AudioDecodeReport {
            backend, fallback_reason,
            audio_stream: Some(selected_stream.get().unwrap_or(0)),
        };
        let require_qualified_origin = !matches!(policy, AudioDecoderPolicy::SymphoniaOnly);
        let symphonia = || {
            let _stage = ner_decoder::audio_stage_trace::stage("symphonia_attempt");
            self.decode_audio_range_symphonia(path, start_ms, end_ms, audio_stream, cancel, &selected_stream, require_qualified_origin, &aac_rejected)
        };
        let ffmpeg = || {
            let _stage = ner_decoder::audio_stage_trace::stage("ffmpeg_range");
            Self::decode_audio_range_ffmpeg_selected(path, start_ms, end_ms, selected_stream.get().unwrap_or(0), cancel)
        };
        match policy {
            AudioDecoderPolicy::SymphoniaOnly => {
                let (audio, start) = symphonia()?;
                Ok((audio, start, report("symphonia", None)))
            }
            AudioDecoderPolicy::FfmpegOnly => {
                let (audio, start) = ffmpeg()?;
                Ok((audio, start, report("ffmpeg", None)))
            }
            AudioDecoderPolicy::Auto => {
                let key = aac_probe_key(path, audio_stream);
                if let Some(stream) = key.as_ref().and_then(cached_aac_stream) {
                    selected_stream.set(Some(stream));
                    anyhow::ensure!(!cancel(), "audio decode cancelled");
                    let reason = "AAC requires the priming-aware FFmpeg decoder".to_owned();
                    let (audio, start) = ffmpeg()
                        .with_context(|| format!("Failed to decode audio range {} (in-process decoder: {reason})", path.display()))?;
                    return Ok((audio, start, report("ffmpeg", Some(reason))));
                }
                match symphonia() {
                Ok((audio, start)) => Ok((audio, start, report("symphonia", None))),
                Err(error) => {
                    anyhow::ensure!(!cancel(), "audio decode cancelled");
                    if aac_rejected.get() {
                        if let (Some(key), Some(stream)) = (key, selected_stream.get()) {
                            if aac_probe_key(path, audio_stream).as_ref() == Some(&key) {
                                remember_aac_stream(key, stream);
                            }
                        }
                    }
                    let reason = format!("{error:#}");
                    let (audio, start) = ffmpeg()
                        .with_context(|| format!("Failed to decode audio range {} (in-process decoder: {reason})", path.display()))?;
                    Ok((audio, start, report("ffmpeg", Some(reason))))
                }
                }
            }
        }
    }

    /// Range-aware FFmpeg fallback for containers/codecs Symphonia does not
    /// carry. The previous implementation decoded the entire file and sliced
    /// PCM in memory, making seek/range cost scale with unrelated file length.
    fn decode_audio_range_ffmpeg(
        path: &Path,
        start_ms: f64,
        end_ms: Option<f64>,
    ) -> Result<(DecodedAudioData, f64)> {
        Self::decode_audio_range_ffmpeg_selected(path, start_ms, end_ms, 0, &|| false)
    }

    fn decode_audio_range_ffmpeg_selected(
        path: &Path, start_ms: f64, end_ms: Option<f64>, audio_stream: usize, cancel: &dyn Fn() -> bool,
    ) -> Result<(DecodedAudioData, f64)> {
        let start_ms = start_ms.max(0.0);
        let duration_sec = end_ms.map(|end| ((end - start_ms).max(0.0)) / 1000.0);
        let decoded = ner_decoder::decode_audio_range_via_ffmpeg_cancellable(
            path,
            start_ms / 1000.0,
            duration_sec,
            audio_stream,
            cancel,
        )?;
        let sample_rate = decoded.sample_rate;
        let channels = decoded.channels as usize;
        if sample_rate == 0 || channels == 0 {
            anyhow::bail!("ffmpeg returned no audio stream for {}", path.display());
        }
        // Keep the fallback's end boundary sample-exact even if the encoder
        // emitted a partial final frame.
        let available_frames = decoded.data.len() / channels;
        let wanted_frames = end_ms
            .map(|end| {
                (((end.max(start_ms) - start_ms) / 1000.0) * sample_rate as f64).round()
                    as usize
            })
            .unwrap_or(available_frames)
            .min(available_frames);
        let samples = decoded.data[..wanted_frames * channels].to_vec();
        let duration_secs =
            samples.len() as f64 / (sample_rate as f64 * channels as f64);
        let actual_start_frame =
            ((start_ms / 1000.0) * sample_rate as f64).round() as usize;
        let actual_start_ms =
            actual_start_frame as f64 * 1000.0 / sample_rate as f64;
        info!(
            target: "ner_audio::decode",
            path = %path.display(),
            start_ms,
            end_ms = end_ms.unwrap_or(-1.0),
            frames = wanted_frames,
            bytes = samples.len() * std::mem::size_of::<f32>(),
            "ffmpeg range fallback decoded"
        );
        Ok((
            DecodedAudioData {
                sample_rate,
                channels: decoded.channels,
                samples,
                duration_secs,
            },
            actual_start_ms,
        ))
    }

    fn decode_audio_range_symphonia(
        &self,
        path: &Path,
        start_ms: f64,
        end_ms: Option<f64>,
        audio_stream: Option<usize>,
        cancel: &dyn Fn() -> bool,
        selected_stream: &std::cell::Cell<Option<usize>>,
        require_qualified_origin: bool,
        aac_rejected: &std::cell::Cell<bool>,
    ) -> Result<(DecodedAudioData, f64)> {
        let probe_stage = ner_decoder::audio_stage_trace::stage("symphonia_open_probe_decoder");
        let start_ms = start_ms.max(0.0);

        let file = File::open(path).with_context(|| format!("Failed to open audio file: {:?}", path))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
            .context("Failed to probe audio format")?;

        let mut format_reader = probed.format;
        let track = match audio_stream {
            Some(index) => format_reader.tracks().iter().filter(|t| is_audio_track(t)).nth(index),
            None => select_audio_track(format_reader.tracks(), format_reader.default_track().map(|track| track.id)),
        }
        .context("No audio tracks found")?;
        let track_id = track.id;
        selected_stream.set(format_reader.tracks().iter().filter(|t| is_audio_track(t)).position(|t| t.id == track_id));
        if require_qualified_origin && track.codec_params.codec == symphonia::core::codecs::CODEC_TYPE_AAC {
            aac_rejected.set(true);
            anyhow::bail!("AAC requires the priming-aware FFmpeg decoder");
        }
        let codec_params = track.codec_params.clone();
        let time_base = codec_params.time_base;

        let mut decoder: Box<dyn Decoder> = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .context("Failed to create decoder")?;
        drop(probe_stage);

        let mut geometry = None;

        let mut seeked = false;
        let seek_stage = ner_decoder::audio_stage_trace::stage("symphonia_seek");
        if start_ms > 500.0 {
            let seek_secs = ((start_ms - 250.0).max(0.0)) / 1000.0;
            let time = symphonia::core::units::Time::from(seek_secs);
            if format_reader
                .seek(
                    symphonia::core::formats::SeekMode::Coarse,
                    symphonia::core::formats::SeekTo::Time {
                        time,
                        track_id: Some(track_id),
                    },
                )
                .is_ok()
            {
                seeked = true;
            }
        }
        drop(seek_stage);

        let mut samples: Vec<f32> = Vec::new();
        let mut actual_start_ms: Option<f64> = None;
        let stop_ms = end_ms.map(|e| e + 250.0);

        let packet_stage = ner_decoder::audio_stage_trace::stage("symphonia_packets_decode_and_copy");
        loop {
            anyhow::ensure!(!cancel(), "audio decode cancelled");
            let packet = match format_reader.next_packet() {
                Ok(p) => p,
                Err(symphonia::core::errors::Error::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break
                }
                Err(e) => {
                    warn!("Error reading audio packet: {}", e);
                    break;
                }
            };
            if packet.track_id() != track_id {
                continue;
            }
            let packet_ms = time_base.map(|tb| {
                let t = tb.calc_time(packet.ts());
                t.seconds as f64 * 1000.0 + t.frac * 1000.0
            });
            if let (Some(p_ms), Some(limit_ms)) = (packet_ms, stop_ms) {
                if p_ms > limit_ms {
                    break;
                }
            }
            match decoder.decode(&packet) {
                Ok(audio_buf) => {
                    ner_decoder::observe_decoded_audio_geometry(&audio_buf, &mut geometry)?;
                    if actual_start_ms.is_none() {
                        actual_start_ms = Some(if seeked {
                            packet_ms.unwrap_or(0.0)
                        } else {
                            0.0
                        });
                    }
                    let spec = audio_buf.spec();
                    let rate = spec.rate;
                    let channels = spec.channels.count();
                    let origin_frame = (actual_start_ms.unwrap_or(0.0) * f64::from(rate) / 1000.0).round() as u64;
                    let packet_frame = packet_ms.map(|ms| (ms * f64::from(rate) / 1000.0).round() as u64);
                    ner_decoder::append_timed_audio_packet(
                        &mut samples, origin_frame, packet_frame, rate, channels,
                        ner_decoder::audio_timestamp_tolerance(time_base, rate),
                        |out| self.extract_samples(&audio_buf, out),
                    )?;
                }
                Err(symphonia::core::errors::Error::DecodeError(ref msg)) => {
                    warn!("Decode error: {}", msg);
                }
                Err(e) => {
                    warn!("Error decoding audio: {}", e);
                    break;
                }
            }
        }
        drop(packet_stage);

        // Packet seeks may land before the requested sample. Return the same
        // source-frame interval as the FFmpeg path, including for seeks that
        // start at the beginning of a packet or of the file.
        let sample_rate = geometry.map_or(codec_params.sample_rate.unwrap_or(44100), |s| s.rate);
        let channels = match geometry {
            Some(spec) => u16::try_from(spec.channels.count()).context("too many audio channels")?,
            None => codec_params.channels.map(|c| c.count() as u16).unwrap_or(2),
        };
        let packet_start_ms = actual_start_ms.unwrap_or(0.0);
        let packet_start_frame = (packet_start_ms * f64::from(sample_rate) / 1000.0).round() as i64;
        let requested_start = (start_ms * f64::from(sample_rate) / 1000.0).round() as i64;
        if !samples.is_empty() && packet_start_frame > requested_start {
            anyhow::bail!("audio seek landed after the requested source frame");
        }
        let channel_count = usize::from(channels).max(1);
        let available = samples.len() / channel_count;
        let skip = requested_start.saturating_sub(packet_start_frame).max(0) as usize;
        let skip = skip.min(available);
        let count = end_ms.map(|end| {
            let end_frame = (end.max(start_ms) * f64::from(sample_rate) / 1000.0).round() as i64;
            end_frame.saturating_sub(requested_start).max(0) as usize
        }).unwrap_or(available - skip).min(available - skip);
        let _slice_stage = ner_decoder::audio_stage_trace::stage("symphonia_range_slice");
        samples.copy_within(skip * channel_count..(skip + count) * channel_count, 0);
        samples.truncate(count * channel_count);
        let duration_secs = if sample_rate > 0 {
            samples.len() as f64 / (sample_rate as f64 * channels as f64)
        } else {
            0.0
        };

        Ok((
            DecodedAudioData {
                sample_rate,
                channels,
                samples,
                duration_secs,
            },
            requested_start as f64 * 1000.0 / f64::from(sample_rate.max(1)),
        ))
    }

    /// Append one decoded packet, reserving FIRST so an allocation failure is
    /// a typed error instead of Rust's process-wide OOM abort
    /// (`STATUS_STACK_BUFFER_OVERRUN`). A long clip used to grow this Vec past
    /// 128 MiB and abort the whole editor; callers must propagate the error.
    fn extract_samples(&self, audio_buf: &AudioBufferRef, out: &mut Vec<f32>) -> Result<()> {
        match audio_buf {
            AudioBufferRef::F32(buf) => {
                let channel_count = buf.spec().channels.count();
                let frames = buf.frames();
                reserve_pcm(out, frames, channel_count)?;
                for frame_idx in 0..frames {
                    for ch in 0..channel_count {
                        out.push(buf.chan(ch)[frame_idx]);
                    }
                }
            }
            AudioBufferRef::F64(buf) => {
                let channel_count = buf.spec().channels.count();
                let frames = buf.frames();
                reserve_pcm(out, frames, channel_count)?;
                for frame_idx in 0..frames {
                    for ch in 0..channel_count {
                        out.push(buf.chan(ch)[frame_idx] as f32);
                    }
                }
            }
            AudioBufferRef::S32(buf) => {
                let channel_count = buf.spec().channels.count();
                let frames = buf.frames();
                reserve_pcm(out, frames, channel_count)?;
                for frame_idx in 0..frames {
                    for ch in 0..channel_count {
                        out.push(buf.chan(ch)[frame_idx] as f32 / i32::MAX as f32);
                    }
                }
            }
            AudioBufferRef::S16(buf) => {
                let channel_count = buf.spec().channels.count();
                let frames = buf.frames();
                reserve_pcm(out, frames, channel_count)?;
                for frame_idx in 0..frames {
                    for ch in 0..channel_count {
                        out.push(buf.chan(ch)[frame_idx] as f32 / i16::MAX as f32);
                    }
                }
            }
            _ => {
                anyhow::bail!("Unsupported decoded audio format");
            }
        }
        Ok(())
    }

    fn resample(&self, samples: &[f32], src_rate: u32, channels: u16) -> Result<Vec<f32>> {
        self.resample_with_tail(samples, src_rate, channels, false)
    }

    fn resample_with_tail(
        &self, samples: &[f32], src_rate: u32, channels: u16, align_tail: bool,
    ) -> Result<Vec<f32>> {
        if samples.is_empty() || src_rate == self.target_sample_rate {
            let mut copy = Vec::new();
            reserve_pcm(&mut copy, samples.len(), 1)?;
            copy.extend_from_slice(samples);
            return Ok(copy);
        }

        let ch = channels as usize;
        let frame_count = samples.len() / ch;
        if frame_count == 0 {
            return Ok(Vec::new());
        }
        if align_tail {
            return self.resample_live_window(samples, src_rate, ch);
        }
        ner_decoder::audio_stage_trace::detail(|| serde_json::json!({
            "kind": "resample_input", "source_rate": src_rate,
            "target_rate": self.target_sample_rate, "channels": channels,
            "input_frames": frame_count
        }));
        let deinterleave_stage = ner_decoder::audio_stage_trace::stage("resample_deinterleave");

        // Deinterleave into per-channel buffers, reserving fallibly so a long
        // clip reports an error instead of aborting inside `with_capacity`.
        let mut deinterleaved: Vec<Vec<f32>> = Vec::new();
        for _ in 0..ch {
            let mut channel = Vec::new();
            reserve_pcm(&mut channel, frame_count, 1)?;
            deinterleaved.push(channel);
        }
        for frame in samples.chunks(ch) {
            for (c, &sample) in frame.iter().enumerate() {
                if c < ch {
                    deinterleaved[c].push(sample);
                }
            }
        }
        drop(deinterleave_stage);

        use rubato::{
            Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType,
            WindowFunction,
        };

        let params = SincInterpolationParameters {
            sinc_len: 256,
            f_cutoff: 0.95,
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: 256,
            window: WindowFunction::BlackmanHarris2,
        };

        let ratio = self.target_sample_rate as f64 / src_rate as f64;
        let init_stage = ner_decoder::audio_stage_trace::stage("resample_sinc_init");
        let mut resampler = SincFixedIn::<f32>::new(ratio, 2.0, params, frame_count, ch)
            .context("Failed to create resampler")?;
        drop(init_stage);
        let process_stage = ner_decoder::audio_stage_trace::stage("resample_sinc_process");
        let output = resampler
            .process(&deinterleaved, None)
            .context("Resampling failed")?;
        // Drain the sinc tail for live windows. The produced samples already
        // align with the input origin for this resampler configuration.
        let tail = if align_tail {
            resampler.process_partial(None::<&[Vec<f32>]>, None)
                .context("Resampling tail drain failed")?
        } else {
            Vec::new()
        };
        drop(process_stage);

        // Re-interleave
        let interleave_stage = ner_decoder::audio_stage_trace::stage("resample_reinterleave");
        let main_frames = output.iter().map(|c| c.len()).min().unwrap_or(0);
        let tail_frames = tail.iter().map(|c| c.len()).min().unwrap_or(0);
        let out_frames = if align_tail {
            let expected = (frame_count as f64 * ratio).round() as usize;
            anyhow::ensure!(main_frames.saturating_add(tail_frames) >= expected,
                "resampling tail shorter than the requested live window");
            expected
        } else {
            main_frames
        };
        let mut result = Vec::new();
        reserve_pcm(&mut result, out_frames, ch)?;
        for frame_idx in 0..out_frames {
            for c in 0..ch {
                let index = frame_idx;
                let sample = if index < main_frames {
                    output[c].get(index)
                } else {
                    tail.get(c).and_then(|channel| channel.get(index - main_frames))
                };
                if let Some(sample) = sample {
                    result.push(*sample);
                } else {
                    result.push(0.0);
                }
            }
        }
        drop(interleave_stage);
        ner_decoder::audio_stage_trace::detail(|| serde_json::json!({
            "kind": "resample_output", "output_frames": out_frames, "process_calls": 1
        }));

        Ok(result)
    }

    /// Resample live windows in bounded blocks. Rubato's `process` and
    /// `process_partial` allocate whole output planes infallibly. Supplying
    /// our own fallibly reserved buffers lets the session retry under pressure.
    fn resample_live_window(&self, samples: &[f32], src_rate: u32, channels: usize) -> Result<Vec<f32>> {
        use rubato::{Resampler, SincFixedIn, SincInterpolationParameters,
            SincInterpolationType, WindowFunction};
        let frames = samples.len() / channels;
        let ratio = self.target_sample_rate as f64 / src_rate as f64;
        let expected = (frames as f64 * ratio).round() as usize;
        let block = frames.min(4096);
        let params = SincInterpolationParameters {
            sinc_len: 256, f_cutoff: 0.95,
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: 256, window: WindowFunction::BlackmanHarris2,
        };
        let mut rs = SincFixedIn::<f32>::new(ratio, 2.0, params, block, channels)
            .context("Failed to create live resampler")?;
        let mut input = Vec::new();
        let mut output = Vec::new();
        for _ in 0..channels {
            let mut plane = Vec::new();
            reserve_pcm(&mut plane, block, 1)?;
            plane.resize(block, 0.0);
            input.push(plane);
            let mut plane = Vec::new();
            reserve_pcm(&mut plane, rs.output_frames_max(), 1)?;
            plane.resize(rs.output_frames_max(), 0.0);
            output.push(plane);
        }
        let mut result = Vec::new();
        reserve_pcm(&mut result, expected, channels)?;
        let mut consumed = 0;
        let max_blocks = frames.div_ceil(block)
            .saturating_add(((rs.output_delay() as f64 * ratio.max(1.0)) as usize).saturating_add(1024).div_ceil(block))
            .saturating_add(4);
        let mut blocks = 0usize;
        while result.len() / channels < expected {
            anyhow::ensure!(blocks < max_blocks, "Live resampler failed to drain");
            blocks += 1;
            let available = (frames - consumed).min(block);
            for plane in &mut input { plane.fill(0.0); }
            for i in 0..available {
                for c in 0..channels { input[c][i] = samples[(consumed + i) * channels + c]; }
            }
            consumed += available;
            let (_, produced) = rs.process_into_buffer(&input, &mut output, None)
                .context("Live resampling failed")?;
            let take = produced.min(expected - result.len() / channels);
            for i in 0..take {
                for plane in &output { result.push(plane[i]); }
            }
        }
        ner_decoder::audio_stage_trace::detail(|| serde_json::json!({
            "kind": "live_resample_output", "source_rate": src_rate,
            "target_rate": self.target_sample_rate, "input_frames": frames,
            "output_frames": result.len() / channels, "expected_frames": expected,
            "resampler_delay_frames": rs.output_delay(), "process_calls": blocks
        }));
        Ok(result)
    }

    /// Pure additive stereo mix into planar deinterleaved accumulators.
    /// Contract §16: NO per-sample soft clip — headroom is preserved and the
    /// ceiling is enforced only by the master/delivery stage.
    fn mix_stereo(
        &self,
        out_l: &mut Vec<f32>,
        out_r: &mut Vec<f32>,
        l: &[f32],
        r: &[f32],
        start_secs: f64,
    ) {
        let start_sample = (start_secs * self.target_sample_rate as f64) as usize;
        let needed = start_sample + l.len().max(r.len());
        if out_l.len() < needed {
            out_l.resize(needed, 0.0);
            out_r.resize(needed, 0.0);
        }
        for (i, &s) in l.iter().enumerate() {
            out_l[start_sample + i] += s;
        }
        for (i, &s) in r.iter().enumerate() {
            out_r[start_sample + i] += s;
        }
    }
}

/// Measurement-driven effect inputs (TS host contract: `__`-prefixed params
/// are injected by the host, never stored in project state).
fn inject_measurements(
    effects: &mut [ner_protocol::snapshot::Effect],
    stereo: &(Vec<f32>, Vec<f32>),
    sample_rate: u32,
) {
    let (l, r) = stereo;
    let peak = l
        .iter()
        .chain(r.iter())
        .map(|s| s.abs())
        .fold(0.0f32, f32::max);
    let peak_db = 20.0 * (peak.max(1e-6) as f64).log10();
    // Per-channel peaks for unlinked peak-normalize (TS parity).
    let peak_l_db = 20.0 * (l.iter().map(|s| s.abs()).fold(0.0f32, f32::max).max(1e-6) as f64).log10();
    let peak_r_db = 20.0 * (r.iter().map(|s| s.abs()).fold(0.0f32, f32::max).max(1e-6) as f64).log10();
    for e in effects.iter_mut() {
        if e.kind == "normalize" && !e.params.contains_key("__measuredPeakDb") {
            e.params
                .insert("__measuredPeakDb".into(), serde_json::json!(peak_db));
        }
        if e.kind == "normalize" && !e.params.contains_key("__measuredPeakL") {
            e.params
                .insert("__measuredPeakL".into(), serde_json::json!(peak_l_db));
        }
        if e.kind == "normalize" && !e.params.contains_key("__measuredPeakR") {
            e.params
                .insert("__measuredPeakR".into(), serde_json::json!(peak_r_db));
        }
        if e.kind == "loudness-normalize" && !e.params.contains_key("__measuredLufs") {
            let lufs = rack::measure_lufs_stereo(l, r, sample_rate as f64);
            if lufs.is_finite() {
                e.params
                    .insert("__measuredLufs".into(), serde_json::json!(lufs));
            }
        }
    }
}

/// One dry clip prepared for the live session path (octavius-playback's
/// `AudioSession`): decode → resample → trim → rate → stereo, with the
/// measurement-driven `__` params injected into the enabled effect list.
///
/// This is the per-clip pipeline of `render_audio` WITHOUT the rack/volume/
/// fade legs — those are applied by the session so a live parameter change
/// re-renders ONE clip, never the whole timeline. The two paths share decode,
/// resample, trim and rate BY CONSTRUCTION (they call the same private
/// helpers); keep the duplicated trim/rate/stereo block in sync with
/// `render_audio` if that pipeline ever changes.
#[derive(Debug, Clone)]
pub struct PreparedDryClip {
    pub clip_id: String,
    /// Planar dry PCM, at this mixer's target sample rate.
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    /// Enabled effects for the clip, with `__measured*` params injected.
    pub effects: Vec<ner_protocol::snapshot::Effect>,
}

impl AudioMixer {
    /// Prepare ONE clip's dry PCM + measurement-injected effect list, mirroring
    /// the per-clip leg of `render_audio` exactly. Returns `Ok(None)` when the
    /// clip is not audible through this path (muted track, missing/unresolvable
    /// source, decode failure, zero-length output) — the same skips
    /// `render_audio` performs silently, kept as an explicit `None` so the
    /// session can report a prepared-clip count.
    pub fn prepare_dry_clip(
        &self,
        snapshot: &ExportSnapshot,
        clip: &ner_protocol::snapshot::ExportClip,
        assets_dir: &Path,
    ) -> Result<Option<PreparedDryClip>> {
        self.prepare_dry_clip_cancellable(snapshot, clip, assets_dir, &|| false)
    }

    /// Preview preparation may stop at decoder-safe boundaries when its
    /// destination is superseded. Export uses the non-cancellable entry point.
    pub fn prepare_dry_clip_cancellable(
        &self,
        snapshot: &ExportSnapshot,
        clip: &ner_protocol::snapshot::ExportClip,
        assets_dir: &Path,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Option<PreparedDryClip>> {
        self.prepare_dry_clip_with_reader(snapshot, clip, assets_dir, cancel, None)
    }

    /// Optional live-only source reader. Export callers retain the existing
    /// decoder policy through `prepare_dry_clip_cancellable`.
    pub fn prepare_dry_clip_with_reader(
        &self,
        snapshot: &ExportSnapshot,
        clip: &ner_protocol::snapshot::ExportClip,
        assets_dir: &Path,
        cancel: &dyn Fn() -> bool,
        reader: Option<&dyn Fn(&Path, f64, Option<f64>, Option<usize>, &dyn Fn() -> bool)
            -> Result<(DecodedAudioData, f64)>>,
    ) -> Result<Option<PreparedDryClip>> {
        let mapping_stage = ner_decoder::audio_stage_trace::stage("source_path_and_time_mapping");
        anyhow::ensure!(!cancel(), "audio preparation cancelled");
        let is_video = clip.clip_type == "video";
        if clip.clip_type != "audio" && !is_video {
            return Ok(None);
        }
        let any_solo = snapshot.tracks.iter().any(|t| t.solo);
        let track_state = audio_track_state(snapshot, &clip.track_id);
        if track_state.0 {
            return Ok(None);
        }
        if any_solo && !track_state.1 {
            return Ok(None);
        }
        let Some(src_str) = clip.details.get("src").and_then(|v| v.as_str()) else {
            return Ok(None);
        };
        let native = clip
            .details
            .get("nativePath")
            .or_else(|| clip.details.get("native_path"))
            .and_then(|v| v.as_str());
        let Some(asset_path) = ner_decoder::resolve_media_path(src_str, native, assets_dir) else {
            debug!("AudioSession: asset not found: {src_str}");
            return Ok(None);
        };
        // Effective rate: (timeRemap/100) * playbackRate — static or keyframed.
        let static_pr: f64 = clip
            .details
            .get("playbackRate")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0);
        let static_tr_pct: f64 = clip
            .details
            .get("timeRemap")
            .and_then(|v| v.as_f64())
            .unwrap_or(100.0);
        let static_effective = ((static_tr_pct / 100.0) * static_pr.max(0.0)).max(0.0625);

        let trim_from_ms = clip.trim.from.max(0.0);
        let display_span_ms = (clip.display.to - clip.display.from).max(0.0);
        let needed_end_ms = if clip.trim.to > trim_from_ms {
            Some(clip.trim.to)
        } else if display_span_ms > 0.0 {
            Some(trim_from_ms + display_span_ms * static_effective.max(1.0) + 500.0)
        } else {
            None
        };

        drop(mapping_stage);
        let decoded_range = {
            let _stage = ner_decoder::audio_stage_trace::stage("decode_range");
            if let Some(reader) = reader {
                reader(&asset_path, trim_from_ms, needed_end_ms, clip_audio_stream_ordinal(clip), cancel)
            } else {
                self.decode_audio_range_selected(
                    &asset_path, trim_from_ms, needed_end_ms, AudioDecoderPolicy::Auto,
                    clip_audio_stream_ordinal(clip), cancel,
                ).map(|(audio, start, _)| (audio, start))
            }
        };
        anyhow::ensure!(!cancel(), "audio preparation cancelled");
        let (decoded, actual_start_ms) = match decoded_range {
            Ok(d) => d,
            Err(e) => {
                if e.downcast_ref::<ner_protocol::resource_pressure::AllocationPressure>().is_some() {
                    return Err(e);
                }
                if reader.is_some() {
                    if is_video && e.downcast_ref::<ner_decoder::gstreamer_audio::NoAudioStream>().is_some() {
                        return Ok(None);
                    }
                    return Err(e);
                }
                if is_video {
                    debug!("AudioSession: video has no decodable audio {}: {e:#}", asset_path.display());
                } else {
                    warn!("AudioSession: failed to decode {}: {e:#}", asset_path.display());
                }
                return Ok(None);
            }
        };
        let channels = decoded.channels.max(1);
        let samples = {
            let _stage = ner_decoder::audio_stage_trace::stage("sample_rate_conversion");
            if decoded.sample_rate != self.target_sample_rate {
                self.resample_with_tail(&decoded.samples, decoded.sample_rate, channels, reader.is_some())?
            } else {
                decoded.samples
            }
        };
        anyhow::ensure!(!cancel(), "audio preparation cancelled");
        let pcm_stage = ner_decoder::audio_stage_trace::stage("trim_rate_and_stereo_pcm");
        // Trim offset & end bound BEFORE rate manipulation (source-time domain).
        let trim_offset_secs = (trim_from_ms - actual_start_ms).max(0.0) / 1000.0;
        let trim_samples = ((trim_offset_secs * self.target_sample_rate as f64) as usize)
            .saturating_mul(channels as usize);
        let end_samples = match needed_end_ms {
            Some(end_ms) => {
                let span_secs = (end_ms - actual_start_ms).max(0.0) / 1000.0;
                ((span_secs * self.target_sample_rate as f64) as usize)
                    .saturating_mul(channels as usize)
                    .min(samples.len())
            }
            None => samples.len(),
        };
        let trimmed: Vec<f32> = if trim_samples < end_samples && end_samples <= samples.len() {
            let slice = &samples[trim_samples..end_samples];
            let mut out = Vec::new();
            if out.try_reserve_exact(slice.len()).is_err() {
                let pressure = ner_protocol::resource_pressure::AllocationPressure {
                    tag: "audio_prepare_dry_clip",
                    requested_bytes: slice.len().saturating_mul(std::mem::size_of::<f32>()),
                };
                ner_protocol::resource_pressure::record_allocation_pressure(pressure);
                return Err(pressure.into());
            }
            out.extend_from_slice(slice);
            out
        } else {
            Vec::new()
        };
        // A live decoder can begin a few milliseconds after the requested
        // padded seek boundary. Preserve the requested time origin so the
        // later window crop does not discard that delay a second time.
        let trimmed = if reader.is_some() && actual_start_ms > trim_from_ms {
            let delay_ms = actual_start_ms - trim_from_ms;
            anyhow::ensure!(delay_ms <= 50.0, "live audio seek started {delay_ms:.3} ms late");
            let delay_frames = (delay_ms * self.target_sample_rate as f64 / 1000.0).round() as usize;
            let delay_samples = delay_frames.saturating_mul(channels as usize);
            let mut aligned = Vec::new();
            reserve_pcm(&mut aligned, delay_samples.saturating_add(trimmed.len()), 1)?;
            aligned.resize(delay_samples, 0.0);
            aligned.extend_from_slice(&trimmed);
            aligned
        } else {
            trimmed
        };
        let rate_auto = rack::automation_helpers::playback_rate_automation(snapshot, clip);
        let tr_auto = rack::automation_helpers::time_remap_automation(snapshot, clip);
        let needs_resample = (static_effective - 1.0).abs() > 1e-9
            || rate_auto.is_some()
            || tr_auto.is_some();
        let rated = if needs_resample {
            rack::automation_helpers::apply_effective_rate(
                &trimmed,
                channels,
                static_pr,
                static_tr_pct,
                rate_auto.as_ref(),
                tr_auto.as_ref(),
                self.target_sample_rate as f64,
            )
        } else {
            trimmed
        };
        let (l, r) = to_stereo(&rated, channels)?;
        drop(pcm_stage);
        if l.is_empty() {
            return Ok(None);
        }
        // Effect rack: enabled effects in clip order, video clips limited to
        // audio kinds (same as render_audio), with __measured injection so
        // measurement-driven stages see the same values the export path feeds.
        let mut owned: Vec<ner_protocol::snapshot::Effect> = clip
            .applied_effects
            .iter()
            .filter(|e| e.enabled)
            .filter(|e| !is_video || rack::is_supported_kind(&e.kind))
            .cloned()
            .collect();
        if !owned.is_empty() {
            let _stage = ner_decoder::audio_stage_trace::stage("effect_measurement");
            inject_measurements(&mut owned, &(l.clone(), r.clone()), self.target_sample_rate);
        }
        Ok(Some(PreparedDryClip {
            clip_id: clip.id.clone(),
            l,
            r,
            effects: owned,
        }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioDecoderPolicy {
    Auto,
    SymphoniaOnly,
    FfmpegOnly,
}

#[derive(Debug, Clone)]
pub struct AudioDecodeReport {
    pub backend: &'static str,
    pub fallback_reason: Option<String>,
    /// Explicit zero-based audio ordinal, or None for the in-process default.
    pub audio_stream: Option<usize>,
}

/// Diagnostic statistics computed on demand, outside the playback callback.
#[derive(Debug, Clone, Copy)]
pub struct AudioRangeMetrics {
    pub sample_rate: u32,
    pub channels: u16,
    pub start_frame: u64,
    pub sample_frames: u64,
    pub peak: f32,
    pub rms: f64,
    pub non_finite_samples: u64,
    pub large_adjacent_jumps: u64,
}

impl DecodedAudioData {
    pub fn range_metrics(&self, start_ms: f64) -> AudioRangeMetrics {
        let channels = usize::from(self.channels).max(1);
        let mut peak = 0.0_f32;
        let mut energy = 0.0_f64;
        let mut finite = 0_u64;
        let mut non_finite = 0_u64;
        let mut jumps = 0_u64;
        for (index, &sample) in self.samples.iter().enumerate() {
            if !sample.is_finite() { non_finite += 1; continue; }
            peak = peak.max(sample.abs());
            energy += f64::from(sample) * f64::from(sample);
            finite += 1;
            if index >= channels && (sample - self.samples[index - channels]).abs() > 1.0 {
                jumps += 1;
            }
        }
        AudioRangeMetrics {
            sample_rate: self.sample_rate, channels: self.channels,
            start_frame: (start_ms.max(0.0) * f64::from(self.sample_rate) / 1000.0).round() as u64,
            sample_frames: (self.samples.len() / channels) as u64,
            peak, rms: if finite == 0 { 0.0 } else { (energy / finite as f64).sqrt() },
            non_finite_samples: non_finite, large_adjacent_jumps: jumps,
        }
    }
}

/// Decoded interleaved PCM plus its source format.
#[derive(Debug, Clone)]
pub struct DecodedAudioData {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
    pub duration_secs: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires Windows job-limit controller"]
    fn pcm_allocation_recovers_after_job_limit_increase() {
        let dir = std::path::PathBuf::from(std::env::var_os("OCTAVIUS_STRESS_RECOVERY_DIR")
            .expect("recovery controller required"));
        let mut pcm = Vec::new();
        let samples = 80 * 1024 * 1024 / std::mem::size_of::<f32>();
        let error = reserve_pcm(&mut pcm, samples, 1).expect_err("80 MiB must exceed the initial job limit");
        assert!(error.downcast_ref::<ner_protocol::resource_pressure::AllocationPressure>().is_some());
        std::fs::write(dir.join("pressure-observed"), "0").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !dir.join("pressure-released").is_file() {
            assert!(std::time::Instant::now() < deadline, "controller timed out");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        reserve_pcm(&mut pcm, samples, 1).expect("allocation must recover after limit increase");
        assert!(pcm.capacity() >= samples);
    }

    #[test]
    fn live_resample_preserves_length_and_impulse_position() {
        let mixer = AudioMixer::new(48_000, 2);
        let mut input = vec![0.0; 44_100];
        input[22_050] = 1.0;
        let output = mixer.resample_with_tail(&input, 44_100, 1, true).unwrap();
        assert_eq!(output.len(), 48_000);
        let peak = output.iter().enumerate()
            .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs())).unwrap().0;
        assert!(peak.abs_diff(24_000) <= 2, "impulse shifted to {peak}");
    }

    #[test]
    fn live_resample_blocks_match_offline_interior() {
        for (source, target) in [(44_100, 48_000), (96_000, 48_000), (48_000, 44_100)] {
            let mixer = AudioMixer::new(target, 2);
            let mut input = Vec::new();
            for i in 0..source as usize {
                let t = i as f32 / source as f32;
                input.push((t * 440.0 * std::f32::consts::TAU).sin() * 0.3);
                input.push((t * 713.0 * std::f32::consts::TAU).sin() * 0.2);
            }
            let live = mixer.resample_with_tail(&input, source, 2, true).unwrap();
            let reference = mixer.resample_with_tail(&input, source, 2, false).unwrap();
            assert_eq!(live.len(), target as usize * 2);
            let end = reference.len().saturating_sub(1024).min(live.len());
            let error = live[1024..end].iter().zip(&reference[1024..end])
                .map(|(a, b)| (a - b).abs()).fold(0.0_f32, f32::max);
            assert!(error < 0.002, "{source} -> {target}: max error {error}");
        }
    }

    /// Write a minimal PCM WAV (no ffmpeg needed): 0.5s 440Hz sine,
    /// 44100Hz stereo 16-bit — forces the mixer through its resample leg
    /// (target 48000) exactly like real imports.
    fn write_sine_wav(path: &Path) {
        let rate: u32 = 44100;
        let frames: usize = (rate as f64 * 0.5) as usize;
        let mut data = Vec::with_capacity(44 + frames * 4);
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&((36 + frames * 4) as u32).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");
        data.extend_from_slice(&16u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&2u16.to_le_bytes());
        data.extend_from_slice(&rate.to_le_bytes());
        data.extend_from_slice(&(rate * 4).to_le_bytes());
        data.extend_from_slice(&4u16.to_le_bytes());
        data.extend_from_slice(&16u16.to_le_bytes());
        data.extend_from_slice(b"data");
        data.extend_from_slice(&(frames as u32 * 4).to_le_bytes());
        for i in 0..frames {
            let s = ((i as f64 / rate as f64) * 440.0 * 2.0 * std::f64::consts::PI).sin();
            let v = (s * 20000.0) as i16;
            data.extend_from_slice(&v.to_le_bytes());
            data.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(path, data).unwrap();
    }

    fn mix_snapshot_with_src(src: &str) -> ExportSnapshot {
        use ner_protocol::snapshot::{ExportClip, ExportTrack, TimeRange, SNAPSHOT_VERSION};
        let mut details = std::collections::HashMap::new();
        details.insert(
            "src".to_string(),
            serde_json::Value::String(src.to_string()),
        );
        ExportSnapshot {
            version: SNAPSHOT_VERSION,
            evaluator_version: 2,
            scene_revision: 1,
            id: "mix-test".into(),
            name: "mix-test".into(),
            fps: 30.0,
            width: 64,
            height: 64,
            duration_ms: 500.0,
            start_frame: 0,
            end_frame: 15,
            total_frames: 15,
            background: Default::default(),
            tracks: vec![ExportTrack {
                id: "a1t".into(),
                track_type: "audio".into(),
                group: String::new(),
                name: "A1".into(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["a1".into()],
                format: None,
            solo: false,
            effects: vec![],
            }],
            clips: vec![ExportClip {
                id: "a1".into(),
                clip_type: "audio".into(),
                track_id: "a1t".into(),
                name: "a1".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 500.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 500.0,
                },
                transform: Default::default(),
                details,
                applied_effects: vec![],
                keyframe_ids: vec![],
                source_fps: None,
                source_duration: None,
                is_merged: Some(false),
                merged_clip_data: None,
            }],
            transitions: vec![],
            keyframes_by_clip: Default::default(),
            fonts: vec![],
            master_volume: 1.0,
            pixel_aspect: None,
            global_grading: Default::default(),
        }
    }

    /// Serializes tests that mutate or assert the process-global decoded
    /// cache counters. Shared with `decoded_cache_accounting_tests` so both
    /// modules synchronize on the SAME mutex.
    fn decode_cache_test_lock() -> std::sync::MutexGuard<'static, ()> {
        crate::global_audio_cache_test_lock()
    }

    /// An absolute-path wav must mix to non-silent PCM through the shared
    /// resolver — the regression test for "asset URL joined against the
    /// assets dir mixes as silence".
    #[test]
    fn absolute_wav_mixes_to_audible_pcm() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-mix-test");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        write_sine_wav(&wav);
        let snapshot = mix_snapshot_with_src(&wav.to_string_lossy());
        let mixed = AudioMixer::new(48000, 2)
            .render_audio(&snapshot, &dir)
            .expect("mix must succeed");
        let peak = mixed.samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(
            peak > 0.1,
            "mixed sine must be audible (peak {peak}), not silence"
        );
        // 0.5s at 48kHz stereo = 48000 samples nominal; the 44100→48000
        // rubato leg drops edge frames (~0.6%), so bound below nominal.
        assert!(
            mixed.samples.len() >= 46000,
            "0.5s clip at 48kHz stereo must yield ~48000 samples, got {}",
            mixed.samples.len()
        );
    }

    /// The native-import shape — asset-protocol `src` plus `nativePath` —
    /// must mix the stored file, not the URL.
    #[test]
    fn asset_url_with_native_path_mixes_the_stored_file() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-mix-nativepath");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("stored-tone.wav");
        write_sine_wav(&wav);
        let mut snapshot = mix_snapshot_with_src("http://asset.localhost/C:/scope-denied/tone.wav");
        let details = &mut snapshot.clips[0].details;
        details.insert(
            "nativePath".to_string(),
            serde_json::Value::String(wav.to_string_lossy().into_owned()),
        );
        let mixed = AudioMixer::new(48000, 2)
            .render_audio(&snapshot, &dir)
            .expect("mix must succeed");
        let peak = mixed.samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(
            peak > 0.1,
            "nativePath target must mix audible (peak {peak}) despite dead asset src"
        );
    }

    #[test]
    fn test_decoded_audio_cache_hit_and_eviction() {
        let _cache_lock = decode_cache_test_lock();
        clear_decoded_cache();
        let dir = std::env::temp_dir().join("ner-audio-cache-test");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("cache-tone.wav");
        write_sine_wav(&wav);

        let mixer = AudioMixer::new(48000, 2);

        let s0 = decoded_cache_stats();
        assert_eq!(s0.hits, 0);
        assert_eq!(s0.misses, 0);
        assert_eq!(s0.entries, 0);

        // 1. First decode -> Cache miss, added to cache
        let d1 = mixer.decode_audio_file(&wav).expect("first decode succeeds");
        let s1 = decoded_cache_stats();
        assert_eq!(s1.misses, 1);
        assert_eq!(s1.hits, 0);
        assert_eq!(s1.entries, 1);
        assert!(s1.bytes > 0);

        // 2. Second decode -> Cache hit, instant return
        let t0 = std::time::Instant::now();
        let d2 = mixer.decode_audio_file(&wav).expect("second decode succeeds");
        let hit_elapsed = t0.elapsed();
        let s2 = decoded_cache_stats();
        assert_eq!(s2.misses, 1);
        assert_eq!(s2.hits, 1);
        assert_eq!(s2.entries, 1);
        assert_eq!(d1.samples.len(), d2.samples.len());
        assert!(
            hit_elapsed.as_micros() < 500,
            "Cache hit should take < 0.5 ms, took {:?}",
            hit_elapsed
        );

        // 3. Clear cache
        clear_decoded_cache();
        let s3 = decoded_cache_stats();
        assert_eq!(s3.entries, 0);
        assert_eq!(s3.bytes, 0);
    }

    #[test]
    fn decoder_policy_reports_backend_and_preserves_pcm() {
        let dir = std::env::temp_dir().join(format!("octavius-decoder-policy-{}-{}",
            std::process::id(), std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&dir).unwrap();
        let wav = dir.join("fixture.wav");
        write_sine_wav(&wav);
        let mixer = AudioMixer::new(48_000, 2);
        let (auto, start, report) = mixer.decode_audio_range_on_stream_with_policy(
            &wav, 100.0, Some(200.0), AudioDecoderPolicy::Auto, 0,
        ).unwrap();
        let (sym, sym_start, _) = mixer.decode_audio_range_on_stream_with_policy(
            &wav, 100.0, Some(200.0), AudioDecoderPolicy::SymphoniaOnly, 0,
        ).unwrap();
        assert_eq!(report.backend, "symphonia");
        assert_eq!(report.audio_stream, Some(0));
        assert!(report.fallback_reason.is_none());
        assert_eq!(start, sym_start);
        assert_eq!(auto.samples, sym.samples);
        if ner_decoder::find_ffmpeg().is_ok() {
            let (ff, ff_start, report) = mixer.decode_audio_range_on_stream_with_policy(
                &wav, 100.0, Some(200.0), AudioDecoderPolicy::FfmpegOnly, 0,
            ).unwrap();
            assert_eq!(report.backend, "ffmpeg");
            assert_eq!(ff.sample_rate, sym.sample_rate);
            assert_eq!(ff.channels, sym.channels);
            assert!((ff_start - sym_start).abs() <= 1.0);
            assert!((ff.samples.len() as i64 - sym.samples.len() as i64).abs() <= i64::from(ff.channels) * 2);
            let a = sym.range_metrics(sym_start);
            let b = ff.range_metrics(ff_start);
            assert_eq!(a.start_frame, b.start_frame);
            assert_eq!(a.non_finite_samples + b.non_finite_samples, 0);
            assert!((a.rms - b.rms).abs() < 0.001);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn selected_audio_stream_matches_across_decoders() {
        let Ok(ffmpeg) = ner_decoder::find_ffmpeg() else { return; };
        let dir = std::env::temp_dir().join(format!("octavius-stream-selection-{}-{}",
            std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let media = dir.join("two-streams.m4a");
        let status = std::process::Command::new(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100:duration=0.5",
                "-f", "lavfi", "-i", "sine=frequency=880:sample_rate=44100:duration=0.5", "-map", "0:a", "-map", "1:a", "-c:a", "aac"])
            .arg(&media).status().unwrap();
        assert!(status.success());
        let mixer = AudioMixer::new(48_000, 2);
        let full = mixer.decode_audio_file_symphonia(&media, &std::cell::Cell::new(None), false).unwrap();
        assert_eq!(full.channels, 1);
        assert_eq!(full.sample_rate, 44_100);
        assert!(full.samples.len() >= 22_000);
        let crossings = |audio: &DecodedAudioData| {
            let channels = usize::from(audio.channels).max(1);
            audio.samples.chunks_exact(channels).map(|s| s[0]).collect::<Vec<_>>()
                .windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
        };
        let mut counts = Vec::new();
        for stream in 0..2 {
            let (sym, sym_start, sym_report) = mixer.decode_audio_range_on_stream_with_policy(
                &media, 100.0, Some(300.0), AudioDecoderPolicy::SymphoniaOnly, stream).unwrap();
            let (ff, ff_start, ff_report) = mixer.decode_audio_range_on_stream_with_policy(
                &media, 100.0, Some(300.0), AudioDecoderPolicy::FfmpegOnly, stream).unwrap();
            let (auto, _, auto_report) = mixer.decode_audio_range_on_stream_with_policy(
                &media, 100.0, Some(300.0), AudioDecoderPolicy::Auto, stream).unwrap();
            assert_eq!(sym_report.audio_stream, Some(stream));
            assert_eq!(ff_report.audio_stream, Some(stream));
            assert_eq!(auto_report.audio_stream, Some(stream));
            assert_eq!(auto_report.backend, "ffmpeg");
            assert_eq!(auto.samples, ff.samples, "automatic AAC uses the qualified origin");
            let key = aac_probe_key(&media, Some(stream)).unwrap();
            assert_eq!(cached_aac_stream(&key), Some(stream));
            let (cached, _, cached_report) = mixer.decode_audio_range_on_stream_with_policy(
                &media, 100.0, Some(300.0), AudioDecoderPolicy::Auto, stream,
            ).unwrap();
            assert_eq!(cached_report.audio_stream, Some(stream));
            assert_eq!(cached_report.backend, "ffmpeg");
            assert_eq!(cached.samples, auto.samples, "cached AAC routing preserves PCM");
            assert_eq!(sym.channels, ff.channels);
            assert_eq!(sym.sample_rate, ff.sample_rate);
            assert_eq!(sym.samples.len(), 8_820);
            assert_eq!(ff.samples.len(), 8_820);
            let sym_metrics = sym.range_metrics(sym_start);
            let ff_metrics = ff.range_metrics(ff_start);
            eprintln!("stream={stream} sym={sym_report:?} {sym_metrics:?} ff={ff_report:?} {ff_metrics:?} auto={auto_report:?}");
            assert_eq!(sym_metrics.start_frame, ff_metrics.start_frame);
            assert_eq!(sym_metrics.non_finite_samples + ff_metrics.non_finite_samples, 0);
            assert!((sym_metrics.rms - ff_metrics.rms).abs() < 0.01);
            assert!((sym_metrics.peak - ff_metrics.peak).abs() < 0.02);
            assert!((crossings(&sym) as i64 - crossings(&ff) as i64).abs() <= 2,
                "stream={stream} sym_crossings={} ff_crossings={} sym_rate={} ff_rate={} sym_channels={} ff_channels={} sym_frames={} ff_frames={}",
                crossings(&sym), crossings(&ff), sym.sample_rate, ff.sample_rate, sym.channels, ff.channels,
                sym.samples.len() / usize::from(sym.channels).max(1), ff.samples.len() / usize::from(ff.channels).max(1));
            counts.push(crossings(&sym));
        }
        assert!(counts[1] > counts[0] * 17 / 10 && counts[1] < counts[0] * 23 / 10);
        let mut snapshot = mix_snapshot_with_src(&media.to_string_lossy());
        snapshot.tracks = vec![track("a1", 0), track("a2", 1)];
        snapshot.clips = vec![
            custom_clip("voice-0", "a1", &media, 0.0, 400.0, 0.0,
                &[("audioStreamOrdinal", serde_json::json!(0))]),
            custom_clip("voice-1", "a2", &media, 0.0, 400.0, 0.0,
                &[("audioStreamOrdinal", serde_json::json!(1))]),
        ];
        snapshot.duration_ms = 400.0;
        let dry = mixer.prepare_dry_clip(&snapshot, &snapshot.clips[1], &dir)
            .unwrap().unwrap();
        let second_crossings = dry.l.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((330..=375).contains(&second_crossings), "second voice: {second_crossings}");
        let waveform = |stream| {
            analysis::channel_waveform::decode_range_to_channel_waveform_on_stream(
                &media, 0.0, 0.2, 100, Some(stream), &|| false,
            ).unwrap()
        };
        let first_wave = waveform(0);
        let second_wave = waveform(1);
        assert_ne!(first_wave.buckets[0][0].min, second_wave.buckets[0][0].min);
        assert!(analysis::channel_waveform::decode_range_to_channel_waveform_on_stream(
            &media, 0.0, 0.2, 100, Some(99), &|| false,
        ).is_err());
        let reference = mixer.render_audio(&snapshot, &dir).unwrap();
        let (streamed, _, _) = collect_streaming(&mixer, &snapshot, &dir, 4096);
        // Both selected streams must contribute to the streamed mix.
        let magnitude = |hz: f64| {
            let mut re = 0.0;
            let mut im = 0.0;
            for (i, frame) in streamed.chunks_exact(2).take(12_000).enumerate() {
                let phase = std::f64::consts::TAU * hz * i as f64 / 48_000.0;
                re += f64::from(frame[0]) * phase.cos();
                im += f64::from(frame[0]) * phase.sin();
            }
            re.hypot(im)
        };
        assert!(magnitude(440.0) > 10.0 && magnitude(880.0) > 10.0);
        assert!(reference.samples.iter().any(|s| s.abs() > 0.01));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn silent_zero_volume_clip_is_excluded_unless_automated_or_effected() {
        let mut snapshot = mix_snapshot_with_src("dummy.wav");
        snapshot.tracks = vec![track("a1", 0)];
        snapshot.clips = vec![custom_clip(
            "muted-video",
            "a1",
            Path::new("dummy.wav"),
            0.0,
            1000.0,
            0.0,
            &[("volume", serde_json::json!(0.0))],
        )];
        assert!(!clip_may_contribute_audio(&snapshot, &snapshot.clips[0]));

        snapshot.clips[0]
            .details
            .insert("volume".into(), serde_json::json!(100.0));
        assert!(clip_may_contribute_audio(&snapshot, &snapshot.clips[0]));
    }

    #[test]
    fn test_decode_audio_range_bounds_and_alignment() {
        let dir = std::env::temp_dir().join("ner-audio-range-test");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("range-tone.wav");
        // write_sine_wav creates a 0.5s (500ms) 44.1kHz stereo 440Hz sine WAV.
        write_sine_wav(&wav);

        let mixer = AudioMixer::new(48000, 2);
        let (decoded, actual_start_ms) = mixer
            .decode_audio_range(&wav, 150.0, Some(300.0))
            .expect("decode_audio_range should succeed");

        assert!(
            actual_start_ms <= 150.0,
            "actual_start_ms ({actual_start_ms}) must be <= requested start_ms (150.0)"
        );
        let decoded_duration_ms =
            (decoded.samples.len() as f64 / decoded.channels as f64 / decoded.sample_rate as f64)
                * 1000.0;
        // Total file is 500ms; range [150, 300] should not decode past end_ms + 250ms (550ms)
        // and from actual_start_ms should be bounded well below full file when starting > 0.
        assert!(
            actual_start_ms + decoded_duration_ms <= 300.0 + 250.0,
            "decoded range ({}..{}) exceeded end_ms + 250ms",
            actual_start_ms,
            actual_start_ms + decoded_duration_ms
        );
        let peak = decoded.samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(peak > 0.1, "decoded range should contain audible sine wave, peak={peak}");
    }

    // ── A1: an audio decoder must bind to an AUDIO track, not track[0] ────
    fn symphonia_track(id: u32, audio: bool) -> symphonia::core::formats::Track {
        let mut params = symphonia::core::codecs::CodecParameters::new();
        if audio {
            params.with_sample_rate(48_000).with_channels(
                symphonia::core::audio::Channels::FRONT_LEFT
                    | symphonia::core::audio::Channels::FRONT_RIGHT,
            );
        }
        symphonia::core::formats::Track::new(id, params)
    }

    #[test]
    fn audio_track_selection_skips_a_default_video_track() {
        // MP4/MOV/WebM often list video first, and `default_track()` returns
        // it; binding an audio decoder to it failed into silence.
        let tracks = [symphonia_track(1, false), symphonia_track(2, true)];
        let chosen = select_audio_track(&tracks, Some(1)).expect("audio track found");
        assert_eq!(chosen.id, 2, "must skip the video track even when it is default");
    }

    #[test]
    fn audio_track_selection_prefers_the_default_audio_track() {
        let tracks = [symphonia_track(1, true), symphonia_track(2, true)];
        let chosen = select_audio_track(&tracks, Some(2)).expect("audio track found");
        assert_eq!(chosen.id, 2);
    }

    #[test]
    fn audio_track_selection_reports_video_only_containers() {
        let tracks = [symphonia_track(1, false)];
        assert!(select_audio_track(&tracks, Some(1)).is_none());
    }

    #[test]
    fn silent_video_probe_distinguishes_missing_and_audio_files() {
        let Ok(ffmpeg) = ner_decoder::find_ffmpeg() else { return; };
        let name = format!("octavius-silent-video-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
        let video = std::env::temp_dir().join(format!("{name}.mp4"));
        let audio = std::env::temp_dir().join(format!("{name}.wav"));
        let status = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i", "color=size=64x64:rate=1", "-t", "1", "-an", "-c:v", "libx264", "-n"])
            .arg(&video).status().unwrap();
        assert!(status.success());
        write_wav_stereo(&audio, 48_000, 48_000, 440.0, 1000);
        assert!(confirmed_video_without_audio(&video));
        assert!(!confirmed_video_without_audio(&audio));
        std::fs::remove_file(&video).unwrap();
        std::fs::remove_file(&audio).unwrap();
        assert!(!confirmed_video_without_audio(&video));
    }

    // ── PRA-02 streaming-vs-reference equivalence ─────────────────────

    fn write_wav_stereo(path: &Path, rate: u32, frames: usize, freq: f64, amp: i16) {
        let mut data = Vec::with_capacity(44 + frames * 4);
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&((36 + frames * 4) as u32).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");
        data.extend_from_slice(&16u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&2u16.to_le_bytes());
        data.extend_from_slice(&rate.to_le_bytes());
        data.extend_from_slice(&(rate * 4).to_le_bytes());
        data.extend_from_slice(&4u16.to_le_bytes());
        data.extend_from_slice(&16u16.to_le_bytes());
        data.extend_from_slice(b"data");
        data.extend_from_slice(&(frames as u32 * 4).to_le_bytes());
        for i in 0..frames {
            let s = ((i as f64 / rate as f64) * freq * 2.0 * std::f64::consts::PI).sin();
            let v = (s * amp as f64) as i16;
            data.extend_from_slice(&v.to_le_bytes());
            data.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(path, data).unwrap();
    }

    fn collect_streaming(
        mixer: &AudioMixer,
        snapshot: &ExportSnapshot,
        dir: &Path,
        window_frames: usize,
    ) -> (Vec<f32>, StreamingAudioStats, usize) {
        let mut collected: Vec<f32> = Vec::new();
        let mut max_chunk = 0usize;
        let stats = mixer
            .render_audio_streaming(
                snapshot,
                dir,
                None,
                window_frames,
                &|| false,
                &mut |chunk: &[f32]| {
                    max_chunk = max_chunk.max(chunk.len());
                    collected.extend_from_slice(chunk);
                    Ok(())
                },
            )
            .expect("streaming render must succeed");
        (collected, stats, max_chunk)
    }

    fn assert_streaming_close(label: &str, streamed: &[f32], reference: &[f32]) {
        let common = streamed.len().min(reference.len());
        assert!(common > 0, "{label}: empty output");
        let len_diff = streamed.len().abs_diff(reference.len());
        assert!(
            len_diff <= 4096,
            "{label}: length drift {len_diff} samples (streamed {} vs reference {}) exceeds sinc-edge tolerance",
            streamed.len(),
            reference.len()
        );
        let mut max_diff = 0.0f32;
        let mut sum_sq = 0.0f64;
        for i in 0..common {
            let d = (streamed[i] - reference[i]).abs();
            max_diff = max_diff.max(d);
            sum_sq += (d as f64) * d as f64;
        }
        let rms = (sum_sq / common as f64).sqrt();
        assert!(
            max_diff < 2e-3,
            "{label}: max sample diff {max_diff} exceeds tolerance (len {} vs {})",
            streamed.len(),
            reference.len()
        );
        assert!(rms < 1e-4, "{label}: RMS diff {rms} exceeds tolerance");
    }

    #[test]
    fn streaming_matches_reference_on_resampled_tone() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-stream-ref");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone44.wav");
        write_sine_wav(&wav);
        let snapshot = mix_snapshot_with_src(&wav.to_string_lossy());
        let mixer = AudioMixer::new(48000, 2);
        let reference = mixer.render_audio(&snapshot, &dir).expect("reference mix");
        let (streamed, stats, max_chunk) = collect_streaming(&mixer, &snapshot, &dir, 4800);
        assert_streaming_close("resampled tone", &streamed, &reference.samples);
        assert!(stats.windows > 1, "must actually window: {}", stats.windows);
        assert!(max_chunk <= 4800 * 2, "chunk bound violated: {max_chunk}");
        assert_eq!(stats.frames_written, streamed.len() as u64);
    }

    // ── Phase 6.1: bounded ffmpeg-pipe fallback (no whole-file decode) ──

    #[test]
    fn ffmpeg_pipe_decodes_wav_bounded_with_continuity() {
        let Some(ffmpeg) = ner_decoder::find_ffmpeg().ok() else { return };
        let _ = ffmpeg;
        let dir = std::env::temp_dir().join("ner-audio-pipe-wav");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("pipe-tone.wav");
        write_wav_stereo(&wav, 48000, 144_000, 440.0, 16000);
        let mixer = AudioMixer::new(48000, 2);
        let mut reader = SourceReader::open_ffmpeg_pipe(&wav).expect("pipe open");
        assert_eq!(reader.sample_rate, 48000);
        assert_eq!(reader.channels, 2);
        let mut collected: Vec<f32> = Vec::new();
        loop {
            let chunk = reader.next_frames(&mixer, 8192).expect("pipe read");
            if chunk.is_empty() {
                break;
            }
            collected.extend_from_slice(&chunk);
        }
        let frames = collected.len() / 2;
        assert!(
            frames.abs_diff(144_000) <= 8,
            "pipe must deliver the whole wav sample-exactly, got {frames} frames"
        );
        // No splice jumps at chunk boundaries: 440 Hz sine at amp ~0.49
        // moves < 0.03/sample/channel.
        let mut max_step = 0.0f32;
        for i in 2..collected.len() {
            max_step = max_step.max((collected[i] - collected[i - 2]).abs());
        }
        assert!(max_step < 0.05, "sample discontinuity {max_step} across pipe chunks");
        let rms = (collected.iter().map(|s| (*s as f64) * (*s as f64)).sum::<f64>()
            / collected.len() as f64)
            .sqrt();
        assert!(rms > 0.3, "tone RMS {rms} too low — pipe produced silence?");
    }

    #[test]
    fn streaming_fallback_decodes_wma_without_whole_file() {
        let _cache_lock = decode_cache_test_lock();
        let Some(ffmpeg) = ner_decoder::find_ffmpeg().ok() else { return };
        let dir = std::env::temp_dir().join("ner-audio-pipe-wma");
        std::fs::create_dir_all(&dir).unwrap();
        let wma = dir.join("tone.wma");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=6:amplitude=0.5",
                "-ac",
                "2",
                "-c:a",
                "wmav2",
            ])
            .arg(&wma)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if !status.map(|s| s.success()).unwrap_or(false) {
            eprintln!("SKIP wma fallback test: this ffmpeg build cannot encode wmav2");
            return;
        }
        // Symphonia cannot probe ASF/WMA: the streaming render must come
        // through the bounded ffmpeg pipe, with no clip failures recorded.
        let mut snapshot = mix_snapshot_with_src(&wma.to_string_lossy());
        snapshot.clips = vec![custom_clip("a1", "a1t", &wma, 0.0, 6000.0, 0.0, &[])];
        let mixer = AudioMixer::new(48000, 2);
        let (streamed, stats, _max_chunk) = collect_streaming(&mixer, &snapshot, &dir, 48_000);
        assert!(
            stats.failures.is_empty(),
            "wma clip must decode via pipe, failures: {:?}",
            stats.failures.iter().map(|f| f.describe()).collect::<Vec<_>>()
        );
        let frames = stats.frames_written / 2;
        assert!(
            frames.abs_diff(288_000) <= 24_000,
            "6s wma at 48k stereo must yield ~288k frames, got {frames}"
        );
        assert_eq!(stats.frames_written, streamed.len() as u64);
        let second_half = &streamed[streamed.len() / 2..];
        let rms = (second_half.iter().map(|s| (*s as f64) * (*s as f64)).sum::<f64>()
            / second_half.len() as f64)
            .sqrt();
        assert!(rms > 0.2, "second-half RMS {rms} too low — pipe died mid-stream?");
    }

    #[test]
    fn ffmpeg_range_fallback_is_seeked_and_matches_the_full_decode_slice() {
        if ner_decoder::find_ffmpeg().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join("ner-audio-range-fallback");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("long-tone.wav");
        write_wav_stereo(&wav, 48_000, 576_000, 440.0, 16000);
        let full = ner_decoder::decode_audio_via_ffmpeg(&wav).expect("full decode");
        let (range, actual_start_ms) =
            AudioMixer::decode_audio_range_ffmpeg(&wav, 2_000.0, Some(3_500.0))
                .expect("range decode");
        assert_eq!(range.sample_rate, full.sample_rate);
        assert_eq!(range.channels, full.channels);
        let start_frame =
            ((actual_start_ms / 1000.0) * range.sample_rate as f64).round() as usize;
        let frames = range.samples.len() / usize::from(range.channels);
        assert_eq!(start_frame, 96_000, "2 s at 48 kHz");
        assert_eq!(frames, 72_000, "1.5 s at 48 kHz");
        let channels = usize::from(range.channels);
        let expected = &full.data[start_frame * channels..(start_frame + frames) * channels];
        assert_eq!(
            &range.samples,
            expected,
            "seeked ffmpeg samples must match the corresponding full-decode slice"
        );
    }

    #[test]
    fn wma_range_fallback_decodes_the_requested_window() {
        let Some(ffmpeg) = ner_decoder::find_ffmpeg().ok() else {
            return;
        };
        let dir = std::env::temp_dir().join("ner-audio-range-wma");
        std::fs::create_dir_all(&dir).unwrap();
        let wma = dir.join("long-tone.wma");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=6:amplitude=0.5",
                "-ac",
                "2",
                "-c:a",
                "wmav2",
            ])
            .arg(&wma)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if !status.map(|s| s.success()).unwrap_or(false) {
            return;
        }
        // Symphonia does not implement ASF/WMA, so this must use the FFmpeg
        // fallback. Ask for one second in the middle of the file.
        let mixer = AudioMixer::new(48_000, 2);
        let (range, actual_start_ms) =
            mixer
                .decode_audio_range(&wma, 2_000.0, Some(3_000.0))
                .expect("WMA range decode");
        assert_eq!(range.sample_rate, 48_000);
        assert_eq!(range.channels, 2);
        assert!(
            (actual_start_ms - 2_000.0).abs() < 30.0,
            "range must start at the requested source time, got {actual_start_ms}"
        );
        let frames = range.samples.len() / 2;
        assert!(
            frames.abs_diff(48_000) <= 2_048,
            "one second at 48 kHz, got {frames} frames"
        );
        let rms = (range.samples.iter().map(|s| (*s as f64) * (*s as f64)).sum::<f64>()
            / range.samples.len().max(1) as f64)
            .sqrt();
        assert!(rms > 0.05, "range fallback produced silence (rms {rms})");
    }

    /// Stage 4 explicitly names AC-3: a codec Symphonia cannot decode, forced
    /// through the FFmpeg path, must still seek to the requested source time
    /// and decode the requested duration without whole-file cost.
    #[test]
    fn ac3_range_fallback_is_seeked_and_audible() {
        let Some(ffmpeg) = ner_decoder::find_ffmpeg().ok() else {
            return;
        };
        let dir = std::env::temp_dir().join("ner-audio-range-ac3");
        std::fs::create_dir_all(&dir).unwrap();
        let ac3 = dir.join("long-tone.ac3");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=6:amplitude=0.5",
                "-ac",
                "2",
                "-c:a",
                "ac3",
                "-b:a",
                "192k",
            ])
            .arg(&ac3)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if !status.map(|s| s.success()).unwrap_or(false) {
            return;
        }
        // Symphonia does not implement AC-3, so this must take the FFmpeg
        // range fallback. Ask for one second in the middle of the file.
        let mixer = AudioMixer::new(48_000, 2);
        let (range, actual_start_ms) = mixer
            .decode_audio_range(&ac3, 2_000.0, Some(3_000.0))
            .expect("AC-3 range decode");
        assert_eq!(range.sample_rate, 48_000);
        assert_eq!(range.channels, 2);
        assert!(
            (actual_start_ms - 2_000.0).abs() < 40.0,
            "range must start at the requested source time, got {actual_start_ms}"
        );
        let frames = range.samples.len() / 2;
        assert!(
            frames.abs_diff(48_000) <= 2_048,
            "one second at 48 kHz, got {frames} frames"
        );
        let rms = (range.samples.iter().map(|s| (*s as f64) * (*s as f64)).sum::<f64>()
            / range.samples.len().max(1) as f64)
            .sqrt();
        assert!(rms > 0.05, "range fallback produced silence (rms {rms})");
    }

    #[test]
    fn adaptive_audio_window_shrinks_under_pressure() {
        use ner_protocol::resource_pressure::ResourcePressureTier;
        assert_eq!(
            adaptive_audio_window_frames(ResourcePressureTier::Normal),
            AUDIO_EXPORT_WINDOW_FRAMES
        );
        assert_eq!(
            adaptive_audio_window_frames(ResourcePressureTier::Elevated),
            AUDIO_EXPORT_WINDOW_FRAMES / 2
        );
        assert_eq!(
            adaptive_audio_window_frames(ResourcePressureTier::Critical),
            AUDIO_EXPORT_WINDOW_FRAMES / 4
        );
    }

    #[test]
    fn unsupported_audio_source_fails_explicitly() {
        let dir = std::env::temp_dir().join("ner-audio-unsupported");
        std::fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("not-audio.bin");
        std::fs::write(&junk, b"this is not an audio file at all").unwrap();
        let mixer = AudioMixer::new(48000, 2);
        let err = match SourceReader::open(&mixer, &junk) {
            Ok(_) => panic!("unsupported source must fail closed, not open silently"),
            Err(e) => e.to_string(),
        };
        assert!(
            err.contains("bounded streaming mode"),
            "unsupported source must fail closed with a named error, got: {err}"
        );
    }

    #[test]
    fn streaming_long_tone_stays_continuous_across_windows() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-stream-long");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone12.wav");
        write_wav_stereo(&wav, 48000, 576_000, 440.0, 16000);
        let mut snapshot = mix_snapshot_with_src(&wav.to_string_lossy());
        snapshot.clips = vec![custom_clip("a1", "a1t", &wav, 0.0, 12000.0, 0.0, &[])];
        let mixer = AudioMixer::new(48000, 2);
        let reference = mixer.render_audio(&snapshot, &dir).expect("reference mix");
        let (streamed, stats, _max_chunk) = collect_streaming(&mixer, &snapshot, &dir, 48_000);
        assert!(stats.windows >= 12, "must cross many windows: {}", stats.windows);
        assert_streaming_close("12s tone", &streamed, &reference.samples);
        let mut max_step = 0.0f32;
        for i in 2..streamed.len() {
            max_step = max_step.max((streamed[i] - streamed[i - 2]).abs());
        }
        assert!(
            max_step < 0.05,
            "window-boundary discontinuity {max_step} in long streaming mix"
        );
    }

    fn custom_clip(
        id: &str,
        track: &str,
        src: &Path,
        from: f64,
        to: f64,
        trim_from: f64,
        extra_details: &[(&str, serde_json::Value)],
    ) -> ner_protocol::snapshot::ExportClip {
        use ner_protocol::snapshot::{ExportClip, TimeRange};
        let mut details = std::collections::HashMap::new();
        details.insert(
            "src".to_string(),
            serde_json::Value::String(src.to_string_lossy().into_owned()),
        );
        for (k, v) in extra_details {
            details.insert(k.to_string(), v.clone());
        }
        ExportClip {
            id: id.into(),
            clip_type: "audio".into(),
            track_id: track.into(),
            name: id.into(),
            display: TimeRange { from, to },
            trim: TimeRange {
                from: trim_from,
                to: trim_from + (to - from),
            },
            transform: Default::default(),
            details,
            applied_effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: Some(false),
            merged_clip_data: None,
        }
    }

    fn track(id: &str, order: u32) -> ner_protocol::snapshot::ExportTrack {
        use ner_protocol::snapshot::ExportTrack;
        ExportTrack {
            id: id.into(),
            track_type: "audio".into(),
            group: String::new(),
            name: id.into(),
            order,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            format: None,
            solo: false,
            effects: vec![],
        }
    }

    #[test]
    fn streaming_matches_reference_multitrack_fades_trim_and_rate() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-stream-multi");
        std::fs::create_dir_all(&dir).unwrap();
        let wav_a = dir.join("a48.wav");
        let wav_b = dir.join("b48.wav");
        // Native-rate (48k) fixtures: no resample leg, so equality must be
        // essentially exact — this isolates trim/rate/fade/volume mixing.
        write_wav_stereo(&wav_a, 48000, 24000, 440.0, 9000);
        write_wav_stereo(&wav_b, 48000, 24000, 660.0, 7000);
        let mut snapshot = mix_snapshot_with_src(&wav_a.to_string_lossy());
        snapshot.tracks = vec![track("a1t", 0), track("a2t", 1)];
        snapshot.clips = vec![
            custom_clip(
                "a1",
                "a1t",
                &wav_a,
                0.0,
                500.0,
                100.0,
                &[
                    ("fadeInMs", serde_json::json!(80.0)),
                    ("fadeOutMs", serde_json::json!(80.0)),
                    ("volume", serde_json::json!(0.5)),
                ],
            ),
            custom_clip(
                "a2",
                "a2t",
                &wav_b,
                250.0,
                750.0,
                0.0,
                &[("playbackRate", serde_json::json!(0.5))],
            ),
        ];
        snapshot.duration_ms = 750.0;
        let mixer = AudioMixer::new(48000, 2);
        let reference = mixer.render_audio(&snapshot, &dir).expect("reference mix");
        let (streamed, stats, max_chunk) = collect_streaming(&mixer, &snapshot, &dir, 4096);
        assert_streaming_close("multitrack fades/trim/rate", &streamed, &reference.samples);
        assert!(stats.windows > 1);
        assert!(max_chunk <= 4096 * 2, "chunk bound violated: {max_chunk}");
        let _ = stats;
    }

    #[test]
    fn streaming_long_timeline_stays_bounded() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-stream-long");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("long.wav");
        // 30 s stereo 48k in the file; clip displays the middle 20 s after
        // a 5 s trim — streamed peak must stay window-bound, not timeline.
        write_wav_stereo(&wav, 48000, 48000 * 30, 220.0, 8000);
        let mut snapshot = mix_snapshot_with_src(&wav.to_string_lossy());
        snapshot.clips = vec![custom_clip("a1", "a1t", &wav, 0.0, 20000.0, 5000.0, &[])];
        snapshot.duration_ms = 20000.0;
        let mixer = AudioMixer::new(48000, 2);
        let (streamed, stats, max_chunk) = collect_streaming(&mixer, &snapshot, &dir, 48000);
        assert!(stats.windows >= 19, "20 s at 1 s windows: got {}", stats.windows);
        assert!(
            max_chunk <= 48000 * 2,
            "retained chunk {max_chunk} exceeds window bound"
        );
        let expected = (20000.0f64 / 1000.0 * 48000.0 * 2.0) as usize;
        assert!(
            streamed.len().abs_diff(expected) <= 4096,
            "streamed {} vs expected ~{expected}",
            streamed.len()
        );
        let reference = mixer.render_audio(&snapshot, &dir).expect("reference mix");
        assert_streaming_close("long timeline", &streamed, &reference.samples);
    }

    /// Stereo wav with DIFFERENT content per channel (L=440 Hz @12000,
    /// R=880 Hz @6000) so a mono downmix is observably the mean, not a
    /// copy of either channel.
    fn write_wav_stereo_distinct(path: &Path, rate: u32, frames: usize) {
        let mut data = Vec::with_capacity(44 + frames * 4);
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&((36 + frames * 4) as u32).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");
        data.extend_from_slice(&16u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&2u16.to_le_bytes());
        data.extend_from_slice(&rate.to_le_bytes());
        data.extend_from_slice(&(rate * 4).to_le_bytes());
        data.extend_from_slice(&4u16.to_le_bytes());
        data.extend_from_slice(&16u16.to_le_bytes());
        data.extend_from_slice(b"data");
        data.extend_from_slice(&(frames as u32 * 4).to_le_bytes());
        for i in 0..frames {
            let t = i as f64 / rate as f64;
            let l = ((t * 440.0 * 2.0 * std::f64::consts::PI).sin() * 12000.0) as i16;
            let r = ((t * 880.0 * 2.0 * std::f64::consts::PI).sin() * 6000.0) as i16;
            data.extend_from_slice(&l.to_le_bytes());
            data.extend_from_slice(&r.to_le_bytes());
        }
        std::fs::write(path, data).unwrap();
    }

    #[test]
    fn mono_export_downmixes_stereo_without_corrupting_duration() {
        // P0-5: mono targets must carry ONE sample per frame (the L/R
        // mean). The old code interleaved stereo pairs and declared
        // channels=1 — garbled half-speed audio at the wrong length.
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-mono-downmix");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("distinct.wav");
        write_wav_stereo_distinct(&wav, 48000, 24000);
        let snapshot = mix_snapshot_with_src(&wav.to_string_lossy());

        let stereo = AudioMixer::new(48000, 2)
            .render_audio(&snapshot, &dir)
            .expect("stereo reference mix");
        assert_eq!(stereo.channels, 2);

        let mono_mixer = AudioMixer::new(48000, 1);
        let mono = mono_mixer.render_audio(&snapshot, &dir).expect("mono mix");
        assert_eq!(mono.channels, 1);
        assert_eq!(
            mono.samples.len() * 2,
            stereo.samples.len(),
            "mono must carry exactly one sample per frame"
        );
        assert!((mono.duration_secs - stereo.duration_secs).abs() < 1e-9);
        for i in 0..mono.samples.len() {
            let expected = (stereo.samples[i * 2] + stereo.samples[i * 2 + 1]) * 0.5;
            let diff = (mono.samples[i] - expected).abs();
            assert!(
                diff < 1e-4,
                "frame {i}: mono {} != L/R mean {expected}",
                mono.samples[i]
            );
        }

        // Streaming mono must match the whole-buffer mono mix.
        let (streamed, _stats, max_chunk) =
            collect_streaming(&mono_mixer, &snapshot, &dir, 4096);
        assert_streaming_close("mono streaming", &streamed, &mono.samples);
        assert!(max_chunk <= 4096, "mono chunk bound violated: {max_chunk}");
    }

    #[test]
    fn au3_missing_audio_asset_is_failure_naming_the_clip() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-au3-missing");
        std::fs::create_dir_all(&dir).unwrap();
        let snapshot = mix_snapshot_with_src("/nonexistent-definitely-missing/rs3.wav");
        let mixer = AudioMixer::new(48000, 2);

        let mixed = mixer
            .render_audio(&snapshot, &dir)
            .expect("whole-buffer render returns with failures recorded");
        assert_eq!(mixed.failures.len(), 1, "missing audio asset must be a failure");
        assert_eq!(mixed.failures[0].clip_id, "a1");
        assert!(mixed.failures[0].describe().contains("a1"));
        assert!(mixed.warnings.is_empty());

        let (_streamed, stats, _max) = collect_streaming(&mixer, &snapshot, &dir, 4096);
        assert_eq!(stats.failures.len(), 1, "streaming path must report the same failure");
        assert_eq!(stats.failures[0].clip_id, "a1");
    }

    #[test]
    fn au3_undecodable_audio_asset_is_failure_naming_the_clip() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-au3-garbage");
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.wav");
        std::fs::write(&bad, b"this is not an audio file").unwrap();
        let snapshot = mix_snapshot_with_src(&bad.to_string_lossy());
        let mixer = AudioMixer::new(48000, 2);

        let mixed = mixer
            .render_audio(&snapshot, &dir)
            .expect("whole-buffer render returns with failures recorded");
        assert_eq!(mixed.failures.len(), 1, "undecodable asset must be a failure");
        assert_eq!(mixed.failures[0].clip_id, "a1");
        assert!(
            mixed.failures[0].reason.contains("decode"),
            "reason must name the decode failure: {}",
            mixed.failures[0].reason
        );

        let (_streamed, stats, _max) = collect_streaming(&mixer, &snapshot, &dir, 4096);
        assert_eq!(stats.failures.len(), 1);
        assert_eq!(stats.failures[0].clip_id, "a1");
    }

    #[test]
    fn au3_missing_video_embedded_audio_is_named_warning_not_failure() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-au3-video");
        std::fs::create_dir_all(&dir).unwrap();
        let mut snapshot = mix_snapshot_with_src("/nonexistent-definitely-missing/rs3.mp4");
        snapshot.clips[0].clip_type = "video".to_string();
        let mixer = AudioMixer::new(48000, 2);

        let mixed = mixer
            .render_audio(&snapshot, &dir)
            .expect("video-embedded gap must not fail the mix");
        assert!(mixed.failures.is_empty(), "video-embedded gap is a warning, not a failure");
        assert_eq!(mixed.warnings.len(), 1);
        assert_eq!(mixed.warnings[0].clip_id, "a1");

        let (_streamed, stats, _max) = collect_streaming(&mixer, &snapshot, &dir, 4096);
        assert!(stats.failures.is_empty());
        assert_eq!(stats.warnings.len(), 1);
        assert_eq!(stats.warnings[0].clip_id, "a1");
    }

    #[test]
    fn streaming_cancellation_between_windows() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-stream-cancel");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        write_sine_wav(&wav);
        let snapshot = mix_snapshot_with_src(&wav.to_string_lossy());
        let mixer = AudioMixer::new(48000, 2);
        let emitted = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = std::sync::Arc::clone(&emitted);
        let err = mixer
            .render_audio_streaming(
                &snapshot,
                &dir,
                None,
                4800,
                &move || counter.load(std::sync::atomic::Ordering::Relaxed) >= 2,
                &mut |_chunk: &[f32]| {
                    emitted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    Ok(())
                },
            )
            .expect_err("cancellation must abort");
        assert!(format!("{err:#}").contains("cancelled"), "got: {err:#}");
        assert_eq!(emitted.load(std::sync::atomic::Ordering::Relaxed), 2);
    }

    #[test]
    fn streaming_export_range_matches_reference_slice() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-stream-range");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        write_sine_wav(&wav);
        let snapshot = mix_snapshot_with_src(&wav.to_string_lossy());
        let mixer = AudioMixer::new(48000, 2);
        let reference = mixer.render_audio(&snapshot, &dir).expect("reference mix");
        // Reference slicing math (mirrors runtime slice_audio_to_window).
        let (sf, ef, fps) = (5u64, 10u64, 30u32);
        let rate = 48000.0f64;
        let start_idx = ((sf as f64 / fps as f64) * rate) as usize * 2;
        let end_ms = (ef.max(sf.max(1)) as f64 / fps as f64) * 1000.0;
        let end_idx = (((end_ms / 1000.0) * rate) as usize * 2).min(reference.samples.len());
        let mut streamed: Vec<f32> = Vec::new();
        mixer
            .render_audio_streaming(
                &snapshot,
                &dir,
                Some((sf, ef, fps, 1)),
                4096,
                &|| false,
                &mut |chunk: &[f32]| {
                    streamed.extend_from_slice(chunk);
                    Ok(())
                },
            )
            .expect("streaming range render");
        let expect_len = end_idx.saturating_sub(start_idx.min(end_idx));
        assert_eq!(streamed.len(), expect_len, "range length must match slice math");
        assert_streaming_close(
            "export range",
            &streamed,
            &reference.samples[start_idx.min(end_idx)..end_idx],
        );
    }

    /// F-08: export must apply static clip pan (details.pan) exactly like
    /// preview (`audio_session::render_clip` → `apply_pan` after volume).
    /// Constant-power law: pan −1 ⇒ L×1/R×0, pan +1 ⇒ L×0/R×1, pan 0 ⇒ identity.
    #[test]
    fn export_applies_clip_pan_like_preview_f08() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-pan-f08");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        write_sine_wav(&wav);
        let src = wav.to_string_lossy().into_owned();
        let mixer = AudioMixer::new(48000, 2);
        let render = |pan: Option<f64>| {
            let mut snap = mix_snapshot_with_src(&src);
            if let Some(p) = pan {
                snap.clips[0]
                    .details
                    .insert("pan".into(), serde_json::json!(p));
            }
            mixer.render_audio(&snap, &dir).expect("render")
        };
        let chan_peak = |mixed: &MixedAudio, ch: usize| -> f32 {
            mixed
                .samples
                .iter()
                .skip(ch)
                .step_by(2)
                .fold(0.0f32, |m, s| m.max(s.abs()))
        };
        let center = render(None);
        let cl = chan_peak(&center, 0);
        let cr = chan_peak(&center, 1);
        assert!(cl > 0.1 && cr > 0.1, "center render audible both channels");

        let left = render(Some(-1.0));
        assert!(chan_peak(&left, 1) < 1e-6, "hard-left pan silences R in export");
        assert!(
            (chan_peak(&left, 0) - cl).abs() < cl * 0.02 + 1e-6,
            "hard-left keeps L at unity"
        );

        let right = render(Some(1.0));
        assert!(chan_peak(&right, 0) < 1e-6, "hard-right pan silences L in export");
        assert!(
            (chan_peak(&right, 1) - cr).abs() < cr * 0.02 + 1e-6,
            "hard-right keeps R at unity"
        );

        // Streaming path (ClipVoice) must pan identically.
        let mut snap = mix_snapshot_with_src(&src);
        snap.clips[0]
            .details
            .insert("pan".into(), serde_json::json!(-1.0));
        let mut streamed: Vec<f32> = Vec::new();
        mixer
            .render_audio_streaming(
                &snap,
                &dir,
                None,
                4096,
                &|| false,
                &mut |chunk: &[f32]| {
                    streamed.extend_from_slice(chunk);
                    Ok(())
                },
            )
            .expect("streaming render");
        let streamed_peak_r = streamed
            .iter()
            .skip(1)
            .step_by(2)
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(streamed_peak_r < 1e-6, "streaming export path pans too");
    }

    fn write_stereo_pcm16_wav(path: &Path, rate: u32, interleaved: &[f32]) {
        let frames = interleaved.len() / 2;
        let mut data = Vec::with_capacity(44 + frames * 4);
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&((36 + frames * 4) as u32).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");
        data.extend_from_slice(&16u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&2u16.to_le_bytes());
        data.extend_from_slice(&rate.to_le_bytes());
        data.extend_from_slice(&(rate * 4).to_le_bytes());
        data.extend_from_slice(&4u16.to_le_bytes());
        data.extend_from_slice(&16u16.to_le_bytes());
        data.extend_from_slice(b"data");
        data.extend_from_slice(&(frames as u32 * 4).to_le_bytes());
        for &s in interleaved {
            let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            data.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(path, data).unwrap();
    }

    #[test]
    fn streaming_export_matches_offline_master_limiter_across_chunk_sizes() {
        let dir = std::env::temp_dir().join(format!(
            "ner_audio_streaming_limiter_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let src_path = dir.join("hot_stream.wav");
        let src = src_path.to_string_lossy().to_string();
        // 0.5 s @ 48 kHz, 0.8-amp 997 Hz sine; with master_volume = 4.0 => 3.2 linear pre-limiter.
        let frames = 24_000usize;
        let mut raw = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let t = i as f32 / 48_000.0;
            let s = 0.8 * (2.0 * std::f32::consts::PI * 997.0 * t).sin();
            raw.push(s);
            raw.push(s);
        }
        write_stereo_pcm16_wav(&src_path, 48_000, &raw);

        let mut snap = mix_snapshot_with_src(&src);
        snap.duration_ms = 500.0;
        snap.clips[0].display.to = 500.0;
        snap.clips[0].trim.to = 500.0;
        snap.master_volume = 4.0;

        let mixer = AudioMixer::new(48_000, 2);
        let offline = mixer.render_audio(&snap, &dir).expect("offline render");

        let to_planar = |inter: &[f32]| -> Vec<Vec<f32>> {
            let n = inter.len() / 2;
            let mut l = Vec::with_capacity(n);
            let mut r = Vec::with_capacity(n);
            for c in inter.chunks_exact(2) {
                l.push(c[0]);
                r.push(c[1]);
            }
            vec![l, r]
        };
        let offline_tp = crate::analysis::loudness::true_peak(&to_planar(&offline.samples));
        assert!(
            offline_tp.peak_dbtp <= -1.0 + 1e-3,
            "offline true peak {:.3} dBTP exceeded -1.0 dBTP",
            offline_tp.peak_dbtp
        );

        for &chunk_frames in &[17usize, 63, 64, 65, 127, 1000, 4096] {
            let mut streamed = Vec::with_capacity(offline.samples.len());
            let stats = mixer
                .render_audio_streaming(
                    &snap,
                    &dir,
                    None,
                    chunk_frames,
                    &|| false,
                    &mut |chunk: &[f32]| {
                        streamed.extend_from_slice(chunk);
                        Ok(())
                    },
                )
                .expect("streaming render");
            assert_eq!(
                stats.frames_written as usize,
                offline.samples.len(),
                "frames_written mismatch for chunk_frames={chunk_frames}"
            );
            assert_eq!(
                streamed.len(),
                offline.samples.len(),
                "sample count mismatch for chunk_frames={chunk_frames}"
            );
            let max_diff = streamed
                .iter()
                .zip(offline.samples.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max);
            assert_eq!(
                max_diff, 0.0,
                "streaming vs offline diverged for chunk_frames={chunk_frames}: max_diff={max_diff}"
            );
            let streamed_tp = crate::analysis::loudness::true_peak(&to_planar(&streamed));
            assert!(
                streamed_tp.peak_dbtp <= -1.0 + 1e-3,
                "streaming true peak {:.3} dBTP exceeded -1.0 dBTP for chunk_frames={chunk_frames}",
                streamed_tp.peak_dbtp
            );
            assert!(
                (streamed_tp.peak_dbtp - offline_tp.peak_dbtp).abs() < 1e-6,
                "streaming vs offline true peak differed for chunk_frames={chunk_frames}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn streaming_export_channel_linking_and_short_tail_flush() {
        let dir = std::env::temp_dir().join(format!(
            "ner_audio_streaming_link_short_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        // 1. Asymmetric stereo: L hot (0.95), R quiet (0.2), master_volume = 2.0.
        let src_path = dir.join("asym.wav");
        let src = src_path.to_string_lossy().to_string();
        let frames = 4800usize;
        let mut raw = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let t = i as f32 / 48_000.0;
            let phase = (2.0 * std::f32::consts::PI * 500.0 * t).sin();
            raw.push(0.95 * phase);
            raw.push(0.20 * phase);
        }
        write_stereo_pcm16_wav(&src_path, 48_000, &raw);

        let mut snap = mix_snapshot_with_src(&src);
        snap.duration_ms = 100.0;
        snap.clips[0].display.to = 100.0;
        snap.clips[0].trim.to = 100.0;
        snap.master_volume = 2.0;

        let mixer = AudioMixer::new(48_000, 2);
        let offline = mixer.render_audio(&snap, &dir).expect("offline asym");
        let mut streamed = Vec::with_capacity(offline.samples.len());
        mixer
            .render_audio_streaming(
                &snap,
                &dir,
                None,
                53,
                &|| false,
                &mut |chunk: &[f32]| {
                    streamed.extend_from_slice(chunk);
                    Ok(())
                },
            )
            .expect("streaming asym");
        assert_eq!(streamed, offline.samples);

        // Verify channel linking preserved the 0.20 / 0.95 L-R ratio at peak.
        let peak_l = streamed.iter().step_by(2).fold(0.0f32, |m, s| m.max(s.abs()));
        let peak_r = streamed.iter().skip(1).step_by(2).fold(0.0f32, |m, s| m.max(s.abs()));
        let ratio = peak_r / peak_l.max(1e-6);
        assert!(
            (ratio - (0.20 / 0.95)).abs() < 1e-3,
            "channel linking distorted stereo ratio: got {ratio}"
        );

        // 2. Very short clip (< 64-frame lookahead): 30 frames with chunk_frames = 13.
        let short_path = dir.join("short30.wav");
        let short_src = short_path.to_string_lossy().to_string();
        let mut short_raw = Vec::with_capacity(60);
        for i in 0..30 {
            let s = 0.9 * (i as f32 * 0.2).sin();
            short_raw.push(s);
            short_raw.push(s);
        }
        write_stereo_pcm16_wav(&short_path, 48_000, &short_raw);
        let mut short_snap = mix_snapshot_with_src(&short_src);
        let short_ms = 30.0 / 48.0; // 30 frames @ 48 kHz = 0.625 ms
        short_snap.duration_ms = short_ms;
        short_snap.clips[0].display.to = short_ms;
        short_snap.clips[0].trim.to = short_ms;
        short_snap.master_volume = 2.0;

        let short_offline = mixer.render_audio(&short_snap, &dir).expect("offline short");
        let mut short_streamed = Vec::with_capacity(short_offline.samples.len());
        mixer
            .render_audio_streaming(
                &short_snap,
                &dir,
                None,
                13,
                &|| false,
                &mut |chunk: &[f32]| {
                    short_streamed.extend_from_slice(chunk);
                    Ok(())
                },
            )
            .expect("streaming short");
        assert_eq!(short_streamed.len(), short_offline.samples.len());
        assert_eq!(short_streamed, short_offline.samples);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn streaming_export_range_beyond_audio_clips_pads_silence_to_video_duration() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join(format!(
            "ner_audio_stream_range_pad_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        write_sine_wav(&wav); // 0.5 s = 15 frames @ 30fps
        let snapshot = mix_snapshot_with_src(&wav.to_string_lossy());
        let mixer = AudioMixer::new(48000, 2);

        // Export range [30..60) frames (1.0s..2.0s @ 30fps) — entirely after the 0.5s audio clip.
        let mut streamed = Vec::new();
        let stats = mixer
            .render_audio_streaming(
                &snapshot,
                &dir,
                Some((30, 60, 30, 1)),
                4096,
                &|| false,
                &mut |chunk: &[f32]| {
                    streamed.extend_from_slice(chunk);
                    Ok(())
                },
            )
            .expect("streaming range beyond audio clip");
        // Must emit exact 1.0s stereo (48_000 * 2 = 96_000 samples) of silence.
        assert_eq!(stats.frames_written, 96_000);
        assert_eq!(streamed.len(), 96_000);
        assert!(streamed.iter().all(|&s| s == 0.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn streaming_export_range_boundary_matrix() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join(format!(
            "ner_audio_stream_boundary_matrix_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone48k.wav");
        // 0.5 s @ 48 kHz = 24,000 stereo frames = 48,000 samples (exact 15 frames @ 30fps).
        let mut raw = Vec::with_capacity(48_000);
        for i in 0..24_000usize {
            let s = 0.4 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin();
            raw.push(s);
            raw.push(s);
        }
        write_stereo_pcm16_wav(&wav, 48_000, &raw);
        let base_snap = mix_snapshot_with_src(&wav.to_string_lossy());
        let mixer = AudioMixer::new(48_000, 2);
        let reference = mixer.render_audio(&base_snap, &dir).expect("reference");
        assert_eq!(reference.samples.len(), 48_000);

        let run_case = |snap: &ExportSnapshot, sf: u64, ef: u64| -> Vec<f32> {
            let mut out = Vec::new();
            let stats = mixer
                .render_audio_streaming(
                    snap,
                    &dir,
                    Some((sf, ef, 30, 1)),
                    4096,
                    &|| false,
                    &mut |chunk: &[f32]| {
                        out.extend_from_slice(chunk);
                        Ok(())
                    },
                )
                .expect("streaming boundary case");
            assert_eq!(stats.frames_written as usize, out.len());
            out
        };

        // 1. Audio ending before export In: [30..60) => 96,000 silent samples.
        let c1 = run_case(&base_snap, 30, 60);
        assert_eq!(c1.len(), 96_000);
        assert!(c1.iter().all(|&s| s == 0.0));

        // 2. Audio ending between export In and Out: [5..45) => 128,000 samples
        //    (first 32,000 match reference[16_000..48_000], remaining 96,000 are 0.0).
        let c2 = run_case(&base_snap, 5, 45);
        assert_eq!(c2.len(), 128_000);
        assert_eq!(&c2[..32_000], &reference.samples[16_000..48_000]);
        assert!(c2[32_000..].iter().all(|&s| s == 0.0));

        // 3. No audio clips: empty clips => 0 samples, Ok.
        let mut no_audio_snap = base_snap.clone();
        no_audio_snap.clips.clear();
        let c3 = run_case(&no_audio_snap, 0, 30);
        assert_eq!(c3.len(), 0);

        // 4. Export ending exactly at the last audio frame: [0..15) => 48,000 samples.
        let c4 = run_case(&base_snap, 0, 15);
        assert_eq!(c4.len(), 48_000);
        assert_eq!(c4, reference.samples);

        // 5. Export ending one frame beyond the last audio frame: [0..16) => 51,200 samples.
        let c5 = run_case(&base_snap, 0, 16);
        assert_eq!(c5.len(), 51_200);
        assert_eq!(&c5[..48_000], &reference.samples[..]);
        assert!(c5[48_000..].iter().all(|&s| s == 0.0));

        // 6. Audio shorter than video: audio 0.5s + video 2.0s, export [0..60) => 192,000 samples.
        let mut av_snap = base_snap.clone();
        let mut vid_clip = base_snap.clips[0].clone();
        vid_clip.id = "v1".into();
        vid_clip.clip_type = "video".into();
        vid_clip.details.remove("src");
        vid_clip.display.to = 2000.0;
        vid_clip.trim.to = 2000.0;
        av_snap.duration_ms = 2000.0;
        av_snap.end_frame = 60;
        av_snap.total_frames = 60;
        av_snap.clips.push(vid_clip);
        let c6 = run_case(&av_snap, 0, 60);
        assert_eq!(c6.len(), 192_000);
        assert_eq!(&c6[..48_000], &reference.samples[..]);
        assert!(c6[48_000..].iter().all(|&s| s == 0.0));

        // 7. Export range entirely beyond the last audio clip: [20..50) => 96,000 silent samples.
        let c7 = run_case(&base_snap, 20, 50);
        assert_eq!(c7.len(), 96_000);
        assert!(c7.iter().all(|&s| s == 0.0));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
pub(crate) fn global_audio_cache_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod decoded_cache_accounting_tests {
    use super::*;
    use ner_protocol::resource_pressure::{
        aggregate_memory_snapshot, set_memory_ceilings, ResourcePressureTier,
        DEFAULT_HARD_CEILING_BYTES, DEFAULT_SOFT_CEILING_BYTES,
    };
    use std::sync::MutexGuard;

    /// Serializes tests that assert on the process-global audio cache or
    /// on global pressure counters. Shared with `mod tests`.
    fn serial_lock() -> MutexGuard<'static, ()> {
        crate::global_audio_cache_test_lock()
    }

    fn fingerprint() -> (SystemTime, u64) {
        (SystemTime::UNIX_EPOCH, 1)
    }

    fn path(name: &str) -> PathBuf {
        PathBuf::from(format!("test://decoded-audio/{name}.wav"))
    }

    /// PCM whose LEN and CAPACITY differ, so capacity-based accounting is
    /// distinguishable from len-based accounting.
    fn decoded(len: usize, capacity: usize) -> DecodedAudioData {
        let mut samples = Vec::with_capacity(capacity);
        samples.resize(len, 0.25);
        DecodedAudioData {
            sample_rate: 48_000,
            channels: 2,
            samples,
            duration_secs: 0.0,
        }
    }

    /// What an entry retains: the cache stores a CLONE, whose allocation is
    /// sized for the elements it holds (a Vec clone does not inherit the
    /// source's spare capacity), so the expectation is derived from the
    /// same operation rather than from the caller's buffer.
    fn retained_of(d: &DecodedAudioData) -> usize {
        d.clone().samples.capacity() * std::mem::size_of::<f32>()
    }

    fn sum_entries(cache: &DecodedAudioCache) -> usize {
        cache
            .entries
            .values()
            .map(|e| e.data.samples.capacity() * std::mem::size_of::<f32>())
            .sum()
    }

    #[test]
    fn empty_cache_accounts_zero() {
        let _lock = serial_lock();
        let cache = DecodedAudioCache::new();
        assert_eq!(cache.retained_bytes(), 0);
        assert_eq!(cache.accounting.get(), 0);
    }

    #[test]
    fn single_allocation_accounts_stored_allocation() {
        let _lock = serial_lock();
        let mut cache = DecodedAudioCache::new();
        let d = decoded(900, 1000);
        assert!(cache.insert_decoded(path("one"), fingerprint(), &d));
        let stored = cache.entries[&path("one")].data.samples.capacity() as u64;
        assert_eq!(cache.retained_bytes(), stored as usize * 4);
        assert_eq!(cache.accounting.get(), stored * 4);
        assert_eq!(
            cache.entries[&path("one")].data.samples,
            d.samples,
            "cached payload matches the decoded samples"
        );
        assert!(stored >= 900, "stored allocation holds every sample");
    }

    #[test]
    fn multiple_sizes_sum_exactly() {
        let _lock = serial_lock();
        let mut cache = DecodedAudioCache::new();
        let mut expected = 0usize;
        for (i, (len, cap)) in [(100usize, 250usize), (10, 10), (777, 800)]
            .into_iter()
            .enumerate()
        {
            let d = decoded(len, cap);
            expected += retained_of(&d);
            assert!(cache.insert_decoded(path(&format!("m{i}")), fingerprint(), &d));
        }
        assert_eq!(cache.retained_bytes(), expected);
        assert_eq!(cache.accounting.get() as usize, expected);
        assert_eq!(cache.retained_bytes(), sum_entries(&cache));
    }

    #[test]
    fn same_key_replacement_counts_latest_once() {
        let _lock = serial_lock();
        let mut cache = DecodedAudioCache::new();
        let d = decoded(100, 1000);
        let expected = retained_of(&d) as u64;
        assert!(cache.insert_decoded(path("k"), fingerprint(), &d));
        assert!(cache.insert_decoded(path("k"), fingerprint(), &d));
        assert_eq!(cache.entries.len(), 1, "same key must not duplicate");
        assert_eq!(cache.retained_bytes() as u64, expected);
        assert_eq!(cache.accounting.get(), expected);
    }

    #[test]
    fn smaller_replacement_shrinks() {
        let _lock = serial_lock();
        let mut cache = DecodedAudioCache::new();
        assert!(cache.insert_decoded(path("k"), fingerprint(), &decoded(300, 300)));
        assert!(cache.insert_decoded(path("k"), fingerprint(), &decoded(100, 100)));
        let expected = retained_of(&decoded(100, 100)) as u64;
        assert_eq!(cache.accounting.get(), expected);
        assert_eq!(cache.retained_bytes() as u64, expected);
    }

    #[test]
    fn larger_replacement_grows() {
        let _lock = serial_lock();
        let mut cache = DecodedAudioCache::new();
        assert!(cache.insert_decoded(path("k"), fingerprint(), &decoded(100, 100)));
        assert!(cache.insert_decoded(path("k"), fingerprint(), &decoded(300, 300)));
        let expected = retained_of(&decoded(300, 300)) as u64;
        assert_eq!(cache.accounting.get(), expected);
        assert_eq!(cache.retained_bytes() as u64, expected);
    }

    #[test]
    fn rejected_admission_preserves_existing() {
        let _lock = serial_lock();
        let cache = Mutex::new(DecodedAudioCache::new());
        let kept = decoded(1000, 1000);
        assert!(cache_decoded_into(
            &cache,
            path("kept"),
            fingerprint(),
            &kept
        ));
        set_memory_ceilings(1, 1);
        let admitted =
            cache_decoded_into(&cache, path("rejected"), fingerprint(), &decoded(500, 500));
        set_memory_ceilings(DEFAULT_SOFT_CEILING_BYTES, DEFAULT_HARD_CEILING_BYTES);
        assert!(!admitted, "admission must reject at a 1-byte ceiling");
        let guard = cache.lock().unwrap();
        assert!(guard.entries.contains_key(&path("kept")));
        assert!(!guard.entries.contains_key(&path("rejected")));
        assert_eq!(guard.retained_bytes() as u64, retained_of(&kept) as u64);
        assert_eq!(guard.accounting.get() as usize, sum_entries(&guard));
    }

    #[test]
    fn lru_eviction_respects_byte_budget() {
        let _lock = serial_lock();
        let mut cache = DecodedAudioCache::new();
        for name in ["a", "b", "c"] {
            assert!(cache.insert_decoded(path(name), fingerprint(), &decoded(500, 500)));
            // Distinct access order: a oldest, c newest.
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        // 3 × 500 f32 = 3 × 2000 bytes = 6000 retained.
        let reclaimed = cache.evict_lru_to(5000);
        assert_eq!(reclaimed, 2000, "one 500-sample frame released");
        assert!(cache.retained_bytes() <= 5000);
        assert!(
            cache.lookup(&path("a"), fingerprint()).is_none(),
            "LRU evicted"
        );
        assert!(
            cache.lookup(&path("c"), fingerprint()).is_some(),
            "newest kept"
        );
        assert_eq!(cache.accounting.get() as usize, sum_entries(&cache));
    }

    #[test]
    fn explicit_invalidation_clears_accounting() {
        let _lock = serial_lock();
        let mut cache = DecodedAudioCache::new();
        assert!(cache.insert_decoded(path("x"), fingerprint(), &decoded(800, 800)));
        cache.clear();
        assert_eq!(cache.retained_bytes(), 0);
        assert_eq!(cache.accounting.get(), 0);
        assert!(cache.entries.is_empty());

        clear_decoded_cache();
        let stats = decoded_cache_stats();
        assert_eq!(stats.entries, 0);
        assert_eq!(stats.bytes, 0);
    }

    #[test]
    fn clear_and_drop_return_accounting_to_zero() {
        let _lock = serial_lock();
        // Hold the real cache lock so no concurrent insert can mutate the
        // global accounting between the measurements below.
        let global = DECODED_AUDIO_CACHE.lock().unwrap();
        let before = aggregate_memory_snapshot().decoded_audio_cache_bytes;
        {
            let mut local = DecodedAudioCache::new();
            assert!(local.insert_decoded(path("d"), fingerprint(), &decoded(800, 800)));
            assert_eq!(local.accounting.get(), 3200);
            assert!(aggregate_memory_snapshot().decoded_audio_cache_bytes >= before + 3200);
        }
        let after = aggregate_memory_snapshot().decoded_audio_cache_bytes;
        drop(global);
        assert_eq!(after, before, "destruction returns the global counter");
    }

    #[test]
    fn consumers_receive_deep_clones_not_shared_allocations() {
        let _lock = serial_lock();
        let mut cache = DecodedAudioCache::new();
        let d = decoded(10, 100);
        assert!(cache.insert_decoded(path("s"), fingerprint(), &d));
        let mut hit = cache.lookup(&path("s"), fingerprint()).expect("hit");
        let cached_ptr = cache.entries[&path("s")].data.samples.as_ptr();
        assert_ne!(hit.samples.as_ptr(), cached_ptr, "lookup must not alias");
        hit.samples[0] = 99.0;
        assert_eq!(
            cache.entries[&path("s")].data.samples[0],
            0.25,
            "consumer mutation must not reach the cache"
        );
        assert_eq!(
            cache.retained_bytes() as u64,
            retained_of(&d) as u64,
            "counted once, not per clone"
        );
    }

    #[test]
    fn concurrent_insert_lookup_and_eviction_reconcile() {
        let _lock = serial_lock();
        let cache = std::sync::Arc::new(Mutex::new(DecodedAudioCache::new()));
        let mut handles = Vec::new();
        for t in 0..4u64 {
            let cache = std::sync::Arc::clone(&cache);
            handles.push(std::thread::spawn(move || {
                for i in 0..40usize {
                    let p = path(&format!("t{t}-{i}"));
                    let mut guard = cache.lock().unwrap();
                    let _ = guard.insert_decoded(p.clone(), fingerprint(), &decoded(50, 60));
                    let _ = guard.lookup(&p, fingerprint());
                    if i % 5 == 0 {
                        let _ = guard.evict_lru_to(900);
                    }
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let guard = cache.lock().unwrap();
        assert_eq!(guard.retained_bytes(), sum_entries(&guard));
        assert_eq!(guard.accounting.get() as usize, sum_entries(&guard));
    }

    #[test]
    fn global_accounting_reconciles_with_entries() {
        let _lock = serial_lock();
        // `decoded_cache_stats` locks the cache itself: call it BEFORE
        // taking the lock below (holding it across the call would
        // self-deadlock on the non-reentrant Mutex).
        let stats = decoded_cache_stats();
        let guard = DECODED_AUDIO_CACHE.lock().unwrap();
        let sum = sum_entries(&guard);
        let snap = aggregate_memory_snapshot();
        assert_eq!(snap.decoded_audio_cache_bytes as usize, sum);
        assert!(snap.total_bytes >= snap.decoded_audio_cache_bytes);
        assert_eq!(stats.bytes, sum);
    }

    fn write_27m_marker_wav(path: &Path) {
        const RATE: u32 = 8_000;
        const MINUTES: usize = 27;
        let frames = RATE as usize * 60 * MINUTES;
        let mut samples = vec![0.0f32; frames];
        for minute in 0..MINUTES {
            let start = minute * 60 * RATE as usize;
            let hz = 200.0 + 20.0 * minute as f64;
            for i in 0..(RATE as usize / 4) {
                let t = i as f64 / RATE as f64;
                samples[start + i] =
                    (2.0 * std::f64::consts::PI * hz * t).sin() as f32 * 0.8;
            }
        }
        let bytes = frames * 2;
        let mut data = Vec::with_capacity(44 + bytes);
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&((36 + bytes) as u32).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");
        data.extend_from_slice(&16u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&RATE.to_le_bytes());
        data.extend_from_slice(&(RATE * 2).to_le_bytes());
        data.extend_from_slice(&2u16.to_le_bytes());
        data.extend_from_slice(&16u16.to_le_bytes());
        data.extend_from_slice(b"data");
        data.extend_from_slice(&(bytes as u32).to_le_bytes());
        for s in samples {
            data.extend_from_slice(&((s * 20_000.0) as i16).to_le_bytes());
        }
        std::fs::write(path, data).unwrap();
    }

    /// Stage 3 cold measurement on the same 27-minute fixture as the Stage 0
    /// session harness: first 10 s window versus the whole-asset envelope.
    /// This measures native decode + envelope work, not webview paint. The
    /// gap between the first-window time and the full-asset time is the
    /// amount the progressive first paint avoids.
    #[test]
    #[ignore = "writes a 27-minute fixture and times cold waveform decode"]
    fn stage3_cold_waveform_timing_27m() {
        let path = std::env::temp_dir().join("ner-audio-stage3-cold-27m.wav");
        write_27m_marker_wav(&path);

        let started = std::time::Instant::now();
        let (first, first_rate, first_start) = crate::analysis::decode_range_to_waveform(
            &path,
            0.0,
            10.0,
            256,
            &|| false,
        )
        .expect("first waveform window");
        let first_ms = started.elapsed().as_secs_f64() * 1000.0;

        let started = std::time::Instant::now();
        let (whole, whole_rate, whole_start) = crate::analysis::decode_range_to_waveform(
            &path,
            0.0,
            27.0 * 60.0,
            256,
            &|| false,
        )
        .expect("whole-asset waveform envelope");
        let whole_ms = started.elapsed().as_secs_f64() * 1000.0;

        eprintln!(
            "STAGE3 first_window_ms={first_ms:.1} whole_asset_ms={whole_ms:.1} \
             speedup={:.1}x first_buckets={} whole_buckets={} whole_bytes={} \
             first_peak={:.3}",
            whole_ms / first_ms.max(0.001),
            first.buckets.len(),
            whole.buckets.len(),
            whole.buckets.len()
                * std::mem::size_of::<crate::analysis::waveform::PeakBucket>(),
            first.buckets.iter().map(|b| b.peak).fold(0.0f32, f32::max)
        );
        assert_eq!(first_rate, 8_000);
        assert_eq!(whole_rate, 8_000);
        assert_eq!(first_start, 0.0);
        assert_eq!(whole_start, 0.0);
        assert_eq!(first.frames, 80_000);
        assert_eq!(whole.frames, 12_960_000);
        // Uniform bucket widths are rounded at 8 kHz/256 Hz (~31 frames), so
        // the whole-asset envelope is at least the nominal resolution; the
        // per-32 s window rounding can add a few percent, never a coarser
        // envelope than requested.
        let nominal = 27 * 60 * 256;
        assert!(whole.buckets.len() >= nominal);
        assert!(whole.buckets.len() < nominal * 11 / 10);
        assert!(first.buckets.iter().map(|b| b.peak).fold(0.0f32, f32::max) > 0.4);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn pressure_tier_targets_scale_and_reclaim_reconciles() {
        let _lock = serial_lock();
        assert_eq!(
            reclaim_target_bytes(ResourcePressureTier::Normal),
            MAX_CACHE_BYTES
        );
        assert_eq!(
            reclaim_target_bytes(ResourcePressureTier::Elevated),
            MAX_CACHE_BYTES / 2
        );
        assert_eq!(
            reclaim_target_bytes(ResourcePressureTier::Critical),
            MAX_CACHE_BYTES / 4
        );

        let mut local = DecodedAudioCache::new();
        for name in ["p", "q", "r"] {
            assert!(local.insert_decoded(path(name), fingerprint(), &decoded(500, 500)));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let reclaimed = local.evict_lru_to(5000);
        assert_eq!(reclaimed, 2000);
        assert!(local.retained_bytes() <= 5000);

        // Global reclaimer path: runs, returns a byte count, and leaves the
        // accounting reconciled with the entries.
        let _ = reclaim_decoded_audio(ResourcePressureTier::Elevated);
        let guard = DECODED_AUDIO_CACHE.lock().unwrap();
        assert_eq!(guard.accounting.get() as usize, sum_entries(&guard));
    }
}
