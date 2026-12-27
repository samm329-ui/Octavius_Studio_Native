use anyhow::{Context, Result};
use ner_encoder::EncodedChunk;
use ner_protocol::messages::ColorRange;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info};

// FFmpeg/ffprobe resolution is centralized in `ner_decoder::resolve_tool`
// (env override, bundled-next-to-exe, filesystem PATH scan, unix paths,
// where/which) so decode, mux and the native app use ONE resolver (Rule A).
pub mod capabilities;
pub mod profiles;
pub mod rate_control;
mod sequence_publication;

pub use sequence_publication::publish_sequence_directory;

pub use profiles::{AudioBitDepth, IncompatibleFormat, MuxProfile};
pub use rate_control::{quality_scale, EncodeOptions, QualityScale, RateControlError};

use ner_protocol::messages::{AudioCodec, Container, Quality, VideoCodec};

pub fn find_ffmpeg() -> Result<String> {
    ner_decoder::find_ffmpeg()
}

pub fn find_ffprobe() -> Result<String> {
    ner_decoder::find_ffprobe()
}

/// Mux rendered frames into a video file.
///
/// Named for the format it historically produced and still produces by default.
/// Every other output is reached by attaching a [`MuxProfile`] with
/// [`Mp4Muxer::with_profile`]; the name is kept because four call sites and a
/// pile of tests use it, and renaming a type to describe one of twenty formats
/// would be worse than a slightly historical name.
pub struct Mp4Muxer {
    width: u32,
    height: u32,
    /// Exact frame rate (EA-02): ffmpeg receives `num/den` (e.g. 24000/1001)
    /// instead of a rounded integer.
    fps_num: u32,
    fps_den: u32,
    color_range: ColorRange,
    /// The resolved export target. Defaults to H.264/AAC in MP4, which is
    /// exactly what this type produced before the profile existed.
    profile: MuxProfile,
    /// D9: sample aspect ratio to signal in the container (`setsar`),
    /// canonicalized; `None` = square (nothing written, historical args).
    pixel_aspect: Option<(u32, u32)>,
}

/// The export target every `Mp4Muxer` starts from: H.264, AAC, MP4, high
/// quality, full-range colour.
///
/// Spelled out once so the default is auditable rather than implicit in four
/// separate `match` arms.
pub fn default_profile() -> MuxProfile {
    MuxProfile::new(
        Container::Mp4,
        VideoCodec::H264,
        AudioCodec::Aac,
        Quality::High,
        ColorRange::Full,
    )
    .expect("the default export profile is legal by construction")
}

/// ProRes 4444 with alpha: what the connector bake hands Premiere and Resolve.
///
/// Video-only on purpose. A `mov_prores` bake is a picture pass, and attaching
/// audio would mean a second mux the bake already does not perform.
pub fn prores_profile() -> MuxProfile {
    MuxProfile::new(
        Container::Mov,
        VideoCodec::Prores4444,
        AudioCodec::None,
        Quality::High,
        ColorRange::Full,
    )
    .expect("the ProRes 4444 profile is legal by construction")
}

fn gcd_u32(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}

/// Where a mux path's audio comes from. `Wav` is muxer-owned temp audio
/// (cleaned up by the muxer); `Raw` is a caller-owned interleaved f32le
/// file written by the streaming audio renderer (PRA-02) — never deleted
/// here, and never loaded into memory.
enum AudioSource {
    Wav(std::path::PathBuf),
    Raw {
        path: std::path::PathBuf,
        sample_rate: u32,
        channels: u16,
    },
}

impl AudioSource {
    fn push_input_args(&self, cmd: &mut Command) {
        match self {
            AudioSource::Wav(path) => {
                cmd.arg("-i").arg(path);
            }
            AudioSource::Raw {
                path,
                sample_rate,
                channels,
            } => {
                cmd.arg("-f")
                    .arg("f32le")
                    .arg("-ar")
                    .arg(sample_rate.to_string())
                    .arg("-ac")
                    .arg(channels.to_string())
                    .arg("-i")
                    .arg(path);
            }
        }
    }

    fn cleanup(&self) {
        if let AudioSource::Wav(path) = self {
            let _ = fs::remove_file(path);
        }
    }
}

/// Maximum wall time for an in-process streaming stdin mux before killing a
/// wedged child process and reclaiming its stderr drain thread.
const STREAM_MUX_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

/// Bounded `Child::wait` for streaming mux finalization: polls `try_wait`
/// until `deadline`, kills and reaps the child on cancellation or timeout,
/// and never blocks indefinitely on a wedged encoder.
fn wait_child_finish(
    child: &mut std::process::Child,
    deadline: std::time::Instant,
    cancelled: impl Fn() -> bool,
) -> Result<std::process::ExitStatus> {
    loop {
        if cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("Muxer finalization cancelled");
        }

        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }

        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("Muxer finalization timed out");
        }

        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Run [`wait_child_finish`] and always join the concurrent stderr drain
/// worker (after the child has exited and been reaped so its stderr pipe
/// reaches EOF). Returns the wait result and captured stderr bytes.
fn wait_and_join_stderr(
    child: &mut std::process::Child,
    stderr_drain: &mut Option<std::thread::JoinHandle<Vec<u8>>>,
    deadline: std::time::Instant,
    cancelled: impl Fn() -> bool,
) -> (Result<std::process::ExitStatus>, Vec<u8>) {
    let result = wait_child_finish(child, deadline, cancelled);
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let stderr = stderr_drain
        .take()
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    (result, stderr)
}

/// Stream `frames` into a spawned child's stdin while draining stderr
/// concurrently, closing stdin before waiting, and killing/reaping on write
/// error or timeout so a chatty or wedged child can never deadlock or leak.
fn run_streaming_stdin_mux(
    cmd: &mut Command,
    frames: &[EncodedChunk],
    label: &str,
    timeout: std::time::Duration,
) -> Result<()> {
    use std::io::{Read, Write};

    cmd.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .with_context(|| format!("Failed to spawn {label}"))?;

    let mut stderr = child.stderr.take();
    let stderr_drain = std::thread::Builder::new()
        .name("ffmpeg-mux-stderr".into())
        .spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut s) = stderr {
                let _ = s.read_to_end(&mut buf);
            }
            buf
        })
        .ok();

    let mut stdin = match child.stdin.take() {
        Some(stdin) => stdin,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(h) = stderr_drain {
                let _ = h.join();
            }
            anyhow::bail!("Failed to open stdin for {label}");
        }
    };

    for frame in frames {
        if let Err(err) = stdin.write_all(&frame.rgba) {
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            let stderr_bytes = stderr_drain
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
            let stderr_text = String::from_utf8_lossy(&stderr_bytes);
            if stderr_text.trim().is_empty() {
                return Err(err)
                    .with_context(|| format!("Failed to write frame to {label} stdin"));
            }
            anyhow::bail!(
                "Failed to write frame to {label} stdin: {err}; stderr: {}",
                stderr_text.trim()
            );
        }
    }

    // Explicitly close the write end so the child observes EOF before wait.
    drop(stdin);

    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let stderr_bytes = stderr_drain
                        .and_then(|h| h.join().ok())
                        .unwrap_or_default();
                    let stderr_text = String::from_utf8_lossy(&stderr_bytes);
                    if stderr_text.trim().is_empty() {
                        anyhow::bail!("{label} timed out after {timeout:?}");
                    }
                    anyhow::bail!(
                        "{label} timed out after {timeout:?}; stderr: {}",
                        stderr_text.trim()
                    );
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stderr_drain {
                    let _ = h.join();
                }
                return Err(err).with_context(|| format!("Failed to wait for {label}"));
            }
        }
    };

    let stderr_bytes = stderr_drain
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    if !status.success() {
        let stderr_text = String::from_utf8_lossy(&stderr_bytes);
        if stderr_text.trim().is_empty() {
            anyhow::bail!("{label} failed with status: {status}");
        }
        anyhow::bail!(
            "{label} failed with status {status}: {}",
            stderr_text.trim()
        );
    }
    Ok(())
}

impl Mp4Muxer {
    pub fn new(width: u32, height: u32, fps: u32) -> Self {
        Self::new_with_frame_rate(width, height, fps.max(1), 1)
    }

    /// Exact-rational frame rate constructor (EA-02). The pair is
    /// canonicalized; invalid input falls back to the legacy 30/1 default
    /// behaviour of `new(.., 0)` callers via `fps.max(1)` upstream.
    pub fn new_with_frame_rate(width: u32, height: u32, fps_num: u32, fps_den: u32) -> Self {
        let (fps_num, fps_den) = ner_protocol::messages::canonical_frame_rate(fps_num, fps_den);
        Self {
            width,
            height,
            fps_num,
            fps_den,
            color_range: ColorRange::Full,
            profile: default_profile(),
            pixel_aspect: None,
        }
    }

    /// D9: signal an anamorphic sample aspect ratio in the container.
    /// Invalid pairs and square (after gcd reduction) clear the setting, so
    /// square exports keep byte-identical historical arguments.
    pub fn with_pixel_aspect(mut self, num: u32, den: u32) -> Self {
        if num == 0 || den == 0 {
            self.pixel_aspect = None;
            return self;
        }
        let g = gcd_u32(num, den);
        let pair = (num / g, den / g);
        self.pixel_aspect = if pair == (1, 1) { None } else { Some(pair) };
        self
    }

    /// ffmpeg `-framerate`/`-r` argument for this muxer: the canonical
    /// rational (`24000/1001`), or a plain integer when the rate is whole —
    /// keeping integer-rate command lines byte-identical to before (EA-02).
    pub fn fps_arg(&self) -> String {
        if self.fps_den == 1 {
            self.fps_num.to_string()
        } else {
            format!("{}/{}", self.fps_num, self.fps_den)
        }
    }

    /// Set the color range for ffmpeg encoding metadata.
    ///
    /// Kept as its own builder method because callers already use it and it is
    /// meaningful on its own; it also updates the attached profile so the two
    /// can never disagree.
    pub fn with_color_range(mut self, range: ColorRange) -> Self {
        self.color_range = range;
        self.profile = self.profile.clone().with_color_range(range);
        self
    }

    /// Choose the output format.
    ///
    /// # Errors
    ///
    /// The illegal-pairing sentence from [`MuxProfile::validate`], which names
    /// both the container and the codec and lists the legal alternatives. A
    /// refusal here happens before a single frame is rendered.
    pub fn try_with_profile(
        self,
        container: Container,
        video: VideoCodec,
        audio: AudioCodec,
        quality: Quality,
    ) -> Result<Self, IncompatibleFormat> {
        let profile = MuxProfile::new(container, video, audio, quality, self.color_range)?;
        Ok(Self { profile, ..self })
    }

    /// Choose the output format from a whole `ExportSettings`.
    pub fn try_with_settings(
        self,
        settings: &ner_protocol::messages::ExportSettings,
    ) -> Result<Self, IncompatibleFormat> {
        let profile = MuxProfile::from_settings(settings)?;
        Ok(Self {
            color_range: settings.color_range,
            profile,
            ..self
        })
    }

    /// Build the muxer from the canonical configuration. This is the only
    /// production path for the new workspace: every setting is translated
    /// here, and an unsupported option is refused before ffmpeg is spawned.
    pub fn try_with_config(
        self,
        config: &ner_protocol::export_config::ExportConfiguration,
    ) -> Result<Self> {
        config.validate().context("invalid export configuration")?;
        if !config.video.enabled {
            anyhow::bail!("audio-only export is not supported by this pipeline");
        }
        let audio = if config.audio.enabled {
            config.audio.codec
        } else {
            AudioCodec::None
        };
        let mut profile = MuxProfile::new(
            config.container,
            config.video.codec,
            audio,
            Quality::High,
            ColorRange::Full,
        )?;
        let options = EncodeOptions {
            rate_control: Some(config.video.rate_control),
            target_bitrate_kbps: config.video.target_bitrate_kbps,
            max_bitrate_kbps: config.video.max_bitrate_kbps,
            buffer_size_kb: config.video.buffer_size_kb,
            quality: config.video.quality,
            profile: config.video.profile.clone(),
            level: config.video.level.clone(),
            gop_size: config.video.gop_size,
            preset: config.video.preset.clone(),
            accel: Some(config.video.accel),
            pixel_format: config.video.pixel_format.clone(),
            faststart: matches!(config.container, Container::Mp4 | Container::Mov),
            color_space: config.processing.color_space.clone(),
            color_primaries: config.processing.primaries.clone(),
            color_transfer: config.processing.transfer.clone(),
            audio_bitrate_kbps: config.audio.bitrate_kbps,
            audio_sample_rate: Some(config.audio.sample_rate),
            audio_pcm_bit_depth: config.audio.bit_depth,
            audio_channels: Some(if config.audio.channels == ner_protocol::export_config::ChannelLayout::Mono { 1 } else { 2 }),
        };
        profile = profile.with_options(options)?;
        Ok(Self {
            color_range: ColorRange::Full,
            profile,
            ..self
        })
    }

    /// The resolved target, for logging and for callers that need to name the
    /// output extension.
    pub fn profile(&self) -> &MuxProfile {
        &self.profile
    }

    /// Whether this export writes a directory of pictures rather than a file.
    pub fn is_sequence(&self) -> bool {
        self.profile.is_sequence()
    }

    /// Append this profile's `-c:v … -pix_fmt … -crf … -color_range …` to a
    /// command.
    ///
    /// The single place encoder arguments are produced. All three mux paths call
    /// this, which is the whole point: they used to carry four hand-copied
    /// versions of the same `libx264 -pix_fmt yuv420p -crf 18` block.
    fn push_video_args(&self, cmd: &mut Command) {
        for arg in self.profile.video_args() {
            cmd.arg(arg);
        }
        // D9: anamorphic containers declare their sample aspect; players
        // stretch storage pixels to display width on read. Absent for
        // square exports (historical command lines are unchanged).
        if let Some((num, den)) = self.pixel_aspect {
            cmd.arg("-vf").arg(format!("setsar={num}/{den}"));
        }
    }

    /// Append this profile's audio arguments.
    fn push_audio_args(&self, cmd: &mut Command, has_audio: bool) {
        if has_audio && self.profile.has_audio() {
            for arg in self.profile.audio_args() {
                cmd.arg(arg);
            }
        } else {
            cmd.arg("-an");
        }
    }

    /// Mux with audio from a caller-owned raw-f32le file (PRA-02 streaming
    /// export): identical container/encoder behavior to [`Self::mux`], but
    /// the audio file is never loaded into memory or deleted by the muxer.
    pub fn mux_with_audio_file(
        &self,
        frames: &[EncodedChunk],
        audio_path: &Path,
        audio_sample_rate: u32,
        audio_channels: u16,
        output_path: &str,
        cancellation: Option<&CancellationToken>,
    ) -> Result<()> {
        self.mux_with_source(
            frames,
            Some(AudioSource::Raw {
                path: audio_path.to_path_buf(),
                sample_rate: audio_sample_rate,
                channels: audio_channels,
            }),
            output_path,
            cancellation,
        )
    }

    fn mux_with_source(
        &self,
        frames: &[EncodedChunk],
        source: Option<AudioSource>,
        output_path: &str,
        cancellation: Option<&CancellationToken>,
    ) -> Result<()> {
        if frames.is_empty() {
            anyhow::bail!("No frames to mux");
        }
        let output = Path::new(output_path);
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent).context("Failed to create output directory")?;
        }
        if self.profile.is_sequence() {
            return self.mux_sequence(frames, output, cancellation);
        }
        let tmp_path = output.with_extension(format!("{}.tmp", self.profile.extension()));
        if let Some(cancel) = cancellation {
            if cancel.is_cancelled() {
                anyhow::bail!("Export cancelled");
            }
        }
        if let Some(cancel) = cancellation {
            if cancel.is_cancelled() {
                if let Some(s) = &source {
                    s.cleanup();
                }
                anyhow::bail!("Export cancelled");
            }
        }
        let ffmpeg_path = find_ffmpeg().context("Failed to create output directory")?;
        let result = match self.mux_streaming(frames, source.as_ref(), &tmp_path, &ffmpeg_path) {
            Ok(()) => {
                fs::rename(&tmp_path, output).context("Failed to rename temp file to output")?;
                info!("MP4 created (streaming): {}", output_path);
                Ok(())
            }
            Err(e) => {
                debug!("Streaming mux failed ({}), falling back to PNG sequence", e);
                match self.mux_png_fallback(frames, source.as_ref(), &tmp_path, &ffmpeg_path) {
                    Ok(()) => {
                        fs::rename(&tmp_path, output)
                            .context("Failed to rename temp file to output")?;
                        info!("MP4 created (PNG fallback): {}", output_path);
                        Ok(())
                    }
                    Err(e2) => Err(e2),
                }
            }
        };
        if let Some(s) = &source {
            s.cleanup();
        }
        result
    }

    /// Mux rendered frames and optional audio into the profile's output format.
    ///
    /// For a container this writes to a temp file and atomically renames on
    /// success, so a cancelled or failed export never leaves a half-written file
    /// where the user expects their movie.
    ///
    /// A picture sequence is different: the output is a RUN of numbered files,
    /// not one file, so there is nothing to rename atomically. ffmpeg writes them
    /// straight to the caller's pattern, and the temp-file trick would rename a
    /// path that was never created.
    pub fn mux(
        &self,
        frames: &[EncodedChunk],
        audio_samples: Option<&[f32]>,
        audio_sample_rate: u32,
        audio_channels: u16,
        output_path: &str,
        cancellation: Option<&CancellationToken>,
    ) -> Result<()> {
        // Materialize samples to the muxer-owned temp WAV (existing
        // behavior, nonce naming preserved), then share the streaming body.
        let output = Path::new(output_path);
        let source = match audio_samples {
            Some(samples) if !samples.is_empty() => {
                use std::sync::atomic::{AtomicU64, Ordering};
                static AUDIO_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
                let nonce = format!(
                    "{}_{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0),
                    AUDIO_TMP_COUNTER.fetch_add(1, Ordering::Relaxed),
                );
                let wav_path = output
                    .parent()
                    .unwrap_or(Path::new("."))
                    .join(format!("audio_temp_{}_{}.wav", std::process::id(), nonce));
                write_wav(&wav_path, samples, audio_sample_rate, audio_channels)?;
                Some(AudioSource::Wav(wav_path))
            }
            _ => None,
        };
        self.mux_with_source(frames, source, output_path, cancellation)
    }

    /// Write a run of numbered picture files — no audio, no container, no rename.
    ///
    /// The output pattern must contain a printf-style frame index (`%06d`),
    /// because that is how ffmpeg's `image2` muxer names the run and how every
    /// NLE expects to read it back.
    fn mux_sequence(
        &self,
        frames: &[EncodedChunk],
        pattern: &Path,
        cancellation: Option<&CancellationToken>,
    ) -> Result<()> {
        let pattern_str = pattern.to_string_lossy().into_owned();
        if !pattern_str.contains('%') {
            anyhow::bail!(
                "a picture sequence needs a frame-number pattern like 'shot-%06d.png', \
                 but got '{pattern_str}'"
            );
        }
        if let Some(cancel) = cancellation {
            if cancel.is_cancelled() {
                anyhow::bail!("Export cancelled");
            }
        }

        let ffmpeg_path = find_ffmpeg().context("ffmpeg not found for sequence export")?;
        match self.mux_sequence_streaming(frames, pattern, &ffmpeg_path) {
            Ok(()) => {}
            Err(e) => {
                debug!(
                    "Sequence streaming write failed ({}), falling back to PNG frames",
                    e
                );
                self.mux_sequence_png_fallback(frames, pattern, &ffmpeg_path)?;
            }
        }

        // Prove the run exists. ffmpeg can exit zero having written nothing if
        // the pattern matched no frames, and an empty folder handed to another
        // editor looks like a successful export of nothing.
        let written = sequence_files(pattern, self.profile.extension()).len();
        anyhow::ensure!(
            written > 0,
            "the sequence export produced no files at '{pattern_str}'"
        );
        info!("Picture sequence written: {written} frames ({pattern_str})");
        Ok(())
    }

    /// Stream raw RGBA into ffmpeg's `image2` muxer, one picture per frame.
    /// Thin slice adapter over [`Self::begin_sequence_stream_with`]; the
    /// streaming handle is the production path (Phase 6: no frame Vec).
    fn mux_sequence_streaming(
        &self,
        frames: &[EncodedChunk],
        pattern: &Path,
        ffmpeg_path: &str,
    ) -> Result<()> {
        let mut handle = self.begin_sequence_stream_with(pattern, ffmpeg_path)?;
        for frame in frames {
            handle.write_frame(&frame.rgba)?;
        }
        handle
            .finish(&CancellationToken::new())
            .map(|_| ())
    }

    /// Fallback: write PNGs to a temp folder, then let ffmpeg convert the run.
    ///
    /// Only reached when the raw pipe fails, which on some builds happens for
    /// EXR and DPX because their encoders want a seekable output.
    fn mux_sequence_png_fallback(
        &self,
        frames: &[EncodedChunk],
        pattern: &Path,
        ffmpeg_path: &str,
    ) -> Result<()> {
        let temp_dir = tempfile::tempdir().context("Failed to create temp directory")?;
        let frames_dir = temp_dir.path().join("frames");
        fs::create_dir_all(&frames_dir).context("Failed to create frames directory")?;
        for (i, frame) in frames.iter().enumerate() {
            let png_path = frames_dir.join(format!("frame_{i:06}.png"));
            let img = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
                .context("Failed to create image from frame data")?;
            img.save(&png_path)
                .with_context(|| format!("Failed to save frame {i}"))?;
        }

        let mut cmd = Command::new(ffmpeg_path);
        cmd.arg("-y")
            .arg("-framerate")
            .arg(self.fps_arg())
            .arg("-start_number")
            .arg("0")
            .arg("-i")
            .arg(frames_dir.join("frame_%06d.png"));
        for arg in self.profile.video_args() {
            cmd.arg(arg);
        }
        cmd.arg("-f").arg("image2").arg(pattern);

        let out = cmd
            .output()
            .context("Failed to execute ffmpeg for sequence PNG fallback")?;
        if !out.status.success() {
            anyhow::bail!(
                "ffmpeg sequence PNG fallback failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Ok(())
    }

    /// Stream raw RGBA frames to ffmpeg stdin (no PNG intermediates).
    fn mux_streaming(
        &self,
        frames: &[EncodedChunk],
        audio: Option<&AudioSource>,
        output_path: &Path,
        ffmpeg_path: &str,
    ) -> Result<()> {
        let mut cmd = Command::new(ffmpeg_path);
        cmd.arg("-y")
            .arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg("rgba")
            .arg("-s")
            .arg(format!("{}x{}", self.width, self.height))
            .arg("-framerate")
            .arg(self.fps_arg())
            .arg("-i")
            .arg("pipe:0");

        if let Some(audio) = audio {
            audio.push_input_args(&mut cmd);
        }

        self.push_video_args(&mut cmd);
        self.push_audio_args(&mut cmd, audio.is_some());

        if let Some(format) = self.profile.ffmpeg_format() {
            cmd.arg("-f").arg(format);
        }

        cmd.arg(output_path);
        run_streaming_stdin_mux(&mut cmd, frames, "ffmpeg streaming mux", STREAM_MUX_TIMEOUT)
    }

    /// Fallback: write PNGs to disk, then invoke ffmpeg (original method).
    fn mux_png_fallback(
        &self,
        frames: &[EncodedChunk],
        audio: Option<&AudioSource>,
        output_path: &Path,
        ffmpeg_path: &str,
    ) -> Result<()> {
        let temp_dir = tempfile::tempdir().context("Failed to create temp directory")?;
        let frames_dir = temp_dir.path().join("frames");
        fs::create_dir_all(&frames_dir).context("Failed to create frames directory")?;

        debug!("Writing {} frames as PNGs (fallback)", frames.len());
        for (i, frame) in frames.iter().enumerate() {
            let png_path = frames_dir.join(format!("frame_{:06}.png", i));
            let img = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
                .context("Failed to create image from frame data")?;
            img.save(&png_path)
                .with_context(|| format!("Failed to save frame {}: {}", i, png_path.display()))?;
        }

        let mut cmd = Command::new(ffmpeg_path);
        cmd.arg("-y")
            .arg("-framerate")
            .arg(self.fps_arg())
            .arg("-i")
            .arg(frames_dir.join("frame_%06d.png"));

        if let Some(audio) = audio {
            audio.push_input_args(&mut cmd);
        }

        self.push_video_args(&mut cmd);
        self.push_audio_args(&mut cmd, audio.is_some());

        if let Some(format) = self.profile.ffmpeg_format() {
            cmd.arg("-f").arg(format);
        }
        cmd.arg(output_path);

        let output = cmd
            .output()
            .context("Failed to execute ffmpeg for PNG fallback")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("ffmpeg PNG fallback failed: {}", stderr);
        }

        Ok(())
    }
}

impl Mp4Muxer {
    /// Begin a streaming encode: spawns ffmpeg reading raw RGBA from stdin and
    /// writes straight to a temp MP4. Frames are piped one at a time by the
    /// caller (`StreamHandle::write_frame`) so memory stays constant regardless
    /// of project length — the interactive desktop export path uses this.
    /// `finish()` renames the temp file onto the final path atomically.
    ///
    /// `deterministic` adds `-threads 1` so repeated exports of identical
    /// input produce identical output bytes (Phase 9/20 determinism gate).
    pub fn begin_stream(
        &self,
        audio: Option<(&[f32], u32, u16)>,
        output_path: &str,
        deterministic: bool,
    ) -> Result<StreamHandle> {
        let output = Path::new(output_path);
        let source = match audio {
            Some((samples, sr, ch)) if !samples.is_empty() => {
                let wav_path = output
                    .parent()
                    .unwrap_or(Path::new("."))
                    .join(format!("audio_stream_{}.wav", std::process::id()));
                write_wav(&wav_path, samples, sr, ch)?;
                Some(AudioSource::Wav(wav_path))
            }
            _ => None,
        };
        self.begin_stream_with_source(source, output_path, deterministic)
    }

    /// Begin a streaming encode with audio read from a caller-owned raw
    /// f32le file (PRA-02): the file is passed to ffmpeg as an input and
    /// is NOT deleted by the handle (the caller owns its lifecycle).
    pub fn begin_stream_with_audio_file(
        &self,
        audio_path: &Path,
        sample_rate: u32,
        channels: u16,
        output_path: &str,
        deterministic: bool,
    ) -> Result<StreamHandle> {
        self.begin_stream_with_source(
            Some(AudioSource::Raw {
                path: audio_path.to_path_buf(),
                sample_rate,
                channels,
            }),
            output_path,
            deterministic,
        )
    }

    fn begin_stream_with_source(
        &self,
        source: Option<AudioSource>,
        output_path: &str,
        deterministic: bool,
    ) -> Result<StreamHandle> {
        let output = Path::new(output_path);
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent).context("Failed to create output directory")?;
        }
        let tmp_path = output.with_extension(format!("{}.stream.tmp", self.profile.extension()));
        let _ = fs::remove_file(&tmp_path);

        // Only muxer-owned WAV temps are tracked for cleanup by the handle;
        // caller-owned raw files stay the caller's responsibility.
        let audio_file = match &source {
            Some(AudioSource::Wav(p)) => Some(p.clone()),
            _ => None,
        };

        let ffmpeg_path = find_ffmpeg().context("ffmpeg not found for streaming encode")?;
        let mut cmd = Command::new(ffmpeg_path);
        cmd.arg("-y")
            .arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg("rgba")
            .arg("-s")
            .arg(format!("{}x{}", self.width, self.height))
            .arg("-framerate")
            .arg(self.fps_arg())
            .arg("-i")
            .arg("pipe:0");
        if let Some(audio) = &source {
            audio.push_input_args(&mut cmd);
        }
        // `-threads 1` goes before the codec block so the determinism flag
        // cannot be reordered after the encoder by a later append.
        if deterministic {
            cmd.arg("-threads").arg("1");
        }
        self.push_video_args(&mut cmd);
        self.push_audio_args(&mut cmd, source.is_some());
        if let Some(format) = self.profile.ffmpeg_format() {
            cmd.arg("-f").arg(format);
        }
        cmd.arg(&tmp_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .context("Failed to spawn ffmpeg for streaming encode")?;
        let stdin = child.stdin.take().context("Failed to open ffmpeg stdin")?;
        let mut stderr = child.stderr.take();
        let stderr_drain = std::thread::Builder::new()
            .name("ffmpeg-stream-muxer-stderr".into())
            .spawn(move || {
                use std::io::Read;
                let mut buf = Vec::new();
                if let Some(ref mut s) = stderr {
                    let _ = s.read_to_end(&mut buf);
                }
                buf
            })
            .ok();
        Ok(StreamHandle {
            child: Some(child),
            stdin: Some(stdin),
            stderr_drain,
            tmp_path,
            final_path: output.to_path_buf(),
            audio_file,
            frame_bytes: (self.width * self.height * 4) as usize,
        })
    }
}

/// Handle for an in-flight [`Mp4Muxer::begin_stream`] encode.
pub struct StreamHandle {
    child: Option<std::process::Child>,
    stdin: Option<std::process::ChildStdin>,
    stderr_drain: Option<std::thread::JoinHandle<Vec<u8>>>,
    tmp_path: std::path::PathBuf,
    final_path: std::path::PathBuf,
    audio_file: Option<std::path::PathBuf>,
    frame_bytes: usize,
}

impl StreamHandle {
    /// Pipe one RGBA frame to the encoder.
    pub fn write_frame(&mut self, rgba: &[u8]) -> Result<()> {
        use std::io::Write;
        // EXACT length (Phase 6): an oversized (row-padded) buffer must be
        // rejected, never prefix-truncated — the prefix of pitched data is
        // a skewed picture, not a frame.
        anyhow::ensure!(
            rgba.len() == self.frame_bytes,
            "frame size mismatch: expected {} bytes, got {} (exact length required)",
            self.frame_bytes,
            rgba.len()
        );
        let stdin = self
            .stdin
            .as_mut()
            .context("stream already finished or aborted")?;
        stdin
            .write_all(&rgba[..self.frame_bytes])
            .context("Failed to write frame to ffmpeg stdin (encoder may have died)")?;
        Ok(())
    }

    /// Close stdin, wait for ffmpeg, verify, and atomically rename to the
    /// final path. Returns Err (and cleans up) when cancelled or failed.
    pub fn finish(self, cancel: &CancellationToken) -> Result<std::path::PathBuf> {
        self.finish_with_timeout(cancel, STREAM_MUX_TIMEOUT)
    }

    fn finish_with_timeout(
        mut self,
        cancel: &CancellationToken,
        timeout: std::time::Duration,
    ) -> Result<std::path::PathBuf> {
        self.drop_stdin();
        let mut child = self.child.take().context("stream already finished")?;
        let deadline = std::time::Instant::now() + timeout;
        let (wait_result, stderr) = wait_and_join_stderr(
            &mut child,
            &mut self.stderr_drain,
            deadline,
            || cancel.is_cancelled(),
        );
        self.cleanup_audio();
        let status = match wait_result {
            Ok(status) => status,
            Err(e) => {
                let _ = fs::remove_file(&self.tmp_path);
                return Err(e).context("ffmpeg streaming encode finalization failed");
            }
        };
        if !status.success() {
            let _ = fs::remove_file(&self.tmp_path);
            anyhow::bail!(
                "ffmpeg streaming encode failed ({}): {}",
                status,
                String::from_utf8_lossy(&stderr)
            );
        }
        if let Err(e) = fs::rename(&self.tmp_path, &self.final_path) {
            let _ = fs::remove_file(&self.tmp_path);
            return Err(e).context("Failed to finalize output file");
        }
        info!("MP4 created (streaming): {}", self.final_path.display());
        Ok(self.final_path.clone())
    }

    /// Abort the encode, killing ffmpeg and removing partial files.
    pub fn abort(self) {
        // `Drop` owns the kill/cleanup so an early `?` in the caller's frame
        // loop cannot leave an encoder child or a `.stream.tmp` behind.
    }

    pub fn is_alive(&mut self) -> bool {
        match self.child.as_mut() {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => false,
        }
    }

    fn drop_stdin(&mut self) {
        // Explicitly drop the write end so ffmpeg sees EOF.
        let _ = self.stdin.take();
    }

    fn cleanup_audio(&mut self) {
        if let Some(wav) = self.audio_file.take() {
            let _ = fs::remove_file(wav);
        }
    }
}

impl Drop for StreamHandle {
    /// Safety net for every path that does not reach `finish`: kill the
    /// encoder child and remove the temp output (and its audio WAV). A
    /// cancelled or failed export must never leave an ffmpeg process or a
    /// partial file behind.
    fn drop(&mut self) {
        self.drop_stdin();
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(h) = self.stderr_drain.take() {
            let _ = h.join();
        }
        let _ = fs::remove_file(&self.tmp_path);
        self.cleanup_audio();
    }
}

/// Files in `pattern`'s directory matching its stem (text before `%`) and
/// `extension`, sorted. The one listing rule shared by sequence
/// verification (`mux_sequence`, [`SequenceStreamHandle::finish`]) and the
/// runtime pipeline's exact-count validation.
pub fn sequence_files(pattern: &Path, extension: &str) -> Vec<PathBuf> {
    let dir = pattern.parent().unwrap_or(Path::new("."));
    let Some(name) = pattern.file_name().and_then(|s| s.to_str()) else { return Vec::new() };
    let Some((prefix, spec)) = name.split_once('%') else { return Vec::new() };
    let (width, suffix) = if let Some(rest) = spec.strip_prefix('d') {
        (0, rest)
    } else if let Some(rest) = spec.strip_prefix('0') {
        let Some((width, suffix)) = rest.split_once('d') else { return Vec::new() };
        let Ok(width) = width.parse::<usize>() else { return Vec::new() };
        (width, suffix)
    } else { return Vec::new() };
    if suffix.contains('%') { return Vec::new(); }
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| {
                    let name = e.file_name();
                    let name = name.to_string_lossy();
                    let Some(number) = name.strip_prefix(prefix).and_then(|n| n.strip_suffix(suffix)) else { return false };
                    e.file_type().is_ok_and(|kind| kind.is_file())
                        && !number.is_empty() && number.len() >= width
                        && number.bytes().all(|b| b.is_ascii_digit())
                        && e.path().extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(extension))
                })
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

/// Publish attempt-owned frames without overwriting existing destinations.
/// On a mid-publication failure, report the number of new frames left in place.
pub fn publish_sequence_files(files: &[PathBuf], pattern: &Path) -> Result<(), String> {
    let parent = pattern.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut destinations = Vec::with_capacity(files.len());
    for source in files {
        let name = source.file_name().ok_or_else(|| "sequence frame has no filename".to_string())?;
        let destination = parent.join(name);
        match fs::symlink_metadata(&destination) {
            Ok(_) => return Err(format!("Sequence destination already exists: {}", destination.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("Cannot inspect {}: {error}", destination.display())),
        }
        destinations.push(destination);
    }
    for (index, (source, destination)) in files.iter().zip(destinations.iter()).enumerate() {
        fs::hard_link(source, destination).map_err(|error| format!(
            "Sequence publication failed at {} after {index} new frames: {error}. Existing files were preserved.",
            destination.display()
        ))?;
    }
    Ok(())
}

/// Explicitly remove every matching file. Call only for a directory whose
/// contents the caller owns. Stream cancellation uses its private staging dir.
pub fn remove_sequence_files(pattern: &Path, extension: &str) {
    for file in sequence_files(pattern, extension) {
        let _ = fs::remove_file(file);
    }
}

impl Mp4Muxer {
    /// Begin streaming a picture sequence: spawn ffmpeg's `image2` muxer
    /// and pipe raw RGBA frames one at a time (constant memory, Phase 6).
    /// Frames are written to an attempt-owned directory and published without
    /// replacing existing files when the stream finishes successfully.
    pub fn begin_sequence_stream(&self, pattern: &Path) -> Result<SequenceStreamHandle> {
        let ffmpeg_path = find_ffmpeg().context("ffmpeg not found for sequence export")?;
        self.begin_sequence_stream_with(pattern, &ffmpeg_path)
    }

    fn begin_sequence_stream_with(
        &self,
        pattern: &Path,
        ffmpeg_path: &str,
    ) -> Result<SequenceStreamHandle> {
        let pattern_str = pattern.to_string_lossy().into_owned();
        if !pattern_str.contains('%') {
            anyhow::bail!(
                "a picture sequence needs a frame-number pattern like 'shot-%06d.png', \
                 but got '{pattern_str}'"
            );
        }
        if let Some(parent) = pattern.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).context("Failed to create output directory")?;
            }
        }
        let parent = pattern.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let staging = tempfile::Builder::new().prefix(".octavius-sequence-").tempdir_in(parent)
            .context("Failed to create sequence staging directory")?;
        let staged_pattern = staging.path().join(pattern.file_name().context("sequence pattern has no filename")?);
        let mut cmd = Command::new(ffmpeg_path);
        cmd.arg("-y")
            .arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg("rgba")
            .arg("-s")
            .arg(format!("{}x{}", self.width, self.height))
            .arg("-framerate")
            .arg(self.fps_arg())
            .arg("-i")
            .arg("pipe:0");
        // `-start_number 0` is what makes the run start at frame 0, which is
        // what a NLE assumes when it reads the folder.
        cmd.arg("-start_number").arg("0");
        cmd.arg("-c:v").arg(match self.profile.video {
            VideoCodec::Png => "png",
            VideoCodec::Exr => "exr",
            VideoCodec::Dpx => "dpx",
            VideoCodec::Jpeg => "mjpeg",
            VideoCodec::Targa => "targa",
            _ => "png",
        });
        cmd.arg("-pix_fmt").arg(
            self.profile
                .video_traits()
                .map(|t| t.pixel_format)
                .unwrap_or("rgba"),
        );
        cmd.arg("-f")
            .arg("image2")
            .arg(&staged_pattern)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .context("Failed to spawn ffmpeg for sequence export")?;
        let stdin = child.stdin.take().context("Failed to open ffmpeg stdin")?;
        let mut stderr = child.stderr.take();
        let stderr_drain = std::thread::Builder::new()
            .name("ffmpeg-sequence-stderr".into())
            .spawn(move || {
                use std::io::Read;
                let mut buf = Vec::new();
                if let Some(ref mut s) = stderr {
                    let _ = s.read_to_end(&mut buf);
                }
                buf
            })
            .ok();
        let frame_bytes = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|n| n.checked_mul(4))
            .context("sequence frame size overflow")?;
        Ok(SequenceStreamHandle {
            child: Some(child),
            stdin: Some(stdin),
            stderr_drain,
            pattern: staged_pattern,
            destination: pattern.to_path_buf(),
            _staging: staging,
            extension: self.profile.extension().to_string(),
            frame_bytes,
        })
    }
}

/// Handle for an in-flight picture-sequence encode
/// ([`Mp4Muxer::begin_sequence_stream`]). Mirrors [`StreamHandle`]:
/// `finish` verifies the run exists; `Drop` kills ffmpeg and removes the
/// partial run so a cancelled/failed export leaves no half-sequence.
pub struct SequenceStreamHandle {
    child: Option<std::process::Child>,
    stdin: Option<std::process::ChildStdin>,
    stderr_drain: Option<std::thread::JoinHandle<Vec<u8>>>,
    pattern: PathBuf,
    destination: PathBuf,
    _staging: tempfile::TempDir,
    extension: String,
    frame_bytes: usize,
}

impl SequenceStreamHandle {
    /// Pipe one tight RGBA frame to the sequence encoder. Exact length
    /// only — a padded buffer is rejected, never prefix-truncated.
    pub fn write_frame(&mut self, rgba: &[u8]) -> Result<()> {
        use std::io::Write;
        anyhow::ensure!(
            rgba.len() == self.frame_bytes,
            "frame size mismatch: expected {} bytes, got {} (exact length required)",
            self.frame_bytes,
            rgba.len()
        );
        let stdin = self
            .stdin
            .as_mut()
            .context("sequence stream already finished or aborted")?;
        stdin
            .write_all(rgba)
            .context("Failed to write frame to ffmpeg stdin (encoder may have died)")?;
        Ok(())
    }

    /// Close stdin, wait for ffmpeg, and prove files were written.
    /// Returns the written file count; on any failure the partial run is
    /// removed before the error propagates.
    pub fn finish(self, cancel: &CancellationToken) -> Result<usize> {
        self.finish_with_timeout(cancel, STREAM_MUX_TIMEOUT)
    }

    fn finish_with_timeout(
        mut self,
        cancel: &CancellationToken,
        timeout: std::time::Duration,
    ) -> Result<usize> {
        let _ = self.stdin.take();
        let mut child = self.child.take().context("sequence stream already finished")?;
        let deadline = std::time::Instant::now() + timeout;
        let (wait_result, stderr) = wait_and_join_stderr(
            &mut child,
            &mut self.stderr_drain,
            deadline,
            || cancel.is_cancelled(),
        );
        let status = match wait_result {
            Ok(status) => status,
            Err(e) => {
                return Err(e).context("ffmpeg sequence export finalization failed");
            }
        };
        if !status.success() {
            anyhow::bail!(
                "ffmpeg sequence export failed ({}): {}",
                status,
                String::from_utf8_lossy(&stderr)
            );
        }
        let files = sequence_files(&self.pattern, &self.extension);
        let written = files.len();
        if written == 0 {
            anyhow::bail!(
                "the sequence export produced no files at '{}'",
                self.pattern.display()
            );
        }
        publish_sequence_files(&files, &self.destination).map_err(anyhow::Error::msg)?;
        Ok(written)
    }
}

impl Drop for SequenceStreamHandle {
    fn drop(&mut self) {
        let _ = self.stdin.take();
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(h) = self.stderr_drain.take() {
            let _ = h.join();
        }
        // The staging directory removes only this attempt's files on drop.
    }
}

impl Mp4Muxer {
    /// Mux RGBA frames to a ProRes 4444 MOV with alpha (for connector bakes).
    /// Uses prores_ks, profile 4444, yuva444p10le — Premiere/Resolve import this
    /// with alpha preserved.
    ///
    /// This is the one format that already had a dedicated path. It is kept as a
    /// named method because the connector bake depends on the alpha-carrying
    /// profile being chosen deliberately, but the arguments themselves now come
    /// from [`MuxProfile`] rather than being written out again here. When the
    /// generic [`Mp4Muxer::mux`] is given that same profile it produces an
    /// identical encode.
    pub fn mux_prores(
        &self,
        frames: &[EncodedChunk],
        output_path: &str,
        cancellation: Option<&CancellationToken>,
    ) -> Result<()> {
        Self::mux_prores_using(self, frames, output_path, cancellation)
    }

    /// ProRes 4444 mux against an explicit muxer, so the connector bake can
    /// reuse one configured muxer without mutating the caller's copy.
    fn mux_prores_using(
        muxer: &Mp4Muxer,
        frames: &[EncodedChunk],
        output_path: &str,
        cancellation: Option<&CancellationToken>,
    ) -> Result<()> {
        if frames.is_empty() {
            anyhow::bail!("No frames to mux for ProRes");
        }
        let output = Path::new(output_path);
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent).context("Failed to create output directory")?;
        }
        let tmp_path = output.with_extension("mov.tmp");
        if let Some(cancel) = cancellation {
            if cancel.is_cancelled() {
                anyhow::bail!("Bake cancelled");
            }
        }
        let ffmpeg_path = find_ffmpeg().context("ffmpeg not found for ProRes mux")?;
        // Try streaming raw RGBA → prores_ks
        match muxer.mux_prores_streaming(frames, &tmp_path, &ffmpeg_path) {
            Ok(()) => {
                fs::rename(&tmp_path, output).context("Failed to rename ProRes temp file")?;
                info!("ProRes MOV created: {}", output_path);
                Ok(())
            }
            Err(e) => {
                debug!("ProRes streaming mux failed ({}), falling back to PNG", e);
                muxer.mux_prores_png_fallback(frames, &tmp_path, &ffmpeg_path)?;
                fs::rename(&tmp_path, output).context("Failed to rename ProRes temp file")?;
                info!("ProRes MOV created (PNG fallback): {}", output_path);
                Ok(())
            }
        }
    }

    fn mux_prores_streaming(
        &self,
        frames: &[EncodedChunk],
        output_path: &Path,
        ffmpeg_path: &str,
    ) -> Result<()> {
        let mut cmd = Command::new(ffmpeg_path);
        cmd.arg("-y")
            .arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg("rgba")
            .arg("-s")
            .arg(format!("{}x{}", self.width, self.height))
            .arg("-framerate")
            .arg(self.fps_arg())
            .arg("-i")
            .arg("pipe:0");
        for arg in prores_profile().video_args() {
            cmd.arg(arg);
        }
        cmd.arg("-f").arg("mov").arg(output_path);
        run_streaming_stdin_mux(
            &mut cmd,
            frames,
            "ffmpeg ProRes streaming",
            STREAM_MUX_TIMEOUT,
        )
    }

    fn mux_prores_png_fallback(
        &self,
        frames: &[EncodedChunk],
        output_path: &Path,
        ffmpeg_path: &str,
    ) -> Result<()> {
        let temp_dir = tempfile::tempdir().context("Failed to create temp directory")?;
        let frames_dir = temp_dir.path().join("frames");
        fs::create_dir_all(&frames_dir).context("Failed to create frames directory")?;
        for (i, frame) in frames.iter().enumerate() {
            let png_path = frames_dir.join(format!("frame_{:06}.png", i));
            let img = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
                .context("Failed to create image from frame data")?;
            img.save(&png_path)
                .with_context(|| format!("Failed to save frame {}", i))?;
        }
        let mut cmd = Command::new(ffmpeg_path);
        cmd.arg("-y")
            .arg("-framerate")
            .arg(self.fps_arg())
            .arg("-i")
            .arg(frames_dir.join("frame_%06d.png"));
        for arg in prores_profile().video_args() {
            cmd.arg(arg);
        }
        cmd.arg("-f").arg("mov").arg(output_path);
        let output = cmd
            .output()
            .context("Failed to execute ffmpeg for ProRes PNG fallback")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("ffmpeg ProRes PNG fallback failed: {}", stderr);
        }
        Ok(())
    }
}

/// Write interleaved f32 samples to a WAV file.
fn write_wav(path: &Path, samples: &[f32], sample_rate: u32, channels: u16) -> Result<()> {
    use std::io::Write;

    let bits_per_sample = 16u16;
    let byte_rate = sample_rate * channels as u32 * bits_per_sample as u32 / 8;
    let block_align = channels * bits_per_sample / 8;
    let data_size = (samples.len() * 2) as u32;

    let mut file = fs::File::create(path).context("Failed to create WAV file")?;

    file.write_all(b"RIFF")?;
    file.write_all(&(36 + data_size).to_le_bytes())?;
    file.write_all(b"WAVE")?;

    file.write_all(b"fmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&channels.to_le_bytes())?;
    file.write_all(&sample_rate.to_le_bytes())?;
    file.write_all(&byte_rate.to_le_bytes())?;
    file.write_all(&block_align.to_le_bytes())?;
    file.write_all(&bits_per_sample.to_le_bytes())?;

    file.write_all(b"data")?;
    file.write_all(&data_size.to_le_bytes())?;

    for &sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let pcm = (clamped * i16::MAX as f32) as i16;
        file.write_all(&pcm.to_le_bytes())?;
    }

    Ok(())
}

#[cfg(test)]
mod frame_rate_tests {
    use super::*;

    #[test]
    fn muxer_rejects_unverified_colour_and_precision_requests() {
        let mut config = ner_protocol::export_config::ExportConfiguration::from_settings(
            &ner_protocol::messages::ExportSettings::default(), 64, 64,
        );
        config.processing.transfer = Some("smpte2084".into());
        let err = format!("{:#}", Mp4Muxer::new(64, 64, 30).try_with_config(&config).err().unwrap());
        assert!(err.contains("output colour tags"), "{err}");
        config.processing.transfer = None;
        config.video.bit_depth = Some(10);
        let err = format!("{:#}", Mp4Muxer::new(64, 64, 30).try_with_config(&config).err().unwrap());
        assert!(err.contains("RGBA8 export pipeline"), "{err}");
    }

    #[test]
    fn fractional_rates_reach_ffmpeg_as_exact_rationals_ea02() {
        assert_eq!(Mp4Muxer::new_with_frame_rate(1280, 720, 24000, 1001).fps_arg(), "24000/1001");
        assert_eq!(Mp4Muxer::new_with_frame_rate(1280, 720, 30000, 1001).fps_arg(), "30000/1001");
        assert_eq!(Mp4Muxer::new_with_frame_rate(1280, 720, 60000, 1001).fps_arg(), "60000/1001");
    }

    #[test]
    fn integer_rates_keep_plain_ffmpeg_args_ea02() {
        assert_eq!(Mp4Muxer::new_with_frame_rate(1280, 720, 24, 1).fps_arg(), "24");
        assert_eq!(Mp4Muxer::new(1280, 720, 30).fps_arg(), "30");
        // Unreduced pairs canonicalize before reaching ffmpeg.
        assert_eq!(Mp4Muxer::new_with_frame_rate(1280, 720, 30000, 1000).fps_arg(), "30");
    }

    fn one_frame(byte: u8) -> Vec<EncodedChunk> {
        vec![EncodedChunk {
            width: 2,
            height: 2,
            rgba: vec![byte; 2 * 2 * 4],
            pts: 0,
        }]
    }

    #[cfg(windows)]
    fn shell_cmd(script: &str) -> Command {
        let mut cmd = Command::new("powershell");
        cmd.arg("-NoProfile")
            .arg("-NonInteractive")
            .arg("-Command")
            .arg(script);
        cmd
    }

    #[cfg(not(windows))]
    fn shell_cmd(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(script);
        cmd
    }

    #[test]
    fn streaming_stdin_mux_drains_large_stderr_and_closes_stdin_without_deadlock() {
        // Child emits >128 KiB to stderr (exceeding typical 4-64 KiB OS pipe buffers)
        // AND reads stdin to EOF before exiting 0. Without concurrent stderr draining
        // and explicit drop(stdin) before wait, this deadlocks deterministically.
        #[cfg(windows)]
        let mut cmd = shell_cmd(
            "$chunk = ('x' * 4096); for ($i = 0; $i -lt 40; $i++) { [Console]::Error.WriteLine($chunk) }; $null = [Console]::In.ReadToEnd(); exit 0",
        );
        #[cfg(not(windows))]
        let mut cmd = shell_cmd(
            "i=0; while [ $i -lt 40 ]; do printf '%4096s\\n' '' >&2; i=$((i+1)); done; cat >/dev/null",
        );

        let frames = one_frame(0xAB);
        run_streaming_stdin_mux(
            &mut cmd,
            &frames,
            "test-stderr-eof",
            std::time::Duration::from_secs(10),
        )
        .expect("concurrent stderr drain and stdin EOF close must succeed without deadlock");
    }

    #[test]
    fn streaming_stdin_mux_reports_stderr_on_nonzero_exit() {
        #[cfg(windows)]
        let mut cmd = shell_cmd("[Console]::Error.WriteLine('mux-boom-sentinel'); exit 7");
        #[cfg(not(windows))]
        let mut cmd = shell_cmd("echo mux-boom-sentinel >&2; exit 7");

        let frames = one_frame(0x01);
        let err = run_streaming_stdin_mux(
            &mut cmd,
            &frames,
            "test-nonzero",
            std::time::Duration::from_secs(10),
        )
        .expect_err("nonzero exit must return Err");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("mux-boom-sentinel"),
            "expected stderr sentinel in error message, got: {msg}"
        );
    }

    #[test]
    fn streaming_stdin_mux_kills_and_reports_timeout() {
        #[cfg(windows)]
        let mut cmd = shell_cmd(
            "[Console]::Error.WriteLine('timeout-stderr-hint'); Start-Sleep -Seconds 30",
        );
        #[cfg(not(windows))]
        let mut cmd = shell_cmd("echo timeout-stderr-hint >&2; sleep 30");

        let frames = one_frame(0x02);
        let start = std::time::Instant::now();
        let err = run_streaming_stdin_mux(
            &mut cmd,
            &frames,
            "test-timeout",
            std::time::Duration::from_millis(300),
        )
        .expect_err("wedged child must time out");
        let elapsed = start.elapsed();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("timed out"),
            "expected timeout message, got: {msg}"
        );
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "timeout must reap promptly, took {elapsed:?}"
        );
    }

    #[test]
    fn streaming_stdin_mux_handles_early_child_exit_broken_pipe() {
        // Large write so the child has already exited before all bytes flush.
        let big_frames = vec![EncodedChunk {
            width: 512,
            height: 512,
            rgba: vec![0x55; 512 * 512 * 4],
            pts: 0,
        }];
        #[cfg(windows)]
        let mut cmd = shell_cmd("[Console]::Error.WriteLine('early-exit-sentinel'); exit 3");
        #[cfg(not(windows))]
        let mut cmd = shell_cmd("echo early-exit-sentinel >&2; exit 3");

        let err = run_streaming_stdin_mux(
            &mut cmd,
            &big_frames,
            "test-early-exit",
            std::time::Duration::from_secs(10),
        )
        .expect_err("early exiting child must return Err");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("early-exit-sentinel") || msg.contains("failed with status"),
            "expected early-exit stderr or status in error message, got: {msg}"
        );
    }
}

#[cfg(test)]
mod stream_finish_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[cfg(windows)]
    fn shell_cmd(script: &str) -> Command {
        let mut cmd = Command::new("powershell");
        cmd.arg("-NoProfile")
            .arg("-NonInteractive")
            .arg("-Command")
            .arg(script);
        cmd
    }

    #[cfg(not(windows))]
    fn shell_cmd(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(script);
        cmd
    }

    fn sleep_cmd() -> Command {
        #[cfg(windows)]
        { shell_cmd("Start-Sleep -Seconds 30") }
        #[cfg(not(windows))]
        { shell_cmd("sleep 30") }
    }

    fn drain_stdin_exit_cmd(stderr_kb: usize, sentinel: Option<&str>, code: u32) -> Command {
        #[cfg(windows)]
        {
            let mut script = String::new();
            if let Some(text) = sentinel {
                script.push_str(&format!("[Console]::Error.WriteLine('{text}'); "));
            }
            if stderr_kb > 0 {
                script.push_str(&format!(
                    "$chunk = ('x' * 4096); for ($i = 0; $i -lt {}; $i++) {{ [Console]::Error.WriteLine($chunk) }}; ",
                    stderr_kb / 4
                ));
            }
            script.push_str(&format!("$null = [Console]::In.ReadToEnd(); exit {code}"));
            shell_cmd(&script)
        }
        #[cfg(not(windows))]
        {
            let mut script = String::new();
            if let Some(text) = sentinel {
                script.push_str(&format!("echo {text} >&2; "));
            }
            if stderr_kb > 0 {
                script.push_str(&format!(
                    "i=0; while [ $i -lt {} ]; do printf '%4096s\\n' '' >&2; i=$((i+1)); done; ",
                    stderr_kb / 4
                ));
            }
            script.push_str(&format!("cat >/dev/null; exit {code}"));
            shell_cmd(&script)
        }
    }

    fn spawn_stream_handle(
        cmd: &mut Command,
        tmp_path: PathBuf,
        final_path: PathBuf,
    ) -> StreamHandle {
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().expect("spawn test stream child");
        let stdin = child.stdin.take();
        let mut stderr = child.stderr.take();
        let stderr_drain = std::thread::Builder::new()
            .name("test-stream-stderr".into())
            .spawn(move || {
                use std::io::Read;
                let mut buf = Vec::new();
                if let Some(ref mut s) = stderr {
                    let _ = s.read_to_end(&mut buf);
                }
                buf
            })
            .ok();
        StreamHandle {
            child: Some(child),
            stdin,
            stderr_drain,
            tmp_path,
            final_path,
            audio_file: None,
            frame_bytes: 16,
        }
    }

    fn spawn_sequence_handle(
        cmd: &mut Command,
        pattern: PathBuf,
    ) -> SequenceStreamHandle {
        let staging = tempfile::tempdir_in(pattern.parent().unwrap()).unwrap();
        let staged_pattern = staging.path().join(pattern.file_name().unwrap());
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().expect("spawn test sequence child");
        let stdin = child.stdin.take();
        let mut stderr = child.stderr.take();
        let stderr_drain = std::thread::Builder::new()
            .name("test-sequence-stderr".into())
            .spawn(move || {
                use std::io::Read;
                let mut buf = Vec::new();
                if let Some(ref mut s) = stderr {
                    let _ = s.read_to_end(&mut buf);
                }
                buf
            })
            .ok();
        SequenceStreamHandle {
            child: Some(child),
            stdin,
            stderr_drain,
            pattern: staged_pattern,
            destination: pattern,
            _staging: staging,
            extension: "png".to_string(),
            frame_bytes: 16,
        }
    }

    #[test]
    fn wait_child_finish_normal_exit_returns_status() {
        let mut child = shell_cmd("exit 0")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let status = wait_child_finish(&mut child, Instant::now() + Duration::from_secs(10), || false)
            .expect("normal child exit must return Ok(status)");
        assert!(status.success());
        assert!(child.try_wait().unwrap().is_some(), "child must be reaped");
    }

    #[test]
    fn wait_child_finish_timeout_kills_and_reaps_child() {
        let mut child = sleep_cmd()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        let err = wait_child_finish(&mut child, start + Duration::from_millis(250), || false)
            .expect_err("wedged child must time out");
        assert!(format!("{err:#}").contains("timed out"), "{err:#}");
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(
            child.try_wait().unwrap().is_some(),
            "timed-out child must be killed and reaped"
        );
    }

    #[test]
    fn stream_finish_success_promotes_tmp_to_final() {
        let dir = tempfile::tempdir().unwrap();
        let final_path = dir.path().join("out.mp4");
        let tmp_path = final_path.with_extension("mp4.stream.tmp");
        fs::write(&tmp_path, b"complete-mux-payload").unwrap();

        let handle = spawn_stream_handle(
            &mut drain_stdin_exit_cmd(0, None, 0),
            tmp_path.clone(),
            final_path.clone(),
        );
        let promoted = handle
            .finish(&CancellationToken::new())
            .expect("clean exit must promote output");
        assert_eq!(promoted, final_path);
        assert!(!tmp_path.exists(), "temporary file must be renamed away");
        assert_eq!(fs::read(&final_path).unwrap(), b"complete-mux-payload");
    }

    #[test]
    fn stream_finish_nonzero_exit_cleans_tmp_and_preserves_prior_output() {
        let dir = tempfile::tempdir().unwrap();
        let final_path = dir.path().join("out.mp4");
        fs::write(&final_path, b"previous-good-export").unwrap();
        let tmp_path = final_path.with_extension("mp4.stream.tmp");
        fs::write(&tmp_path, b"partial-corrupt-output").unwrap();

        let handle = spawn_stream_handle(
            &mut drain_stdin_exit_cmd(0, Some("nonzero-finish-sentinel"), 7),
            tmp_path.clone(),
            final_path.clone(),
        );
        let err = handle
            .finish(&CancellationToken::new())
            .expect_err("nonzero exit must fail finish");
        let msg = format!("{err:#}");
        assert!(msg.contains("nonzero-finish-sentinel"), "{msg}");
        assert!(!tmp_path.exists(), "failed tmp output must be removed");
        assert_eq!(
            fs::read(&final_path).unwrap(),
            b"previous-good-export",
            "previous good final output must remain untouched"
        );
    }

    #[test]
    fn stream_finish_timeout_kills_child_and_removes_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let final_path = dir.path().join("out.mp4");
        let tmp_path = final_path.with_extension("mp4.stream.tmp");
        fs::write(&tmp_path, b"partial").unwrap();

        let handle = spawn_stream_handle(
            &mut sleep_cmd(),
            tmp_path.clone(),
            final_path.clone(),
        );
        let start = Instant::now();
        let err = handle
            .finish_with_timeout(&CancellationToken::new(), Duration::from_millis(250))
            .expect_err("hung child must time out in finish");
        assert!(format!("{err:#}").contains("timed out"), "{err:#}");
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(!tmp_path.exists());
        assert!(!final_path.exists());
    }

    #[test]
    fn stream_finish_cancellation_terminates_promptly_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let final_path = dir.path().join("out.mp4");
        fs::write(&final_path, b"prior-good-file").unwrap();
        let tmp_path = final_path.with_extension("mp4.stream.tmp");
        fs::write(&tmp_path, b"partial").unwrap();
        let audio_path = dir.path().join("owned-audio.wav");
        fs::write(&audio_path, b"wav").unwrap();

        let mut handle = spawn_stream_handle(
            &mut sleep_cmd(),
            tmp_path.clone(),
            final_path.clone(),
        );
        handle.audio_file = Some(audio_path.clone());

        let cancel = CancellationToken::new();
        let canceller = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            canceller.cancel();
        });
        let start = Instant::now();
        let err = handle
            .finish(&cancel)
            .expect_err("cancelled finalization must return Err");
        assert!(format!("{err:#}").contains("cancelled"), "{err:#}");
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(!tmp_path.exists(), "cancelled tmp must be removed");
        assert!(!audio_path.exists(), "muxer-owned wav must be cleaned");
        assert_eq!(fs::read(&final_path).unwrap(), b"prior-good-file");
    }

    #[test]
    fn stream_finish_drains_large_stderr_without_deadlock() {
        let dir = tempfile::tempdir().unwrap();
        let final_path = dir.path().join("out.mp4");
        let tmp_path = final_path.with_extension("mp4.stream.tmp");
        fs::write(&tmp_path, b"payload").unwrap();

        let handle = spawn_stream_handle(
            &mut drain_stdin_exit_cmd(256, None, 0),
            tmp_path.clone(),
            final_path.clone(),
        );
        handle
            .finish(&CancellationToken::new())
            .expect("large stderr drain during finish must not deadlock");
        assert!(final_path.exists());
        assert!(!tmp_path.exists());
    }

    #[test]
    fn sequence_finish_success_and_failure_cleanup() {
        // Normal exit publishes the attempt's staged frames.
        let dir = tempfile::tempdir().unwrap();
        let pattern = dir.path().join("shot-%06d.png");
        let seq = spawn_sequence_handle(
            &mut drain_stdin_exit_cmd(0, None, 0),
            pattern.clone(),
        );
        fs::write(seq.pattern.parent().unwrap().join("shot-000000.png"), b"p0").unwrap();
        fs::write(seq.pattern.parent().unwrap().join("shot-000001.png"), b"p1").unwrap();
        let written = seq
            .finish(&CancellationToken::new())
            .expect("sequence with files must succeed");
        assert_eq!(written, 2);
        assert_eq!(sequence_files(&pattern, "png").len(), 2);

        // Nonzero exit removes staged files and preserves existing output.
        let pattern2 = dir.path().join("bad-%06d.png");
        fs::write(dir.path().join("bad-000000.png"), b"partial").unwrap();
        let seq2 = spawn_sequence_handle(
            &mut drain_stdin_exit_cmd(0, Some("seq-nonzero"), 5),
            pattern2.clone(),
        );
        fs::write(seq2.pattern.parent().unwrap().join("bad-000000.png"), b"staged").unwrap();
        assert!(seq2.finish(&CancellationToken::new()).is_err());
        assert_eq!(fs::read(dir.path().join("bad-000000.png")).unwrap(), b"partial");

        // Cancellation preserves existing destination files too.
        let pattern3 = dir.path().join("cancel-%06d.png");
        fs::write(dir.path().join("cancel-000000.png"), b"partial").unwrap();
        let seq3 = spawn_sequence_handle(
            &mut sleep_cmd(),
            pattern3.clone(),
        );
        fs::write(seq3.pattern.parent().unwrap().join("cancel-000000.png"), b"staged").unwrap();
        let cancel = CancellationToken::new();
        let canceller = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            canceller.cancel();
        });
        assert!(seq3.finish(&cancel).is_err());
        assert_eq!(fs::read(dir.path().join("cancel-000000.png")).unwrap(), b"partial");
    }

    #[test]
    fn subsequent_queued_export_starts_after_previous_mux_fails() {
        // Simulate the single-threaded export queue worker: one failed/cancelled
        // mux finalization must return promptly so the next queued job runs.
        enum Job {
            Cancelled(Box<StreamHandle>),
            Succeed(PathBuf, PathBuf),
        }
        let (tx, rx) = std::sync::mpsc::channel::<(Job, std::sync::mpsc::Sender<anyhow::Result<()>>)>();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            for (job, reply) in rx {
                let result = match job {
                    Job::Cancelled(handle) => {
                        handle
                            .finish_with_timeout(
                                &CancellationToken::new(),
                                Duration::from_millis(150),
                            )
                            .map(|_| ())
                    }
                    Job::Succeed(tmp, final_path) => spawn_stream_handle(
                        &mut drain_stdin_exit_cmd(0, None, 0),
                        tmp,
                        final_path,
                    )
                    .finish(&CancellationToken::new())
                    .map(|_| ()),
                };
                let _ = reply.send(result);
            }
            let _ = done_tx.send(());
        });

        let dir = tempfile::tempdir().unwrap();
        let first_final = dir.path().join("first.mp4");
        let first_tmp = first_final.with_extension("mp4.stream.tmp");
        fs::write(&first_tmp, b"stuck").unwrap();
        let first_handle = spawn_stream_handle(
            &mut sleep_cmd(),
            first_tmp.clone(),
            first_final.clone(),
        );
        let (r1_tx, r1_rx) = std::sync::mpsc::channel();
        tx.send((Job::Cancelled(Box::new(first_handle)), r1_tx)).unwrap();
        assert!(r1_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("first job must report within bounded time")
            .is_err());

        // Queue the second job while/after the first fails.
        let second_final = dir.path().join("second.mp4");
        let second_tmp = second_final.with_extension("mp4.stream.tmp");
        fs::write(&second_tmp, b"second-good").unwrap();
        let (r2_tx, r2_rx) = std::sync::mpsc::channel();
        tx.send((
            Job::Succeed(second_tmp.clone(), second_final.clone()),
            r2_tx,
        ))
        .unwrap();
        assert!(r2_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("subsequent queued export must start and complete")
            .is_ok());
        assert_eq!(fs::read(&second_final).unwrap(), b"second-good");
        drop(tx);
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("queue worker must exit cleanly once senders drop");
        worker.join().unwrap();
    }
}
