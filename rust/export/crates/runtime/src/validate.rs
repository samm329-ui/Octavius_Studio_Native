//! Post-mux output validation: prove a reported success is a usable file.
//!
//! The pipeline muxes to a TEMPORARY sibling first, reopens it with the same
//! native decoding components the preview uses, and only then promotes it to
//! the requested path. A validation failure removes the temp file, preserves
//! any previous output untouched, and fails loudly — the file the user keeps
//! must contain the expected picture and sound, not just a valid container.
//!
//! What is checked:
//! - the container opens and reports a decodable video stream with the
//!   expected dimensions and a named codec;
//! - at least one frame decodes to non-empty pixels of those dimensions;
//! - when the job mixed audio, an audio stream is present;
//! - container duration and probed frame count match the requested timeline
//!   within two frame durations (audio additionally allows codec
//!   priming/padding slack), so a truncated file is never published.
//!
//! Reuses `ner_decoder` (ffprobe discovery, provider decode). No new engine.

use std::path::{Path, PathBuf};

use crate::error::{ExportError, MuxError};

/// What the finished file must contain (S6 / D-15).
#[derive(Default)]
pub(crate) struct ExportExpectation {
    pub width: u32,
    pub height: u32,
    /// Exact frame rate (EA-02).
    pub fps_num: u32,
    pub fps_den: u32,
    /// Timeline length in ms the job rendered.
    pub total_ms: f64,
    /// Number of frames the job actually rendered.
    pub expected_frames: u64,
    /// True when the job mixed a non-empty audio track.
    pub expect_audio: bool,
    /// Optional expected video codec name (e.g. "h264", "hevc", "prores").
    pub expected_video_codec: Option<String>,
    /// Optional S6 reference frame (RGBA8) for content comparison at mid-timeline.
    pub expected_frame_rgba: Option<Vec<u8>>,
    /// Maximum allowed mean-absolute-error per channel [0..255] against `expected_frame_rgba`.
    pub max_channel_mae: f64,
}

/// Temp sibling of the final path: same directory (so promotion is an atomic
/// same-filesystem rename), unique per job (no cross-job collisions), and
/// unmistakable in the output dir (never mistaken for a finished export).
pub(crate) fn temp_output_path(final_path: &Path, job_id: &str) -> PathBuf {
    temp_output_path_with_ext(final_path, job_id, "mp4")
}

/// Same atomic-sibling contract, with the extension from the selected
/// container. The old `.tmp.mp4` name is kept for legacy callers only.
pub(crate) fn temp_output_path_with_ext(final_path: &Path, job_id: &str, ext: &str) -> PathBuf {
    let file_name = final_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "export.mp4".to_string());
    let parent = final_path.parent().unwrap_or_else(|| Path::new("."));
    let ext = if ext.is_empty() { "bin" } else { ext };
    parent.join(format!(".{file_name}.part-{job_id}.tmp.{ext}"))
}

/// Remove a temp file best-effort. Failure to clean is never itself an error.
fn remove_temp(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// Pipeline-visible temp cleanup (mux/cancel/error legs).
pub(crate) fn discard_temp(path: &Path) {
    remove_temp(path);
}

/// Reopen `path` and verify it is a usable export. On ANY failure the temp
/// file is removed and a loud `Mux::Validation` error is returned — the
/// caller must leave the previous final output untouched.
pub(crate) async fn validate_export_output(
    path: &Path,
    exp: &ExportExpectation,
) -> Result<(), ExportError> {
    let fail = |reason: String| -> ExportError {
        remove_temp(path);
        ExportError::Mux(MuxError::Validation(format!(
            "{} (temp output removed, previous output preserved)",
            reason
        )))
    };

    let meta = std::fs::metadata(path)
        .map_err(|_| fail(format!("validated file missing: {}", path.display())))?;
    if meta.len() <= 1000 {
        return Err(fail(format!(
            "validated file too small to be usable ({} bytes): {}",
            meta.len(),
            path.display()
        )));
    }

    let probe = probe_container(path).map_err(fail)?;
    if !probe.has_video {
        return Err(fail(format!(
            "no decodable video stream in {}",
            path.display()
        )));
    }
    if probe.video_width != exp.width || probe.video_height != exp.height {
        return Err(fail(format!(
            "video dimensions {}x{} do not match requested {}x{}",
            probe.video_width, probe.video_height, exp.width, exp.height
        )));
    }
    if exp.expect_audio && !probe.has_audio {
        return Err(fail(format!(
            "job mixed audio but {} has no audio stream",
            path.display()
        )));
    }
    if probe.video_codec.as_deref().unwrap_or("").is_empty() {
        return Err(fail("output video stream has no codec name".to_string()));
    }
    if let Some(ref want_codec) = exp.expected_video_codec {
        let got = probe.video_codec.as_deref().unwrap_or("");
        if !got.eq_ignore_ascii_case(want_codec) {
            return Err(fail(format!(
                "output video codec '{got}' does not match requested '{want_codec}'"
            )));
        }
    }
    // A missing/zero container duration is never acceptable: it is exactly
    // how a truncated or still-being-written file looks. Two frame
    // durations of slack cover container timebase rounding without
    // hiding a short export — and the slack must never scale with the
    // total duration (see video_duration_tolerance_ms).
    let dur_ms = probe.duration_ms.ok_or_else(|| {
        fail("ffprobe reported no finite, positive output duration".to_string())
    })?;
    let frame_ms = 1000.0f64 * exp.fps_den.max(1) as f64 / exp.fps_num.max(1) as f64;
    let duration_tolerance = video_duration_tolerance_ms(frame_ms);
    if duration_out_of_tolerance(dur_ms, exp.total_ms, duration_tolerance) {
        return Err(fail(format!(
            "probed duration {dur_ms:.0}ms drifts from requested {:.0}ms by more than {duration_tolerance:.0}ms",
            exp.total_ms
        )));
    }
    // The strongest truncation guard: a file can have a plausible container
    // duration while missing most of its frames.
    if let Some(frames) = probe.frame_count {
        let allowed = exp.expected_frames.max(1);
        let drift = (frames as i64 - allowed as i64).abs();
        if frame_count_mismatch(frames, exp.expected_frames) {
            return Err(fail(format!(
                "output has {frames} frames, expected {allowed} (drift {drift})"
            )));
        }
    }

    // Pixels, not just container: decode a mid-timeline frame through the
    // same provider stack the preview uses.
    let frame = decode_check_frame(path, exp).await.map_err(fail)?;
    if frame.is_empty() {
        return Err(fail(format!(
            "decoded frame from {} is empty",
            path.display()
        )));
    }
    if let Some(ref expected_rgba) = exp.expected_frame_rgba {
        compare_frame_against_oracle(&frame, expected_rgba, exp.max_channel_mae).map_err(fail)?;
    }
    if exp.expect_audio {
        if let Some(audio_dur_ms) = probe.audio_duration_ms {
            let audio_tolerance =
                audio_duration_tolerance_ms(frame_ms, probe.audio_sample_rate.unwrap_or(0));
            if duration_out_of_tolerance(audio_dur_ms, exp.total_ms, audio_tolerance) {
                return Err(fail(format!(
                    "audio duration {audio_dur_ms:.0}ms drifts from requested {:.0}ms by more than {audio_tolerance:.0}ms",
                    exp.total_ms
                )));
            }
        }
    }
    Ok(())
}

/// Video duration tolerance in ms: two frame durations of the job's
/// own frame rate. Container rounding (timescale ticks, last-packet
/// duration) is orders of magnitude below one frame; two frames is
/// the long-standing slack, kept deliberately. The term must NEVER
/// scale with total duration: at four hours a proportional term
/// permits minutes of silent truncation whenever `nb_frames` is
/// absent and this check is the only truncation guard.
pub(crate) fn video_duration_tolerance_ms(frame_ms: f64) -> f64 {
    2.0 * frame_ms
}

/// Audio duration tolerance in ms: the video term, widened only by
/// codec priming + final-frame padding, bounded at 2048 samples
/// (AAC-LC encoder delay 1024 + padding < 1024; MP3 delay+padding
/// 1152; Opus pre-skip 312 — all < 2048). At the probed sample rate
/// that is 42.7 ms @ 48 kHz. Unknown rate (0) falls back to the
/// video term alone — the stricter, fail-closed direction.
pub(crate) fn audio_duration_tolerance_ms(frame_ms: f64, sample_rate: u32) -> f64 {
    let codec_slack_ms = if sample_rate > 0 {
        2048.0 * 1000.0 / f64::from(sample_rate)
    } else {
        0.0
    };
    video_duration_tolerance_ms(frame_ms).max(codec_slack_ms)
}

/// True when `actual_ms` drifts from `expected_ms` by more than
/// `tolerance_ms` (boundary-inclusive: exactly at tolerance passes).
pub(crate) fn duration_out_of_tolerance(
    actual_ms: f64,
    expected_ms: f64,
    tolerance_ms: f64,
) -> bool {
    (actual_ms - expected_ms).abs() > tolerance_ms
}

/// Frame-count guard: probed `nb_frames` may drift by at most one
/// frame from the rendered count (metadata rounding), never more.
pub(crate) fn frame_count_mismatch(frames: u64, expected_frames: u64) -> bool {
    let allowed = expected_frames.max(1);
    (frames as i64 - allowed as i64).abs() > 1
}

/// S6 content comparison: compare decoded RGBA8 frame against authoritative
/// render-spec expectation with explicit lossy-encode tolerance.
pub(crate) fn compare_frame_against_oracle(
    actual: &[u8],
    expected: &[u8],
    max_channel_mae: f64,
) -> Result<(), String> {
    if actual.len() != expected.len() || actual.is_empty() {
        return Err(format!(
            "frame buffer length mismatch: actual {} vs expected {}",
            actual.len(),
            expected.len()
        ));
    }
    let total_abs: u64 = actual
        .iter()
        .zip(expected.iter())
        .map(|(&a, &e)| a.abs_diff(e) as u64)
        .sum();
    let mae = total_abs as f64 / actual.len() as f64;
    let tol = if max_channel_mae > 0.0 { max_channel_mae } else { 12.0 };
    if mae > tol {
        return Err(format!(
            "decoded frame diverges from render specification: MAE {mae:.2} > tolerance {tol:.2}"
        ));
    }
    Ok(())
}

struct ContainerProbe {
    has_video: bool,
    has_audio: bool,
    video_width: u32,
    video_height: u32,
    video_codec: Option<String>,
    frame_count: Option<u64>,
    duration_ms: Option<f64>,
    audio_duration_ms: Option<f64>,
    audio_sample_rate: Option<u32>,
}

fn probe_container(path: &Path) -> Result<ContainerProbe, String> {
    let ffprobe = ner_decoder::find_ffprobe()
        .map_err(|e| format!("ffprobe unavailable for validation: {e}"))?;
    let output = std::process::Command::new(&ffprobe)
        .arg("-v")
        .arg("error")
        .arg("-show_entries")
        .arg("stream=codec_type,codec_name,width,height,nb_frames,duration,sample_rate")
        .arg("-show_entries")
        .arg("format=duration")
        .arg("-of")
        .arg("json")
        .arg(path)
        .output()
        .map_err(|e| format!("failed to run ffprobe: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "ffprobe rejected the output: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let v: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("ffprobe output unreadable: {e}"))?;
    let mut probe = ContainerProbe {
        has_video: false,
        has_audio: false,
        video_width: 0,
        video_height: 0,
        video_codec: None,
        frame_count: None,
        duration_ms: None,
        audio_duration_ms: None,
        audio_sample_rate: None,
    };
    for stream in v
        .get("streams")
        .and_then(|s| s.as_array())
        .into_iter()
        .flatten()
    {
        match stream.get("codec_type").and_then(|t| t.as_str()) {
            Some("video") => {
                probe.has_video = true;
                // First video stream defines the picture (same rule as the
                // import probe: thumbnails/attached pics must not win).
                if probe.video_width == 0 {
                    probe.video_width =
                        stream.get("width").and_then(|w| w.as_u64()).unwrap_or(0) as u32;
                    probe.video_height =
                        stream.get("height").and_then(|h| h.as_u64()).unwrap_or(0) as u32;
                    probe.video_codec = stream
                        .get("codec_name")
                        .and_then(|c| c.as_str())
                        .map(str::to_string);
                    probe.frame_count = stream
                        .get("nb_frames")
                        .and_then(|n| n.as_str())
                        .and_then(|s| s.parse::<u64>().ok())
                        .or_else(|| stream.get("nb_frames").and_then(|n| n.as_u64()));
                }
            }
            Some("audio") => {
                probe.has_audio = true;
                if probe.audio_duration_ms.is_none() {
                    probe.audio_duration_ms = stream
                        .get("duration")
                        .and_then(|d| {
                            d.as_str()
                                .and_then(|s| s.parse::<f64>().ok())
                                .or_else(|| d.as_f64())
                        })
                        .filter(|d| d.is_finite() && *d > 0.0)
                        .map(|d| d * 1000.0);
                }
                if probe.audio_sample_rate.is_none() {
                    probe.audio_sample_rate = stream
                        .get("sample_rate")
                        .and_then(|s| s.as_u64())
                        .map(|s| s as u32)
                        .filter(|s| *s > 0);
                }
            }
            _ => {}
        }
    }
    probe.duration_ms = v
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|d| {
            d.as_str()
                .and_then(|s| s.parse::<f64>().ok())
                .or_else(|| d.as_f64())
        })
        .filter(|d| d.is_finite() && *d > 0.0)
        .map(|d| d * 1000.0);
    Ok(probe)
}

async fn decode_check_frame(path: &Path, exp: &ExportExpectation) -> Result<Vec<u8>, String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut store = ner_decoder::AssetStore::new(parent.to_path_buf());
    let key = path.to_string_lossy().into_owned();
    let provider = store
        .get_provider(&key)
        .await
        .map_err(|e| format!("cannot open exported file for decode check: {e}"))?;
    let (w, h) = provider.dimensions();
    if w != exp.width || h != exp.height {
        return Err(format!(
            "decoded frame is {w}x{h}, requested {}x{}",
            exp.width, exp.height
        ));
    }
    // Decode at the exact requested output geometry instead of inheriting the
    // preview decoder's 1920 px edge cap. `store` is local to this function,
    // so no child decoder process has been spawned yet.
    provider.set_decode_config(ner_decoder::PreviewDecodeConfig::with_output_box(
        exp.width,
        exp.height,
    ));
    // Mid-timeline: frame 0 can be encoder priming; the middle must be real.
    let t_ms = (exp.total_ms / 2.0).max(0.0);
    let frame = provider
        .get_frame(t_ms)
        .map_err(|e| format!("cannot decode frame at {t_ms:.0}ms: {e}"))?;
    Ok(if frame.data.len() == (w as usize) * (h as usize) * 4 {
        frame.data
    } else {
        return Err(format!(
            "decoded {} bytes, expected {} for {w}x{h} RGBA",
            frame.data.len(),
            (w as usize) * (h as usize) * 4
        ));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s6_oracle_accepts_expected_black_and_rejects_unexpected_black() {
        let black = vec![0, 0, 0, 255, 0, 0, 0, 255];
        let red = vec![255, 0, 0, 255, 255, 0, 0, 255];
        // Intentionally black scene passes
        assert!(compare_frame_against_oracle(&black, &black, 12.0).is_ok());
        // Unexpectedly black frame for a red scene fails
        assert!(compare_frame_against_oracle(&black, &red, 12.0).is_err());
    }

    /// Defect reproduction: at four hours the former 1%-of-total term
    /// permitted 144 s of truncation. Tolerance must stay frame-derived.
    #[test]
    fn four_hour_tolerance_does_not_scale_with_total_duration() {
        let tol = video_duration_tolerance_ms(1000.0 / 30.0);
        assert!(tol < 1000.0, "4h tolerance must be frame-derived, got {tol}ms");
        // 60 s of truncation on a 4 h export must be rejected.
        assert!(duration_out_of_tolerance(
            14_400_000.0 - 60_000.0,
            14_400_000.0,
            tol
        ));
        // And a correct four-hour export still passes.
        assert!(!duration_out_of_tolerance(14_400_000.0, 14_400_000.0, tol));
    }

    /// Defect reproduction: a 500 ms truncation of a 60 s export was
    /// inside the former proportional tolerance (600 ms) and accepted.
    #[test]
    fn slightly_truncated_export_is_rejected() {
        let tol = video_duration_tolerance_ms(1000.0 / 30.0);
        assert!(duration_out_of_tolerance(59_500.0, 60_000.0, tol));
    }

    #[test]
    fn correct_cfr_export_is_accepted() {
        let tol = video_duration_tolerance_ms(1000.0 / 30.0);
        assert!(!duration_out_of_tolerance(60_000.0, 60_000.0, tol));
        assert!(!duration_out_of_tolerance(59_990.0, 60_000.0, tol));
        assert!(!duration_out_of_tolerance(60_010.0, 60_000.0, tol));
    }

    /// No universal FPS is assumed: tolerance derives from each job's
    /// own frame duration (24 fps, 24000/1001, 60 fps all accepted
    /// when the container duration matches the frame-derived total).
    #[test]
    fn non_30fps_frame_durations_are_accepted() {
        for frame_ms in [1000.0 / 24.0, 1001.0 * 1000.0 / 24000.0, 1000.0 / 60.0] {
            let tol = video_duration_tolerance_ms(frame_ms);
            let expected = 60_000.0;
            assert!(!duration_out_of_tolerance(expected, expected, tol));
            assert!(!duration_out_of_tolerance(expected - 1.0, expected, tol));
        }
    }

    /// Legitimate container/timebase rounding (≤1 ms ticks, last
    /// packet) and the exact tolerance boundary are accepted;
    /// anything beyond the boundary is rejected on both sides.
    #[test]
    fn rounding_and_tolerance_boundary() {
        let tol = video_duration_tolerance_ms(50.0);
        assert_eq!(tol, 100.0);
        assert!(!duration_out_of_tolerance(60_001.0, 60_000.0, tol));
        assert!(!duration_out_of_tolerance(60_100.0, 60_000.0, tol));
        assert!(!duration_out_of_tolerance(59_900.0, 60_000.0, tol));
        assert!(duration_out_of_tolerance(60_100.1, 60_000.0, tol));
        assert!(duration_out_of_tolerance(59_899.9, 60_000.0, tol));
    }

    #[test]
    fn substantially_truncated_export_is_rejected() {
        let tol = video_duration_tolerance_ms(1000.0 / 30.0);
        assert!(duration_out_of_tolerance(30_000.0, 60_000.0, tol));
    }

    #[test]
    fn zero_or_invalid_duration_is_rejected() {
        let tol = video_duration_tolerance_ms(1000.0 / 30.0);
        assert!(duration_out_of_tolerance(0.0, 60_000.0, tol));
        assert!(duration_out_of_tolerance(-1.0, 60_000.0, tol));
    }

    #[test]
    fn frame_count_mismatch_boundaries() {
        assert!(!frame_count_mismatch(30, 30));
        assert!(!frame_count_mismatch(31, 30), "drift of one is metadata rounding");
        assert!(!frame_count_mismatch(29, 30));
        assert!(frame_count_mismatch(32, 30));
        assert!(frame_count_mismatch(28, 30));
        assert!(frame_count_mismatch(0, 30));
        // Degenerate expectation clamps to one frame, as in the validator.
        assert!(!frame_count_mismatch(1, 0));
        assert!(!frame_count_mismatch(2, 0));
        assert!(frame_count_mismatch(3, 0));
    }

    /// Audio slack is sample-derived priming+padding (< 2048 samples),
    /// never a percentage of duration; unknown rate fails closed to
    /// the video term.
    #[test]
    fn audio_tolerance_covers_priming_bound_only() {
        let tol_48k = audio_duration_tolerance_ms(1000.0 / 60.0, 48_000);
        assert!((tol_48k - 2048.0 * 1000.0 / 48_000.0).abs() < 1e-9);
        assert!(!duration_out_of_tolerance(60_040.0, 60_000.0, tol_48k));
        assert!(duration_out_of_tolerance(60_050.0, 60_000.0, tol_48k));

        let tol_44k = audio_duration_tolerance_ms(1000.0 / 60.0, 44_100);
        assert!((tol_44k - 2048.0 * 1000.0 / 44_100.0).abs() < 1e-9);

        // At 30 fps the two-frame video term dominates the codec slack.
        let tol_30 = audio_duration_tolerance_ms(1000.0 / 30.0, 48_000);
        assert!((tol_30 - 2000.0 / 30.0).abs() < 1e-9);

        // Unknown sample rate: video term only (fail-closed).
        let tol_unknown = audio_duration_tolerance_ms(1000.0 / 60.0, 0);
        assert!((tol_unknown - 2000.0 / 60.0).abs() < 1e-9);
    }

    fn generate_solid_mp4(path: &Path, width: u32, height: u32) -> Result<(), String> {
        let ffmpeg =
            ner_decoder::find_ffmpeg().map_err(|e| format!("find ffmpeg: {e}"))?;
        let status = std::process::Command::new(ffmpeg)
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                &format!("color=c=0x2266AA:s={width}x{height}:d=0.5:r=24"),
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ])
            .arg(path)
            .status()
            .map_err(|e| format!("spawn ffmpeg: {e}"))?;
        if !status.success() {
            return Err(format!("ffmpeg exited with {status}"));
        }
        Ok(())
    }

    fn assert_decode_check_preserves_resolution(width: u32, height: u32) {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ner-validate-{width}x{height}-{unique}"));
        std::fs::create_dir_all(&dir).unwrap();
        let mp4 = dir.join("out.mp4");
        let res = (|| -> Result<(), String> {
            generate_solid_mp4(&mp4, width, height)?;
            let exp = ExportExpectation {
                width,
                height,
                fps_num: 24,
                fps_den: 1,
                total_ms: 500.0,
                expected_frames: 12,
                expect_audio: false,
                expected_video_codec: Some("h264".to_string()),
                expected_frame_rgba: None,
                max_channel_mae: 12.0,
            };
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("tokio runtime: {e}"))?;
            let rgba = rt.block_on(decode_check_frame(&mp4, &exp))?;
            let expected_len = (width as usize) * (height as usize) * 4;
            if rgba.len() != expected_len {
                return Err(format!(
                    "expected {expected_len} RGBA bytes for {width}x{height}, got {}",
                    rgba.len()
                ));
            }
            // Verify center pixel is non-black and matches requested color within codec tolerance.
            let mid = ((height as usize / 2) * width as usize + (width as usize / 2)) * 4;
            let (r, g, b, a) = (rgba[mid], rgba[mid + 1], rgba[mid + 2], rgba[mid + 3]);
            if r.abs_diff(0x22) > 20 || g.abs_diff(0x66) > 20 || b.abs_diff(0xAA) > 20 || a != 255 {
                return Err(format!(
                    "unexpected center pixel ({r},{g},{b},{a}) at {width}x{height}"
                ));
            }
            Ok(())
        })();
        let _ = std::fs::remove_dir_all(&dir);
        res.unwrap();
    }

    #[test]
    fn decode_check_frame_validates_1440p() {
        assert_decode_check_preserves_resolution(2560, 1440);
    }

    #[test]
    fn decode_check_frame_validates_4k() {
        assert_decode_check_preserves_resolution(3840, 2160);
    }
}

/// Atomically replace the destination with a validated sibling. A fixed backup
/// name can collide with an unrelated file and a two-rename swap leaves a
/// missing-destination window. The same-directory rename is the publication
/// boundary. On failure, retain the validated temporary file for recovery.
pub(crate) fn promote_output(temp: &Path, final_path: &Path) -> Result<(), ExportError> {
    if temp == final_path || temp.parent() != final_path.parent() {
        return Err(ExportError::Mux(MuxError::Validation(
            "Export promotion requires a distinct temporary sibling".into(),
        )));
    }
    std::fs::rename(temp, final_path).map_err(|error| {
        ExportError::Io(std::io::Error::other(format!(
            "Cannot promote validated export to {}: {error}. Temporary output retained at {}",
            final_path.display(), temp.display()
        )))
    })
}

#[cfg(test)]
mod promotion_tests {
    use super::*;

    #[test]
    fn promotion_preserves_unrelated_backup_and_failed_destination() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("movie.mp4");
        let backup = destination.with_extension("mp4.previous.bak");
        let temporary = dir.path().join("attempt.tmp.mp4");
        std::fs::write(&destination, b"previous").unwrap();
        std::fs::write(&backup, b"unrelated").unwrap();

        assert!(promote_output(&temporary, &destination).is_err());
        assert_eq!(std::fs::read(&destination).unwrap(), b"previous");
        assert_eq!(std::fs::read(&backup).unwrap(), b"unrelated");

        std::fs::write(&temporary, b"validated").unwrap();
        promote_output(&temporary, &destination).unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), b"validated");
        assert_eq!(std::fs::read(&backup).unwrap(), b"unrelated");
        assert!(!temporary.exists());
    }
}
