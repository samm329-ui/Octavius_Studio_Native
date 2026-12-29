use super::frame::*;
use super::spaces::{apply3, gamut_matrix, to_f32, Gamut};
use super::{ColorInfo, HdrMetadata, Matrix, Primaries, Range, Transfer};

fn rgba8(width: u32, height: u32, pixels: &[[u8; 4]], alpha: AlphaMode, color: ColorInfo) -> CanonicalFrame {
    let data: Vec<u8> = pixels.iter().flat_map(|p| p.iter().copied()).collect();
    let d = FrameDescriptor::tight(width, height, PixelFormat::Rgba8, alpha, color).unwrap();
    CanonicalFrame::new(d, data).unwrap()
}

fn read_working(frame: &CanonicalFrame, x: usize, y: usize) -> [f32; 4] {
    let row = y * frame.descriptor.stride as usize;
    let i = row + x * 8;
    let read = |k: usize| f16_to_f32(u16::from_le_bytes([frame.data[i + k * 2], frame.data[i + k * 2 + 1]]));
    [read(0), read(1), read(2), read(3)]
}

fn assert_close(actual: f32, expected: f32, tol: f32, what: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{what}: actual {actual}, expected {expected} (tol {tol})"
    );
}

#[test]
fn pixel_format_layout_properties() {
    assert_eq!(PixelFormat::Rgba8.bytes_per_pixel(), 4);
    assert_eq!(PixelFormat::Bgra8.channel_order(), ChannelOrder::Bgra);
    assert_eq!(PixelFormat::Rgba16.bytes_per_pixel(), 8);
    assert_eq!(PixelFormat::Rgba16.bits_per_component(), 16);
    assert_eq!(PixelFormat::Rgba16Float.bytes_per_pixel(), 8);
    assert_eq!(PixelFormat::Rgba32Float.bytes_per_pixel(), 16);
    assert!(PixelFormat::Rgba16Float.is_float());
    assert!(PixelFormat::Rgba16.is_integer());
    assert_eq!(PixelFormat::WORKING, PixelFormat::Rgba16Float);
}

#[test]
fn descriptor_validation_rejects_bad_layouts() {
    assert_eq!(
        FrameDescriptor::tight(0, 4, PixelFormat::Rgba8, AlphaMode::Straight, ColorInfo::SRGB_FULL),
        Err(FrameError::ZeroWidth)
    );
    assert_eq!(
        FrameDescriptor::tight(4, 0, PixelFormat::Rgba8, AlphaMode::Straight, ColorInfo::SRGB_FULL),
        Err(FrameError::ZeroHeight)
    );
    let mut d = FrameDescriptor::tight(4, 2, PixelFormat::Rgba8, AlphaMode::Straight, ColorInfo::SRGB_FULL).unwrap();
    assert_eq!(d.stride, 16);
    d.stride = 8;
    assert_eq!(d.validate(), Err(FrameError::StrideTooSmall { expected: 16, actual: 8 }));

    let d = FrameDescriptor::tight(2, 2, PixelFormat::Rgba8, AlphaMode::Straight, ColorInfo::SRGB_FULL).unwrap();
    assert_eq!(
        CanonicalFrame::new(d.clone(), vec![0u8; 8]),
        Err(FrameError::BufferSizeMismatch { expected: 16, actual: 8 })
    );
    // Padded stride is accepted when the buffer matches `stride * height`.
    let mut padded = d;
    padded.stride = 12;
    let frame = CanonicalFrame::new(padded, vec![0u8; 24]).unwrap();
    assert_eq!(frame.row(0).unwrap().len(), 8);
    assert_eq!(frame.row(2), None);
}

#[test]
fn time_base_rejects_zero_terms() {
    assert_eq!(
        TimeBase::new(0, 1),
        Err(FrameError::InvalidTimeBase { num: 0, den: 1 })
    );
    assert_eq!(
        TimeBase::new(1, 0),
        Err(FrameError::InvalidTimeBase { num: 1, den: 0 })
    );
    let ts = FrameTimestamp { time_base: TimeBase::MILLISECONDS, pts: 1_500 };
    assert_eq!(ts.to_ms(), Some(1_500.0));
    let us = FrameTimestamp { time_base: TimeBase::MICROSECONDS, pts: 33_333 };
    assert!((us.to_ms().unwrap() - 33.333).abs() < 1e-9);
}

#[test]
fn half_float_roundtrip_and_edges() {
    for v in [0.0f32, -0.0, 1.0, -2.0, 0.5, 0.25, 65504.0, 6.103_515_6e-5, 1.0 / 16384.0] {
        let h = f32_to_f16(v);
        let back = f16_to_f32(h);
        assert!((back - v).abs() <= v.abs() * 1e-3 + 1e-7, "{v} -> {h:#06x} -> {back}");
    }
    assert_eq!(f32_to_f16(1.0), 0x3c00);
    assert_eq!(f32_to_f16(0.0), 0x0000);
    assert_eq!(f32_to_f16(-0.0), 0x8000);
    assert_eq!(f16_to_f32(0x3c00), 1.0);
    assert_eq!(f16_to_f32(0x7c00), f32::INFINITY);
    assert_eq!(f16_to_f32(0xfc00), f32::NEG_INFINITY);
    assert!(f16_to_f32(0x7e00).is_nan());
    assert_eq!(f32_to_f16(70_000.0), 0x7c00);
    assert!(f16_to_f32(f32_to_f16(f32::NAN)).is_nan());
    // Subnormal half: 2^-24.
    assert_eq!(f16_to_f32(0x0001), 5.960_464_5e-8);
    assert_eq!(f32_to_f16(5.960_464_5e-8), 0x0001);
}

#[test]
fn rgba8_srgb_straight_to_working_is_linear_premultiplied() {
    let frame = rgba8(
        4,
        1,
        &[
            [255, 0, 0, 255],
            [255, 255, 255, 128],
            [0, 0, 0, 0],
            [128, 128, 128, 255],
        ],
        AlphaMode::Straight,
        ColorInfo::SRGB_FULL,
    );
    let w = frame.to_working().unwrap();
    assert!(w.descriptor.is_canonical_working());
    assert_eq!(w.format(), PixelFormat::Rgba16Float);
    assert_eq!(w.descriptor.stride, 32);

    let red = read_working(&w, 0, 0);
    assert_close(red[0], 1.0, 1e-3, "red.r");
    assert_close(red[1], 0.0, 1e-6, "red.g");
    assert_close(red[2], 0.0, 1e-6, "red.b");
    assert_close(red[3], 1.0, 1e-3, "red.a");

    let half_white = read_working(&w, 1, 0);
    let a = 128.0 / 255.0;
    assert_close(half_white[0], a, 1e-3, "half white premultiplied r");
    assert_close(half_white[1], a, 1e-3, "half white premultiplied g");
    assert_close(half_white[2], a, 1e-3, "half white premultiplied b");
    assert_close(half_white[3], a, 1e-3, "half white a");

    let transparent = read_working(&w, 2, 0);
    assert_eq!(transparent, [0.0, 0.0, 0.0, 0.0]);

    let mid = read_working(&w, 3, 0);
    let expected = super::srgb_to_linear(128.0 / 255.0);
    assert_close(mid[0], expected, 1e-3, "mid gray linear");
}

#[test]
fn bgra8_uses_bgra_channel_order() {
    let bgra = rgba8(1, 1, &[[10, 20, 30, 255]], AlphaMode::Straight, ColorInfo::SRGB_FULL);
    let mut d = bgra.descriptor.clone();
    d.format = PixelFormat::Bgra8;
    let bgra = CanonicalFrame::new(d, bgra.data).unwrap();
    let rgba = rgba8(1, 1, &[[30, 20, 10, 255]], AlphaMode::Straight, ColorInfo::SRGB_FULL);
    let a = bgra.to_working().unwrap();
    let b = rgba.to_working().unwrap();
    assert_eq!(a.data, b.data);
}

#[test]
fn opaque_8bit_working_matches_scalar_half_conversion() {
    for transfer in [Transfer::Srgb, Transfer::Bt709] {
        for format in [PixelFormat::Rgba8, PixelFormat::Bgra8] {
            let color = ColorInfo { transfer, ..ColorInfo::SRGB_FULL };
            let descriptor = FrameDescriptor::tight(259, 1, format, AlphaMode::Opaque, color).unwrap();
            let mut data = Vec::new();
            let mut expected = Vec::new();
            for index in 0..259 {
                let i = index as u8;
                let pixel = [i, 255 - i, i.wrapping_mul(73), i];
                data.extend_from_slice(&pixel);
                let rgb = if format == PixelFormat::Bgra8 {
                    [pixel[2], pixel[1], pixel[0]]
                } else {
                    [pixel[0], pixel[1], pixel[2]]
                };
                for channel in rgb {
                    let linear = super::to_linear(channel as f32 / 255.0, transfer) * 1.0;
                    expected.extend_from_slice(&f32_to_f16(linear.clamp(-65504.0, 65504.0)).to_le_bytes());
                }
                expected.extend_from_slice(&f32_to_f16(1.0).to_le_bytes());
            }
            let frame = CanonicalFrame::new(descriptor, data).unwrap();
            let working = frame.to_working().unwrap();
            assert_eq!(working.data, expected, "{transfer:?} {format:?}");
            assert!(working.descriptor.is_canonical_working());
        }
    }
}

#[test]
fn sixteen_bit_precision_survives_conversion() {
    // 0x8000 (16-bit mid) has no exact 8-bit equivalent: sRGB(0.5000076) ≈ 188.
    let data: Vec<u8> = [32768u16, 0, 0, 65535]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    let d = FrameDescriptor::tight(1, 1, PixelFormat::Rgba16, AlphaMode::Straight, ColorInfo::SRGB_FULL).unwrap();
    let frame = CanonicalFrame::new(d, data).unwrap();
    let w = frame.to_working().unwrap();
    let p = read_working(&w, 0, 0);
    let expected = super::srgb_to_linear(32768.0 / 65535.0);
    assert_close(p[0], expected, 1e-4, "16-bit mid linear");
    let out = frame.to_rgba8_srgb_straight().unwrap();
    // 16-bit mid encodes to ~128 in 8 bits; the f16 working hop may move it
    // by one code value (quantisation), never more.
    assert!((i32::from(out.data[0]) - 128).abs() <= 1, "got {:?}", &out.data[0..4]);
    assert_eq!(&out.data[1..4], &[0, 0, 255]);
}

#[test]
fn limited_range_maps_legal_codes_to_full_range() {
    let frame = rgba8(
        2,
        1,
        &[[16, 16, 16, 255], [235, 235, 235, 255]],
        AlphaMode::Straight,
        ColorInfo::REC709,
    );
    let w = frame.to_working().unwrap();
    let black = read_working(&w, 0, 0);
    let white = read_working(&w, 1, 0);
    assert_close(black[0], 0.0, 1e-6, "limited black");
    assert_close(white[0], 1.0, 1e-3, "limited white");

    let back = frame.to_rgba8_srgb_straight().unwrap();
    assert_eq!(&back.data[0..4], &[0, 0, 0, 255]);
    assert_eq!(&back.data[4..8], &[255, 255, 255, 255]);
}

#[test]
fn limited_range_is_rejected_for_float_formats() {
    let mut color = ColorInfo::SRGB_FULL;
    color.range = Range::Limited;
    let d = FrameDescriptor::tight(1, 1, PixelFormat::Rgba16Float, AlphaMode::Straight, color).unwrap();
    let frame = CanonicalFrame::new(d, vec![0u8; 8]).unwrap();
    assert_eq!(
        frame.to_working(),
        Err(FrameError::UnsupportedRange { format: PixelFormat::Rgba16Float })
    );
}

#[test]
fn alpha_modes_are_normalised_to_premultiplied_working() {
    // Premultiplied 50% red == straight 50% red once converted.
    let premul = rgba8(1, 1, &[[128, 0, 0, 128]], AlphaMode::Premultiplied, ColorInfo::SRGB_FULL);
    let straight = rgba8(1, 1, &[[255, 0, 0, 128]], AlphaMode::Straight, ColorInfo::SRGB_FULL);
    let a = premul.to_working().unwrap();
    let b = straight.to_working().unwrap();
    let pa = read_working(&a, 0, 0);
    let pb = read_working(&b, 0, 0);
    for k in 0..4 {
        assert_close(pa[k], pb[k], 1e-2, &format!("premultiplied vs straight channel {k}"));
    }
    assert_close(pa[0], 128.0 / 255.0, 1e-2, "premultiplied red");

    // Opaque ignores the stored alpha value.
    let opaque = rgba8(1, 1, &[[255, 255, 255, 0]], AlphaMode::Opaque, ColorInfo::SRGB_FULL);
    let ow = opaque.to_working().unwrap();
    let p = read_working(&ow, 0, 0);
    assert_close(p[3], 1.0, 1e-3, "opaque alpha");
    assert_close(p[0], 1.0, 1e-3, "opaque red");
}

#[test]
fn primaries_conversion_uses_gamut_matrix() {
    // P3-D65 pure red is outside Rec.709: the working frame must hold the
    // matrix-converted linear value, not the unconverted one.
    let frame = rgba8(1, 1, &[[255, 0, 0, 255]], AlphaMode::Straight, ColorInfo { primaries: Primaries::P3D65, ..ColorInfo::SRGB_FULL });
    let w = frame.to_working().unwrap();
    let p = read_working(&w, 0, 0);
    let m = to_f32(&gamut_matrix(Gamut::from_primaries(Primaries::P3D65), Gamut::from_primaries(Primaries::Bt709)));
    let expected = apply3(&m, [1.0, 0.0, 0.0]);
    assert_close(p[0], expected[0], 5e-3, "P3 red -> 709 r");
    assert_close(p[1], expected[1], 5e-3, "P3 red -> 709 g");
    assert_close(p[2], expected[2], 5e-3, "P3 red -> 709 b");
    // The conversion must actually change the value.
    assert!((p[0] - 1.0).abs() > 1e-3 || p[1].abs() > 1e-3 || p[2].abs() > 1e-3);
}

#[test]
fn linear_float_source_encodes_to_srgb_bytes() {
    // 0.5 linear, straight, opaque -> sRGB 188.
    let mut data = Vec::new();
    for v in [0.5f32, 0.0, 0.0, 1.0] {
        data.extend_from_slice(&f32_to_f16(v).to_le_bytes());
    }
    let color = ColorInfo { matrix: Matrix::Bt709, transfer: Transfer::Linear, primaries: Primaries::Bt709, range: Range::Full };
    let d = FrameDescriptor::tight(1, 1, PixelFormat::Rgba16Float, AlphaMode::Straight, color).unwrap();
    let frame = CanonicalFrame::new(d, data).unwrap();
    let out = frame.to_rgba8_srgb_straight().unwrap();
    assert_eq!(out.data, vec![188, 0, 0, 255]);
    assert!(out.descriptor.is_renderer_rgba8());
}

#[test]
fn renderer_encoding_roundtrips_byte_for_byte() {
    let pixels = [
        [0, 0, 0, 255],
        [255, 255, 255, 255],
        [255, 0, 0, 255],
        [10, 20, 30, 255],
        [200, 150, 100, 64],
        [1, 2, 3, 4],
    ];
    let frame = rgba8(6, 1, &pixels, AlphaMode::Straight, ColorInfo::SRGB_FULL);
    let w = frame.to_working().unwrap();
    let back = w.to_rgba8_srgb_straight().unwrap();
    for (i, expected) in pixels.iter().enumerate() {
        let actual = &back.data[i * 4..i * 4 + 4];
        for k in 0..4 {
            assert!(
                (actual[k] as i32 - expected[k] as i32).abs() <= 1,
                "pixel {i} channel {k}: got {:?}, expected {:?}",
                actual,
                expected
            );
        }
    }
    // A frame already in the renderer encoding is copied without re-encoding.
    let compat = frame.to_rgba8_srgb_straight().unwrap();
    assert_eq!(compat.data, frame.data);
    assert_eq!(compat.descriptor.color, ColorInfo::SRGB_FULL);
}

#[test]
fn hdr_metadata_timestamp_and_identity_are_preserved() {
    let mut frame = rgba8(1, 1, &[[128, 64, 32, 255]], AlphaMode::Straight, ColorInfo::SRGB_FULL);
    frame.descriptor.hdr = HdrMetadata {
        mastering_max_nits: Some(1000.0),
        mastering_min_nits: Some(0.005),
        max_cll: Some(600.0),
        max_fall: Some(400.0),
    };
    frame.descriptor.timestamp = Some(FrameTimestamp {
        time_base: TimeBase::new(1, 30_000).unwrap(),
        pts: 1_001,
    });
    frame.descriptor.frame_id = Some(FrameId(42));

    let w = frame.to_working().unwrap();
    assert_eq!(w.descriptor.hdr, frame.descriptor.hdr);
    assert_eq!(w.descriptor.timestamp, frame.descriptor.timestamp);
    assert_eq!(w.descriptor.frame_id, frame.descriptor.frame_id);

    let back = w.to_rgba8_srgb_straight().unwrap();
    assert_eq!(back.descriptor.hdr, frame.descriptor.hdr);
    assert_eq!(back.descriptor.timestamp, frame.descriptor.timestamp);
    assert_eq!(back.descriptor.frame_id, frame.descriptor.frame_id);
}

#[test]
fn working_conversion_is_idempotent() {
    let frame = rgba8(2, 1, &[[255, 0, 0, 255], [0, 255, 0, 128]], AlphaMode::Straight, ColorInfo::SRGB_FULL);
    let w = frame.to_working().unwrap();
    let w2 = w.to_working().unwrap();
    assert_eq!(w.data, w2.data);
    assert_eq!(w.descriptor, w2.descriptor);
}

#[test]
fn descriptor_serialization_roundtrip() {
    let mut d = FrameDescriptor::tight(1920, 1080, PixelFormat::Rgba8, AlphaMode::Straight, ColorInfo::SRGB_FULL).unwrap();
    d.hdr = HdrMetadata {
        mastering_max_nits: Some(1000.0),
        mastering_min_nits: Some(0.005),
        max_cll: Some(600.0),
        max_fall: Some(400.0),
    };
    d.timestamp = Some(FrameTimestamp { time_base: TimeBase::new(1, 30).unwrap(), pts: 7 });
    d.frame_id = Some(FrameId(9));
    d.source_color = Some(crate::source::DecodedColorMetadata::transport_default());
    let json = serde_json::to_string(&d).unwrap();
    let back: FrameDescriptor = serde_json::from_str(&json).unwrap();
    assert_eq!(back, d);
    assert_eq!(back.stride, 1920 * 4);
    // Frames without a decoder record serialize without the field and read
    // back as None (pre-carrier JSON stays readable).
    let mut bare = FrameDescriptor::tight(2, 2, PixelFormat::Rgba8, AlphaMode::Straight, ColorInfo::SRGB_FULL).unwrap();
    bare.source_color = None;
    let json = serde_json::to_string(&bare).unwrap();
    assert!(!json.contains("source_color"), "None carrier must be skipped: {json}");
    let back: FrameDescriptor = serde_json::from_str(&json).unwrap();
    assert_eq!(back.source_color, None);
}

#[test]
fn source_color_record_survives_canonical_conversions() {
    use crate::source::{ConversionBackend, DecodedColorMetadata, SourceColorMetadata, Tagged};

    // BT.2020 / PQ source decoded by FFmpeg: every tag known, no assumptions.
    let record = DecodedColorMetadata::backend_converted(
        SourceColorMetadata::from_raw_tags(Some("tv"), Some("bt2020nc"), Some("smpte2084"), Some("bt2020")),
        ConversionBackend::FfmpegSwscale,
    );
    let mut frame = rgba8(1, 1, &[[200, 100, 30, 255]], AlphaMode::Opaque, record.color);
    frame.descriptor.source_color = Some(record.clone());

    let working = frame.to_working().unwrap();
    assert_eq!(working.descriptor.color, ColorInfo::LINEAR_REC709_FULL);
    assert_eq!(working.descriptor.source_color.as_ref(), Some(&record));

    let compat = frame.to_rgba8_srgb_straight().unwrap();
    assert_eq!(compat.descriptor.color, ColorInfo::SRGB_FULL);
    assert_eq!(compat.descriptor.source_color.as_ref(), Some(&record));
    // Source facts inside the carrier are untouched by conversion.
    assert_eq!(record.source.transfer, Tagged::Known(Transfer::Pq));
    assert!(record.assumptions.none());
}
