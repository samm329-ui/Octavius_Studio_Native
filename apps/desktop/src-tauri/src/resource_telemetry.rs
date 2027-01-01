//! Phase 0 system-resource telemetry (instrumentation only).
//!
//! Samples CPU, GPU-engine, RAM and FFmpeg child-process utilisation at a fixed
//! cadence into a bounded ring. This is deliberately separate from `PerfReport`:
//! "the preview is slow" and "the machine is busy" must remain distinguishable.
//! No value is invented: unsupported counters are reported via `unavailable`.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const RESOURCE_ENV: &str = "OCTAVIUS_RESOURCE_TELEMETRY";
pub const SAMPLE_INTERVAL_MS: u64 = 500;
pub const RING_CAPACITY: usize = 2048; // ~17 min at 500 ms

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CpuResource {
    pub system_percent_per_core: Option<f64>,
    pub system_percent_normalized: Option<f64>,
    pub process_percent_per_core: Option<f64>,
    pub process_percent_normalized: Option<f64>,
    pub per_core_percent: Vec<Option<f64>>,
    pub logical_processors: u32,
    pub kernel_delta_us: u64,
    pub user_delta_us: u64,
    pub idle_delta_us: u64,
    pub window_ms: u64,
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GpuEngine {
    pub instance: String,
    pub engine_class: String,
    pub pid: Option<u32>,
    pub utilization_percent: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GpuResource {
    pub adapter_name: String,
    pub engines: Vec<GpuEngine>,
    pub dedicated_vram_bytes: u64,
    pub shared_gpu_memory_bytes: u64,
    pub used_vram_bytes: u64,
    pub source: String,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryResource {
    pub total_physical_bytes: u64,
    pub available_physical_bytes: u64,
    /// Windows commit limit (`MEMORYSTATUSEX.ullTotalPageFile`). This is NOT
    /// physical RAM: a process can fail a small allocation while physical RAM
    /// is free if the system commit limit is exhausted.
    pub system_commit_limit_bytes: u64,
    /// Commit charge still available (`ullAvailPageFile`).
    pub system_commit_available_bytes: u64,
    pub process_working_set_bytes: u64,
    pub process_peak_working_set_bytes: u64,
    pub process_private_bytes: u64,
    pub logical_processors: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChildResource {
    pub pid: u32,
    #[serde(default)]
    pub parent_pid: u32,
    pub name: String,
    pub cpu_time_ms: u64,
    pub working_set_bytes: u64,
    #[serde(default)]
    pub private_bytes: u64,
    pub peak_working_set_bytes: u64,
    pub exited: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResourceSample {
    pub captured_at_ms: u64,
    pub cpu: CpuResource,
    pub gpu: GpuResource,
    pub memory: MemoryResource,
    pub children: Vec<ChildResource>,
    /// Logical accounting and estimates are separate from OS private bytes.
    #[serde(default)]
    pub tracked_bytes: Option<u64>,
    #[serde(default)]
    pub subsystem_bytes: Option<ner_protocol::resource_pressure::AggregateMemorySnapshot>,
    #[serde(default)]
    pub work_reserved_bytes: Option<u64>,
    #[serde(default)]
    pub background_reserved_bytes: Option<u64>,
    #[serde(default)]
    pub workloads: Vec<ner_protocol::resource_pressure::WorkUsage>,
    #[serde(default)]
    pub export_payload: Option<crate::export_payload::ExportPayloadUsage>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MetricStats {
    pub count: usize,
    pub average: f64,
    pub p50: f64,
    pub p95: f64,
    pub max: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResourceSummary {
    pub sample_count: usize,
    pub system_cpu_percent_per_core: Option<MetricStats>,
    pub system_cpu_percent_normalized: Option<MetricStats>,
    pub process_cpu_percent_per_core: Option<MetricStats>,
    pub gpu_engines: HashMap<String, MetricStats>,
    pub process_working_set_bytes: Option<MetricStats>,
    pub children: HashMap<u32, MetricStats>,
}

struct State {
    samples: VecDeque<ResourceSample>,
    /// Shared with the current worker generation only. Each worker generation
    /// gets its own `Arc` so a worker whose capture outlives a timed-out join
    /// can never be re-enabled by a later `start_sampler`.
    running: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
    last: Option<(u64, CpuTimes)>,
    children: HashMap<u32, ChildResource>,
    exits: Vec<ChildResource>,
    #[cfg(windows)]
    pdh: Option<platform::PdhReader>,
}

#[derive(Clone, Copy, Default)]
struct CpuTimes {
    idle_ms: u64,
    kernel_ms: u64,
    user_ms: u64,
    process_ms: u64,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

#[cfg(test)]
static ACTIVE_WORKERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
static PEAK_ACTIVE_WORKERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Bounded time to wait for a sampler worker to exit after unpark. A capture
/// already in progress normally finishes in milliseconds; if platform capture
/// ever wedges, the synchronous Tauri stop command must not hang the UI forever.
const STOP_JOIN_TIMEOUT: Duration = Duration::from_millis(2_000);

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| {
        Mutex::new(State {
            samples: VecDeque::with_capacity(RING_CAPACITY),
            running: Arc::new(AtomicBool::new(false)),
            worker: None,
            last: None,
            children: HashMap::new(),
            exits: Vec::new(),
            #[cfg(windows)]
            pdh: platform::PdhReader::new(),
        })
    })
}

pub fn start_sampler() {
    let mut st = state().lock().expect("resource telemetry state");
    if st.worker.is_some() {
        return;
    }
    // A previous generation whose capture timed out in stop_sampler may still
    // be finishing; its `running` Arc stays false. Give the new worker its own
    // flag so generations never share an enable signal.
    let running = Arc::new(AtomicBool::new(true));
    st.running = Arc::clone(&running);
    let worker_running = Arc::clone(&running);
    let spawned = std::thread::Builder::new()
        .name("octavius-resource-sampler".into())
        .spawn(move || {
            #[cfg(test)]
            struct ActiveWorkerGuard;
            #[cfg(test)]
            impl Drop for ActiveWorkerGuard {
                fn drop(&mut self) {
                    ACTIVE_WORKERS.fetch_sub(1, Ordering::SeqCst);
                }
            }
            #[cfg(test)]
            {
                let active = ACTIVE_WORKERS.fetch_add(1, Ordering::SeqCst) + 1;
                PEAK_ACTIVE_WORKERS.fetch_max(active, Ordering::SeqCst);
            }
            #[cfg(test)]
            let _active_guard = ActiveWorkerGuard;

            while worker_running.load(Ordering::Acquire) {
                capture_once();
                std::thread::park_timeout(Duration::from_millis(SAMPLE_INTERVAL_MS));
            }
        });
    match spawned {
        Ok(handle) => {
            st.worker = Some(handle);
        }
        Err(err) => {
            running.store(false, Ordering::Release);
            panic!("resource telemetry sampler thread: {err}");
        }
    }
}

pub fn stop_sampler() {
    // Steps 1-3: lock, clear running flag, take JoinHandle out of state.
    let mut st = state().lock().expect("resource telemetry state");
    st.running.store(false, Ordering::Release);
    let handle = st.worker.take();
    // Step 4: release the state lock BEFORE unparking or joining; the worker's
    // `capture_once()` locks this same mutex to push its sample.
    drop(st);

    if let Some(handle) = handle {
        // Step 5: unpark immediately so `park_timeout` does not delay exit.
        handle.thread().unpark();
        // Step 6: join without holding STATE, but bounded so a wedged platform
        // capture cannot block a synchronous UI command indefinitely.
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        if std::thread::Builder::new()
            .name("octavius-resource-sampler-join".into())
            .spawn(move || {
                let _ = handle.join();
                let _ = done_tx.send(());
            })
            .is_ok()
        {
            let _ = done_rx.recv_timeout(STOP_JOIN_TIMEOUT);
        }
    }
}

/// Machine headroom for the always-on resource governor.
///
/// Deliberately independent of [`RESOURCE_ENV`]. The report sampler is opt-in,
/// but the governor must see the machine on every launch — otherwise the
/// pressure policy silently degrades back to the accounting-only rule it
/// exists to replace, and an out-of-memory host reports `Normal`.
///
/// `None` means "this platform cannot tell us", which the policy treats as
/// unconstrained rather than inventing pressure.
pub fn system_headroom() -> Option<ner_protocol::resource_pressure::SystemHeadroom> {
    #[cfg(windows)]
    {
        platform::memory_headroom()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn capture_once() {
    #[cfg(windows)]
    let sample = platform::capture();
    #[cfg(not(windows))]
    let sample = ResourceSample::default();
    let mut st = state().lock().expect("resource telemetry state");
    if st.samples.len() == RING_CAPACITY {
        st.samples.pop_front();
    }
    st.samples.push_back(sample);
}

/// Env flag that enables the narrow allocation-boundary probe. Off by default
/// so the hot preview path pays nothing during normal use.
pub const ALLOC_DIAG_ENV: &str = "OCTAVIUS_ALLOC_DIAG";

fn alloc_diag_enabled() -> bool {
    std::env::var_os(ALLOC_DIAG_ENV)
        .map(|v| !v.is_empty() && v != "0")
        .unwrap_or(false)
}

/// Capture one fresh sample WITHOUT pushing into the bounded ring, so a crash
/// cannot lose the last good measurement to ring overwrite.
pub fn capture_fresh() -> ResourceSample {
    #[cfg(windows)]
    let mut sample = platform::capture();
    #[cfg(not(windows))]
    let mut sample = ResourceSample::default();
    let tracked = ner_protocol::resource_pressure::aggregate_memory_snapshot();
    sample.tracked_bytes = Some(tracked.total_bytes);
    sample.subsystem_bytes = Some(tracked);
    sample.work_reserved_bytes = Some(ner_protocol::resource_pressure::work_reserved_bytes());
    sample.background_reserved_bytes = Some(ner_protocol::resource_pressure::background_reserved_bytes());
    sample.workloads = ner_protocol::resource_pressure::workload_usage();
    sample.export_payload = Some(crate::export_payload::usage());
    sample
}

/// The process tree is sampled separately from GPU counters and frame telemetry.
pub fn process_tree_private_bytes() -> Option<u64> {
    #[cfg(windows)]
    { platform::process_tree_private_bytes() }
    #[cfg(not(windows))]
    { None }
}

/// Return descendants of this application, including grandchildren such as
/// WebView2 renderers. The process snapshot may contain unrelated processes.
fn descendant_pids(root: u32, entries: &[(u32, u32, String)]) -> std::collections::HashSet<u32> {
    let mut found = std::collections::HashSet::from([root]);
    loop {
        let before = found.len();
        for (pid, parent, _) in entries {
            if found.contains(parent) { found.insert(*pid); }
        }
        if found.len() == before { break; }
    }
    found.remove(&root);
    found
}

#[cfg(test)]
mod process_tree_tests {
    use super::descendant_pids;

    #[test]
    fn includes_nested_webview_and_excludes_unrelated_decoders() {
        let entries = vec![(4, 3, "renderer".into()), (3, 1, "webview".into()),
            (2, 99, "ffmpeg".into()), (5, 4, "utility".into())];
        assert_eq!(descendant_pids(1, &entries), [3, 4, 5].into_iter().collect());
    }
}

/// Log one structured memory line at a named initialization boundary.
///
/// Rust's allocator failure prints only the requested size and aborts, so the
/// allocation site cannot be recovered after the fact. With the probe enabled
/// before a reproduction, these lines record private commit, system commit
/// headroom, decoder child memory and tracked subsystem totals on both sides
/// of each candidate stage. That is the evidence needed to identify the actual
/// failing allocation without replacing the allocator or guessing at a fix.
pub fn log_memory_boundary(stage: &'static str) {
    if !alloc_diag_enabled() {
        return;
    }
    let sample = capture_fresh();
    let tracked = ner_protocol::resource_pressure::aggregate_memory_snapshot();
    let child_count = sample.children.len();
    let child_ws: u64 = sample.children.iter().map(|c| c.working_set_bytes).sum();
    tracing::warn!(
        target: "native_preview",
        subsystem = "alloc_boundary",
        stage,
        working_set_bytes = sample.memory.process_working_set_bytes,
        private_bytes = sample.memory.process_private_bytes,
        commit_limit_bytes = sample.memory.system_commit_limit_bytes,
        commit_available_bytes = sample.memory.system_commit_available_bytes,
        available_physical_bytes = sample.memory.available_physical_bytes,
        tracked_total_bytes = tracked.total_bytes,
        decoder_memo_bytes = tracked.decoder_memo_bytes,
        audio_session_bytes = tracked.audio_session_bytes,
        gpu_pool_bytes = tracked.gpu_texture_pool_bytes,
        readback_ring_bytes = tracked.readback_ring_bytes,
        children = child_count,
        children_working_set_bytes = child_ws,
        "[ALLOC-DIAG] memory boundary"
    );
}

pub fn snapshot() -> Vec<ResourceSample> {
    state()
        .lock()
        .expect("resource telemetry state")
        .samples
        .iter()
        .cloned()
        .collect()
}

pub fn summary() -> ResourceSummary {
    let samples = snapshot();
    let mut out = ResourceSummary {
        sample_count: samples.len(),
        ..Default::default()
    };
    out.system_cpu_percent_per_core = stats(samples.iter().filter_map(|s| s.cpu.system_percent_per_core));
    out.system_cpu_percent_normalized = stats(samples.iter().filter_map(|s| s.cpu.system_percent_normalized));
    out.process_cpu_percent_per_core = stats(samples.iter().filter_map(|s| s.cpu.process_percent_per_core));
    out.process_working_set_bytes = stats(samples.iter().map(|s| s.memory.process_working_set_bytes as f64));
    for s in &samples {
        for e in &s.gpu.engines {
            if let Some(v) = e.utilization_percent {
                out.gpu_engines
                    .entry(e.instance.clone())
                    .or_insert_with(|| MetricStats {
                        count: 0,
                        ..Default::default()
                    });
                push_stat(out.gpu_engines.get_mut(&e.instance).expect("entry"), v);
            }
        }
        for c in &s.children {
            let e = out
                .children
                .entry(c.pid)
                .or_insert_with(|| MetricStats {
                    count: 0,
                    ..Default::default()
                });
            push_stat(e, c.cpu_time_ms as f64);
        }
    }
    out
}

fn stats(values: impl Iterator<Item = f64>) -> Option<MetricStats> {
    let mut v: Vec<f64> = values.filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
    let sum: f64 = v.iter().sum();
    let at = |q: f64| -> f64 {
        let idx = ((v.len() - 1) as f64 * q).round() as usize;
        v[idx.min(v.len() - 1)]
    };
    Some(MetricStats {
        count: v.len(),
        average: sum / v.len() as f64,
        p50: at(0.50),
        p95: at(0.95),
        max: v[v.len() - 1],
    })
}

fn push_stat(out: &mut MetricStats, value: f64) {
    if !value.is_finite() {
        return;
    }
    out.count += 1;
    out.average = if out.count == 1 {
        value
    } else {
        out.average + (value - out.average) / out.count as f64
    };
    out.max = out.max.max(value);
    // p50/p95 are recomputed from the raw ring by `stats` at report time.
}


#[path = "resource_telemetry_platform.rs"]
#[cfg(windows)]
mod platform;

#[cfg(test)]
mod tests {
    use super::{stats, MetricStats};

    /// The allocation-boundary probe must report real Windows commit numbers,
    /// not physical RAM: the 4 MiB allocation failure cannot be attributed
    /// without distinguishing commit exhaustion from RAM exhaustion.
    #[cfg(windows)]
    #[test]
    fn fresh_capture_reports_commit_limit_and_headroom() {
        let sample = super::capture_fresh();
        assert!(
            sample.memory.system_commit_limit_bytes > 0,
            "GlobalMemoryStatusEx commit limit was not read"
        );
        assert!(
            sample.memory.system_commit_available_bytes
                <= sample.memory.system_commit_limit_bytes,
            "commit headroom cannot exceed the commit limit"
        );
    }

    #[test]
    fn stats_rejects_empty_and_nonfinite() {
        assert!(stats(Vec::new().into_iter()).is_none());
        assert!(stats(vec![f64::NAN, f64::INFINITY].into_iter()).is_none());
    }

    #[test]
    fn stats_percentiles_are_deterministic() {
        let s: MetricStats = stats(vec![5.0, 1.0, 3.0, 2.0, 4.0].into_iter()).unwrap();
        assert_eq!(s.count, 5);
        assert_eq!(s.p50, 3.0);
        assert_eq!(s.p95, 5.0);
        assert_eq!(s.max, 5.0);
        assert!((s.average - 3.0).abs() < 1e-9);
    }

    #[test]
    fn sampler_repeated_start_stop_is_idempotent_and_leaves_no_worker() {
        for _ in 0..8 {
            super::stop_sampler();
            super::start_sampler();
            // Second start while already running must not replace or duplicate.
            let first_thread_id = {
                let st = super::state().lock().unwrap();
                assert!(st.worker.is_some(), "worker handle must be stored in State");
                assert!(st.running.load(std::sync::atomic::Ordering::Acquire));
                st.worker.as_ref().unwrap().thread().id()
            };
            super::start_sampler();
            {
                let st = super::state().lock().unwrap();
                assert_eq!(st.worker.as_ref().unwrap().thread().id(), first_thread_id);
            }

            let t0 = std::time::Instant::now();
            super::stop_sampler();
            assert!(
                t0.elapsed() < super::STOP_JOIN_TIMEOUT + std::time::Duration::from_millis(500),
                "stop_sampler must unpark and join promptly, took {:?}",
                t0.elapsed()
            );
            {
                let st = super::state().lock().unwrap();
                assert!(st.worker.is_none(), "worker handle must be cleared on stop");
                assert!(!st.running.load(std::sync::atomic::Ordering::Acquire));
            }
        }
        super::stop_sampler();
        assert_eq!(super::ACTIVE_WORKERS.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(super::PEAK_ACTIVE_WORKERS.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
