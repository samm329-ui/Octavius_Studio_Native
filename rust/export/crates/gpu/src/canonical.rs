//! EO08 Increment 3b — explicit canonical CPU frame ↔ GPU rendering
//! representation boundary.
//!
//! # Verified production GPU representation (EO08 3b inspection)
//!
//! The production renderer (`ner-renderer::RenderPipeline` →
//! `RenderGraphExecutor`) uses one GPU texture format for every render target,
//! media upload, composite accumulator and output texture:
//!
//! * **Format:** `wgpu::TextureFormat::Rgba8UnormSrgb`
//!   (`executor::passes::create_render_target`; pipeline colour targets in
//!   `executor::passes::build_fullscreen_pipeline`).
//! * **Usage:** `TEXTURE_BINDING | RENDER_ATTACHMENT | COPY_SRC | COPY_DST`.
//! * **Stored bytes:** sRGB-encoded (Rec.709 primaries), full range,
//!   **straight (non-premultiplied) alpha** — the same encoding as the
//!   canonical renderer/encoder compatibility frame
//!   (`ColorInfo::SRGB_FULL`, `AlphaMode::Straight`, `Rgba8`).
//! * **Sampling:** wgpu auto-decodes sRGB→linear on `textureSample`, so
//!   `fs_composite` / `fs_dissolve` / `fs_copy` / `fs_transform` compute in
//!   linear light. Effect, transition and grading shaders explicitly undo that
//!   decode (`lin_to_srgb`) to run their legacy byte-space math and re-apply
//!   `srgb_to_lin` before storing, so the sRGB target reproduces raw bytes.
//! * **Write:** the fragment shader writes linear values and wgpu auto-encodes
//!   linear→sRGB into the `Rgba8UnormSrgb` attachment. All fullscreen pipelines
//!   use a replace blend (`One`/`Zero`), never hardware source-over.
//! * **Upload:** `queue.write_texture` writes bytes **raw** — no transfer
//!   conversion. Uploaded bytes must therefore already be sRGB-encoded
//!   straight-alpha RGBA8 (what the decoder emits).
//! * **Readback:** `copy_texture_to_buffer` copies stored bytes **raw** — no
//!   transfer conversion. Readback bytes are sRGB-encoded straight-alpha RGBA8
//!   (what `RenderedFrame.rgba` and the encoder consume).
//! * **Alpha:** straight everywhere in the GPU pipeline. `fs_composite` divides
//!   the blended RGB by `out_a`; the one premultiplied intermediate is the
//!   masked-effect output (`MASK_FRAGMENT` `premultiply = 1.0`), consumed by a
//!   hardware `One`/`OneMinusSrcAlpha` blend and never read back as a frame.
//! * **Colour primaries / gamut:** Rec.709 throughout; no gamut conversion or
//!   tone mapping happens on the GPU path.
//!
//! This module states that contract in code and provides the **authoritative
//! conversion boundary** between a [`CanonicalFrame`] and a GPU texture:
//!
//! * [`canonical_to_gpu_bytes`] — canonical frame → bytes for the production
//!   `Rgba8UnormSrgb` representation. A frame already in the renderer
//!   compatibility encoding is returned **byte-for-byte unchanged**; a
//!   canonical working frame (`Rgba16Float` linear premultiplied) is
//!   un-premultiplied in linear light, sRGB-encoded and quantized to 8 bits
//!   (lossy: see `canonical_tests` for measured error).
//! * [`gpu_readback_to_canonical`] — raw readback bytes → canonical frame in
//!   the renderer compatibility encoding, with no reinterpretation.
//! * [`upload_canonical_texture`] / [`readback_canonical`] — the same boundary
//!   against a live `GpuDevice`/texture, including 256-byte row alignment.
//!
//! The alternative `Rgba16Float` linear-light representation evaluated in
//! EO08 3b is exposed explicitly through
//! [`upload_canonical_working_texture`] / [`readback_canonical`] so it can be
//! measured on real hardware without wiring it into the production renderer.

use anyhow::{bail, Context, Result};
use ner_color::frame::{AlphaMode, CanonicalFrame, FrameDescriptor, FrameError, FrameId, FrameTimestamp, PixelFormat, TimeBase};
use ner_color::ColorInfo;

use crate::device::GpuDevice;
use std::sync::Arc;

/// A GPU-resident frame carrying the same descriptor as a CPU canonical frame.
/// The Arc keeps the texture alive through presentation; queued GPU work and
/// device ownership remain with the renderer's shared `GpuDevice`.
#[derive(Clone, Debug)]
pub struct GpuCanonicalFrame {
    pub descriptor: FrameDescriptor,
    pub texture: Arc<wgpu::Texture>,
    pub device_generation: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum GpuFrameError {
    #[error("invalid frame descriptor: {0}")]
    Descriptor(#[from] FrameError),
    #[error("GPU frame has no device generation")]
    MissingGeneration,
    #[error("GPU frame representation does not match its texture")]
    RepresentationMismatch,
    #[error("GPU frame texture cannot be sampled")]
    NotSampleable,
    #[error("preview frame timestamp is invalid")]
    InvalidTimestamp,
    #[error("GPU frame device generation {frame} differs from consumer {consumer}")]
    DeviceMismatch { frame: u64, consumer: u64 },
}

impl GpuCanonicalFrame {
    pub fn validate_consumer_generation(&self, consumer: u64) -> Result<(), GpuFrameError> {
        if self.device_generation == consumer {
            Ok(())
        } else {
            Err(GpuFrameError::DeviceMismatch { frame: self.device_generation, consumer })
        }
    }
    /// Describe a rendered preview texture at the transport boundary.
    pub fn for_preview(
        texture: Arc<wgpu::Texture>,
        device_generation: Option<u64>,
        time_ms: f64,
        frame_index: u64,
    ) -> Result<Self, GpuFrameError> {
        // The current presenter is qualified for RGBA8 sRGB frames only.
        // A working FP16 texture must be explicitly converted before it is
        // labelled as a preview frame.
        if texture.format() != GPU_WORKING_FORMAT {
            return Err(GpuFrameError::RepresentationMismatch);
        }
        let micros = (time_ms * 1000.0).round();
        if !micros.is_finite() || micros < i64::MIN as f64 || micros > i64::MAX as f64 {
            return Err(GpuFrameError::InvalidTimestamp);
        }
        let size = texture.size();
        let mut descriptor = FrameDescriptor::tight(
            size.width,
            size.height,
            PixelFormat::Rgba8,
            GPU_WORKING_ALPHA,
            GPU_WORKING_COLOR,
        )?;
        descriptor.timestamp = Some(FrameTimestamp {
            time_base: TimeBase::MICROSECONDS,
            pts: micros as i64,
        });
        descriptor.frame_id = Some(FrameId(frame_index));
        Self::new(descriptor, texture, device_generation)
    }

    /// Describe an FP16 working texture at the native presentation boundary.
    ///
    /// Unlike [`Self::for_preview`], this does not convert the texture: it
    /// labels the `Rgba16Float` linear-premultiplied working frame honestly so
    /// the presenter can apply the explicit working→display conversion in its
    /// blit shader. No RGBA8 artifact is manufactured here.
    pub fn for_working(
        texture: Arc<wgpu::Texture>,
        device_generation: Option<u64>,
        time_ms: f64,
        frame_index: u64,
    ) -> Result<Self, GpuFrameError> {
        let representation = GpuRepresentation::Rgba16FloatLinearPremultiplied;
        if texture.format() != representation.texture_format() {
            return Err(GpuFrameError::RepresentationMismatch);
        }
        let micros = (time_ms * 1000.0).round();
        if !micros.is_finite() || micros < i64::MIN as f64 || micros > i64::MAX as f64 {
            return Err(GpuFrameError::InvalidTimestamp);
        }
        let size = texture.size();
        let mut descriptor = FrameDescriptor::tight(
            size.width,
            size.height,
            PixelFormat::Rgba16Float,
            representation.alpha(),
            representation.color(),
        )?;
        descriptor.timestamp = Some(FrameTimestamp {
            time_base: TimeBase::MICROSECONDS,
            pts: micros as i64,
        });
        descriptor.frame_id = Some(FrameId(frame_index));
        Self::new(descriptor, texture, device_generation)
    }

    /// Attach metadata to an existing texture. Does not upload or read pixels.
    pub fn new(
        descriptor: FrameDescriptor,
        texture: Arc<wgpu::Texture>,
        device_generation: Option<u64>,
    ) -> Result<Self, GpuFrameError> {
        descriptor.validate()?;
        let generation = device_generation.ok_or(GpuFrameError::MissingGeneration)?;
        let size = texture.size();
        let representation = match descriptor.format {
            PixelFormat::Rgba8 => GpuRepresentation::Rgba8UnormSrgbStraight,
            PixelFormat::Rgba16Float => GpuRepresentation::Rgba16FloatLinearPremultiplied,
            _ => return Err(GpuFrameError::RepresentationMismatch),
        };
        if descriptor.width != size.width
            || descriptor.height != size.height
            || size.depth_or_array_layers != 1
            || texture.dimension() != wgpu::TextureDimension::D2
            || texture.format() != representation.texture_format()
            || descriptor.alpha != representation.alpha()
            || descriptor.color != representation.color()
            || descriptor.stride as usize != descriptor.row_bytes()
            || texture.sample_count() != 1
        {
            return Err(GpuFrameError::RepresentationMismatch);
        }
        if !texture.usage().contains(wgpu::TextureUsages::TEXTURE_BINDING) {
            return Err(GpuFrameError::NotSampleable);
        }
        Ok(Self { descriptor, texture, device_generation: generation })
    }
}

/// Texture format of the production GPU working representation.
pub const GPU_WORKING_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Bytes per pixel of the production GPU representation.
pub const GPU_WORKING_BYTES_PER_PIXEL: u32 = 4;

/// Alpha semantics stored in production GPU textures (straight).
pub const GPU_WORKING_ALPHA: AlphaMode = AlphaMode::Straight;

/// Colour metadata of the bytes stored in production GPU textures: sRGB
/// transfer, Rec.709 primaries, full range. Note this describes the *stored*
/// bytes; sampling through the `Rgba8UnormSrgb` view yields linear light.
pub const GPU_WORKING_COLOR: ColorInfo = ColorInfo::SRGB_FULL;

/// Row pitch alignment required by WebGPU buffer↔texture copies.
pub const GPU_COPY_ROW_ALIGNMENT: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;

/// Texture format of the higher-precision linear-light representation.
pub const GPU_F16_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Bytes per pixel of the `Rgba16Float` representation.
pub const GPU_F16_BYTES_PER_PIXEL: u32 = 8;

/// A GPU working representation a canonical frame can be converted to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuRepresentation {
    /// Production: `Rgba8UnormSrgb` texture, straight alpha, sRGB-encoded
    /// stored bytes, full range, Rec.709 primaries. Linear-light sampling and
    /// blending is performed by the texture format's automatic sRGB decode /
    /// encode, not by the shaders.
    Rgba8UnormSrgbStraight,
    /// Higher-precision path: `Rgba16Float` texture, linear light, premultiplied
    /// alpha (canonical working values uploaded directly), full range,
    /// Rec.709 primaries. No automatic transfer conversion exists for this
    /// format; a shader must handle transfer encoding explicitly.
    Rgba16FloatLinearPremultiplied,
}

impl GpuRepresentation {
    /// The wgpu texture format of this representation.
    pub const fn texture_format(self) -> wgpu::TextureFormat {
        match self {
            GpuRepresentation::Rgba8UnormSrgbStraight => GPU_WORKING_FORMAT,
            GpuRepresentation::Rgba16FloatLinearPremultiplied => GPU_F16_FORMAT,
        }
    }

    /// Bytes per pixel stored in GPU memory for this representation.
    pub const fn bytes_per_pixel(self) -> u32 {
        match self {
            GpuRepresentation::Rgba8UnormSrgbStraight => GPU_WORKING_BYTES_PER_PIXEL,
            GpuRepresentation::Rgba16FloatLinearPremultiplied => GPU_F16_BYTES_PER_PIXEL,
        }
    }

    /// Alpha semantics of the stored values.
    pub const fn alpha(self) -> AlphaMode {
        match self {
            GpuRepresentation::Rgba8UnormSrgbStraight => AlphaMode::Straight,
            GpuRepresentation::Rgba16FloatLinearPremultiplied => AlphaMode::Premultiplied,
        }
    }

    /// Colour metadata of the stored values.
    pub const fn color(self) -> ColorInfo {
        match self {
            GpuRepresentation::Rgba8UnormSrgbStraight => GPU_WORKING_COLOR,
            GpuRepresentation::Rgba16FloatLinearPremultiplied => ColorInfo::LINEAR_REC709_FULL,
        }
    }

    /// True for the representation the production renderer actually uses.
    pub const fn is_production(self) -> bool {
        matches!(self, GpuRepresentation::Rgba8UnormSrgbStraight)
    }
}

/// Convert a canonical frame into the bytes uploaded to a production
/// `Rgba8UnormSrgb` texture.
///
/// * A frame already in the renderer compatibility encoding (`Rgba8`, sRGB,
///   straight alpha, full range, Rec.709) is returned **byte-for-byte
///   unchanged** — the existing decoder→GPU path is preserved exactly.
/// * A canonical working frame (`Rgba16Float`, linear light, premultiplied) is
///   un-premultiplied in linear light (alpha 0 → RGB 0), sRGB-encoded and
///   quantized to 8 bits with round-to-nearest. Transparent pixels with
///   non-zero straight RGB are therefore not representable in the canonical
///   working form; this is an explicit, documented loss.
/// * Primaries other than Rec.709 are converted to Rec.709 by the canonical
///   contract before encoding; values outside [0, 1] clip at the 8-bit sRGB
///   compatibility boundary (no tone mapping).
pub fn canonical_to_gpu_bytes(frame: &CanonicalFrame) -> Result<Vec<u8>, FrameError> {
    Ok(frame.to_rgba8_srgb_straight()?.data)
}

/// Convert a canonical frame into the bytes of a `Rgba16Float` linear-light
/// premultiplied texture (the evaluated alternative representation).
///
/// A frame already in the canonical working representation is copied
/// unchanged; other inputs are converted by [`CanonicalFrame::to_working`].
pub fn canonical_working_f16_bytes(frame: &CanonicalFrame) -> Result<Vec<u8>, FrameError> {
    Ok(frame.to_working()?.data)
}

/// Wrap raw readback bytes from a production `Rgba8UnormSrgb` texture as a
/// canonical frame.
///
/// The GPU copy preserves stored bytes exactly, so no conversion is performed:
/// the result is the renderer compatibility encoding (`Rgba8`, sRGB, straight
/// alpha, full range, Rec.709). Call [`CanonicalFrame::to_working`] to enter
/// the canonical linear working space.
pub fn gpu_readback_to_canonical(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<CanonicalFrame, FrameError> {
    let descriptor = FrameDescriptor::tight(
        width,
        height,
        PixelFormat::Rgba8,
        GPU_WORKING_ALPHA,
        GPU_WORKING_COLOR,
    )?;
    CanonicalFrame::new(descriptor, bytes.to_vec())
}

fn create_texture(
    device: &GpuDevice,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::Texture {
    device.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        // Same usage set as the production executor's render targets so a
        // bridged texture can be sampled, rendered to, copied out and written.
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn align_up(value: u32, align: u32) -> u32 {
    ((value + align - 1) / align) * align
}

/// Upload tightly packed rows. Queue::write_texture performs its own staging;
/// the 256-byte buffer-copy row alignment does not apply to queue writes.
fn write_texture_rows(
    device: &GpuDevice,
    texture: &wgpu::Texture,
    data: &[u8],
    width: u32,
    height: u32,
    bytes_per_pixel: u32,
    label: &str,
) -> Result<()> {
    let row_bytes = width
        .checked_mul(bytes_per_pixel)
        .context("row byte size overflow")?;
    let expected = (row_bytes as usize)
        .checked_mul(height as usize)
        .context("upload buffer size overflow")?;
    if data.len() < expected {
        bail!(
            "upload '{label}': buffer is {} bytes, expected at least {expected} for {width}x{height} at {bytes_per_pixel} bytes/pixel",
            data.len()
        );
    }
    let extent = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    device.queue.write_texture(
        wgpu::ImageCopyTexture {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &data[..expected],
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(row_bytes),
            rows_per_image: Some(height),
        },
        extent,
    );
    Ok(())
}

/// Create a production-format (`Rgba8UnormSrgb`) texture and upload a canonical
/// frame into it through the explicit canonical→GPU conversion.
///
/// The texture is written with raw bytes (no GPU-side conversion), so the
/// payload is the sRGB-encoded straight-alpha output of
/// [`canonical_to_gpu_bytes`]. Returns the texture; the caller owns it.
pub fn upload_canonical_texture(
    device: &GpuDevice,
    frame: &CanonicalFrame,
    label: &str,
) -> Result<wgpu::Texture> {
    let bytes = canonical_to_gpu_bytes(frame)?;
    let width = frame.width();
    let height = frame.height();
    let texture = create_texture(device, width, height, GPU_WORKING_FORMAT, label);
    write_texture_rows(
        device,
        &texture,
        &bytes,
        width,
        height,
        GPU_WORKING_BYTES_PER_PIXEL,
        label,
    )?;
    Ok(texture)
}

/// Create a `Rgba16Float` texture and upload the canonical working
/// (linear-light, premultiplied) values of `frame`.
///
/// The FP16 graph path uses this upload boundary for qualified media providers.
pub fn upload_canonical_working_texture(
    device: &GpuDevice,
    frame: &CanonicalFrame,
    label: &str,
) -> Result<wgpu::Texture> {
    upload_canonical_working_texture_timed(device, frame, label).map(|(texture, _)| texture)
}

/// CPU-observed spans. Upload measures queue writes, not GPU completion.
#[derive(Clone, Copy, Default)]
pub(crate) struct CanonicalUploadTimings {
    pub convert_us: u64,
    pub alloc_us: u64,
    pub upload_us: u64,
}

pub(crate) fn upload_canonical_working_texture_timed(
    device: &GpuDevice,
    frame: &CanonicalFrame,
    label: &str,
) -> Result<(wgpu::Texture, CanonicalUploadTimings)> {
    // Sample only when explicitly enabled for render-path attribution.
    static UPLOAD_SAMPLES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sampled = tracing::enabled!(target: "octavius_render_perf", tracing::Level::INFO)
        && UPLOAD_SAMPLES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 15 == 0;
    let started = std::time::Instant::now();
    let bytes = canonical_working_f16_bytes(frame)?;
    let converted = std::time::Instant::now();
    let width = frame.width();
    let height = frame.height();
    let texture = create_texture(device, width, height, GPU_F16_FORMAT, label);
    let allocated = std::time::Instant::now();
    write_texture_rows(
        device,
        &texture,
        &bytes,
        width,
        height,
        GPU_F16_BYTES_PER_PIXEL,
        label,
    )?;
    let timings = CanonicalUploadTimings {
        convert_us: converted.duration_since(started).as_micros() as u64,
        alloc_us: allocated.duration_since(converted).as_micros() as u64,
        upload_us: allocated.elapsed().as_micros() as u64,
    };
    if sampled {
        tracing::info!(
            target: "octavius_render_perf",
            width,
            height,
            input_format = ?frame.descriptor.format,
            input_alpha = ?frame.descriptor.alpha,
            input_transfer = ?frame.descriptor.color.transfer,
            input_range = ?frame.descriptor.color.range,
            input_primaries = ?frame.descriptor.color.primaries,
            input_stride = frame.descriptor.stride,
            convert_us = timings.convert_us,
            allocate_us = timings.alloc_us,
            upload_us = timings.upload_us,
            "canonical-working-upload"
        );
    }
    Ok((texture, timings))
}

/// Read back a GPU texture into a canonical frame.
///
/// * `Rgba8UnormSrgb` → renderer compatibility encoding (`Rgba8`, sRGB,
///   straight alpha, full range, Rec.709), bytes preserved exactly.
/// * `Rgba16Float` → canonical working encoding (`Rgba16Float`, linear,
///   premultiplied alpha, full range, Rec.709), half-float bits preserved
///   exactly.
///
/// Any other texture format is rejected: the boundary never silently
/// reinterprets a texture.
pub fn readback_canonical(
    device: &GpuDevice,
    texture: &wgpu::Texture,
) -> Result<CanonicalFrame> {
    let size = texture.size();
    let (width, height) = (size.width, size.height);
    let format = texture.format();
    let bytes_per_pixel: u32 = match format {
        wgpu::TextureFormat::Rgba8UnormSrgb => GPU_WORKING_BYTES_PER_PIXEL,
        wgpu::TextureFormat::Rgba16Float => GPU_F16_BYTES_PER_PIXEL,
        other => bail!(
            "readback_canonical: unsupported texture format {other:?}; refusing to reinterpret bytes"
        ),
    };

    let row_bytes = width
        .checked_mul(bytes_per_pixel)
        .context("readback row size overflow")?;
    let padded_row_pitch = align_up(row_bytes, GPU_COPY_ROW_ALIGNMENT);
    let buffer_size = (padded_row_pitch as u64)
        .checked_mul(height as u64)
        .context("readback buffer size overflow")?;

    let buffer = device.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("canonical_readback"),
        size: buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("canonical_readback_encoder"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &buffer,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded_row_pitch),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    device.queue.submit(Some(encoder.finish()));

    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        tx.send(result).ok();
    });

    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
    let deadline = std::time::Instant::now() + TIMEOUT;
    let map_result = loop {
        device.device.poll(wgpu::Maintain::Poll);
        match rx.try_recv() {
            Ok(result) => break result,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                bail!("readback_canonical: map callback channel closed before completion")
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                if std::time::Instant::now() >= deadline {
                    bail!("readback_canonical: timed out after {TIMEOUT:?} waiting for the GPU copy");
                }
                std::thread::sleep(std::time::Duration::from_micros(100));
            }
        }
    };
    map_result.context("readback_canonical: failed to map the readback buffer")?;

    let data = slice.get_mapped_range();
    let row_bytes = row_bytes as usize;
    let mut packed = Vec::with_capacity(row_bytes * height as usize);
    for row in 0..height as usize {
        let offset = row * padded_row_pitch as usize;
        packed.extend_from_slice(&data[offset..offset + row_bytes]);
    }
    drop(data);
    buffer.unmap();

    match format {
        wgpu::TextureFormat::Rgba8UnormSrgb => Ok(gpu_readback_to_canonical(&packed, width, height)?),
        wgpu::TextureFormat::Rgba16Float => {
            let descriptor = FrameDescriptor::tight(
                width,
                height,
                PixelFormat::Rgba16Float,
                AlphaMode::Premultiplied,
                ColorInfo::LINEAR_REC709_FULL,
            )?;
            Ok(CanonicalFrame::new(descriptor, packed)?)
        }
        other => bail!("readback_canonical: unsupported texture format {other:?}"),
    }
}
