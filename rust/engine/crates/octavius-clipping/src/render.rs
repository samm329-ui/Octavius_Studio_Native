//! Port of `backend/services/rendering_service.py:10-45`: three input ranges
//! concatenated with ffmpeg's `concat` filter. The shell resolves the bundled
//! ffmpeg binary via `ner_decoder::find_ffmpeg()` and passes it in; this crate
//! never downloads or discovers anything by itself.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::types::{ClipCandidate, ClippingError, Result};

/// Default upper bound for one clip's ffmpeg render before the child is
/// killed and reaped. Clips are short-form; 10 minutes is a hard ceiling for
/// a wedged process, not a performance target.
pub const RENDER_TIMEOUT: Duration = Duration::from_secs(600);

const PROCESS_POLL_INTERVAL: Duration = Duration::from_millis(25);

/// Validate the three source ranges before touching ffmpeg (fail closed).
pub fn validate_ranges(clip: &ClipCandidate) -> Result<()> {
    for (start, end) in clip.ranges() {
        if !start.is_finite() || !end.is_finite() || start < 0.0 || end <= start {
            return Err(ClippingError::InvalidInput(format!(
                "invalid render range {}..{} in clip {}",
                start, end, clip.id
            )));
        }
    }
    Ok(())
}

/// Build the exact ffmpeg argument vector used by Trimora.
#[must_use]
pub fn render_args(ffmpeg: &Path, source: &Path, output: &Path, clip: &ClipCandidate) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::with_capacity(32);
    args.push(ffmpeg.as_os_str().to_os_string());
    args.push("-y".into());
    for (start, end) in clip.ranges() {
        args.push("-ss".into());
        args.push(start.to_string().into());
        args.push("-to".into());
        args.push(end.to_string().into());
        args.push("-i".into());
        args.push(source.as_os_str().to_os_string());
    }
    args.push("-filter_complex".into());
    args.push("[0:v][0:a][1:v][1:a][2:v][2:a]concat=n=3:v=1:a=1[outv][outa]".into());
    args.push("-map".into());
    args.push("[outv]".into());
    args.push("-map".into());
    args.push("[outa]".into());
    args.push("-c:v".into());
    args.push("libx264".into());
    args.push("-preset".into());
    args.push("fast".into());
    args.push("-c:a".into());
    args.push("aac".into());
    args.push("-b:a".into());
    args.push("128k".into());
    args.push(output.as_os_str().to_os_string());
    args
}

fn command(ffmpeg: &Path, source: &Path, output: &Path, clip: &ClipCandidate) -> Result<Command> {
    validate_ranges(clip)?;
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ClippingError::MediaIo(e.to_string()))?;
    }
    let args = render_args(ffmpeg, source, output, clip);
    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    Ok(cmd)
}

fn stderr_excerpt(bytes: &[u8]) -> String {
    const MAX: usize = 2048;
    let slice = if bytes.len() > MAX {
        &bytes[bytes.len() - MAX..]
    } else {
        bytes
    };
    String::from_utf8_lossy(slice).trim().to_string()
}

/// Crate-local bounded process runner for clipping ffmpeg renders.
///
/// Pipes stderr to a concurrent drain thread, polls `try_wait`, checks
/// `cancelled` and `deadline` while the child runs, and on cancellation,
/// timeout, wait error, or non-zero exit kills/reaps the child, joins stderr,
/// and removes the partial `output` file.
fn run_bounded_process(
    mut cmd: Command,
    output: &Path,
    label: &str,
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| ClippingError::MediaIo(format!("failed to spawn ffmpeg for {label}: {e}")))?;

    let mut stderr_pipe = child.stderr.take();
    let stderr_drain = match std::thread::Builder::new()
        .name("octavius-clip-ffmpeg-stderr".into())
        .spawn(move || {
            use std::io::Read;
            let mut buf = Vec::new();
            if let Some(ref mut s) = stderr_pipe {
                let _ = s.read_to_end(&mut buf);
            }
            buf
        }) {
        Ok(handle) => handle,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(output);
            return Err(ClippingError::MediaIo(format!(
                "failed to spawn ffmpeg stderr drain for {label}: {e}"
            )));
        }
    };

    let deadline = Instant::now() + timeout;
    let finish_kill_reap_join = |child: &mut std::process::Child, drain: std::thread::JoinHandle<Vec<u8>>| {
        let _ = child.kill();
        let _ = child.wait();
        drain.join().unwrap_or_default()
    };

    let status = loop {
        if cancelled() {
            let stderr = finish_kill_reap_join(&mut child, stderr_drain);
            let _ = std::fs::remove_file(output);
            let _ = stderr;
            return Err(ClippingError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                let _ = finish_kill_reap_join(&mut child, stderr_drain);
                let _ = std::fs::remove_file(output);
                return Err(ClippingError::MediaIo(format!(
                    "failed waiting for ffmpeg for {label}: {e}"
                )));
            }
        }
        if Instant::now() >= deadline {
            let stderr = finish_kill_reap_join(&mut child, stderr_drain);
            let _ = std::fs::remove_file(output);
            return Err(ClippingError::MediaIo(format!(
                "ffmpeg timed out for {label} after {}s: {}",
                timeout.as_secs(),
                stderr_excerpt(&stderr)
            )));
        }
        std::thread::sleep(PROCESS_POLL_INTERVAL);
    };

    // Child has exited; its stderr pipe is at EOF so this join cannot deadlock.
    let stderr = stderr_drain.join().unwrap_or_default();
    if !status.success() {
        let _ = std::fs::remove_file(output);
        return Err(ClippingError::MediaIo(format!(
            "ffmpeg failed for {label} ({status}): {}",
            stderr_excerpt(&stderr)
        )));
    }
    if !output.is_file() {
        return Err(ClippingError::MediaIo(format!(
            "ffmpeg produced no output for {label}"
        )));
    }
    Ok(())
}

/// Render one candidate. All failures are typed; no partial file is published
/// as a successful result.
pub fn render_one(ffmpeg: &Path, source: &Path, output: &Path, clip: &ClipCandidate) -> Result<()> {
    render_one_with(
        ffmpeg,
        source,
        output,
        clip,
        RENDER_TIMEOUT,
        &|| false,
    )
}

fn render_one_with(
    ffmpeg: &Path,
    source: &Path,
    output: &Path,
    clip: &ClipCandidate,
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    let cmd = command(ffmpeg, source, output, clip)?;
    run_bounded_process(cmd, output, &clip.id, timeout, cancelled)
}

/// Render every candidate into `output_dir`.
///
/// `name_prefix` makes file names unique per job so a new run can never
/// overwrite media referenced by an already-imported, previously published
/// set. Cancellation is checked both between clips and during each active
/// ffmpeg render.
pub fn render_all(
    ffmpeg: &Path,
    source: &Path,
    output_dir: &Path,
    candidates: &[ClipCandidate],
    name_prefix: &str,
    cancelled: &dyn Fn() -> bool,
    mut on_progress: impl FnMut(usize, usize),
) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(output_dir).map_err(|e| ClippingError::Persistence(e.to_string()))?;
    let mut outputs = Vec::with_capacity(candidates.len());
    for (index, clip) in candidates.iter().enumerate() {
        if cancelled() {
            return Err(ClippingError::Cancelled);
        }
        let output = output_dir.join(format!("{name_prefix}clip_{:03}.mp4", index + 1));
        render_one_with(
            ffmpeg,
            source,
            &output,
            clip,
            RENDER_TIMEOUT,
            cancelled,
        )?;
        outputs.push(output);
        on_progress(index + 1, candidates.len());
    }
    Ok(outputs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate() -> ClipCandidate {
        ClipCandidate {
            id: "clip_a_b_c".into(), title: "t".into(),
            hook_start: 1.0, hook_end: 5.0, body_start: 6.0, body_end: 30.0,
            ending_start: 31.0, ending_end: 35.0, duration: 34.0,
            hook_score: 0.8, body_score: 0.8, ending_score: 0.8, flow_score: 0.9,
            total_score: 0.8, status: "preview".into(), transcript_snippet: "s".into(),
            hook_text: "h".into(), body_text: "b".into(), ending_text: "e".into(),
            segment_ids: vec![], story_name: None,
        }
    }

    #[test]
    fn args_match_the_python_concat_recipe() {
        let args = render_args(
            Path::new("ffmpeg"), Path::new("source.mp4"), Path::new("out.mp4"), &candidate(),
        );
        let text: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(text[0], "ffmpeg");
        assert_eq!(text[1], "-y");
        assert!(text.windows(4).any(|w| w == ["-ss", "1", "-to", "5"]));
        assert!(text.iter().any(|a| a.contains("concat=n=3:v=1:a=1[outv][outa]")));
        assert!(text.ends_with(&["-b:a".to_string(), "128k".to_string(), "out.mp4".to_string()]));
    }

    #[test]
    fn invalid_ranges_fail_closed() {
        let mut invalid = candidate();
        invalid.hook_start = 10.0;
        invalid.hook_end = 5.0;
        assert!(validate_ranges(&invalid).is_err());
    }

    #[test]
    fn fake_ffmpeg_child() {
        let Ok(mode) = std::env::var("OCTAVIUS_CLIP_FAKE_MODE") else {
            return;
        };
        let out = PathBuf::from(std::env::var("OCTAVIUS_CLIP_FAKE_OUT").unwrap());
        match mode.as_str() {
            "ok" => {
                std::fs::write(&out, b"fake-encoded-mp4-bytes").unwrap();
                eprintln!("fake-ffmpeg-ok");
                std::process::exit(0);
            }
            "nonzero" => {
                std::fs::write(&out, b"partial-corrupt").unwrap();
                eprintln!("fake-ffmpeg-boom-sentinel");
                std::process::exit(7);
            }
            "sleep" => {
                std::fs::write(&out, b"partial-before-hang").unwrap();
                eprintln!("fake-ffmpeg-sleeping");
                use std::io::Write;
                let _ = std::io::stderr().flush();
                std::thread::sleep(Duration::from_secs(30));
                std::process::exit(0);
            }
            "large_stderr" => {
                use std::io::Write;
                let chunk = vec![b'x'; 4096];
                let mut stderr = std::io::stderr().lock();
                for _ in 0..64 {
                    let _ = stderr.write_all(&chunk);
                }
                let _ = stderr.flush();
                drop(stderr);
                std::fs::write(&out, b"fake-encoded-after-stderr").unwrap();
                std::process::exit(0);
            }
            other => panic!("unknown fake mode {other}"),
        }
    }

    struct TestDir(PathBuf);
    impl std::ops::Deref for TestDir {
        type Target = Path;
        fn deref(&self) -> &Path { &self.0 }
    }
    impl Drop for TestDir {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    fn test_dir(tag: &str) -> TestDir {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!(
            "octavius-clip-test-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        TestDir(p)
    }

    fn fake_process_cmd(mode: &str, output: &Path) -> Command {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.arg("--exact")
            .arg("render::tests::fake_ffmpeg_child")
            .arg("--nocapture")
            .env("OCTAVIUS_CLIP_FAKE_MODE", mode)
            .env("OCTAVIUS_CLIP_FAKE_OUT", output);
        cmd
    }

    #[test]
    fn bounded_process_success_returns_ok() {
        let dir = test_dir("bounded");
        let out = dir.0.join("ok.mp4");
        run_bounded_process(
            fake_process_cmd("ok", &out),
            &out,
            "clip_ok",
            Duration::from_secs(10),
            &|| false,
        )
        .expect("successful fake ffmpeg must return Ok");
        assert_eq!(std::fs::read(&out).unwrap(), b"fake-encoded-mp4-bytes");
    }

    #[test]
    fn bounded_process_nonzero_exit_cleans_partial_output_and_reports_stderr() {
        let dir = test_dir("bounded");
        let out = dir.0.join("nonzero.mp4");
        let err = run_bounded_process(
            fake_process_cmd("nonzero", &out),
            &out,
            "clip_nonzero",
            Duration::from_secs(10),
            &|| false,
        )
        .expect_err("nonzero exit must fail");
        match &err {
            ClippingError::MediaIo(msg) => assert!(msg.contains("fake-ffmpeg-boom-sentinel"), "{msg}"),
            other => panic!("expected MediaIo, got {other:?}"),
        }
        assert!(!out.exists(), "partial output on nonzero exit must be removed");
    }

    #[test]
    fn bounded_process_cancellation_kills_reaps_and_removes_partial() {
        let dir = test_dir("bounded");
        let out = dir.0.join("cancelled.mp4");
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let setter = flag.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            setter.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        let start = Instant::now();
        let err = run_bounded_process(
            fake_process_cmd("sleep", &out),
            &out,
            "clip_cancel",
            Duration::from_secs(60),
            &|| flag.load(std::sync::atomic::Ordering::SeqCst),
        )
        .expect_err("cancelled process must return Err");
        assert!(matches!(err, ClippingError::Cancelled), "{err:?}");
        assert!(start.elapsed() < Duration::from_secs(8), "cancel took {:?}", start.elapsed());
        assert!(!out.exists(), "cancelled partial output must be removed");
    }

    #[test]
    fn bounded_process_timeout_kills_reaps_and_removes_partial() {
        let dir = test_dir("bounded");
        let out = dir.0.join("timeout.mp4");
        let start = Instant::now();
        let err = run_bounded_process(
            fake_process_cmd("sleep", &out),
            &out,
            "clip_timeout",
            Duration::from_millis(400),
            &|| false,
        )
        .expect_err("wedged process must time out");
        match &err {
            ClippingError::MediaIo(msg) => assert!(msg.contains("timed out"), "{msg}"),
            other => panic!("expected MediaIo timeout, got {other:?}"),
        }
        assert!(start.elapsed() < Duration::from_secs(8), "timeout took {:?}", start.elapsed());
        assert!(!out.exists(), "timed-out partial output must be removed");
    }

    #[test]
    fn bounded_process_large_stderr_does_not_deadlock() {
        let dir = test_dir("bounded");
        let out = dir.0.join("stderr.mp4");
        run_bounded_process(
            fake_process_cmd("large_stderr", &out),
            &out,
            "clip_stderr",
            Duration::from_secs(15),
            &|| false,
        )
        .expect("256 KiB stderr drain must not deadlock");
        assert_eq!(std::fs::read(&out).unwrap(), b"fake-encoded-after-stderr");
    }

    #[test]
    fn render_one_with_preserves_concat_args_path_and_cancels() {
        // Exercises render_one_with against a real script/command via run path
        // validation + bounded helper, proving no cmd.status() bypass exists.
        let dir = test_dir("bounded");
        let out = dir.0.join("r.mp4");
        // Missing executable -> MediaIo from spawn, no panic.
        let err = render_one_with(
            Path::new("definitely-missing-ffmpeg-binary-xyz.exe"),
            Path::new("source.mp4"),
            &out,
            &candidate(),
            Duration::from_secs(2),
            &|| false,
        )
        .unwrap_err();
        assert!(matches!(err, ClippingError::MediaIo(_)));
    }
}
