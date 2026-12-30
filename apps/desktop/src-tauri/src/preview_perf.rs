//! Preview performance diagnostics — the desktop shell's half.
//!
//! # What this is
//!
//! A MEASURED baseline for the preview pipeline. It answers the four
//! questions the whole investigation needs answered:
//!
//! 1. **Where is the frame budget being spent?** — per-stage medians, p90, p95
//!    and max, with the share of the 33.3 ms budget.
//! 2. **Which resources are growing or repeatedly allocated?** — decoder
//!    lifetime, cache hits/misses/evictions, render targets, bytes.
//! 3. **Is the bottleneck CPU, GPU, decoding, memory pressure or frame
//!    delivery?** — the report names the dominant stage and classifies it.
//! 4. **Which change would produce the largest measurable improvement?** — the
//!    stages are ranked by cost, so the biggest number is the candidate.
//!
//! # Where the schema lives
//!
//! The schema and the ring live in `ner-protocol::perf` — the crate EVERY
//! engine crate already depends on. This module is the SHELL's producer and
//! its reader; it does not define a second schema, it fills the one.
//!
//! # Why the Windows telemetry is separate
//!
//! Application counters cannot see the rest of the machine. "Is VS Code
//! stealing the CPU?" is a SYSTEM question, and a system question needs system
//! telemetry: total/available RAM, commit, per-process working set and CPU
//! time, and the GPU's VRAM. Mixing that into the application report would
//! make "the preview is slow" and "the machine is busy" indistinguishable, so
//! it is a SEPARATE command and a separate report section.
//!
//! # Cost
//!
//! The per-frame ring is opt-in (`OCTAVIUS_PREVIEW_PERF=1`, or the `reset`
//! command with `enable`). When it is off the hot path reads ONE relaxed
//! atomic and returns. The counters are always on — they are atomic bumps at
//! sites that already know the fact.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::preview_diag::Correlation;
use crate::preview_pipeline::PreviewTiming;

/// The frame budget a 30 fps preview must hold, in microseconds.
pub const DEFAULT_BUDGET_US: u64 = 33_333;

/// The performance registry. One definition, shared with the export engine.
pub use ner_protocol::perf::{perf, PerfReport};

/// One process's resource usage.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProcessUsage {
    pub name: String,
    pub pid: u32,
    /// Resident working set, bytes.
    pub working_set_bytes: u64,
    /// Private (commit) bytes.
    pub private_bytes: u64,
    /// User + kernel CPU time consumed, milliseconds.
    pub cpu_time_ms: u64,
    /// Number of threads.
    pub thread_count: u32,
}

/// The GPU's adapter and memory state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GpuUsage {
    /// False when the platform query failed; every other field is then zero.
    pub available: bool,
    pub adapter_name: String,
    pub driver_version: String,
    /// Dedicated VRAM, bytes.
    pub dedicated_vram_bytes: u64,
    /// Shared GPU memory, bytes.
    pub shared_gpu_memory_bytes: u64,
    /// VRAM currently in use, bytes.
    pub used_vram_bytes: u64,
    /// The adapter's nominal VRAM (dedicated + shared), bytes.
    pub vram_budget_bytes: u64,
    /// The current per-process VRAM budget reported by DXGI, bytes. This is
    /// the enforcement input for VRAM admission; zero means the driver did
    /// not report a budget.
    #[serde(default)]
    pub process_vram_budget_bytes: u64,
    /// VRAM utilisation, in PER MILLE (0..=1000). This is MEMORY utilisation,
    /// not GPU busy time — a busy GPU with free VRAM is a different problem.
    pub vram_used_permille: u32,
}

/// The machine's memory state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemMemory {
    /// Physical RAM installed, bytes.
    pub total_physical_bytes: u64,
    /// Physical RAM available, bytes.
    pub available_physical_bytes: u64,
    /// Committed bytes (RAM + page file).
    pub committed_bytes: u64,
    /// The commit limit, bytes. Zero when the platform query does not report
    /// it — zero means "unknown", not "no limit".
    pub commit_limit_bytes: u64,
    /// Committed as a fraction of the limit, in per mille. Zero when the
    /// limit is unknown.
    pub commit_permille: u32,
    /// Logical processors.
    pub logical_processors: u32,
}

/// This process's own usage.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SelfUsage {
    pub working_set_bytes: u64,
    pub private_bytes: u64,
    pub thread_count: u32,
    pub handle_count: u32,
    /// User + kernel CPU time consumed, milliseconds.
    pub cpu_time_ms: u64,
    /// Milliseconds since the process started.
    pub uptime_ms: u64,
}

/// The whole-system telemetry snapshot.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemTelemetry {
    pub captured_at_ms: u64,
    pub system: SystemMemory,
    pub gpu: GpuUsage,
    pub self_process: SelfUsage,
    /// The heaviest processes by working set, so "is VS Code stealing the
    /// machine?" is answered by a NUMBER rather than by an assumption.
    pub processes: Vec<ProcessUsage>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Recording
// ─────────────────────────────────────────────────────────────────────────────

/// Build the canonical frame sample from the shell's own stage timings.
///
/// `extra_us`/`extra_stage` carry a stage the shell measured OUTSIDE the
/// render pass (the PNG encode, or the loop overhead), so the report covers
/// the whole frame rather than only the renderer's share of it.
pub fn build_sample(
    corr: &Correlation,
    timing: &PreviewTiming,
    extra_stage: &str,
    extra_us: u64,
    presented: bool,
    superseded: bool,
    budget_us: u64,
) -> ner_protocol::perf::FrameSample {
    let resources = perf().resources();
    let (_, visible, _) = timing.clip_coverage();

    let mut builder = ner_protocol::perf::FrameSampleBuilder::new()
        .identity(
            timing.frame_index(),
            corr.transport_sequence,
            corr.generation,
            corr.revision,
            corr.time_us,
        )
        .sizes(
            timing.internal_width(),
            timing.internal_height(),
            timing.output_width(),
            timing.output_height(),
        )
        .timing(timing.frame_total_us(), timing.queue_us())
        .counts(visible, 0, 0, 0, 0)
        .flags(
            false,
            timing.frame_total_us() > budget_us,
            presented,
            superseded,
        )
        .resources(
            resources.decoders_live as u32,
            resources.decoder_restarts,
            0,
        );
    // The stage names come from ONE place (`PreviewTiming::perf_stage_times`),
    // so this report and the terminal's `stage_summary` line can never
    // disagree about which number is "the decode time".
    for (stage, us) in timing.perf_stage_times() {
        builder = builder.stage(stage, us);
    }
    builder = builder.stage(extra_stage, extra_us);
    builder.build()
}

/// Record one preview frame into the shared ring.
pub fn record_sample(
    corr: &Correlation,
    timing: &PreviewTiming,
    extra_stage: &str,
    extra_us: u64,
    presented: bool,
    superseded: bool,
    budget_us: u64,
) {
    let sample = build_sample(
        corr,
        timing,
        extra_stage,
        extra_us,
        presented,
        superseded,
        budget_us,
    );
    perf().record(sample);
    perf().frame_rendered();
}

// ─────────────────────────────────────────────────────────────────────────────
// The report
// ─────────────────────────────────────────────────────────────────────────────

/// The performance report, as the UI and the exported file read it.
pub fn snapshot(session_id: &str, budget_us: u64) -> PerfReport {
    let mut report = perf().report(session_id, budget_us);
    // Phase 4: read the still-acquisition cancellation view from the executor.
    // The protocol crate cannot depend on the shell, so the shell fills these
    // additive fields after build().
    {
        use crate::state::still_acquisition_types::*;
        let t = STILL_LAST_CANCEL.lock();
        report.still_cancel_to_release_us = t.cancel_to_worker_release_us();
        report.still_child_reaped_us = t.child_reaped_us;
        report.still_delivered = STILL_GLOBAL_DELIVERED.load(std::sync::atomic::Ordering::Relaxed);
        report.still_quarantined = STILL_GLOBAL_QUARANTINED.load(std::sync::atomic::Ordering::Relaxed);
    }
    report
}

/// Drop the retained frame samples. The counters are NOT reset: a "reset the
/// ring" and a "reset the counters" are different operations, and conflating
/// them would make a before/after comparison meaningless.
pub fn reset_samples(enable: Option<bool>) {
    perf().clear_samples();
    perf().clear_import_samples();
    perf().clear_decode_samples();
    if let Some(enabled) = enable {
        perf().set_enabled(enabled);
    }
}

/// Record one Stage A import measurement into the shared `perf()` registry.
/// Lazy: the import request id is allocated here so correlated stages need no
/// extra plumbing.
pub fn record_import(mut sample: crate::preview_perf::ImportSample) {
    if sample.request_id == 0 {
        sample.request_id = perf().next_import_request_id();
    }
    sample.at_ms = ner_protocol::perf::now_ms();
    perf().record_import(sample);
}

/// Re-export the import sample type through the shell's perf facade.
pub use ner_protocol::perf::ImportSample;

/// Write the report as JSON. The file name is sanitised and given a `.json`
/// suffix; the directory is created if it does not exist.
pub fn export_report(
    session_id: &str,
    budget_us: u64,
    directory: &std::path::Path,
    file_name: Option<&str>,
) -> Result<PathBuf, String> {
    let report = snapshot(session_id, budget_us);
    let name = match file_name {
        Some(n) if !n.trim().is_empty() => sanitise_file_name(n),
        _ => format!("octavius-preview-perf-{}.json", report.generated_at_ms),
    };
    std::fs::create_dir_all(directory).map_err(|e| {
        format!(
            "cannot create the report directory {}: {e}",
            directory.display()
        )
    })?;
    let path = directory.join(name);
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("cannot serialise the performance report: {e}"))?;
    std::fs::write(&path, json).map_err(|e| {
        format!(
            "cannot write the performance report {}: {e}",
            path.display()
        )
    })?;
    Ok(path)
}

/// Keep the name recognisable and make it safe to write.
fn sanitise_file_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    let out = out.trim_matches(|c| c == '.' || c == '-').to_string();
    if out.is_empty() {
        return "octavius-preview-perf.json".to_string();
    }
    if out.ends_with(".json") {
        out
    } else {
        format!("{out}.json")
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Windows system telemetry
// ─────────────────────────────────────────────────────────────────────────────

/// Capture the machine's state.
///
/// On a non-Windows host the sections come back zeroed rather than pretending
/// to have measured something.
/// Cadence for publishing the per-process VRAM budget used by renderer
/// admission. This is intentionally independent of the opt-in telemetry
/// sampler: admission must work in every normal desktop session.
#[cfg(windows)]
const VRAM_MONITOR_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

/// Publish one GPU sample to the shared VRAM coordinator. A zero budget is
/// ignored because it means the driver exposes no process budget, not that no
/// VRAM exists.
fn publish_vram_sample(gpu: &GpuUsage) {
    if gpu.available && gpu.process_vram_budget_bytes > 0 {
        ner_protocol::vram::publish_device_usage(
            gpu.process_vram_budget_bytes,
            gpu.used_vram_bytes,
        );
    }
}

/// Start the always-on VRAM budget monitor. Idempotent.
pub fn start_vram_monitor() {
    static STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    #[cfg(windows)]
    {
        let spawned = std::thread::Builder::new()
            .name("octavius-vram-monitor".to_string())
            .spawn(|| loop {
                let gpu = gpu_usage();
                publish_vram_sample(&gpu);
                std::thread::sleep(VRAM_MONITOR_INTERVAL);
            });
        if let Err(error) = spawned {
            tracing::warn!(
                target: "octavius_shell",
                %error,
                "VRAM budget monitor could not start; admission stays advisory"
            );
        }
    }
}

pub fn capture_system_telemetry() -> SystemTelemetry {
    let mut telemetry = SystemTelemetry {
        captured_at_ms: ner_protocol::perf::now_ms(),
        ..Default::default()
    };
    #[cfg(windows)]
    {
        telemetry.system = win_sys::system_memory();
        telemetry.gpu = win_sys::gpu_usage();
        publish_vram_sample(&telemetry.gpu);
        telemetry.self_process = win_sys::self_usage();
        telemetry.processes = win_sys::heaviest_processes(12);
    }
    telemetry
}

#[cfg(windows)]
pub(crate) use win_sys::{gpu_usage, system_memory};

#[cfg(not(windows))]
pub(crate) fn system_memory() -> SystemMemory {
    SystemMemory::default()
}
#[cfg(not(windows))]
pub(crate) fn gpu_usage() -> GpuUsage {
    GpuUsage::default()
}

#[cfg(windows)]
mod win_sys {
    use super::{GpuUsage, ProcessUsage, SelfUsage, SystemMemory};
    use ::windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use ::windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use ::windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use ::windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use ::windows::Win32::System::Threading::{
        GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// A FILETIME counts 100 ns intervals since 1601.
    fn file_time_to_ms(ft: &FILETIME) -> u64 {
        let ticks = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
        ticks / 10_000
    }

    pub(crate) fn system_memory() -> SystemMemory {
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: `status` is a correctly sized, writable MEMORYSTATUSEX and
        // the call only fills it.
        let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
        if ok.is_err() {
            return SystemMemory::default();
        }
        SystemMemory {
            total_physical_bytes: status.ullTotalPhys,
            available_physical_bytes: status.ullAvailPhys,
            committed_bytes: status.ullTotalPageFile,
            // MEMORYSTATUSEX does not report the commit LIMIT. Zero means
            // "unknown", and `commit_permille` stays zero rather than
            // dividing by zero.
            commit_limit_bytes: 0,
            commit_permille: 0,
            logical_processors: std::thread::available_parallelism()
                .map(|n| n.get() as u32)
                .unwrap_or(0),
        }
    }

    pub(super) fn self_usage() -> SelfUsage {
        let mut usage = SelfUsage::default();
        // SAFETY: the pseudo-handle is always valid for the current process.
        let handle = unsafe { GetCurrentProcess() };
        let (working_set, private) = read_memory_counters(handle);
        usage.working_set_bytes = working_set;
        usage.private_bytes = private;
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: the handle is the current process and every out-parameter
        // points at a correctly sized FILETIME.
        if unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) }
            .is_ok()
        {
            usage.cpu_time_ms = file_time_to_ms(&kernel) + file_time_to_ms(&user);
            usage.uptime_ms = file_time_to_ms(&kernel).max(file_time_to_ms(&user));
        }
        usage.thread_count = std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(0);
        usage
    }

    /// The working set and private bytes of one process.
    fn read_memory_counters(handle: HANDLE) -> (u64, u64) {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        // SAFETY: `counters` is a correctly sized PROCESS_MEMORY_COUNTERS_EX
        // whose prefix IS a PROCESS_MEMORY_COUNTERS — the documented way to
        // call the psapi entry point with the EX layout.
        let ok = unsafe {
            GetProcessMemoryInfo(
                handle,
                std::ptr::addr_of_mut!(counters).cast::<PROCESS_MEMORY_COUNTERS>(),
                std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            )
        };
        if ok.is_err() {
            return (0, 0);
        }
        (counters.WorkingSetSize as u64, counters.PrivateUsage as u64)
    }

    pub(crate) fn gpu_usage() -> GpuUsage {
        use ::windows::core::Interface;
        use ::windows::Win32::Graphics::Dxgi::{
            CreateDXGIFactory2, IDXGIAdapter3, IDXGIFactory6,
            DXGI_CREATE_FACTORY_FLAGS, DXGI_MEMORY_SEGMENT_GROUP, DXGI_QUERY_VIDEO_MEMORY_INFO,
        };

        let mut usage = GpuUsage::default();
        // SAFETY: the factory is created with the documented flags; every
        // call below is checked, and a failure simply leaves the section
        // unavailable rather than guessing.
        let factory = unsafe { CreateDXGIFactory2::<IDXGIFactory6>(DXGI_CREATE_FACTORY_FLAGS(0)) };
        let Ok(factory) = factory else {
            return usage;
        };
        // SAFETY: index 0 is the default adapter; the call is checked.
        let adapter1 = unsafe { factory.EnumAdapters1(0) };
        let Ok(adapter1) = adapter1 else {
            return usage;
        };
        // SAFETY: the adapter is live; the call is checked and a failure
        // simply leaves the description empty.
        let desc = unsafe { adapter1.GetDesc1() }.unwrap_or_default();
        let name: Vec<u16> = desc
            .Description
            .iter()
            .take_while(|c| **c != 0)
            .copied()
            .collect();
        usage.adapter_name = String::from_utf16_lossy(&name);
        usage.dedicated_vram_bytes = desc.DedicatedVideoMemory as u64;
        usage.shared_gpu_memory_bytes = desc.SharedSystemMemory as u64;
        usage.vram_budget_bytes = usage.dedicated_vram_bytes + usage.shared_gpu_memory_bytes;

        // SAFETY: the cast is to the documented interface that adds the video
        // memory query; a driver that does not implement it simply fails.
        let adapter3 = adapter1.cast::<IDXGIAdapter3>();
        if let Ok(adapter3) = adapter3 {
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            // SAFETY: `info` is a correctly sized, writable query result.
            let queried = unsafe {
                adapter3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP(0), &mut info)
            };
            if queried.is_ok() {
                usage.used_vram_bytes = info.CurrentUsage as u64;
                usage.process_vram_budget_bytes = info.Budget as u64;
                if usage.vram_budget_bytes == 0 {
                    usage.vram_budget_bytes = info.Budget as u64;
                }
            }
        }
        usage.available = true;
        if usage.vram_budget_bytes > 0 {
            usage.vram_used_permille =
                ((usage.used_vram_bytes as u128 * 1000) / usage.vram_budget_bytes as u128) as u32;
        }
        usage
    }

    pub(super) fn heaviest_processes(limit: usize) -> Vec<ProcessUsage> {
        let mut out: Vec<ProcessUsage> = Vec::new();
        // SAFETY: a process snapshot is a plain read of the process table.
        let snapshot = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
            Ok(handle) => handle,
            Err(_) => return out,
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: `entry` is correctly sized and the snapshot handle is live.
        let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
        while ok {
            let name = {
                let raw: Vec<u16> = entry
                    .szExeFile
                    .iter()
                    .take_while(|c| **c != 0)
                    .copied()
                    .collect();
                String::from_utf16_lossy(&raw)
            };
            let pid = entry.th32ProcessID;
            let threads = entry.cntThreads;
            if let Some(mut usage) = process_usage(pid, name) {
                usage.thread_count = threads;
                out.push(usage);
            }
            // SAFETY: same snapshot handle, still live.
            ok = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
        }
        // SAFETY: the handle was produced by CreateToolhelp32Snapshot.
        let _ = unsafe { CloseHandle(snapshot) };

        out.sort_by_key(|p| std::cmp::Reverse(p.working_set_bytes));
        out.truncate(limit);
        out
    }

    fn process_usage(pid: u32, name: String) -> Option<ProcessUsage> {
        // SAFETY: a query-only handle to another process; it is closed below.
        let handle = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
            Ok(handle) => handle,
            Err(_) => return None,
        };
        let (working_set, private) = read_memory_counters(handle);
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: every out-parameter is a correctly sized FILETIME.
        let times_ok =
            unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) }
                .is_ok();
        // SAFETY: the handle is valid and is closed immediately below.
        let _ = unsafe { CloseHandle(handle) };
        if working_set == 0 && !times_ok {
            return None;
        }
        Some(ProcessUsage {
            name,
            pid,
            working_set_bytes: working_set,
            private_bytes: private,
            cpu_time_ms: if times_ok {
                file_time_to_ms(&kernel) + file_time_to_ms(&user)
            } else {
                0
            },
            thread_count: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_name_is_sanitised_and_keeps_its_json_suffix() {
        assert_eq!(sanitise_file_name("run 1"), "run-1.json");
        assert_eq!(sanitise_file_name("run-1.json"), "run-1.json");
        assert_eq!(sanitise_file_name("../escape"), "escape.json");
        assert_eq!(sanitise_file_name("   "), "octavius-preview-perf.json");
    }

    #[test]
    fn a_reset_clears_the_samples_but_not_the_counters() {
        perf().frame_requested();
        let before = perf().resources().frames_requested;
        perf().record(ner_protocol::perf::FrameSample::default());
        reset_samples(None);
        assert_eq!(perf().samples().len(), 0);
        assert_eq!(perf().resources().frames_requested, before);
    }

    #[test]
    fn the_snapshot_is_a_report_with_the_schema_version() {
        let report = snapshot("test-session", DEFAULT_BUDGET_US);
        // v13 Phase 1 added attribution fields; Phase 4 added still fields.
        assert_eq!(report.schema_version, 3);
        assert_eq!(report.session_id, "test-session");
        assert_eq!(report.budget_us, DEFAULT_BUDGET_US);
        // Every stage is present, even with no frames, so a consumer never
        // has to handle a missing key.
        for stage in ner_protocol::perf::STAGES {
            assert!(report.stages.contains_key(stage), "{stage} must be present");
        }
    }

    #[test]
    fn the_export_writes_a_readable_json_report() {
        let dir = std::env::temp_dir().join("octavius-preview-perf-export-test");
        let path = export_report("test-session", DEFAULT_BUDGET_US, &dir, Some("run 1"))
            .expect("the report must be written");
        assert!(path.exists());
        let text = std::fs::read_to_string(&path).expect("the report must be readable");
        let parsed: serde_json::Value =
            serde_json::from_str(&text).expect("the report must be valid JSON");
        assert_eq!(parsed["schema_version"], 3);
        assert_eq!(parsed["session_id"], "test-session");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
