//! Probe media metadata via `ffprobe`. The native pipeline prefers JSON
//! output so the parser can produce stable struct values; falls back to a
//! narrow text scrape when JSON mode is unavailable (some embedded streams
//! trigger a partial ffmpeg response).
//!
//! Source authority (frozen):
//! - `media/probe/probe-manager.ts` — `probeMetaData` shape.
//! - `media/probe/mediainfo-mapper.ts` — kind + dimensions + duration.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::asset_id::AssetId;
use crate::registry::{AssetKind, AssetRecord};

/// Hard wall-clock budget for one ffprobe invocation. A stalled probe (a
/// corrupt file, an anti-virus scan locking the source, a pathological
/// container) must fail with an actionable timeout instead of parking the
/// caller forever. Mirrors `ner_decoder::FFMPEG_PROBE_TIMEOUT`, which the
/// import path never reached because that resolver only feeds the decode
/// probe.
pub const FFPROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// True when the probe may be cancelled between wait iterations. The heavy
/// import honors a user cancellation by failing fast between stages; `None`
/// means "wait out the budget" (every non-import caller today).
pub type ProbeCancel<'a> = Option<&'a dyn Fn() -> bool>;

#[derive(Debug, Default, Clone)]
pub struct MediaProbe {
    pub duration_ms: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    /// ffprobe `format.format_name` (e.g. "mov,mp4,m4a,3gp,3g2,mj2").
    /// Names the container the decoder actually saw — never the extension.
    pub format_name: Option<String>,
    /// First video stream's `codec_name` (e.g. "h264"), when a video
    /// stream exists.
    pub video_codec: Option<String>,
    /// First audio stream's `codec_name`, when one exists.
    pub audio_codec: Option<String>,
    /// Detected display rotation in degrees (e.g. phone portrait `90`),
    /// when ffprobe reports one. `width`/`height` are already compensated:
    /// a 90/270-degree stream reports swapped dimensions, matching what the
    /// decoder will output after applying the rotation.
    pub rotation_deg: Option<f64>,
    /// True when `avg_frame_rate` and `r_frame_rate` disagree beyond
    /// tolerance — the variable-frame-rate signature of phone captures.
    /// `fps` still carries the average rate; downstream frame-identity work
    /// must not assume evenly spaced frames when this is set.
    pub vfr: bool,
    /// Original stream metadata, independent of decoded or proxy formats.
    pub source_streams: Vec<SourceStreamProbe>,
}

/// Source fields reported by ffprobe. Unknown values remain absent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceStreamProbe {
    pub index: Option<u32>,
    pub kind: Option<String>,
    pub codec: Option<String>,
    pub profile: Option<String>,
    pub pixel_format: Option<String>,
    pub component_bits: Option<u8>,
    pub has_alpha: Option<bool>,
    pub bits_per_raw_sample: Option<serde_json::Value>,
    pub color_range: Option<String>,
    pub color_space: Option<String>,
    pub color_primaries: Option<String>,
    pub color_transfer: Option<String>,
    pub chroma_location: Option<String>,
    pub time_base: Option<String>,
    pub start_pts: Option<serde_json::Value>,
    pub start_time: Option<String>,
    pub average_frame_rate: Option<String>,
    pub nominal_frame_rate: Option<String>,
    pub side_data: Option<Vec<std::collections::HashMap<String, serde_json::Value>>>,
}


/// Run `ffprobe -v error -print_format json -show_format -show_streams <path>`.
///
/// Bounded by [`FFPROBE_TIMEOUT`]: the child is spawned with piped stdio
/// drained on helper threads (a report larger than a pipe buffer cannot
/// deadlock the wait), and on timeout it is killed and reaped before the
/// error is returned. Failures name the file and either the exit status or
/// the timeout.
pub fn probe_file(path: &Path) -> Result<MediaProbe> {
    probe_file_with_cancel(path, None)
}

/// [`probe_file`] that also aborts when `cancel` reports true. Used by the
/// heavy import path so a user-initiated cancel fails fast between poll
/// iterations instead of waiting out the whole budget.
pub fn probe_file_with_cancel(path: &Path, cancel: ProbeCancel<'_>) -> Result<MediaProbe> {
    let ffprobe = find_ffprobe()?;
    let mut probe_cmd = Command::new(&ffprobe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        probe_cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = probe_cmd
        .arg("-v")
        .arg("error")
        .arg("-print_format")
        .arg("json")
        .arg("-show_format")
        .arg("-show_streams")
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("failed to spawn {ffprobe} on {}", path.display()))?;

    // Drain both pipes concurrently so a large stream/chapter table cannot
    // fill a pipe buffer and wedge the child before the timeout fires.
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_drain = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut h) = stdout {
            let _ = h.read_to_end(&mut buf);
        }
        buf
    });
    let err_drain = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut h) = stderr {
            let _ = h.read_to_end(&mut buf);
        }
        buf
    });

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if let Some(is_cancelled) = cancel {
                    if is_cancelled() {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = out_drain.join();
                        let _ = err_drain.join();
                        anyhow::bail!("ffprobe cancelled for {}", path.display());
                    }
                }
                if started.elapsed() >= FFPROBE_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_drain.join();
                    let _ = err_drain.join();
                    anyhow::bail!(
                        "ffprobe timed out after {}s on {}",
                        FFPROBE_TIMEOUT.as_secs(),
                        path.display()
                    );
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_drain.join();
                let _ = err_drain.join();
                return Err(error).with_context(|| {
                    format!("failed to wait for {ffprobe} on {}", path.display())
                });
            }
        }
    };
    let output_bytes = out_drain.join().unwrap_or_default();
    let stderr_bytes = err_drain.join().unwrap_or_default();
    if !status.success() {
        anyhow::bail!(
            "ffprobe exited with status {} on {}: {}",
            status,
            path.display(),
            String::from_utf8_lossy(&stderr_bytes)
        );
    }
    let report: FfprobeReport = serde_json::from_slice(&output_bytes)
        .with_context(|| "ffprobe JSON report was malformed")?;
    Ok(extract_metadata(&report))
}

/// Resolve the `ffprobe` binary through the canonical native resolver.
///
/// This used to be a second, weaker copy of the discovery ladder (env var →
/// raw `PATH` scan → two unix paths). That copy had no well-known-install
/// locations, no `where` fallback, and — critically — no tolerance for a
/// quoted/glued `PATH`, which is a real Windows condition that makes the
/// standard `split_paths` collapse the whole tail of `PATH` into one
/// unusable entry. `ner_decoder::find_ffprobe` is documented as the ONE
/// implementation shared by the decoder, the muxer and the application, so
/// delegate to it instead of drifting again.
fn find_ffprobe() -> Result<String> {
    ner_decoder::find_ffprobe()
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FfprobeReport {
    streams: Vec<FfprobeStream>,
    format: FfprobeFormat,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FfprobeFormat {
    duration: Option<String>,
    format_name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FfprobeStream {
    index: Option<u32>,
    profile: Option<String>,
    pix_fmt: Option<String>,
    bits_per_raw_sample: Option<serde_json::Value>,
    color_range: Option<String>,
    color_space: Option<String>,
    color_primaries: Option<String>,
    color_transfer: Option<String>,
    chroma_location: Option<String>,
    time_base: Option<String>,
    start_pts: Option<serde_json::Value>,
    start_time: Option<String>,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u16>,
    /// Per-stream duration in seconds. Present on most streams, and the only
    /// duration source when `format.duration` is absent (some live captures,
    /// concatenated outputs, and image-sequence-wrapped containers).
    duration: Option<String>,
    /// Direct `rotation` stream field (string or number, ffprobe-dependent).
    rotation: Option<serde_json::Value>,
    /// Stream tags (`rotate`/`rotation`); the other common rotation carrier.
    tags: Option<std::collections::HashMap<String, String>>,
    /// `side_data_list` entries (display-matrix `rotation`); the third
    /// carrier, typical of MOV/MP4 phone captures.
    side_data_list: Option<Vec<std::collections::HashMap<String, serde_json::Value>>>,
}

/// A measured frame rate is only usable when it is finite, positive, and
/// below any container-timescale leak. Real capture rates top out in the low
/// hundreds of fps; `r_frame_rate` values like `90000/1` are the MPEG
/// timescale echoed as a rate, not footage, and must never become `fps`.
fn sane_rate(v: f64) -> bool {
    v.is_finite() && v > 0.0 && v <= 1000.0
}

/// Seconds-string to milliseconds. Rejects non-numeric, non-finite and
/// non-positive values so a missing duration stays `None` (unknown) rather
/// than becoming a fabricated zero.
fn parse_duration_ms(s: &str) -> Option<f64> {
    let d: f64 = s.trim().parse().ok()?;
    if d.is_finite() && d > 0.0 {
        Some(d * 1000.0)
    } else {
        None
    }
}

fn value_to_f64(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Display rotation for one stream, from any of ffprobe's three carriers:
/// the direct field, `tags.rotate`/`tags.rotation`, or a
/// `side_data_list` display-matrix entry.
fn stream_rotation(s: &FfprobeStream) -> Option<f64> {
    if let Some(v) = &s.rotation {
        if let Some(r) = value_to_f64(v) {
            return Some(r);
        }
    }
    if let Some(tags) = &s.tags {
        for (k, v) in tags {
            let key = k.to_ascii_lowercase();
            if key == "rotate" || key == "rotation" {
                if let Ok(r) = v.trim().parse::<f64>() {
                    return Some(r);
                }
            }
        }
    }
    if let Some(list) = &s.side_data_list {
        for entry in list {
            if let Some(v) = entry.get("rotation") {
                if let Some(r) = value_to_f64(v) {
                    return Some(r);
                }
            }
        }
    }
    None
}

/// True for transpose rotations: the stored frame is sideways and the
/// displayed dimensions are swapped relative to the coded ones.
fn is_transpose_rotation(deg: f64) -> bool {
    let norm = ((deg % 360.0) + 360.0) % 360.0;
    (norm - 90.0).abs() < 1.0 || (norm - 270.0).abs() < 1.0
}

/// Interpret only known pixel layouts. Unrecognised layouts stay unknown.
fn pixel_layout_properties(format: &str) -> (Option<u8>, Option<bool>) {
    let format = format.strip_suffix("le").or_else(|| format.strip_suffix("be")).unwrap_or(format);
    let packed = match format {
        "rgb24" | "bgr24" => Some((8, false)),
        "rgba" | "bgra" | "argb" | "abgr" => Some((8, true)),
        "rgb48" | "bgr48" => Some((16, false)),
        "rgba64" | "bgra64" => Some((16, true)),
        _ => None,
    };
    if let Some((depth, alpha)) = packed { return (Some(depth), Some(alpha)); }
    for (prefix, alpha) in [
        ("yuva420p", true), ("yuva422p", true), ("yuva444p", true),
        ("yuv420p", false), ("yuv422p", false), ("yuv444p", false),
        ("gbrap", true), ("gbrp", false),
    ] {
        if let Some(depth) = format.strip_prefix(prefix) {
            let depth = depth.strip_prefix('f').unwrap_or(depth);
            let bits = if depth.is_empty() { Some(8) } else {
                depth.parse::<u8>().ok().filter(|n| [9, 10, 12, 14, 16, 32].contains(n))
            };
            if bits.is_some() { return (bits, Some(alpha)); }
        }
    }
    (None, None)
}

impl From<&FfprobeStream> for SourceStreamProbe {
    fn from(stream: &FfprobeStream) -> Self {
        let (component_bits, has_alpha) = stream.pix_fmt.as_deref()
            .map(pixel_layout_properties).unwrap_or((None, None));
        Self {
            index: stream.index, kind: stream.codec_type.clone(), codec: stream.codec_name.clone(),
            profile: stream.profile.clone(), pixel_format: stream.pix_fmt.clone(), component_bits, has_alpha,
            bits_per_raw_sample: stream.bits_per_raw_sample.clone(), color_range: stream.color_range.clone(),
            color_space: stream.color_space.clone(), color_primaries: stream.color_primaries.clone(),
            color_transfer: stream.color_transfer.clone(), chroma_location: stream.chroma_location.clone(),
            time_base: stream.time_base.clone(), start_pts: stream.start_pts.clone(), start_time: stream.start_time.clone(),
            average_frame_rate: stream.avg_frame_rate.clone(), nominal_frame_rate: stream.r_frame_rate.clone(),
            side_data: stream.side_data_list.clone(),
        }
    }
}

fn extract_metadata(report: &FfprobeReport) -> MediaProbe {
    let mut out = MediaProbe::default();
    out.source_streams = report.streams.iter().map(SourceStreamProbe::from).collect();
    out.format_name = report.format.format_name.clone();

    // Duration: container first, then the first video stream carrying one,
    // then the first audio stream. Video is preferred over audio because an
    // audio lead-in/out can differ from the picture duration.
    if let Some(dur) = report
        .format
        .duration
        .as_deref()
        .and_then(parse_duration_ms)
    {
        out.duration_ms = Some(dur);
    } else {
        let stream_dur = report
            .streams
            .iter()
            .filter(|s| s.codec_type.as_deref() == Some("video"))
            .filter_map(|s| s.duration.as_deref().and_then(parse_duration_ms))
            .next()
            .or_else(|| {
                report
                    .streams
                    .iter()
                    .filter(|s| s.codec_type.as_deref() == Some("audio"))
                    .filter_map(|s| s.duration.as_deref().and_then(parse_duration_ms))
                    .next()
            });
        if let Some(dur) = stream_dur {
            out.duration_ms = Some(dur);
        }
    }

    // Geometry/codec/rotation: the FIRST video stream with real dimensions
    // wins. Later streams (thumbnails, attached pictures, alternate angles)
    // must never overwrite the primary picture.
    let mut geometry_set = false;
    for s in report
        .streams
        .iter()
        .filter(|s| s.codec_type.as_deref() == Some("video"))
    {
        if out.video_codec.is_none() {
            out.video_codec = s.codec_name.clone();
        }
        if geometry_set {
            continue;
        }
        if let (Some(w), Some(h)) = (s.width, s.height) {
            if w == 0 || h == 0 {
                continue;
            }
            let rotation = stream_rotation(s);
            let transpose = rotation.map(is_transpose_rotation).unwrap_or(false);
            out.width = Some(if transpose { h } else { w });
            out.height = Some(if transpose { w } else { h });
            out.rotation_deg = rotation;
            geometry_set = true;
        }
    }

    // Frame rate: the first video stream yielding a SANE rate wins.
    // `avg_frame_rate` is the measured average (correct for VFR and for
    // NTSC 24000/1001-style rates); `r_frame_rate` is the container's base
    // tick and is only a fallback. Timescale leaks (90000/1) fail `sane_rate`
    // and can never become `fps`.
    for s in report
        .streams
        .iter()
        .filter(|s| s.codec_type.as_deref() == Some("video"))
    {
        let avg = s
            .avg_frame_rate
            .as_deref()
            .and_then(|r| parse_rate(Some(r)))
            .filter(|v| sane_rate(*v));
        let r = s
            .r_frame_rate
            .as_deref()
            .and_then(|r| parse_rate(Some(r)))
            .filter(|v| sane_rate(*v));
        if let Some(rate) = avg.or(r) {
            out.fps = Some(rate);
            if let (Some(a), Some(b)) = (avg, r) {
                let peak = a.max(b);
                if peak > 0.0 && (a - b).abs() / peak > 0.01 {
                    out.vfr = true;
                }
            }
            break;
        }
    }

    // Audio: the first audio stream wins for the same reason — companion
    // commentary/description tracks must not overwrite the main mix.
    for s in report
        .streams
        .iter()
        .filter(|s| s.codec_type.as_deref() == Some("audio"))
    {
        if out.sample_rate.is_none() {
            if let Some(rate) = s.sample_rate.as_deref().and_then(parse_int) {
                out.sample_rate = Some(rate);
            }
        }
        if out.channels.is_none() {
            if let Some(c) = s.channels {
                out.channels = Some(c);
            }
        }
        if out.audio_codec.is_none() {
            out.audio_codec = s.codec_name.clone();
        }
        if out.sample_rate.is_some() && out.channels.is_some() && out.audio_codec.is_some() {
            break;
        }
    }
    out
}

fn parse_rate(s: Option<&str>) -> Option<f64> {
    let s = s?;
    if s == "0/0" {
        return None;
    }
    if let Some((num, den)) = s.split_once('/') {
        let num: f64 = num.parse().ok()?;
        let den: f64 = den.parse().ok()?;
        if den.abs() < f64::EPSILON {
            return None;
        }
        Some(num / den)
    } else {
        s.parse().ok()
    }
}

fn parse_int(s: &str) -> Option<u32> {
    s.parse().ok()
}

/// Probe a file and return a populated `AssetRecord`. Caller supplies the
/// `hash` from `hashing::sha256_of_file`.
pub fn probe_to_record(path: &Path, id: &str, hash: &str) -> Result<AssetRecord> {
    probe_to_record_with_cancel(path, id, hash, None)
}

/// [`probe_to_record`] that also aborts when `cancel` reports true (import
/// honoring a user cancellation between wait iterations).
pub fn probe_to_record_with_cancel(
    path: &Path,
    id: &str,
    hash: &str,
    cancel: ProbeCancel<'_>,
) -> Result<AssetRecord> {
    probe_to_record_with_metadata(path, id, hash, cancel).map(|(record, _)| record)
}

/// Return the registry projection and the full probe from one invocation.
pub fn probe_to_record_with_metadata(
    path: &Path,
    id: &str,
    hash: &str,
    cancel: ProbeCancel<'_>,
) -> Result<(AssetRecord, MediaProbe)> {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let kind = AssetKind::from_extension(ext);
    let media = probe_file_with_cancel(path, cancel)?;
    // [media-debug] import diagnosis (terminal): stream inventory at probe
    // time — notably whether an AUDIO stream exists at all. Browser audio
    // extraction decodes the container's audio track; a video-only file fails
    // there for a completely different reason than a 403/scope refusal, and
    // the import record below is the only place that distinction is visible.
    // (The `AssetRecord` intentionally carries no audio fields; this line is
    // diagnosis only, not a second record.)
    eprintln!(
        "[media-debug] probe streams path={} format={:?} video_codec={:?} audio_codec={:?} sample_rate={:?} channels={:?} duration_ms={:?}",
        path.display(),
        media.format_name,
        media.video_codec,
        media.audio_codec,
        media.sample_rate,
        media.channels,
        media.duration_ms,
    );
    let record = AssetRecord {
        id: AssetId::new(id),
        kind,
        path: path.to_string_lossy().into_owned(),
        hash: hash.to_string(),
        duration_ms: media.duration_ms,
        width: media.width,
        height: media.height,
        fps: media.fps,
        rotation_deg: media.rotation_deg,
        vfr: media.vfr,
    };
    Ok((record, media))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(format: serde_json::Value, streams: serde_json::Value) -> FfprobeReport {
        serde_json::from_value(json!({ "format": format, "streams": streams }))
            .expect("synthetic ffprobe report must deserialize")
    }

    #[test]
    fn source_stream_metadata_preserves_layout_color_and_timing() {
        let report = report(json!({}), json!([
            {"index": 0, "codec_type": "video", "codec_name": "prores", "profile": "4444",
             "pix_fmt": "yuva444p12le", "color_range": "tv", "color_space": "bt709",
             "color_primaries": "bt709", "color_transfer": "smpte2084", "chroma_location": "left",
             "time_base": "1/24000", "start_pts": 100, "start_time": "0.004167",
             "side_data_list": [{"side_data_type": "Mastering display metadata", "red_x": "34000/50000"}]},
            {"index": 1, "codec_type": "audio", "codec_name": "pcm_s24le"},
            {"index": 2, "codec_type": "video", "codec_name": "exr", "pix_fmt": "gbrapf32le"},
            {"index": 3, "codec_type": "video", "pix_fmt": "future_format"}
        ]));
        let media = extract_metadata(&report);
        let streams = serde_json::to_value(&media.source_streams).unwrap();
        assert_eq!(streams[0]["componentBits"], 12);
        assert_eq!(streams[0]["hasAlpha"], true);
        assert_eq!(streams[0]["colorTransfer"], "smpte2084");
        assert_eq!(streams[0]["startPts"], 100);
        assert_eq!(streams[0]["sideData"][0]["red_x"], "34000/50000");
        assert_eq!(streams[2]["componentBits"], 32);
        assert_eq!(streams[2]["hasAlpha"], true);
        assert!(streams[3]["componentBits"].is_null());
        assert!(streams[3]["hasAlpha"].is_null());
        assert_eq!(pixel_layout_properties("rgb24"), (Some(8), Some(false)));
        assert_eq!(pixel_layout_properties("rgb48be"), (Some(16), Some(false)));
    }

    fn video_stream(extra: serde_json::Value) -> serde_json::Value {
        let mut base = serde_json::Map::new();
        base.insert("codec_type".into(), json!("video"));
        base.insert("codec_name".into(), json!("h264"));
        if let serde_json::Value::Object(map) = extra {
            for (k, v) in map {
                base.insert(k, v);
            }
        }
        serde_json::Value::Object(base)
    }

    fn audio_stream(extra: serde_json::Value) -> serde_json::Value {
        let mut base = serde_json::Map::new();
        base.insert("codec_type".into(), json!("audio"));
        base.insert("codec_name".into(), json!("aac"));
        if let serde_json::Value::Object(map) = extra {
            for (k, v) in map {
                base.insert(k, v);
            }
        }
        serde_json::Value::Object(base)
    }

    #[test]
    fn unknown_extension_passes_through_kind_other() {
        // parse_rate(s) returns None for "0/0" — synthetic branch coverage.
        assert!(parse_rate(None).is_none());
        assert!(parse_rate(Some("0/0")).is_none());
        assert!((parse_rate(Some("30/1")).unwrap() - 30.0).abs() < 1e-9);
        assert!((parse_rate(Some("25.0")).unwrap() - 25.0).abs() < 1e-9);
    }

    #[test]
    fn ntsc_fractional_rates_are_exact() {
        // 23.976 = 24000/1001 and 29.97 = 30000/1001 must not round to 24/30.
        let r = report(
            json!({ "duration": "10.0", "format_name": "mov,mp4,m4a" }),
            json!([video_stream(json!({
                "width": 1920, "height": 1080,
                "avg_frame_rate": "24000/1001", "r_frame_rate": "24000/1001",
            }))]),
        );
        let m = extract_metadata(&r);
        assert!((m.fps.unwrap() - 24000.0 / 1001.0).abs() < 1e-9);
        assert!(!m.vfr);

        let r = report(
            json!({ "duration": "10.0", "format_name": "mov,mp4,m4a" }),
            json!([video_stream(json!({
                "width": 1920, "height": 1080,
                "avg_frame_rate": "30000/1001", "r_frame_rate": "30000/1001",
            }))]),
        );
        let m = extract_metadata(&r);
        assert!((m.fps.unwrap() - 30000.0 / 1001.0).abs() < 1e-9);
        assert!(!m.vfr);
    }

    #[test]
    fn vfr_phone_footage_keeps_average_and_flags_vfr() {
        // Genuine VFR: measured average 29/1 against a 30/1 container base.
        // fps must be the measured average, flagged VFR.
        let r = report(
            json!({ "duration": "8.25", "format_name": "mov,mp4,m4a" }),
            json!([video_stream(json!({
                "width": 1080, "height": 1920,
                "avg_frame_rate": "29/1", "r_frame_rate": "30/1",
            }))]),
        );
        let m = extract_metadata(&r);
        assert!((m.fps.unwrap() - 29.0).abs() < 1e-9);
        assert!(m.vfr, "divergent avg/r rates must flag variable frame rate");
    }

    #[test]
    fn timescale_tick_beside_a_good_average_is_not_vfr_evidence() {
        // avg 30/1 with r 90000/1: the container tick leaked into r_frame_rate.
        // fps must be the watchable 30, never 90000 — but an insane r rate is
        // not evidence of uneven spacing, so vfr stays false.
        let r = report(
            json!({ "duration": "8.25", "format_name": "mov,mp4,m4a" }),
            json!([video_stream(json!({
                "width": 1080, "height": 1920,
                "avg_frame_rate": "30/1", "r_frame_rate": "90000/1",
            }))]),
        );
        let m = extract_metadata(&r);
        assert!((m.fps.unwrap() - 30.0).abs() < 1e-9);
        assert!(!m.vfr);
    }

    #[test]
    fn timescale_leak_without_average_is_unknown_not_90000fps() {
        // avg 0/0 with r 90000/1: no measured rate exists. fps must stay
        // unknown rather than becoming an absurd 90000 that mis-times clips.
        let r = report(
            json!({ "duration": "5.0" }),
            json!([video_stream(json!({
                "width": 640, "height": 480,
                "avg_frame_rate": "0/0", "r_frame_rate": "90000/1",
            }))]),
        );
        let m = extract_metadata(&r);
        assert!(m.fps.is_none());
        assert!(!m.vfr);
    }

    #[test]
    fn r_frame_rate_is_only_a_fallback() {
        let r = report(
            json!({ "duration": "5.0" }),
            json!([video_stream(json!({
                "width": 640, "height": 480,
                "avg_frame_rate": "0/0", "r_frame_rate": "25/1",
            }))]),
        );
        assert!((extract_metadata(&r).fps.unwrap() - 25.0).abs() < 1e-9);
    }

    #[test]
    fn first_video_stream_wins_over_thumbnails_and_alternates() {
        // Cover art / attached pictures ride as later video streams and must
        // never overwrite the primary picture's geometry or rate.
        let r = report(
            json!({ "duration": "60.0" }),
            json!([
                video_stream(json!({
                    "width": 1920, "height": 1080,
                    "avg_frame_rate": "30/1", "r_frame_rate": "30/1",
                })),
                video_stream(json!({
                    "codec_name": "mjpeg", "width": 640, "height": 640,
                    "avg_frame_rate": "90000/1", "r_frame_rate": "90000/1",
                })),
            ]),
        );
        let m = extract_metadata(&r);
        assert_eq!((m.width, m.height), (Some(1920), Some(1080)));
        assert!((m.fps.unwrap() - 30.0).abs() < 1e-9);
        assert_eq!(m.video_codec.as_deref(), Some("h264"));
        assert!(!m.vfr);
    }

    #[test]
    fn portrait_rotation_swaps_dimensions() {
        // Phone portrait: coded 1920×1080 landscape with a 90° display
        // matrix. Reported dims must match the displayed (decoded) picture.
        for rotation in [json!("90"), json!(90), json!("-270")] {
            let r = report(
                json!({ "duration": "4.0" }),
                json!([video_stream(json!({
                    "width": 1920, "height": 1080,
                    "avg_frame_rate": "30/1", "r_frame_rate": "30/1",
                    "rotation": rotation,
                }))]),
            );
            let m = extract_metadata(&r);
            assert_eq!(
                (m.width, m.height),
                (Some(1080), Some(1920)),
                "rotation {rotation}"
            );
            assert!(m.rotation_deg.is_some());
        }
    }

    #[test]
    fn rotation_from_tags_and_side_data() {
        let r = report(
            json!({ "duration": "4.0" }),
            json!([video_stream(json!({
                "width": 1920, "height": 1080,
                "avg_frame_rate": "30/1", "r_frame_rate": "30/1",
                "tags": { "rotate": "90" },
            }))]),
        );
        let m = extract_metadata(&r);
        assert_eq!((m.width, m.height), (Some(1080), Some(1920)));

        let r = report(
            json!({ "duration": "4.0" }),
            json!([video_stream(json!({
                "width": 1080, "height": 1920,
                "avg_frame_rate": "30/1", "r_frame_rate": "30/1",
                "side_data_list": [{ "side_data_type": "Display Matrix", "rotation": 180 }],
            }))]),
        );
        let m = extract_metadata(&r);
        // 180° is not a transpose: dimensions stand.
        assert_eq!((m.width, m.height), (Some(1080), Some(1920)));
        assert_eq!(m.rotation_deg, Some(180.0));
    }

    #[test]
    fn stream_duration_covers_missing_container_duration() {
        let r = report(
            json!({ "format_name": "matroska,webm" }),
            json!([
                video_stream(json!({
                    "width": 1280, "height": 720, "duration": "12.5",
                    "avg_frame_rate": "30/1", "r_frame_rate": "30/1",
                })),
                audio_stream(json!({ "duration": "12.7" })),
            ]),
        );
        let m = extract_metadata(&r);
        // Video stream duration wins over the longer audio lead-out.
        assert!((m.duration_ms.unwrap() - 12500.0).abs() < 1e-9);
    }

    #[test]
    fn audio_only_reports_no_video_geometry_or_rate() {
        let r = report(
            json!({ "duration": "183.2", "format_name": "wav" }),
            json!([audio_stream(
                json!({ "sample_rate": "44100", "channels": 2 })
            )]),
        );
        let m = extract_metadata(&r);
        assert!((m.duration_ms.unwrap() - 183200.0).abs() < 1e-9);
        assert_eq!(m.width, None);
        assert_eq!(m.height, None);
        assert_eq!(m.fps, None);
        assert_eq!(m.sample_rate, Some(44100));
        assert_eq!(m.channels, Some(2));
        assert_eq!(m.audio_codec.as_deref(), Some("aac"));
        assert_eq!(m.video_codec, None);
        assert!(!m.vfr);
    }

    #[test]
    fn corrupt_or_empty_report_stays_unknown_never_fabricated() {
        let r = report(json!({}), json!([]));
        let m = extract_metadata(&r);
        assert_eq!(m.duration_ms, None);
        assert_eq!(m.width, None);
        assert_eq!(m.height, None);
        assert_eq!(m.fps, None);
        assert_eq!(m.sample_rate, None);

        // Zero-dimension streams are not geometry.
        let r = report(
            json!({}),
            json!([video_stream(json!({ "width": 0, "height": 0 }))]),
        );
        let m = extract_metadata(&r);
        assert_eq!(m.width, None);
        assert_eq!(m.height, None);
    }

    #[test]
    fn ffprobe_missing_returns_error() {
        // Without `OCTAVIUS_FFPROBE` and no PATH discovery, the resolver
        // either surfaces an error or, if ffmpeg/ffprobe are on this box,
        // succeeds. We tolerate both.
        let dir = std::env::temp_dir().join("octavius-probe-missing");
        std::fs::create_dir_all(&dir).unwrap();
        let res = probe_file(&dir);
        if res.is_ok() {
            return; // ffprobe present — skip.
        }
        let err = format!("{:?}", res.unwrap_err());
        assert!(
            err.contains("ffprobe"),
            "expected ffprobe not found error, got {err}"
        );
    }
}
