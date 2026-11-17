//! The preview segment encoder: an adapter over the packaged ffmpeg.
//!
//! The encoder owns a child process whose stdin is a raw RGBA stream. Each
//! frame is written in order; `finish` closes the stream and waits for the
//! encoder to exit, then reports the artifact's probe.
//!
//! Nothing here is shell-interpolated: the argv is a vector and the output
//! path is a single element, so a path can never inject an option.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

use crate::codec::{PreviewCodecPolicy, SegmentProbe};
use crate::error::PreviewError;
use crate::fps::FpsKey;

/// A preview segment encoder writing into a temp file.
pub struct PreviewSegmentEncoder {
    child: Child,
    stdin: Option<ChildStdin>,
    output: PathBuf,
    width: u32,
    height: u32,
    frames_written: u64,
    finished: bool,
}

impl PreviewSegmentEncoder {
    /// Start an encoder writing `output`.
    pub fn open(
        ffmpeg: &Path,
        output: &Path,
        width: u32,
        height: u32,
        fps: FpsKey,
        codec: &PreviewCodecPolicy,
    ) -> Result<Self, PreviewError> {
        let argv = codec.encoder_argv(width, height, fps, output);
        let mut cmd = Command::new(ffmpeg);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd
            .args(&argv)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| PreviewError::EncoderFailed(format!("spawn ffmpeg: {e}")))?;

        let stdin = child.stdin.take().ok_or_else(|| {
            PreviewError::EncoderFailed("ffmpeg did not expose a stdin pipe".into())
        })?;

        Ok(Self {
            child,
            stdin: Some(stdin),
            output: output.to_path_buf(),
            width,
            height,
            frames_written: 0,
            finished: false,
        })
    }

    /// The bytes one frame occupies.
    pub fn frame_bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }

    /// The number of frames written so far.
    pub fn frames_written(&self) -> u64 {
        self.frames_written
    }

    /// Write one RGBA frame.
    pub fn write_frame(&mut self, rgba: &[u8]) -> Result<(), PreviewError> {
        if self.finished {
            return Err(PreviewError::EncoderFailed(
                "the encoder was already finalized".into(),
            ));
        }
        let expected = self.frame_bytes();
        if rgba.len() != expected {
            return Err(PreviewError::EncoderFailed(format!(
                "frame is {} bytes, expected {expected}",
                rgba.len()
            )));
        }
        let stdin = self.stdin.as_mut().ok_or_else(|| {
            PreviewError::EncoderFailed("the encoder stdin was already closed".into())
        })?;
        stdin
            .write_all(rgba)
            .map_err(|e| PreviewError::EncoderFailed(format!("write frame: {e}")))?;
        self.frames_written += 1;
        Ok(())
    }

    /// Finalize the segment: close the stream, wait for the encoder and
    /// verify that it produced a file.
    pub fn finish(mut self) -> Result<PathBuf, PreviewError> {
        self.finished = true;
        // Dropping stdin closes the pipe, which tells ffmpeg the input
        // ended.
        self.stdin.take();

        let status = self
            .child
            .wait()
            .map_err(|e| PreviewError::EncoderFailed(format!("wait for ffmpeg: {e}")))?;
        if !status.success() {
            let mut stderr = String::new();
            if let Some(mut pipe) = self.child.stderr.take() {
                use std::io::Read;
                let _ = pipe.read_to_string(&mut stderr);
            }
            return Err(PreviewError::EncoderFailed(format!(
                "ffmpeg exited with {status}: {}",
                stderr.trim()
            )));
        }
        if !self.output.exists() {
            return Err(PreviewError::EncoderFailed(
                "ffmpeg reported success but produced no file".into(),
            ));
        }
        Ok(self.output.clone())
    }

    /// Abandon the segment. The temp file is left for the caller to remove.
    pub fn abort(mut self) {
        self.finished = true;
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for PreviewSegmentEncoder {
    fn drop(&mut self) {
        if !self.finished {
            self.stdin.take();
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Probe an encoded segment with ffprobe.
pub fn probe_segment(ffprobe: &Path, path: &Path) -> Result<SegmentProbe, PreviewError> {
    let mut cmd = Command::new(ffprobe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let output = cmd
        .args(PreviewCodecPolicy::probe_argv(path))
        .output()
        .map_err(|e| PreviewError::FfprobeUnavailable(e.to_string()))?;
    if !output.status.success() {
        return Err(PreviewError::DecoderFailed(format!(
            "ffprobe failed for {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    SegmentProbe::parse(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fps::FpsKey;

    #[test]
    fn encode_with_tmp_extension_succeeds_with_explicit_muxer_format() {
        let ffmpeg = Path::new("ffmpeg");
        let ffprobe = Path::new("ffprobe");
        let temp = std::env::temp_dir().join("test_segment_explicit_format.tmp");
        let policy = PreviewCodecPolicy::ProxyH264 { crf: 18 };
        let mut encoder = match PreviewSegmentEncoder::open(
            ffmpeg,
            &temp,
            16,
            16,
            FpsKey::from_fps(30.0).unwrap(),
            &policy,
        ) {
            Ok(e) => e,
            Err(_) => return, // if ffmpeg not installed in test environment
        };
        let frame = vec![0u8; 16 * 16 * 4];
        encoder.write_frame(&frame).unwrap();
        encoder.write_frame(&frame).unwrap();
        let final_path = encoder.finish().unwrap();
        let probe = probe_segment(ffprobe, &final_path).unwrap();
        probe
            .validate(16, 16, 2, policy.expected_pix_fmt())
            .unwrap();
        let _ = std::fs::remove_file(&final_path);
        assert_eq!(probe.frame_count, 2);
        assert_eq!(probe.width, 16);
        assert_eq!(probe.height, 16);
    }

    #[test]
    fn encode_and_probe_round_trip() {
        let ffmpeg = Path::new("ffmpeg");
        let ffprobe = Path::new("ffprobe");
        let temp = std::env::temp_dir().join("test_segment.mp4");
        let policy = PreviewCodecPolicy::ProxyH264 { crf: 18 };
        let mut encoder = match PreviewSegmentEncoder::open(
            ffmpeg,
            &temp,
            16,
            16,
            FpsKey::from_fps(30.0).unwrap(),
            &policy,
        ) {
            Ok(e) => e,
            Err(_) => return,
        };
        let frame = vec![0u8; 16 * 16 * 4];
        encoder.write_frame(&frame).unwrap();
        encoder.write_frame(&frame).unwrap();
        let final_path = encoder.finish().unwrap();
        let probe = probe_segment(ffprobe, &final_path).unwrap();
        probe
            .validate(16, 16, 2, policy.expected_pix_fmt())
            .unwrap();
        let _ = std::fs::remove_file(&final_path);
        assert_eq!(probe.frame_count, 2);
        assert_eq!(probe.width, 16);
        assert_eq!(probe.height, 16);
    }
}
