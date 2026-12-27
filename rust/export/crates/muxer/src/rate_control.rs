//! Encoder-specific rate control and advanced encode options.
//!
//! CBR, VBR and CQ are NOT interchangeable. libx264 takes `-crf`/`-b:v`/
//! `-maxrate`/`-bufsize`; NVENC takes `-rc cbr`; VP9 needs `-b:v 0` for true
//! constant quality; ProRes and DNx are intra-frame and have no rate mode at
//! all. Every mapping lives here so a mode is either correctly translated or
//! explicitly refused — never silently ignored.

use ner_protocol::export_config::{AccelMode, RateControl};
use ner_protocol::messages::VideoCodec;

/// The quality scale an encoder actually understands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualityScale {
    /// Lowest numeric quality (best picture, biggest file).
    pub min: f64,
    /// Highest numeric quality (smallest file).
    pub max: f64,
    /// Default numeric value.
    pub default: f64,
    /// Encoder parameter name.
    pub parameter: &'static str,
}

pub fn quality_scale(codec: VideoCodec) -> Option<QualityScale> {
    match codec {
        VideoCodec::H264 | VideoCodec::H265 => Some(QualityScale {
            min: 0.0,
            max: 51.0,
            default: 18.0,
            parameter: "crf",
        }),
        VideoCodec::Av1 | VideoCodec::Vp9 => Some(QualityScale {
            min: 0.0,
            max: 63.0,
            default: 30.0,
            parameter: "crf",
        }),
        VideoCodec::Vp8 | VideoCodec::Mpeg4 | VideoCodec::Mpeg2 => Some(QualityScale {
            min: 1.0,
            max: 31.0,
            default: 10.0,
            parameter: "q:v",
        }),
        _ => None, // intra-frame / lossless: quality is the profile
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RateControlError {
    /// The selected encoder has no such mode (e.g. CBR on ProRes).
    UnsupportedMode { codec: VideoCodec, mode: RateControl },
    MissingTarget,
    InvalidBitrate,
    InvalidCodecOption { codec: VideoCodec, option: &'static str },
}

impl std::fmt::Display for RateControlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedMode { codec, mode } => write!(
                f,
                "{:?} rate control is not supported by {:?}",
                mode, codec
            ),
            Self::MissingTarget => write!(f, "target bitrate is required"),
            Self::InvalidBitrate => write!(f, "bitrate must be greater than zero"),
            Self::InvalidCodecOption { codec, option } => write!(f, "unsupported {option} for {codec:?}"),
        }
    }
}
impl std::error::Error for RateControlError {}

/// Advanced encoding options carried by the canonical config. `Default` means
/// "exactly the historical behaviour", so every existing caller and test is
/// unchanged by adding this to `MuxProfile`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EncodeOptions {
    pub rate_control: Option<RateControl>,
    pub target_bitrate_kbps: Option<u32>,
    pub max_bitrate_kbps: Option<u32>,
    pub buffer_size_kb: Option<u32>,
    pub quality: Option<f64>,
    pub profile: Option<String>,
    pub level: Option<String>,
    pub gop_size: Option<u32>,
    pub preset: Option<String>,
    pub accel: Option<AccelMode>,
    pub pixel_format: Option<String>,
    pub faststart: bool,
    pub color_space: Option<String>,
    pub color_primaries: Option<String>,
    pub color_transfer: Option<String>,
    pub audio_bitrate_kbps: Option<u32>,
    pub audio_sample_rate: Option<u32>,
    pub audio_channels: Option<u16>,
    pub audio_pcm_bit_depth: Option<u32>,
}

fn token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
}

impl EncodeOptions {
    /// Reject invalid options before starting the encoder. H.264 and HEVC
    /// use different profile and level vocabularies.
    pub fn validate_codec_options(&self, codec: VideoCodec) -> Result<(), RateControlError> {
        let invalid = |option| RateControlError::InvalidCodecOption { codec, option };
        if self.profile.as_deref().is_some_and(|value| !token(value)) {
            return Err(invalid("profile"));
        }
        if self.level.as_deref().is_some_and(|value| !token(value)) {
            return Err(invalid("level"));
        }
        if let Some(profile) = self.profile.as_deref() {
            let allowed: Option<&[&str]> = match codec {
                VideoCodec::H264 => Some(&["baseline", "main", "high", "high10", "high422", "high444"]),
                VideoCodec::H265 => Some(&["main", "main10", "mainstillpicture"]),
                _ => None,
            };
            if allowed.is_some_and(|values| !values.iter().any(|v| v.eq_ignore_ascii_case(profile))) {
                return Err(invalid("profile"));
            }
        }
        if let Some(level) = self.level.as_deref() {
            let allowed: Option<&[&str]> = match codec {
                VideoCodec::H264 => Some(&["1", "1b", "1.1", "1.2", "1.3", "2", "2.1", "2.2", "3", "3.1", "3.2", "4", "4.1", "4.2", "5", "5.1", "5.2", "6", "6.1", "6.2"]),
                VideoCodec::H265 => Some(&["1", "2", "2.1", "3", "3.1", "4", "4.1", "5", "5.1", "5.2", "6", "6.1", "6.2"]),
                _ => None,
            };
            if allowed.is_some_and(|values| !values.contains(&level)) {
                return Err(invalid("level"));
            }
        }
        Ok(())
    }
    /// Whether these options change the legacy CRF default.
    pub fn overrides_quality(&self) -> bool {
        self.quality.is_some()
            || matches!(self.rate_control, Some(RateControl::Cbr | RateControl::Vbr))
    }

    /// CRF value for quality-based encoding, mapped onto the encoder's scale.
    pub fn crf(&self, codec: VideoCodec, fallback: Option<&str>) -> Option<String> {
        if matches!(self.rate_control, Some(RateControl::Cbr | RateControl::Vbr)) {
            return None;
        }
        let Some(q) = self.quality else {
            return fallback.map(str::to_string);
        };
        let Some(scale) = quality_scale(codec) else {
            return None;
        };
        let q = q.clamp(0.0, 100.0);
        let value = scale.max - (q / 100.0) * (scale.max - scale.min);
        Some(format!("{value:.0}"))
    }

    /// Rate-control arguments for the resolved encoder. Empty for quality mode:
    /// the CRF value is emitted by `crf`.
    pub fn rate_args(
        &self,
        codec: VideoCodec,
        encoder: &str,
    ) -> Result<Vec<String>, RateControlError> {
        let mode = self.rate_control.unwrap_or(RateControl::Cq);
        if mode == RateControl::Cq {
            return Ok(Vec::new());
        }
        if matches!(
            codec,
            VideoCodec::Prores422
                | VideoCodec::Prores422Lt
                | VideoCodec::Prores422Hq
                | VideoCodec::Prores4444
                | VideoCodec::Prores4444Xq
                | VideoCodec::ProresRaw
                | VideoCodec::DnxHd
                | VideoCodec::DnxHr
                | VideoCodec::DnxHrLb
                | VideoCodec::Uncompressed
        ) {
            return Err(RateControlError::UnsupportedMode { codec, mode });
        }
        let target = self
            .target_bitrate_kbps
            .ok_or(RateControlError::MissingTarget)?;
        if target == 0 {
            return Err(RateControlError::InvalidBitrate);
        }
        let hardware = encoder.contains("nvenc") || encoder.contains("qsv") || encoder.contains("amf");
        let mut args = Vec::new();
        if hardware && encoder.contains("nvenc") {
            args.push("-rc".to_string());
            args.push(if mode == RateControl::Cbr { "cbr" } else { "vbr" }.to_string());
        }
        args.push("-b:v".to_string());
        args.push(format!("{target}k"));
        if mode == RateControl::Cbr {
            args.push("-minrate".to_string());
            args.push(format!("{target}k"));
            args.push("-maxrate".to_string());
            args.push(format!("{target}k"));
            let buffer = self.buffer_size_kb.unwrap_or(target);
            args.push("-bufsize".to_string());
            args.push(format!("{buffer}k"));
        } else if let Some(max) = self.max_bitrate_kbps {
            args.push("-maxrate".to_string());
            args.push(format!("{max}k"));
            let buffer = self.buffer_size_kb.unwrap_or(max.saturating_mul(2));
            args.push("-bufsize".to_string());
            args.push(format!("{buffer}k"));
        }
        Ok(args)
    }

    /// GOP/keyframe settings emitted only when the user chose them.
    pub fn gop_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(gop) = self.gop_size {
            if gop > 0 {
                args.push("-g".to_string());
                args.push(gop.to_string());
            }
        }
        args
    }

    /// Profile, level and pixel-format overrides. Values are token-checked:
    /// arbitrary text never reaches a shell command.
    pub fn codec_args(&self, pixel_format: &str) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(p) = &self.profile {
            if token(p) {
                args.push("-profile:v".to_string());
                args.push(p.clone());
            }
        }
        if let Some(level) = &self.level {
            if token(level) {
                args.push("-level".to_string());
                args.push(level.clone());
            }
        }
        if let Some(pix) = &self.pixel_format {
            if token(pix) && pix != pixel_format {
                args.push("-pix_fmt".to_string());
                args.push(pix.clone());
            }
        }
        args
    }

    /// Colour metadata. These tag the encoded stream; SDR values only.
    pub fn color_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        for (flag, value) in [
            ("-colorspace", &self.color_space),
            ("-color_primaries", &self.color_primaries),
            ("-color_trc", &self.color_transfer),
        ] {
            if let Some(v) = value {
                if token(v) {
                    args.push(flag.to_string());
                    args.push(v.clone());
                }
            }
        }
        args
    }

    pub fn faststart_args(&self) -> Vec<String> {
        if self.faststart {
            vec!["-movflags".to_string(), "+faststart".to_string()]
        } else {
            Vec::new()
        }
    }

    /// Override the fixed audio defaults with the canonical config values.
    pub fn audio_args(&self, base: &[String]) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        let mut i = 0;
        while i < base.len() {
            if base[i] == "-b:a" && i + 1 < base.len() {
                let value = self
                    .audio_bitrate_kbps
                    .map(|b| format!("{b}k"))
                    .unwrap_or_else(|| base[i + 1].clone());
                args.push("-b:a".to_string());
                args.push(value);
                i += 2;
            } else {
                args.push(base[i].clone());
                i += 1;
            }
        }
        if let Some(rate) = self.audio_sample_rate {
            args.push("-ar".to_string());
            args.push(rate.to_string());
        }
        if let Some(channels) = self.audio_channels {
            args.push("-ac".to_string());
            args.push(channels.to_string());
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_maps_to_the_encoders_own_scale() {
        let mut o = EncodeOptions::default();
        o.quality = Some(100.0);
        assert_eq!(o.crf(VideoCodec::H264, None).as_deref(), Some("0"));
        o.quality = Some(0.0);
        assert_eq!(o.crf(VideoCodec::H264, None).as_deref(), Some("51"));
        assert_eq!(o.crf(VideoCodec::Prores422Hq, None), None);
    }

    #[test]
    fn cbr_emits_target_and_buffer() {
        let mut o = EncodeOptions::default();
        o.rate_control = Some(RateControl::Cbr);
        o.target_bitrate_kbps = Some(8000);
        let args = o.rate_args(VideoCodec::H264, "libx264").expect("cbr");
        assert!(args.windows(2).any(|w| w == ["-b:v", "8000k"]));
        assert!(args.windows(2).any(|w| w == ["-bufsize", "8000k"]));
    }

    #[test]
    fn intra_frame_codecs_refuse_bitrate_modes() {
        let mut o = EncodeOptions::default();
        o.rate_control = Some(RateControl::Vbr);
        o.target_bitrate_kbps = Some(1000);
        assert!(matches!(
            o.rate_args(VideoCodec::Prores422, "prores_ks"),
            Err(RateControlError::UnsupportedMode { .. })
        ));
    }

    #[test]
    fn vbr_uses_max_and_buffer() {
        let mut o = EncodeOptions::default();
        o.rate_control = Some(RateControl::Vbr);
        o.target_bitrate_kbps = Some(6000);
        o.max_bitrate_kbps = Some(9000);
        o.buffer_size_kb = Some(18000);
        let args = o.rate_args(VideoCodec::H265, "libx265").expect("vbr");
        assert!(args.windows(2).any(|w| w == ["-maxrate", "9000k"]));
        assert!(args.windows(2).any(|w| w == ["-bufsize", "18000k"]));
    }
}
