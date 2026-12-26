// Phase 0 Windows resource capture: CPU, RAM, child processes, GPU VRAM.
// PDH engine/per-core counters live in resource_telemetry_pdh.rs.
use super::*;

#[path = "resource_telemetry_pdh.rs"]
mod pdh;
pub(super) use pdh::PdhReader;

use ::windows::Win32::Foundation::{CloseHandle, FILETIME};
    use ::windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use ::windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use ::windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use ::windows::Win32::System::Threading::{
        GetCurrentProcess, GetProcessTimes, GetSystemTimes, OpenProcess,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    fn ms(ft: &FILETIME) -> u64 {
        (((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64) / 10_000
    }

    pub(super) fn capture() -> ResourceSample {
        let mut sample = ResourceSample {
            captured_at_ms: ner_protocol::perf::now_ms(),
            ..Default::default()
        };
        sample.memory = memory();
        let now = ner_protocol::perf::now_ms();
        let times = cpu_times();
        let mut st = state().lock().expect("resource telemetry state");
        if let Some((prev_at, prev)) = st.last {
            let window_ms = now.saturating_sub(prev_at);
            if window_ms > 0 {
                let diff = |a: u64, b: u64| a.saturating_sub(b);
                let kernel = diff(times.kernel_ms, prev.kernel_ms);
                let user = diff(times.user_ms, prev.user_ms);
                let idle = diff(times.idle_ms, prev.idle_ms);
                let busy = kernel.saturating_sub(idle).saturating_add(user);
                let processors = sample.memory.logical_processors.max(1) as f64;
                let wall = window_ms as f64;
                sample.cpu.system_percent_per_core = Some(busy as f64 / wall * 100.0);
                sample.cpu.system_percent_normalized = Some(busy as f64 / (wall * processors) * 100.0);
                let proc = diff(times.process_ms, prev.process_ms);
                sample.cpu.process_percent_per_core = Some(proc as f64 / wall * 100.0);
                sample.cpu.process_percent_normalized = Some(proc as f64 / (wall * processors) * 100.0);
                sample.cpu.kernel_delta_us = kernel * 1000;
                sample.cpu.user_delta_us = user * 1000;
                sample.cpu.idle_delta_us = idle * 1000;
                sample.cpu.window_ms = window_ms;
                sample.cpu.logical_processors = sample.memory.logical_processors;
                sample.cpu.source = "GetSystemTimes/GetProcessTimes".into();
            }
        }
        st.last = Some((now, times));
        drop(st);

        let gpu = crate::preview_perf::gpu_usage();
        sample.gpu.adapter_name = gpu.adapter_name.clone();
        sample.gpu.dedicated_vram_bytes = gpu.dedicated_vram_bytes;
        sample.gpu.shared_gpu_memory_bytes = gpu.shared_gpu_memory_bytes;
        sample.gpu.used_vram_bytes = gpu.used_vram_bytes;
        sample.gpu.source = "DXGI QueryVideoMemoryInfo + PDH GPU Engine".into();
        {
            let mut st = state().lock().expect("resource telemetry state");
            if let Some(reader) = st.pdh.as_mut() {
                sample.gpu.engines = reader.sample_gpu();
                sample.cpu.per_core_percent = reader.sample_cpu_cores();
            } else {
                sample.gpu.unavailable_reason = Some("PDH query unavailable".into());
            }
        }

        let current = child_processes();
        let mut st = state().lock().expect("resource telemetry state");
        for (pid, child) in &current {
            st.children.insert(*pid, child.clone());
        }
        let gone: Vec<u32> = st
            .children
            .keys()
            .copied()
            .filter(|pid| !current.contains_key(pid))
            .collect();
        for pid in gone {
            if let Some(mut child) = st.children.remove(&pid) {
                child.exited = true;
                st.exits.push(child);
            }
        }
        sample.children = current.into_values().collect();
        sample.children.extend(st.exits.drain(..));
        sample
    }

    fn cpu_times() -> CpuTimes {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let mut out = CpuTimes::default();
        unsafe {
            if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
                out.idle_ms = ms(&idle);
                out.kernel_ms = ms(&kernel);
                out.user_ms = ms(&user);
            }
            let handle = GetCurrentProcess();
            let mut creation = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut k = FILETIME::default();
            let mut u = FILETIME::default();
            if GetProcessTimes(handle, &mut creation, &mut exit, &mut k, &mut u).is_ok() {
                out.process_ms = ms(&k) + ms(&u);
            }
        }
        out
    }

    fn memory() -> MemoryResource {
        let mut out = MemoryResource {
            logical_processors: std::thread::available_parallelism()
                .map(|n| n.get() as u32)
                .unwrap_or(0),
            ..Default::default()
        };
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        unsafe {
            if GlobalMemoryStatusEx(&mut status).is_ok() {
                out.total_physical_bytes = status.ullTotalPhys;
                out.available_physical_bytes = status.ullAvailPhys;
                // Commit limit/headroom. Distinguishes "RAM is full" from
                // "the commit limit is full" in the allocation-crash report.
                out.system_commit_limit_bytes = status.ullTotalPageFile;
                out.system_commit_available_bytes = status.ullAvailPageFile;
            }
            let handle = GetCurrentProcess();
            let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
            if GetProcessMemoryInfo(
                handle,
                std::ptr::addr_of_mut!(counters).cast::<PROCESS_MEMORY_COUNTERS>(),
                std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            )
            .is_ok()
            {
                out.process_working_set_bytes = counters.WorkingSetSize as u64;
                out.process_peak_working_set_bytes = counters.PeakWorkingSetSize as u64;
                out.process_private_bytes = counters.PrivateUsage as u64;
            }
        }
        out
    }

    /// Machine headroom only — one `GlobalMemoryStatusEx`, nothing else.
    ///
    /// Narrower than [`capture`] on purpose. The resource governor calls this
    /// every 500 ms for the life of the process, and must not pay for CPU
    /// deltas, PDH GPU queries or a child-process walk to learn whether the
    /// host has memory left.
    pub(super) fn memory_headroom() -> Option<ner_protocol::resource_pressure::SystemHeadroom> {
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        unsafe {
            GlobalMemoryStatusEx(&mut status).ok()?;
        }
        Some(ner_protocol::resource_pressure::SystemHeadroom {
            total_physical_bytes: status.ullTotalPhys,
            available_physical_bytes: status.ullAvailPhys,
            commit_available_bytes: status.ullAvailPageFile,
        })
    }

    fn child_processes() -> HashMap<u32, ChildResource> {
        let mut out = HashMap::new();
        let mut entries = Vec::new();
        let snapshot = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
            Ok(h) => h,
            Err(_) => return out,
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
        while ok {
            let name_raw: Vec<u16> = entry
                .szExeFile
                .iter()
                .take_while(|c| **c != 0)
                .copied()
                .collect::<Vec<u16>>();
            let name = String::from_utf16_lossy(&name_raw);
            entries.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
            ok = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
        }
        unsafe { let _ = CloseHandle(snapshot); }
        let descendants = descendant_pids(std::process::id(), &entries);
        for (pid, parent, name) in entries {
            if descendants.contains(&pid) {
                if let Some(usage) = process_usage(pid, parent, name) {
                    out.insert(pid, usage);
                }
            }
        }
        out
    }

    pub(super) fn process_tree_private_bytes() -> Option<u64> {
        let root = memory().process_private_bytes;
        if root == 0 { return None; }
        Some(child_processes().values().fold(root, |total, child| total.saturating_add(child.private_bytes)))
    }

    fn process_usage(pid: u32, parent_pid: u32, name: String) -> Option<ChildResource> {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let mut out = ChildResource {
            pid,
            parent_pid,
            name,
            ..Default::default()
        };
        unsafe {
            let mut creation = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user).is_ok() {
                out.cpu_time_ms = ms(&kernel) + ms(&user);
            }
            let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
            if GetProcessMemoryInfo(
                handle,
                std::ptr::addr_of_mut!(counters).cast::<PROCESS_MEMORY_COUNTERS>(),
                std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            )
            .is_ok()
            {
                out.working_set_bytes = counters.WorkingSetSize as u64;
                out.peak_working_set_bytes = counters.PeakWorkingSetSize as u64;
                out.private_bytes = counters.PrivateUsage as u64;
            }
            let _ = CloseHandle(handle);
        }
        Some(out)
    }


#[cfg(test)]
mod tests {
    use super::capture;

    #[test]
    fn captures_live_windows_telemetry() {
        let _first = capture();
        let second = capture();
        assert!(second.memory.logical_processors > 0);
        assert!(second.cpu.system_percent_per_core.is_some());
        assert!(second.cpu.source.contains("GetSystemTimes"));
        assert!(second.gpu.source.contains("PDH"));
        let value = second.cpu.system_percent_per_core.unwrap();
        assert!(value.is_finite() && value >= 0.0);
        eprintln!("RESOURCE-TELEMETRY system_per_core={:.2} engines={} cores={} children={} vram={}", value, second.gpu.engines.len(), second.cpu.per_core_percent.len(), second.children.len(), second.gpu.used_vram_bytes);
    }
}
