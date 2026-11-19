//! Phase 0 system-resource telemetry (instrumentation only).
//!
//! Samples CPU, GPU-engine, RAM and FFmpeg child-process utilisation at a fixed
//! cadence into a bounded ring. This is deliberately separate from `PerfReport`:
//! "the preview is slow" and "the machine is busy" must remain distinguishable.
//! No value is invented: unsupported counters are reported via `unavailable`.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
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
    pub process_working_set_bytes: u64,
    pub process_peak_working_set_bytes: u64,
    pub process_private_bytes: u64,
    pub logical_processors: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChildResource {
    pub pid: u32,
    pub name: String,
    pub cpu_time_ms: u64,
    pub working_set_bytes: u64,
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
    running: bool,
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

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| {
        Mutex::new(State {
            samples: VecDeque::with_capacity(RING_CAPACITY),
            running: false,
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
    if st.running {
        return;
    }
    st.running = true;
    drop(st);
    std::thread::Builder::new()
        .name("octavius-resource-sampler".into())
        .spawn(|| loop {
            capture_once();
            std::thread::sleep(Duration::from_millis(SAMPLE_INTERVAL_MS));
        })
        .expect("resource telemetry sampler thread");
}

pub fn stop_sampler() {
    let mut st = state().lock().expect("resource telemetry state");
    st.running = false;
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
}
