//! EO08 increment 2b runtime evidence: source colour metadata capture and the
//! actual YUV→RGB conversion behaviour of the production decoder backends.
//!
//! Fixtures are generated with the pinned FFmpeg build into the OS temp
//! directory. Each fixture is a constant 64×64 YUV 4:2:0 frame with known
//! samples (Y=100, Cb=140, Cr=180), so the expected decoded RGB for any
//! (matrix, range) pair can be computed with `ner_color`'s own YUV math and
//! compared against what the backend actually emitted. A metadata-only test
//! would not catch a backend that ignores the tag; these tests check both the
//! captured metadata and the decoded pixels.
//!
//! The GStreamer agreement test is opt-in with `OCTAVIUS_GSTREAMER_TEST=1`
//! (same gate as the other GStreamer runtime tests).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use ner_color::source::{
    ConversionBackend, ConversionChoice, DecodedColorMetadata, SourceColorMetadata, Tagged,
};
use ner_color::{
    normalize_c, normalize_y, ycbcr_to_rgb, ColorInfo, Matrix, Primaries, Range, Transfer,
};
use ner_decoder::{
    find_ffmpeg, FrameProvider, GStreamerVideoProvider, ImageProvider, StreamingVideoProvider,
    VideoFrame, VideoProvider,
};
use ner_color::frame::PixelFormat;

#[test]
fn ffmpeg_canonical_decode_retains_ten_bit_gradient() {
    let dir = std::env::temp_dir().join(format!("octavius_fp16_decode_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let raw = dir.join("gradient_10bit.yuv");
    let encoded = dir.join("gradient_10bit.mkv");
    let mut pixels = Vec::with_capacity((W * H * 3) as usize);
    for _y in 0..H {
        for x in 0..W {
            let luma = if x < W / 2 { 400u16 } else { 401u16 };
            pixels.extend_from_slice(&luma.to_le_bytes());
        }
    }
    for _ in 0..(W * H / 2) {
        pixels.extend_from_slice(&512u16.to_le_bytes());
    }
    std::fs::write(&raw, pixels).unwrap();
    run_ffmpeg(&[
        "-y".into(), "-hide_banner".into(), "-loglevel".into(), "error".into(),
        "-f".into(), "rawvideo".into(), "-pix_fmt".into(), "yuv420p10le".into(),
        "-s".into(), format!("{W}x{H}"), "-r".into(), "25".into(),
        "-i".into(), raw.to_string_lossy().into_owned(), "-frames:v".into(), "1".into(),
        "-c:v".into(), "ffv1".into(), encoded.to_string_lossy().into_owned(),
    ]);
    let provider = open_ffmpeg(&encoded);
    let canonical = provider.get_canonical_frame(0.0).unwrap();
    assert_eq!(canonical.descriptor.format, PixelFormat::Rgba16);
    assert_eq!(canonical.data.len(), (W * H * 8) as usize);
    assert!(canonical.descriptor.source_color.is_some());
    let x0 = u16::from_le_bytes(canonical.data[0..2].try_into().unwrap());
    let midpoint = (W / 2 * 8) as usize;
    let x1 = u16::from_le_bytes(canonical.data[midpoint..midpoint + 2].try_into().unwrap());
    assert!(x0 < x1, "10-bit adjacent luma samples were lost: {x0} and {x1}");
    assert_eq!(canonical.to_working().unwrap().descriptor.format, PixelFormat::Rgba16Float);
    let _ = std::fs::remove_file(raw);
    let _ = std::fs::remove_file(encoded);
    let _ = std::fs::remove_dir(dir);
}

#[test]
fn streaming_canonical_decode_retains_ten_bit_gradient() {
    let dir = std::env::temp_dir().join(format!("octavius_fp16_stream_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let raw = dir.join("gradient_10bit.yuv");
    let encoded = dir.join("gradient_10bit.mkv");
    let mut pixels = Vec::with_capacity((W * H * 3) as usize);
    for _y in 0..H {
        for x in 0..W {
            let luma = if x < W / 2 { 400u16 } else { 401u16 };
            pixels.extend_from_slice(&luma.to_le_bytes());
        }
    }
    for _ in 0..(W * H / 2) {
        pixels.extend_from_slice(&512u16.to_le_bytes());
    }
    std::fs::write(&raw, pixels).unwrap();
    run_ffmpeg(&[
        "-y".into(), "-hide_banner".into(), "-loglevel".into(), "error".into(),
        "-f".into(), "rawvideo".into(), "-pix_fmt".into(), "yuv420p10le".into(),
        "-s".into(), format!("{W}x{H}"), "-r".into(), "25".into(),
        "-i".into(), raw.to_string_lossy().into_owned(), "-frames:v".into(), "1".into(),
        "-c:v".into(), "ffv1".into(), encoded.to_string_lossy().into_owned(),
    ]);
    let provider = open_streaming(&encoded);
    // The streaming provider is qualified for the FP16 profile.
    assert_eq!(
        ner_decoder::FrameProvider::canonical_source_bits(&provider),
        Some(10)
    );
    let canonical = ner_decoder::FrameProvider::get_canonical_frame(&provider, 0.0).unwrap();
    assert_eq!(canonical.descriptor.format, PixelFormat::Rgba16);
    assert_eq!(canonical.data.len(), (W * H * 8) as usize);
    assert!(canonical.descriptor.source_color.is_some());
    let x0 = u16::from_le_bytes(canonical.data[0..2].try_into().unwrap());
    let midpoint = (W / 2 * 8) as usize;
    let x1 = u16::from_le_bytes(canonical.data[midpoint..midpoint + 2].try_into().unwrap());
    assert!(x0 < x1, "10-bit adjacent luma samples were lost: {x0} and {x1}");
    assert_eq!(canonical.to_working().unwrap().descriptor.format, PixelFormat::Rgba16Float);
    let _ = std::fs::remove_file(raw);
    let _ = std::fs::remove_file(encoded);
    let _ = std::fs::remove_dir(dir);
}

const W: u32 = 64;
const H: u32 = 64;
const Y: u8 = 100;
const CB: u8 = 140;
const CR: u8 = 180;
/// Measured FFmpeg/GStreamer YUV→RGB error against the ideal matrix math is
/// at most 2 (8-bit); 3 leaves headroom for rounding without admitting a
/// wrong matrix or range (those differ by 5–17 on this sample).
const PIXEL_TOLERANCE: i32 = 3;

struct Fixtures {
    dir: PathBuf,
    p709_lim: PathBuf,
    p709_full: PathBuf,
    p601_lim: PathBuf,
    p2020_lim: PathBuf,
    p2020_pq: PathBuf,
    p2020_hlg: PathBuf,
    p_unsupported_trc: PathBuf,
    p_bt470bg: PathBuf,
    p_untagged_avi: PathBuf,
}

fn fixtures() -> &'static Fixtures {
    static FIX: OnceLock<Fixtures> = OnceLock::new();
    FIX.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("octavius_eo08_2b_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create fixture dir");
        let raw = dir.join("const_yuv420p.yuv");
        let mut bytes = Vec::with_capacity((W * H + 2 * (W / 2) * (H / 2)) as usize);
        bytes.extend(std::iter::repeat(Y).take((W * H) as usize));
        bytes.extend(std::iter::repeat(CB).take(((W / 2) * (H / 2)) as usize));
        bytes.extend(std::iter::repeat(CR).take(((W / 2) * (H / 2)) as usize));
        std::fs::write(&raw, &bytes).expect("write raw yuv fixture");

        let make_mkv = |name: &str, range: &str, matrix: &str, primaries: &str, transfer: &str| {
            let out = dir.join(name);
            let vf = format!(
                "setparams=range={range}:colorspace={matrix}:color_primaries={primaries}:color_trc={transfer}"
            );
            let mut args: Vec<String> = vec![
                "-y".into(),
                "-hide_banner".into(),
                "-loglevel".into(),
                "error".into(),
                "-f".into(),
                "rawvideo".into(),
                "-pix_fmt".into(),
                "yuv420p".into(),
                "-s".into(),
                format!("{W}x{H}"),
                "-r".into(),
                "25".into(),
                "-i".into(),
                raw.to_string_lossy().into_owned(),
                "-vf".into(),
                vf,
                "-c:v".into(),
                "ffv1".into(),
            ];
            if range == "full" {
                // `setparams=range=full` alone is not persisted by the
                // Matroska muxer; the explicit output option makes the stream
                // carry `pc` with all four tags.
                args.push("-color_range".into());
                args.push("pc".into());
            }
            args.push(out.to_string_lossy().into_owned());
            run_ffmpeg(&args);
            out
        };

        let p709_lim = make_mkv("709_lim.mkv", "limited", "bt709", "bt709", "bt709");
        let p709_full = make_mkv("709_full.mkv", "full", "bt709", "bt709", "bt709");
        let p601_lim = make_mkv("601_lim.mkv", "limited", "smpte170m", "smpte170m", "smpte170m");
        let p2020_lim = make_mkv("2020_lim.mkv", "limited", "bt2020nc", "bt2020", "bt709");
        let p2020_pq = make_mkv("2020_pq.mkv", "limited", "bt2020nc", "bt2020", "smpte2084");
        let p2020_hlg = make_mkv("2020_hlg.mkv", "limited", "bt2020nc", "bt2020", "arib-std-b67");
        let p_unsupported_trc = make_mkv(
            "unsupported_trc.mkv",
            "limited",
            "bt2020nc",
            "bt2020",
            "smpte428",
        );
        let p_bt470bg = make_mkv("bt470bg.mkv", "limited", "bt470bg", "bt470bg", "bt470bg");

        // Untagged rawvideo AVI: ffprobe reports `unknown` for all four tags.
        let p_untagged_avi = dir.join("untagged.avi");
        run_ffmpeg(&[
            "-y".into(),
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-f".into(),
            "rawvideo".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-s".into(),
            format!("{W}x{H}"),
            "-r".into(),
            "25".into(),
            "-i".into(),
            raw.to_string_lossy().into_owned(),
            "-c:v".into(),
            "rawvideo".into(),
            p_untagged_avi.to_string_lossy().into_owned(),
        ]);

        Fixtures {
            dir,
            p709_lim,
            p709_full,
            p601_lim,
            p2020_lim,
            p2020_pq,
            p2020_hlg,
            p_unsupported_trc,
            p_bt470bg,
            p_untagged_avi,
        }
    })
}

fn run_ffmpeg(args: &[String]) {
    let ffmpeg = find_ffmpeg().expect("pinned ffmpeg available");
    let output = Command::new(&ffmpeg)
        .args(args)
        .output()
        .expect("spawn pinned ffmpeg");
    assert!(
        output.status.success(),
        "ffmpeg fixture generation failed: {}\nargs: {:?}",
        String::from_utf8_lossy(&output.stderr),
        args
    );
}

fn open_ffmpeg(path: &Path) -> VideoProvider {
    VideoProvider::open_blocking_with_timeout(path, Duration::from_secs(10))
        .unwrap_or_else(|e| panic!("open {} with VideoProvider: {e:#}", path.display()))
}

fn open_streaming(path: &Path) -> StreamingVideoProvider {
    StreamingVideoProvider::open_blocking_with_timeout(path, Duration::from_secs(10))
        .unwrap_or_else(|e| panic!("open {} with StreamingVideoProvider: {e:#}", path.display()))
}

fn expected_rgb(range: Range, matrix: Matrix) -> [u8; 3] {
    let y = normalize_y(Y as u32, 8, range);
    let cb = normalize_c(CB as u32, 8, range);
    let cr = normalize_c(CR as u32, 8, range);
    let rgb = ycbcr_to_rgb(y, cb, cr, matrix);
    rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5).round() as u8)
}

fn pixel(frame: &VideoFrame) -> [u8; 3] {
    assert!(frame.data.len() >= 4, "frame carries no pixel payload");
    [frame.data[0], frame.data[1], frame.data[2]]
}

fn max_diff(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3)
        .map(|i| (i32::from(a[i]) - i32::from(b[i])).abs())
        .max()
        .unwrap_or(0)
}

fn assert_pixel_near(actual: [u8; 3], expected: [u8; 3], label: &str) {
    let diff = max_diff(actual, expected);
    assert!(
        diff <= PIXEL_TOLERANCE,
        "{label}: decoded pixel {actual:?} differs from expected {expected:?} by {diff} (tolerance {PIXEL_TOLERANCE})"
    );
}

fn assert_pixel_far_from(actual: [u8; 3], wrong: [u8; 3], label: &str) {
    let diff = max_diff(actual, wrong);
    assert!(
        diff > PIXEL_TOLERANCE,
        "{label}: decoded pixel {actual:?} is too close to the wrong hypothesis {wrong:?} (diff {diff}); conversion not driven by the tag"
    );
}

// ─── Metadata capture and propagation ───────────────────────────────────────

#[test]
fn ffmpeg_probe_captures_source_colour_metadata_and_conversion_record() {
    let fx = fixtures();

    // Rec.709 limited-range.
    let p = open_ffmpeg(&fx.p709_lim);
    let c = p.decoded_color();
    assert_eq!(
        c.source,
        SourceColorMetadata::from_raw_tags(
            Some("tv"),
            Some("bt709"),
            Some("bt709"),
            Some("bt709"),
        )
    );
    assert_eq!(c.source.raw.range.as_deref(), Some("tv"));
    assert_eq!(c.source.raw.matrix.as_deref(), Some("bt709"));
    assert_eq!(c.conversion.backend, ConversionBackend::FfmpegSwscale);
    assert!(c.conversion.yuv_to_rgb);
    assert_eq!(c.conversion.matrix, ConversionChoice::SourceTag(Matrix::Bt709));
    assert_eq!(c.conversion.range, ConversionChoice::SourceTag(Range::Limited));
    assert!(!c.conversion.transfer_applied);
    assert!(!c.conversion.primaries_converted);
    assert_eq!(
        c.color,
        ColorInfo {
            matrix: Matrix::Bt709,
            transfer: Transfer::Bt709,
            primaries: Primaries::Bt709,
            range: Range::Full,
        }
    );
    assert!(c.assumptions.none());

    // Rec.709 full-range.
    let c = open_ffmpeg(&fx.p709_full).decoded_color();
    assert_eq!(c.source.range, Tagged::Known(Range::Full));
    assert_eq!(c.conversion.range, ConversionChoice::SourceTag(Range::Full));
    assert_eq!(c.color.range, Range::Full);
    assert!(c.assumptions.none());

    // BT.601 (smpte170m tags).
    let c = open_ffmpeg(&fx.p601_lim).decoded_color();
    assert_eq!(c.source.matrix, Tagged::Known(Matrix::Bt601));
    assert_eq!(c.source.primaries, Tagged::Known(Primaries::Bt601_525));
    assert_eq!(c.conversion.matrix, ConversionChoice::SourceTag(Matrix::Bt601));
    assert_eq!(c.color.primaries, Primaries::Bt601_525);
    assert!(c.assumptions.none());

    // BT.2020 with BT.709 transfer.
    let c = open_ffmpeg(&fx.p2020_lim).decoded_color();
    assert_eq!(c.source.matrix, Tagged::Known(Matrix::Bt2020Ncl));
    assert_eq!(c.source.primaries, Tagged::Known(Primaries::Bt2020));
    assert_eq!(c.source.transfer, Tagged::Known(Transfer::Bt709));
    assert_eq!(c.conversion.matrix, ConversionChoice::SourceTag(Matrix::Bt2020Ncl));
    assert_eq!(c.color.primaries, Primaries::Bt2020);
    assert_eq!(c.color.transfer, Transfer::Bt709);
    assert!(c.assumptions.none());

    // BT.2020 + PQ: transfer metadata preserved, not applied, not tone-mapped.
    let c = open_ffmpeg(&fx.p2020_pq).decoded_color();
    assert_eq!(c.source.transfer, Tagged::Known(Transfer::Pq));
    assert_eq!(c.color.transfer, Transfer::Pq);
    assert_eq!(c.color.primaries, Primaries::Bt2020);
    assert!(!c.conversion.transfer_applied);
    assert!(c.assumptions.none());

    // BT.2020 + HLG.
    let c = open_ffmpeg(&fx.p2020_hlg).decoded_color();
    assert_eq!(c.source.transfer, Tagged::Known(Transfer::Hlg));
    assert_eq!(c.color.transfer, Transfer::Hlg);
    assert!(c.assumptions.none());

    // Unsupported transfer name preserved verbatim; fallback flagged.
    let c = open_ffmpeg(&fx.p_unsupported_trc).decoded_color();
    assert_eq!(c.source.transfer, Tagged::Unsupported("smpte428".to_string()));
    assert_eq!(c.source.raw.transfer.as_deref(), Some("smpte428"));
    assert_eq!(c.color.transfer, Transfer::Srgb);
    assert!(c.assumptions.transfer_assumed_srgb);
    assert!(!c.assumptions.primaries_assumed_rec709);
    assert_eq!(c.conversion.matrix, ConversionChoice::SourceTag(Matrix::Bt2020Ncl));

    // bt470bg: matrix and primaries supported, transfer unsupported.
    let c = open_ffmpeg(&fx.p_bt470bg).decoded_color();
    assert_eq!(c.source.matrix, Tagged::Known(Matrix::Bt601));
    assert_eq!(c.source.primaries, Tagged::Known(Primaries::Bt601_625));
    assert_eq!(c.source.transfer, Tagged::Unsupported("bt470bg".to_string()));
    assert_eq!(c.color.primaries, Primaries::Bt601_625);
    assert_eq!(c.color.transfer, Transfer::Srgb);
    assert!(c.assumptions.transfer_assumed_srgb);
    assert!(!c.assumptions.primaries_assumed_rec709);

    // Untagged AVI: ffprobe reports unknown for all four tags. Backend
    // default is recorded as BT.601 limited (measured), and the transfer /
    // primaries fallbacks are flagged rather than silent.
    let c = open_ffmpeg(&fx.p_untagged_avi).decoded_color();
    assert_eq!(c.source.range, Tagged::Unspecified);
    assert_eq!(c.source.matrix, Tagged::Unspecified);
    assert_eq!(c.source.transfer, Tagged::Unspecified);
    assert_eq!(c.source.primaries, Tagged::Unspecified);
    assert_eq!(c.conversion.matrix, ConversionChoice::BackendDefault(Matrix::Bt601));
    assert_eq!(c.conversion.range, ConversionChoice::BackendDefault(Range::Limited));
    assert_eq!(c.color, ColorInfo::SRGB_FULL);
    assert!(c.assumptions.transfer_assumed_srgb);
    assert!(c.assumptions.primaries_assumed_rec709);
    assert!(!c.assumptions.source_metadata_missing);
}

#[test]
fn streaming_provider_carries_the_same_colour_metadata_as_preview() {
    let fx = fixtures();
    for path in [&fx.p709_lim, &fx.p601_lim, &fx.p2020_pq, &fx.p_untagged_avi] {
        let preview = open_ffmpeg(path).decoded_color();
        let streaming = open_streaming(path).decoded_color();
        assert_eq!(
            streaming,
            preview,
            "streaming provider metadata differs for {}",
            path.display()
        );
    }
}

#[test]
fn image_provider_reports_explicit_still_assumptions() {
    let dir = &fixtures().dir;
    let path = dir.join("still.png");
    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]));
    img.save(&path).expect("write still fixture");
    let provider = ImageProvider::open(&path).expect("open still image");
    let meta = provider.decoded_color();
    assert_eq!(meta, DecodedColorMetadata::still_image());
    assert_eq!(meta.conversion.backend, ConversionBackend::StillImage);
    assert!(!meta.conversion.yuv_to_rgb);
    assert!(meta.assumptions.transfer_assumed_srgb);
    assert!(meta.assumptions.primaries_assumed_rec709);
    assert!(meta.assumptions.source_metadata_missing);
}

#[test]
fn image_provider_qualifies_integer_stills_for_fp16() {
    let dir = &fixtures().dir;
    let path8 = dir.join("still_8bit_fp16.png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
        .save(&path8)
        .expect("write 8-bit still");
    let p8 = ImageProvider::open(&path8).expect("open 8-bit still");
    assert_eq!(
        FrameProvider::canonical_source_bits(&p8),
        Some(8),
        "in-process 8-bit still must qualify for the FP16 profile"
    );

    // In-process 16-bit PNGs retain their original samples on the canonical path.
    let path16 = dir.join("still_16bit_fp16.png");
    let img16: image::ImageBuffer<image::Rgba<u16>, Vec<u16>> =
        image::ImageBuffer::from_pixel(2, 2, image::Rgba([1000u16, 2000, 3000, 65535]));
    img16.save(&path16).expect("write 16-bit still");
    let p16 = ImageProvider::open(&path16).expect("open 16-bit still");
    assert_eq!(
        FrameProvider::canonical_source_bits(&p16),
        Some(16),
        "16-bit still retains its qualified source precision"
    );
}

// ─── Actual conversion behaviour (pixels, not just metadata) ────────────────

#[test]
fn ffmpeg_decoded_pixels_match_the_declared_source_conversion() {
    let fx = fixtures();

    // Rec.709 limited: pixels follow BT.709 limited math, not BT.601 and not
    // full range.
    let p = open_ffmpeg(&fx.p709_lim);
    let frame = p.get_frame(0.0).expect("decode 709 limited frame");
    assert_eq!((frame.width, frame.height), (W, H));
    let px = pixel(&frame);
    assert_pixel_near(px, expected_rgb(Range::Limited, Matrix::Bt709), "709 limited");
    assert_pixel_far_from(px, expected_rgb(Range::Limited, Matrix::Bt601), "709 limited vs BT.601");
    assert_pixel_far_from(px, expected_rgb(Range::Full, Matrix::Bt709), "709 limited vs full range");
    let canonical = ner_decoder::video_frame_to_canonical_with_color(&frame, &p.decoded_color())
        .expect("canonical frame");
    assert_eq!(canonical.descriptor.color, p.decoded_color().color);
    // The provider's full record (source tags, backend conversion, assumptions)
    // travels on the canonical frame and survives conversion, while the
    // descriptor colour becomes the destination representation.
    assert_eq!(canonical.descriptor.source_color.as_ref(), Some(&p.decoded_color()));
    let working = canonical.to_working().expect("working conversion");
    assert!(working.descriptor.is_canonical_working());
    assert_eq!(working.descriptor.source_color.as_ref(), Some(&p.decoded_color()));

    // Rec.709 full range.
    let p = open_ffmpeg(&fx.p709_full);
    let px = pixel(&p.get_frame(0.0).expect("decode 709 full frame"));
    assert_pixel_near(px, expected_rgb(Range::Full, Matrix::Bt709), "709 full");
    assert_pixel_far_from(px, expected_rgb(Range::Limited, Matrix::Bt709), "709 full vs limited range");

    // BT.601 limited.
    let p = open_ffmpeg(&fx.p601_lim);
    let px = pixel(&p.get_frame(0.0).expect("decode 601 frame"));
    assert_pixel_near(px, expected_rgb(Range::Limited, Matrix::Bt601), "601 limited");
    assert_pixel_far_from(px, expected_rgb(Range::Limited, Matrix::Bt709), "601 limited vs BT.709");

    // BT.2020 limited.
    let p = open_ffmpeg(&fx.p2020_lim);
    let px_2020 = pixel(&p.get_frame(0.0).expect("decode 2020 frame"));
    assert_pixel_near(px_2020, expected_rgb(Range::Limited, Matrix::Bt2020Ncl), "2020 limited");
    assert_pixel_far_from(px_2020, expected_rgb(Range::Limited, Matrix::Bt709), "2020 limited vs BT.709");

    // PQ and HLG sources decode to the same RGB as the equivalent BT.2020
    // SDR source: the backend applies matrix and range only, never the
    // transfer function (so metadata says PQ/HLG, pixels stay untransformed).
    for (path, transfer, label) in [
        (&fx.p2020_pq, Transfer::Pq, "2020 PQ"),
        (&fx.p2020_hlg, Transfer::Hlg, "2020 HLG"),
    ] {
        let p = open_ffmpeg(path);
        assert_eq!(p.decoded_color().color.transfer, transfer);
        let px = pixel(&p.get_frame(0.0).unwrap_or_else(|e| panic!("decode {label}: {e:#}")));
        assert_pixel_near(px, expected_rgb(Range::Limited, Matrix::Bt2020Ncl), label);
        assert!(
            max_diff(px, px_2020) <= 1,
            "{label}: pixels {px:?} differ from SDR BT.2020 pixels {px_2020:?} — transfer was applied unexpectedly"
        );
    }

    // Unsupported transfer (smpte428) with supported BT.2020 matrix/range:
    // the matrix/range conversion still follows the supported tags.
    let p = open_ffmpeg(&fx.p_unsupported_trc);
    let px = pixel(&p.get_frame(0.0).expect("decode unsupported-tr transfer frame"));
    assert_pixel_near(px, expected_rgb(Range::Limited, Matrix::Bt2020Ncl), "smpte428 transfer");
    assert!(max_diff(px, px_2020) <= 1, "unsupported transfer changed the RGB conversion");

    // Untagged AVI: measured backend default is BT.601 limited; the
    // metadata records that as BackendDefault, not as a source tag.
    let p = open_ffmpeg(&fx.p_untagged_avi);
    let px = pixel(&p.get_frame(0.0).expect("decode untagged frame"));
    assert_pixel_near(px, expected_rgb(Range::Limited, Matrix::Bt601), "untagged default");
    assert_pixel_far_from(px, expected_rgb(Range::Limited, Matrix::Bt709), "untagged default vs BT.709");
}

// ─── FFmpeg / GStreamer agreement (opt-in) ──────────────────────────────────

fn gst_enabled() -> bool {
    std::env::var("OCTAVIUS_GSTREAMER_TEST")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn setup_gst_env() {
    let sdk = r"C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64";
    std::env::set_var("GST_PLUGIN_PATH", format!(r"{sdk}\lib\gstreamer-1.0"));
    std::env::set_var(
        "GST_PLUGIN_SCANNER_1_0",
        format!(r"{sdk}\libexec\gstreamer-1.0\gst-plugin-scanner.exe"),
    );
    let bin = format!(r"{sdk}\bin");
    let path = std::env::var("PATH").unwrap_or_default();
    if !path.contains(&bin) {
        std::env::set_var("PATH", format!("{bin};{path}"));
    }
}

fn gst_first_frame(provider: &GStreamerVideoProvider) -> VideoFrame {
    provider
        .get_frame(0.0)
        .expect("GStreamer provider produced no frame for t=0")
}

#[test]
fn gstreamer_agrees_with_ffmpeg_on_metadata_and_pixels() {
    if !gst_enabled() {
        return;
    }
    setup_gst_env();
    let fx = fixtures();

    let cases: [(&Path, [u8; 3], &str); 6] = [
        (&fx.p709_lim, expected_rgb(Range::Limited, Matrix::Bt709), "709 limited"),
        (&fx.p709_full, expected_rgb(Range::Full, Matrix::Bt709), "709 full"),
        (&fx.p601_lim, expected_rgb(Range::Limited, Matrix::Bt601), "601 limited"),
        (&fx.p2020_lim, expected_rgb(Range::Limited, Matrix::Bt2020Ncl), "2020 limited"),
        (&fx.p2020_pq, expected_rgb(Range::Limited, Matrix::Bt2020Ncl), "2020 PQ"),
        (&fx.p_untagged_avi, expected_rgb(Range::Limited, Matrix::Bt601), "untagged"),
    ];

    for (path, expected, label) in cases {
        let gst = GStreamerVideoProvider::open_blocking_with_timeout(path, Duration::from_secs(10))
            .unwrap_or_else(|e| panic!("open {} with GStreamer: {e:#}", path.display()));
        // 8-bit streams are delivered at native precision and qualify for FP16.
        assert_eq!(
            FrameProvider::canonical_source_bits(&gst),
            Some(8),
            "{label}: 8-bit GStreamer stream must qualify for FP16"
        );
        let ffmpeg = open_ffmpeg(path);

        let gst_meta = gst.decoded_color();
        let ff_meta = ffmpeg.decoded_color();
        assert_eq!(gst_meta.conversion.backend, ConversionBackend::GStreamerConvert, "{label}");
        assert_eq!(ff_meta.conversion.backend, ConversionBackend::FfmpegSwscale, "{label}");
        // Source tags, decoded ColorInfo, assumptions and conversion choices
        // agree between backends for equivalent supported inputs.
        assert_eq!(gst_meta.source, ff_meta.source, "{label}: source tags differ");
        assert_eq!(gst_meta.color, ff_meta.color, "{label}: decoded ColorInfo differs");
        assert_eq!(gst_meta.assumptions, ff_meta.assumptions, "{label}: assumptions differ");
        assert_eq!(gst_meta.conversion.matrix, ff_meta.conversion.matrix, "{label}: matrix choice differs");
        assert_eq!(gst_meta.conversion.range, ff_meta.conversion.range, "{label}: range choice differs");
        assert_eq!(gst_meta.conversion.yuv_to_rgb, ff_meta.conversion.yuv_to_rgb, "{label}");
        assert_eq!(
            gst_meta.conversion.transfer_applied,
            ff_meta.conversion.transfer_applied,
            "{label}"
        );
        assert_eq!(
            gst_meta.conversion.primaries_converted,
            ff_meta.conversion.primaries_converted,
            "{label}"
        );

        let gst_frame = gst_first_frame(&gst);
        let ff_frame = ffmpeg
            .get_frame(0.0)
            .unwrap_or_else(|e| panic!("FFmpeg decode {label}: {e:#}"));
        let gst_px = pixel(&gst_frame);
        let ff_px = pixel(&ff_frame);
        assert!(
            max_diff(gst_px, ff_px) <= 2,
            "{label}: GStreamer pixel {gst_px:?} and FFmpeg pixel {ff_px:?} disagree by more than 2"
        );
        assert_pixel_near(gst_px, expected, &format!("{label} (GStreamer)"));
        assert_pixel_near(ff_px, expected, &format!("{label} (FFmpeg)"));
    }
}

#[test]
fn gstreamer_delivers_high_bit_depth_canonical_for_fp16() {
    if !gst_enabled() {
        return;
    }
    setup_gst_env();
    let dir = std::env::temp_dir().join(format!("octavius_fp16_gst_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let raw = dir.join("gradient_10bit_gst.yuv");
    let encoded = dir.join("gradient_10bit_gst.mkv");
    let mut pixels = Vec::with_capacity((W * H * 3) as usize);
    for _y in 0..H {
        for x in 0..W {
            let luma = if x < W / 2 { 400u16 } else { 401u16 };
            pixels.extend_from_slice(&luma.to_le_bytes());
        }
    }
    for _ in 0..(W * H / 2) {
        pixels.extend_from_slice(&512u16.to_le_bytes());
    }
    std::fs::write(&raw, pixels).unwrap();
    run_ffmpeg(&[
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "yuv420p10le".into(),
        "-s".into(),
        format!("{W}x{H}"),
        "-r".into(),
        "25".into(),
        "-i".into(),
        raw.to_string_lossy().into_owned(),
        "-frames:v".into(),
        "1".into(),
        "-c:v".into(),
        "ffv1".into(),
        encoded.to_string_lossy().into_owned(),
    ]);
    let gst = GStreamerVideoProvider::open_blocking_with_timeout(&encoded, Duration::from_secs(10))
        .expect("open 10-bit file with GStreamer");
    // The provider now requests integer 16-bit RGBA for a >8-bit source and
    // declares the deliverable precision instead of rejecting it.
    assert_eq!(
        FrameProvider::canonical_source_bits(&gst),
        Some(10),
        "a 10-bit source must be declared, not silently downgraded"
    );
    let canonical = FrameProvider::get_canonical_frame(&gst, 0.0)
        .expect("10-bit GStreamer canonical fetch must deliver");
    // Genuine 16-bit storage: never an 8-bit transport frame presented as
    // qualified precision.
    assert_eq!(canonical.format(), ner_color::frame::PixelFormat::Rgba16);
    assert_eq!((canonical.width(), canonical.height()), (W, H));
    let _ = std::fs::remove_file(raw);
    let _ = std::fs::remove_file(encoded);
    let _ = std::fs::remove_dir(dir);
}
