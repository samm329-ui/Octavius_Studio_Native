//! Segment joining: the concat demuxer with stream copy, plus the guard that
//! refuses an empty output.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::tail_of;
use crate::recording::types::RecordingError;

/// Concatenate the segments into one file. A single segment is copied (not
/// re-encoded) so the common path never touches pixels twice.
pub fn concat_segments(
    ffmpeg: &Path,
    segments: &[PathBuf],
    output: &Path,
    list_path: &Path,
) -> Result<(), RecordingError> {
    let Some(first) = segments.first() else {
        return Err(RecordingError::finalize_failed(
            "no capture segment was produced",
        ));
    };

    if segments.len() == 1 {
        std::fs::rename(first, output).or_else(|_| {
            std::fs::copy(first, output)
                .map(|_| ())
                .and_then(|()| std::fs::remove_file(first))
        })
        .map_err(|error| {
            RecordingError::finalize_failed(format!(
                "move {} to {}: {error}",
                first.display(),
                output.display()
            ))
        })?;
        return check_output(output);
    }

    let list = concat_list(segments);
    std::fs::write(list_path, list).map_err(|error| {
        RecordingError::finalize_failed(format!(
            "write concat list {}: {error}",
            list_path.display()
        ))
    })?;

    let mut command = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-y")
        .arg("-f")
        .arg("concat")
        .arg("-safe")
        .arg("0")
        .arg("-i")
        .arg(list_path)
        .arg("-c")
        .arg("copy")
        .arg("-movflags")
        .arg("+faststart")
        .arg(output)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let result = command.output().map_err(|error| {
        RecordingError::finalize_failed(format!("join capture segments: {error}"))
    })?;
    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        return Err(RecordingError::finalize_failed(format!(
            "joining the capture segments failed ({}): {}",
            result.status,
            tail_of(&stderr)
        )));
    }
    for segment in segments {
        let _ = std::fs::remove_file(segment);
    }
    let _ = std::fs::remove_file(list_path);
    check_output(output)
}

fn concat_list(segments: &[PathBuf]) -> String {
    let mut list = String::from("ffconcat version 1.0\n");
    for segment in segments {
        // ffmpeg accepts forward slashes on Windows and they remove every
        // backslash-escaping question from the concat parser.
        let path = segment.to_string_lossy().replace('\\', "/");
        list.push_str(&format!("file '{}'\n", path.replace('\'', "'\\''")));
        list.push_str("duration 1000000\n");
    }
    list
}

fn check_output(output: &Path) -> Result<(), RecordingError> {
    let size = std::fs::metadata(output)
        .map(|meta| meta.len())
        .unwrap_or(0);
    if size == 0 {
        let _ = std::fs::remove_file(output);
        return Err(RecordingError::finalize_failed(format!(
            "capture finished with an empty file at {}",
            output.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_output_is_reported_and_removed() {
        let dir = std::env::temp_dir().join(format!("octavius-empty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let output = dir.join("empty.mp4");
        std::fs::write(&output, b"").unwrap();

        let error = check_output(&output).expect_err("zero bytes is a failed finalize");
        assert!(error.message.contains("empty file"), "{}", error.message);
        assert!(!output.exists(), "the unusable output is not left behind");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn concat_lists_escape_quotes_and_use_forward_slashes() {
        let list = concat_list(&[
            PathBuf::from(r"C:\tmp\it's\a\segment-0.mp4"),
            PathBuf::from(r"C:\tmp\segment-1.mp4"),
        ]);
        assert!(list.starts_with("ffconcat version 1.0\n"));
        assert!(list.contains("file 'C:/tmp/it'\\''s/a/segment-0.mp4'"));
        assert!(list.contains("file 'C:/tmp/segment-1.mp4'"));
    }
}
