//! EO08 bridge: decoder transport frame → canonical frame contract.
//!
//! Every decoder backend (FFmpeg `-f rawvideo -pix_fmt rgba`, GStreamer
//! appsink RGBA, image/still providers, prefetch and the streaming process
//! parser) hands the renderer the same transport: packed RGBA8, full range,
//! opaque. This module states that transport explicitly as a
//! [`CanonicalFrame`] so the renderer never has to infer the format from a
//! byte count.
//!
//! Colour metadata (EO08 increment 2b): the FFmpeg and GStreamer backends
//! perform YUV→RGB with the source matrix and range inside the backend
//! process and emit full-range gamma-encoded RGB8, leaving the source
//! transfer function and primaries unapplied/unconverted. Each provider
//! captures the source tags at open and exposes the complete record through
//! [`crate::FrameProvider::decoded_color`]; pass that record to
//! [`video_frame_to_canonical_with_color`] so the descriptor carries the
//! source interpretation (with any assumed fallback flagged in
//! [`DecodedColorMetadata::assumptions`]). [`video_frame_to_canonical`] and
//! [`DECODER_TRANSPORT_COLOR`] remain the explicit fallback for a producer
//! with no captured metadata: sRGB full range, every non-range field flagged
//! as an assumption.

use ner_color::frame::{
    AlphaMode, CanonicalFrame, FrameDescriptor, FrameError, FrameTimestamp, PixelFormat, TimeBase,
};
use ner_color::source::DecodedColorMetadata;
use ner_color::{ColorInfo, HdrMetadata};

use crate::types::VideoFrame;

/// Fallback colour metadata of the RGBA8 decoder transport when a producer
/// has no captured source metadata. Providers with a probed source expose
/// their real metadata through [`crate::FrameProvider::decoded_color`].
pub const DECODER_TRANSPORT_COLOR: ColorInfo = ColorInfo::SRGB_FULL;

/// Alpha semantics of the RGBA8 decoder transport: decoded video and stills
/// are opaque; the stored alpha channel is not a matte.
pub const DECODER_TRANSPORT_ALPHA: AlphaMode = AlphaMode::Opaque;

/// Wrap a decoder [`VideoFrame`] as a validated [`CanonicalFrame`] using the
/// fallback transport colour metadata ([`DECODER_TRANSPORT_COLOR`]).
///
/// Callers must reject synthetic placeholders (the `synthetic` flag) before
/// calling this: a synthetic frame carries no decoded pixels and is not a
/// frame-contract input. Layout errors (zero dimensions, wrong byte count)
/// become [`FrameError`]s; the existing [`crate::types::frame_payload_problem`]
/// check stays authoritative for decoder diagnostics.
pub fn video_frame_to_canonical(frame: &VideoFrame) -> Result<CanonicalFrame, FrameError> {
    video_frame_to_canonical_with_color(frame, &DecodedColorMetadata::transport_default())
}

/// Wrap a decoder [`VideoFrame`] as a validated [`CanonicalFrame`] carrying
/// the provider's captured colour metadata.
///
/// The descriptor's `ColorInfo` is `color.color` — the interpretation of the
/// decoded RGBA8 pixels established by the backend measurement record. The
/// full record (source tags, conversion choices, assumptions) is carried on
/// `descriptor.source_color` and survives every canonical conversion; the
/// provider remains the authority that produced it. HDR static metadata is
/// not probed and stays at its default.
pub fn video_frame_to_canonical_with_color(
    frame: &VideoFrame,
    color: &DecodedColorMetadata,
) -> Result<CanonicalFrame, FrameError> {
    video_frame_into_canonical_with_color(frame.clone(), color)
}

/// Ownership-taking form for the renderer hot path; no pixel copy is needed.
pub fn video_frame_into_canonical_with_color(
    frame: VideoFrame,
    color: &DecodedColorMetadata,
) -> Result<CanonicalFrame, FrameError> {
    let mut descriptor = FrameDescriptor::tight(
        frame.width,
        frame.height,
        PixelFormat::Rgba8,
        DECODER_TRANSPORT_ALPHA,
        color.color,
    )?;
    descriptor.hdr = HdrMetadata::default();
    descriptor.source_color = Some(color.clone());
    if frame.pts_ms.is_finite() {
        let micros = (frame.pts_ms * 1000.0).round();
        if micros >= i64::MIN as f64 && micros <= i64::MAX as f64 {
            descriptor.timestamp = Some(FrameTimestamp {
                time_base: TimeBase::MICROSECONDS,
                pts: micros as i64,
            });
        }
    }
    CanonicalFrame::new(descriptor, frame.data)
}

/// Interpret only source pixel formats with a known alpha channel. FFmpeg's
/// RGBA transport is straight for these formats. Unknown layouts retain the
/// opaque fallback until their association is qualified.
pub(crate) fn source_rgba8_alpha(pixel_format: Option<&str>) -> AlphaMode {
    let Some(format) = pixel_format else { return AlphaMode::Opaque };
    let format = format.to_ascii_lowercase();
    if format.starts_with("yuva") || format.starts_with("gbrap")
        || matches!(format.as_str(), "rgba" | "bgra" | "argb" | "abgr" | "rgba64le"
            | "rgba64be" | "bgra64le" | "bgra64be" | "ya8" | "ya16le" | "ya16be")
    {
        AlphaMode::Straight
    } else {
        AlphaMode::Opaque
    }
}

pub(crate) fn video_frame_to_canonical_with_alpha(
    frame: &VideoFrame, color: &DecodedColorMetadata, alpha: AlphaMode,
) -> Result<CanonicalFrame, FrameError> {
    let mut canonical = video_frame_to_canonical_with_color(frame, color)?;
    canonical.descriptor.alpha = alpha;
    Ok(canonical)
}

/// Move an already-owned decoder payload into the canonical frame.
pub(crate) fn video_frame_into_canonical_with_alpha(
    frame: VideoFrame, color: &DecodedColorMetadata, alpha: AlphaMode,
) -> Result<CanonicalFrame, FrameError> {
    let mut canonical = video_frame_into_canonical_with_color(frame, color)?;
    canonical.descriptor.alpha = alpha;
    Ok(canonical)
}

/// Wrap a decoder [`VideoFrame`] whose payload is integer 16-bit RGBA
/// (`rgba64le`, 8 bytes/pixel, straight alpha) as a validated
/// [`CanonicalFrame`] with `PixelFormat::Rgba16`.
///
/// The descriptor's colour comes from `color` exactly as the 8-bit bridge
/// does; converting to the linear working representation remains a separate,
/// single `to_working()` step, so range/transfer are applied exactly once.
pub fn video_frame_into_canonical_rgba16_with_color(
    frame: VideoFrame,
    color: &DecodedColorMetadata,
) -> Result<CanonicalFrame, FrameError> {
    let mut descriptor = FrameDescriptor::tight(
        frame.width,
        frame.height,
        PixelFormat::Rgba16,
        AlphaMode::Straight,
        color.color,
    )?;
    descriptor.hdr = HdrMetadata::default();
    descriptor.source_color = Some(color.clone());
    if frame.pts_ms.is_finite() {
        let micros = (frame.pts_ms * 1000.0).round();
        if micros >= i64::MIN as f64 && micros <= i64::MAX as f64 {
            descriptor.timestamp = Some(FrameTimestamp {
                time_base: TimeBase::MICROSECONDS,
                pts: micros as i64,
            });
        }
    }
    CanonicalFrame::new(descriptor, frame.data)
}

/// A qualified RGB identity retains the original gbr tag without requiring
/// a YUV matrix. All other unsupported matrix tags remain errors.
pub(crate) fn unsupported_source_matrix(color: &DecodedColorMetadata) -> Option<&str> {
    let raw = color.source.matrix.unsupported_name();
    if raw == Some("gbr") && !color.conversion.yuv_to_rgb
        && matches!(color.conversion.matrix, ner_color::source::ConversionChoice::Identity)
    {
        None
    } else {
        raw
    }
}

/// Validate a decoder frame with its provider's colour record before the
/// legacy RGBA8 renderer consumes it. Tagged non-Rec.709 input crosses the
/// existing canonical conversion boundary once; compatible input keeps its
/// allocation and exact bytes. The canonical intermediate carries the full
/// record on `descriptor.source_color`; the returned transport `VideoFrame`
/// has no colour field, so the provider remains the record's authority for
/// legacy consumers.
pub fn video_frame_for_renderer(
    frame: VideoFrame,
    color: &DecodedColorMetadata,
) -> anyhow::Result<VideoFrame> {
    if frame.synthetic {
        anyhow::bail!("synthetic decoder frame cannot enter renderer");
    }
    for (name, tag) in [
        ("matrix", unsupported_source_matrix(color)),
        ("range", color.source.range.unsupported_name()),
        ("transfer", color.source.transfer.unsupported_name()),
        ("primaries", color.source.primaries.unsupported_name()),
    ] {
        if let Some(raw) = tag {
            anyhow::bail!("unsupported source {name} tag: {raw}");
        }
    }
    let pts_ms = frame.pts_ms;
    let canonical = video_frame_into_canonical_with_color(frame, color)?;
    let width = canonical.width();
    let height = canonical.height();
    let data = if canonical.descriptor.color.transfer == ner_color::Transfer::Srgb {
        if canonical.descriptor.color.primaries == ner_color::Primaries::Bt709
            && canonical.descriptor.color.range == ner_color::Range::Full
        {
            canonical.data
        } else {
            canonical.to_rgba8_srgb_straight()?.data
        }
    } else {
        canonical.to_rgba8_srgb_straight()?.data
    };
    Ok(VideoFrame { width, height, data, pts_ms, synthetic: false })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_color::source::{ConversionBackend, SourceColorMetadata};

    #[test]
    fn bt709_transport_is_converted_to_srgb_for_legacy_renderer() {
        let color = DecodedColorMetadata::backend_converted(
            SourceColorMetadata::from_raw_tags(Some("tv"), Some("bt709"), Some("bt709"), Some("bt709")),
            ConversionBackend::FfmpegSwscale,
        );
        let source = video_frame(1, 1, vec![100, 100, 100, 255], 0.0);
        let expected = video_frame_to_canonical_with_color(&source, &color).unwrap()
            .to_rgba8_srgb_straight().unwrap().data;
        let rendered = video_frame_for_renderer(source, &color).unwrap();
        assert_eq!(rendered.data, expected);
        assert_ne!(rendered.data, vec![100, 100, 100, 255]);
    }

    fn video_frame(width: u32, height: u32, data: Vec<u8>, pts_ms: f64) -> VideoFrame {
        VideoFrame {
            width,
            height,
            data,
            pts_ms,
            synthetic: false,
        }
    }

    #[test]
    fn owned_canonical_bridge_preserves_pixels_metadata_and_allocation() {
        let color = DecodedColorMetadata::transport_default();
        for alpha in [AlphaMode::Opaque, AlphaMode::Straight, AlphaMode::Premultiplied] {
            let source = video_frame(2, 1, vec![17, 34, 51, 128, 255, 0, 42, 255], 33.333);
            let expected = video_frame_to_canonical_with_alpha(&source, &color, alpha).unwrap();
            let allocation = source.data.as_ptr();
            let actual = video_frame_into_canonical_with_alpha(source, &color, alpha).unwrap();
            assert_eq!(actual.data.as_ptr(), allocation);
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn renderer_bridge_preserves_compatible_bytes_without_copy() {
        let source = video_frame(1, 1, vec![17, 34, 51, 255], 33.3);
        let pointer = source.data.as_ptr();
        let color = DecodedColorMetadata::transport_default();
        assert!(color.assumptions.source_metadata_missing);
        let result = video_frame_for_renderer(source, &color).unwrap();
        assert_eq!(result.data.as_ptr(), pointer);
        assert_eq!(result.data, [17, 34, 51, 255]);
        assert_eq!(result.pts_ms, 33.3);
    }

    #[test]
    fn renderer_bridge_converts_tagged_primaries_once() {
        let source = video_frame(1, 1, vec![200, 100, 30, 255], 40.0);
        let color = DecodedColorMetadata::backend_converted(
            SourceColorMetadata::from_raw_tags(Some("pc"), Some("bt2020nc"), Some("bt709"), Some("bt2020")),
            ConversionBackend::FfmpegSwscale,
        );
        let canonical = video_frame_to_canonical_with_color(&source, &color).unwrap();
        assert_eq!(canonical.descriptor.color, color.color);
        assert_eq!(canonical.descriptor.source_color.as_ref(), Some(&color));
        assert_eq!(canonical.descriptor.timestamp.unwrap().pts, 40_000);
        let expected = canonical.to_rgba8_srgb_straight().unwrap();
        let result = video_frame_for_renderer(source, &color).unwrap();
        assert_eq!(result.data, expected.data);
        assert_eq!(result.pts_ms, 40.0);
    }

    #[test]
    fn renderer_bridge_rejects_unsupported_tag_and_bad_layout() {
        let unsupported = DecodedColorMetadata::backend_converted(
            SourceColorMetadata::from_raw_tags(Some("pc"), Some("bt709"), Some("mystery"), Some("bt709")),
            ConversionBackend::GStreamerConvert,
        );
        let err = video_frame_for_renderer(video_frame(1, 1, vec![1, 2, 3, 255], 0.0), &unsupported)
            .unwrap_err().to_string();
        assert!(err.contains("unsupported source transfer"), "{err}");
        assert!(video_frame_for_renderer(
            video_frame(1, 1, vec![1, 2, 3], 0.0),
            &DecodedColorMetadata::transport_default(),
        ).is_err());
    }

    #[test]
    fn alpha_mode_uses_source_layout_without_guessing_unknown_formats() {
        assert_eq!(source_rgba8_alpha(Some("argb")), AlphaMode::Straight);
        assert_eq!(source_rgba8_alpha(Some("yuva444p10le")), AlphaMode::Straight);
        assert_eq!(source_rgba8_alpha(Some("gbrap")), AlphaMode::Straight);
        assert_eq!(source_rgba8_alpha(Some("yuv420p")), AlphaMode::Opaque);
        assert_eq!(source_rgba8_alpha(None), AlphaMode::Opaque);
        assert_eq!(source_rgba8_alpha(Some("unknown")), AlphaMode::Opaque);
    }

    #[test]
    fn transport_frame_becomes_canonical_rgba8() {
        let vf = video_frame(2, 1, vec![255, 0, 0, 255, 0, 0, 0, 0], 33.333);
        let frame = video_frame_to_canonical(&vf).unwrap();
        assert_eq!(frame.descriptor.format, PixelFormat::Rgba8);
        assert_eq!(frame.descriptor.alpha, AlphaMode::Opaque);
        assert_eq!(frame.descriptor.color, ColorInfo::SRGB_FULL);
        assert_eq!(frame.descriptor.stride, 8);
        assert_eq!(frame.data, vf.data);
        let ts = frame.descriptor.timestamp.unwrap();
        assert_eq!(ts.time_base, TimeBase::MICROSECONDS);
        assert_eq!(ts.pts, 33_333);
    }

    #[test]
    fn transport_conversion_rejects_bad_payload() {
        let empty = video_frame(0, 2, vec![], 0.0);
        assert_eq!(video_frame_to_canonical(&empty), Err(FrameError::ZeroWidth));
        let short = video_frame(2, 2, vec![0u8; 12], 0.0);
        assert!(matches!(
            video_frame_to_canonical(&short),
            Err(FrameError::BufferSizeMismatch { expected: 16, actual: 12 })
        ));
    }

    #[test]
    fn release_0_2_integer_16bit_requires_explicit_decoder_boundary() {
        let pixels: Vec<u8> = [
            10_000u16, 20_000, 30_000, 65_535,
            20_000, 20_000, 30_000, 65_535,
        ]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
        let frame = video_frame(2, 1, pixels.clone(), 12.5);
        // The ordinary decoder transport is RGBA8; it must reject an 8-byte
        // pixel instead of inferring its representation from the byte count.
        assert!(matches!(
            video_frame_to_canonical(&frame),
            Err(FrameError::BufferSizeMismatch { expected: 8, actual: 16 })
        ));
        let canonical = video_frame_into_canonical_rgba16_with_color(
            frame,
            &DecodedColorMetadata::transport_default(),
        )
        .unwrap();
        assert_eq!(canonical.descriptor.format, PixelFormat::Rgba16);
        assert_eq!(canonical.descriptor.stride, 16);
        assert_eq!(canonical.descriptor.alpha, AlphaMode::Straight);
        assert_eq!(canonical.descriptor.source_color, Some(DecodedColorMetadata::transport_default()));
        assert_eq!(canonical.data, pixels);
        assert_eq!(canonical.descriptor.timestamp.unwrap().pts, 12_500);
        let working = canonical.to_working().unwrap();
        assert_eq!(working.descriptor.format, PixelFormat::Rgba16Float);
        assert_eq!(working.descriptor.alpha, AlphaMode::Premultiplied);
        assert_ne!(&working.data[0..2], &working.data[8..10]);
    }

    #[test]
    fn transport_frame_converts_to_working_linear() {
        let vf = video_frame(1, 1, vec![255, 255, 255, 255], 0.0);
        let working = video_frame_to_canonical(&vf).unwrap().to_working().unwrap();
        assert!(working.descriptor.is_canonical_working());
        assert_eq!(working.data.len(), 8);
    }

    #[test]
    fn canonical_descriptor_carries_propagated_source_colour() {
        use ner_color::source::{ConversionBackend, ConversionChoice, SourceColorMetadata};
        use ner_color::{Matrix, Primaries, Range, Transfer};

        // BT.2020 / PQ limited-range source decoded by FFmpeg.
        let source = SourceColorMetadata::from_raw_tags(
            Some("tv"),
            Some("bt2020nc"),
            Some("smpte2084"),
            Some("bt2020"),
        );
        let color = DecodedColorMetadata::backend_converted(source, ConversionBackend::FfmpegSwscale);
        let vf = video_frame(2, 1, vec![10, 20, 30, 255, 40, 50, 60, 255], 0.0);
        let frame = video_frame_to_canonical_with_color(&vf, &color).unwrap();
        assert_eq!(frame.descriptor.format, PixelFormat::Rgba8);
        assert_eq!(frame.descriptor.alpha, AlphaMode::Opaque);
        assert_eq!(frame.descriptor.color.primaries, Primaries::Bt2020);
        assert_eq!(frame.descriptor.color.transfer, Transfer::Pq);
        assert_eq!(frame.descriptor.color.range, Range::Full);
        // The matrix applied by the backend is recorded on the conversion,
        // not on the RGB frame descriptor.
        assert_eq!(frame.descriptor.color.matrix, Matrix::Bt709);
        assert_eq!(
            color.conversion.matrix,
            ConversionChoice::SourceTag(Matrix::Bt2020Ncl)
        );
        assert_eq!(color.conversion.range, ConversionChoice::SourceTag(Range::Limited));
        assert!(color.assumptions.none());
        assert_eq!(frame.data, vf.data);
        // The full record travels on the descriptor, not just `color.color`.
        assert_eq!(frame.descriptor.source_color.as_ref(), Some(&color));
        let working = frame.to_working().unwrap();
        assert_eq!(working.descriptor.color, ColorInfo::LINEAR_REC709_FULL);
        assert_eq!(working.descriptor.source_color.as_ref(), Some(&color));
        let compat = frame.to_rgba8_srgb_straight().unwrap();
        assert_eq!(compat.descriptor.color, ColorInfo::SRGB_FULL);
        assert_eq!(compat.descriptor.source_color.as_ref(), Some(&color));
    }

    #[test]
    fn each_frame_keeps_its_own_colour_record_through_conversions() {
        use ner_color::source::{ConversionChoice, Tagged};
        use ner_color::{Matrix, Range};

        // A: fully known BT.709 limited source. B: nothing probed (Missing).
        // C: unsupported transfer name. D: explicitly unspecified tags.
        let known = DecodedColorMetadata::backend_converted(
            SourceColorMetadata::from_raw_tags(Some("tv"), Some("bt709"), Some("bt709"), Some("bt709")),
            ConversionBackend::FfmpegSwscale,
        );
        let missing = DecodedColorMetadata::backend_converted(
            SourceColorMetadata::missing(),
            ConversionBackend::FfmpegSwscale,
        );
        let unsupported = DecodedColorMetadata::backend_converted(
            SourceColorMetadata::from_raw_tags(Some("pc"), Some("bt2020nc"), Some("smpte428"), Some("bt2020")),
            ConversionBackend::GStreamerConvert,
        );
        let unspecified = DecodedColorMetadata::backend_converted(
            SourceColorMetadata::from_raw_tags(Some("unknown"), Some("unknown"), Some("unknown"), Some("unknown")),
            ConversionBackend::FfmpegSwscale,
        );
        let records = [&known, &missing, &unsupported, &unspecified];

        for (i, record) in records.iter().enumerate() {
            let vf = video_frame(1, 1, vec![10 + i as u8, 20, 30, 255], 0.0);
            let frame = video_frame_to_canonical_with_color(&vf, record).unwrap();
            assert_eq!(frame.descriptor.source_color.as_ref(), Some(*record), "frame {i} bridge");
            let working = frame.to_working().unwrap();
            assert_eq!(working.descriptor.source_color.as_ref(), Some(*record), "frame {i} working");
            let compat = frame.to_rgba8_srgb_straight().unwrap();
            assert_eq!(compat.descriptor.source_color.as_ref(), Some(*record), "frame {i} compat");
        }

        // The four states stay mutually distinguishable after the trip.
        assert!(known.assumptions.none());
        assert!(matches!(missing.source.matrix, Tagged::Missing));
        assert_eq!(missing.conversion.matrix, ConversionChoice::BackendDefault(Matrix::Bt601));
        assert_eq!(missing.conversion.range, ConversionChoice::BackendDefault(Range::Limited));
        assert!(missing.assumptions.source_metadata_missing);
        assert_eq!(unsupported.source.transfer, Tagged::Unsupported("smpte428".into()));
        assert!(unsupported.assumptions.transfer_assumed_srgb);
        assert!(!unsupported.assumptions.primaries_assumed_rec709);
        assert!(matches!(unspecified.source.range, Tagged::Unspecified));
        assert!(matches!(unspecified.source.matrix, Tagged::Unspecified));
        assert_eq!(unspecified.conversion.matrix, ConversionChoice::BackendDefault(Matrix::Bt601));
    }

    #[test]
    fn default_bridge_keeps_explicit_srgb_fallback() {
        let vf = video_frame(1, 1, vec![1, 2, 3, 255], 0.0);
        let frame = video_frame_to_canonical(&vf).unwrap();
        assert_eq!(frame.descriptor.color, ColorInfo::SRGB_FULL);
        let fallback = DecodedColorMetadata::transport_default();
        assert_eq!(frame.descriptor.source_color.as_ref(), Some(&fallback));
        assert_eq!(fallback.color, DECODER_TRANSPORT_COLOR);
        assert!(fallback.assumptions.transfer_assumed_srgb);
        assert!(fallback.assumptions.primaries_assumed_rec709);
    }
}
