#![allow(non_snake_case)]

use super::*;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::browser::cdp_client::CdpClient;


/// Spawn-matrix: try each recipe variant against a throwaway profile and
/// report which ones keep Chromium alive with CDP answering.
///
/// WHY THIS EXISTS: Chromium 157 exits at startup with STATUS_BREAKPOINT
/// (0x80000003) when spawned from the `tauri dev` process, but the SAME
/// executable + args + profile works from PowerShell and from `cargo test`.
/// The difference must be in the `CreateProcess` flags, so instead of
/// guessing we run every combination in the process where it actually fails
/// and log the winner. Each variant gets its own temp profile (so no profile
/// lock confounds the result) and its own free port.
///
/// Runs on a background thread (takes ~1 minute for all variants) and logs
/// one `browser-spawn-matrix` line per variant. Returns the full table for
/// the on-demand `octavius_browser_spawn_matrix` command.
/// Log the parent-process context every Chromium child inherits: working
/// directory, job-object membership, and the Chromium-relevant environment.
///
/// Names only for most vars (values redacted by length); full values only
/// for OS-provided, non-secret ones. If a `TAURI_*`/`WEBVIEW2_*`/`CHROME_*`
/// stowaway or a job object is what kills Chromium, this line names it.
#[cfg(windows)]
pub(crate) fn log_spawn_context(launch_id: &str) {
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|e| format!("<unknown: {e}>"));
    let in_job: String = unsafe {
        use windows::Win32::System::JobObjects::IsProcessInJob;
        use windows::Win32::System::Threading::GetCurrentProcess;
        let mut result = windows::core::BOOL(0);
        if IsProcessInJob(GetCurrentProcess(), None, &mut result).is_ok() {
            result.as_bool().to_string()
        } else {
            "<query-failed>".to_string()
        }
    };
    // Env vars Chromium or its launcher could plausibly read. Prefix matches
    // catch anything the toolchain injects (npm_*, TAURI_*, VITE_*, ...).
    let interesting = [
        "OS",
        "PROCESSOR_ARCHITECTURE",
        "SystemRoot",
        "PATH",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "ProgramData",
        "__COMPAT_LAYER",
        "CHROME_LOG_FILE",
        "CHROME_HEADLESS",
        "CHROME_DEVEL_SANDBOX",
        "CHROME_CRASHPAD_PIPE_NAME",
        "CHROMIUM_",
        "ELECTRON_",
        "TAURI_",
        "WEBVIEW2_",
        "VITE_",
        "NODE_",
        "npm_",
        "CARGO_",
        "RUSTUP_",
        "TAURI_PRIVATE",
    ];
    let mut seen: Vec<String> = Vec::new();
    for (k, v) in std::env::vars() {
        let hit = interesting.iter().any(|pat| {
            if pat.ends_with('_') {
                k.starts_with(pat)
            } else {
                k == *pat
            }
        });
        if hit {
            // Values stay out of the log (PATH can contain usernames and
            // tool dirs); lengths still show what is present vs absent.
            seen.push(format!("{k}=len{}", v.len()));
        }
    }
    seen.sort();
    super::diag::info(
        "browser-spawn-context",
        launch_id,
        format!("cwd={cwd} in_job={in_job} env=[{}]", seen.join(",")),
    );
}

#[cfg(windows)]
pub fn run_spawn_matrix() -> Vec<SpawnProbeResult> {
    let exe = match browser_exe_path() {
        Ok(p) => p,
        Err(e) => {
            super::diag::error("browser-spawn-matrix", "b-000000-matrix", format!("no runtime: {e}"));
            return Vec::new();
        }
    };
    let no_extra: &[String] = &[];
    let no_sandbox: &[String] = &["--no-sandbox".to_string()];
    let single_process: &[String] = &["--single-process".to_string()];
    let variants: Vec<(&str, SpawnOptions, &[String])> = vec![
        ("prod:new-console+noinherit+hide", SpawnOptions { new_console: true, inherit_handles: false, hide_window: true, clean_env: false, breakaway: false }, no_extra),
        ("new-console+noinherit+noshowflag", SpawnOptions { new_console: true, inherit_handles: false, hide_window: false, clean_env: false, breakaway: false }, no_extra),
        ("noconsole+noinherit+hide", SpawnOptions { new_console: false, inherit_handles: false, hide_window: true, clean_env: false, breakaway: false }, no_extra),
        ("noconsole+noinherit+noshowflag", SpawnOptions { new_console: false, inherit_handles: false, hide_window: false, clean_env: false, breakaway: false }, no_extra),
        ("noconsole+inherit+noshowflag", SpawnOptions { new_console: false, inherit_handles: true, hide_window: false, clean_env: false, breakaway: false }, no_extra),
        ("new-console+inherit+hide", SpawnOptions { new_console: true, inherit_handles: true, hide_window: true, clean_env: false, breakaway: false }, no_extra),
        // Round 2 (parent context): all six flag variants died, so vary what
        // the child inherits from us instead of the flags themselves.
        // (Working directory is inherited in every variant; the logged
        // `browser-spawn-context` cwd line tests that hypothesis by
        // comparison with the known-good PowerShell cwd.)
        ("noconsole+noinherit+noshowflag+cleanenv", SpawnOptions { new_console: false, inherit_handles: false, hide_window: false, clean_env: true, breakaway: false }, no_extra),
        // Round 3 (job object): `in_job=true` on the failing parent.
        // breakaway escapes the job if the job allows it (a spawn failure is
        // itself evidence). nosandbox disables Chromium's sandbox init, the
        // usual victim of job/sandbox interaction — diagnostic only, never
        // a production candidate without a security review.
        ("noconsole+noinherit+noshowflag+breakaway", SpawnOptions { new_console: false, inherit_handles: false, hide_window: false, clean_env: false, breakaway: true }, no_extra),
        ("noconsole+noinherit+noshowflag+nosandbox", SpawnOptions { new_console: false, inherit_handles: false, hide_window: false, clean_env: false, breakaway: false }, no_sandbox),
        // Round 4 (child-spawning): if the job caps the process count, every
        // multi-process Chromium dies but a trivial child and a
        // --single-process browser (no children at all) survive. The trivial
        // cmd probe runs separately in probe_trivial_cmd_and_log.
        ("noconsole+noinherit+noshowflag+singleprocess", SpawnOptions { new_console: false, inherit_handles: false, hide_window: false, clean_env: false, breakaway: false }, single_process),
    ];
    log_spawn_context("b-000000-matrix");
    let mut out = Vec::new();
    for (name, opts, extra) in variants {
        // A panicking probe must never kill the whole matrix: one dead
        // variant is itself a result (and gets logged as such).
        let probed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            probe_spawn_variant(&exe, name, &opts, extra)
        }));
        match probed {
            Ok(r) => out.push(r),
            Err(_) => {
                super::diag::error(
                    "browser-spawn-matrix-variant-panic",
                    "b-000000-matrix",
                    format!("variant={name} panicked before reporting"),
                );
                out.push(SpawnProbeResult {
                    variant: name.to_string(),
                    pid: 0,
                    port: 0,
                    alive: false,
                    exit_code: None,
                    cdp_ready: false,
                    cdp_version: None,
                    elapsed_ms: 0,
                });
            }
        }
    }
    out
}

/// Run the full matrix plus the Chrome-log capture with start/done/failure
/// logging, so a diagnostic experiment can never go silent: either the
/// per-variant lines appear, or a `matrix-failed` / `variant-panic` line
/// says why. Shared by the auto-run on `BROWSER_PROC_EXITED` and the
/// on-demand `octavius_browser_spawn_matrix` command.
#[cfg(windows)]
pub fn run_matrix_and_log(trigger: &str) {
    super::diag::info(
        "browser-spawn-matrix-start",
        "b-000000-matrix",
        format!("trigger={trigger} variants=10 each_10s_timeout approx_110s background=true"),
    );
    let outcome = std::panic::catch_unwind(|| run_spawn_matrix());
    match outcome {
        Ok(results) => {
            let alive = results.iter().filter(|r| r.alive).count();
            let cdp = results.iter().filter(|r| r.cdp_ready).count();
            let winners: Vec<&str> = results
                .iter()
                .filter(|r| r.cdp_ready)
                .map(|r| r.variant.as_str())
                .collect();
            super::diag::info(
                "browser-spawn-matrix-done",
                "b-000000-matrix",
                format!(
                    "trigger={trigger} variants={} alive={alive} cdp_ready={cdp} winners={winners:?}",
                    results.len(),
                ),
            );
        }
        Err(_) => {
            super::diag::error(
                "browser-spawn-matrix-failed",
                "b-000000-matrix",
                format!("trigger={trigger} matrix panicked; no variant results"),
            );
        }
    }
    let tail = std::panic::catch_unwind(capture_chrome_log_tail)
        .unwrap_or_else(|_| "<log capture panicked>".to_string());
    super::diag::info(
        "browser-chrome-log",
        "b-000000-matrix",
        format!("trigger={trigger} chrome_debug.log tail: {tail}"),
    );
}

#[cfg(not(windows))]
pub fn run_spawn_matrix() -> Vec<SpawnProbeResult> {
    Vec::new()
}

#[cfg(windows)]
pub(crate) fn probe_spawn_variant(
    exe: &std::path::Path,
    name: &str,
    opts: &SpawnOptions,
    extra_args: &[String],
) -> SpawnProbeResult {
    let t0 = Instant::now();
    let launch_id = super::diag::new_launch_id("matrix");
    let profile = std::env::temp_dir().join(format!("octavius-spawn-probe-{name}"));
    let _ = std::fs::create_dir_all(&profile);
    let port = free_port().unwrap_or(0);
    if port == 0 {
        return SpawnProbeResult {
            variant: name.to_string(),
            pid: 0,
            port: 0,
            alive: false,
            exit_code: None,
            cdp_ready: false,
            cdp_version: None,
            elapsed_ms: t0.elapsed().as_millis() as u64,
        };
    }
    let mut child = match spawn_browser_process_with(exe, &profile, port, opts, extra_args) {
        Ok(c) => c,
        Err(e) => {
            super::diag::error(
                "browser-spawn-matrix",
                &launch_id,
                format!("variant={name} spawn_failed error={e}"),
            );
            return SpawnProbeResult {
                variant: name.to_string(),
                pid: 0,
                port,
                alive: false,
                exit_code: None,
                cdp_ready: false,
                cdp_version: None,
                elapsed_ms: t0.elapsed().as_millis() as u64,
            };
        }
    };
    let pid = child.id();
    super::diag::info(
        "browser-spawn-matrix-variant-start",
        &launch_id,
        format!("variant={name} pid={pid} port={port}"),
    );
    // Poll up to 10s: record when CDP first answers, then liveness/exit.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut cdp_ready = false;
    while Instant::now() < deadline {
        if CdpClient::probe(port) {
            cdp_ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    // Settle: give a dying process a moment to actually exit so the exit code
    // is the real one, not a race with our kill.
    std::thread::sleep(Duration::from_millis(500));
    let (alive, exit_code) = match child.try_wait() {
        Ok(None) => (true, None),
        Ok(Some(s)) => (false, s.code()),
        Err(_) => (false, None),
    };
    let version = if cdp_ready { cdp_version_identity(port) } else { None };
    let _ = child.kill();
    let _ = child.wait();
    let result = SpawnProbeResult {
        variant: name.to_string(),
        pid,
        port,
        alive,
        exit_code,
        cdp_ready,
        cdp_version: version,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    };
    super::diag::info(
        "browser-spawn-matrix",
        &launch_id,
        format!(
            "variant={name} pid={pid} port={port} alive={alive} exit_code={} cdp_ready={cdp_ready} version={} elapsed_ms={}",
            exit_code.map(|c| c.to_string()).unwrap_or_else(|| "<running>".to_string()),
            result.cdp_version.as_deref().unwrap_or("<no-cdp>"),
            result.elapsed_ms,
        ),
    );
    // Space probes out: Chromium children linger briefly after the kill.
    std::thread::sleep(Duration::from_millis(1000));
    result
}

/// Diagnostic logging-spawn: launch the production recipe once with
/// Chromium's own logging on, wait, then capture the tail of
/// `chrome_debug.log` from the probe profile. This is the only spawn that
/// adds logging flags (they could perturb behavior, so they stay out of the
/// matrix and out of production). Best-effort: returns the log tail or a
/// reason it is unavailable.


#[cfg(windows)]
pub fn capture_chrome_log_tail() -> String {
    let exe = match browser_exe_path() {
        Ok(p) => p,
        Err(e) => return format!("<no runtime: {e}>"),
    };
    let profile = std::env::temp_dir().join("octavius-chrome-log-probe");
    let _ = std::fs::create_dir_all(&profile);
    let port = free_port().unwrap_or(0);
    if port == 0 {
        return "<no free port>".to_string();
    }
    let mut child = match spawn_browser_process_with(
        &exe,
        &profile,
        port,
        &SpawnOptions::production(),
        &["--enable-logging=stderr".to_string(), "--v=0".to_string()],
    ) {
        Ok(c) => c,
        Err(e) => return format!("<spawn failed: {e}>"),
    };
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if CdpClient::probe(port) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    std::thread::sleep(Duration::from_millis(500));
    let log_path = profile.join("chrome_debug.log");
    let tail = std::fs::read_to_string(&log_path)
        .map(|text| {
            let mut lines: Vec<&str> = text.lines().collect();
            if lines.len() > 30 {
                lines = lines[lines.len() - 30..].to_vec();
            }
            lines.join("\n")
        })
        .unwrap_or_else(|e| format!("<no chrome_debug.log: {e}>"));
    let _ = child.kill();
    let _ = child.wait();
    tail
}

#[cfg(not(windows))]
pub fn capture_chrome_log_tail() -> String {
    "<windows-only>".to_string()
}

/// Locate the standalone `chrome_launch_probe` reproducer binary.
///
/// Dev layouts differ (`tauri dev` runs the shell from a shared target dir
/// while plain `cargo` builds use the crate-local one), so probe several
/// spots: beside the running shell first (packaged-correct if ever shipped),
/// then the crate-local dev output.
#[cfg(windows)]
pub(crate) fn reproducer_exe() -> Option<PathBuf> {
    let name = "chrome_launch_probe.exe";
    if let Ok(current) = std::env::current_exe() {
        if let Some(dir) = current.parent() {
            let p = dir.join(name);
            if p.exists() {
                return Some(p);
            }
        }
    }
    if let Ok(td) = std::env::var("CARGO_TARGET_DIR") {
        let p = PathBuf::from(td).join("debug").join(name);
        if p.exists() {
            return Some(p);
        }
    }
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("debug")
        .join(name);
    if p.exists() {
        return Some(p);
    }
    None
}

/// Run the minimal reproducer as our child (it inherits our job membership)
/// and log its single `PROBE_RESULT` line.
///
/// The verdict this produces:
/// - `cdp_ready=true` in-app  -> our `CreateProcessW` usage is the culprit,
///   not the job. Next step: make our spawn byte-identical to the probe's.
/// - same `0x80000003` death -> the job/parent context is the culprit, our
///   API usage is exonerated. Next step: who creates the job and how to
///   launch outside it.
#[cfg(windows)]
pub fn run_reproducer_and_log(trigger: &str) {
    let launch_id = super::diag::new_launch_id("repro");
    let probe = match reproducer_exe() {
        Some(p) => p,
        None => {
            super::diag::error(
                "browser-reproducer",
                &launch_id,
                format!("trigger={trigger} probe binary not found; build with: cargo build -p octavius-tauri-shell --bin chrome_launch_probe"),
            );
            return;
        }
    };
    let exe = match browser_exe_path() {
        Ok(p) => p,
        Err(e) => {
            super::diag::error(
                "browser-reproducer",
                &launch_id,
                format!("trigger={trigger} no runtime: {e}"),
            );
            return;
        }
    };
    let profile = std::env::temp_dir().join("octavius-reproducer");
    let _ = std::fs::create_dir_all(&profile);
    let port = match free_port() {
        Ok(p) => p,
        Err(e) => {
            super::diag::error(
                "browser-reproducer",
                &launch_id,
                format!("trigger={trigger} no free port: {e}"),
            );
            return;
        }
    };
    super::diag::info(
        "browser-reproducer-start",
        &launch_id,
        format!("trigger={trigger} probe={} port={port}", probe.display()),
    );
    let mut probe_cmd = std::process::Command::new(&probe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        probe_cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = match probe_cmd
        .arg("--exe")
        .arg(&exe)
        .arg("--profile")
        .arg(&profile)
        .arg("--port")
        .arg(port.to_string())
        .arg("--stdio")
        .arg("null")
        .arg("--wait-secs")
        .arg("20")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            super::diag::error(
                "browser-reproducer",
                &launch_id,
                format!("trigger={trigger} probe spawn failed: {e}"),
            );
            return;
        }
    };
    // Bounded wait: the probe self-limits to ~20s; reap it by 60s no matter
    // what so a hung probe can never wedge the diagnostics thread.
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut out = String::new();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                use std::io::Read as _;
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut out);
                }
                break;
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(250));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    let line = out
        .lines()
        .find(|l| l.starts_with("PROBE_RESULT"))
        .unwrap_or("<no PROBE_RESULT line>")
        .to_string();
    super::diag::info(
        "browser-reproducer",
        &launch_id,
        format!("trigger={trigger} {line}"),
    );
    if line.contains("cdp_ready=true") {
        super::diag::info(
            "browser-reproducer-verdict",
            &launch_id,
            "Command-style spawn WORKS in-app: our CreateProcessW usage is suspect, not the job",
        );
    } else if line.contains("-2147483645") {
        super::diag::info(
            "browser-reproducer-verdict",
            &launch_id,
            "minimal launcher dies the SAME way in-app: job/parent context is suspect, our API usage exonerated",
        );
    }
}

/// Trivial-child probe: can this job run ANY child process, or is Chromium
/// even getting a chance? Spawns `cmd.exe /c exit 0` with no special flags
/// (stays in our job) and reports its exit code:
/// - exit 0   -> the job allows children; a Chromium-only failure (but note
///   a nearly-full ACTIVE_PROCESS limit could still admit one cmd while
///   refusing Chromium's whole child tree — read with the singleprocess
///   variant, not alone).
/// - failure  -> the job blocks children outright; Chromium is exonerated
///   and the fix is escaping/fixing the job, not Chromium flags.


#[cfg(windows)]
pub(crate) fn probe_trivial_cmd_and_log() {
    use windows::Win32::System::Threading::{
        CreateProcessW, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW,
        WaitForSingleObject,
    };
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::core::PWSTR;
    let launch_id = super::diag::new_launch_id("repro");
    let mut cmdline: Vec<u16> = format!(
        "\"{}\\\\System32\\\\cmd.exe\" /c exit 0",
        std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string())
    )
    .encode_utf16()
    .chain(std::iter::once(0))
    .collect::<Vec<u16>>();
    let mut si = STARTUPINFOW::default();
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut pi = PROCESS_INFORMATION::default();
    let spawned = unsafe {
        CreateProcessW(
            None,
            Some(PWSTR(cmdline.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            None,
            &si,
            &mut pi,
        )
    };
    match spawned {
        Err(e) => {
            super::diag::info(
                "browser-trivial-child-probe",
                &launch_id,
                format!("cmd in-job spawn FAILED error={e} verdict=job-blocks-children"),
            );
        }
        Ok(_) => unsafe {
            let _ = CloseHandle(pi.hThread);
            let waited = WaitForSingleObject(pi.hProcess, 8000) == WAIT_OBJECT_0;
            let mut code: u32 = 0xFFFF_FFFF;
            let _ = windows::Win32::System::Threading::GetExitCodeProcess(
                pi.hProcess,
                &mut code,
            );
            let _ = CloseHandle(pi.hProcess);
            super::diag::info(
                "browser-trivial-child-probe",
                &launch_id,
                format!("cmd in-job spawn OK waited={waited} exit={code} verdict=job-allows-children"),
            );
        },
    }
}

/// Breakaway probe: can ANYTHING escape this job, or is the denial
/// Chromium-specific? Spawns the trivial `cmd.exe /c exit 0` with
/// `CREATE_BREAKAWAY_FROM_JOB`:
/// - exit 0            -> breakaway works in principle; the Chromium denial
///   needs a different explanation (e.g. its own sandbox/job setup).
/// - access denied     -> the job forbids breakaway outright (or the token
///   lacks the right); escaping via this flag is off the table.
/// - another error     -> logged verbatim for triage.
#[cfg(windows)]
pub(crate) fn probe_breakaway_cmd_and_log() {
    use windows::Win32::System::Threading::{
        CreateProcessW, CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW,
        PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
    };
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::core::PWSTR;
    let launch_id = super::diag::new_launch_id("repro");
    let mut cmdline: Vec<u16> = format!(
        "\"{}\\\\System32\\\\cmd.exe\" /c exit 0",
        std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string())
    )
    .encode_utf16()
    .chain(std::iter::once(0))
    .collect::<Vec<u16>>();
    let mut si = STARTUPINFOW::default();
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut pi = PROCESS_INFORMATION::default();
    let spawned = unsafe {
        CreateProcessW(
            None,
            Some(PWSTR(cmdline.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_BREAKAWAY_FROM_JOB | CREATE_NO_WINDOW,
            None,
            None,
            &si,
            &mut pi,
        )
    };
    match spawned {
        Err(e) => {
            super::diag::info(
                "browser-breakaway-probe",
                &launch_id,
                format!("cmd breakaway spawn FAILED error={e} verdict=job-forbids-breakaway-or-access-denied"),
            );
        }
        Ok(_) => unsafe {
            let _ = CloseHandle(pi.hThread);
            let waited = WaitForSingleObject(pi.hProcess, 8000) == WAIT_OBJECT_0;
            let mut code: u32 = 0xFFFF_FFFF;
            let _ = windows::Win32::System::Threading::GetExitCodeProcess(
                pi.hProcess,
                &mut code,
            );
            let _ = CloseHandle(pi.hProcess);
            super::diag::info(
                "browser-breakaway-probe",
                &launch_id,
                format!("cmd breakaway spawn OK waited={waited} exit={code} verdict=breakaway-works-chromium-denial-needs-other-explanation"),
            );
        },
    }
}

#[cfg(not(windows))]
pub fn run_reproducer_and_log(trigger: &str) {
    super::diag::info(
        "browser-reproducer",
        "b-000000-repro",
        format!("trigger={trigger} windows-only"),
    );
}

/// Whether THIS process sits in a Windows job object. The production spawn
/// path consults this: inside a job we prefer the WMI broker (outside the
/// job), outside a job we keep the direct spawn that is proven there.
#[cfg(windows)]
pub(crate) fn in_job_self() -> bool {
    unsafe {
        use windows::Win32::System::JobObjects::IsProcessInJob;
        use windows::Win32::System::Threading::GetCurrentProcess;
        let mut result = windows::core::BOOL(0);
        IsProcessInJob(GetCurrentProcess(), None, &mut result)
            .is_ok()
            && result.as_bool()
    }
}

/// Tiny dependency-free base64 (standard alphabet) for the `-EncodedCommand`
/// broker call. Tested in `tests` below; hand-rolled so the shell gains no
/// new dependency for one diagnostic-turned-launch path.
#[cfg(windows)]
pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    const ALPHA: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHA[((n >> 18) & 63) as usize] as char);
        out.push(ALPHA[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHA[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ALPHA[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Spawn Chromium OUTSIDE our job object via a WMI broker.
///
/// WHY: when this process runs inside a restrictive job (observed:
/// `in_job=true` under `tauri dev`, breakaway denied with 0x80070005) every
/// direct child inherits that job and Chromium 157 dies at startup with
/// STATUS_BREAKPOINT before any window/CDP/log output — in ALL flag, env
/// and sandbox configurations, while the identical binary thrives from a
/// permissive context. WMI's provider host lives outside our job, so a
/// `Win32_Process.Create` child starts clean: same user, same session,
/// interactive desktop.
///
/// HOW: `powershell.exe -EncodedCommand <base64>` runs
/// `Invoke-CimMethod Win32_Process Create` with the byte-identical Chromium
/// command line and prints `BROKER_PID=<n>`. We then `OpenProcess` the PID
/// and verify its creation time is newer than our attempt start (PID-reuse
/// guard) before wrapping it in the usual `BrowserProc` — kill/wait/HWND
/// discovery all work on the handle exactly as before.
///
/// Failure (no powershell, WMI blocked, bad PID, stale creation time) is an
/// `Err` and the caller falls back to the direct spawn: never worse than
/// today, and every step is diag-logged.



#[cfg(not(windows))]
pub fn run_reproducer_and_log(trigger: &str) {
    super::diag::info(
        "browser-reproducer",
        "b-000000-repro",
        format!("trigger={trigger} windows-only"),
    );
}



/// verdicts. Unlike `find_browser_hwnd_by_pid` (which returns only the
/// winner), this is the failure evidence: on `BROWSER_HWND_FAILED` it tells
/// us whether Chromium never created a window, created one we rejected, or
/// created it under a different PID.
#[cfg(windows)]
pub(crate) fn enumerate_windows_for_pid(pid: u32) -> Vec<WindowEvidence> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, GWL_STYLE, WS_CAPTION,
    };
    struct Ctx {
        pid: u32,
        out: Vec<WindowEvidence>,
    }
    let mut ctx = Box::new(Ctx { pid, out: Vec::new() });
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut Ctx) };
        let mut wpid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut wpid)) };
        if wpid != ctx.pid {
            return BOOL(1);
        }
        let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
        let mut class_buf = [0u16; 256];
        let n = unsafe { GetClassNameW(hwnd, &mut class_buf) };
        let class = String::from_utf16_lossy(&class_buf[..n as usize]);
        let tlen = unsafe { GetWindowTextLengthW(hwnd) };
        let mut tbuf = vec![0u16; (tlen.max(0) + 1) as usize];
        let t = unsafe { GetWindowTextW(hwnd, &mut tbuf) };
        let title: String = String::from_utf16_lossy(&tbuf[..t as usize])
            .chars()
            .take(80)
            .collect();
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
        let mut rect = RECT::default();
        let area = if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
            ((rect.right - rect.left).max(0) as i64) * ((rect.bottom - rect.top).max(0) as i64)
        } else {
            -1
        };
        let verdict = if !visible {
            "reject:hidden".to_string()
        } else if class != "Chrome_WidgetWin_1" {
            format!("reject:class={class}")
        } else if tlen == 0 {
            "reject:empty-title".to_string()
        } else if style & WS_CAPTION.0 == 0 {
            "reject:no-caption".to_string()
        } else {
            "accept:candidate".to_string()
        };
        ctx.out.push(WindowEvidence {
            hwnd: hwnd.0 as isize,
            class,
            title,
            visible,
            style,
            area,
            verdict,
        });
        BOOL(1)
    }
    let _ = unsafe { EnumWindows(Some(callback), LPARAM(&mut *ctx as *mut Ctx as isize)) };
    ctx.out
}

/// Alive + exit-code probe that never panics on a poisoned lock.
pub(crate) fn process_status(host: &Arc<Shared>) -> (bool, Option<i32>) {
    match host
        .process
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
    {
        Some(c) => match c.try_wait() {
            Ok(None) => (true, None),
            Ok(Some(s)) => (false, s.code()),
            Err(_) => (false, None),
        },
        None => (false, None),
    }
}

/// Best-effort `/json/version` identity (browser string + version). Never
/// fails the caller; `None` simply means CDP was not answering at that moment.
pub(crate) fn cdp_version_identity(port: u16) -> Option<String> {
    CdpClient::probe(port)
        .then(|| CdpClient::new(port, mpsc::channel().0, Default::default()).version().ok())
        .flatten()
        .map(|v| {
            let browser = v.get("Browser").and_then(|x| x.as_str()).unwrap_or("?");
            let proto = v.get("Protocol-Version").and_then(|x| x.as_str()).unwrap_or("?");
            format!("{browser} proto={proto}")
        })
}

/// Current diagnostic snapshot for the panel + terminal.
pub fn diag_snapshot(host: &Arc<Shared>) -> BrowserDiagSnapshot {
    let pid = host.bringup_pid.load(Ordering::SeqCst);
    let port = host.bringup_port.load(Ordering::SeqCst) as u16;
    let (alive, exit_code) = process_status(host);
    let inner = host.lock();
    let hwnd = *host.hwnd.lock().unwrap_or_else(|e| e.into_inner());
    let snap = BrowserDiagSnapshot {
        launch_id: host
            .last_launch_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
        exe: host
            .last_exe
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
        pid,
        port,
        profile_dir: inner.profile.as_ref().map(|p| p.to_string_lossy().into_owned()),
        process_alive: alive,
        exit_code,
        cdp_ready: if port == 0 { false } else { CdpClient::probe(port) },
        cdp_error: host
            .cdp_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
        browser_version: if port == 0 { None } else { cdp_version_identity(port) },
        hwnd: hwnd.map(|v| v as i64),
        visible: inner.visible,
        live: inner.live,
        last_error: host
            .last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
        last_ensure_ms: host.last_ensure_ms.load(Ordering::SeqCst),
        session_generation: host.session_generation.load(Ordering::SeqCst),
    };
    drop(inner);
    snap
}
