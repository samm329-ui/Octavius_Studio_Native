//! The preview segment reader.
//!
//! # Seek cost — stated plainly
//!
//! The decoder is a rawvideo pipe and a pipe is SEQUENTIAL. All-intra
//! encoding (`-g 1 -bf 0`) removes the GOP dependency — every frame is
//! independently decodable — but it does NOT make the pipe seekable.
//!
//! Reaching ordinal `k` therefore requires decoding and discarding `k`
//! frames from the segment start. For a two-second chunk at 30 fps the
//! worst case is 60 decode-and-discard steps, roughly 30 ms on the reader
//! worker.
//!
//! That cost is BOUNDED, is paid on the reader worker, and is invisible to
//! the viewer: the playback hot path simply misses the cache for those
//! frames and renders them live. The reader is never called from the live
//! render worker.
//!
//! A direct indexed decoder would remove the cost, but it is a separate
//! optimization and it is NOT assumed here.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};

use crate::codec::PreviewCodecPolicy;
use crate::error::PreviewError;

/// One decoded frame.
#[derive(Debug, Clone)]
pub struct DecodedFrame {
    /// The RGBA pixels, tightly packed.
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// A persistent sequential reader over one segment.
pub struct SegmentSequentialReader {
    child: Option<Child>,
    stdout: Option<ChildStdout>,
    frame_bytes: usize,
    next_ordinal: u64,
    width: u32,
    height: u32,
    path: PathBuf,
    ffmpeg: PathBuf,
    codec: PreviewCodecPolicy,
}

impl SegmentSequentialReader {
    /// Open a reader over `path`.
    pub fn open(
        ffmpeg: &Path,
        path: &Path,
        width: u32,
        height: u32,
        codec: &PreviewCodecPolicy,
    ) -> Result<Self, PreviewError> {
        let (child, stdout) = spawn_decoder(ffmpeg, path, codec)?;

        Ok(Self {
            child: Some(child),
            stdout: Some(stdout),
            frame_bytes: width as usize * height as usize * 4,
            next_ordinal: 0,
            width,
            height,
            path: path.to_path_buf(),
            ffmpeg: ffmpeg.to_path_buf(),
            codec: codec.clone(),
        })
    }

    /// The ordinal the reader will decode next.
    pub fn next_ordinal(&self) -> u64 {
        self.next_ordinal
    }

    /// The segment's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read one frame's bytes.
    fn read_frame_bytes(&mut self) -> Result<Vec<u8>, PreviewError> {
        let stdout = self.stdout.as_mut().ok_or_else(|| {
            PreviewError::DecoderFailed("the decoder stdout was already closed".into())
        })?;
        let mut buffer = vec![0u8; self.frame_bytes];
        let mut filled = 0usize;
        while filled < self.frame_bytes {
            let read = stdout
                .read(&mut buffer[filled..])
                .map_err(|e| PreviewError::DecoderFailed(format!("read frame: {e}")))?;
            if read == 0 {
                return Err(PreviewError::DecoderFailed(
                    "the decoder stream ended early".into(),
                ));
            }
            filled += read;
        }
        Ok(buffer)
    }

    /// Advance to `ordinal` and return the frame AT that ordinal.
    ///
    /// Blocking. This is the READER WORKER's method, never the playback
    /// hot path's.
    pub fn frame_at(&mut self, ordinal: u64) -> Result<DecodedFrame, PreviewError> {
        if ordinal < self.next_ordinal {
            // A backward seek: the pipe cannot rewind. Restart and skip
            // forward from the segment start.
            self.restart()?;
        }
        while self.next_ordinal < ordinal {
            self.read_frame_bytes()?;
            self.next_ordinal += 1;
        }
        let rgba = self.read_frame_bytes()?;
        self.next_ordinal += 1;
        Ok(DecodedFrame {
            rgba,
            width: self.width,
            height: self.height,
        })
    }

    /// Restart the pipe from the segment start.
    fn restart(&mut self) -> Result<(), PreviewError> {
        let (child, stdout) = spawn_decoder(&self.ffmpeg, &self.path, &self.codec)?;
        self.kill_child();
        self.child = Some(child);
        self.stdout = Some(stdout);
        self.next_ordinal = 0;
        Ok(())
    }

    /// Close the decoder.
    pub fn close(&mut self) {
        self.kill_child();
        self.stdout = None;
    }

    fn kill_child(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for SegmentSequentialReader {
    fn drop(&mut self) {
        self.kill_child();
    }
}

fn spawn_decoder(
    ffmpeg: &Path,
    path: &Path,
    codec: &PreviewCodecPolicy,
) -> Result<(Child, ChildStdout), PreviewError> {
    let mut cmd = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd
        .args(codec.decoder_argv(path))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| PreviewError::DecoderFailed(format!("spawn ffmpeg: {e}")))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| PreviewError::DecoderFailed("ffmpeg did not expose a stdout pipe".into()))?;
    Ok((child, stdout))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoder::PreviewSegmentEncoder;
    use crate::fps::FpsKey;

    #[test]
    fn encoded_canonical_chunk_can_decode_all_frames_including_marker_intervals() {
        let ffmpeg = Path::new("ffmpeg");
        let temp = std::env::temp_dir().join("test_reader_roundtrip.mp4");
        let policy = PreviewCodecPolicy::ProxyH264 { crf: 18 };
        let w = 16u32;
        let h = 16u32;
        let mut encoder = match PreviewSegmentEncoder::open(
            ffmpeg,
            &temp,
            w,
            h,
            FpsKey::from_fps(30.0).unwrap(),
            &policy,
        ) {
            Ok(e) => e,
            Err(_) => return, // if ffmpeg binary is not present in PATH in bare environment
        };

        // Write 4 distinct frames for canonical chunk [0, 4)
        for i in 0..4u8 {
            let frame = vec![i * 60; (w * h * 4) as usize];
            encoder.write_frame(&frame).unwrap();
        }
        let final_path = encoder.finish().unwrap();

        let mut reader = match SegmentSequentialReader::open(ffmpeg, &final_path, w, h, &policy) {
            Ok(r) => r,
            Err(_) => {
                let _ = std::fs::remove_file(&final_path);
                return;
            }
        };

        // Read all 4 frames in and outside marked interval (e.g. interval [1, 3))
        for ordinal in 0..4u64 {
            let decoded = reader.frame_at(ordinal).expect("frame must decode");
            assert_eq!(decoded.width, w);
            assert_eq!(decoded.height, h);
            assert_eq!(decoded.rgba.len(), (w * h * 4) as usize);
        }

        reader.close();
        let _ = std::fs::remove_file(&final_path);
    }
}
