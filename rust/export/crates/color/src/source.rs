//! Source colour metadata capture and decoded-frame colour interpretation
//! (EO08 increment 2b).
//!
//! Decoder backends hand the renderer packed RGBA8 pixels, but the meaning of
//! those pixels depends on what the source signalled and what the backend
//! actually did:
//!
//! - **Source metadata** ([`SourceColorMetadata`]) is what the container or
//!   bitstream declared: colour range, YUV matrix, transfer function and
//!   primaries. It is preserved independently from the decoded pixel
//!   representation, and it distinguishes a supported value ([`Tagged::Known`])
//!   from an explicitly unspecified value, a missing tag and a value outside
//!   the supported set (raw name kept). Unknown metadata is never silently
//!   replaced by Rec.709 or sRGB.
//! - **Conversion record** ([`ConversionRecord`]) states what the backend did
//!   to produce the RGBA8 transport pixels: which matrix and input range it
//!   applied (and whether that came from the source tag or a backend default),
//!   and that it neither applied the source transfer function nor converted
//!   primaries.
//! - **Decoded interpretation** ([`DecodedColorMetadata`]) carries the
//!   resulting [`ColorInfo`] for the frame descriptor together with
//!   [`ColorAssumptions`] naming any field that was assumed rather than
//!   established.
//!
//! The rules encoded here were established by measurement against the pinned
//! FFmpeg 9.0.2 build and GStreamer 1.28.9 (see the EO08 phase document):
//!
//! - FFmpeg (`-f rawvideo -pix_fmt rgba`) and GStreamer (`videoconvert` /
//!   `d3d11convert`) both convert Y'CbCr → R'G'B' internally with the source
//!   matrix and range, emit full-range 8-bit RGB, and leave the source
//!   transfer function and primaries unapplied/unconverted.
//! - When the matrix or range tag is absent/unspecified both backends fall
//!   back to **BT.601 limited** (measured at 64×64 and 1920×1080 for FFmpeg
//!   and on an untagged AVI for GStreamer).
//! - PQ and HLG sources decode to the same RGB values as the equivalent
//!   BT.2020 SDR source: no tone mapping or transfer conversion occurs.
//! - Backend conversion parameters are not exposed through the current
//!   FFmpeg CLI or GStreamer pipeline construction, so the record describes
//!   what happened rather than claiming control.
//!
//! Propagation of these values into the canonical frame descriptor is
//! implemented; colour-managed HDR tone mapping is not, and nothing here
//! claims HDR correctness or source colour accuracy beyond the recorded
//! evidence.

use serde::{Deserialize, Serialize};

use crate::{ColorInfo, Matrix, Primaries, Range, Transfer};

/// Outcome of reading one colour tag from a decoder probe.
///
/// The distinction between `Unspecified` and `Missing` is deliberate:
/// `Unspecified` means the probe reported `unknown` / ISO/IEC 23091-2 code 2;
/// `Missing` means the probe did not report the tag at all (no probe data).
/// `Unsupported` keeps the exact reported name so nothing is silently mapped
/// to a supported value.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tagged<T> {
    /// The tag was present and names a value this crate models.
    Known(T),
    /// The tag was reported as `unknown` / unspecified (code 2).
    Unspecified,
    /// The probe did not report the tag at all.
    Missing,
    /// The tag was present with a name outside the supported set.
    Unsupported(String),
}

impl<T> Default for Tagged<T> {
    fn default() -> Self {
        Tagged::Missing
    }
}

impl<T> Tagged<T> {
    /// The modelled value when the tag was supported.
    pub fn known(&self) -> Option<T>
    where
        T: Copy,
    {
        match self {
            Tagged::Known(v) => Some(*v),
            _ => None,
        }
    }

    pub fn is_known(&self) -> bool {
        matches!(self, Tagged::Known(_))
    }

    /// The raw name when the tag was outside the supported set.
    pub fn unsupported_name(&self) -> Option<&str> {
        match self {
            Tagged::Unsupported(name) => Some(name.as_str()),
            _ => None,
        }
    }
}

/// Exact strings reported by the probe for each colour tag, including
/// `unknown`. Kept for audit and serialization; `None` means the probe did not
/// report that tag.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RawColorTags {
    pub range: Option<String>,
    pub matrix: Option<String>,
    pub transfer: Option<String>,
    pub primaries: Option<String>,
}

/// Source colour metadata captured from a decoder probe, preserved
/// independently of the decoded pixel representation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceColorMetadata {
    pub range: Tagged<Range>,
    pub matrix: Tagged<Matrix>,
    pub transfer: Tagged<Transfer>,
    pub primaries: Tagged<Primaries>,
    pub raw: RawColorTags,
}

fn trimmed(value: Option<&str>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn is_unspecified_token(token: &str) -> bool {
    matches!(
        token,
        "unknown" | "unspecified" | "reserved" | "none" | "0" | "2"
    )
}

fn parse_range_token(token: &str) -> Tagged<Range> {
    match token {
        "tv" | "limited" | "mpeg" => Tagged::Known(Range::Limited),
        "pc" | "full" | "jpeg" => Tagged::Known(Range::Full),
        _ => Tagged::Unsupported(token.to_string()),
    }
}

fn parse_matrix_token(token: &str) -> Tagged<Matrix> {
    match Matrix::from_name(token) {
        Some(m) => Tagged::Known(m),
        None => Tagged::Unsupported(token.to_string()),
    }
}

fn parse_transfer_token(token: &str) -> Tagged<Transfer> {
    match Transfer::from_name(token) {
        Some(t) => Tagged::Known(t),
        None => Tagged::Unsupported(token.to_string()),
    }
}

fn parse_primaries_token(token: &str) -> Tagged<Primaries> {
    match Primaries::from_name(token) {
        Some(p) => Tagged::Known(p),
        None => Tagged::Unsupported(token.to_string()),
    }
}

fn tag_from_raw<T>(raw: &Option<String>, parse: impl Fn(&str) -> Tagged<T>) -> Tagged<T> {
    match raw {
        None => Tagged::Missing,
        Some(text) => {
            let token = text.trim().to_ascii_lowercase();
            if token.is_empty() {
                Tagged::Missing
            } else if is_unspecified_token(&token) {
                Tagged::Unspecified
            } else {
                parse(&token)
            }
        }
    }
}

impl SourceColorMetadata {
    /// Build metadata from raw tag names as reported by FFmpeg/ffprobe
    /// (`tv`/`pc`, `bt709`, `smpte170m`, `bt2020nc`, `smpte2084`,
    /// `arib-std-b67`, ...). `None` means the tag was not reported; the
    /// literal string `unknown` means it was reported as unspecified.
    pub fn from_raw_tags(
        range: Option<&str>,
        matrix: Option<&str>,
        transfer: Option<&str>,
        primaries: Option<&str>,
    ) -> Self {
        let raw = RawColorTags {
            range: trimmed(range),
            matrix: trimmed(matrix),
            transfer: trimmed(transfer),
            primaries: trimmed(primaries),
        };
        Self {
            range: tag_from_raw(&raw.range, parse_range_token),
            matrix: tag_from_raw(&raw.matrix, parse_matrix_token),
            transfer: tag_from_raw(&raw.transfer, parse_transfer_token),
            primaries: tag_from_raw(&raw.primaries, parse_primaries_token),
            raw,
        }
    }

    /// No tag information at all (probe unavailable or source untagged and
    /// not probed).
    pub fn missing() -> Self {
        Self::default()
    }

    /// True when the probe reported no tag whatsoever.
    pub fn all_missing(&self) -> bool {
        matches!(self.range, Tagged::Missing)
            && matches!(self.matrix, Tagged::Missing)
            && matches!(self.transfer, Tagged::Missing)
            && matches!(self.primaries, Tagged::Missing)
    }
}

/// Which decoder backend produced the RGBA8 transport pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConversionBackend {
    /// FFmpeg CLI `-f rawvideo -pix_fmt rgba` (internal libswscale YUV→RGB).
    FfmpegSwscale,
    /// GStreamer `GStreamerVideoProvider` (`videoconvert` software or
    /// `d3d11convert` GPU path). Both measured to produce identical
    /// full-range gamma-encoded RGBA8 for equivalent supported inputs.
    GStreamerConvert,
    /// Still image decoded straight to RGBA8 (image crate or FFmpeg still
    /// path); source colour tags are not probed on this path.
    StillImage,
    /// Backend not recorded (legacy transport default / test doubles).
    Unknown,
}

/// What the backend used for one conversion parameter (YUV matrix or input
/// range).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConversionChoice<T> {
    /// The source tag named a supported value and the backend was measured to
    /// apply it.
    SourceTag(T),
    /// The source tag was absent or unspecified and the backend used its own
    /// default (the measured default is recorded).
    BackendDefault(T),
    /// The source is already RGB and no YUV matrix conversion was needed.
    Identity,
    /// The source tag was outside the supported set, or the backend's choice
    /// was not established by measurement. No value is invented.
    Unverified,
}

impl<T: Copy> ConversionChoice<T> {
    pub fn value(&self) -> Option<T> {
        match self {
            ConversionChoice::SourceTag(v) | ConversionChoice::BackendDefault(v) => Some(*v),
            ConversionChoice::Identity | ConversionChoice::Unverified => None,
        }
    }
}

/// What the backend actually did to the source to produce the RGBA8
/// transport pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConversionRecord {
    pub backend: ConversionBackend,
    /// True when the backend converted Y'CbCr input to RGB.
    pub yuv_to_rgb: bool,
    /// Matrix used for YUV→RGB (input side only; the output is RGB and its
    /// `ColorInfo.matrix` stays at the neutral default).
    pub matrix: ConversionChoice<Matrix>,
    /// Input range the backend expanded to full range.
    pub range: ConversionChoice<Range>,
    /// Whether the backend applied the source transfer function. Measured
    /// false for FFmpeg and GStreamer: output stays in the source transfer.
    pub transfer_applied: bool,
    /// Whether the backend converted source primaries to Rec.709. Measured
    /// false: output RGB stays in the source primaries.
    pub primaries_converted: bool,
}

/// Colour fields of the decoded frame's [`ColorInfo`] that were assumed
/// rather than established from source metadata. Explicit, never silent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ColorAssumptions {
    /// Output transfer fell back to sRGB because the source transfer was
    /// missing, unspecified or unsupported (the backend does not apply it).
    pub transfer_assumed_srgb: bool,
    /// Output primaries fell back to Rec.709 because source primaries were
    /// missing, unspecified or unsupported (the backend does not convert them).
    pub primaries_assumed_rec709: bool,
    /// No source colour tags were captured at all (no probe / probe failed).
    pub source_metadata_missing: bool,
}

impl ColorAssumptions {
    /// True when every field of the decoded `ColorInfo` was established from
    /// supported source metadata (no fallback used).
    pub fn none(&self) -> bool {
        !self.transfer_assumed_srgb
            && !self.primaries_assumed_rec709
            && !self.source_metadata_missing
    }
}

/// Complete colour metadata carried with frames from a decoder backend:
/// what the source signalled, what the backend did, and the resulting
/// interpretation of the decoded RGBA8 pixels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedColorMetadata {
    /// Source metadata, preserved independently of the decoded pixels.
    pub source: SourceColorMetadata,
    /// What the backend did to produce the transport pixels.
    pub conversion: ConversionRecord,
    /// Interpretation of the decoded RGBA8 transport pixels, for the frame
    /// descriptor. `matrix` is the neutral default because the transport is
    /// RGB; `range` is full because the backend emits full-range RGB8.
    pub color: ColorInfo,
    /// Fields of `color` that are assumptions, not established metadata.
    pub assumptions: ColorAssumptions,
}

impl DecodedColorMetadata {
    /// Fallback for a producer with no captured source metadata: the legacy
    /// RGBA8 sRGB full-range approximation, with every non-range field marked
    /// as an assumption and the conversion left unverified.
    pub fn transport_default() -> Self {
        Self {
            source: SourceColorMetadata::missing(),
            conversion: ConversionRecord {
                backend: ConversionBackend::Unknown,
                yuv_to_rgb: false,
                matrix: ConversionChoice::Unverified,
                range: ConversionChoice::Unverified,
                transfer_applied: false,
                primaries_converted: false,
            },
            color: ColorInfo::SRGB_FULL,
            assumptions: ColorAssumptions {
                transfer_assumed_srgb: true,
                primaries_assumed_rec709: true,
                source_metadata_missing: true,
            },
        }
    }

    /// Metadata for an RGBA8 transport produced by a backend that performed
    /// YUV→RGB internally (FFmpeg swscale / GStreamer convert).
    ///
    /// Measured backend behaviour (pinned FFmpeg 9.0.2, GStreamer 1.28.9):
    /// - applies the source matrix and range; when the tag is absent or
    ///   unspecified it defaults to BT.601 limited;
    /// - emits full-range 8-bit gamma-encoded RGB;
    /// - does not apply the source transfer function and does not convert
    ///   primaries, so the decoded pixels retain the source transfer and
    ///   primaries when those were tagged with supported values.
    ///
    /// An unsupported matrix/range tag leaves the conversion choice
    /// [`ConversionChoice::Unverified`] (the backend's fallback for an
    /// unsupported value was not measured). An unsupported/missing/
    /// unspecified transfer or primaries falls back to sRGB/Rec.709 in
    /// `color` with the matching [`ColorAssumptions`] flag set.
    pub fn backend_converted(source: SourceColorMetadata, backend: ConversionBackend) -> Self {
        let matrix = match source.matrix {
            Tagged::Known(m) => ConversionChoice::SourceTag(m),
            Tagged::Unspecified | Tagged::Missing => {
                ConversionChoice::BackendDefault(Matrix::Bt601)
            }
            Tagged::Unsupported(_) => ConversionChoice::Unverified,
        };
        let range = match source.range {
            Tagged::Known(r) => ConversionChoice::SourceTag(r),
            Tagged::Unspecified | Tagged::Missing => {
                ConversionChoice::BackendDefault(Range::Limited)
            }
            Tagged::Unsupported(_) => ConversionChoice::Unverified,
        };
        let (transfer, transfer_assumed_srgb) = match source.transfer {
            Tagged::Known(t) => (t, false),
            Tagged::Unspecified | Tagged::Missing | Tagged::Unsupported(_) => {
                (Transfer::Srgb, true)
            }
        };
        let (primaries, primaries_assumed_rec709) = match source.primaries {
            Tagged::Known(p) => (p, false),
            Tagged::Unspecified | Tagged::Missing | Tagged::Unsupported(_) => {
                (Primaries::Bt709, true)
            }
        };
        let source_metadata_missing = source.all_missing();
        Self {
            source,
            conversion: ConversionRecord {
                backend,
                yuv_to_rgb: true,
                matrix,
                range,
                transfer_applied: false,
                primaries_converted: false,
            },
            color: ColorInfo {
                matrix: Matrix::Bt709,
                transfer,
                primaries,
                range: Range::Full,
            },
            assumptions: ColorAssumptions {
                transfer_assumed_srgb,
                primaries_assumed_rec709,
                source_metadata_missing,
            },
        }
    }

    /// Metadata for still images decoded straight to RGBA8 without probed
    /// source colour tags: sRGB full range is assumed and flagged.
    pub fn still_image() -> Self {
        Self {
            source: SourceColorMetadata::missing(),
            conversion: ConversionRecord {
                backend: ConversionBackend::StillImage,
                yuv_to_rgb: false,
                matrix: ConversionChoice::Unverified,
                range: ConversionChoice::Unverified,
                transfer_applied: false,
                primaries_converted: false,
            },
            color: ColorInfo::SRGB_FULL,
            assumptions: ColorAssumptions {
                transfer_assumed_srgb: true,
                primaries_assumed_rec709: true,
                source_metadata_missing: true,
            },
        }
    }
}

impl Default for DecodedColorMetadata {
    fn default() -> Self {
        Self::transport_default()
    }
}
