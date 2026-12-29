//! EO08 — canonical frame contract.
//!
//! One explicit, validated representation for pixel data crossing subsystem
//! boundaries (decoder transport → working frame → GPU/CPU renderer → preview
//! → export encoder). Nothing in this module guesses a colour transform: every
//! conversion states its source and destination format, transfer, primaries,
//! range and alpha mode, and the conversion rule lives here, not in callers.
//!
//! # Contract summary
//!
//! - **Canonical working representation** (`WORKING`): `Rgba16Float`,
//!   **linear light**, **Rec.709 primaries** (D65), **premultiplied alpha**,
//!   **full range**, no luma/chroma matrix. `1.0` is SDR reference white for
//!   SDR transfers; HDR tone mapping into this space is EO12 and is not
//!   performed here.
//! - **Production compatibility encoding** (`to_rgba8_srgb_straight`): the
//!   representation the current GPU (`Rgba8UnormSrgb` textures) and CPU
//!   renderer actually exchange — `Rgba8`, sRGB transfer, Rec.709 primaries,
//!   **straight (non-premultiplied) alpha**, full range. It is a declared,
//!   lossy encoding of the working representation, not a second contract.
//! - Every frame carries a [`FrameDescriptor`]: dimensions, row stride, pixel
//!   format, alpha mode, [`ColorInfo`], [`HdrMetadata`], optional rational
//!   timestamp and optional frame identity.
//! - [`CanonicalFrame`] owns its tightly laid-out payload. Buffers whose length
//!   does not equal `stride * height` are rejected at construction.
//! - Ownership and lifetime: CPU payloads are owned by [`CanonicalFrame`];
//!   GPU textures are not part of this type (the renderer keeps them behind
//!   `Arc<wgpu::Texture>` plus a device generation id) and must be read back
//!   before crossing into a CPU consumer.

use serde::{Deserialize, Serialize};

use crate::source::DecodedColorMetadata;
use crate::spaces::{apply3, gamut_matrix, to_f32, Gamut};
use crate::{linear_to_srgb, to_linear, ColorInfo, HdrMetadata, Primaries, Range, Transfer};

/// Channel order of a packed 4-channel pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChannelOrder {
    Rgba,
    Bgra,
}

/// Packed pixel formats accepted at contract boundaries.
///
/// Channel order is RGB(A) unless the variant says otherwise. Integer formats
/// are unsigned normalized; float formats carry IEEE 754 values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PixelFormat {
    /// 4 × u8, R G B A.
    Rgba8,
    /// 4 × u8, B G R A.
    Bgra8,
    /// 4 × u16 little-endian, R G B A.
    Rgba16,
    /// 4 × IEEE 754 binary16 little-endian, R G B A.
    Rgba16Float,
    /// 4 × f32 little-endian, R G B A.
    Rgba32Float,
}

impl PixelFormat {
    /// The canonical working format: linear premultiplied RGBA half-float.
    pub const WORKING: PixelFormat = PixelFormat::Rgba16Float;

    pub const fn channel_order(self) -> ChannelOrder {
        match self {
            PixelFormat::Bgra8 => ChannelOrder::Bgra,
            PixelFormat::Rgba8 | PixelFormat::Rgba16 | PixelFormat::Rgba16Float | PixelFormat::Rgba32Float => {
                ChannelOrder::Rgba
            }
        }
    }

    pub const fn bytes_per_component(self) -> u32 {
        match self {
            PixelFormat::Rgba8 | PixelFormat::Bgra8 => 1,
            PixelFormat::Rgba16 | PixelFormat::Rgba16Float => 2,
            PixelFormat::Rgba32Float => 4,
        }
    }

    pub const fn bits_per_component(self) -> u32 {
        self.bytes_per_component() * 8
    }

    pub const fn bytes_per_pixel(self) -> u32 {
        self.bytes_per_component() * 4
    }

    pub const fn is_float(self) -> bool {
        matches!(self, PixelFormat::Rgba16Float | PixelFormat::Rgba32Float)
    }

    pub const fn is_integer(self) -> bool {
        !self.is_float()
    }
}

/// How the alpha channel is encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlphaMode {
    /// No alpha semantics: alpha is treated as 1.0 regardless of stored value.
    Opaque,
    /// RGB is straight (non-premultiplied) colour.
    Straight,
    /// RGB has been multiplied by alpha.
    Premultiplied,
}

/// Rational time base: one tick is `num / den` seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TimeBase {
    pub num: u32,
    pub den: u32,
}

impl TimeBase {
    pub const MILLISECONDS: TimeBase = TimeBase { num: 1, den: 1_000 };
    pub const MICROSECONDS: TimeBase = TimeBase { num: 1, den: 1_000_000 };
    pub const SECONDS: TimeBase = TimeBase { num: 1, den: 1 };

    /// Build a time base. Both terms must be non-zero.
    pub fn new(num: u32, den: u32) -> Result<Self, FrameError> {
        if num == 0 || den == 0 {
            return Err(FrameError::InvalidTimeBase { num, den });
        }
        Ok(Self { num, den })
    }

    /// Convert a tick count to milliseconds. Returns `None` if the value is
    /// not finite after conversion.
    pub fn ticks_to_ms(self, pts: i64) -> Option<f64> {
        let ms = pts as f64 * f64::from(self.num) * 1000.0 / f64::from(self.den);
        ms.is_finite().then_some(ms)
    }
}

/// Presentation timestamp in a declared time base.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FrameTimestamp {
    pub time_base: TimeBase,
    pub pts: i64,
}

impl FrameTimestamp {
    /// Timestamp in milliseconds, or `None` when the time base is invalid.
    pub fn to_ms(&self) -> Option<f64> {
        self.time_base.ticks_to_ms(self.pts)
    }
}

/// Producer-assigned frame identity. Unique within a producing stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FrameId(pub u64);

/// Why a frame descriptor or payload violates the contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    ZeroWidth,
    ZeroHeight,
    InvalidTimeBase { num: u32, den: u32 },
    SizeOverflow,
    StrideTooSmall { expected: usize, actual: usize },
    BufferSizeMismatch { expected: usize, actual: usize },
    /// `Range::Limited` is not defined for float pixel formats.
    UnsupportedRange { format: PixelFormat },
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FrameError::ZeroWidth => write!(f, "frame width is zero"),
            FrameError::ZeroHeight => write!(f, "frame height is zero"),
            FrameError::InvalidTimeBase { num, den } => {
                write!(f, "invalid time base {num}/{den}: both terms must be non-zero")
            }
            FrameError::SizeOverflow => write!(f, "frame dimensions or layout overflow"),
            FrameError::StrideTooSmall { expected, actual } => {
                write!(f, "frame stride {actual} is smaller than the row size {expected}")
            }
            FrameError::BufferSizeMismatch { expected, actual } => {
                write!(f, "frame buffer is {actual} bytes, expected {expected}")
            }
            FrameError::UnsupportedRange { format } => {
                write!(f, "limited range is not defined for float format {format:?}")
            }
        }
    }
}

impl std::error::Error for FrameError {}

/// Everything about a frame except its pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameDescriptor {
    pub width: u32,
    pub height: u32,
    /// Bytes between the start of consecutive rows. Must be at least
    /// `width * bytes_per_pixel`.
    pub stride: u32,
    pub format: PixelFormat,
    pub alpha: AlphaMode,
    /// Colour metadata of the values as stored in this frame.
    pub color: ColorInfo,
    /// HDR static metadata, preserved unchanged by every conversion.
    pub hdr: HdrMetadata,
    pub timestamp: Option<FrameTimestamp>,
    pub frame_id: Option<FrameId>,
    /// Decoded-colour record (source tags, backend conversion choices and
    /// assumptions) carried from the decoder bridge, when this frame came
    /// from a decoder. `None` for frames that never crossed that bridge
    /// (renderer output, GPU readback) — never invented. Preserved verbatim
    /// by every canonical conversion: it describes the SOURCE
    /// interpretation, while `color` describes the values as stored here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_color: Option<DecodedColorMetadata>,
}

impl FrameDescriptor {
    /// Build a descriptor for a tightly packed frame (`stride = width * bpp`).
    pub fn tight(
        width: u32,
        height: u32,
        format: PixelFormat,
        alpha: AlphaMode,
        color: ColorInfo,
    ) -> Result<Self, FrameError> {
        if width == 0 {
            return Err(FrameError::ZeroWidth);
        }
        if height == 0 {
            return Err(FrameError::ZeroHeight);
        }
        let stride = (width as usize)
            .checked_mul(format.bytes_per_pixel() as usize)
            .ok_or(FrameError::SizeOverflow)?;
        let stride = u32::try_from(stride).map_err(|_| FrameError::SizeOverflow)?;
        Ok(Self {
            width,
            height,
            stride,
            format,
            alpha,
            color,
            hdr: HdrMetadata::default(),
            timestamp: None,
            frame_id: None,
            source_color: None,
        })
    }

    /// Bytes in one logical row (excluding stride padding).
    pub fn row_bytes(&self) -> usize {
        self.width as usize * self.format.bytes_per_pixel() as usize
    }

    /// Total payload bytes required for this descriptor.
    pub fn expected_len(&self) -> Result<usize, FrameError> {
        (self.stride as usize)
            .checked_mul(self.height as usize)
            .ok_or(FrameError::SizeOverflow)
    }

    /// Check the layout invariants.
    pub fn validate(&self) -> Result<(), FrameError> {
        if self.width == 0 {
            return Err(FrameError::ZeroWidth);
        }
        if self.height == 0 {
            return Err(FrameError::ZeroHeight);
        }
        let row = (self.width as usize)
            .checked_mul(self.format.bytes_per_pixel() as usize)
            .ok_or(FrameError::SizeOverflow)?;
        if (self.stride as usize) < row {
            return Err(FrameError::StrideTooSmall {
                expected: row,
                actual: self.stride as usize,
            });
        }
        self.expected_len()?;
        Ok(())
    }

    /// True when this descriptor is the canonical working representation:
    /// linear Rec.709, full range, premultiplied RGBA16F.
    pub fn is_canonical_working(&self) -> bool {
        self.format == PixelFormat::WORKING
            && self.alpha == AlphaMode::Premultiplied
            && self.color.transfer == Transfer::Linear
            && self.color.primaries == Primaries::Bt709
            && self.color.range == Range::Full
    }

    /// True when this descriptor is the renderer compatibility encoding:
    /// sRGB-encoded full-range straight-alpha RGBA8 in Rec.709 primaries.
    pub fn is_renderer_rgba8(&self) -> bool {
        self.format == PixelFormat::Rgba8
            && self.alpha == AlphaMode::Straight
            && self.color.transfer == Transfer::Srgb
            && self.color.primaries == Primaries::Bt709
            && self.color.range == Range::Full
    }
}

/// A validated frame: descriptor plus owned, tightly laid-out pixel payload.
#[derive(Clone, Debug, PartialEq)]
pub struct CanonicalFrame {
    pub descriptor: FrameDescriptor,
    pub data: Vec<u8>,
}

// Cache the exact binary16 result of the existing opaque 8-bit transform.
// Separate tables retain the transfer function's original rounding behavior.
fn opaque_half_table(transfer: Transfer) -> &'static [i32; 256] {
    use std::sync::OnceLock;
    static SRGB: OnceLock<[i32; 256]> = OnceLock::new();
    static BT709: OnceLock<[i32; 256]> = OnceLock::new();
    let table = match transfer {
        Transfer::Srgb => &SRGB,
        Transfer::Bt709 => &BT709,
        _ => unreachable!("opaque table requires sRGB or BT.709"),
    };
    table.get_or_init(|| {
        std::array::from_fn(|i| {
            let linear = crate::to_linear(i as f32 / 255.0, transfer);
            i32::from(f32_to_f16(finite_half(linear * 1.0)))
        })
    })
}

fn opaque_pixels_to_half(
    src: &[u8],
    dst: &mut [std::mem::MaybeUninit<u8>],
    table: &[i32; 256],
    bgra: bool,
) {
    assert_eq!(src.len() % 4, 0);
    assert_eq!(dst.len(), src.len() / 4 * 8);
    #[cfg(target_arch = "x86_64")]
    let processed = if std::is_x86_feature_detected!("avx2") {
        // The caller provides exactly four input and eight output bytes per
        // pixel. The SIMD routine processes only complete groups of eight.
        unsafe { opaque_pixels_to_half_avx2(src, dst, table, bgra) }
    } else { 0 };
    #[cfg(not(target_arch = "x86_64"))]
    let processed = 0;
    opaque_pixels_to_half_scalar(&src[processed * 4..], &mut dst[processed * 8..], table, bgra);
}

fn opaque_pixels_to_half_scalar(
    src: &[u8], dst: &mut [std::mem::MaybeUninit<u8>], table: &[i32; 256], bgra: bool,
) {
    let (r, b) = if bgra { (2, 0) } else { (0, 2) };
    for (px, out) in src.chunks_exact(4).zip(dst.chunks_exact_mut(8))
    {
        let red = (table[px[r] as usize] as u16).to_le_bytes();
        let green = (table[px[1] as usize] as u16).to_le_bytes();
        let blue = (table[px[b] as usize] as u16).to_le_bytes();
        for (dst, value) in out.iter_mut().zip([red[0], red[1], green[0], green[1], blue[0], blue[1], 0, 0x3c]) {
            dst.write(value);
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn opaque_pixels_to_half_avx2(
    src: &[u8], dst: &mut [std::mem::MaybeUninit<u8>], table: &[i32; 256], bgra: bool,
) -> usize {
    use std::arch::x86_64::*;
    let blocks = (src.len() / 32).min(dst.len() / 64);
    let mask = _mm256_set1_epi32(255);
    let alpha = _mm256_set1_epi32(0x3c00_0000);
    for i in 0..blocks {
        // Unaligned loads/stores stay inside the complete slices above.
        let pixels = _mm256_loadu_si256(src.as_ptr().add(i * 32).cast());
        let low = _mm256_and_si256(pixels, mask);
        let green = _mm256_and_si256(_mm256_srli_epi32::<8>(pixels), mask);
        let high = _mm256_and_si256(_mm256_srli_epi32::<16>(pixels), mask);
        let (red, blue) = if bgra { (high, low) } else { (low, high) };
        // Every gather index is masked to 0..=255.
        let r = _mm256_i32gather_epi32::<4>(table.as_ptr(), red);
        let g = _mm256_i32gather_epi32::<4>(table.as_ptr(), green);
        let b = _mm256_i32gather_epi32::<4>(table.as_ptr(), blue);
        let rg = _mm256_or_si256(r, _mm256_slli_epi32::<16>(g));
        let ba = _mm256_or_si256(b, alpha);
        let lo = _mm256_unpacklo_epi32(rg, ba);
        let hi = _mm256_unpackhi_epi32(rg, ba);
        let first = _mm256_permute2x128_si256::<0x20>(lo, hi);
        let second = _mm256_permute2x128_si256::<0x31>(lo, hi);
        _mm256_storeu_si256(dst.as_mut_ptr().add(i * 64).cast(), first);
        _mm256_storeu_si256(dst.as_mut_ptr().add(i * 64 + 32).cast(), second);
    }
    blocks * 8
}

impl CanonicalFrame {
    /// Validate `descriptor` and `data` against each other and take ownership.
    pub fn new(descriptor: FrameDescriptor, data: Vec<u8>) -> Result<Self, FrameError> {
        descriptor.validate()?;
        let expected = descriptor.expected_len()?;
        if data.len() != expected {
            return Err(FrameError::BufferSizeMismatch {
                expected,
                actual: data.len(),
            });
        }
        Ok(Self { descriptor, data })
    }

    pub fn width(&self) -> u32 {
        self.descriptor.width
    }

    pub fn height(&self) -> u32 {
        self.descriptor.height
    }

    pub fn format(&self) -> PixelFormat {
        self.descriptor.format
    }

    /// The logical row `y` (excluding stride padding), or `None` when out of
    /// bounds.
    pub fn row(&self, y: usize) -> Option<&[u8]> {
        if y >= self.descriptor.height as usize {
            return None;
        }
        let start = y.checked_mul(self.descriptor.stride as usize)?;
        let end = start.checked_add(self.descriptor.row_bytes())?;
        self.data.get(start..end)
    }

    /// Convert this frame to the canonical working representation:
    /// `Rgba16Float`, linear light, Rec.709 primaries, premultiplied alpha,
    /// full range. HDR metadata, timestamp, frame identity and the decoded
    /// source-colour record are preserved.
    ///
    /// A frame already in the canonical working representation is copied
    /// unchanged.
    pub fn to_working(&self) -> Result<CanonicalFrame, FrameError> {
        let mut out_descriptor = FrameDescriptor::tight(
            self.descriptor.width,
            self.descriptor.height,
            PixelFormat::WORKING,
            AlphaMode::Premultiplied,
            ColorInfo::LINEAR_REC709_FULL,
        )?;
        out_descriptor.hdr = self.descriptor.hdr;
        out_descriptor.timestamp = self.descriptor.timestamp;
        out_descriptor.frame_id = self.descriptor.frame_id;
        out_descriptor.source_color = self.descriptor.source_color.clone();

        if self.descriptor.is_canonical_working() {
            return CanonicalFrame::new(out_descriptor, self.data.clone());
        }

        // Validate the source layout before reading pixels.
        self.descriptor.validate()?;
        let src_gamut = Gamut::from_primaries(self.descriptor.color.primaries);
        let dst_gamut = Gamut::from_primaries(Primaries::Bt709);
        let gamut = if self.descriptor.color.primaries == Primaries::Bt709 {
            None
        } else {
            Some(to_f32(&gamut_matrix(src_gamut, dst_gamut)))
        };

        // Bit-exact fast path for the overwhelmingly common decoder frame:
        // tight 8-bit, full range, Rec.709 primaries (no gamut matrix),
        // sRGB/BT.709 transfer, straight or opaque alpha. The generic loop
        // below evaluates `powf` three times per pixel; here the identical
        // `srgb_to_linear(byte/255)` values come from a 256-entry table
        // computed with the same function, so output bytes are unchanged —
        // only the redundant transcendentals are gone. Every descriptor
        // outside this class keeps the generic semantics exactly.
        if gamut.is_none()
            && matches!(self.descriptor.format, PixelFormat::Rgba8 | PixelFormat::Bgra8)
            && self.descriptor.color.range == Range::Full
            && matches!(self.descriptor.color.transfer, Transfer::Srgb | Transfer::Bt709)
            && matches!(self.descriptor.alpha, AlphaMode::Straight | AlphaMode::Opaque)
            && self.descriptor.stride as usize == self.descriptor.width as usize * 4
        {
            if self.descriptor.alpha == AlphaMode::Opaque {
                let table = opaque_half_table(self.descriptor.color.transfer);
                let bgra = self.descriptor.format == PixelFormat::Bgra8;
                let pixels = self.descriptor.width as usize * self.descriptor.height as usize;
                let out_len = pixels * 8;
                let mut out = Vec::<u8>::with_capacity(out_len);
                let src = &self.data[..pixels * 4];
                opaque_pixels_to_half(src, &mut out.spare_capacity_mut()[..out_len], table, bgra);
                // SAFETY: the converter writes every byte, including the scalar
                // tail, before returning. No initialized elements are exposed early.
                unsafe { out.set_len(out_len); }
                return CanonicalFrame::new(out_descriptor, out);
            }
            {
                let mut lin = [0.0f32; 256];
                let mut alp = [0.0f32; 256];
                for (i, (l, a)) in lin.iter_mut().zip(alp.iter_mut()).enumerate() {
                    let v = i as f32 / 255.0;
                    *l = crate::to_linear(v, self.descriptor.color.transfer);
                    *a = v;
                }
                let straight = self.descriptor.alpha == AlphaMode::Straight;
                let bgra = self.descriptor.format == PixelFormat::Bgra8;
                let pixels = self.descriptor.width as usize * self.descriptor.height as usize;
                let mut out = vec![0u8; pixels * 8];
                let src = &self.data[..pixels * 4];
                for (px, opx) in src.chunks_exact(4).zip(out.chunks_exact_mut(8)) {
                    let (r, g, b, a) = if bgra {
                        (px[2], px[1], px[0], px[3])
                    } else {
                        (px[0], px[1], px[2], px[3])
                    };
                    let av = if straight { alp[a as usize] } else { 1.0 };
                    let vals = [
                        lin[r as usize] * av,
                        lin[g as usize] * av,
                        lin[b as usize] * av,
                        av,
                    ];
                    for (i, v) in vals.iter().enumerate() {
                        opx[i * 2..i * 2 + 2]
                            .copy_from_slice(&f32_to_f16(finite_half(*v)).to_le_bytes());
                    }
                }
                return CanonicalFrame::new(out_descriptor, out);
            }
        }

        // Same bit-exact LUT treatment for Rgba16 (the 10-bit FFV1 overlay
        // path, limited range in practice): tables computed with the same
        // norm + transfer functions the generic loop calls per pixel.
        if gamut.is_none()
            && self.descriptor.format == PixelFormat::Rgba16
            && matches!(self.descriptor.color.range, Range::Full | Range::Limited)
            && matches!(self.descriptor.color.transfer, Transfer::Srgb | Transfer::Bt709)
            && matches!(self.descriptor.alpha, AlphaMode::Straight | AlphaMode::Opaque)
            && self.descriptor.stride as usize == self.descriptor.width as usize * 8
        {
            let limited = self.descriptor.color.range == Range::Limited;
            let mut lin = vec![0.0f32; 65536];
            let mut alp = vec![0.0f32; 65536];
            for i in 0..65536 {
                let v = i as f32 / 65535.0;
                alp[i] = v;
                lin[i] = if limited {
                    // Generic limited norm for 16-bit: scale = 1<<(16-8) = 256.
                    let norm = (i as f32 - 16.0 * 256.0) / (219.0 * 256.0);
                    crate::to_linear(norm, self.descriptor.color.transfer)
                } else {
                    crate::to_linear(v, self.descriptor.color.transfer)
                };
            }
            let straight = self.descriptor.alpha == AlphaMode::Straight;
            let pixels = self.descriptor.width as usize * self.descriptor.height as usize;
            let mut out = vec![0u8; pixels * 8];
            let src = &self.data[..pixels * 8];
            for (px, opx) in src.chunks_exact(8).zip(out.chunks_exact_mut(8)) {
                let rd = u16::from_le_bytes([px[0], px[1]]) as usize;
                let gd = u16::from_le_bytes([px[2], px[3]]) as usize;
                let bd = u16::from_le_bytes([px[4], px[5]]) as usize;
                let ad = u16::from_le_bytes([px[6], px[7]]) as usize;
                let av = if straight { alp[ad] } else { 1.0 };
                let vals = [lin[rd] * av, lin[gd] * av, lin[bd] * av, av];
                for (i, v) in vals.iter().enumerate() {
                    opx[i * 2..i * 2 + 2]
                        .copy_from_slice(&f32_to_f16(finite_half(*v)).to_le_bytes());
                }
            }
            return CanonicalFrame::new(out_descriptor, out);
        }

        let pixels = self.descriptor.width as usize * self.descriptor.height as usize;
        let mut out = Vec::with_capacity(pixels * 8);
        for y in 0..self.descriptor.height as usize {
            let row_start = y * self.descriptor.stride as usize;
            for x in 0..self.descriptor.width as usize {
                let encoded = read_encoded_pixel(&self.data, row_start, x, &self.descriptor)?;
                let a = if self.descriptor.alpha == AlphaMode::Opaque {
                    1.0
                } else {
                    encoded[3]
                };
                // Premultiplied integer/encoded input must be un-premultiplied
                // before the non-linear transfer decode, otherwise the decode
                // is applied to an already-scaled signal.
                let (r, g, b) = if self.descriptor.alpha == AlphaMode::Premultiplied {
                    if a > 0.0 {
                        (encoded[0] / a, encoded[1] / a, encoded[2] / a)
                    } else {
                        (0.0, 0.0, 0.0)
                    }
                } else {
                    (encoded[0], encoded[1], encoded[2])
                };

                let mut rgb = [
                    to_linear(r, self.descriptor.color.transfer),
                    to_linear(g, self.descriptor.color.transfer),
                    to_linear(b, self.descriptor.color.transfer),
                ];
                if let Some(m) = &gamut {
                    rgb = apply3(m, rgb);
                }
                let a_lin = if self.descriptor.alpha == AlphaMode::Opaque {
                    1.0
                } else {
                    a.clamp(0.0, 1.0)
                };
                // Canonical working frames are premultiplied in linear light.
                let out_rgb = [
                    finite_half(rgb[0] * a_lin),
                    finite_half(rgb[1] * a_lin),
                    finite_half(rgb[2] * a_lin),
                ];
                let out_a = finite_half(a_lin);
                push_half(&mut out, out_rgb[0]);
                push_half(&mut out, out_rgb[1]);
                push_half(&mut out, out_rgb[2]);
                push_half(&mut out, out_a);
            }
        }

        CanonicalFrame::new(out_descriptor, out)
    }

    /// Convert this frame to the renderer/encoder compatibility encoding:
    /// `Rgba8`, sRGB transfer, Rec.709 primaries, **straight** alpha, full
    /// range. HDR metadata, timestamp, frame identity and the decoded
    /// source-colour record are preserved.
    ///
    /// A frame already in this encoding (for example a `RenderedFrame`) is
    /// copied byte-for-byte, so the existing renderer/export path stays
    /// bit-identical.
    pub fn to_rgba8_srgb_straight(&self) -> Result<CanonicalFrame, FrameError> {
        let mut out_descriptor = FrameDescriptor::tight(
            self.descriptor.width,
            self.descriptor.height,
            PixelFormat::Rgba8,
            AlphaMode::Straight,
            ColorInfo::SRGB_FULL,
        )?;
        out_descriptor.hdr = self.descriptor.hdr;
        out_descriptor.timestamp = self.descriptor.timestamp;
        out_descriptor.frame_id = self.descriptor.frame_id;
        out_descriptor.source_color = self.descriptor.source_color.clone();

        if self.descriptor.is_renderer_rgba8() {
            return CanonicalFrame::new(out_descriptor, self.data.clone());
        }

        let working = self.to_working()?;
        let pixels = working.descriptor.width as usize * working.descriptor.height as usize;
        let mut out = Vec::with_capacity(pixels * 4);
        for y in 0..working.descriptor.height as usize {
            let row_start = y * working.descriptor.stride as usize;
            for x in 0..working.descriptor.width as usize {
                let p = read_half_pixel(&working.data, row_start, x);
                let a = p[3].clamp(0.0, 1.0);
                let (r, g, b) = if a > 0.0 {
                    (p[0] / a, p[1] / a, p[2] / a)
                } else {
                    (0.0, 0.0, 0.0)
                };
                out.push(quantize8(linear_to_srgb(r.clamp(0.0, 1.0))));
                out.push(quantize8(linear_to_srgb(g.clamp(0.0, 1.0))));
                out.push(quantize8(linear_to_srgb(b.clamp(0.0, 1.0))));
                out.push(quantize8(a));
            }
        }
        CanonicalFrame::new(out_descriptor, out)
    }
}

// ─── Pixel codecs ────────────────────────────────────────────────────────────

fn quantize8(v: f32) -> u8 {
    (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

fn finite_half(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-65504.0, 65504.0)
    } else {
        0.0
    }
}

fn push_half(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&f32_to_f16(v).to_le_bytes());
}

/// Read one pixel as encoded, normalised values in R,G,B,A order.
fn read_encoded_pixel(
    data: &[u8],
    row_start: usize,
    x: usize,
    d: &FrameDescriptor,
) -> Result<[f32; 4], FrameError> {
    let bpp = d.format.bytes_per_pixel() as usize;
    let i = row_start + x * bpp;
    let raw: [f32; 4] = match d.format {
        PixelFormat::Rgba8 | PixelFormat::Bgra8 => {
            let bytes = data
                .get(i..i + 4)
                .ok_or(FrameError::SizeOverflow)?;
            let order = d.format.channel_order();
            let ch = match order {
                ChannelOrder::Rgba => [bytes[0], bytes[1], bytes[2], bytes[3]],
                ChannelOrder::Bgra => [bytes[2], bytes[1], bytes[0], bytes[3]],
            };
            if d.color.range == Range::Limited {
                let scale = 1u32 << (d.format.bits_per_component() - 8);
                let norm = |v: u8| {
                    (v as f32 - 16.0 * scale as f32) / (219.0 * scale as f32)
                };
                [
                    norm(ch[0]),
                    norm(ch[1]),
                    norm(ch[2]),
                    f32::from(ch[3]) / 255.0,
                ]
            } else {
                [
                    f32::from(ch[0]) / 255.0,
                    f32::from(ch[1]) / 255.0,
                    f32::from(ch[2]) / 255.0,
                    f32::from(ch[3]) / 255.0,
                ]
            }
        }
        PixelFormat::Rgba16 => {
            let bytes = data
                .get(i..i + 8)
                .ok_or(FrameError::SizeOverflow)?;
            let read = |k: usize| u16::from_le_bytes([bytes[k * 2], bytes[k * 2 + 1]]);
            let ch = [read(0), read(1), read(2), read(3)];
            if d.color.range == Range::Limited {
                let scale = 1u32 << (d.format.bits_per_component() - 8);
                let norm = |v: u16| {
                    (f32::from(v) - 16.0 * scale as f32) / (219.0 * scale as f32)
                };
                [
                    norm(ch[0]),
                    norm(ch[1]),
                    norm(ch[2]),
                    f32::from(ch[3]) / 65535.0,
                ]
            } else {
                [
                    f32::from(ch[0]) / 65535.0,
                    f32::from(ch[1]) / 65535.0,
                    f32::from(ch[2]) / 65535.0,
                    f32::from(ch[3]) / 65535.0,
                ]
            }
        }
        PixelFormat::Rgba16Float => {
            if d.color.range == Range::Limited {
                return Err(FrameError::UnsupportedRange { format: d.format });
            }
            let bytes = data
                .get(i..i + 8)
                .ok_or(FrameError::SizeOverflow)?;
            let read = |k: usize| f16_to_f32(u16::from_le_bytes([bytes[k * 2], bytes[k * 2 + 1]]));
            [read(0), read(1), read(2), read(3)]
        }
        PixelFormat::Rgba32Float => {
            if d.color.range == Range::Limited {
                return Err(FrameError::UnsupportedRange { format: d.format });
            }
            let bytes = data
                .get(i..i + 16)
                .ok_or(FrameError::SizeOverflow)?;
            let read = |k: usize| {
                f32::from_le_bytes([
                    bytes[k * 4],
                    bytes[k * 4 + 1],
                    bytes[k * 4 + 2],
                    bytes[k * 4 + 3],
                ])
            };
            [read(0), read(1), read(2), read(3)]
        }
    };
    Ok(raw)
}

fn read_half_pixel(data: &[u8], row_start: usize, x: usize) -> [f32; 4] {
    let i = row_start + x * 8;
    let read = |k: usize| {
        data.get(i + k * 2..i + k * 2 + 2)
            .map(|b| f16_to_f32(u16::from_le_bytes([b[0], b[1]])))
            .unwrap_or(0.0)
    };
    [read(0), read(1), read(2), read(3)]
}

/// Convert an `f32` to IEEE 754 binary16 (round to nearest even), clamped to
/// the finite half range; non-finite inputs become signed infinity or NaN.
pub fn f32_to_f16(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let mut exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;

    if exp == 0xff {
        if mant != 0 {
            // NaN: keep a quiet payload.
            return sign | 0x7e00 | ((mant >> 13) as u16 & 0x01ff);
        }
        return sign | 0x7c00;
    }

    exp -= 127 - 15;
    if exp >= 31 {
        return sign | 0x7c00;
    }
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        // Subnormal: restore the implicit bit and shift right.
        let m = mant | 0x0080_0000;
        let shift = (14 - exp) as u32;
        let mut m = m >> shift;
        let round = 1u32 << (shift - 1);
        let rem = (mant | 0x0080_0000) & ((1u32 << shift) - 1);
        if rem > round || (rem == round && (m & 1) != 0) {
            m += 1;
        }
        return sign | (m as u16);
    }

    let mut m = mant >> 13;
    let rem = mant & 0x1fff;
    let round = 0x1000u32;
    if rem > round || (rem == round && (m & 1) != 0) {
        m += 1;
        if m == 0x400 {
            m = 0;
            exp += 1;
            if exp >= 31 {
                return sign | 0x7c00;
            }
        }
    }
    sign | ((exp as u16) << 10) | (m as u16)
}

/// Convert an IEEE 754 binary16 bit pattern to `f32`.
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = u32::from((h >> 15) & 1) << 31;
    let exp = u32::from((h >> 10) & 0x1f);
    let mant = u32::from(h & 0x03ff);
    let bits = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            let mut e = -14i32;
            let mut m = mant;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03ff;
            sign | (((e + 127) as u32) << 23) | (m << 13)
        }
    } else if exp == 31 {
        sign | 0x7f80_0000 | (mant << 13)
    } else {
        sign | ((exp + 127 - 15) << 23) | (mant << 13)
    };
    f32::from_bits(bits)
}

#[cfg(test)]
mod opaque_conversion_tests {
    use super::*;
    use std::mem::MaybeUninit;

    #[test]
    fn dispatched_opaque_conversion_matches_scalar_for_all_tails() {
        for transfer in [Transfer::Srgb, Transfer::Bt709] {
            let table = opaque_half_table(transfer);
            for bgra in [false, true] {
                for pixels in 0..=35 {
                    let src: Vec<u8> = (0..pixels * 4).map(|i| (i * 73 + 19) as u8).collect();
                    let mut scalar = vec![MaybeUninit::new(0xa5); pixels * 8];
                    let mut dispatched = scalar.clone();
                    opaque_pixels_to_half_scalar(&src, &mut scalar, table, bgra);
                    opaque_pixels_to_half(&src, &mut dispatched, table, bgra);
                    // Both arrays were initialized with a sentinel before conversion.
                    let bytes = |v: &[MaybeUninit<u8>]| v.iter().map(|b| unsafe { b.assume_init() }).collect::<Vec<_>>();
                    assert_eq!(bytes(&dispatched), bytes(&scalar), "{transfer:?} bgra={bgra} pixels={pixels}");
                }
            }
        }
    }
}
