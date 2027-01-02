//! Usage: live_reader_qualify <gstreamer|legacy|compare> <file> <start-ms> <end-ms> [repetitions]
//! Run each backend in a fresh process for comparable peak working-set measurements.
use anyhow::{bail, Context, Result};
use ner_audio::{AudioDecoderPolicy, AudioMixer};
use serde_json::json;
use std::{path::Path, time::Instant};

#[cfg(windows)]
mod process {
    use std::ffi::c_void;
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set: usize,
        working_set: usize,
        peak_paged_pool: usize,
        paged_pool: usize,
        peak_nonpaged_pool: usize,
        nonpaged_pool: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[repr(C)]
    #[derive(Default)]
    struct JobAccounting {
        user: i64,
        kernel: i64,
        period_user: i64,
        period_kernel: i64,
        page_faults: u32,
        processes: u32,
        active: u32,
        terminated: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> *mut c_void;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn QueryInformationJobObject(
            job: *mut c_void,
            class: u32,
            info: *mut c_void,
            size: u32,
            returned: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn K32EnumProcessModules(
            p: *mut c_void,
            modules: *mut *mut c_void,
            size: u32,
            needed: *mut u32,
        ) -> i32;
        fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
        fn GetProcessTimes(
            p: *mut c_void,
            c: *mut FileTime,
            e: *mut FileTime,
            k: *mut FileTime,
            u: *mut FileTime,
        ) -> i32;
    }
    fn job() -> usize {
        static JOB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        *JOB.get_or_init(|| unsafe {
            let handle = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if handle.is_null() {
                return 0;
            }
            if AssignProcessToJobObject(handle, GetCurrentProcess()) == 0 {
                CloseHandle(handle);
                return 0;
            }
            handle as usize
        })
    }
    pub fn cpu_scope() -> &'static str {
        if job() != 0 {
            "process_tree_job"
        } else {
            "process_only"
        }
    }
    pub fn modules() -> Vec<String> {
        unsafe {
            let mut handles = vec![std::ptr::null_mut(); 2048];
            let mut needed = 0;
            if K32EnumProcessModules(
                GetCurrentProcess(),
                handles.as_mut_ptr(),
                (handles.len() * std::mem::size_of::<*mut c_void>()) as u32,
                &mut needed,
            ) == 0
            {
                return Vec::new();
            }
            let count = (needed as usize / std::mem::size_of::<*mut c_void>()).min(handles.len());
            let mut paths = Vec::new();
            for handle in &handles[..count] {
                let mut name = vec![0u16; 32768];
                let len =
                    GetModuleFileNameW(*handle, name.as_mut_ptr(), name.len() as u32) as usize;
                if len > 0 && len < name.len() {
                    paths.push(String::from_utf16_lossy(&name[..len]));
                }
            }
            paths.sort();
            paths
        }
    }
    #[link(name = "psapi")]
    extern "system" {
        fn GetProcessMemoryInfo(p: *mut c_void, c: *mut Counters, size: u32) -> i32;
    }
    pub fn stats() -> (Option<f64>, Option<usize>) {
        unsafe {
            let p = GetCurrentProcess();
            let (mut c, mut e, mut k, mut u) = (
                FileTime::default(),
                FileTime::default(),
                FileTime::default(),
                FileTime::default(),
            );
            let ticks = |t: FileTime| (u64::from(t.high) << 32) | u64::from(t.low);
            let process_cpu = (GetProcessTimes(p, &mut c, &mut e, &mut k, &mut u) != 0)
                .then(|| (ticks(k) + ticks(u)) as f64 / 10_000.0);
            let mut accounting = JobAccounting::default();
            let handle = job() as *mut c_void;
            let cpu = if !handle.is_null()
                && QueryInformationJobObject(
                    handle,
                    1,
                    &mut accounting as *mut _ as *mut c_void,
                    std::mem::size_of::<JobAccounting>() as u32,
                    std::ptr::null_mut(),
                ) != 0
            {
                Some((accounting.user + accounting.kernel) as f64 / 10_000.0)
            } else {
                process_cpu
            };
            let mut counters = Counters {
                cb: std::mem::size_of::<Counters>() as u32,
                ..Default::default()
            };
            let size = counters.cb;
            let peak = (GetProcessMemoryInfo(p, &mut counters, size) != 0)
                .then_some(counters.peak_working_set);
            (cpu, peak)
        }
    }
}
#[cfg(not(windows))]
mod process {
    pub fn cpu_scope() -> &'static str {
        "unavailable"
    }
    pub fn modules() -> Vec<String> {
        Vec::new()
    }
    pub fn stats() -> (Option<f64>, Option<usize>) {
        (None, None)
    }
}

struct Pcm {
    rate: u32,
    channels: u16,
    start: f64,
    samples: Vec<f32>,
}

fn boundary_lag(a: &[f32], b: &[f32], channels: usize, start: usize, end: usize) -> Option<i32> {
    if channels == 0 || end.saturating_sub(start) < 32 {
        return None;
    }
    let error = |lag: i32| -> f64 {
        let mut sum = 0.0;
        let mut count = 0;
        for frame in start..end {
            let other = frame as i64 + i64::from(lag);
            if other < 0 || (other as usize + 1) * channels > b.len() {
                continue;
            }
            for ch in 0..channels {
                sum +=
                    f64::from(a[frame * channels + ch] - b[other as usize * channels + ch]).powi(2);
                count += 1;
            }
        }
        if count == 0 {
            f64::INFINITY
        } else {
            sum / f64::from(count)
        }
    };
    let mut best = 0;
    let mut best_error = error(0);
    for lag in -8..=8 {
        let e = error(lag);
        if e < best_error * 0.99 {
            best = lag;
            best_error = e;
        }
    }
    Some(best)
}
fn decode(backend: &str, path: &Path, start: f64, end: f64) -> Result<Pcm> {
    if backend == "gstreamer" {
        let p =
            ner_decoder::gstreamer_audio::read_live_audio(path, start, Some(end), None, &|| false)?;
        Ok(Pcm {
            rate: p.sample_rate,
            channels: p.channels,
            start: p.start_ms,
            samples: p.samples,
        })
    } else if backend == "legacy" {
        let (p, start, _) = AudioMixer::new(48_000, 2).decode_audio_range_selected(
            path,
            start,
            Some(end),
            AudioDecoderPolicy::Auto,
            None,
            &|| false,
        )?;
        Ok(Pcm {
            rate: p.sample_rate,
            channels: p.channels,
            start,
            samples: p.samples,
        })
    } else {
        bail!("unknown backend {backend}")
    }
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mode = args.first().context("missing backend")?;
    let path = Path::new(args.get(1).context("missing file")?);
    let start: f64 = args.get(2).context("missing start")?.parse()?;
    let end: f64 = args.get(3).context("missing end")?.parse()?;
    let repetitions: usize = args.get(4).map(|s| s.parse()).transpose()?.unwrap_or(1);
    if mode == "gstreamer-profile" {
        for iteration in 0..repetitions {
            let (pcm, p) = ner_decoder::gstreamer_audio::read_live_audio_profiled(
                path,
                start,
                Some(end),
                None,
                &|| false,
            )?;
            println!(
                "{}",
                json!({"backend":"gstreamer","file":path,"iteration":iteration,
                "samples":pcm.samples.len(),"discovery_ms":p.discovery_ms,"init_ms":p.init_ms,"build_ms":p.build_ms,
                "preroll_ms":p.preroll_ms,"seek_request_ms":p.seek_request_ms,
                "drain_ms":p.drain_ms,"teardown_ms":p.teardown_ms})
            );
        }
        return Ok(());
    }
    if mode == "compare" {
        let a = decode("legacy", path, start, end)?;
        let b = decode("gstreamer", path, start, end)?;
        let same_format = a.rate == b.rate && a.channels == b.channels;
        let n = a.samples.len().min(b.samples.len());
        let rms = (same_format && n > 0).then(|| {
            (a.samples[..n]
                .iter()
                .zip(&b.samples[..n])
                .map(|(x, y)| f64::from(x - y).powi(2))
                .sum::<f64>()
                / n as f64)
                .sqrt()
        });
        let peak = (same_format && n > 0).then(|| {
            a.samples[..n]
                .iter()
                .zip(&b.samples[..n])
                .map(|(x, y)| f64::from(x - y).abs())
                .fold(0.0f64, f64::max)
        });
        let channels = usize::from(a.channels);
        let frames = if channels > 0 { n / channels } else { 0 };
        let channel_rms: Vec<f64> = if same_format && frames > 0 {
            (0..channels)
                .map(|ch| {
                    ((0..frames)
                        .map(|f| {
                            f64::from(a.samples[f * channels + ch] - b.samples[f * channels + ch])
                                .powi(2)
                        })
                        .sum::<f64>()
                        / frames as f64)
                        .sqrt()
                })
                .collect()
        } else {
            Vec::new()
        };
        let edge = frames.min(4096);
        let lags = if same_format && edge > 32 {
            (
                boundary_lag(&a.samples, &b.samples, channels, 0, edge),
                boundary_lag(&a.samples, &b.samples, channels, frames - edge, frames),
            )
        } else {
            (None, None)
        };
        let lossless = std::env::var("OCTAVIUS_QUALIFY_PARITY").as_deref() == Ok("lossless");
        let (max_rms, max_peak) = if lossless {
            (0.00004, 0.00004)
        } else {
            (0.003, 0.05)
        };
        let start_ok = a.rate > 0 && (a.start - b.start).abs() <= 500.0 / f64::from(a.rate);
        let parity_pass = same_format
            && a.samples.len() == b.samples.len()
            && start_ok
            && rms.is_some_and(|v| v <= max_rms)
            && peak.is_some_and(|v| v <= max_peak)
            && lags.0 == Some(0)
            && lags.1 == Some(0);
        println!(
            "{}",
            json!({"file": path, "start_ms":start, "end_ms":end, "same_format":same_format,
            "legacy": {"rate":a.rate,"channels":a.channels,"start_ms":a.start,"samples":a.samples.len()},
            "gstreamer": {"rate":b.rate,"channels":b.channels,"start_ms":b.start,"samples":b.samples.len()}, "rms_at_zero_offset":rms,
            "peak_error":peak,"channel_rms":channel_rms,"boundary_lag_frames":[lags.0,lags.1],
            "max_rms":max_rms,"max_peak":max_peak,"parity_pass":parity_pass})
        );
    } else {
        for iteration in 0..repetitions {
            let cpu_start = process::stats().0;
            let timer = Instant::now();
            let pcm = decode(mode, path, start, end)?;
            let wall_ms = timer.elapsed().as_secs_f64() * 1000.0;
            let (cpu_end, peak) = process::stats();
            let modules = std::env::var_os("OCTAVIUS_QUALIFY_MODULES").map(|_| process::modules());
            println!(
                "{}",
                json!({"backend":mode,"file":path,"iteration":iteration,"wall_ms":wall_ms,
                "cpu_ms":cpu_start.zip(cpu_end).map(|(a,b)| b-a), "cpu_scope":process::cpu_scope(), "process_peak_working_set_bytes":peak,
                "rate":pcm.rate,"channels":pcm.channels,"start_ms":pcm.start,"samples":pcm.samples.len(),
                "loaded_modules":modules})
            );
        }
    }
    Ok(())
}
