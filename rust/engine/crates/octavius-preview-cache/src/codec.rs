//! The preview segment codec policy.
//!
//! # Why all-intra
//!
//! Preview segments are decoded by a **sequential** rawvideo pipe. A pipe
//! cannot seek, so the only way to make "decoded ordinal == timeline frame"
//! true is to make every frame independently decodable AND to keep the
//! encoder from reordering frames:
//!
//! ```text
//! -g 1    every frame is an IDR keyframe
//! -bf 0   no B-frames, so decode order == presentation order
//! ```
//!
//! With those two flags the k-th decoded frame IS timeline frame
//! `chunk.start + k` — no PTS parsing, no reordering, no ±1 drift.
//!
//! All-intra does NOT make the pipe seekable. Reaching ordinal `k` still
//! means decoding and discarding `k` frames; that cost is bounded by the
//! chunk length and paid on the reader worker, never on the playback hot
//! path. See `reader.rs`.
//!
//! # Frame-sync policy
//!
//! The input is `-framerate <fps>` rawvideo and the default output mode is
//! `cfr`, which RESAMPLES to a constant frame rate and can therefore
//! duplicate or drop frames. `-fps_mode passthrough` preserves the exact
//! input frame count, which is what makes the ordinal mapping exact.

use std::ffi::OsString;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::PreviewError;
use crate::fps::FpsKey;

/// Bump when the encoder arguments change in a way that alters the bytes.
pub const CODEC_PROFILE_VERSION: u32 = 1;

/// The codec families a preview segment may use.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PreviewCodecPolicy {
    /// Lossless FFV1 in Matroska.
    ///
    /// PIXEL-EXACT: a renderer → encode → decode round trip returns the
    /// identical RGBA bytes. This is the profile the pixel-equality tests
    /// use. It is large on disk and slower to decode than H.264.
    LosslessFfV1,
    /// All-intra H.264 in MP4. The production proxy. LOSSY.
    ProxyH264 {
        /// The x264 quality factor. Lower is better quality and bigger.
        crf: u8,
    },
}

impl Default for PreviewCodecPolicy {
    fn default() -> Self {
        Self::ProxyH264 { crf: 18 }
    }
}

impl PreviewCodecPolicy {
    /// The stable codec id used in the cache key and the manifest.
    pub fn codec_id(&self) -> &'static str {
        match self {
            Self::LosslessFfV1 => "ffv1",
            Self::ProxyH264 { .. } => "h264",
        }
    }

    /// The container extension.
    pub fn extension(&self) -> &'static str {
        match self {
            Self::LosslessFfV1 => "mkv",
            Self::ProxyH264 { .. } => "mp4",
        }
    }

    /// The pixel format the decoder will report.
    pub fn expected_pix_fmt(&self) -> &'static str {
        match self {
            // FFV1 with yuv444p keeps full chroma.
            Self::LosslessFfV1 => "yuv444p",
            Self::ProxyH264 { .. } => "yuv420p",
        }
    }

    /// The dimensions this codec can legally carry.
    ///
    /// `yuv420p` REQUIRES EVEN width AND height. FFV1 with `yuv444p`
    /// accepts any dimension. The profile's dimensions are the CONSTRAINED
    /// ones — applied BEFORE the profile hash — so the artifact and the key
    /// always agree. We never silently encode a different size than the
    /// profile claims.
    pub fn constrain_dimensions(&self, width: u32, height: u32) -> (u32, u32) {
        match self {
            Self::LosslessFfV1 => (width.max(1), height.max(1)),
            Self::ProxyH264 { .. } => (width.max(2) & !1, height.max(2) & !1),
        }
    }

    /// The ffmpeg argv that encodes a raw RGBA stream into this codec.
    ///
    /// A VECTOR — never a shell string. No argument is ever interpolated
    /// into a command line, so no filename can inject an option.
    pub fn encoder_argv(
        &self,
        width: u32,
        height: u32,
        fps: FpsKey,
        output: &Path,
    ) -> Vec<OsString> {
        let mut argv: Vec<OsString> = vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-nostdin".into(),
            // INPUT: raw RGBA frames on stdin.
            "-f".into(),
            "rawvideo".into(),
            "-pixel_format".into(),
            "rgba".into(),
            "-video_size".into(),
            format!("{width}x{height}").into(),
            "-framerate".into(),
            format!("{}", fps.as_f64()).into(),
            "-i".into(),
            "pipe:0".into(),
            "-an".into(),
        ];
        match self {
            Self::LosslessFfV1 => {
                argv.extend([
                    "-c:v".into(),
                    "ffv1".into(),
                    "-level".into(),
                    "3".into(),
                    "-pix_fmt".into(),
                    "yuv444p".into(),
                    "-f".into(),
                    "matroska".into(),
                ]);
            }
            Self::ProxyH264 { crf } => {
                argv.extend([
                    "-c:v".into(),
                    "libx264".into(),
                    "-preset".into(),
                    "veryfast".into(),
                    "-crf".into(),
                    crf.to_string().into(),
                    // ALL INTRA: every frame is an IDR keyframe.
                    "-g".into(),
                    "1".into(),
                    // NO B-FRAMES: decode order == presentation order.
                    "-bf".into(),
                    "0".into(),
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                    "-f".into(),
                    "mp4".into(),
                ]);
            }
        }
        // Frame-sync policy: PASSTHROUGH, never `cfr`.
        argv.extend(["-fps_mode".into(), "passthrough".into()]);
        argv.extend(["-y".into(), output.into()]);
        argv
    }

    /// The argv used to decode a segment back into raw RGBA.
    ///
    /// `-fps_mode passthrough` on the OUTPUT side too, so the decoder emits
    /// exactly the frames that were encoded.
    pub fn decoder_argv(&self, input: &Path) -> Vec<OsString> {
        vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-nostdin".into(),
            "-i".into(),
            input.into(),
            "-f".into(),
            "rawvideo".into(),
            "-pix_fmt".into(),
            "rgba".into(),
            "-fps_mode".into(),
            "passthrough".into(),
            "pipe:1".into(),
        ]
    }

    /// The argv used to probe an encoded segment.
    pub fn probe_argv(input: &Path) -> Vec<OsString> {
        vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-count_frames".into(),
            "-select_streams".into(),
            "v:0".into(),
            "-show_entries".into(),
            "stream=width,height,nb_read_frames,pix_fmt,r_frame_rate,codec_name".into(),
            "-of".into(),
            "default=noprint_wrappers=1".into(),
            input.into(),
        ]
    }

    /// The argv used to list the encoders this ffmpeg build supports.
    pub fn encoder_list_argv() -> Vec<OsString> {
        vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-encoders".into(),
        ]
    }

    /// Whether this ffmpeg build can encode the policy's codec.
    ///
    /// Probed once at startup so an unsupported codec is a TYPED error at
    /// profile-build time rather than a mystery failure mid-bake.
    pub fn is_available(&self, ffmpeg: &Path) -> bool {
        let mut cmd = std::process::Command::new(ffmpeg);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let output = cmd
            .args(Self::encoder_list_argv())
            .output();
        let Ok(output) = output else { return false };
        if !output.status.success() {
            return false;
        }
        let listing = String::from_utf8_lossy(&output.stdout);
        let needle = match self {
            Self::LosslessFfV1 => "ffv1",
            Self::ProxyH264 { .. } => "libx264",
        };
        listing.lines().any(|line| line.contains(needle))
    }
}

/// What a probe of an encoded segment reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentProbe {
    pub width: u32,
    pub height: u32,
    pub frame_count: u64,
    pub pix_fmt: String,
    pub r_frame_rate: String,
    pub codec_name: String,
}

impl SegmentProbe {
    /// Parse ffprobe's `key=value` output.
    pub fn parse(stdout: &str) -> Result<Self, PreviewError> {
        let mut width = None;
        let mut height = None;
        let mut frame_count = None;
        let mut pix_fmt = None;
        let mut r_frame_rate = None;
        let mut codec_name = None;

        for line in stdout.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "width" => width = value.parse::<u32>().ok(),
                "height" => height = value.parse::<u32>().ok(),
                "nb_read_frames" => frame_count = value.parse::<u64>().ok(),
                "pix_fmt" => pix_fmt = Some(value.to_string()),
                "r_frame_rate" => r_frame_rate = Some(value.to_string()),
                "codec_name" => codec_name = Some(value.to_string()),
                _ => {}
            }
        }

        Ok(Self {
            width: width.ok_or_else(|| {
                PreviewError::Serialization("probe did not report a width".into())
            })?,
            height: height.ok_or_else(|| {
                PreviewError::Serialization("probe did not report a height".into())
            })?,
            frame_count: frame_count.ok_or_else(|| {
                PreviewError::Serialization("probe did not report a frame count".into())
            })?,
            pix_fmt: pix_fmt.unwrap_or_default(),
            r_frame_rate: r_frame_rate.unwrap_or_default(),
            codec_name: codec_name.unwrap_or_default(),
        })
    }

    /// Validate the probe against the profile that produced the artifact.
    ///
    /// A manifest may only say `Ready` after every one of these passes.
    pub fn validate(
        &self,
        expected_width: u32,
        expected_height: u32,
        expected_frame_count: u64,
        expected_pix_fmt: &str,
    ) -> Result<(), PreviewError> {
        if self.frame_count != expected_frame_count {
            return Err(PreviewError::FrameCountMismatch {
                actual: self.frame_count,
                expected: expected_frame_count,
            });
        }
        if self.width != expected_width || self.height != expected_height {
            return Err(PreviewError::DimensionMismatch {
                actual_w: self.width,
                actual_h: self.height,
                expected_w: expected_width,
                expected_h: expected_height,
            });
        }
        if self.pix_fmt != expected_pix_fmt {
            return Err(PreviewError::PixelFormatMismatch {
                actual: self.pix_fmt.clone(),
                expected: expected_pix_fmt.to_string(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h264_constrains_dimensions_to_even() {
        let policy = PreviewCodecPolicy::ProxyH264 { crf: 18 };
        assert_eq!(policy.constrain_dimensions(1281, 721), (1280, 720));
        assert_eq!(policy.constrain_dimensions(1280, 720), (1280, 720));
        assert_eq!(policy.constrain_dimensions(1, 1), (2, 2));
    }

    #[test]
    fn ffv1_accepts_any_dimensions() {
        let policy = PreviewCodecPolicy::LosslessFfV1;
        assert_eq!(policy.constrain_dimensions(1281, 721), (1281, 721));
    }

    #[test]
    fn encoder_argv_requests_all_intra_and_passthrough() {
        let policy = PreviewCodecPolicy::ProxyH264 { crf: 18 };
        let argv = policy.encoder_argv(
            1280,
            720,
            FpsKey::from_fps(30.0).unwrap(),
            Path::new("o.mp4"),
        );
        let text: Vec<String> = argv
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            text.windows(2).any(|w| w == ["-g", "1"]),
            "must request all-intra"
        );
        assert!(
            text.windows(2).any(|w| w == ["-bf", "0"]),
            "must disable b-frames"
        );
        assert!(
            text.windows(2).any(|w| w == ["-fps_mode", "passthrough"]),
            "must not resample the frame rate"
        );
        assert!(
            text.windows(2).any(|w| w == ["-pixel_format", "rgba"]),
            "the rawvideo input is RGBA"
        );
    }

    #[test]
    fn encoder_argv_never_builds_a_shell_string() {
        let policy = PreviewCodecPolicy::ProxyH264 { crf: 18 };
        let argv = policy.encoder_argv(
            1280,
            720,
            FpsKey::from_fps(30.0).unwrap(),
            Path::new("weird; rm -rf /.mp4"),
        );
        // The output path is exactly ONE argv element — it cannot be
        // reinterpreted as a shell command.
        assert_eq!(argv.last().unwrap(), &OsString::from("weird; rm -rf /.mp4"));
    }

    #[test]
    fn probe_parses_ffprobe_output() {
        let stdout = "width=1280\nheight=720\nnb_read_frames=60\npix_fmt=yuv420p\nr_frame_rate=30/1\ncodec_name=h264\n";
        let probe = SegmentProbe::parse(stdout).unwrap();
        assert_eq!(probe.width, 1280);
        assert_eq!(probe.height, 720);
        assert_eq!(probe.frame_count, 60);
        assert_eq!(probe.pix_fmt, "yuv420p");
    }

    #[test]
    fn probe_validation_rejects_a_wrong_frame_count() {
        let probe = SegmentProbe {
            width: 1280,
            height: 720,
            frame_count: 59,
            pix_fmt: "yuv420p".into(),
            r_frame_rate: "30/1".into(),
            codec_name: "h264".into(),
        };
        assert!(matches!(
            probe.validate(1280, 720, 60, "yuv420p"),
            Err(PreviewError::FrameCountMismatch {
                actual: 59,
                expected: 60
            })
        ));
    }

    #[test]
    fn probe_validation_rejects_a_wrong_dimension() {
        let probe = SegmentProbe {
            width: 1280,
            height: 720,
            frame_count: 60,
            pix_fmt: "yuv420p".into(),
            r_frame_rate: "30/1".into(),
            codec_name: "h264".into(),
        };
        assert!(matches!(
            probe.validate(1281, 720, 60, "yuv420p"),
            Err(PreviewError::DimensionMismatch { .. })
        ));
    }
}
