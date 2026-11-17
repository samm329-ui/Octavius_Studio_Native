//! The ffmpeg capture driver.
//!
//! One segment = one `ffmpeg` process reading the gdigrab desktop device for a
//! rectangle in virtual-screen pixels. Pause finalizes the current segment with
//! a graceful `q` (so the MP4 moov atom is written) and resume starts the next
//! one; stop concatenates the segments with the concat demuxer's stream copy,
//! which is lossless and fast because every segment shares the same encoder
//! parameters.
//!
//! The binary is the product's own pinned build, resolved through
//! `ner_decoder::find_ffmpeg` — the same ladder the decoder, the muxer and the
//! thumbnail writer use, so capture cannot drift to a different ffmpeg.
//!
//! Nothing here knows about sessions or state machines; it takes paths and
//! rectangles and reports typed failures.

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use super::types::{CaptureRect, RecordingError};

mod concat;
mod devices;

pub use concat::concat_segments;
pub use devices::audio_devices;

/// Bytes of ffmpeg stderr kept for an error message. The head of the log names
/// the failing input; the tail usually names the encoder. Tails win.
const LOG_TAIL_BYTES: usize = 2_400;

/// Resolve the pinned ffmpeg binary.
pub fn find_ffmpeg() -> Result<PathBuf, RecordingError> {
    ner_decoder::find_ffmpeg()
        .map(PathBuf::from)
        .map_err(|error| {
            RecordingError::ffmpeg_missing(format!(
                "ffmpeg could not be resolved, so screen capture is unavailable: {error}"
            ))
        })
}

/// Build one capture segment's arguments.
///
/// `-draw_mouse 0` is deliberate: the cursor is replayed by the overlay from
/// telemetry, and a burned-in cursor would be drawn twice (and would ignore
/// the user's chosen cursor style).
pub fn capture_args(
    rect: CaptureRect,
    fps: f64,
    output: &Path,
    audio_device: Option<&str>,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::with_capacity(40);
    for value in [
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        // Video input: the rectangle of the virtual desktop.
        "-f",
        "gdigrab",
        "-framerate",
    ] {
        args.push(value.into());
    }
    args.push(format!("{fps:.3}").into());
    for value in ["-draw_mouse", "0", "-offset_x"] {
        args.push(value.into());
    }
    args.push(rect.x.to_string().into());
    args.push("-offset_y".into());
    args.push(rect.y.to_string().into());
    args.push("-video_size".into());
    args.push(format!("{}x{}", rect.width, rect.height).into());
    for value in ["-i", "desktop"] {
        args.push(value.into());
    }

    if let Some(device) = audio_device.filter(|name| !name.trim().is_empty()) {
        for value in ["-thread_queue_size", "512", "-f", "dshow", "-i"] {
            args.push(value.into());
        }
        args.push(format!("audio={device}").into());
        for value in [
            "-map", "0:v:0", "-map", "1:a:0", "-c:a", "aac", "-b:a", "160k", "-ar", "48000", "-ac",
            "2",
        ] {
            args.push(value.into());
        }
    }

    for value in [
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-crf",
        "20",
        "-pix_fmt",
        "yuv420p",
        "-movflags",
        "+faststart",
    ] {
        args.push(value.into());
    }
    args.push(output.as_os_str().to_os_string());
    args
}

/// Spawn one capture segment. stdin stays piped so [`finish_segment`] can ask
/// ffmpeg to finalize instead of killing it mid-write.
pub fn spawn_segment(
    ffmpeg: &Path,
    args: Vec<OsString>,
    log_path: &Path,
) -> Result<Child, RecordingError> {
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            RecordingError::capture_failed(format!(
                "create capture directory {}: {error}",
                parent.display()
            ))
        })?;
    }
    let log = File::create(log_path).map_err(|error| {
        RecordingError::capture_failed(format!(
            "create ffmpeg log {}: {error}",
            log_path.display()
        ))
    })?;
    let mut cmd = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log))
        .spawn()
        .map_err(|error| {
            RecordingError::capture_failed(format!(
                "start ffmpeg ({}) for screen capture: {error}",
                ffmpeg.display()
            ))
        })
}

/// Ask ffmpeg to stop and wait for it. Returns the ffmpeg log tail when the
/// process did not exit cleanly, so the caller can name the real cause.
///
/// The wait is bounded: a wedged encoder must not wedge the command that
/// stopped it. After the grace period the process is killed (losing the moov
/// atom, which `concat_segments` then reports as an empty output).
pub fn finish_segment(child: &mut Child, log_path: &Path) -> Result<(), String> {
    use std::io::Write;
    use std::time::{Duration, Instant};

    if let Some(stdin) = child.stdin.as_mut() {
        // `q` is ffmpeg's interactive quit: it flushes the muxer and closes the
        // file. A closed pipe means the process is already gone, which is fine.
        let _ = stdin.write_all(b"q\n");
        let _ = stdin.flush();
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("ffmpeg did not stop within 5 seconds and was killed".to_string());
            }
            Err(error) => return Err(format!("wait for ffmpeg: {error}")),
        }
    };
    if status.success() {
        return Ok(());
    }
    Err(match log_tail(log_path) {
        Some(tail) if !tail.trim().is_empty() => {
            format!("ffmpeg exited with {status}: {tail}")
        }
        _ => format!("ffmpeg exited with {status} and wrote no diagnostics"),
    })
}

/// The retained tail of an encoder log, for error messages and diagnostics.
/// Missing or unreadable logs yield `None`; nothing here may fail a report.
pub fn log_tail(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|text| tail_of(&text))
}

/// Keep the end of a message, cutting on a char boundary so a multi-byte path
/// in the log cannot panic.
fn tail_of(text: &str) -> String {
    if text.len() <= LOG_TAIL_BYTES {
        return text.to_string();
    }
    let mut start = text.len() - LOG_TAIL_BYTES;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_args_request_an_unburned_cursor_and_the_exact_rectangle() {
        let rect = CaptureRect {
            x: -1920,
            y: 120,
            width: 1920,
            height: 1080,
        };
        let args = capture_args(rect, 60.0, Path::new("C:/tmp/segment.mp4"), None);
        let args: Vec<String> = args
            .iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();
        let joined = args.join(" ");
        assert!(joined.contains("-f gdigrab"));
        assert!(joined.contains("-draw_mouse 0"));
        assert!(joined.contains("-offset_x -1920"));
        assert!(joined.contains("-offset_y 120"));
        assert!(joined.contains("-video_size 1920x1080"));
        assert!(joined.contains("-i desktop"));
        assert!(joined.contains("-framerate 60.000"));
        assert!(joined.contains("-pix_fmt yuv420p"));
        assert!(!joined.contains("dshow"), "no audio device was requested");
        assert_eq!(args.last().unwrap(), "C:/tmp/segment.mp4");
    }

    #[test]
    fn capture_args_map_microphone_as_the_second_input() {
        let rect = CaptureRect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        };
        let args = capture_args(rect, 30.0, Path::new("segment.mp4"), Some("Mic Array"));
        let joined: Vec<String> = args
            .iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();
        let joined = joined.join(" ");
        assert!(joined.contains("-f dshow"));
        assert!(joined.contains("-i audio=Mic Array"));
        assert!(joined.ends_with("-map 0:v:0 -map 1:a:0 -c:a aac -b:a 160k -ar 48000 -ac 2 -c:v libx264 -preset veryfast -crf 20 -pix_fmt yuv420p -movflags +faststart segment.mp4"));
    }
}
