//! MDS session lifecycle, bounded collector, adaptive sampling and crash-safe
//! artifact writing.
//!
//! Layout (logical organization preserved):
//! ```text
//! MDS_SESSION_<wall_ms>_<id>/
//!   session_manifest.json
//!   system_environment.json
//!   subsystem_registry.json
//!   event_schema.json
//!   traces/{frontend,ipc,runtime,decoder,reader,preview,audio,effects,renderer,export}/events.jsonl
//!   metrics/{cpu,memory,gpu,cache,queue,latency,throughput}/
//!   visual/{state_snapshots,frame_sequences,selected_frames,comparisons,anomalies}/
//!   audio/{timing,synchronization,samples,anomalies}/
//!   analysis/
//!   reports/{MASTER_SESSION_REPORT.md,MACHINE_READABLE_SUMMARY.json}
//! ```
//!
//! Crash safety: the manifest is written atomically (tmp + rename) at start
//! with `status: "recording"` and rewritten atomically at finalization with
//! `status: "finalized"`. Traces are append-only JSONL flushed per collector
//! batch; a crashed session leaves recoverable partial traces and the
//! analysis pass can read an unfinalized directory.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::activity::{ActivityManager, MeasurementProfile};
use crate::buffer::{BufferStats, EventQueue, DEFAULT_EVENT_BUFFER_CAPACITY};
use crate::clock;
use crate::schema::{
    event_schema_json, EventKind, MdsEvent, Subsystem, ARTIFACT_SCHEMA_VERSION,
    EVENT_SCHEMA_VERSION,
};

pub const TRACE_CATEGORIES: [&str; 10] = [
    "frontend", "ipc", "runtime", "decoder", "reader", "preview", "audio", "effects", "renderer",
    "export",
];

const METRIC_SUBDIRS: [&str; 7] = [
    "cpu", "memory", "gpu", "cache", "queue", "latency", "throughput",
];
const VISUAL_SUBDIRS: [&str; 5] = [
    "state_snapshots",
    "frame_sequences",
    "selected_frames",
    "comparisons",
    "anomalies",
];
const AUDIO_SUBDIRS: [&str; 4] = ["timing", "synchronization", "samples", "anomalies"];

const PHASE_RECORDING: u8 = 0;
const PHASE_PAUSED: u8 = 1;
const PHASE_STOPPED: u8 = 2;

/// Default bounded deep-diagnostic window.
pub const DEFAULT_DEEP_WINDOW_MS: u64 = 30_000;
/// Upper bound on queued visual records before oldest are dropped.
const MAX_VISUAL_QUEUE: usize = 512;

fn default_true() -> bool {
    true
}
fn default_capacity() -> usize {
    DEFAULT_EVENT_BUFFER_CAPACITY
}
fn default_batch() -> usize {
    1024
}
fn default_deep_window() -> u64 {
    DEFAULT_DEEP_WINDOW_MS
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionConfig {
    pub output_root: PathBuf,
    #[serde(default)]
    pub profile: MeasurementProfile,
    /// When true (default), genuinely idle periods throttle to Baseline.
    #[serde(default = "default_true")]
    pub auto_idle_throttle: bool,
    #[serde(default = "default_capacity")]
    pub event_buffer_capacity: usize,
    /// Bounded window used when the configured profile is Deep.
    #[serde(default = "default_deep_window")]
    pub deep_window_ms: u64,
    #[serde(default)]
    pub scenario_id: Option<String>,
    #[serde(default = "default_true")]
    pub capture_visual_state: bool,
    #[serde(default = "default_batch")]
    pub max_events_per_batch: usize,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            output_root: std::env::temp_dir().join("octavius-mds-sessions"),
            profile: MeasurementProfile::Active,
            auto_idle_throttle: true,
            event_buffer_capacity: DEFAULT_EVENT_BUFFER_CAPACITY,
            deep_window_ms: DEFAULT_DEEP_WINDOW_MS,
            scenario_id: None,
            capture_visual_state: true,
            max_events_per_batch: default_batch(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionEnvironment {
    #[serde(default)]
    pub captured_at_ms: u64,
    #[serde(default)]
    pub repo_head: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub build_profile: String,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub protocol_version: String,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub arch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_model: Option<String>,
    #[serde(default)]
    pub logical_cpus: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_ram_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_ram_bytes: Option<u64>,
    #[serde(default)]
    pub gpu_adapters: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_vram_bytes: Option<u64>,
    #[serde(default)]
    pub mds_version: String,
    #[serde(default)]
    pub extra: serde_json::Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CacheSnapshot {
    pub name: String,
    #[serde(default)]
    pub hits: u64,
    #[serde(default)]
    pub misses: u64,
    #[serde(default)]
    pub insertions: u64,
    #[serde(default)]
    pub replacements: u64,
    #[serde(default)]
    pub evictions: u64,
    #[serde(default)]
    pub retained_bytes: u64,
    #[serde(default)]
    pub peak_bytes: u64,
    #[serde(default)]
    pub capacity_bytes: u64,
    #[serde(default)]
    pub shared_refs: u64,
    #[serde(default)]
    pub rejected_admissions: u64,
    #[serde(default)]
    pub lookup_latency_ns: u64,
    #[serde(default)]
    pub insert_latency_ns: u64,
    #[serde(default)]
    pub lock_wait_ns: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChildProcessSample {
    pub pid: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_set_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResourceProbeSample {
    pub wall_ms: u64,
    pub mono_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_rss_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_private_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_cpu_percent: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_available_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_commit_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_cpu_percent: Option<f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gpu_engines: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_dedicated_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_shared_bytes: Option<u64>,
    #[serde(default)]
    pub oamr_total_bytes: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub oamr_subsystems: BTreeMap<String, u64>,
    #[serde(default)]
    pub pressure_tier: String,
    #[serde(default)]
    pub pressure_level: f64,
    #[serde(default)]
    pub reclaims_triggered: u64,
    #[serde(default)]
    pub admission_rejections: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub child_processes: Vec<ChildProcessSample>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caches: Vec<CacheSnapshot>,
    #[serde(default)]
    pub extra: serde_json::Value,
}

/// Bridge from the MDS collector to existing telemetry capture (no duplicate
/// sampling implementation: the shell probe calls the existing
/// `resource_telemetry`, OAMR and `preview_perf` sources).
pub trait ResourceProbe: Send + Sync {
    fn environment(&self) -> SessionEnvironment {
        SessionEnvironment::default()
    }
    fn sample(&self) -> ResourceProbeSample {
        ResourceProbeSample::default()
    }
    /// Extra clock-anchor fields (e.g. protocol `clock_anchor()`), recorded in
    /// the manifest for cross-process correlation.
    fn clock_anchor_extra(&self) -> serde_json::Value {
        serde_json::Value::Null
    }
}

#[derive(Debug, Default)]
pub struct NoopProbe;

impl ResourceProbe for NoopProbe {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionCounters {
    pub events_emitted: u64,
    pub events_written: u64,
    pub events_dropped: u64,
    pub overflow_events: u64,
    pub lock_contention_drops: u64,
    pub filtered_by_profile: u64,
    pub dropped_bytes: u64,
    pub bytes_written: u64,
    pub resource_samples: u64,
    pub visual_records: u64,
    pub visual_snapshots: u64,
    pub state_transitions: u64,
    pub flush_count: u64,
    pub total_flush_ns: u64,
    pub max_flush_ns: u64,
    pub collector_overhead_ns: u64,
    pub collector_ticks: u64,
    pub write_errors: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionManifest {
    pub artifact_schema_version: u32,
    pub event_schema_version: u16,
    pub session_id: String,
    /// `recording` | `paused` | `finalized`
    pub status: String,
    pub started_at_ms: u64,
    pub stopped_at_ms: Option<u64>,
    pub scenario_id: Option<String>,
    pub clock_anchor: clock::ClockAnchor,
    pub clock_anchor_extra: serde_json::Value,
    pub config: SessionConfig,
    pub environment: SessionEnvironment,
    pub counters: SessionCounters,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionOutcome {
    pub session_id: String,
    pub dir: String,
    pub duration_ms: u64,
    pub events_written: u64,
    pub events_dropped: u64,
    pub resource_samples: u64,
    pub visual_snapshots: u64,
    pub state_transitions: u64,
    pub report_path: String,
    pub summary_path: String,
    pub findings: Vec<crate::analysis::Finding>,
    pub analysis_ok: bool,
    pub analysis_error: Option<String>,
}

struct RecorderInner {
    session_id: String,
    dir: PathBuf,
    config: SessionConfig,
    queue: EventQueue,
    activity: Arc<ActivityManager>,
    probe: Arc<dyn ResourceProbe>,
    phase: AtomicU8,
    active: AtomicBool,
    stop: AtomicBool,
    cached_profile: AtomicU8,
    wake_lock: Mutex<bool>,
    wake_cv: Condvar,
    next_event_id: AtomicU64,
    next_span_id: AtomicU64,
    next_trace_id: AtomicU64,
    next_visual_seq: AtomicU64,
    next_snapshot_seq: AtomicU64,
    snapshot_writes: AtomicU64,
    filtered_by_profile: AtomicU64,
    write_errors: AtomicU64,
    deep_until_ms: AtomicU64,
    started_mono_ns: u64,
    started_wall_ms: u64,
    manifest: Mutex<SessionManifest>,
    counters: Mutex<SessionCounters>,
    visual_queue: Mutex<Vec<VisualStateRecord>>,
    collector: Mutex<Option<JoinHandle<()>>>,
}

fn profile_to_u8(p: MeasurementProfile) -> u8 {
    match p {
        MeasurementProfile::Baseline => 0,
        MeasurementProfile::Active => 1,
        MeasurementProfile::Deep => 2,
    }
}

fn profile_from_u8(v: u8) -> MeasurementProfile {
    match v {
        0 => MeasurementProfile::Baseline,
        2 => MeasurementProfile::Deep,
        _ => MeasurementProfile::Active,
    }
}

/// Trace category for a subsystem (routes events into `traces/<category>/`).
pub fn category_for_subsystem(s: Subsystem) -> &'static str {
    match s {
        Subsystem::UiShell
        | Subsystem::UiPanels
        | Subsystem::UiTimeline
        | Subsystem::UiPlayer
        | Subsystem::FeState
        | Subsystem::FeBridge
        | Subsystem::FeAi => "frontend",
        Subsystem::Ipc => "ipc",
        Subsystem::MeDecode | Subsystem::MeProviders | Subsystem::MeIngest => "decoder",
        Subsystem::ShPreview | Subsystem::ShPreviewCache => "reader",
        Subsystem::ShDelivery => "preview",
        Subsystem::PbAudio => "audio",
        Subsystem::EvCore | Subsystem::RdCpu => "effects",
        Subsystem::GpuExec | Subsystem::RgGraph => "renderer",
        Subsystem::ExRuntime | Subsystem::ExAudio | Subsystem::ExEncode | Subsystem::ExPreflight => {
            "export"
        }
        _ => "runtime",
    }
}

fn create_session_layout(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    for cat in TRACE_CATEGORIES {
        fs::create_dir_all(dir.join("traces").join(cat))?;
    }
    for sub in METRIC_SUBDIRS {
        fs::create_dir_all(dir.join("metrics").join(sub))?;
    }
    for sub in VISUAL_SUBDIRS {
        fs::create_dir_all(dir.join("visual").join(sub))?;
    }
    for sub in AUDIO_SUBDIRS {
        fs::create_dir_all(dir.join("audio").join(sub))?;
    }
    fs::create_dir_all(dir.join("analysis"))?;
    fs::create_dir_all(dir.join("reports"))?;
    Ok(())
}

/// Atomic JSON write: temp file in the same directory then rename.
pub fn write_json_atomic(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("path has no parent: {}", path.display()))?;
    fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("invalid file name: {}", path.display()))?;
    let tmp = parent.join(format!("{file_name}.tmp"));
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    fs::write(&tmp, bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), path.display()))
}

struct TraceWriters {
    dir: PathBuf,
    writers: std::collections::HashMap<&'static str, BufWriter<File>>,
}

impl TraceWriters {
    fn new(session_dir: &Path) -> Self {
        Self {
            dir: session_dir.to_path_buf(),
            writers: std::collections::HashMap::new(),
        }
    }

    fn write_event(&mut self, ev: &MdsEvent) -> std::io::Result<u64> {
        let cat = category_for_subsystem(ev.subsystem);
        if !self.writers.contains_key(cat) {
            let path = self.dir.join("traces").join(cat).join("events.jsonl");
            let file = OpenOptions::new().create(true).append(true).open(&path)?;
            self.writers
                .insert(cat, BufWriter::with_capacity(64 * 1024, file));
        }
        let line = serde_json::to_vec(ev)?;
        let w = self
            .writers
            .get_mut(cat)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "writer missing"))?;
        w.write_all(&line)?;
        w.write_all(b"\n")?;
        Ok((line.len() + 1) as u64)
    }

    fn flush_all(&mut self) -> std::io::Result<()> {
        for w in self.writers.values_mut() {
            w.flush()?;
        }
        Ok(())
    }
}

/// Live MDS session recorder. Cheap to clone (`Arc`-backed).
pub struct SessionRecorder {
    inner: Arc<RecorderInner>,
}

impl SessionRecorder {
    /// Start a session using the process-global activity manager.
    pub fn start(
        config: SessionConfig,
        probe: Arc<dyn ResourceProbe>,
    ) -> Result<Arc<Self>, String> {
        Self::start_with_activity(config, probe, Arc::new(ActivityManager::new(clock::mono_ms())))
    }

    /// Start a session with an explicit activity manager (tests / shared
    /// process-global manager).
    pub fn start_with_activity(
        config: SessionConfig,
        probe: Arc<dyn ResourceProbe>,
        activity: Arc<ActivityManager>,
    ) -> Result<Arc<Self>, String> {
        let started_wall_ms = clock::wall_ms();
        let started_mono_ns = clock::mono_ns();
        let started_mono_ms = started_mono_ns / 1_000_000;
        let session_id = new_session_id(started_wall_ms);
        let dir = config
            .output_root
            .join(format!("MDS_SESSION_{}_{}", started_wall_ms, session_id));
        create_session_layout(&dir).map_err(|e| format!("create session dir: {e}"))?;

        let mut environment = probe.environment();
        environment.captured_at_ms = started_wall_ms;
        if environment.mds_version.is_empty() {
            environment.mds_version = env!("CARGO_PKG_VERSION").to_string();
        }

        let deep_until_ms = if config.profile == MeasurementProfile::Deep {
            started_mono_ms.saturating_add(config.deep_window_ms.max(1_000))
        } else {
            0
        };
        let cached_profile = if deep_until_ms > started_mono_ms {
            MeasurementProfile::Deep
        } else {
            config.profile
        };

        let clock_anchor = clock::clock_anchor();
        let clock_anchor_extra = probe.clock_anchor_extra();
        let manifest = SessionManifest {
            artifact_schema_version: ARTIFACT_SCHEMA_VERSION,
            event_schema_version: EVENT_SCHEMA_VERSION,
            session_id: session_id.clone(),
            status: "recording".to_string(),
            started_at_ms: started_wall_ms,
            stopped_at_ms: None,
            scenario_id: config.scenario_id.clone(),
            clock_anchor,
            clock_anchor_extra: clock_anchor_extra.clone(),
            config: config.clone(),
            environment: environment.clone(),
            counters: SessionCounters::default(),
        };

        let inner = Arc::new(RecorderInner {
            session_id,
            dir: dir.clone(),
            queue: EventQueue::new(config.event_buffer_capacity),
            activity,
            probe,
            config,
            phase: AtomicU8::new(PHASE_RECORDING),
            active: AtomicBool::new(true),
            stop: AtomicBool::new(false),
            cached_profile: AtomicU8::new(profile_to_u8(cached_profile)),
            wake_lock: Mutex::new(false),
            wake_cv: Condvar::new(),
            next_event_id: AtomicU64::new(0),
            next_span_id: AtomicU64::new(0),
            next_trace_id: AtomicU64::new(0),
            next_visual_seq: AtomicU64::new(0),
            next_snapshot_seq: AtomicU64::new(0),
            snapshot_writes: AtomicU64::new(0),
            filtered_by_profile: AtomicU64::new(0),
            write_errors: AtomicU64::new(0),
            deep_until_ms: AtomicU64::new(deep_until_ms),
            started_mono_ns,
            started_wall_ms,
            manifest: Mutex::new(manifest.clone()),
            counters: Mutex::new(SessionCounters::default()),
            visual_queue: Mutex::new(Vec::new()),
            collector: Mutex::new(None),
        });

        // Write static artifacts before starting the collector.
        write_json_atomic(
            &dir.join("session_manifest.json"),
            &serde_json::to_value(&manifest).map_err(|e| e.to_string())?,
        )?;
        write_json_atomic(
            &dir.join("event_schema.json"),
            &event_schema_json(),
        )?;
        write_json_atomic(
            &dir.join("subsystem_registry.json"),
            &serde_json::to_value(crate::registry::subsystem_registry())
                .map_err(|e| e.to_string())?,
        )?;
        write_json_atomic(
            &dir.join("system_environment.json"),
            &serde_json::to_value(&environment).map_err(|e| e.to_string())?,
        )?;

        let collector_inner = Arc::clone(&inner);
        let handle = std::thread::Builder::new()
            .name("octavius-mds-collector".to_string())
            .spawn(move || collector_loop(collector_inner))
            .map_err(|e| format!("spawn MDS collector: {e}"))?;
        *inner
            .collector
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(handle);

        Ok(Arc::new(Self { inner }))
    }

    pub fn session_id(&self) -> &str {
        &self.inner.session_id
    }

    pub fn dir(&self) -> &Path {
        &self.inner.dir
    }

    pub fn is_active(&self) -> bool {
        self.inner.active.load(Ordering::Relaxed)
    }

    pub fn phase(&self) -> &'static str {
        match self.inner.phase.load(Ordering::Acquire) {
            PHASE_RECORDING => "recording",
            PHASE_PAUSED => "paused",
            _ => "stopped",
        }
    }

    pub fn effective_profile(&self) -> MeasurementProfile {
        profile_from_u8(self.inner.cached_profile.load(Ordering::Relaxed))
    }

    pub fn alloc_trace_id(&self) -> u64 {
        self.inner.next_trace_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn alloc_span_id(&self) -> u64 {
        self.inner.next_span_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Build a point/span event pre-filled with this session's identity.
    pub fn new_event(&self, kind: EventKind, subsystem: Subsystem, op: impl Into<String>) -> MdsEvent {
        let mut ev = MdsEvent::new(kind, subsystem, op);
        ev.session_id = self.inner.session_id.clone();
        ev.event_id = self.inner.next_event_id.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(sc) = &self.inner.config.scenario_id {
            ev.scenario_id = sc.clone();
        }
        ev
    }

    /// Non-blocking hot-path event submission. Applies the current profile's
    /// retention policy and fills identity/timestamp fields.
    pub fn record_event(&self, mut event: MdsEvent) -> bool {
        if !self.inner.active.load(Ordering::Relaxed) {
            return false;
        }
        let profile = profile_from_u8(self.inner.cached_profile.load(Ordering::Relaxed));
        if !profile.accepts(event.kind) {
            self.inner.filtered_by_profile.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        if event.schema_version == 0 {
            event.schema_version = EVENT_SCHEMA_VERSION;
        }
        if event.session_id.is_empty() {
            event.session_id = self.inner.session_id.clone();
        }
        if event.event_id == 0 {
            event.event_id = self.inner.next_event_id.fetch_add(1, Ordering::Relaxed) + 1;
        }
        if event.scenario_id.is_empty() {
            if let Some(sc) = &self.inner.config.scenario_id {
                event.scenario_id = sc.clone();
            }
        }
        if event.wall_ms == 0 {
            event.wall_ms = clock::wall_ms();
        }
        if event.thread.is_empty() {
            event.thread = crate::schema::current_thread_label();
        }
        self.inner.queue.try_push(event)
    }

    /// Record a visual-state record (queued for the collector to persist under
    /// `visual/state_snapshots/`).
    pub fn record_visual_state(&self, record: VisualStateRecord) -> bool {
        if !self.inner.active.load(Ordering::Relaxed) {
            return false;
        }
        let mut guard = self
            .inner
            .visual_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if guard.len() >= MAX_VISUAL_QUEUE {
            guard.remove(0);
        }
        guard.push(record);
        drop(guard);
        let ev = self
            .new_event(EventKind::VisualState, Subsystem::UiPlayer, "visual_state_record")
            .with_detail("visual record queued");
        self.inner.queue.try_push(ev)
    }

    /// Mark an important moment (never filtered out under Baseline).
    pub fn mark(&self, label: &str, detail: Option<&str>) -> bool {
        let mut ev = self.new_event(EventKind::Marker, Subsystem::ShRuntime, format!("mark:{label}"));
        if let Some(d) = detail {
            ev = ev.with_detail(d);
        }
        self.record_event(ev)
    }

    /// Record a manual annotation.
    pub fn annotate(&self, label: &str, detail: Option<&str>) -> bool {
        let mut ev = self.new_event(
            EventKind::Annotation,
            Subsystem::ShRuntime,
            format!("annotate:{label}"),
        );
        if let Some(d) = detail {
            ev = ev.with_detail(d);
        }
        self.record_event(ev)
    }

    /// Arm (or clear with `duration_ms == 0`) a bounded deep-diagnostic window.
    pub fn request_deep(&self, duration_ms: u64) -> Result<u64, String> {
        if self.inner.phase.load(Ordering::Acquire) == PHASE_STOPPED {
            return Err("session is stopped".to_string());
        }
        let now_ms = clock::mono_ms();
        if duration_ms == 0 {
            self.inner.deep_until_ms.store(0, Ordering::Relaxed);
            self.wake();
            return Ok(0);
        }
        let until = now_ms.saturating_add(duration_ms);
        self.inner.deep_until_ms.store(until, Ordering::Relaxed);
        self.inner
            .cached_profile
            .store(profile_to_u8(MeasurementProfile::Deep), Ordering::Relaxed);
        self.wake();
        Ok(until)
    }

    /// Pause detailed collection (collector thread stays alive, sampling and
    /// event acceptance stop; markers/annotations are ignored until resume).
    pub fn pause(&self) -> Result<(), String> {
        match self.inner.phase.load(Ordering::Acquire) {
            PHASE_STOPPED => return Err("session is stopped".to_string()),
            PHASE_PAUSED => return Ok(()),
            _ => {}
        }
        self.inner.phase.store(PHASE_PAUSED, Ordering::Release);
        self.inner.active.store(false, Ordering::Release);
        self.wake();
        Ok(())
    }

    /// Resume collection after `pause`.
    pub fn resume(&self) -> Result<(), String> {
        match self.inner.phase.load(Ordering::Acquire) {
            PHASE_STOPPED => return Err("session is stopped".to_string()),
            PHASE_RECORDING => return Ok(()),
            _ => {}
        }
        self.inner.phase.store(PHASE_RECORDING, Ordering::Release);
        self.inner.active.store(true, Ordering::Release);
        self.wake();
        Ok(())
    }

    /// Take a synchronous diagnostic snapshot (explicit terminal/user request;
    /// not on a media hot path).
    pub fn snapshot(&self, reason: &str) -> Result<serde_json::Value, String> {
        let seq = self.inner.next_snapshot_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let now_ms = clock::mono_ms();
        let deep_until = self.inner.deep_until_ms.load(Ordering::Relaxed);
        let activity = self.inner.activity.compute_snapshot(
            now_ms,
            self.inner.config.profile,
            self.inner.config.auto_idle_throttle,
            deep_until,
        );
        let probe_sample = self.inner.probe.sample();
        let snapshot = serde_json::json!({
            "schema": "octavius.mds.snapshot/1",
            "session_id": self.inner.session_id,
            "seq": seq,
            "reason": reason,
            "captured_at_ms": clock::wall_ms(),
            "clock_anchor": clock::clock_anchor(),
            "activity": activity,
            "buffer": self.inner.queue.stats(),
            "counters": self.current_counters(),
            "probe": probe_sample,
        });
        let path = self
            .inner
            .dir
            .join("visual")
            .join("state_snapshots")
            .join(format!("snapshot-{seq:05}.json"));
        write_json_atomic(&path, &snapshot)?;
        self.inner.snapshot_writes.fetch_add(1, Ordering::Relaxed);
        let ev = self
            .new_event(EventKind::Lifecycle, Subsystem::ShRuntime, "snapshot")
            .with_detail(format!("seq={seq} reason={reason}"));
        let _ = self.record_event(ev);
        Ok(snapshot)
    }

    /// Force the collector to drain queued events and flush trace writers
    /// now. Bounded wait (max 2 s); used by terminal control. Never called on
    /// a media hot path.
    pub fn flush(&self, timeout_ms: u64) -> Result<serde_json::Value, String> {
        if self.inner.phase.load(Ordering::Acquire) == PHASE_STOPPED {
            return Err("MDS session is stopped".to_string());
        }
        let before = self.current_counters();
        self.wake();
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.min(2_000));
        let mut queued = self.inner.queue.stats().queued;
        let mut after = self.current_counters();
        let mut flushed = false;
        while Instant::now() < deadline {
            queued = self.inner.queue.stats().queued;
            after = self.current_counters();
            if queued == 0
                && (after.flush_count > before.flush_count
                    || after.events_written > before.events_written)
            {
                flushed = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(serde_json::json!({
            "schema": "octavius.mds.flush/1",
            "session_id": self.inner.session_id,
            "flushed": flushed,
            "queued_after": queued,
            "flush_count": after.flush_count,
            "events_written": after.events_written,
            "bytes_written": after.bytes_written,
            "write_errors": after.write_errors,
        }))
    }

    pub fn buffer_stats(&self) -> BufferStats {
        self.inner.queue.stats()
    }

    fn current_counters(&self) -> SessionCounters {
        let mut c = self
            .inner
            .counters
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let b = self.inner.queue.stats();
        c.events_emitted = b.emitted;
        c.events_dropped = b.dropped;
        c.overflow_events = b.overflow_events;
        c.lock_contention_drops = b.lock_contention_drops;
        c.dropped_bytes = b.dropped_bytes;
        c.filtered_by_profile = self.inner.filtered_by_profile.load(Ordering::Relaxed);
        c.write_errors = self.inner.write_errors.load(Ordering::Relaxed);
        c.visual_snapshots = c
            .visual_snapshots
            .saturating_add(self.inner.snapshot_writes.load(Ordering::Relaxed));
        c
    }

    /// Status JSON for terminal controls and frontend polling.
    pub fn status(&self) -> serde_json::Value {
        let now_ms = clock::mono_ms();
        let deep_until = self.inner.deep_until_ms.load(Ordering::Relaxed);
        let activity = self.inner.activity.compute_snapshot(
            now_ms,
            self.inner.config.profile,
            self.inner.config.auto_idle_throttle,
            deep_until,
        );
        serde_json::json!({
            "schema": "octavius.mds.status/1",
            "schema_version": EVENT_SCHEMA_VERSION,
            "phase": self.phase(),
            "active": self.is_active(),
            "session_id": self.inner.session_id,
            "started_mono_ns": self.inner.started_mono_ns,
            "dir": self.inner.dir.to_string_lossy(),
            "configured_profile": self.inner.config.profile.as_str(),
            "effective_profile": activity.effective_profile.as_str(),
            "deep_active_until_ms": deep_until,
            "activity": activity,
            "buffer": self.inner.queue.stats(),
            "counters": self.current_counters(),
        })
    }

    /// Stop the session, finalize artifacts and run automated analysis.
    pub fn stop(&self) -> Result<SessionOutcome, String> {
        if self.inner.phase.swap(PHASE_STOPPED, Ordering::AcqRel) == PHASE_STOPPED {
            // Already stopped: analyze whatever is on disk and return outcome.
            let analysis = crate::analysis::analyze_session_dir(&self.inner.dir);
            let dir = self.inner.dir.to_string_lossy().to_string();
            return match analysis {
                Ok(report) => Ok(SessionOutcome {
                    session_id: self.inner.session_id.clone(),
                    dir,
                    duration_ms: 0,
                    events_written: report.events_parsed as u64,
                    events_dropped: 0,
                    resource_samples: report.resource_samples as u64,
                    visual_snapshots: report.visual_snapshots as u64,
                    state_transitions: 0,
                    report_path: report.report_path,
                    summary_path: report.summary_path,
                    findings: report.findings,
                    analysis_ok: true,
                    analysis_error: None,
                }),
                Err(e) => Err(e),
            };
        }
        self.inner.active.store(false, Ordering::Release);
        self.inner.stop.store(true, Ordering::Release);
        self.wake();

        // Join the collector (bounded wait: it checks `stop` every wait cycle).
        let handle = self
            .inner
            .collector
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let mut join_error = None;
        if let Some(handle) = handle {
            if let Err(err) = handle.join() {
                join_error = Some(format!("collector thread panicked: {err:?}"));
            }
        }

        let stopped_at_ms = clock::wall_ms();
        let mut counters = self.current_counters();
        if let Some(err) = &join_error {
            counters.write_errors += 1;
            let _ = err;
        }

        let mut manifest = self
            .inner
            .manifest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        manifest.status = "finalized".to_string();
        manifest.stopped_at_ms = Some(stopped_at_ms);
        manifest.counters = counters.clone();
        write_json_atomic(
            &self.inner.dir.join("session_manifest.json"),
            &serde_json::to_value(&manifest).map_err(|e| e.to_string())?,
        )?;

        let duration_ms = stopped_at_ms.saturating_sub(self.inner.started_wall_ms);
        let analysis = crate::analysis::analyze_session_dir(&self.inner.dir);
        let dir = self.inner.dir.to_string_lossy().to_string();
        match analysis {
            Ok(report) => Ok(SessionOutcome {
                session_id: self.inner.session_id.clone(),
                dir,
                duration_ms,
                events_written: counters.events_written,
                events_dropped: counters.events_dropped,
                resource_samples: counters.resource_samples,
                visual_snapshots: counters.visual_snapshots,
                state_transitions: counters.state_transitions,
                report_path: report.report_path,
                summary_path: report.summary_path,
                findings: report.findings,
                analysis_ok: true,
                analysis_error: None,
            }),
            Err(e) => {
                let error = match join_error {
                    Some(j) => format!("{e}; {j}"),
                    None => e,
                };
                Ok(SessionOutcome {
                    session_id: self.inner.session_id.clone(),
                    dir,
                    duration_ms,
                    events_written: counters.events_written,
                    events_dropped: counters.events_dropped,
                    resource_samples: counters.resource_samples,
                    visual_snapshots: counters.visual_snapshots,
                    state_transitions: counters.state_transitions,
                    report_path: String::new(),
                    summary_path: String::new(),
                    findings: Vec::new(),
                    analysis_ok: false,
                    analysis_error: Some(error),
                })
            }
        }
    }

    fn wake(&self) {
        let mut flag = self
            .inner
            .wake_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *flag = true;
        self.inner.wake_cv.notify_all();
    }
}

static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

fn new_session_id(wall_ms: u64) -> String {
    let seq = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{:x}-{:x}-{:x}", wall_ms, std::process::id(), seq)
}

use crate::visual::VisualStateRecord;

fn collector_loop(inner: Arc<RecorderInner>) {
    let mut writers = TraceWriters::new(&inner.dir);
    let metrics_path = inner.dir.join("metrics").join("samples.jsonl");
    let mut metrics_file: Option<BufWriter<File>> = None;
    let mut last_sample_ms: u64 = 0;
    let mut local = SessionCounters::default();

    loop {
        let tick_start = Instant::now();
        let now_ms = clock::mono_ms();
        let phase = inner.phase.load(Ordering::Acquire);
        if phase == PHASE_STOPPED && inner.stop.load(Ordering::Acquire) {
            // Final drain happens below after this tick's work, then break.
        }

        // 1. Poll activity state; record transitions (never lost).
        let deep_until = inner.deep_until_ms.load(Ordering::Relaxed);
        let (snap, transition) = inner.activity.poll(
            now_ms,
            inner.config.profile,
            inner.config.auto_idle_throttle,
            deep_until,
        );
        inner
            .cached_profile
            .store(profile_to_u8(snap.effective_profile), Ordering::Relaxed);

        let mut pending: Vec<MdsEvent> = Vec::new();
        if let Some(prev) = transition {
            local.state_transitions += 1;
            let detail = serde_json::json!({
                "from_state": prev.measurement_state.as_str(),
                "to_state": snap.measurement_state.as_str(),
                "from_profile": prev.effective_profile.as_str(),
                "to_profile": snap.effective_profile.as_str(),
                "interaction": snap.interaction,
                "runtime": snap.runtime,
                "reason": snap.reason,
            })
            .to_string();
            let mut ev = MdsEvent::new(
                EventKind::StateTransition,
                Subsystem::ShRuntime,
                "activity_transition",
            );
            ev.session_id = inner.session_id.clone();
            ev.event_id = inner.next_event_id.fetch_add(1, Ordering::Relaxed) + 1;
            ev.wall_ms = clock::wall_ms();
            ev.detail = Some(detail);
            pending.push(ev);
        }

        // 2. Drain bounded event queue.
        let batch = inner.queue.drain(inner.config.max_events_per_batch.max(1));
        pending.extend(batch);

        // 3. Write pending events to category trace files.
        for ev in &pending {
            match writers.write_event(ev) {
                Ok(bytes) => {
                    local.events_written += 1;
                    local.bytes_written += bytes;
                }
                Err(_) => {
                    local.write_errors += 1;
                    inner.write_errors.fetch_add(1, Ordering::Relaxed);
                }
            }
        }

        // 4. Drain visual-state queue to individual JSON files.
        let visual_batch: Vec<VisualStateRecord> = {
            let mut q = inner.visual_queue.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *q)
        };
        for record in visual_batch {
            let seq = inner.next_visual_seq.fetch_add(1, Ordering::Relaxed) + 1;
            let path = inner
                .dir
                .join("visual")
                .join("state_snapshots")
                .join(format!("visual-{seq:05}.json"));
            match serde_json::to_value(&record) {
                Ok(v) => match write_json_atomic(&path, &v) {
                    Ok(()) => {
                        local.visual_records += 1;
                        local.visual_snapshots += 1;
                    }
                    Err(_) => {
                        local.write_errors += 1;
                        inner.write_errors.fetch_add(1, Ordering::Relaxed);
                    }
                },
                Err(_) => {
                    local.write_errors += 1;
                    inner.write_errors.fetch_add(1, Ordering::Relaxed);
                }
            }
        }

        // 5. Adaptive resource sampling (only while recording).
        let interval = snap.effective_profile.sample_interval_ms();
        let should_sample = phase == PHASE_RECORDING
            && (last_sample_ms == 0 || now_ms.saturating_sub(last_sample_ms) >= interval);
        if should_sample {
            let sample_start = Instant::now();
            let mut sample = inner.probe.sample();
            if sample.wall_ms == 0 {
                sample.wall_ms = clock::wall_ms();
            }
            if sample.mono_ms == 0 {
                sample.mono_ms = now_ms;
            }
            if metrics_file.is_none() {
                match OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&metrics_path)
                {
                    Ok(f) => metrics_file = Some(BufWriter::with_capacity(32 * 1024, f)),
                    Err(_) => {
                        local.write_errors += 1;
                        inner.write_errors.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            if let Some(f) = metrics_file.as_mut() {
                match serde_json::to_writer(&mut *f, &sample) {
                    Ok(()) => {
                        let _ = f.write_all(b"\n");
                        local.resource_samples += 1;
                    }
                    Err(_) => {
                        local.write_errors += 1;
                        inner.write_errors.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            local.collector_overhead_ns += sample_start.elapsed().as_nanos() as u64;
            last_sample_ms = now_ms;
        }

        // 6. Flush trace + metric writers every tick.
        let flush_start = Instant::now();
        if writers.flush_all().is_ok() {
            if let Some(f) = metrics_file.as_mut() {
                let _ = f.flush();
            }
        }
        let flush_ns = flush_start.elapsed().as_nanos() as u64;
        local.flush_count += 1;
        local.total_flush_ns += flush_ns;
        local.max_flush_ns = local.max_flush_ns.max(flush_ns);

        let tick_ns = tick_start.elapsed().as_nanos() as u64;
        local.collector_overhead_ns += tick_ns;
        local.collector_ticks += 1;

        // Publish counters snapshot.
        if let Ok(mut c) = inner.counters.lock() {
            *c = local.clone();
        }

        if inner.stop.load(Ordering::Acquire) {
            // Final drain: write any remaining queued events before exit.
            loop {
                let rest = inner.queue.drain(4096);
                if rest.is_empty() {
                    break;
                }
                for ev in &rest {
                    match writers.write_event(ev) {
                        Ok(bytes) => {
                            local.events_written += 1;
                            local.bytes_written += bytes;
                        }
                        Err(_) => {
                            local.write_errors += 1;
                            inner.write_errors.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            }
            let _ = writers.flush_all();
            if let Some(f) = metrics_file.as_mut() {
                let _ = f.flush();
            }
            if let Ok(mut c) = inner.counters.lock() {
                *c = local.clone();
            }
            break;
        }

        // 7. Wait until next poll/sample deadline or wake signal.
        let wait_ms = {
            let next_sample_due = if last_sample_ms == 0 {
                0
            } else {
                interval.saturating_sub(now_ms.saturating_sub(last_sample_ms))
            };
            // Poll activity at least every 200ms so transitions are timely,
            // and at most every 500ms otherwise.
            next_sample_due.clamp(50, 500)
        };
        let flag = inner.wake_lock.lock().unwrap_or_else(|e| e.into_inner());
        if inner.stop.load(Ordering::Acquire) {
            continue;
        }
        let (mut guard, _timeout) = inner
            .wake_cv
            .wait_timeout(flag, Duration::from_millis(wait_ms))
            .unwrap_or_else(|e| e.into_inner());
        *guard = false;
    }
}

/// Run a controlled synthetic session for tests and self-checks.
pub fn run_synthetic_self_check(output_root: &Path) -> Result<SessionOutcome, String> {
    let config = SessionConfig {
        output_root: output_root.to_path_buf(),
        profile: MeasurementProfile::Active,
        event_buffer_capacity: 512,
        scenario_id: Some("mds-self-check".to_string()),
        ..Default::default()
    };
    let recorder = SessionRecorder::start(config, Arc::new(NoopProbe))?;
    let trace = recorder.alloc_trace_id();
    let parent = recorder.alloc_span_id();
    let child = recorder.alloc_span_id();
    let t0 = clock::mono_ns();
    let cmd = recorder
        .new_event(EventKind::Command, Subsystem::Ipc, "octavius_dispatch:UpdateDetails")
        .with_trace(trace, parent, 0)
        .with_ids("cmd:UpdateDetails", "rev:2")
        .with_bytes(128, 0, 0)
        .finish_span(t0 + 4_000_000);
    recorder.record_event(cmd);
    let ipc = recorder
        .new_event(EventKind::Span, Subsystem::ShRuntime, "render_publish")
        .with_trace(trace, child, parent)
        .with_frame(12, 1, 2, Some(480_000))
        .finish_span(t0 + 4_000_000 + 6_000_000);
    recorder.record_event(ipc);
    let _ = recorder.mark("self-check", Some("synthetic chain"));
    let _ = recorder.annotate("note", Some("synthetic annotation"));
    let _ = recorder.snapshot("self-check")?;
    let _ = recorder.request_deep(500);
    recorder.stop()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visual::{ExpectedVisualProps, FramePixelEvidence, Geometry, RegionRect, TextLayoutEvidence, VisualStyle};

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "octavius-mds-{tag}-{}-{}",
            std::process::id(),
            SESSION_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn wait_until(mut f: impl FnMut() -> bool, timeout_ms: u64) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(timeout_ms) {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        f()
    }

    #[test]
    fn session_lifecycle_writes_artifacts_and_analysis() {
        let root = temp_root("lifecycle");
        let outcome = run_synthetic_self_check(&root).expect("self check session");
        assert!(outcome.analysis_ok, "analysis error: {:?}", outcome.analysis_error);
        let dir = PathBuf::from(&outcome.dir);
        assert!(dir.join("session_manifest.json").is_file());
        assert!(dir.join("system_environment.json").is_file());
        assert!(dir.join("subsystem_registry.json").is_file());
        assert!(dir.join("event_schema.json").is_file());
        assert!(dir.join("analysis/session_summary.json").is_file());
        assert!(dir.join("analysis/pipeline_graph.json").is_file());
        assert!(dir.join("analysis/latency_breakdown.json").is_file());
        assert!(dir.join("analysis/memory_analysis.json").is_file());
        assert!(dir.join("analysis/cache_analysis.json").is_file());
        assert!(dir.join("analysis/visual_mismatches.json").is_file());
        assert!(dir.join("analysis/subsystem_findings.json").is_file());
        assert!(dir.join("reports/MACHINE_READABLE_SUMMARY.json").is_file());
        assert!(dir.join("reports/MASTER_SESSION_REPORT.md").is_file());
        assert!(dir.join("traces/ipc/events.jsonl").is_file());
        assert!(dir.join("traces/runtime/events.jsonl").is_file());
        assert!(dir.join("visual/state_snapshots").is_dir());

        let manifest: SessionManifest =
            serde_json::from_str(&fs::read_to_string(dir.join("session_manifest.json")).unwrap())
                .unwrap();
        assert_eq!(manifest.status, "finalized");
        assert!(manifest.stopped_at_ms.is_some());
        assert_eq!(manifest.session_id, outcome.session_id);
        assert!(manifest.counters.events_written >= 4);
        assert!(manifest.counters.visual_snapshots >= 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bounded_buffer_reports_drops_and_stop_still_finalizes() {
        let root = temp_root("drops");
        let config = SessionConfig {
            output_root: root.clone(),
            event_buffer_capacity: 32,
            max_events_per_batch: 4,
            ..Default::default()
        };
        let recorder = SessionRecorder::start(config, Arc::new(NoopProbe)).unwrap();
        for i in 0..400 {
            let ev = recorder
                .new_event(EventKind::Span, Subsystem::ShRuntime, format!("burst-{i}"))
                .finish_span(clock::mono_ns());
            recorder.record_event(ev);
        }
        let outcome = recorder.stop().unwrap();
        assert!(outcome.analysis_ok);
        assert!(outcome.events_dropped > 0 || outcome.events_written > 0);
        let summary: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(Path::new(&outcome.dir).join("reports/MACHINE_READABLE_SUMMARY.json"))
                .unwrap(),
        )
        .unwrap();
        assert!(summary.get("event_loss").is_some());
        let _ = fs::remove_dir_all(&outcome.dir);
    }

    #[test]
    fn flush_drains_events_while_session_is_still_recording() {
        let root = temp_root("flush");
        let recorder = SessionRecorder::start(
            SessionConfig {
                output_root: root.clone(),
                profile: MeasurementProfile::Active,
                event_buffer_capacity: 256,
                ..Default::default()
            },
            Arc::new(NoopProbe),
        )
        .unwrap();
        let ev = recorder
            .new_event(EventKind::Command, Subsystem::ShRuntime, "flush_probe")
            .finish_span(clock::mono_ns());
        assert!(recorder.record_event(ev));
        let result = recorder.flush(1_000).unwrap();
        assert_eq!(result["flushed"], true, "{result}");
        assert_eq!(result["queued_after"], 0);
        assert!(result["events_written"].as_u64().unwrap_or(0) >= 1);
        assert_eq!(recorder.phase(), "recording");
        let trace = fs::read_to_string(recorder.dir().join("traces/runtime/events.jsonl")).unwrap();
        assert!(trace.contains("flush_probe"), "trace must be on disk after flush");
        let outcome = recorder.stop().unwrap();
        let _ = fs::remove_dir_all(&outcome.dir);
    }

    #[test]
    fn pause_resume_and_deep_window_control_collection() {
        let root = temp_root("controls");
        let config = SessionConfig {
            output_root: root.clone(),
            event_buffer_capacity: 256,
            ..Default::default()
        };
        let recorder = SessionRecorder::start(config, Arc::new(NoopProbe)).unwrap();
        assert!(recorder.is_active());
        recorder.pause().unwrap();
        assert!(!recorder.is_active());
        assert_eq!(recorder.phase(), "paused");
        let ev = recorder
            .new_event(EventKind::Span, Subsystem::ShRuntime, "while_paused")
            .finish_span(clock::mono_ns());
        assert!(!recorder.record_event(ev));
        recorder.resume().unwrap();
        assert!(recorder.is_active());
        let until = recorder.request_deep(250).unwrap();
        assert!(until > 0);
        assert_eq!(recorder.effective_profile(), MeasurementProfile::Deep);
        // Wait for the bounded window to expire; collector reverts profile.
        assert!(
            wait_until(|| recorder.effective_profile() != MeasurementProfile::Deep, 3_000),
            "deep window did not expire"
        );
        let status = recorder.status();
        assert_eq!(status["phase"], "recording");
        let outcome = recorder.stop().unwrap();
        assert!(outcome.analysis_ok);
        let _ = fs::remove_dir_all(&outcome.dir);
    }

    #[test]
    fn activity_transitions_are_recorded_and_first_interaction_kept() {
        let root = temp_root("activity");
        let activity = Arc::new(ActivityManager::new(clock::mono_ms()));
        let config = SessionConfig {
            output_root: root.clone(),
            profile: MeasurementProfile::Active,
            auto_idle_throttle: true,
            event_buffer_capacity: 512,
            ..Default::default()
        };
        let recorder =
            SessionRecorder::start_with_activity(config, Arc::new(NoopProbe), Arc::clone(&activity))
                .unwrap();
        // Let the collector observe idle transition after hysteresis (created_ms
        // was ~now; wait past 1500ms) AND record the transition event.
        assert!(
            wait_until(|| {
                let status = recorder.status();
                status["activity"]["measurement_state"] == "genuine_idle"
                    && status["counters"]["state_transitions"].as_u64().unwrap_or(0) >= 1
            }, 4_000),
            "did not reach genuine idle: {}",
            recorder.status()
        );
        // First meaningful interaction must be accepted even under Baseline.
        assert!(activity.note_interaction(
            crate::activity::InteractionKind::Click,
            clock::mono_ms()
        ));
        let ev = recorder
            .new_event(EventKind::UserInteraction, Subsystem::UiShell, "click")
            .with_detail("button=primary");
        assert!(recorder.record_event(ev), "first interaction event must not be lost");
        let outcome = recorder.stop().unwrap();
        assert!(outcome.state_transitions >= 1);
        let transitions = fs::read_to_string(
            Path::new(&outcome.dir).join("traces/runtime/events.jsonl"),
        )
        .unwrap();
        assert!(transitions.contains("activity_transition"), "trace: {transitions}");
        assert!(transitions.contains("genuine_idle"), "trace: {transitions}");
        let _ = fs::remove_dir_all(&outcome.dir);
    }

    #[test]
    fn visual_state_records_and_snapshot_persist() {
        let root = temp_root("visual");
        let recorder = SessionRecorder::start(SessionConfig {
            output_root: root.clone(),
            ..Default::default()
        }, Arc::new(NoopProbe))
        .unwrap();
        let record = VisualStateRecord {
            schema_version: EVENT_SCHEMA_VERSION,
            captured_at_ms: clock::wall_ms(),
            object_id: "caption-1".to_string(),
            component_id: Some("CaptionOverlay".to_string()),
            project_id: None,
            timeline_item_id: None,
            frame_id: Some("frame-1".to_string()),
            geometry: Geometry::default(),
            style: VisualStyle {
                background_color: Some("rgba(0,0,0,0.5)".to_string()),
                ..Default::default()
            },
            text: TextLayoutEvidence::default(),
            render: Default::default(),
            expected: Some(ExpectedVisualProps {
                background_transparent: Some(true),
                ..Default::default()
            }),
            differences: Vec::new(),
            pixel_evidence: Some(FramePixelEvidence {
                frame_id: Some("frame-1".to_string()),
                frame_width: 8,
                frame_height: 8,
                region: RegionRect { x: 0, y: 0, width: 8, height: 8 },
                sampled_pixels: 64,
                total_pixels_in_region: 64,
                mean_rgba: [10.0, 10.0, 10.0, 128.0],
                min_alpha: 128,
                max_alpha: 128,
                non_transparent_ratio: 1.0,
                semi_transparent_ratio: 1.0,
                opaque_ratio: 0.0,
                background_detected: true,
                sampling_stride: 1,
                note: None,
            }),
        };
        assert!(recorder.record_visual_state(record));
        let _ = recorder.snapshot("visual-test").unwrap();
        let outcome = recorder.stop().unwrap();
        assert!(outcome.analysis_ok);
        assert!(outcome.visual_snapshots >= 1);
        let visual_dir = Path::new(&outcome.dir).join("visual/state_snapshots");
        let files: Vec<_> = fs::read_dir(&visual_dir).unwrap().collect();
        assert!(files.len() >= 2, "expected snapshot + visual record, got {}", files.len());
        let mismatches: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(Path::new(&outcome.dir).join("analysis/visual_mismatches.json"))
                .unwrap(),
        )
        .unwrap();
        assert!(mismatches["mismatches"].as_array().map(|a| !a.is_empty()).unwrap_or(false));
        let _ = fs::remove_dir_all(&outcome.dir);
    }
}
