//! Microphone enumeration through DirectShow, in ffmpeg's own spelling.

use std::path::Path;
use std::process::{Command, Stdio};

/// Device names exposed by DirectShow, ready to be passed straight back in a
/// start request.
pub fn audio_devices(ffmpeg: &Path) -> Vec<String> {
    let mut cmd = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let output = cmd
        .arg("-hide_banner")
        .arg("-list_devices")
        .arg("true")
        .arg("-f")
        .arg("dshow")
        .arg("-i")
        .arg("dummy")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    let Ok(result) = output else {
        return Vec::new();
    };
    let stderr = String::from_utf8_lossy(&result.stderr);
    parse_audio_devices(&stderr)
}

/// `[dshow @ …] "Microphone Array (Realtek(R) Audio)" (audio)` — the
/// alternative-name lines carry "@device_", and the `(video)` lines are
/// cameras; neither is a microphone.
fn parse_audio_devices(stderr: &str) -> Vec<String> {
    let mut devices = Vec::new();
    for line in stderr.lines() {
        if !line.contains("(audio)") || line.contains("@device") {
            continue;
        }
        let Some(open) = line.find('"') else { continue };
        let Some(close) = line.rfind('"') else { continue };
        if close <= open + 1 {
            continue;
        }
        let name = line[open + 1..close].trim().to_string();
        if !name.is_empty() && !devices.contains(&name) {
            devices.push(name);
        }
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_audio_lines_without_the_alternative_name_are_devices() {
        let stderr = concat!(
            "[in#0 @ 0x1] \"USB2.0 HD UVC WebCam\" (video)\n",
            "[in#0 @ 0x1]   Alternative name \"@device_pnp_\\\\?\\usb#vid_1\"\n",
            "[in#0 @ 0x1] \"Microphone Array (Realtek(R) Audio)\" (audio)\n",
            "[in#0 @ 0x1]   Alternative name \"@device_cm_{33D9A762}\" (audio)\n",
            "[in#0 @ 0x1] \"Line In\" (audio)\n",
            "Error opening input file dummy.\n",
        );
        assert_eq!(
            parse_audio_devices(stderr),
            vec![
                "Microphone Array (Realtek(R) Audio)".to_string(),
                "Line In".to_string()
            ]
        );
    }
}
