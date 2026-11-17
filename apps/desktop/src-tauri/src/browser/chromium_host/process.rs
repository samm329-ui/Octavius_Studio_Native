#![allow(non_snake_case)]

use super::*;
use std::ffi::c_void;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::browser::host::{
    self,
};

// ---------------------------------------------------------------------------
// Process / window management
// ---------------------------------------------------------------------------

/// Structural completeness: the files Chromium fatally needs beside its
/// exe. Proven Oct 2026: a deployed copy with `chrome.exe` present but the
/// locale tree flattened (`en-US.pak` at top level, `locales/` empty — how
/// the Tauri `browser-runtime/**/*` staging left it) makes Chromium execute
/// an `int3` in `chrome.dll` before any window/CDP/log output, surfacing as
/// `BROWSER_PROC_EXITED` 0x80000003. `chrome.exe` existing is NOT enough;
/// every candidate below must pass this before it may launch.
pub(crate) fn runtime_dir_is_complete(exe_path: &std::path::Path) -> bool {
    let Some(dir) = exe_path.parent() else {
        return false;
    };
    ["chrome.dll", "resources.pak", "icudtl.dat"]
        .iter()
        .all(|f| dir.join(f).exists())
        && dir.join("locales").join("en-US.pak").exists()
}

/// Which required files are missing next to `exe_path`, for the error text.
pub(crate) fn missing_runtime_files(exe_path: &std::path::Path) -> Vec<String> {
    let Some(dir) = exe_path.parent() else {
        return vec!["<no parent dir>".to_string()];
    };
    let mut missing: Vec<String> = ["chrome.dll", "resources.pak", "icudtl.dat"]
        .iter()
        .filter(|f| !dir.join(f).exists())
        .map(|f| f.to_string())
        .collect();
    if !dir.join("locales").join("en-US.pak").exists() {
        missing.push("locales/en-US.pak".to_string());
    }
    missing
}

pub(crate) fn browser_exe_path() -> Result<PathBuf, String> {
    // 1. Explicit override (only when a developer really means it).
    if let Ok(path) = std::env::var("OCTAVIUS_BROWSER_EXE") {
        let path = PathBuf::from(path);
        if path.exists() {
            return Ok(path);
        }
        return Err(format!(
            "{} ({}): OCTAVIUS_BROWSER_EXE points at {}, which does not exist",
            host::BROWSER_BAD_OVERRIDE,
            host::HOST_ENV_FAILED,
            path.display()
        ));
    }

    // Tracks incomplete neighbor copies for the error below: a flattened
    // deploy must never silently win over the good source copy, and in a
    // packaged build (no source fallback) it must name the missing files.
    let mut incomplete: Vec<String> = Vec::new();

    // 2. Packaged location: <exe-dir>/browser/chrome.exe OR chromium.exe.
    //    The manifest lists which one (chrome.exe for Chromium for Testing);
    //    both are accepted because old packages in the wild may still ship
    //    chromium.exe. This is the only location in a packaged install.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for exe_name in ["browser/chrome.exe", "browser/chromium.exe"] {
                let candidate = dir.join(exe_name);
                if candidate.exists() {
                    if runtime_dir_is_complete(&candidate) {
                        return Ok(candidate);
                    }
                    incomplete.push(format!(
                        "{} (missing {})",
                        candidate.display(),
                        missing_runtime_files(&candidate).join(", ")
                    ));
                }
            }
        }
    }

    // 3. Development location: the ONLY alternative, pinned to the repo via
    //    CARGO_MANIFEST_DIR at compile time so a non-default checkout still
    //    works. Exactly ONE path — there is deliberately no other fallback.
    //    Checked for completeness too: whatever flattened the neighbor copy
    //    once can flatten the source, and launching it would 0x80000003.
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("browser-runtime")
        .join("chrome.exe");
    if dev.exists() {
        if runtime_dir_is_complete(&dev) {
            return Ok(dev);
        }
        incomplete.push(format!(
            "{} (missing {})",
            dev.display(),
            missing_runtime_files(&dev).join(", ")
        ));
    }

    let mut err = format!(
        "{} ({}): no COMPLETE browser runtime found (set OCTAVIUS_BROWSER_EXE or place chrome.exe in apps/desktop/src-tauri/browser-runtime) current_exe_dir={} dev_path={}",
        host::BROWSER_NO_RUNTIME,
        host::HOST_ENV_FAILED,
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|p| p.display().to_string()))
            .unwrap_or_else(|| "<unknown>".to_string()),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("browser-runtime")
            .join("chrome.exe")
            .display()
    );
    if !incomplete.is_empty() {
        err.push_str(&format!(
            "; incomplete copies skipped (repair or delete them): {}",
            incomplete.join(" | ")
        ));
    }
    Err(err)
}

pub(crate) fn free_port() -> Result<u16, String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("{}: port alloc failed: bind 127.0.0.1:0: {e}", host::BROWSER_PORT_ALLOC_FAILED))?;
    listener
        .local_addr()
        .map(|addr| addr.port())
        .map_err(|e| format!("{}: port alloc failed: {e}", host::BROWSER_PORT_ALLOC_FAILED))
}



/// Spawn Chromium with the production recipe (Windows): fresh hidden console,
/// inheritable handles, stdio inherited (never NUL/pipe/file/redirected).
/// Returns the owned process + pid. Non-Windows keeps plain `Command`.
pub(crate) fn spawn_browser_process(
    exe: &std::path::Path,
    profile: &std::path::Path,
    port: u16,
) -> Result<BrowserProc, String> {
    #[cfg(windows)]
    {
        return spawn_browser_process_with(
            exe,
            profile,
            port,
            &SpawnOptions::production(),
            &[],
        );
    }
    #[cfg(not(windows))]
    {
        let args = chromium_args(profile, port, &[]);
        Command::new(exe)
            .args(&args)
            .spawn()
            .map_err(|e| {
                format!(
                    "{} ({}): spawn browser exe={} profile={} port={port}: {e}",
                    host::BROWSER_SPAWN_FAILED,
                    host::HOST_ENV_FAILED,
                    exe.display(),
                    profile.display()
                )
            })
    }
}

/// The exact Chromium argument vector. Single authority so the direct
/// spawn, the matrix, the reproducer and the WMI broker all launch
/// byte-identical command lines — a launch difference can never again hide
/// inside a duplicated arg list.
pub(crate) fn chromium_args(
    profile: &std::path::Path,
    port: u16,
    extra_args: &[String],
) -> Vec<String> {
    let mut args = vec![
        format!("--user-data-dir={}", profile.to_string_lossy()),
        format!("--remote-debugging-port={port}"),
        "--remote-debugging-address=127.0.0.1".to_string(),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--disable-sync".to_string(),
        "--disable-search-engine-choice-screen".to_string(),
        "--disable-features=TranslateUI".to_string(),
    ];
    args.extend(extra_args.iter().cloned());
    args
}

/// Render the full Windows command line for logging/comparison (the quoted
/// exe followed by the args). The direct spawn builds its UTF-16 command
/// line the same way; the broker passes this exact string to WMI.
#[cfg(windows)]
pub(crate) fn chromium_cmdline(exe: &std::path::Path, args: &[String]) -> String {
    let mut s = String::new();
    s.push('"');
    s.push_str(&exe.to_string_lossy());
    s.push('"');
    for a in args {
        s.push(' ');
        if a.contains(' ') {
            s.push('"');
            s.push_str(a);
            s.push('"');
        } else {
            s.push_str(a);
        }
    }
    s
}



#[cfg(windows)]
pub(crate) fn spawn_browser_process_with(
    exe: &std::path::Path,
    profile: &std::path::Path,
    port: u16,
    opts: &SpawnOptions,
    extra_args: &[String],
) -> Result<BrowserProc, String> {
    let args = chromium_args(profile, port, extra_args);
    {
        use windows::Win32::System::Threading::{
            CreateProcessW, CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_CONSOLE,
            CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION, STARTUPINFOW,
            STARTF_USESHOWWINDOW,
        };
        use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
        use windows::core::PWSTR;
        // Quote exe + each arg: profile paths contain spaces.
        let mut cmdline: Vec<u16> = Vec::new();
        let push_quoted = |buf: &mut Vec<u16>, s: &str| {
            buf.push(b'"' as u16);
            buf.extend(s.encode_utf16());
            buf.push(b'"' as u16);
            buf.push(b' ' as u16);
        };
        push_quoted(&mut cmdline, &exe.to_string_lossy());
        for a in &args {
            // Args carry their own `=` values; quote only when spaces present.
            if a.contains(' ') {
                push_quoted(&mut cmdline, a);
            } else {
                cmdline.extend(a.encode_utf16());
                cmdline.push(b' ' as u16);
            }
        }
        cmdline.push(0);
        let mut si = STARTUPINFOW::default();
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        if opts.hide_window {
            si.dwFlags = STARTF_USESHOWWINDOW;
            si.wShowWindow = SW_HIDE.0 as u16;
        }
        let mut pi = PROCESS_INFORMATION::default();
        let mut flags = if opts.new_console {
            CREATE_NEW_CONSOLE
        } else {
            windows::Win32::System::Threading::PROCESS_CREATION_FLAGS(0)
        };
        if opts.breakaway {
            flags |= CREATE_BREAKAWAY_FROM_JOB;
        }
        // Minimal environment for the clean_env probe: only what Windows and
        // Chromium need to locate the system and temp. Built as a UTF-16
        // double-null-terminated block, hence CREATE_UNICODE_ENVIRONMENT.
        // Values are OS-provided (SystemRoot/TEMP/...), never user secrets.
        let clean_env_block: Option<Vec<u16>> = if opts.clean_env {
            let sysroot =
                std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
            let mut pairs: Vec<String> = vec![format!("SystemRoot={sysroot}")];
            // Deliberately generous: the point is to remove toolchain
            // stowaways (npm_*, CARGO_*, TAURI_*, ...), not to find the
            // smallest viable env. A missing var must never be the reason
            // this probe dies, or a death here falsely eliminates env.
            for key in [
                "TEMP",
                "TMP",
                "USERPROFILE",
                "LOCALAPPDATA",
                "APPDATA",
                "ProgramData",
                "HOMEDRIVE",
                "HOMEPATH",
                "USERNAME",
                "COMPUTERNAME",
                "OS",
                "PROCESSOR_ARCHITECTURE",
                "NUMBER_OF_PROCESSORS",
            ] {
                if let Ok(v) = std::env::var(key) {
                    // USERNAME/COMPUTERNAME stay in-PROCESS only: they are
                    // never logged (log_spawn_context records names+lengths).
                    pairs.push(format!("{key}={v}"));
                }
            }
            if let Ok(pf) = std::env::var("ProgramFiles") {
                pairs.push(format!("ProgramFiles={pf}"));
            }
            pairs.push(format!("PATH={sysroot}\\System32"));
            let mut block: Vec<u16> = Vec::new();
            for p in &pairs {
                block.extend(p.encode_utf16());
                block.push(0);
            }
            block.push(0);
            Some(block)
        } else {
            None
        };
        let mut clean_env_block = clean_env_block;
        let env_ptr = clean_env_block
            .as_mut()
            .map(|b| b.as_mut_ptr() as *mut c_void);
        let flags = if clean_env_block.is_some() {
            flags | CREATE_UNICODE_ENVIRONMENT
        } else {
            flags
        };
        unsafe {
            // Handles are NOT inherited in production (false): the child gets
            // its stdio from its fresh hidden console. Inheriting the parent's
            // stdio crashed Chromium at startup with STATUS_BREAKPOINT
            // (0x80000003) whenever the parent's stdio were pipes — always
            // true under `tauri dev`. Explorer launches Chrome with
            // inherit=false too, so Chromium's own children
            // (renderer/GPU/crashpad) are unaffected: Chromium creates the IPC
            // handles they inherit itself.
            CreateProcessW(
                None,
                Some(PWSTR(cmdline.as_mut_ptr())),
                None,
                None,
                opts.inherit_handles, // no handle inheritance: fresh-console stdio, never our pipes
                flags,
                env_ptr.map(|p| p as *const c_void),
                None,
                &si,
                &mut pi,
            )
            .map_err(|e| {
                format!(
                    "{} ({}): spawn browser exe={} profile={} port={port}: {e}",
                    host::BROWSER_SPAWN_FAILED,
                    host::HOST_ENV_FAILED,
                    exe.display(),
                    profile.display()
                )
            })?;
            // We own the process handle; the thread handle is unused.
            windows::Win32::Foundation::CloseHandle(pi.hThread).ok();
            Ok(BrowserProc {
                handle: pi.hProcess.0 as isize,
                pid: pi.dwProcessId,
            })
        }
    }
}



#[cfg(windows)]
pub(crate) fn spawn_via_wmi_broker(
    exe: &std::path::Path,
    profile: &std::path::Path,
    port: u16,
    launch_id: &str,
) -> Result<BrowserProc, String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_ACCESS_RIGHTS,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };
    // SYNCHRONIZE (0x100000) has no windows-crate import on this feature set;
    // compose it manually: query + wait + terminate, nothing more.
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let t0 = Instant::now();
    let cmdline = chromium_cmdline(exe, &chromium_args(profile, port, &[]));
    // Single quotes are PowerShell-safe once doubled; paths/args otherwise
    // travel verbatim inside the base64 blob (no shell quoting layer at all).
    let ps = format!(
        "$r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{{ CommandLine = '{}' }}; if ($r.ReturnValue -ne 0) {{ Write-Output \"BROKER_ERROR=$($r.ReturnValue)\"; exit 1 }}; Write-Output (\"BROKER_PID=\" + $r.ProcessId)",
        cmdline.replace('\'', "''")
    );
    let utf16: Vec<u8> = ps
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let encoded = base64_encode(&utf16);
    let sysroot =
        std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let powershell = format!("{sysroot}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe");
    let mut child = std::process::Command::new(&powershell);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        child.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = child
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-EncodedCommand")
        .arg(&encoded)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("broker powershell spawn failed: {e}"))?;
    // Bounded: CIM round-trip is ~1-3s; 30s cap, then kill and fall back.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut stdout_text = String::new();
    let broker_exit = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                use std::io::Read as _;
                if let Some(mut o) = child.stdout.take() {
                    let _ = o.read_to_string(&mut stdout_text);
                }
                break Some(status.code());
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(200));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let pid: u32 = stdout_text
        .lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("BROKER_PID=")
                .and_then(|n| n.trim().parse().ok())
        })
        .ok_or_else(|| {
            format!(
                "broker gave no PID (exit={broker_exit:?} out={stdout_text:?}); falling back to direct spawn"
            )
        })?;
    let handle = unsafe {
        OpenProcess(
            PROCESS_ACCESS_RIGHTS(
                PROCESS_QUERY_LIMITED_INFORMATION.0 | PROCESS_TERMINATE.0 | SYNCHRONIZE,
            ),
            false,
            pid,
        )
    }
    .map_err(|e| format!("OpenProcess({pid}) failed: {e}"))?;
    // PID-reuse guard: the brokered process must have started after WE began
    // (not some older recycled PID).
    let fresh = unsafe {
        let mut creation = std::mem::zeroed::<windows::Win32::Foundation::FILETIME>();
        let mut _exit = std::mem::zeroed::<windows::Win32::Foundation::FILETIME>();
        let mut _kernel = std::mem::zeroed::<windows::Win32::Foundation::FILETIME>();
        let mut _user = std::mem::zeroed::<windows::Win32::Foundation::FILETIME>();
        if GetProcessTimes(
            handle,
            &mut creation,
            &mut _exit,
            &mut _kernel,
            &mut _user,
        )
        .is_err()
        {
            false
        } else {
            let ticks =
                ((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64;
            // FILETIME ticks are 100ns since 1601-01-01; SystemTime is 100ns
            // since the same epoch scaled: convert via UNIX_EPOCH offset.
            const EPOCH_DIFF_100NS: u64 = 11_644_473_600 * 10_000_000;
            let created_ms = ticks.saturating_sub(EPOCH_DIFF_100NS) / 10_000;
            let attempt_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
                .saturating_sub(t0.elapsed().as_millis() as u64)
                .saturating_sub(5_000);
            created_ms >= attempt_ms
        }
    };
    if !fresh {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Err(format!(
            "broker PID {pid} looks recycled (creation time predates attempt); falling back to direct spawn"
        ));
    }
    super::diag::info(
        "browser-spawn-path",
        launch_id,
        format!("path=wmi-broker pid={pid} port={port} broker_ms={}", t0.elapsed().as_millis()),
    );
    Ok(BrowserProc {
        handle: handle.0 as isize,
        pid,
    })
}

#[cfg(not(windows))]
pub(crate) fn spawn_for_session(
    exe: &std::path::Path,
    profile: &std::path::Path,
    port: u16,
    _launch_id: &str,
) -> Result<BrowserProc, String> {
    spawn_browser_process(exe, profile, port)
}

/// Session-aware spawn for production `ensure`.
///
/// `use_broker=false` is the direct spawn (fast, proven outside jobs);
/// `use_broker=true` goes through the WMI broker (outside our job) and falls
/// back to direct if the broker itself fails. The caller (`ensure`) tries
/// direct first and broker on retry; the chosen path is always diag-logged.
#[cfg(windows)]
pub(crate) fn spawn_for_session(
    exe: &std::path::Path,
    profile: &std::path::Path,
    port: u16,
    launch_id: &str,
    use_broker: bool,
) -> Result<BrowserProc, String> {
    if !use_broker {
        super::diag::info(
            "browser-spawn-path",
            launch_id,
            "path=direct reason=attempt-direct-first",
        );
        return spawn_browser_process(exe, profile, port);
    }
    match spawn_via_wmi_broker(exe, profile, port, launch_id) {
        Ok(child) => Ok(child),
        Err(fallback_reason) => {
            super::diag::warn(
                "browser-spawn-path",
                launch_id,
                format!("path=direct-fallback reason={fallback_reason}"),
            );
            spawn_browser_process(exe, profile, port)
        }
    }
}
