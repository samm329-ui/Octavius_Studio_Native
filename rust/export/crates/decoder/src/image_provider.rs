use super::*;
use anyhow::{Context, Result};
use ner_color::source::DecodedColorMetadata;
use std::path::Path;
use std::process::Command as StdCommand;
use std::process::Stdio;
use tracing::debug;

// ─── ImageProvider ───────────────────────────────────────────────────────────
pub struct ImageProvider {
    frame: VideoFrame,
    /// Original high-depth samples, retained independently of the SDR view.
    canonical: Option<ner_color::frame::CanonicalFrame>,
    /// The in-process image decoder produced straight alpha in the RGBA8 view.
    straight_alpha: bool,
    /// Bit depth of the decoded source when the in-process decoder was used:
    /// 8, 16 or 32 for in-process images, or 0 for an unqualified FFmpeg fallback.
    source_bit_depth: u8,
}

impl ImageProvider {
    pub fn open(path: &Path) -> Result<Self> {
        debug!("Decoding image: {}", path.display());
        // Two decoders, in order of cost:
        //
        // 1. The `image` crate, which is in-process and fast, and covers the
        //    common stills (PNG, JPEG, WebP, GIF, BMP, TIFF, TGA, ICO, PNM...).
        // 2. ffmpeg, which covers the rest of the registry — AVIF, HEIC/HEIF,
        //    JPEG XL, PSD/PSB, EXR, Radiance HDR, DDS, QOI, PCX, SVG raster,
        //    TGA variants — and anything a future build adds to the `image`
        //    crate without a code change here.
        //
        // The second decoder is the reason every image format in
        // `formats::IMAGE_EXTENSIONS` is editable rather than "recognised but
        // dead". An unrecognised extension never fails the open outright: it
        // goes to ffmpeg, which probes the content itself.
        let (img, source_bit_depth) = match load_with_image_crate(path) {
            Ok(img) => {
                let depth = match &img {
                    image::DynamicImage::ImageLuma8(_)
                    | image::DynamicImage::ImageLumaA8(_)
                    | image::DynamicImage::ImageRgb8(_)
                    | image::DynamicImage::ImageRgba8(_) => 8u8,
                    image::DynamicImage::ImageLuma16(_)
                    | image::DynamicImage::ImageLumaA16(_)
                    | image::DynamicImage::ImageRgb16(_)
                    | image::DynamicImage::ImageRgba16(_) => 16,
                    image::DynamicImage::ImageRgb32F(_)
                    | image::DynamicImage::ImageRgba32F(_) => 32,
                    _ => 0,
                };
                (img, depth)
            }
            Err(native_err) => {
                debug!(
                    "image crate could not decode {} ({native_err:#}); retrying via ffmpeg",
                    path.display()
                );
                let img = load_with_ffmpeg(path).with_context(|| {
                    format!(
                        "Failed to open image: {} (in-process decoder: {native_err:#})",
                        path.display()
                    )
                })?;
                // The ffmpeg fallback transports raw RGBA8 only; its source
                // precision is not qualified for the precision-aware path.
                (img, 0)
            }
        };
        let straight_alpha = source_bit_depth == 8 && img.color().has_alpha();
        let canonical = canonical_image_samples(&img, source_bit_depth)?;
        let rgba = match &canonical {
            Some(frame) => frame.to_rgba8_srgb_straight()?.data,
            None => img.to_rgba8().into_raw(),
        };
        let (w, h) = (img.width(), img.height());
        Ok(Self {
            frame: VideoFrame {
                width: w,
                height: h,
                data: rgba,
                pts_ms: 0.0,
                synthetic: false,
            },
            canonical,
            straight_alpha,
            source_bit_depth,
        })
    }
}

/// Preserve decoded integer and floating-point samples for precision-aware
/// consumers. Untagged integer stills assume sRGB. Floating-point images
/// assume linear Rec.709 until source chromaticities can be read explicitly.
fn canonical_image_samples(
    image: &image::DynamicImage,
    depth: u8,
) -> Result<Option<ner_color::frame::CanonicalFrame>> {
    use ner_color::frame::{AlphaMode, CanonicalFrame, FrameDescriptor, PixelFormat};
    use ner_color::ColorInfo;
    let (format, color, data) = match depth {
        16 => (PixelFormat::Rgba16, ColorInfo::SRGB_FULL,
            image.to_rgba16().into_raw().into_iter().flat_map(u16::to_le_bytes).collect()),
        32 => (PixelFormat::Rgba32Float, ColorInfo::LINEAR_REC709_FULL,
            image.to_rgba32f().into_raw().into_iter().flat_map(f32::to_le_bytes).collect()),
        _ => return Ok(None),
    };
    let descriptor = FrameDescriptor::tight(image.width(), image.height(), format, AlphaMode::Straight, color)?;
    Ok(Some(CanonicalFrame::new(descriptor, data)?))
}

/// First decoder: the in-process `image` crate, by extension when there is one
/// and by sniffed header when there is not.
fn load_with_image_crate(path: &Path) -> Result<image::DynamicImage> {
    if path.extension().is_some() {
        return image::open(path).map_err(anyhow::Error::from);
    }
    let format = detect_image_format(path)
        .ok_or_else(|| anyhow::anyhow!("cannot detect image format from file header"))?;
    let bytes = std::fs::read(path).map_err(anyhow::Error::from)?;
    image::load_from_memory_with_format(&bytes, format).map_err(anyhow::Error::from)
}

/// Second decoder: ask ffmpeg for one raw RGBA frame on stdout.
///
/// Raw RGBA carries no header of its own, so the geometry comes from a
/// separate ffprobe call first. Reading raw RGBA rather than transcoding to a
/// temp file keeps this single-shot, allocation-light, and free of temp-path and
/// cleanup concerns on every platform. `-f rawvideo -pix_fmt rgba` is exactly
/// what the video path already uses, so the behaviour is proven on the
/// frames-per-second path.
fn load_with_ffmpeg(path: &Path) -> Result<image::DynamicImage> {
    let ffmpeg = find_ffmpeg()?;
    let (width, height) = probe_image_dimensions(path)?;

    let expected = width as usize * height as usize * 4;
    // A still decoded at full resolution is the only thing this path produces, so
    // a wildly larger answer means ffmpeg ignored `-frames:v 1`; the cap keeps
    // that from exhausting memory.
    let hard_cap = expected.saturating_mul(4).max(1 << 20);
    let expect_bytes = expected.min(hard_cap);

    // Allocate BEFORE spawning: an allocation failure after spawn used
    // to return with the child still running (Child drop does not kill
    // on Windows), orphaning the decode.
    let buf: Vec<u8> = ner_protocol::resource_pressure::try_bytes_with_capacity(
        "decoder_image_probe",
        expect_bytes.min(64 * 1024 * 1024),
    )
    .map_err(|e| anyhow::anyhow!("image decode allocation failed: {e}"))?;

    let mut img_cmd = StdCommand::new(&ffmpeg);
    crate::ffmpeg::no_window::no_window(&mut img_cmd);
    let mut child = img_cmd
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-frames:v")
        .arg("1")
        .arg("-f")
        .arg("rawvideo")
        .arg("-pix_fmt")
        .arg("rgba")
        .arg("pipe:1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("failed to spawn ffmpeg for image decode: {e}"))?;

    // Concurrent stderr drain + bounded stdout with the standard
    // per-frame decode deadline (see collect_piped_child_output): the
    // previous sequential drain deadlocked on a chatty child and
    // could orphan it (above). No cancel token exists at this sync
    // layer, so the timeout is the operative bound.
    let (mut buf, status, stderr_text) = crate::ffmpeg::collect_piped_child_output(
        &mut child,
        buf,
        hard_cap as u64,
        crate::ffmpeg::FFMPEG_DECODE_TIMEOUT,
        &|| false,
        "image-decode",
        path,
    )
    .context("failed to collect ffmpeg image decode output")?;

    if buf.len() < expected {
        let detail = if stderr_text.trim().is_empty() {
            format!(
                "ffmpeg returned {} of {expected} expected bytes for {width}x{height} (status {status})",
                buf.len()
            )
        } else {
            format!(
                "ffmpeg returned {} of {expected} expected bytes: {}",
                buf.len(),
                stderr_text.trim()
            )
        };
        return Err(anyhow::anyhow!(detail));
    }
    buf.truncate(expected);

    let buffer = image::RgbaImage::from_raw(width, height, buf)
        .ok_or_else(|| anyhow::anyhow!("ffmpeg returned a malformed {width}x{height} frame"))?;
    Ok(image::DynamicImage::ImageRgba8(buffer))
}

/// Read the pixel geometry of a still image with ffprobe.
///
/// Covers everything ffmpeg's image decoders accept, which is strictly more
/// than the in-process `image` crate, and it reads the container's own header
/// rather than trusting the file name — so a `.png` that is really an AVIF
/// still resolves.
fn probe_image_dimensions(path: &Path) -> Result<(u32, u32)> {
    let ffprobe = find_ffprobe()?;
    let mut cmd = StdCommand::new(&ffprobe);
    crate::ffmpeg::no_window::no_window(&mut cmd);
    let output = cmd
        .arg("-v")
        .arg("error")
        .arg("-print_format")
        .arg("json")
        .arg("-show_streams")
        .arg("-select_streams")
        .arg("v:0")
        .arg(path)
        .output()
        .map_err(|e| anyhow::anyhow!("failed to run ffprobe on {}: {e}", path.display()))?;

    if !output.status.success() {
        return Err(anyhow::anyhow!(
            "ffprobe could not read {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|e| {
        anyhow::anyhow!(
            "ffprobe returned malformed JSON for {}: {e}",
            path.display()
        )
    })?;

    let stream = parsed
        .get("streams")
        .and_then(|s| s.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow::anyhow!("{} has no video/image stream", path.display()))?;

    let width = stream
        .get("width")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| anyhow::anyhow!("{} reported no width", path.display()))?
        as u32;
    let height = stream
        .get("height")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| anyhow::anyhow!("{} reported no height", path.display()))?
        as u32;

    if width == 0 || height == 0 {
        return Err(anyhow::anyhow!(
            "{} reported a {width}x{height} frame",
            path.display()
        ));
    }
    Ok((width, height))
}

fn detect_image_format(path: &Path) -> Option<image::ImageFormat> {
    let mut file = std::fs::File::open(path).ok()?;
    use std::io::Read;
    let mut header = [0u8; 16];
    file.read_exact(&mut header).ok()?;

    if header.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return Some(image::ImageFormat::Png);
    }
    if header.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(image::ImageFormat::Jpeg);
    }
    if header.starts_with(b"GIF8") {
        return Some(image::ImageFormat::Gif);
    }
    if header.starts_with(b"BM") {
        return Some(image::ImageFormat::Bmp);
    }
    if &header[0..4] == b"RIFF" && &header[8..12] == b"WEBP" {
        return Some(image::ImageFormat::WebP);
    }
    None
}

impl FrameProvider for ImageProvider {
    fn dimensions(&self) -> (u32, u32) {
        (self.frame.width, self.frame.height)
    }
    fn get_frame(&self, _time_ms: f64) -> Result<VideoFrame> {
        Ok(self.frame.clone())
    }
    fn canonical_source_bits(&self) -> Option<u8> {
        (self.source_bit_depth == 8 || self.canonical.is_some()).then_some(self.source_bit_depth)
    }
    fn get_canonical_frame(&self, _time_ms: f64) -> Result<ner_color::frame::CanonicalFrame> {
        if let Some(frame) = &self.canonical { return Ok(frame.clone()); }
        let mut frame = crate::frame::video_frame_to_canonical_with_color(&self.frame, &self.decoded_color())?;
        if self.straight_alpha {
            frame.descriptor.alpha = ner_color::frame::AlphaMode::Straight;
        }
        Ok(frame)
    }
    fn try_get_canonical_frame_for(&self, _consumer: &str, time_ms: f64) -> Result<CanonicalFetch> {
        if self.canonical_source_bits().is_none() {
            return Ok(CanonicalFetch::UnsupportedPrecision);
        }
        self.get_canonical_frame(time_ms).map(CanonicalFetch::Frame)
    }
    /// Still images are decoded straight to RGBA8 without probed source
    /// colour tags: sRGB full range is assumed and flagged explicitly.
    fn decoded_color(&self) -> DecodedColorMetadata {
        DecodedColorMetadata::still_image()
    }
    /// Live playback must never hold on a still image: the pixels are fully
    /// decoded at open, so the peek is a memory clone, not a decode. Without
    /// this override the default `None` would make every live image clip an
    /// eternal underrun (frozen picture) even though the frame is free.
    fn try_get_frame(&self, _time_ms: f64) -> Option<VideoFrame> {
        Some(self.frame.clone())
    }
    /// Nothing to prime: the frame is already in memory. The default (a
    /// blocking fetch) would be harmless but pointless work per warm tick.
    fn prime_for(&self, _time_ms: f64) {}
}

#[cfg(test)]
mod precision_tests {
    use super::*;

    #[test]
    fn png8_preserves_straight_alpha_in_working_frame() {
        let directory = std::env::temp_dir().join(format!("octavius-png-alpha-{}-{}",
            std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("sample.png");
        let pixels = vec![255u8, 0, 0, 0, 255, 0, 0, 128, 255, 0, 0, 255];
        let image = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(3, 1, pixels.clone()).unwrap();
        image.save(&path).unwrap();
        let provider = ImageProvider::open(&path).unwrap();
        let frame = provider.get_canonical_frame(0.0).unwrap();
        assert_eq!(frame.descriptor.alpha, ner_color::frame::AlphaMode::Straight);
        assert_eq!(frame.data, pixels);
        let working = frame.to_working().unwrap();
        let alpha = |offset: usize| u16::from_le_bytes([working.data[offset], working.data[offset + 1]]);
        assert_eq!(alpha(6), 0);
        assert!((0x3800..0x3900).contains(&alpha(14)));
        assert_eq!(alpha(22), 0x3c00);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn png16_preserves_integer_samples_and_alpha() {
        let directory = std::env::temp_dir().join(format!("octavius-png16-{}-{}",
            std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("sample.png");
        let samples = vec![1u16, 12345, 65534, 32768];
        let image = image::ImageBuffer::<image::Rgba<u16>, _>::from_raw(1, 1, samples.clone()).unwrap();
        image.save(&path).unwrap();
        let provider = ImageProvider::open(&path).unwrap();
        assert_eq!(provider.canonical_source_bits(), Some(16));
        let frame = provider.get_canonical_frame(0.0).unwrap();
        assert_eq!(frame.descriptor.format, ner_color::frame::PixelFormat::Rgba16);
        assert_eq!(frame.data, samples.into_iter().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn float_samples_retain_extended_values() {
        let samples = vec![-0.25f32, 0.5, 2.0, 0.25];
        let image = image::ImageBuffer::<image::Rgba<f32>, _>::from_raw(1, 1, samples.clone()).unwrap();
        let frame = canonical_image_samples(&image::DynamicImage::ImageRgba32F(image), 32).unwrap().unwrap();
        assert_eq!(frame.descriptor.format, ner_color::frame::PixelFormat::Rgba32Float);
        assert_eq!(frame.data, samples.into_iter().flat_map(f32::to_le_bytes).collect::<Vec<_>>());
    }
}
