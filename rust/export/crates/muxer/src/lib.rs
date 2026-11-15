use anyhow::{Context, Result};
use ner_encoder::EncodedChunk;
use ner_protocol::messages::ColorRange;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info};

// FFmpeg/ffprobe resolution is centralized in `ner_decoder::resolve_tool`
// (env override, bundled-next-to-exe, filesystem PATH scan, unix paths,
// where/which) so decode, mux and the native app use ONE resolver (Rule A).
pub mod profiles;

pub use profiles::{AudioBitDepth, IncompatibleFormat, MuxProfile};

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
    fps: u32,
    color_range: ColorRange,
    /// The resolved export target. Defaults to H.264/AAC in MP4, which is
    /// exactly what this type produced before the profile existed.
    profile: MuxProfile,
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

impl Mp4Muxer {
    pub fn new(width: u32, height: u32, fps: u32) -> Self {
        Self {
            width,
            height,
            fps,
            color_range: ColorRange::Full,
            profile: default_profile(),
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

        // Atomic write: write to temp file, rename on success.
        //
        // The temp name carries the real extension, because ffmpeg picks its
        // muxer from the OUTPUT filename's extension when `-f` is absent, and a
        // `foo.mov.tmp` would otherwise be muxed as something arbitrary. The
        // format is also passed explicitly, so this is belt and braces.
        let tmp_path = output.with_extension(format!("{}.tmp", self.profile.extension()));

        if let Some(cancel) = cancellation {
            if cancel.is_cancelled() {
                anyhow::bail!("Export cancelled");
            }
        }

        // Write audio to temp file if provided
        let audio_file = if let Some(samples) = audio_samples {
            if !samples.is_empty() {
                // Include a unique per-process nonce so two exports writing
                // to the same output folder cannot clobber each other's audio.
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
                Some(wav_path)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(cancel) = cancellation {
            if cancel.is_cancelled() {
                cleanup_temp(&audio_file);
                anyhow::bail!("Export cancelled");
            }
        }

        let ffmpeg_path = find_ffmpeg().context("ffmpeg not found for muxing")?;

        // Try streaming pipe first (faster, no PNG intermediates)
        match self.mux_streaming(frames, audio_file.as_deref(), &tmp_path, &ffmpeg_path) {
            Ok(()) => {
                // Atomic rename: temp → final
                fs::rename(&tmp_path, output).context("Failed to rename temp file to output")?;
                info!("MP4 created (streaming): {}", output_path);
                Ok(())
            }
            Err(e) => {
                debug!("Streaming mux failed ({}), falling back to PNG sequence", e);
                // Fallback: PNG sequence method
                self.mux_png_fallback(frames, audio_file.as_deref(), &tmp_path, &ffmpeg_path)?;
                fs::rename(&tmp_path, output).context("Failed to rename temp file to output")?;
                info!("MP4 created (PNG fallback): {}", output_path);
                Ok(())
            }
        }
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
        let dir = pattern.parent().unwrap_or(Path::new("."));
        let stem = pattern
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .split('%')
            .next()
            .unwrap_or_default()
            .to_string();
        let extension = self.profile.extension();
        let written = fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| {
                        let name = e.file_name();
                        let name = name.to_string_lossy();
                        name.starts_with(&stem) && name.ends_with(extension)
                    })
                    .count()
            })
            .unwrap_or(0);
        anyhow::ensure!(
            written > 0,
            "the sequence export produced no files at '{pattern_str}'"
        );
        info!("Picture sequence written: {written} frames ({pattern_str})");
        Ok(())
    }

    /// Stream raw RGBA into ffmpeg's `image2` muxer, one picture per frame.
    fn mux_sequence_streaming(
        &self,
        frames: &[EncodedChunk],
        pattern: &Path,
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
            .arg(self.fps.to_string())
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
            .arg(pattern)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .context("Failed to spawn ffmpeg for sequence export")?;
        {
            let stdin = child
                .stdin
                .as_mut()
                .context("Failed to open ffmpeg stdin")?;
            use std::io::Write;
            for frame in frames {
                stdin
                    .write_all(&frame.rgba)
                    .context("Failed to write frame to ffmpeg stdin")?;
            }
        }
        let status = child
            .wait()
            .context("Failed to wait for ffmpeg sequence export")?;
        if !status.success() {
            anyhow::bail!("ffmpeg sequence export failed with status: {status}");
        }
        Ok(())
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
            .arg(self.fps.to_string())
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
        audio_path: Option<&Path>,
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
            .arg(self.fps.to_string())
            .arg("-i")
            .arg("pipe:0");

        if let Some(audio) = audio_path {
            cmd.arg("-i").arg(audio);
        }

        self.push_video_args(&mut cmd);
        self.push_audio_args(&mut cmd, audio_path.is_some());

        if let Some(format) = self.profile.ffmpeg_format() {
            cmd.arg("-f").arg(format);
        }

        cmd.arg(output_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .context("Failed to spawn ffmpeg for streaming mux")?;

        let stdin = child
            .stdin
            .as_mut()
            .context("Failed to open ffmpeg stdin")?;

        use std::io::Write;
        for frame in frames {
            stdin
                .write_all(&frame.rgba)
                .context("Failed to write frame to ffmpeg stdin")?;
        }

        let status = child
            .wait()
            .context("Failed to wait for ffmpeg streaming mux")?;

        if !status.success() {
            anyhow::bail!("ffmpeg streaming mux failed with status: {}", status);
        }

        Ok(())
    }

    /// Fallback: write PNGs to disk, then invoke ffmpeg (original method).
    fn mux_png_fallback(
        &self,
        frames: &[EncodedChunk],
        audio_path: Option<&Path>,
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
            .arg(self.fps.to_string())
            .arg("-i")
            .arg(frames_dir.join("frame_%06d.png"));

        if let Some(audio) = audio_path {
            cmd.arg("-i").arg(audio);
        }

        self.push_video_args(&mut cmd);
        self.push_audio_args(&mut cmd, audio_path.is_some());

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
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent).context("Failed to create output directory")?;
        }
        let tmp_path = output.with_extension(format!("{}.stream.tmp", self.profile.extension()));
        let _ = fs::remove_file(&tmp_path);

        let audio_file = if let Some((samples, sr, ch)) = audio {
            if !samples.is_empty() {
                let wav_path = output
                    .parent()
                    .unwrap_or(Path::new("."))
                    .join(format!("audio_stream_{}.wav", std::process::id()));
                write_wav(&wav_path, samples, sr, ch)?;
                Some(wav_path)
            } else {
                None
            }
        } else {
            None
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
            .arg(self.fps.to_string())
            .arg("-i")
            .arg("pipe:0");
        if let Some(audio) = &audio_file {
            cmd.arg("-i").arg(audio);
        }
        // `-threads 1` goes before the codec block so the determinism flag
        // cannot be reordered after the encoder by a later append.
        if deterministic {
            cmd.arg("-threads").arg("1");
        }
        self.push_video_args(&mut cmd);
        self.push_audio_args(&mut cmd, audio_file.is_some());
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
        anyhow::ensure!(
            rgba.len() >= self.frame_bytes,
            "frame size mismatch: expected {} bytes, got {}",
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
    pub fn finish(mut self) -> Result<std::path::PathBuf> {
        self.drop_stdin();
        let mut child = self.child.take().context("stream already finished")?;
        let status = child
            .wait()
            .context("Failed to wait for ffmpeg streaming encode")?;
        let stderr = self
            .stderr_drain
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        self.cleanup_audio();
        if !status.success() {
            let _ = fs::remove_file(&self.tmp_path);
            anyhow::bail!(
                "ffmpeg streaming encode failed: {}",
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
            .arg(self.fps.to_string())
            .arg("-i")
            .arg("pipe:0");
        for arg in prores_profile().video_args() {
            cmd.arg(arg);
        }
        cmd.arg("-f")
            .arg("mov")
            .arg(output_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .context("Failed to spawn ffmpeg for ProRes streaming")?;
        let mut stdin = child.stdin.take().context("Failed to open ffmpeg stdin")?;
        use std::io::Write;
        for frame in frames {
            stdin
                .write_all(&frame.rgba)
                .context("Failed to write frame to ffmpeg")?;
        }
        drop(stdin);
        let output = child
            .wait_with_output()
            .context("Failed to wait for ffmpeg ProRes")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("ffmpeg ProRes streaming failed: {}", stderr);
        }
        Ok(())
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
            .arg(self.fps.to_string())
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

fn cleanup_temp(audio_file: &Option<std::path::PathBuf>) {
    if let Some(path) = audio_file {
        let _ = fs::remove_file(path);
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
