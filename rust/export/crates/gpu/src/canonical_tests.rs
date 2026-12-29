//! EO08 Increment 3b — CPU/GPU canonical representation and parity tests.
//!
//! The CPU canonical conversion (`ner_color::frame`) is the reference. Tests
//! that need a GPU execute on the real `wgpu` device and read pixels back; if
//! no adapter is available they print `SKIP`/`UNVERIFIED` and return without
//! claiming a pass (the repository's existing GPU-test convention).

use std::collections::HashMap;
use std::sync::Arc;

use ner_color::frame::{
    f16_to_f32, f32_to_f16, AlphaMode, CanonicalFrame, FrameDescriptor, FrameError, PixelFormat,
};
use ner_color::{linear_to_srgb, srgb_to_linear, ColorInfo, Matrix, Primaries, Range, Transfer};
use ner_render_graph::{BlendMode, CompositeLayer, Port};

use crate::canonical::*;
use crate::device::GpuDevice;
use crate::executor::RenderGraphExecutor;
use crate::shaders;

// ─── CPU helpers ─────────────────────────────────────────────────────────────

fn quantize8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn rgba8_frame(width: u32, height: u32, pixels: &[[u8; 4]]) -> CanonicalFrame {
    rgba8_frame_tagged(width, height, pixels, ColorInfo::SRGB_FULL)
}

fn rgba8_frame_tagged(
    width: u32,
    height: u32,
    pixels: &[[u8; 4]],
    color: ColorInfo,
) -> CanonicalFrame {
    assert_eq!(pixels.len(), (width * height) as usize);
    let mut data = Vec::with_capacity(pixels.len() * 4);
    for p in pixels {
        data.extend_from_slice(p);
    }
    let descriptor = FrameDescriptor::tight(
        width,
        height,
        PixelFormat::Rgba8,
        AlphaMode::Straight,
        color,
    )
    .expect("descriptor");
    CanonicalFrame::new(descriptor, data).expect("frame")
}

fn working_frame(width: u32, height: u32, linear_premul: &[[f32; 4]]) -> CanonicalFrame {
    assert_eq!(linear_premul.len(), (width * height) as usize);
    let mut data = Vec::with_capacity(linear_premul.len() * 8);
    for p in linear_premul {
        for c in p {
            data.extend_from_slice(&f32_to_f16(*c).to_le_bytes());
        }
    }
    let descriptor = FrameDescriptor::tight(
        width,
        height,
        PixelFormat::Rgba16Float,
        AlphaMode::Premultiplied,
        ColorInfo::LINEAR_REC709_FULL,
    )
    .expect("descriptor");
    CanonicalFrame::new(descriptor, data).expect("frame")
}

fn pixel_u8(frame: &CanonicalFrame, index: usize) -> [u8; 4] {
    let i = index * 4;
    [
        frame.data[i],
        frame.data[i + 1],
        frame.data[i + 2],
        frame.data[i + 3],
    ]
}

/// CPU reference for the production GPU `fs_composite` Normal (source-over)
/// mode: both inputs are straight-alpha sRGB8; blending happens in linear
/// light; the result is encoded back to sRGB8 and quantized to nearest.
fn cpu_composite_normal(bg: [u8; 4], src: [u8; 4], opacity: f32) -> [u8; 4] {
    let dec = |v: u8| srgb_to_linear(f32::from(v) / 255.0);
    let src_a = f32::from(src[3]) / 255.0 * opacity;
    let dst_a = f32::from(bg[3]) / 255.0;
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 0.0 {
        return [0, 0, 0, 0];
    }
    let mut out = [0u8; 4];
    for c in 0..3 {
        let s = dec(src[c]) * src_a;
        let d = dec(bg[c]) * dst_a * (1.0 - src_a);
        out[c] = quantize8(linear_to_srgb((s + d) / out_a));
    }
    out[3] = quantize8(out_a);
    out
}

/// CPU reference for a GPU copy pass through `Rgba8UnormSrgb` sampling and
/// writing: sRGB decode (auto on sample) then sRGB encode (auto on write).
/// Alpha is never transfer-encoded and passes through unchanged.
fn cpu_srgb_roundtrip(p: [u8; 4]) -> [u8; 4] {
    let enc = |v: u8| quantize8(linear_to_srgb(srgb_to_linear(f32::from(v) / 255.0)));
    [enc(p[0]), enc(p[1]), enc(p[2]), p[3]]
}

fn max_abs_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

// ─── Pure-CPU boundary tests (always execute) ───────────────────────────────

#[test]
fn representation_constants_describe_the_production_gpu_path() {
    assert_eq!(GPU_WORKING_FORMAT, wgpu::TextureFormat::Rgba8UnormSrgb);
    assert_eq!(GPU_WORKING_BYTES_PER_PIXEL, 4);
    assert_eq!(GPU_WORKING_ALPHA, AlphaMode::Straight);
    assert_eq!(GPU_WORKING_COLOR, ColorInfo::SRGB_FULL);
    assert_eq!(GPU_COPY_ROW_ALIGNMENT, 256);

    let prod = GpuRepresentation::Rgba8UnormSrgbStraight;
    assert!(prod.is_production());
    assert_eq!(prod.texture_format(), wgpu::TextureFormat::Rgba8UnormSrgb);
    assert_eq!(prod.bytes_per_pixel(), 4);
    assert_eq!(prod.alpha(), AlphaMode::Straight);
    assert_eq!(prod.color(), ColorInfo::SRGB_FULL);

    let f16 = GpuRepresentation::Rgba16FloatLinearPremultiplied;
    assert!(!f16.is_production());
    assert_eq!(f16.texture_format(), wgpu::TextureFormat::Rgba16Float);
    assert_eq!(f16.bytes_per_pixel(), 8);
    assert_eq!(f16.alpha(), AlphaMode::Premultiplied);
    assert_eq!(f16.color(), ColorInfo::LINEAR_REC709_FULL);
}

#[test]
fn rgba8_compatible_frame_crosses_gpu_boundary_byte_for_byte() {
    let pixels: Vec<[u8; 4]> = vec![
        [0, 0, 0, 255],
        [255, 255, 255, 255],
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [1, 2, 253, 255],
        [127, 128, 129, 128],
        [10, 20, 30, 0],
        [200, 100, 50, 0],
        [64, 32, 16, 64],
        [255, 255, 255, 1],
        [12, 34, 56, 200],
    ];
    let frame = rgba8_frame(4, 3, &pixels);
    let bytes = canonical_to_gpu_bytes(&frame).expect("convert");
    assert_eq!(bytes, frame.data, "compatible Rgba8 frame must be byte-exact");

    let back = gpu_readback_to_canonical(&bytes, 4, 3).expect("wrap readback");
    assert_eq!(back.descriptor.color, ColorInfo::SRGB_FULL);
    assert_eq!(back.descriptor.alpha, AlphaMode::Straight);
    assert_eq!(back.descriptor.format, PixelFormat::Rgba8);
    assert!(back.descriptor.is_renderer_rgba8());
    assert_eq!(back.data, frame.data);

    assert_eq!(
        gpu_readback_to_canonical(&bytes[..bytes.len() - 1], 4, 3),
        Err(FrameError::BufferSizeMismatch {
            expected: bytes.len(),
            actual: bytes.len() - 1
        })
    );
}

#[test]
fn working_frame_conversion_to_gpu_bytes_is_lossy_but_bounded() {
    // Every 8-bit level at alpha 1.0 and 0.5 must survive the
    // sRGB8 → linear f16 premultiplied → sRGB8 round trip within 1 LSB.
    let mut max_err = 0u8;
    for alpha in [255u8, 128, 64] {
        for v in 0..=255u8 {
            let src = [v, 255 - v, v / 2, alpha];
            let frame = rgba8_frame(1, 1, &[src]);
            let working = frame.to_working().expect("to working");
            assert!(working.descriptor.is_canonical_working());
            let gpu = canonical_to_gpu_bytes(&working).expect("working -> gpu");
            let err = max_abs_diff(&gpu, &src);
            max_err = max_err.max(err);
            assert!(
                err <= 1,
                "level {v} alpha {alpha}: working->gpu {:?} differs from {src:?} by {err}",
                gpu
            );
        }
    }
    eprintln!("[EO08_3B_CPU] working(Rgba16Float)->GPU(Rgba8UnormSrgb) max abs error = {max_err} LSB");
}

#[test]
fn transparent_nonzero_rgb_is_a_documented_working_space_loss() {
    // Premultiplied working space cannot represent straight RGB under alpha 0;
    // the canonical conversion zeroes it. The byte-exact Rgba8 path preserves
    // it (covered above), so the loss only occurs when entering the working
    // representation.
    let src = [200u8, 100, 50, 0];
    let frame = rgba8_frame(1, 1, &[src]);
    let working = frame.to_working().expect("to working");
    for k in 0..4 {
        let bits = u16::from_le_bytes([working.data[k * 2], working.data[k * 2 + 1]]);
        assert_eq!(f16_to_f32(bits), 0.0, "channel {k} must be zero when premultiplied at alpha 0");
    }
    let gpu = canonical_to_gpu_bytes(&working).expect("working -> gpu");
    assert_eq!(gpu, vec![0, 0, 0, 0]);
}

#[test]
fn premultiplied_and_straight_inputs_convert_consistently() {
    // Straight alpha 0.5, linear 0.25 grey: straight input → working →
    // GPU bytes must match the explicit premultiplied f16 input path.
    let straight_px = [188u8, 188, 188, 128];
    let straight = rgba8_frame(1, 1, &[straight_px]);
    let from_straight = canonical_to_gpu_bytes(&straight).expect("straight -> gpu");

    // Build the equivalent premultiplied linear f16 frame directly.
    let lin = srgb_to_linear(188.0 / 255.0);
    let a = 128.0 / 255.0;
    let premul = working_frame(1, 1, &[[lin * a, lin * a, lin * a, a]]);
    let from_premul = canonical_to_gpu_bytes(&premul).expect("premul -> gpu");

    assert!(
        max_abs_diff(&from_straight, &from_premul) <= 1,
        "straight {:?} vs premultiplied {:?}",
        from_straight,
        from_premul
    );
}

#[test]
fn higher_precision_inputs_convert_with_bounded_quantization() {
    // Rgba32Float linear premultiplied input (alpha 1.0) above an 8-bit sRGB
    // level: conversion must round to nearest, not truncate.
    let v = srgb_to_linear(129.0 / 255.0);
    let mut data = Vec::new();
    for c in [v, v, v, 1.0f32] {
        data.extend_from_slice(&c.to_le_bytes());
    }
    let descriptor = FrameDescriptor::tight(
        1,
        1,
        PixelFormat::Rgba32Float,
        AlphaMode::Premultiplied,
        ColorInfo::LINEAR_REC709_FULL,
    )
    .expect("descriptor");
    let frame = CanonicalFrame::new(descriptor, data).expect("frame");
    let gpu = canonical_to_gpu_bytes(&frame).expect("convert");
    // sRGB(129/255) linear re-encoded must round to 129 (not truncate to 128).
    assert_eq!(gpu[0], 129);
    assert_eq!(gpu[3], 255);

    // Rgba16 (u16) sRGB straight input: full-range 16-bit → 8-bit.
    let mut data16 = Vec::new();
    for c in [65535u16, 40000, 0, 65535] {
        data16.extend_from_slice(&c.to_le_bytes());
    }
    let d16 = FrameDescriptor::tight(
        1,
        1,
        PixelFormat::Rgba16,
        AlphaMode::Straight,
        ColorInfo::SRGB_FULL,
    )
    .expect("descriptor");
    let f16 = CanonicalFrame::new(d16, data16).expect("frame");
    let gpu16 = canonical_to_gpu_bytes(&f16).expect("convert");
    assert_eq!(gpu16[0], 255);
    let expected_mid = quantize8(linear_to_srgb(srgb_to_linear(40000.0 / 65535.0)));
    assert_eq!(gpu16[1], expected_mid);
    assert_eq!(gpu16[2], 0);
    assert_eq!(gpu16[3], 255);
}

#[test]
fn pq_and_hlg_transfer_decode_without_tone_mapping() {
    // PQ/HLG inputs are transfer-decoded into linear light; no tone mapping is
    // applied, so PQ values above SDR white clip at the 8-bit sRGB boundary.
    for transfer in [Transfer::Pq, Transfer::Hlg] {
        let color = ColorInfo {
            matrix: Matrix::Bt709,
            transfer,
            primaries: Primaries::Bt709,
            range: Range::Full,
        };
        let inputs: [[u8; 4]; 4] = [
            [100, 100, 100, 255],
            [180, 180, 180, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 255],
        ];
        let frame = rgba8_frame_tagged(4, 1, &inputs, color);
        let working = frame.to_working().expect("to working");
        let gpu = canonical_to_gpu_bytes(&frame).expect("convert");
        for (i, src) in inputs.iter().enumerate() {
            let lin = ner_color::to_linear(f32::from(src[0]) / 255.0, transfer);
            let expected = quantize8(linear_to_srgb(lin.clamp(0.0, 1.0)));
            assert_eq!(
                gpu[i * 4],
                expected,
                "{transfer:?} input {} decoded to linear {lin} -> sRGB byte {expected}",
                src[0]
            );
            // Working frame carries the un-clipped linear value premultiplied.
            let wbits = u16::from_le_bytes([working.data[i * 8], working.data[i * 8 + 1]]);
            let wlin = f16_to_f32(wbits);
            assert!(
                (wlin - lin).abs() <= lin.abs() * 1e-3 + 1e-6,
                "{transfer:?}: working linear {wlin} vs expected {lin}"
            );
        }
        if transfer == Transfer::Pq {
            // 255 encodes 10 000 nits = 100.0 in the normalised PQ scale,
            // which clips to 255 in sRGB without tone mapping.
            assert!(ner_color::to_linear(1.0, Transfer::Pq) > 1.0);
            assert_eq!(gpu[2 * 4], 255, "PQ above SDR white must clip, not tone-map");
        }
    }
}

// ─── GPU execution tests (SKIP if no adapter) ────────────────────────────────

async fn gpu_or_skip(test_name: &str) -> Option<GpuDevice> {
    match GpuDevice::new().await {
        Ok(Some(dev)) => Some(dev),
        Ok(None) => {
            eprintln!("SKIP {test_name}: no GPU adapter available (UNVERIFIED on this machine)");
            None
        }
        Err(e) => {
            eprintln!("SKIP {test_name}: GPU device creation failed: {e} (UNVERIFIED)");
            None
        }
    }
}

#[tokio::test]
async fn preview_gpu_frame_keeps_texture_and_rejects_stale_generation() {
    let Some(dev) = gpu_or_skip("preview_gpu_frame_keeps_texture_and_rejects_stale_generation").await
    else {
        return;
    };
    let texture = Arc::new(dev.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("preview_contract"),
        size: wgpu::Extent3d { width: 4, height: 2, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: GPU_WORKING_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    }));
    let frame = GpuCanonicalFrame::for_preview(Arc::clone(&texture), Some(dev.generation()), 12.5, 7)
        .expect("valid GPU frame");
    assert!(Arc::ptr_eq(&frame.texture, &texture));
    assert_eq!(frame.descriptor.timestamp.unwrap().pts, 12_500);
    assert_eq!(frame.descriptor.frame_id.unwrap().0, 7);
    assert_eq!(frame.descriptor.color, GPU_WORKING_COLOR);
    assert_eq!(frame.descriptor.alpha, GPU_WORKING_ALPHA);
    assert!(frame.validate_consumer_generation(dev.generation()).is_ok());
    assert!(matches!(
        frame.validate_consumer_generation(dev.generation() + 1),
        Err(GpuFrameError::DeviceMismatch { .. })
    ));
    assert!(matches!(
        GpuCanonicalFrame::for_preview(Arc::clone(&texture), None, 12.5, 7),
        Err(GpuFrameError::MissingGeneration)
    ));
    assert!(matches!(
        GpuCanonicalFrame::for_preview(Arc::clone(&texture), Some(dev.generation()), f64::NAN, 7),
        Err(GpuFrameError::InvalidTimestamp)
    ));
    let wrong = FrameDescriptor::tight(4, 2, PixelFormat::Rgba16Float,
        AlphaMode::Premultiplied, ColorInfo::LINEAR_REC709_FULL).unwrap();
    assert!(matches!(
        GpuCanonicalFrame::new(wrong, Arc::clone(&texture), Some(dev.generation())),
        Err(GpuFrameError::RepresentationMismatch)
    ));
    let fp16_texture = Arc::new(dev.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("preview_fp16_contract"),
        size: wgpu::Extent3d { width: 4, height: 2, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: GPU_F16_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    }));
    assert!(matches!(
        GpuCanonicalFrame::for_preview(Arc::clone(&fp16_texture), Some(dev.generation()), 12.5, 8),
        Err(GpuFrameError::RepresentationMismatch)
    ));
    // Wave 2C: the native presenter labels FP16 working textures honestly via
    // `for_working` instead of manufacturing an RGBA8 artifact here.
    let working = GpuCanonicalFrame::for_working(
        Arc::clone(&fp16_texture), Some(dev.generation()), 12.5, 8,
    ).expect("FP16 working frame");
    assert_eq!(working.descriptor.format, PixelFormat::Rgba16Float);
    assert_eq!(working.descriptor.alpha, AlphaMode::Premultiplied);
    assert_eq!(working.descriptor.color, ColorInfo::LINEAR_REC709_FULL);
    assert_eq!(working.descriptor.timestamp.unwrap().pts, 12_500);
    assert_eq!(working.descriptor.frame_id.unwrap().0, 8);
    assert!(matches!(
        GpuCanonicalFrame::for_working(Arc::clone(&texture), Some(dev.generation()), 12.5, 7),
        Err(GpuFrameError::RepresentationMismatch)
    ));
    let fp16_descriptor = FrameDescriptor::tight(4, 2, PixelFormat::Rgba16Float,
        AlphaMode::Premultiplied, ColorInfo::LINEAR_REC709_FULL).unwrap();
    let fp16_frame = GpuCanonicalFrame::new(fp16_descriptor, Arc::clone(&fp16_texture), Some(dev.generation())).unwrap();
    assert_eq!(fp16_frame.descriptor.format, PixelFormat::Rgba16Float);
    assert_eq!(fp16_frame.descriptor.alpha, AlphaMode::Premultiplied);
    assert_eq!(fp16_frame.descriptor.color, ColorInfo::LINEAR_REC709_FULL);
    assert_eq!(fp16_frame.descriptor.stride, 32);
    let wrong_alpha = FrameDescriptor::tight(4, 2, PixelFormat::Rgba16Float,
        AlphaMode::Straight, ColorInfo::LINEAR_REC709_FULL).unwrap();
    assert!(matches!(
        GpuCanonicalFrame::new(wrong_alpha, fp16_texture, Some(dev.generation())),
        Err(GpuFrameError::RepresentationMismatch)
    ));
    eprintln!("[EO08_5B_GPU] adapter={} backend={:?}; no readback/upload", dev.adapter_info.name, dev.adapter_info.backend);
}

/// Capability probe + representation cost measurement. Prints evidence used
/// by the EO08 3b architecture decision; never claims a GPU pass without an
/// adapter.
#[tokio::test]
async fn gpu_probe_reports_capabilities_and_representation_costs() {
    let Some(dev) = gpu_or_skip("gpu_probe_reports_capabilities_and_representation_costs").await
    else {
        return;
    };
    let info = dev.adapter_info.clone();
    eprintln!(
        "[EO08_3B_PROBE] adapter name={:?} backend={:?} device_type={:?} driver={:?} driver_info={:?}",
        info.name, info.backend, info.device_type, info.driver, info.driver_info
    );
    eprintln!(
        "[EO08_3B_PROBE] limits max_texture_dimension_2d={} max_buffer_size={}",
        dev.limits.max_texture_dimension_2d, dev.limits.max_buffer_size
    );
    eprintln!(
        "[EO08_3B_PROBE] features (requested empty) device_features_debug_len={:?}",
        dev.device.features().iter().count()
    );

    for (name, format) in [
        ("Rgba8UnormSrgb", wgpu::TextureFormat::Rgba8UnormSrgb),
        ("Rgba16Float", wgpu::TextureFormat::Rgba16Float),
    ] {
        let f = dev.adapter().get_texture_format_features(format);
        let filterable = f.flags.contains(wgpu::TextureFormatFeatureFlags::FILTERABLE);
        let render_attachment = f.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT);
        let texture_binding = f.allowed_usages.contains(wgpu::TextureUsages::TEXTURE_BINDING);
        let copy_src = f.allowed_usages.contains(wgpu::TextureUsages::COPY_SRC);
        let copy_dst = f.allowed_usages.contains(wgpu::TextureUsages::COPY_DST);
        eprintln!(
            "[EO08_3B_PROBE] format={name} allowed_usages={:?} flags={:?} filterable={filterable} render_attachment={render_attachment} texture_binding={texture_binding} copy_src={copy_src} copy_dst={copy_dst}",
            f.allowed_usages, f.flags
        );
        assert!(filterable, "{name} must be filterable for production sampling");
        assert!(render_attachment, "{name} must be render-attachment capable");
        assert!(copy_src && copy_dst, "{name} must support copy in/out");
    }

    // 1920x1080 cost measurement: upload + readback, 3 iterations each.
    let (w, h) = (1920u32, 1080u32);
    let pixels = (w * h) as usize;
    let rgba8_bytes = pixels * 4;
    let f16_bytes = pixels * 8;
    eprintln!(
        "[EO08_3B_PROBE] memory 1920x1080 rgba8={rgba8_bytes} bytes (4 bpp) f16={f16_bytes} bytes (8 bpp) ratio=2.0"
    );

    let mut rgba8_pixels = Vec::with_capacity(pixels as usize);
    for i in 0..pixels {
        let x = i % w as usize;
        let y = i / w as usize;
        rgba8_pixels.push([
            (x % 256) as u8,
            (y % 256) as u8,
            ((x + y) % 256) as u8,
            255,
        ]);
    }
    let frame8 = rgba8_frame(w, h, &rgba8_pixels);

    let mut f16_data = Vec::with_capacity(f16_bytes);
    let pattern: [f32; 4] = [0.25, 0.5, 0.125, 1.0];
    for _ in 0..pixels {
        for c in pattern {
            f16_data.extend_from_slice(&f32_to_f16(c).to_le_bytes());
        }
    }
    let f16_desc = FrameDescriptor::tight(
        w,
        h,
        PixelFormat::Rgba16Float,
        AlphaMode::Premultiplied,
        ColorInfo::LINEAR_REC709_FULL,
    )
    .expect("f16 descriptor");
    let frame16 = CanonicalFrame::new(f16_desc, f16_data).expect("f16 frame");

    let mut up8 = Vec::new();
    let mut rb8 = Vec::new();
    for _ in 0..3 {
        let t0 = std::time::Instant::now();
        let tex = upload_canonical_texture(&dev, &frame8, "probe_rgba8").expect("upload rgba8");
        dev.device.poll(wgpu::Maintain::Poll);
        up8.push(t0.elapsed().as_micros() as u64);
        let t1 = std::time::Instant::now();
        let back = readback_canonical(&dev, &tex).expect("readback rgba8");
        rb8.push(t1.elapsed().as_micros() as u64);
        assert_eq!(back.data.len(), rgba8_bytes);
    }

    let mut up16 = Vec::new();
    let mut rb16 = Vec::new();
    for _ in 0..3 {
        let t0 = std::time::Instant::now();
        let tex = upload_canonical_working_texture(&dev, &frame16, "probe_f16").expect("upload f16");
        dev.device.poll(wgpu::Maintain::Poll);
        up16.push(t0.elapsed().as_micros() as u64);
        let t1 = std::time::Instant::now();
        let back = readback_canonical(&dev, &tex).expect("readback f16");
        rb16.push(t1.elapsed().as_micros() as u64);
        assert_eq!(back.data.len(), f16_bytes);
    }

    let median = |mut v: Vec<u64>| {
        v.sort_unstable();
        v[v.len() / 2]
    };
    eprintln!("[EO08_3B_PROBE] rgba8 upload_us={up8:?} median_us={}", median(up8.clone()));
    eprintln!("[EO08_3B_PROBE] rgba8 readback_us={rb8:?} median_us={}", median(rb8.clone()));
    eprintln!("[EO08_3B_PROBE] f16 upload_us={up16:?} median_us={}", median(up16.clone()));
    eprintln!("[EO08_3B_PROBE] f16 readback_us={rb16:?} median_us={}", median(rb16.clone()));
}

#[tokio::test]
async fn gpu_upload_and_readback_preserve_rgba8_bytes_exactly() {
    let Some(dev) = gpu_or_skip("gpu_upload_and_readback_preserve_rgba8_bytes_exactly").await
    else {
        return;
    };
    // 7x3 exercises a tightly packed 28-byte row (not 256-byte aligned).
    let pixels: Vec<[u8; 4]> = (0..21u32)
        .map(|i| {
            [
                (i * 11) as u8,
                (255 - i * 7) as u8,
                (i * 37 % 256) as u8,
                match i % 5 {
                    0 => 0,
                    1 => 64,
                    2 => 128,
                    3 => 200,
                    _ => 255,
                },
            ]
        })
        .collect();
    let frame = rgba8_frame(7, 3, &pixels);
    let texture = upload_canonical_texture(&dev, &frame, "byte_exact").expect("upload");
    let back = readback_canonical(&dev, &texture).expect("readback");
    assert_eq!(back.data, frame.data, "upload + readback must be byte-exact");
    assert_eq!(back.descriptor.color, ColorInfo::SRGB_FULL);
    assert_eq!(back.descriptor.alpha, AlphaMode::Straight);
    assert!(back.descriptor.is_renderer_rgba8());
}

#[tokio::test]
async fn gpu_working_upload_preserves_unaligned_fp16_rows() {
    let Some(dev) = gpu_or_skip("gpu_working_upload_preserves_unaligned_fp16_rows").await else {
        return;
    };
    // Distinct rows and premultiplied values, including values above 1.0.
    let pixels: Vec<[f32; 4]> = (0..21)
        .map(|i| [i as f32 * 0.125, 0.25, 0.0625, 0.5])
        .collect();
    let frame = working_frame(7, 3, &pixels);
    let texture = upload_canonical_working_texture(&dev, &frame, "unaligned_fp16").expect("upload");
    let back = readback_canonical(&dev, &texture).expect("readback");
    assert_eq!(back.data, frame.data);
    assert_eq!(back.descriptor.color, frame.descriptor.color);
    assert_eq!(back.descriptor.alpha, frame.descriptor.alpha);
}

#[tokio::test]
async fn gpu_copy_pass_matches_canonical_conversion() {
    let Some(dev) = gpu_or_skip("gpu_copy_pass_matches_canonical_conversion").await else {
        return;
    };
    let dev_for_readback = dev.clone();
    let mut exec = RenderGraphExecutor::new(dev);

    // Pixel suite: black/white/primaries, intermediates, near range
    // boundaries, alpha 0/0.5/1, transparent pixels with nonzero RGB.
    let pixels: Vec<[u8; 4]> = vec![
        [0, 0, 0, 255],
        [255, 255, 255, 255],
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [1, 1, 1, 255],
        [2, 2, 2, 255],
        [127, 127, 127, 255],
        [128, 128, 128, 255],
        [253, 253, 253, 255],
        [254, 254, 254, 255],
        [64, 128, 192, 0],
        [200, 100, 50, 0],
        [64, 128, 192, 128],
        [200, 100, 50, 128],
        [10, 20, 30, 64],
    ];
    let w = pixels.len() as u32;
    let h = 1u32;

    // Case 1: straight-alpha Rgba8 input (existing byte-exact path).
    let frame = rgba8_frame(w, h, &pixels);
    let tex = Arc::new(upload_canonical_texture(&dev_for_readback, &frame, "copy_rgba8").expect("upload"));
    let mut prev = HashMap::new();
    prev.insert("src".to_string(), tex);
    let out = exec
        .render_copy("copy", &Port::new("src"), &prev)
        .expect("render_copy");
    let gpu_pixels = exec.readback_texture(&out, w, h, 0).expect("readback");
    let expected: Vec<u8> = pixels.iter().flat_map(|p| cpu_srgb_roundtrip(*p)).collect();
    let err = max_abs_diff(&gpu_pixels, &expected);
    eprintln!("[EO08_3B_PARITY] copy pass (straight Rgba8 sRGB) max abs error = {err} LSB");
    assert!(err <= 1, "copy pass deviates by {err} LSB");
    // Alpha must pass through untouched by the sRGB transfer.
    for (i, p) in pixels.iter().enumerate() {
        assert_eq!(gpu_pixels[i * 4 + 3], p[3], "alpha changed at pixel {i}");
    }

    // Case 2: canonical working (Rgba16Float linear premultiplied) input.
    let working_pixels: Vec<[f32; 4]> = pixels
        .iter()
        .map(|p| {
            let a = if p[3] == 0 { 0.0 } else { f32::from(p[3]) / 255.0 };
            let lin = |v: u8| srgb_to_linear(f32::from(v) / 255.0) * a;
            [lin(p[0]), lin(p[1]), lin(p[2]), a]
        })
        .collect();
    let working = working_frame(w, h, &working_pixels);
    let cpu_ref = canonical_to_gpu_bytes(&working).expect("cpu working -> gpu");
    let tex2 = Arc::new(upload_canonical_texture(&dev_for_readback, &working, "copy_working").expect("upload"));
    let mut prev2 = HashMap::new();
    prev2.insert("src".to_string(), tex2);
    let out2 = exec
        .render_copy("copy2", &Port::new("src"), &prev2)
        .expect("render_copy");
    let gpu_pixels2 = exec.readback_texture(&out2, w, h, 0).expect("readback");
    // CPU reference for the GPU copy of the converted bytes: sRGB roundtrip.
    let expected2: Vec<u8> = cpu_ref.chunks_exact(4).flat_map(|c| {
        cpu_srgb_roundtrip([c[0], c[1], c[2], c[3]])
    }).collect();
    let err2 = max_abs_diff(&gpu_pixels2, &expected2);
    eprintln!(
        "[EO08_3B_PARITY] copy pass (working Rgba16Float -> Rgba8 sRGB) max abs error = {err2} LSB"
    );
    assert!(err2 <= 1, "working copy pass deviates by {err2} LSB");

    // PQ/HLG-tagged frames: conversion to GPU bytes happens in canonical CPU
    // code; the GPU copy must preserve the converted bytes within 1 LSB.
    for transfer in [Transfer::Pq, Transfer::Hlg] {
        let color = ColorInfo {
            matrix: Matrix::Bt709,
            transfer,
            primaries: Primaries::Bt709,
            range: Range::Full,
        };
        let tagged = rgba8_frame_tagged(w, h, &pixels, color);
        let cpu_ref = canonical_to_gpu_bytes(&tagged).expect("cpu pq/hlg -> gpu");
        let tex3 = Arc::new(
            upload_canonical_texture(&dev_for_readback, &tagged, "copy_tagged").expect("upload"),
        );
        let mut prev3 = HashMap::new();
        prev3.insert("src".to_string(), tex3);
        let out3 = exec
            .render_copy("copy3", &Port::new("src"), &prev3)
            .expect("render_copy");
        let gpu_pixels3 = exec.readback_texture(&out3, w, h, 0).expect("readback");
        let expected3: Vec<u8> = cpu_ref
            .chunks_exact(4)
            .flat_map(|c| cpu_srgb_roundtrip([c[0], c[1], c[2], c[3]]))
            .collect();
        let err3 = max_abs_diff(&gpu_pixels3, &expected3);
        eprintln!(
            "[EO08_3B_PARITY] copy pass ({transfer:?} tagged -> sRGB) max abs error = {err3} LSB"
        );
        assert!(err3 <= 1, "{transfer:?} copy pass deviates by {err3} LSB");
    }
}

#[tokio::test]
async fn gpu_composite_alpha_parity_with_cpu_canonical_reference() {
    let Some(dev) = gpu_or_skip("gpu_composite_alpha_parity_with_cpu_canonical_reference").await
    else {
        return;
    };
    let dev_for_readback = dev.clone();
    let mut exec = RenderGraphExecutor::new(dev);

    // 8 pixels: background row and source row.
    let bg_pixels: Vec<[u8; 4]> = vec![
        [0, 0, 0, 255],
        [255, 255, 255, 255],
        [32, 64, 128, 255],
        [200, 100, 50, 255],
        [16, 32, 48, 255],
        [240, 220, 200, 255],
        [10, 20, 30, 255],
        [128, 128, 128, 255],
    ];
    let src_pixels: Vec<[u8; 4]> = vec![
        [255, 255, 255, 255],
        [0, 0, 0, 255],
        [255, 0, 0, 128],
        [0, 255, 0, 0],
        [200, 100, 50, 0],
        [255, 255, 0, 64],
        [0, 0, 255, 192],
        [64, 192, 255, 128],
    ];
    let w = bg_pixels.len() as u32;
    let h = 1u32;

    let bg_frame = rgba8_frame(w, h, &bg_pixels);
    let src_frame = rgba8_frame(w, h, &src_pixels);
    let bg_tex = Arc::new(upload_canonical_texture(&dev_for_readback, &bg_frame, "bg").expect("upload bg"));
    let src_tex = Arc::new(upload_canonical_texture(&dev_for_readback, &src_frame, "src").expect("upload src"));
    let mut prev = HashMap::new();
    prev.insert("bg".to_string(), bg_tex);
    prev.insert("src".to_string(), src_tex);

    for opacity in [1.0f64, 0.5f64] {
        let layers = vec![
            CompositeLayer {
                input: Port::new("bg"),
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                ..Default::default()
            },
            CompositeLayer {
                input: Port::new("src"),
                opacity,
                blend_mode: BlendMode::Normal,
                ..Default::default()
            },
        ];
        let out = exec
            .render_composite("comp", &layers, &prev, w, h, 0, [0.0, 0.0, 0.0, 1.0])
            .expect("render_composite");
        let gpu = exec.readback_texture(&out, w, h, 0).expect("readback");

        let mut max_err = 0u8;
        for i in 0..bg_pixels.len() {
            let expected = cpu_composite_normal(bg_pixels[i], src_pixels[i], opacity as f32);
            let actual = [
                gpu[i * 4],
                gpu[i * 4 + 1],
                gpu[i * 4 + 2],
                gpu[i * 4 + 3],
            ];
            let e = max_abs_diff(&actual, &expected);
            max_err = max_err.max(e);
            eprintln!(
                "[EO08_3B_PARITY] composite opacity={opacity} px{i} bg={:?} src={:?} gpu={:?} cpu={:?} err={e}",
                bg_pixels[i], src_pixels[i], actual, expected
            );
        }
        eprintln!(
            "[EO08_3B_PARITY] composite (straight alpha source-over, opacity {opacity}) max abs error = {max_err} LSB"
        );
        assert!(
            max_err <= 2,
            "composite opacity {opacity} deviates by {max_err} LSB from the CPU canonical reference"
        );
    }

    // Premultiplied canonical working source (alpha 0.5 red): the explicit
    // boundary converts to straight sRGB8 before upload, then composites.
    let working_src = working_frame(
        1,
        1,
        &[[0.5 * 0.5, 0.0, 0.0, 0.5]], // premultiplied linear red at alpha 0.5
    );
    let working_bytes = canonical_to_gpu_bytes(&working_src).expect("working -> gpu");
    let src2 = [working_bytes[0], working_bytes[1], working_bytes[2], working_bytes[3]];
    let bg2 = [0u8, 0, 0, 255];
    let bg2_frame = rgba8_frame(1, 1, &[bg2]);
    let bg2_tex = Arc::new(upload_canonical_texture(&dev_for_readback, &bg2_frame, "bg2").expect("upload"));
    let src2_tex = Arc::new(upload_canonical_texture(&dev_for_readback, &working_src, "src2").expect("upload"));
    let mut prev2 = HashMap::new();
    prev2.insert("bg2".to_string(), bg2_tex);
    prev2.insert("src2".to_string(), src2_tex);
    let layers2 = vec![
        CompositeLayer {
            input: Port::new("bg2"),
            ..Default::default()
        },
        CompositeLayer {
            input: Port::new("src2"),
            ..Default::default()
        },
    ];
    let out2 = exec
        .render_composite("comp2", &layers2, &prev2, 1, 1, 0, [0.0, 0.0, 0.0, 1.0])
        .expect("render_composite premultiplied");
    let gpu2 = exec.readback_texture(&out2, 1, 1, 0).expect("readback");
    let expected2 = cpu_composite_normal(bg2, src2, 1.0);
    let err2 = max_abs_diff(&gpu2, &expected2);
    eprintln!(
        "[EO08_3B_PARITY] composite (premultiplied working source) gpu={gpu2:?} cpu={expected2:?} err={err2}"
    );
    assert!(err2 <= 2, "premultiplied source composite deviates by {err2} LSB");
}

const F16_TO_SRGB8_FRAGMENT: &str = r"
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var src_texture: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;

// Explicit Rgba16Float (linear, premultiplied) -> Rgba8UnormSrgb (straight)
// bridge shader: un-premultiplies in linear light and lets the sRGB render
// target encode the output. The CPU canonical conversion is the reference.
@fragment
fn fs_f16_premul_to_srgb8(input: VertexOutput) -> @location(0) vec4<f32> {
    let p = textureSample(src_texture, src_sampler, input.uv);
    let a = clamp(p.a, 0.0, 1.0);
    var rgb = vec3<f32>(0.0, 0.0, 0.0);
    if (a > 0.0) {
        rgb = p.rgb / a;
    }
    return vec4<f32>(rgb, a);
}
";

#[tokio::test]
async fn gpu_rgba16float_bridge_parity_with_canonical_cpu_conversion() {
    let Some(dev) = gpu_or_skip("gpu_rgba16float_bridge_parity_with_canonical_cpu_conversion")
        .await
    else {
        return;
    };
    let f = dev.adapter().get_texture_format_features(wgpu::TextureFormat::Rgba16Float);
    let filterable = f.flags.contains(wgpu::TextureFormatFeatureFlags::FILTERABLE);
    let render_attachment = f.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT);
    if !(filterable && render_attachment) {
        eprintln!(
            "UNVERIFIED gpu_rgba16float_bridge_parity_with_canonical_cpu_conversion: Rgba16Float filterable={filterable} render_attachment={render_attachment}"
        );
        return;
    }

    // Working pixels: premultiplied linear values covering primaries,
    // intermediates, alpha 0/0.5/1 and transparent non-zero RGB (which
    // premultiplied working space zeroes).
    let linear_pixels: Vec<[f32; 4]> = vec![
        [0.0, 0.0, 0.0, 1.0],
        [1.0, 1.0, 1.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        [0.2158, 0.2158, 0.2158, 1.0],
        [0.5 * 0.2158, 0.5 * 0.2158, 0.5 * 0.2158, 0.5],
        [0.5, 0.25, 0.125, 0.5],
        [0.0, 0.0, 0.0, 0.0],
        [0.25, 0.5, 0.75, 1.0],
        [0.002, 0.004, 0.008, 1.0],
        [0.9, 0.1, 0.4, 0.25],
    ];
    let w = linear_pixels.len() as u32;
    let h = 1u32;
    let working = working_frame(w, h, &linear_pixels);
    let cpu_reference = working.to_rgba8_srgb_straight().expect("cpu reference");

    // 1. Byte-exact f16 storage round trip through the bridge.
    let src_tex = upload_canonical_working_texture(&dev, &working, "f16_src").expect("upload f16");
    let direct = readback_canonical(&dev, &src_tex).expect("readback f16");
    assert_eq!(direct.data, working.data, "Rgba16Float upload/readback must preserve f16 bits");
    assert_eq!(direct.descriptor.format, PixelFormat::Rgba16Float);
    assert!(direct.descriptor.is_canonical_working());

    // 2. Actual GPU conversion pass: Rgba16Float -> Rgba8UnormSrgb target.
    let target = dev.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("f16_bridge_target"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let vert = dev
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bridge_vert"),
            source: wgpu::ShaderSource::Wgsl(shaders::FULLSCREEN_QUAD_VERT.into()),
        });
    let frag = dev
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bridge_frag"),
            source: wgpu::ShaderSource::Wgsl(F16_TO_SRGB8_FRAGMENT.into()),
        });
    let layout = dev
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bridge_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
    let pipeline_layout = dev
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bridge_pipeline_layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
    let pipeline = dev
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bridge_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &vert,
                entry_point: "vs_fullscreen_quad",
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &frag,
                entry_point: "fs_f16_premul_to_srgb8",
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
    let sampler = dev.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("bridge_sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let src_view = src_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = dev.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("bridge_bind_group"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&src_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = dev
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("bridge_encoder"),
        });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("bridge_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..6, 0..1);
    }
    dev.queue.submit(Some(encoder.finish()));

    let gpu_frame = readback_canonical(&dev, &target).expect("readback target");
    assert_eq!(gpu_frame.data.len(), cpu_reference.data.len());
    let mut max_err = 0u8;
    for i in 0..linear_pixels.len() {
        let g = pixel_u8(&gpu_frame, i);
        let c = pixel_u8(&cpu_reference, i);
        let e = max_abs_diff(&g, &c);
        max_err = max_err.max(e);
        eprintln!(
            "[EO08_3B_PARITY] f16 bridge px{i} linear_premul={:?} gpu={g:?} cpu={c:?} err={e}",
            linear_pixels[i]
        );
    }
    eprintln!(
        "[EO08_3B_PARITY] Rgba16Float GPU bridge vs canonical CPU conversion max abs error = {max_err} LSB"
    );
    assert!(
        max_err <= 2,
        "Rgba16Float bridge deviates by {max_err} LSB from canonical CPU conversion"
    );
}
