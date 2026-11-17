//! Thumbnail extraction via `ffmpeg` single-frame PNG. TS analog:
//! `media/thumbs/thumbnail-extractor.ts` (uses `<canvas>` + `HTMLVideoElement`
//! in the browser; native writes a PNG via the same seek time).

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

/// Hard wall-clock budget for one thumbnail extraction. A stalled ffmpeg
/// must fail with an actionable timeout instead of blocking its caller
/// forever (the thumbnail command holds no lock, but the caller still waits
/// on this child).
pub const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(10);

/// Seek to `time_ms` and dump a single PNG frame to `out_png`.
pub fn extract_thumbnail(src: &Path, time_ms: f64, out_png: &Path) -> Result<()> {
    let ffmpeg = find_ffmpeg()?;
    if let Some(parent) = out_png.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create {}", parent.display()))?;
        }
    }
    let secs = time_ms.max(0.0) / 1000.0;
    let mut thumb_cmd = Command::new(&ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        thumb_cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = thumb_cmd
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-y")
        .arg("-ss")
        .arg(format!("{secs:.3}"))
        .arg("-i")
        .arg(src)
        .arg("-frames:v")
        .arg("1")
        .arg("-pix_fmt")
        .arg("rgba")
        .arg(out_png)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("failed to spawn ffmpeg ({ffmpeg})"))?;

    // Drain stderr on a helper thread so a chatty child cannot fill the pipe.
    let stderr = child.stderr.take();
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
                if started.elapsed() >= THUMBNAIL_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = err_drain.join();
                    anyhow::bail!(
                        "ffmpeg thumbnail timed out after {}s for {}",
                        THUMBNAIL_TIMEOUT.as_secs(),
                        src.display()
                    );
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = err_drain.join();
                return Err(error)
                    .with_context(|| format!("failed to wait for ffmpeg on {}", src.display()));
            }
        }
    };
    let stderr_bytes = err_drain.join().unwrap_or_default();
    if !status.success() {
        anyhow::bail!(
            "ffmpeg exit {} for {} → {}: {}",
            status,
            src.display(),
            out_png.display(),
            String::from_utf8_lossy(&stderr_bytes)
        );
    }
    Ok(())
}

/// Resolve the `ffmpeg` binary through the canonical native resolver.
///
/// This used to be a second, weaker copy of the discovery ladder (env var →
/// raw `PATH` scan → two unix paths). That copy had no well-known-install
/// locations, no `where`/`which` fallback, and — critically — no tolerance for
/// a quoted/glued `PATH`, which is the real Windows condition that the
/// ffprobe resolver (`ner_decoder::find_ffprobe`) already handles. `ffprobe`
/// delegated to the decoder years ago; this makes `ffmpeg` do the same so the
/// two tools resolve identically. Divergence #5 (audit: thumbnail resolver
/// drift) is closed by this single delegation.
fn find_ffmpeg() -> Result<String> {
    ner_decoder::find_ffmpeg()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_missing_or_present_does_not_panic() {
        // Resolver may find ffmpeg on this machine or not — either is fine
        // (the public surface is the spawn error it surfaces when called
        // against a real video). The probe is here to keep CI coverage.
        let res = find_ffmpeg();
        match res {
            Ok(_) => {}
            Err(e) => assert!(
                format!("{e:?}").contains("ffmpeg"),
                "expected ffmpeg-not-found error, got {e:?}"
            ),
        }
    }
}
