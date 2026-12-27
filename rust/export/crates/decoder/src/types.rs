use anyhow::Result;
use ner_color::source::{DecodedColorMetadata, SourceColorMetadata};
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

// ─── Frame data types ────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub pts_ms: f64,
    /// True when this frame is a synthetic placeholder rather than decoded
    /// pixels.
    ///
    /// This is an EXPLICIT producer-set flag, never inferred from pixel
    /// content. The previous contract sniffed the RGBA bytes for a uniform
    /// `16` sentinel, which mistook a genuinely flat frame for a decoder
    /// failure and could not distinguish "not ready" from "corrupt". A
    /// producer that has no pixels to give says so here.
    pub synthetic: bool,
}

/// Why a frame's pixel payload cannot be used as an image.
///
/// This is a METADATA contract: the transport tells us the frame's shape and
/// the byte count it promised. A visual pixel pattern is never part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePayloadProblem {
    /// The frame claims a zero width.
    ZeroWidth,
    /// The frame claims a zero height.
    ZeroHeight,
    /// The frame carries no bytes at all.
    Empty,
    /// The byte count does not match `width * height * 4`.
    LengthMismatch { expected: usize, actual: usize },
}

impl std::fmt::Display for FramePayloadProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ZeroWidth => write!(f, "frame width is zero"),
            Self::ZeroHeight => write!(f, "frame height is zero"),
            Self::Empty => write!(f, "frame carries no pixel data"),
            Self::LengthMismatch { expected, actual } => {
                write!(f, "frame carries {actual} bytes, expected {expected}")
            }
        }
    }
}

/// Bytes an RGBA8 frame of this shape must carry.
#[inline]
pub fn expected_rgba_bytes(width: u32, height: u32) -> usize {
    width as usize * height as usize * 4
}

/// Validate a frame's transport metadata. `None` means the frame is usable.
///
/// The three checks are: a positive width, a positive height, and exactly
/// `width * height * 4` bytes of RGBA8 data.
pub fn frame_payload_problem(frame: &VideoFrame) -> Option<FramePayloadProblem> {
    if frame.width == 0 {
        return Some(FramePayloadProblem::ZeroWidth);
    }
    if frame.height == 0 {
        return Some(FramePayloadProblem::ZeroHeight);
    }
    let expected = expected_rgba_bytes(frame.width, frame.height);
    if frame.data.len() != expected {
        return Some(FramePayloadProblem::LengthMismatch {
            expected,
            actual: frame.data.len(),
        });
    }
    None
}

/// True when the frame's payload is a well-formed RGBA8 image.
#[inline]
pub fn is_valid_frame(frame: &VideoFrame) -> bool {
    frame_payload_problem(frame).is_none()
}

/// Immutable, typed decode configuration for one decoder/stream.
///
/// The environment is read ONCE at process start as an application-level
/// override; after that the value is an immutable struct carried by each
/// provider. No rendering path mutates process-global state to change decode
/// resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewDecodeConfig {
    pub max_edge: u32,
    /// The requested preview OUTPUT box, when the caller knows both axes.
    ///
    /// This is a BOUNDING BOX, not a target to stretch into: callers that
    /// supply it still get aspect-preserving fitted frames. `None` keeps the
    /// historical longest-edge behaviour for callers that only know one
    /// number. See [`preview_stream_dimensions_with`] for the exact contract.
    pub output_box: Option<(u32, u32)>,
}

impl Default for PreviewDecodeConfig {
    fn default() -> Self {
        Self {
            max_edge: 1920,
            output_box: None,
        }
    }
}

impl PreviewDecodeConfig {
    pub fn from_env() -> Self {
        let max_edge = std::env::var("OCTAVIUS_PREVIEW_MAX_EDGE")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1920);
        Self {
            max_edge,
            output_box: None,
        }
    }

    pub fn with_edge(max_edge: u32) -> Self {
        Self {
            max_edge,
            output_box: None,
        }
    }

    /// Request an explicit preview output box.
    ///
    /// The box is fitted, never stretched: a source whose aspect differs from
    /// the box is scaled by `min(box_w/src_w, box_h/src_h)`, so the result lies
    /// INSIDE the box with the source proportions intact. Compositing into the
    /// transport canvas (letterbox/pillarbox) is the renderer's job.
    pub fn with_output_box(width: u32, height: u32) -> Self {
        Self {
            max_edge: width.max(height),
            output_box: Some((width, height)),
        }
    }

    /// Explicit output box scaled down to a capability edge, preserving aspect.
    ///
    /// This keeps an existing, measured capability ceiling in force while
    /// still carrying both axes. It must NOT be read as permission to raise the
    /// ceiling: callers pass their current cap until a larger target has been
    /// qualified by measurement.
    pub fn with_output_box_limited(width: u32, height: u32, max_edge: u32) -> Self {
        let long = width.max(height).max(1);
        if long <= max_edge {
            return Self::with_output_box(width, height);
        }
        let k = f64::from(max_edge) / f64::from(long);
        let w = ((f64::from(width) * k).round() as u32).max(2);
        let h = ((f64::from(height) * k).round() as u32).max(2);
        Self::with_output_box(w & !1, h & !1)
    }
}

static PREVIEW_DECODE_CONFIG: OnceLock<PreviewDecodeConfig> = OnceLock::new();

/// The process-wide default, read once. Decoders snapshot it at construction.
pub fn preview_decode_config() -> PreviewDecodeConfig {
    *PREVIEW_DECODE_CONFIG.get_or_init(PreviewDecodeConfig::from_env)
}

/// Target preview OUTPUT dimensions under an explicit typed configuration.
///
/// Contract, in priority order:
///
/// 1. A source smaller than the requested box in BOTH axes is returned
///    untouched. Upscaling a small source would spend memory bandwidth to
///    invent pixels the compositor has to scale down again.
/// 2. Otherwise, when an exact output box was supplied, the source is fitted
///    INTO that box with `min(box_w/src_w, box_h/src_h)`. Aspect is preserved
///    by construction — this function never stretches or crops. The renderer
///    owns letterboxing when the fitted frame is smaller than the box.
/// 3. When only a longest edge was supplied, the historical edge-limited fit
///    is used.
///
/// Dimensions are rounded to even numbers because chroma subsampling and the
/// D3D11 convert path both expect them.
pub fn preview_stream_dimensions_with(
    orig_w: u32,
    orig_h: u32,
    config: PreviewDecodeConfig,
) -> (u32, u32) {
    if orig_w == 0 || orig_h == 0 {
        return (orig_w, orig_h);
    }

    let (limit_w, limit_h) = match config.output_box {
        Some((bw, bh)) if bw > 0 && bh > 0 => (bw, bh),
        _ => (config.max_edge, config.max_edge),
    };

    if orig_w <= limit_w && orig_h <= limit_h {
        return (orig_w, orig_h);
    }
    let scale = ((limit_w as f64) / f64::from(orig_w))
        .min((limit_h as f64) / f64::from(orig_h));
    let w = ((orig_w as f64 * scale).round() as u32).max(2);
    let h = ((orig_h as f64 * scale).round() as u32).max(2);
    (w & !1, h & !1)
}

/// Compatibility wrapper for callers that have no explicit config yet.
pub fn preview_stream_dimensions(orig_w: u32, orig_h: u32) -> (u32, u32) {
    preview_stream_dimensions_with(orig_w, orig_h, preview_decode_config())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Explicit preview output geometry: the box is fitted, never stretched.
    #[test]
    fn an_exact_box_preserves_source_aspect_instead_of_stretching() {
        // 16:9 source into a 16:9 box: exact fit.
        assert_eq!(
            preview_stream_dimensions_with(3840, 2160, PreviewDecodeConfig::with_output_box(1920, 1080)),
            (1920, 1080)
        );
        // 4:3 source LARGER than the box: fit by height => 1440x1080, NOT
        // 1920x1080. This is the "no silent stretch" guarantee.
        assert_eq!(
            preview_stream_dimensions_with(3840, 2880, PreviewDecodeConfig::with_output_box(1920, 1080)),
            (1440, 1080)
        );
        // The measured 486x272 box is not 16:9: fitting gives ~1920x1074,
        // never a stretched 1920x1080.
        let (w, h) = preview_stream_dimensions_with(
            3840, 2160, PreviewDecodeConfig::with_output_box(486, 272)
        );
        assert!(w <= 486 && h <= 272, "must fit inside the box: {w}x{h}");
        assert!(
            (w as f64 / h as f64 - 16.0 / 9.0).abs() < 0.02,
            "source aspect must survive: {w}x{h}"
        );
    }

    #[test]
    fn a_smaller_source_is_not_upscaled_into_the_box() {
        // A source already inside the box in both axes is returned untouched.
        assert_eq!(
            preview_stream_dimensions_with(640, 360, PreviewDecodeConfig::with_output_box(1920, 1080)),
            (640, 360)
        );
    }

    #[test]
    fn edge_only_configuration_keeps_the_historical_contract() {
        let cfg = PreviewDecodeConfig::with_edge(1920);
        assert_eq!(cfg.output_box, None);
        assert_eq!(preview_stream_dimensions_with(3840, 2160, cfg), (1920, 1080));
    }

    #[test]
    fn typed_decode_config_is_immutable_and_scoped() {
        let full = PreviewDecodeConfig::with_edge(1920);
        let live = PreviewDecodeConfig::with_edge(640);
        assert_eq!(preview_stream_dimensions_with(3840, 2160, full).0, 1920);
        assert_eq!(preview_stream_dimensions_with(3840, 2160, live).0, 640);
        // The two configs are independent values; opening one cannot mutate
        // the other, and the process default is unchanged.
        assert_eq!(full.max_edge, 1920);
        assert_eq!(live.max_edge, 640);
        // Two independently constructed configs survive concurrent-looking
        // dimension queries without converging on one global value.
        assert_eq!(preview_stream_dimensions_with(3840, 2160, full).0, 1920);
        assert_eq!(preview_stream_dimensions_with(3840, 2160, live).0, 640);
        assert_eq!(
            preview_stream_dimensions_with(1920, 1080, live),
            (640, 360)
        );
    }
}

static OPTIMAL_HWACCEL: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();

/// Query or probe the optimal hardware acceleration argument for FFmpeg.
///
/// Returns `Some("cuda")`, `Some("d3d11va")`, `Some("videotoolbox")`,
/// or `None` (for multi-threaded CPU software decoding).
pub fn optimal_hwaccel() -> Option<&'static str> {
    *OPTIMAL_HWACCEL.get_or_init(|| {
        if let Ok(v) = std::env::var("OCTAVIUS_HWACCEL") {
            let s = v.trim().to_ascii_lowercase();
            if s == "none" || s == "cpu" || s == "0" || s == "false" {
                return None;
            }
            if s == "cuda" || s == "nvdec" {
                return Some("cuda");
            }
            if s == "d3d11va" {
                return Some("d3d11va");
            }
            if s == "qsv" {
                return Some("qsv");
            }
            if s == "auto" {
                return Some("auto");
            }
        }
        if std::env::var("OCTAVIUS_NO_HWACCEL").as_deref() == Ok("1") {
            return None;
        }

        let ffmpeg = match crate::find_ffmpeg() {
            Ok(f) => f,
            Err(_) => return None,
        };

        #[cfg(target_os = "windows")]
        {
            // Genuinely test hardware acceleration device initialization.
            // `-init_hw_device cuda` initializes the NVDEC/CUDA driver and adapter.
            let mut cuda_cmd = std::process::Command::new(&ffmpeg);
            crate::ffmpeg::no_window::no_window(&mut cuda_cmd);
            let cuda_test = cuda_cmd
                .arg("-hide_banner")
                .arg("-loglevel")
                .arg("error")
                .arg("-init_hw_device")
                .arg("cuda")
                .arg("-f")
                .arg("lavfi")
                .arg("-i")
                .arg("nullsrc=s=128x128:d=0.04")
                .arg("-vframes")
                .arg("1")
                .arg("-f")
                .arg("null")
                .arg("-")
                .status();
            if let Ok(status) = cuda_test {
                if status.success() {
                    tracing::info!(target: "ner_decoder", "hardware decoder selected: cuda (NVIDIA NVDEC)");
                    return Some("cuda");
                }
            }

            // Genuinely test D3D11VA hardware device initialization.
            let mut d3d_cmd = std::process::Command::new(&ffmpeg);
            crate::ffmpeg::no_window::no_window(&mut d3d_cmd);
            let d3d_test = d3d_cmd
                .arg("-hide_banner")
                .arg("-loglevel")
                .arg("error")
                .arg("-init_hw_device")
                .arg("d3d11va")
                .arg("-f")
                .arg("lavfi")
                .arg("-i")
                .arg("nullsrc=s=128x128:d=0.04")
                .arg("-vframes")
                .arg("1")
                .arg("-f")
                .arg("null")
                .arg("-")
                .status();
            if let Ok(status) = d3d_test {
                if status.success() {
                    tracing::info!(target: "ner_decoder", "hardware decoder selected: d3d11va");
                    return Some("d3d11va");
                }
            }

            // Default to high-performance multi-threaded CPU decoding
            tracing::info!(target: "ner_decoder", "using multi-threaded CPU software decoding");
            None
        }

        #[cfg(target_os = "macos")]
        {
            Some("videotoolbox")
        }

        #[cfg(target_os = "linux")]
        {
            let mut cuda_cmd = std::process::Command::new(&ffmpeg);
            crate::ffmpeg::no_window::no_window(&mut cuda_cmd);
            let cuda_test = cuda_cmd
                .args(["-hide_banner", "-loglevel", "error", "-hwaccel", "cuda", "-f", "lavfi", "-i", "nullsrc=s=128x128:d=0.04", "-vframes", "1", "-f", "null", "-"])
                .status();
            if let Ok(status) = cuda_test {
                if status.success() {
                    return Some("cuda");
                }
            }
            None
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            None
        }
    })
}

// ─── Per-source decode policy ─────────────────────────────────────────────────

/// The pixel contract every FFmpeg preview child produces today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewFrameTransport {
    /// `-f rawvideo -pix_fmt rgba` on stdout. A hardware-decoded surface must
    /// be downloaded to CPU before it can cross this boundary.
    RawRgbaStdout,
}

/// Per-source metadata the decode decision consumes. Captured from the
/// existing probe — no extra subprocess.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceDecodeInfo {
    pub codec: String,
    pub profile: String,
    pub pixel_format: String,
    pub bit_depth: u8,
    pub width: u32,
    pub height: u32,
    pub fps_milli: u32,
    /// Source colour metadata captured from the probe (EO08 increment 2b).
    pub color: SourceColorMetadata,
}

impl SourceDecodeInfo {
    /// Bit depth named by a pixel-format string (e.g. `yuv420p10le` → 10).
    /// Unknown formats default to 8, the only depth the RGBA8 transport
    /// carries natively.
    pub fn bit_depth_from_pixel_format(pixel_format: &str) -> u8 {
        let pix = pixel_format.to_ascii_lowercase();
        for (needle, depth) in [
            ("16", 16u8),
            ("14", 14),
            ("12", 12),
            ("10", 10),
        ] {
            if pix.contains(needle) {
                return depth;
            }
        }
        8
    }
}

/// The chosen strategy for ONE source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceDecodePolicy {
    pub hwaccel: Option<&'static str>,
    pub threads: u32,
    pub transport: PreviewFrameTransport,
    pub reason: &'static str,
}

impl Default for SourceDecodePolicy {
    fn default() -> Self {
        Self {
            hwaccel: None,
            threads: 2,
            transport: PreviewFrameTransport::RawRgbaStdout,
            reason: "",
        }
    }
}

/// Codecs each named backend is known to decode. An unknown codec never gets
/// implicit hardware decode; it falls back to software.
///
/// AV1 is deliberately absent (F-12): the only capability signals available
/// here — this static table and the FFmpeg build's `-hwaccels` advertisement
/// — are per-backend-name, not per-device. Executed verification on the
/// target machine (GTX 1650 + Intel UHD Graphics, FFmpeg 8.1.2) showed all
/// three advertised backends refusing AV1 (`cuda`: "Hardware is lacking
/// required capabilities"; `d3d11va`: hwaccel init failure; `qsv`: MFX
/// unsupported), while software AV1 decoded cleanly. Selecting HW there was
/// a false "capability confirmed" that the streaming path then respawned
/// against until its stall cap, never demoting to software. With no
/// per-device AV1 probe available, AV1 stays software — consistent with the
/// RGBA-transport economics above (HW measured 0.21x end-to-end anyway).
fn hw_backend_supports_codec(backend: &str, codec: &str) -> bool {
    let codec = codec.trim().to_ascii_lowercase();
    match backend {
        "cuda" | "nvdec" | "d3d11va" | "qsv" => matches!(
            codec.as_str(),
            "h264" | "hevc" | "mpeg2video" | "vp9" | "vc1"
        ),
        "videotoolbox" => matches!(codec.as_str(), "h264" | "hevc"),
        _ => false,
    }
}

/// Choose a decoder policy for one source from its metadata, the resolved
/// FFmpeg build's advertised `-hwaccels`, and an optional explicit override.
///
/// The frame contract is raw RGBA8 on stdout. A hardware decoder keeps its
/// surface on the GPU, so producing RGBA stdout forces a GPU→CPU download —
/// the measured reason HW decode ran at 0.21x end-to-end here. Therefore
/// software is the DEFAULT for every source: this is a transport decision,
/// not a missing capability. Hardware is chosen only when ALL of these hold:
///   1. `OCTAVIUS_PREVIEW_HWACCEL` explicitly names a supported backend;
///   2. the resolved FFmpeg build advertises that backend in `-hwaccels`;
///   3. the source codec is known to be HW-decodable by that backend;
///   4. the source is at least 720px on its long edge (below that, HW session
///      init costs more than the decode it saves);
///   5. the source is 8-bit (an RGBA8 transport would discard higher depth
///      and pay a conversion for no visible benefit).
/// Anything else returns a bounded software fallback.
pub fn choose_source_decode_policy(
    info: &SourceDecodeInfo,
    hwaccels: &HashSet<String>,
    explicit_hw: Option<&str>,
) -> SourceDecodePolicy {
    let threads = crate::video_provider::cpu_decode_threads();
    let mut policy = SourceDecodePolicy {
        hwaccel: None,
        threads,
        transport: PreviewFrameTransport::RawRgbaStdout,
        reason: "rgba8-stdout-transport-software-default",
    };
    if info.bit_depth > 8 {
        policy.reason = "high-bit-depth-rgba8-transport-software-default";
        return policy;
    }
    if info.width.max(info.height) < 720 {
        policy.reason = "small-source-hw-init-cost-dominates-software-default";
        return policy;
    }
    let requested = explicit_hw.unwrap_or("").trim().to_ascii_lowercase();
    let backend = match requested.as_str() {
        "cuda" | "nvdec" => "cuda",
        "d3d11va" => "d3d11va",
        "qsv" => "qsv",
        "videotoolbox" => "videotoolbox",
        // "none"/"cpu"/"0"/"false"/unset/garbage is an explicit software choice.
        _ => "",
    };
    if !backend.is_empty()
        && hwaccels.iter().any(|name| name.eq_ignore_ascii_case(backend))
        && hw_backend_supports_codec(backend, &info.codec)
    {
        policy.hwaccel = Some(backend);
        policy.reason = "explicit-override-capability-and-codec-confirmed";
    }
    policy
}

#[cfg(test)]
mod source_decode_policy_tests {
    use super::*;

    fn info(codec: &str, bit_depth: u8, edge: u32) -> SourceDecodeInfo {
        SourceDecodeInfo {
            codec: codec.to_string(),
            profile: "High".to_string(),
            pixel_format: "yuv420p".to_string(),
            bit_depth,
            width: edge,
            height: (edge / 2).max(1),
            fps_milli: 59_940,
            color: SourceColorMetadata::default(),
        }
    }

    #[test]
    fn hardware_is_never_selected_without_an_explicit_override() {
        let caps: HashSet<String> = ["cuda".to_string()].into_iter().collect();
        let policy = choose_source_decode_policy(&info("h264", 8, 1920), &caps, None);
        assert_eq!(policy.hwaccel, None);
        assert_eq!(policy.transport, PreviewFrameTransport::RawRgbaStdout);
        assert!(policy.threads >= 1 && policy.threads <= 4);
    }

    #[test]
    fn explicit_hw_is_honoured_only_when_capability_and_codec_match() {
        let caps: HashSet<String> = ["cuda".to_string()].into_iter().collect();
        let p = choose_source_decode_policy(&info("h264", 8, 1920), &caps, Some("cuda"));
        assert_eq!(p.hwaccel, Some("cuda"));
        // Unsupported codec: software fallback even with the override.
        let p = choose_source_decode_policy(&info("prores", 8, 1920), &caps, Some("cuda"));
        assert_eq!(p.hwaccel, None);
        // Backend not advertised by the build: no blind HW.
        let none: HashSet<String> = HashSet::new();
        let p = choose_source_decode_policy(&info("h264", 8, 1920), &none, Some("cuda"));
        assert_eq!(p.hwaccel, None);
    }

    #[test]
    fn high_depth_or_small_sources_stay_software_even_when_overridden() {
        let caps: HashSet<String> = ["cuda".to_string()].into_iter().collect();
        assert_eq!(
            choose_source_decode_policy(&info("hevc", 10, 3840), &caps, Some("cuda")).hwaccel,
            None
        );
        assert_eq!(
            choose_source_decode_policy(&info("h264", 8, 640), &caps, Some("cuda")).hwaccel,
            None
        );
    }

    /// F-12: AV1 must never select hardware from build advertisement alone.
    /// Executed target-machine probes (GTX 1650 / Intel UHD) showed cuda,
    /// d3d11va and qsv all refusing AV1 while software decoded cleanly, so
    /// every backend's AV1 policy is the bounded software fallback even
    /// under an explicit override.
    #[test]
    fn av1_never_selects_hardware_on_advertisement_alone() {
        for backend in ["cuda", "d3d11va", "qsv"] {
            let caps: HashSet<String> = [backend.to_string()].into_iter().collect();
            let p = choose_source_decode_policy(&info("av1", 8, 1920), &caps, Some(backend));
            assert_eq!(p.hwaccel, None, "av1 must stay software for {backend}");
        }
    }

    #[test]
    fn bit_depth_is_derived_from_the_pixel_format() {
        assert_eq!(SourceDecodeInfo::bit_depth_from_pixel_format("yuv420p"), 8);
        assert_eq!(SourceDecodeInfo::bit_depth_from_pixel_format("yuv420p10le"), 10);
        assert_eq!(SourceDecodeInfo::bit_depth_from_pixel_format("p016"), 16);
    }
}

/// True when the frame may be used AS PIXELS: it is not a synthetic
/// placeholder and its payload matches its declared shape.
///
/// This is the single admission check every consumer of a decoded frame
/// should use. It never inspects pixel content.
#[inline]
pub fn is_usable_frame(frame: &VideoFrame) -> bool {
    !frame.synthetic && frame_payload_problem(frame).is_none()
}

/// True when `frame` is a synthetic placeholder rather than decoded pixels.
///
/// Backed by the producer-set [`VideoFrame::synthetic`] flag: the transport
/// states it, the pixels are never inspected.
pub fn is_synthetic_fallback(frame: &VideoFrame) -> bool {
    frame.synthetic
}

#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub channels: u16,
    pub data: Vec<f32>,
}

// ─── FrameProvider trait ─────────────────────────────────────────────────────

/// Aggregate decode-stall counters for one provider (measurement only).
///
/// WHY THIS EXISTS
/// ---------------
/// `render.scene.decode` says how long the rasterizer spent inside
/// `provider.get_frame`, but not WHY. The three candidate causes have opposite
/// fixes and are indistinguishable from a total:
///
///   - the ffmpeg child is being **respawned per frame** (sequential reads not
///     covering the request) → fix the stream's coverage window;
///   - the reader is **starved** (buffer empty, waiting) → fix prefetch depth;
///   - the provider **fell back** to one-shot decode → fix the stream itself.
///
/// So this is a cumulative fold of the per-call [`streaming::StreamOpRecord`]
/// data, reachable through [`FrameProvider::stall_summary`] so a caller holding
/// `Arc<dyn FrameProvider>` needs no downcast. Every field is a counter or a
/// microsecond total; `None` means the provider has no streaming leg to measure.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DecodeStallSummary {
    /// `get_frame` calls observed while diagnosis was enabled.
    pub calls: u64,
    /// Served from the memoize cache — no stream interaction.
    pub cache_hits: u64,
    /// Served by the live child with no kill/respawn (the healthy case).
    pub covered: u64,
    /// The live child did NOT cover the request and was respawned.
    pub respawns: u64,
    /// A wait round exhausted `STREAM_READ_TIMEOUT`.
    pub timeouts: u64,
    /// The live child pushed nothing for the no-arrival cutoff mid-wait and
    /// was killed early (stalled, not slow — see `NO_ARRIVAL_CUTOFF`).
    pub stall_cutoffs: u64,
    /// Served through the single-frame fallback path.
    pub fallbacks: u64,
    /// Served through the known-dead-tail short-circuit (no spawn, no wait —
    /// the dead-tail memo already covered the request). A climbing count with
    /// flat timeouts/stall-cutoffs means the memo is absorbing a dead region
    /// as designed; timeouts climbing alongside it means tails are being
    /// discovered faster than memoized.
    pub tail_skips: u64,
    /// Cumulative `kill_child_tree` wall time.
    pub kill_us: u64,
    /// Cumulative `spawn_stream` wall time.
    pub spawn_us: u64,
    /// Cumulative time parked in the buffer-wait loop.
    pub wait_us: u64,
    /// Worst single `get_frame` wall time observed.
    pub max_total_us: u64,
}

/// The live-stream state of one frame provider, readable through
/// [`FrameProvider::stream_diagnostics`] without a downcast.
///
/// WHY IT EXISTS
/// -------------
/// A media node that could not get its frame used to report only THAT it
/// missed. The terminal then showed "media-not-ready" and left the reader
/// to guess whether the decoder was dead, starved, mis-positioned, or
/// simply had no window for that source position. This snapshot answers the
/// "why" with numbers, so the log line can name the cause instead of the
/// symptom.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamDiagnostics {
    /// Live source windows this provider currently holds.
    pub live_windows: usize,
    /// Requests DEFERRED because the window pool was full.
    pub capacity_deferrals: u64,
    /// Windows RECYCLED (re-opened for another position) to rescue a request
    /// the full pool could not serve.
    pub recycled_windows: u64,
    /// How often the ffmpeg child was (re)spawned.
    pub restarts: u64,
    /// Live peeks that served a frame.
    pub try_hits: u64,
    /// Live peeks that could not serve a frame.
    pub try_misses: u64,
    /// The most recent peek-miss reason, as a short stable token
    /// (`stream-not-covering`, `buffer-empty`, `dead-tail-unmemoized`).
    pub last_miss_reason: String,
    /// Total frames pushed by the active stream reader(s) since spawn.
    pub frames_pushed: u64,
    /// Total frames consumed (handed to the renderer) by the active stream(s).
    pub frames_consumed: u64,
    /// Current number of decoded frames waiting in the active stream buffer(s).
    pub buffer_depth: usize,
    /// Configured capacity of the active stream buffer(s).
    pub buffer_capacity: usize,
    /// Peak observed buffer depth for the active stream(s).
    pub buffer_high_watermark: usize,
    /// Presentation timestamp (ms) of the last frame produced by the active stream(s).
    pub last_produced_pts_ms: Option<i64>,
    /// Presentation timestamp (ms) of the last frame consumed by the renderer.
    pub last_consumed_pts_ms: Option<i64>,
    /// Milliseconds elapsed since the last frame was produced, if any.
    pub ms_since_last_produce: Option<u64>,
    /// Milliseconds elapsed since the last frame was consumed, if any.
    pub ms_since_last_consume: Option<u64>,
    /// Total stale frames dropped from the buffer because the playhead advanced past them.
    pub dropped_stale: u64,
    /// Total number of decoder respawns triggered by startup or runtime stall detection.
    pub stall_respawns: u64,
    /// Windows marked dead (reader/process error); a live peek filters these out.
    pub dead_windows: usize,
    /// First non-empty window error, if any.
    pub window_error: String,
    /// Windows whose reader was parked at EOS and were handed to a new
    /// consumer instead of being destroyed and rebuilt.
    pub reassigned_windows: u64,
    /// Windows whose reader is parked at EOS: it has stopped producing and
    /// may be reassigned to another consumer.
    pub parked_windows: usize,
    /// Windows whose reader is blocked on a full queue: backpressure, NOT
    /// parked - the current owner may still need the buffered frames.
    pub blocked_windows: usize,
    /// Total appsink pull wait (µs) over timed frames. Measurement only:
    /// separates sample acquisition from the stride copy below.
    pub pull_wait_us_total: u64,
    /// Total RGBA stride-copy time (µs) over timed frames, including the
    /// pooled-buffer acquisition. Measurement only.
    pub copy_us_total: u64,
    /// Frames that contributed pull+copy timing samples.
    pub timed_frames: u64,
}

/// Marker text for preview-generation cancellation errors.
///
/// A provider whose installed cancel flag is set (the worker already targets
/// a newer frame, a seek superseded this request) must fail FAST with this
/// error instead of burning decode timeouts — and, crucially, callers must
/// NOT record it as a decode failure. One canonical text (built only by
/// [`preview_cancel_error`], matched only by [`is_preview_cancel_error`]) so
/// the two sides cannot drift apart.
pub const PREVIEW_CANCEL_MESSAGE: &str =
    "stream wait cancelled: preview generation superseded mid-wait";

/// Build the canonical preview-cancellation error.
pub fn preview_cancel_error() -> anyhow::Error {
    anyhow::anyhow!(PREVIEW_CANCEL_MESSAGE)
}

/// True when `e` (possibly wrapped in `.context()`) is a preview-generation
/// cancellation rather than a genuine decode failure. Scans the full chain
/// because providers add context between raising and returning.
pub fn is_preview_cancel_error(e: &anyhow::Error) -> bool {
    e.chain()
        .any(|cause| cause.to_string().contains(PREVIEW_CANCEL_MESSAGE))
}

/// Outcome of a non-blocking canonical peek
/// ([`FrameProvider::try_get_canonical_frame_for`]). Decode failures that
/// actually ran are `Err` at the call site instead; this enum carries only
/// the states a peek can honestly report without blocking.
#[derive(Debug)]
pub enum CanonicalFetch {
    /// A canonical frame is buffered and may be consumed now. Its delivered
    /// precision has been checked against the provider's declaration by the
    /// producing provider path.
    Frame(ner_color::frame::CanonicalFrame),
    /// Nothing is buffered yet (cold start, producer behind, high-bit-depth
    /// delivery that needs a blocking decode). The caller holds its last
    /// complete frame; this is a timing outcome, not a fault.
    NotReady,
    /// The provider cannot deliver canonical frames at its declared source
    /// precision (e.g. an 8-bit-capped transport over a deeper source).
    /// Hard, explicit failure — never a silent precision downgrade.
    UnsupportedPrecision,
}

pub trait FrameProvider: Send + Sync {
    fn dimensions(&self) -> (u32, u32);

    /// Typed decode configuration for streams this provider opens. Callers set
    /// it explicitly per operation (live raster vs Full still) instead of
    /// mutating process-global environment state. Once a stream is open its
    /// dimensions are fixed; a later change only affects future streams.
    fn set_decode_config(&self, _config: PreviewDecodeConfig) {}
    fn decode_config(&self) -> PreviewDecodeConfig {
        preview_decode_config()
    }

    /// Hint that requests are sequential and unique, as in export rendering.
    /// A provider with a frame memo may then skip inserting new copies; reads
    /// of any existing memo entries must still work. Default: off, which
    /// preserves every existing provider's behaviour.
    fn set_sequential_fetch(&self, _enabled: bool) {}

    /// Loop-range hint for live playback, in this provider's SOURCE timebase.
    ///
    /// With a loop armed, the frames inside `[start, end)` are guaranteed to be
    /// requested again after a wrap. A provider that keeps decoded frames may
    /// retain them so the wrap is served from memory instead of repositioning
    /// the stream (a backward seek costs 10–70 ms and is the measured per-wrap
    /// underrun). `None` clears the hint. The default keeps nothing: a
    /// one-shot or stateless provider has no store to retain into.
    fn set_loop_range(&self, _range: Option<(f64, f64)>) {}

    fn get_frame(&self, time_ms: f64) -> Result<VideoFrame>;

    /// Alpha semantics of the provider's decoded RGBA8 transport.
    fn rgba8_alpha_mode(&self) -> ner_color::frame::AlphaMode {
        ner_color::frame::AlphaMode::Opaque
    }


    /// Decode into an explicitly described frame for precision-aware consumers.
    /// Legacy providers keep their RGBA8 transport; providers with a higher
    /// precision decoder override this method rather than pretending that
    /// their `VideoFrame` bytes contain more than eight bits per channel.
    fn get_canonical_frame(&self, time_ms: f64) -> Result<ner_color::frame::CanonicalFrame> {
        let frame = self.get_frame(time_ms)?;
        if frame.synthetic {
            anyhow::bail!("synthetic decoder frame cannot enter precision-aware renderer");
        }
        crate::frame::video_frame_to_canonical_with_alpha(&frame, &self.decoded_color(), self.rgba8_alpha_mode())
            .map_err(Into::into)
    }

    /// Cancellable form of [`FrameProvider::get_canonical_frame`].
    ///
    /// Callers that own a request cancellation token (the still executor)
    /// pass it here so a superseded high-bit-depth canonical decode can be
    /// interrupted instead of running to its timeout. Providers that cannot
    /// observe cancellation keep the default: the token is ignored and the
    /// ordinary canonical acquisition runs unchanged.
    fn get_canonical_frame_cancellable(
        &self,
        time_ms: f64,
        _cancel: Arc<AtomicBool>,
    ) -> Result<ner_color::frame::CanonicalFrame> {
        self.get_canonical_frame(time_ms)
    }

    /// `None` means the provider's precision behavior has not been qualified.
    /// FP16 execution must reject it before decoding, even if its legacy
    /// `get_frame` method returns valid RGBA8 bytes.
    fn canonical_source_bits(&self) -> Option<u8> { None }

    /// Non-blocking canonical peek for live precision-aware rendering.
    ///
    /// States are deliberately distinct ([`CanonicalFetch`]): a frame that is
    /// merely not decoded yet is `NotReady` (the caller holds its last frame);
    /// a provider that cannot deliver its declared precision is
    /// `UnsupportedPrecision` (a hard, explicit failure); a decode that ran
    /// and failed is `Err` with the underlying cause. Provider absence is the
    /// caller's map lookup, never this method's concern.
    ///
    /// The default serves ≤8-bit providers from their RGBA8 peek, converted
    /// with this provider's own colour metadata. Providers whose canonical
    /// frames require a blocking decode (high-bit-depth one-shot decoders)
    /// return `NotReady` here and leave blocking acquisition to the still
    /// executor / warmer; they must never block the live render thread.
    fn try_get_canonical_frame(&self, time_ms: f64) -> Result<CanonicalFetch> {
        self.try_get_canonical_frame_for("", time_ms)
    }

    /// Consumer-scoped form of [`FrameProvider::try_get_canonical_frame`]:
    /// a windowed provider may only answer from the named consumer's window,
    /// exactly as [`FrameProvider::try_get_frame_for`] requires.
    fn try_get_canonical_frame_for(&self, consumer: &str, time_ms: f64) -> Result<CanonicalFetch> {
        let Some(bits) = self.canonical_source_bits() else {
            return Ok(CanonicalFetch::UnsupportedPrecision);
        };
        if bits > 8 {
            // No peekable canonical buffer by default: high-bit-depth delivery
            // needs a blocking decode, which live rendering must not perform.
            return Ok(CanonicalFetch::NotReady);
        }
        match self.try_get_frame_for(consumer, time_ms) {
            Some(frame) => {
                if frame.synthetic {
                    anyhow::bail!("synthetic decoder frame cannot enter precision-aware renderer");
                }
                let canonical: ner_color::frame::CanonicalFrame =
                    crate::frame::video_frame_to_canonical_with_alpha(&frame, &self.decoded_color(), self.rgba8_alpha_mode())
                        .map_err(anyhow::Error::from)?;
                Ok(CanonicalFetch::Frame(canonical))
            }
            None => Ok(CanonicalFetch::NotReady),
        }
    }

    /// Still-acquisition decode configuration, scoped to the private still
    /// path only. The default ignores it (providers whose still decode does
    /// not negotiate output size). This is deliberately separate from
    /// [`FrameProvider::set_decode_config`]: a still's Full-edge geometry must
    /// never mutate the configuration the shared live stream negotiates
    /// under. Never installs live-path state.
    fn set_still_decode_config(&self, _config: PreviewDecodeConfig) {}
    fn duration_ms(&self) -> f64 {
        0.0
    }
    fn fps(&self) -> f64 {
        0.0
    }

    /// Colour metadata of the frames this provider serves (EO08 increment 2b):
    /// what the source signalled, what the decoder backend did, and the
    /// resulting interpretation of the RGBA8 transport pixels.
    ///
    /// The default is the explicit fallback
    /// [`DecodedColorMetadata::transport_default`] (sRGB full range, every
    /// non-range field flagged as an assumption). Providers that probe a
    /// source override this with the captured metadata.
    fn decoded_color(&self) -> DecodedColorMetadata {
        DecodedColorMetadata::transport_default()
    }

    /// Streaming stall counters, when this provider has a streaming leg.
    ///
    /// Diagnostic only, and cumulative since process start. The default is
    /// `None` so a provider with no stream (an image, a one-shot decoder)
    /// answers honestly instead of reporting zeroes that look like a healthy
    /// stream.
    fn stall_summary(&self) -> Option<DecodeStallSummary> {
        None
    }

    /// Non-blocking peek for live playback: the frame for `time_ms` iff it
    /// can be served WITHOUT waiting on decode, running a fallback decode,
    /// blocking on stream setup, spawning or killing a decoder child, or
    /// blocking on any lock held across a slow operation. `None` means "not
    /// available right now" — the caller must hold its last frame and retry
    /// on the next tick, never block the render worker.
    ///
    /// Spawning, killing, repositioning, and end-of-stream discovery belong
    /// in [`FrameProvider::prime_for`], which runs on the background warmer
    /// thread. A peek that spawns synchronously is a blocking decode with a
    /// non-blocking name — the exact failure this contract exists to prevent.
    ///
    /// The default has no buffer to peek (a one-shot decoder), so it honestly
    /// answers `None` and the caller falls back to
    /// [`FrameProvider::get_frame`]. Object-safe: no generics, `&self`
    /// receiver, so it dispatches through `Arc<dyn FrameProvider>` with no
    /// downcast. Implementations must return immediately.
    fn try_get_frame(&self, _time_ms: f64) -> Option<VideoFrame> {
        None
    }

    /// Non-blocking peek for a NAMED consumer — the clip's own provider key
    /// (`{src}\u{1}{clip_id}`).
    ///
    /// A provider that holds source windows for more than one clip must not
    /// let one clip read another clip's window: that window may sit at a
    /// different source timestamp, and the renderer would publish the wrong
    /// picture. The default delegates to [`FrameProvider::try_get_frame`],
    /// which is correct for every provider that serves one position at a
    /// time.
    fn try_get_frame_for(&self, _consumer: &str, time_ms: f64) -> Option<VideoFrame> {
        self.try_get_frame(time_ms)
    }

    /// Off-loop decode priming for live playback: make a future `time_ms`
    /// cheaper to serve WITHOUT consuming anything the live tick still needs.
    /// Runs on the background warmer thread, which has no frame budget, so
    /// bounded blocking (spawn, EOS discovery) is allowed here — with two
    /// hard rules:
    ///
    /// 1. Never pop, discard, or otherwise consume buffered frames another
    ///    tick may still read. The live tick consumes in order; a primer that
    ///    drop-lates the buffer ahead of it starves the very path it warms.
    /// 2. Never hold a lock the live peek path also takes across a slow
    ///    operation, or the peek blocks on the primer through the mutex.
    ///
    /// The default performs a plain blocking fetch and discards it, which is
    /// correct for stateless providers (images, synthetics, test fakes) and
    /// must be overridden by any provider with shared stream state.
    fn prime_for(&self, time_ms: f64) {
        let _ = self.get_frame(time_ms);
    }

    /// Off-loop priming for a NAMED consumer — the clip's own provider key.
    ///
    /// The consumer's own source window is opened (or repositioned) for it;
    /// no other consumer's window is touched. This is what lets two clips of
    /// the same file that are live at the same instant each hold their own
    /// source position without stealing each other's cursor.
    ///
    /// The default delegates to [`FrameProvider::prime_for`].
    fn prime_for_consumer(&self, _consumer: &str, time_ms: f64) {
        self.prime_for(time_ms);
    }

    /// The transport frame index the NEXT request belongs to.
    ///
    /// The shell installs it before every render, so a provider-side log
    /// line (a peek miss, a tail resolution, a prime) can be joined with the
    /// shell's own line for the same frame. Without it the decoder's lines
    /// carry a WORKER tick counter while the shell's carry the transport's
    /// frame index — two different numbers, so the two logs cannot be read
    /// as one story.
    ///
    /// `None` for a provider nobody installed a frame index on.
    fn frame_context(&self) -> Option<u64> {
        None
    }

    /// Install the transport frame index of the frame being rendered.
    ///
    /// The default does nothing; a provider that logs needs it.
    fn note_frame_index(&self, _frame_index: u64) {}

    /// The provider's live-stream state, when it has one.    ///
    /// Diagnostic only. A caller that missed a frame asks the provider WHY
    /// (`last_miss_reason`) and what the pool looked like
    /// (`live_windows`, `capacity_deferrals`, `recycled_windows`), so the
    /// terminal can name the cause instead of only the symptom.
    ///
    /// The default is `None` so a provider with no stream (an image, a
    /// one-shot decoder, a test fake) answers honestly instead of reporting
    /// zeroes that look like a healthy stream.
    fn stream_diagnostics(&self) -> Option<StreamDiagnostics> {
        None
    }

    /// Correlated live-tick identifier for Task-1 tracing: the render worker
    /// stores its per-tick counter here once per tick so every provider-side
    /// log (peek miss, prime spawn, stall record) carries the same tick the
    /// worker, render graph, and Media node log. Default: ignored (most
    /// providers never log). Object-safe (`u64` by value, no generics).
    fn note_live_tick(&self, _tick: u64) {}

    /// Install (or clear with `None`) the current render generation's
    /// cancellation flag. A blocking provider (the streaming wait) aborts as
    /// soon as the flag is set, so one stalled source cannot freeze the
    /// render worker for the whole stream timeout — the worker is already
    /// targeting a newer frame. Default: ignored (most providers never
    /// block). Object-safe (`Arc` by value, no generics); callers scope the
    /// install tightly around the render call and clear it after, so a stale
    /// set flag can never fail unrelated later requests.
    fn set_cancel_flag(&self, _cancel: Option<Arc<AtomicBool>>) {}

    /// Phase 4 private one-shot still decode. Creates a PRIVATE provider from
    /// this provider's own media metadata; the shared provider/cursor is never
    /// touched. The cancel flag is installed only on that private instance.
    /// Default: unsupported (providers that never decode stills).
    fn decode_still_for(
        &self,
        _consumer: &str,
        _source_ms: f64,
        _cancel: Arc<AtomicBool>,
        _timeline: Arc<crate::DecodeTimeline>,
        _timeout: Duration,
    ) -> Result<VideoFrame> {
        Err(anyhow::anyhow!(
            "private still decode unsupported by this provider"
        ))
    }
}

/// True when `target_ms` sits in the source tail zone where the container
/// duration routinely overshoots the last video packet by several frames
/// (observed: 9.11 s container vs 9.0757 s last packet). Pure so the boundary
/// is unit-testable without spawning ffmpeg: requests here skip the
/// two-stage ladder rungs and the decode-from-zero last resort, resolving
/// through the direct seek plus hold-last step-back instead.
///
/// The window is three frame durations — the same horizon the decoder
/// already treated as near-end — plus any request past the last decodable
/// frame timestamp itself.
pub fn is_tail_zone(target_ms: f64, duration_ms: f64, fps: f64) -> bool {
    let frame_duration_ms = if fps > 0.0 { 1000.0 / fps } else { 33.333 };
    let max_ms = (duration_ms - frame_duration_ms).max(0.0);
    target_ms >= (duration_ms - frame_duration_ms * 3.0).max(0.0) || target_ms > max_ms
}
