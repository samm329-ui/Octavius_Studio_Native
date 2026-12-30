//! Canonical export configuration.
//!
//! `ExportSettings` is the legacy wire contract: eight flat fields, every
//! older client still speaks it. This module is the DOMAIN model — one owner
//! for every setting the workspace exposes. Both directions are explicit:
//! old clients are adapted in, and legacy callers can still be served out.
//!
//! Container, video codec and audio codec are separate values. The legal
//! combinations are owned by `ner_muxer::profiles`, not here; this type only
//! validates intrinsic bounds (dimensions, rate, bitrate consistency).

use serde::{Deserialize, Serialize};

use crate::messages::{AudioCodec, ColorRange, Container, ExportSettings, Quality, VideoCodec};
use crate::rendering_profile::RenderingProfile;

pub const EXPORT_CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RateControl {
    /// Constant bitrate: target only; max and buffer mirror the target.
    Cbr,
    /// Variable bitrate: target, optional maximum and buffer.
    Vbr,
    /// Constant quality: encoder-specific quality scale, no fixed bitrate.
    Cq,
}

impl Default for RateControl {
    fn default() -> Self {
        Self::Cq
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AccelMode {
    #[default]
    Auto,
    Hardware,
    Software,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ChannelLayout {
    Mono,
    #[default]
    Stereo,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoConfig {
    pub enabled: bool,
    pub codec: VideoCodec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    pub width: u32,
    pub height: u32,
    pub frame_rate: f64,
    pub rate_control: RateControl,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_bitrate_kbps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bitrate_kbps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buffer_size_kb: Option<u32>,
    /// 0..100, higher means better quality. Mapped to the encoder's own
    /// quality scale by `ner_muxer::rate_control`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gop_size: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    pub accel: AccelMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<String>,
    /// Backend selection. `None` and `"ffmpeg"` keep the historical path.
    /// Unknown values are refused, never silently downgraded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioConfig {
    pub enabled: bool,
    pub codec: AudioCodec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: u32,
    pub channels: ChannelLayout,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_depth: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessingConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_space: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primaries: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix: Option<String>,
    /// Only ever true when the encoder and the pixel pipeline both support it.
    #[serde(default)]
    pub hdr: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputConfig {
    pub directory: String,
    pub filename: String,
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportConfiguration {
    pub version: u32,
    pub container: Container,
    pub video: VideoConfig,
    pub audio: AudioConfig,
    #[serde(default)]
    pub processing: ProcessingConfig,
    pub output: OutputConfig,
    /// Working precision for the production render. This is independent of
    /// the final delivery format: `Rgba16FloatQuality` preserves FP16 through
    /// the renderer and canonical bridge, then converts explicitly at the
    /// RGBA8 encoder boundary. Older configs omit it and default to RGBA8.
    #[serde(default)]
    pub rendering_profile: RenderingProfile,
}

/// Intrinsic configuration errors. Container/codec incompatibility is a
/// `ner_muxer::IncompatibleFormat`, not one of these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    UnsupportedVersion(u32),
    InvalidDimensions,
    InvalidFrameRate,
    MissingTargetBitrate,
    MaxBelowTarget,
    InvalidBitrate,
    InvalidSampleRate,
    InvalidAudioBitDepth,
    InvalidQuality,
    HdrUnsupported,
    PrecisionUnsupported,
    ColorMetadataUnsupported,
    UnknownBackend(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedVersion(v) => write!(f, "unsupported export config version {v}"),
            Self::InvalidDimensions => write!(f, " width and height must both be greater than zero"),
            Self::InvalidFrameRate => write!(f, "frame rate must be finite and greater than zero"),
            Self::MissingTargetBitrate => {
                write!(f, "{} requires a target bitrate", "bitrate mode")
            }
            Self::MaxBelowTarget => write!(f, "maximum bitrate must be >= target bitrate"),
            Self::InvalidBitrate => write!(f, "bitrate must be greater than zero"),
            Self::InvalidSampleRate => write!(f, "sample rate must be 44100 or 48000 Hz"),
            Self::InvalidAudioBitDepth => write!(f, "explicit audio depth requires PCM at 16, 24 or 32 bits"),
            Self::InvalidQuality => write!(f, "quality must be between 0 and 100"),
            Self::HdrUnsupported => write!(f, "HDR output is not supported by this encoder"),
            Self::PrecisionUnsupported => write!(f, "requested video precision is not supported by the RGBA8 export pipeline"),
            Self::ColorMetadataUnsupported => write!(f, "explicit output colour tags are not supported without a verified output colour transform"),
            Self::UnknownBackend(b) => write!(f, "unknown video backend '{b}'"),
        }
    }
}
impl std::error::Error for ConfigError {}

impl ExportConfiguration {
    /// Validate only what this model owns. Pairing is validated by the muxer.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.version != EXPORT_CONFIG_VERSION {
            return Err(ConfigError::UnsupportedVersion(self.version));
        }
        if self.video.width == 0 || self.video.height == 0 {
            return Err(ConfigError::InvalidDimensions);
        }
        if !self.video.frame_rate.is_finite() || self.video.frame_rate <= 0.0 {
            return Err(ConfigError::InvalidFrameRate);
        }
        if let Some(q) = self.video.quality {
            if !q.is_finite() || !(0.0..=100.0).contains(&q) {
                return Err(ConfigError::InvalidQuality);
            }
        }
        match self.video.rate_control {
            RateControl::Cbr | RateControl::Vbr => {
                let target = self.video.target_bitrate_kbps.ok_or(ConfigError::MissingTargetBitrate)?;
                if target == 0 {
                    return Err(ConfigError::InvalidBitrate);
                }
                if let Some(max) = self.video.max_bitrate_kbps {
                    if max == 0 {
                        return Err(ConfigError::InvalidBitrate);
                    }
                    if max < target {
                        return Err(ConfigError::MaxBelowTarget);
                    }
                }
            }
            RateControl::Cq => {}
        }
        if self.audio.enabled {
            if self.audio.sample_rate != 44_100 && self.audio.sample_rate != 48_000 {
                return Err(ConfigError::InvalidSampleRate);
            }
            if let Some(b) = self.audio.bitrate_kbps {
                if b == 0 {
                    return Err(ConfigError::InvalidBitrate);
                }
            }
            if self.audio.bit_depth.is_some_and(|depth| {
                self.audio.codec != AudioCodec::Pcm || !matches!(depth, 16 | 24 | 32)
            }) {
                return Err(ConfigError::InvalidAudioBitDepth);
            }
        }
        // HDR is only representable when the pipeline actually tags it. Until
        // that exists, refuse the request instead of writing misleading tags.
        if self.processing.hdr {
            return Err(ConfigError::HdrUnsupported);
        }
        if self.video.bit_depth.is_some_and(|depth| depth != 8)
            || self.video.pixel_format.as_deref().is_some_and(|format| {
                !matches!(format, "yuv420p" | "yuv422p" | "yuv444p" | "rgba" | "bgra" | "rgb24" | "bgr24" | "yuva420p" | "yuva444p")
            })
        {
            return Err(ConfigError::PrecisionUnsupported);
        }
        if self.processing.color_space.is_some()
            || self.processing.primaries.is_some()
            || self.processing.transfer.is_some()
            || self.processing.matrix.is_some()
        {
            return Err(ConfigError::ColorMetadataUnsupported);
        }
        match self.video.backend.as_deref() {
            None | Some("ffmpeg") => {}
            Some(other) => return Err(ConfigError::UnknownBackend(other.to_string())),
        }
        Ok(())
    }

    /// Legacy clients: derive a canonical config from the old flat settings.
    /// Every derived value is the historical behaviour, not a new default.
    pub fn from_settings(settings: &ExportSettings, width: u32, height: u32) -> Self {
        let quality = match settings.quality {
            Quality::Low => 30.0,
            Quality::Medium => 50.0,
            Quality::High => 70.0,
            Quality::Ultra => 85.0,
        };
        Self {
            version: EXPORT_CONFIG_VERSION,
            container: settings.container,
            video: VideoConfig {
                enabled: true,
                codec: settings.codec,
                profile: None,
                level: None,
                width,
                height,
                // EA-02: the exact rational rate, as a float for the config's
                // display/legacy surface (24000/1001, not the rounded 24).
                frame_rate: {
                    let (num, den) = settings.frame_rate_rational();
                    num as f64 / den as f64
                },
                rate_control: RateControl::Cq,
                target_bitrate_kbps: None,
                max_bitrate_kbps: None,
                buffer_size_kb: None,
                quality: Some(quality),
                pixel_format: None,
                bit_depth: None,
                gop_size: None,
                preset: None,
                accel: AccelMode::Auto,
                gpu: None,
                backend: None,
            },
            audio: AudioConfig {
                enabled: settings.audio != AudioCodec::None,
                codec: settings.audio,
                bitrate_kbps: None,
                sample_rate: 48_000,
                channels: ChannelLayout::Stereo,
                bit_depth: None,
            },
            processing: ProcessingConfig {
                hdr: false,
                ..Default::default()
            },
            output: OutputConfig {
                directory: String::new(),
                filename: String::new(),
                overwrite: true,
            },
            rendering_profile: settings.rendering_profile,
        }
    }

    /// Serve a legacy caller from the canonical config. Quality mapping is
    /// intentionally coarse — the old enum has four steps.
    pub fn to_settings(&self) -> ExportSettings {
        let q = self.video.quality.unwrap_or(70.0);
        let quality = if q < 40.0 {
            Quality::Low
        } else if q < 60.0 {
            Quality::Medium
        } else if q < 80.0 {
            Quality::High
        } else {
            Quality::Ultra
        };
        // EA-02: carry the exact rational rate (23.976 → 24000/1001); the
        // legacy integer `fps` is derived from it for older consumers only.
        let (fps_num, fps_den) = crate::messages::rational_from_f64(self.video.frame_rate);
        ExportSettings {
            width: self.video.width,
            height: self.video.height,
            fps: ((fps_num as f64 / fps_den as f64).round().max(1.0)) as u32,
            fps_num,
            fps_den,
            codec: self.video.codec,
            container: self.container,
            quality,
            color_range: ColorRange::Full,
            audio: self.audio.codec,
            // Wave 2C-3: the canonical config is now the owner of the export
            // working profile, not a second RGBA8-only legacy surface.
            rendering_profile: self.rendering_profile,
        }
    }
}

impl TryFrom<&ExportSettings> for ExportConfiguration {
    type Error = ConfigError;

    fn try_from(value: &ExportSettings) -> Result<Self, Self::Error> {
        Ok(Self::from_settings(value, value.width, value.height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> ExportConfiguration {
        ExportConfiguration::from_settings(&ExportSettings::default(), 1920, 1080)
    }

    #[test]
    fn legacy_settings_produce_a_valid_config() {
        config().validate().expect("legacy settings must stay valid");
    }

    #[test]
    fn bitrate_modes_require_their_fields() {
        let mut c = config();
        c.video.rate_control = RateControl::Cbr;
        assert_eq!(c.validate(), Err(ConfigError::MissingTargetBitrate));
        c.video.target_bitrate_kbps = Some(6000);
        assert!(c.validate().is_ok());
        c.video.max_bitrate_kbps = Some(4000);
        assert_eq!(c.validate(), Err(ConfigError::MaxBelowTarget));
    }

    #[test]
    fn hdr_is_refused_not_faked() {
        let mut c = config();
        c.processing.hdr = true;
        assert_eq!(c.validate(), Err(ConfigError::HdrUnsupported));
    }

    #[test]
    fn unverified_output_precision_and_colour_tags_are_refused() {
        let mut c = config();
        c.video.bit_depth = Some(10);
        assert_eq!(c.validate(), Err(ConfigError::PrecisionUnsupported));
        c.video.bit_depth = None;
        c.video.pixel_format = Some("yuv420p10le".into());
        assert_eq!(c.validate(), Err(ConfigError::PrecisionUnsupported));
        c.video.pixel_format = None;
        c.processing.transfer = Some("smpte2084".into());
        assert_eq!(c.validate(), Err(ConfigError::ColorMetadataUnsupported));
        c.processing.transfer = None;
        c.processing.primaries = Some("bt709".into());
        assert_eq!(c.validate(), Err(ConfigError::ColorMetadataUnsupported));
    }

    #[test]
    fn backend_selection_is_validated_not_guessed() {
        let mut c = config();
        c.video.backend = Some("ffmpeg".into());
        assert!(c.validate().is_ok());
        c.video.backend = Some("magic".into());
        assert_eq!(c.validate(), Err(ConfigError::UnknownBackend("magic".into())));
        c.video.backend = Some("native-h264".into());
        assert_eq!(c.validate(), Err(ConfigError::UnknownBackend("native-h264".into())));
    }

    #[test]
    fn rendering_profile_survives_settings_config_and_json() {
        let mut settings = ExportSettings::default();
        settings.rendering_profile = RenderingProfile::Rgba16FloatQuality;
        let c = ExportConfiguration::from_settings(&settings, 64, 64);
        assert_eq!(c.rendering_profile, RenderingProfile::Rgba16FloatQuality);
        assert_eq!(
            c.to_settings().rendering_profile,
            RenderingProfile::Rgba16FloatQuality
        );
        // The canonical config owns the profile; the final 8-bit delivery
        // format is a separate decision enforced at the encoder boundary.
        assert!(c.validate().is_ok());

        let json = serde_json::to_string(&c).expect("serialize");
        assert!(json.contains("\"renderingProfile\":\"rgba16_float_quality\""), "{json}");
        let back: ExportConfiguration = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.rendering_profile, RenderingProfile::Rgba16FloatQuality);
    }

    #[test]
    fn configs_without_profile_default_to_rgba8_fast() {
        let mut value = serde_json::to_value(config()).expect("serialize");
        value
            .as_object_mut()
            .expect("object")
            .remove("renderingProfile");
        let back: ExportConfiguration = serde_json::from_value(value).expect("deserialize");
        assert_eq!(back.rendering_profile, RenderingProfile::Rgba8Fast);
    }

    #[test]
    fn json_round_trip_preserves_the_contract() {
        let c = config();
        let json = serde_json::to_string(&c).expect("serialize");
        assert!(json.contains("\"rateControl\":\"cq\""), "{json}");
        assert!(json.contains("\"version\":1"), "{json}");
        let back: ExportConfiguration = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(c, back);
    }
}
