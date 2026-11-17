use super::*;
use anyhow::{Context, Result};
use std::path::Path;
use std::process::Command as StdCommand;
use std::process::Stdio;
use tracing::debug;

// ─── ImageProvider ───────────────────────────────────────────────────────────
pub struct ImageProvider {
    frame: VideoFrame,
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
        let img = match load_with_image_crate(path) {
            Ok(img) => img,
            Err(native_err) => {
                debug!(
                    "image crate could not decode {} ({native_err:#}); retrying via ffmpeg",
                    path.display()
                );
                load_with_ffmpeg(path).with_context(|| {
                    format!(
                        "Failed to open image: {} (in-process decoder: {native_err:#})",
                        path.display()
                    )
                })?
            }
        };
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        Ok(Self {
            frame: VideoFrame {
                width: w,
                height: h,
                data: rgba.into_raw(),
                pts_ms: 0.0,
                synthetic: false,
            },
        })
    }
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

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("ffmpeg produced no stdout"))?;
    let stderr = child.stderr.take();

    let mut buf: Vec<u8> = Vec::with_capacity(expect_bytes.min(64 * 1024 * 1024));
    {
        use std::io::Read;
        let _ = (&mut stdout).take(hard_cap as u64).read_to_end(&mut buf);
    }

    let status = child
        .wait()
        .map_err(|e| anyhow::anyhow!("failed to wait for ffmpeg image decode: {e}"))?;

    let mut stderr_text = String::new();
    if let Some(mut e) = stderr {
        use std::io::Read as _;
        let _ = e.read_to_string(&mut stderr_text);
    }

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
