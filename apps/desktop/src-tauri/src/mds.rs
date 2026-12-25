//! OCTAVIUS MDS (Master Diagnostic Session) — shell integration.
//!
//! Bridges the dependency-light `octavius-mds` core crate to the Tauri shell:
//! * owns the single process-wide session slot and activity manager;
//! * provides a [`ResourceProbe`] that REUSES existing telemetry
//!   (`resource_telemetry`, `ner_protocol::resource_pressure`, `preview_perf`)
//!   instead of sampling a second time through new OS code;
//! * exposes cheap, non-blocking hooks for command dispatch, export, mask
//!   inference and the preview frame pipeline (ring → delivery → FrameStream);
//! * exposes a [`SpanGuard`] used by command handlers to emit typed spans with
//!   trace/span/parent correlation.
//!
//! Nothing in this module changes editor behaviour, UI, scheduling or memory
//! policy. Every hook is a no-op when no session is active.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;

use octavius_mds::activity::{
    ActivityManager, InteractionKind, MeasurementProfile, RuntimeWorkKind,
};
use octavius_mds::clock;
use octavius_mds::schema::{ErrorClass, EventKind, MdsEvent, Outcome, Subsystem};
use octavius_mds::session::{
    CacheSnapshot, ChildProcessSample, ResourceProbe, ResourceProbeSample, SessionConfig,
    SessionEnvironment, SessionRecorder,
};
use octavius_mds::visual::{evaluate_visual_record, VisualStateRecord};

static SESSION: OnceLock<Mutex<Option<Arc<SessionRecorder>>>> = OnceLock::new();
static ACTIVITY: OnceLock<Arc<ActivityManager>> = OnceLock::new();
/// Lock-free fast-path flag: true only while a session is actively recording
/// (false before start, while paused, and after stop).
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn slot() -> &'static Mutex<Option<Arc<SessionRecorder>>> {
    SESSION.get_or_init(|| Mutex::new(None))
}

pub(crate) fn current_session() -> Option<Arc<SessionRecorder>> {
    slot().lock().clone()
}

/// Process-global activity manager shared by shell hooks and the recorder.
pub(crate) fn activity() -> &'static Arc<ActivityManager> {
    ACTIVITY.get_or_init(|| Arc::new(ActivityManager::new(clock::mono_ms())))
}

/// Cheap check used at the top of every hot-path hook.
#[inline]
pub(crate) fn fast_active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

// ---------------------------------------------------------------------------
// Resource probe (reuses existing telemetry)
// ---------------------------------------------------------------------------

pub(crate) struct ShellProbe {
    app: Option<tauri::AppHandle>,
}

impl ShellProbe {
    pub(crate) fn new(app: Option<tauri::AppHandle>) -> Self {
        Self { app }
    }
}

fn tier_str(t: ner_protocol::resource_pressure::ResourcePressureTier) -> &'static str {
    use ner_protocol::resource_pressure::ResourcePressureTier as T;
    match t {
        T::Normal => "normal",
        T::Elevated => "elevated",
        T::Critical => "critical",
    }
}

/// Read `.git/HEAD` (and the referenced branch ref) once at session start.
/// Never spawns a process; a missing/unreadable file yields empty strings.
fn git_head_branch() -> (String, String) {
    let override_head = std::env::var("OCTAVIUS_MDS_GIT_HEAD").ok();
    let override_branch = std::env::var("OCTAVIUS_MDS_GIT_BRANCH").ok();
    if override_head.is_some() || override_branch.is_some() {
        return (
            override_head.unwrap_or_default(),
            override_branch.unwrap_or_default(),
        );
    }
    let git_dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.git"));
    let head_raw = match std::fs::read_to_string(git_dir.join("HEAD")) {
        Ok(s) => s,
        Err(_) => return (String::new(), String::new()),
    };
    let head_raw = head_raw.trim();
    if let Some(reference) = head_raw.strip_prefix("ref: ") {
        let branch = reference
            .strip_prefix("refs/heads/")
            .unwrap_or(reference)
            .to_string();
        let head = std::fs::read_to_string(git_dir.join(reference))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        (head, branch)
    } else {
        (head_raw.to_string(), String::new())
    }
}

fn frame_cache_snapshot(app: &Option<tauri::AppHandle>) -> Vec<CacheSnapshot> {
    use tauri::Manager;
    let Some(app) = app.as_ref() else {
        return Vec::new();
    };
    let Some(state) = app.try_state::<crate::AppState>() else {
        return Vec::new();
    };
    let cache = state.frame_cache.lock();
    vec![CacheSnapshot {
        name: "frame_cache".to_string(),
        retained_bytes: cache.byte_len() as u64,
        note: Some(format!(
            "frames={} frame_capacity={} revision={}",
            cache.len(),
            cache.capacity(),
            cache.revision()
        )),
        ..Default::default()
    }]
}

impl ResourceProbe for ShellProbe {
    fn environment(&self) -> SessionEnvironment {
        let (repo_head, branch) = git_head_branch();
        let tele = crate::preview_perf::capture_system_telemetry();
        let logical_cpus = std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(0);
        let cpu_model = std::env::var("PROCESSOR_IDENTIFIER").ok();
        let gpu_adapters = if tele.gpu.adapter_name.is_empty() {
            Vec::new()
        } else {
            vec![tele.gpu.adapter_name.clone()]
        };
        let gpu_vram_bytes = if tele.gpu.dedicated_vram_bytes > 0 {
            Some(tele.gpu.dedicated_vram_bytes)
        } else {
            None
        };
        SessionEnvironment {
            captured_at_ms: 0,
            repo_head,
            branch,
            build_profile: crate::native_build_profile(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_version: ner_protocol::PROTOCOL_VERSION.to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            cpu_model,
            logical_cpus,
            total_ram_bytes: if tele.system.total_physical_bytes > 0 {
                Some(tele.system.total_physical_bytes)
            } else {
                None
            },
            available_ram_bytes: if tele.system.available_physical_bytes > 0 {
                Some(tele.system.available_physical_bytes)
            } else {
                None
            },
            gpu_adapters,
            gpu_vram_bytes,
            mds_version: String::new(),
            extra: serde_json::json!({
                "debug_build": cfg!(debug_assertions),
                "pid": std::process::id(),
                "tauri_dev_env": std::env::var("TAURI_ENV_DEBUG").ok(),
                "target": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            }),
        }
    }

    fn sample(&self) -> ResourceProbeSample {
        let base = crate::resource_telemetry::capture_fresh();
        let tele = crate::preview_perf::capture_system_telemetry();
        let global = ner_protocol::resource_pressure::global_resource_snapshot();
        let agg = global.subsystems;

        let mut oamr_subsystems = BTreeMap::new();
        let mut put = |name: &str, bytes: u64| {
            if bytes > 0 {
                oamr_subsystems.insert(name.to_string(), bytes);
            }
        };
        put("decoder_memo", agg.decoder_memo_bytes);
        put("gpu_texture_pool", agg.gpu_texture_pool_bytes);
        put("gpu_held_media", agg.gpu_held_media_bytes);
        put("frame_cache", agg.frame_cache_bytes);
        put("audio_session", agg.audio_session_bytes);
        put("readback_ring", agg.readback_ring_bytes);
        put("preview_ring", agg.preview_ring_bytes);
        put("temporal_frame_cache", agg.temporal_frame_cache_bytes);
        put("decoded_audio_cache", agg.decoded_audio_cache_bytes);
        put("matte_cache", agg.matte_cache_bytes);
        put("reader_queue", agg.reader_queue_bytes);
        put("frame_stream_inflight", agg.frame_stream_inflight_bytes);
        put("preview_tap", agg.preview_tap_bytes);
        put("delivery_held_frame", agg.delivery_held_frame_bytes);

        let mut gpu_engines = BTreeMap::new();
        for engine in &base.gpu.engines {
            if let Some(util) = engine.utilization_percent {
                gpu_engines.insert(
                    format!("{}:{}", engine.instance, engine.engine_class),
                    util,
                );
            }
        }

        let child_processes = base
            .children
            .iter()
            .map(|c| ChildProcessSample {
                pid: c.pid,
                name: c.name.clone(),
                role: None,
                working_set_bytes: Some(c.working_set_bytes),
                cpu_percent: None,
            })
            .collect();

        let hard_ceiling = global.hard_ceiling_bytes.max(1);
        let pressure_level = (agg.total_bytes as f64 / hard_ceiling as f64).clamp(0.0, 1.0);

        ResourceProbeSample {
            wall_ms: clock::wall_ms(),
            mono_ms: clock::mono_ms(),
            process_rss_bytes: Some(base.memory.process_working_set_bytes),
            process_private_bytes: Some(base.memory.process_private_bytes),
            process_cpu_percent: base.cpu.process_percent_per_core,
            system_available_bytes: if base.memory.available_physical_bytes > 0 {
                Some(base.memory.available_physical_bytes)
            } else if tele.system.available_physical_bytes > 0 {
                Some(tele.system.available_physical_bytes)
            } else {
                None
            },
            system_commit_bytes: if base.memory.system_commit_available_bytes > 0 {
                Some(base.memory.system_commit_available_bytes)
            } else {
                None
            },
            system_cpu_percent: base
                .cpu
                .system_percent_normalized
                .or(base.cpu.system_percent_per_core),
            gpu_engines,
            gpu_dedicated_bytes: if base.gpu.dedicated_vram_bytes > 0 {
                Some(base.gpu.dedicated_vram_bytes)
            } else if tele.gpu.dedicated_vram_bytes > 0 {
                Some(tele.gpu.dedicated_vram_bytes)
            } else {
                None
            },
            gpu_shared_bytes: if base.gpu.shared_gpu_memory_bytes > 0 {
                Some(base.gpu.shared_gpu_memory_bytes)
            } else if tele.gpu.shared_gpu_memory_bytes > 0 {
                Some(tele.gpu.shared_gpu_memory_bytes)
            } else {
                None
            },
            oamr_total_bytes: agg.total_bytes,
            oamr_subsystems,
            pressure_tier: tier_str(global.tier).to_string(),
            pressure_level,
            reclaims_triggered: global.reclaims_triggered,
            admission_rejections: 0,
            child_processes,
            caches: frame_cache_snapshot(&self.app),
            extra: serde_json::json!({
                "accounted_tier": tier_str(global.accounted_tier),
                "system_headroom": global.system_headroom,
                "soft_ceiling_bytes": global.soft_ceiling_bytes,
                "hard_ceiling_bytes": global.hard_ceiling_bytes,
                "pressure_events_total": global.pressure_events_total,
                "bytes_reclaimed_total": global.bytes_reclaimed_total,
                "system_total_physical_bytes": tele.system.total_physical_bytes,
                "system_committed_bytes": tele.system.committed_bytes,
                "gpu_used_vram_bytes": tele.gpu.used_vram_bytes,
                "gpu_vram_budget_bytes": tele.gpu.vram_budget_bytes,
                "processes": tele.processes,
                "self_process": tele.self_process,
                "frame_cache": frame_cache_snapshot(&self.app),
            }),
        }
    }

    fn clock_anchor_extra(&self) -> serde_json::Value {
        serde_json::json!({
            "protocol_clock_anchor": ner_protocol::resource_pressure::clock_anchor(),
            "mds_clock_anchor": clock::clock_anchor(),
        })
    }
}

// ---------------------------------------------------------------------------
// Session lifecycle helpers (used by commands and tests)
// ---------------------------------------------------------------------------

/// Notify the frontend that the MDS session state changed (start/pause/resume/
/// stop). The frontend client only uses this to flip its `active` flag; no UI.
pub(crate) fn emit_state(app: &tauri::AppHandle, status: &serde_json::Value) {
    use tauri::Emitter;
    let _ = app.emit(
        "octavius://mds-state",
        serde_json::json!({
            "phase": status.get("phase").cloned().unwrap_or(serde_json::Value::Null),
            "active": status.get("active").cloned().unwrap_or(serde_json::Value::Bool(false)),
            "session_id": status.get("session_id").cloned().unwrap_or(serde_json::Value::Null),
            "effective_profile": status.get("effective_profile").cloned().unwrap_or(serde_json::Value::Null),
        }),
    );
}

pub(crate) fn start_session(
    config: SessionConfig,
    app: Option<tauri::AppHandle>,
) -> Result<serde_json::Value, String> {
    let mut guard = slot().lock();
    if let Some(existing) = guard.as_ref() {
        if existing.phase() != "stopped" {
            return Err(format!(
                "MDS session already active: {} ({})",
                existing.session_id(),
                existing.phase()
            ));
        }
    }
    let probe: Arc<dyn ResourceProbe> = Arc::new(ShellProbe::new(app));
    let recorder = SessionRecorder::start_with_activity(
        config,
        probe,
        Arc::clone(activity()),
    )?;
    ACTIVE.store(true, Ordering::Release);
    *guard = Some(Arc::clone(&recorder));
    drop(guard);
    Ok(recorder.status())
}

pub(crate) fn stop_session() -> Result<serde_json::Value, String> {
    ACTIVE.store(false, Ordering::Release);
    let recorder = slot().lock().take();
    let Some(recorder) = recorder else {
        return Err("no active MDS session".to_string());
    };
    let outcome = recorder.stop()?;
    serde_json::to_value(&outcome).map_err(|e| format!("serialize MDS outcome: {e}"))
}

pub(crate) fn pause_session() -> Result<serde_json::Value, String> {
    let Some(recorder) = current_session() else {
        return Err("no active MDS session".to_string());
    };
    recorder.pause()?;
    ACTIVE.store(false, Ordering::Release);
    Ok(recorder.status())
}

pub(crate) fn resume_session() -> Result<serde_json::Value, String> {
    let Some(recorder) = current_session() else {
        return Err("no active MDS session".to_string());
    };
    recorder.resume()?;
    ACTIVE.store(true, Ordering::Release);
    Ok(recorder.status())
}

// ---------------------------------------------------------------------------
// Spans and points
// ---------------------------------------------------------------------------

/// RAII span guard. Finishes explicitly with outcome/revision; if dropped
/// without `finish` (early return / panic), records `Outcome::Unknown` so the
/// span is not silently lost.
pub(crate) struct SpanGuard {
    recorder: Arc<SessionRecorder>,
    event: Option<MdsEvent>,
    finished: bool,
}

impl SpanGuard {
    pub(crate) fn with_ids(mut self, input_id: impl Into<String>, output_id: impl Into<String>) -> Self {
        if let Some(ev) = self.event.take() {
            self.event = Some(ev.with_ids(input_id, output_id));
        }
        self
    }

    #[allow(dead_code)] // part of the span API used by future pipeline hooks
    pub(crate) fn with_bytes(mut self, payload: u64, input: u64, output: u64) -> Self {
        if let Some(ev) = self.event.take() {
            self.event = Some(ev.with_bytes(payload, input, output));
        }
        self
    }

    #[allow(dead_code)] // part of the span API used by future pipeline hooks
    pub(crate) fn with_frame(
        mut self,
        frame_index: u64,
        generation: u64,
        revision: u64,
        pts_us: Option<i64>,
    ) -> Self {
        if let Some(ev) = self.event.take() {
            self.event = Some(ev.with_frame(frame_index, generation, revision, pts_us));
        }
        self
    }

    pub(crate) fn with_detail(mut self, detail: impl Into<String>) -> Self {
        if let Some(ev) = self.event.take() {
            self.event = Some(ev.with_detail(detail));
        }
        self
    }

    pub(crate) fn set_output_id(&mut self, output_id: impl Into<String>) {
        if let Some(ev) = self.event.as_mut() {
            ev.output_id = output_id.into();
        }
    }

    pub(crate) fn set_revision(&mut self, revision: u64) {
        if let Some(ev) = self.event.as_mut() {
            ev.revision = revision;
        }
    }

    pub(crate) fn finish(mut self, outcome: Outcome, error_class: ErrorClass) {
        self.finish_inner(outcome, error_class);
    }

    pub(crate) fn finish_ok(self) {
        self.finish(Outcome::Ok, ErrorClass::None);
    }

    pub(crate) fn finish_error(mut self, error_class: ErrorClass, detail: &str) {
        if let Some(ev) = self.event.as_mut() {
            ev.detail = Some(detail.to_string());
        }
        self.finish_inner(Outcome::Error, error_class);
    }

    fn finish_inner(&mut self, outcome: Outcome, error_class: ErrorClass) {
        if self.finished {
            return;
        }
        self.finished = true;
        if let Some(ev) = self.event.take() {
            let end = clock::mono_ns();
            let ev = ev.with_outcome(outcome, error_class).finish_span(end);
            self.recorder.record_event(ev);
        }
    }
}

impl Drop for SpanGuard {
    fn drop(&mut self) {
        if !self.finished {
            self.finish_inner(Outcome::Unknown, ErrorClass::Unknown);
        }
    }
}

/// Begin a typed span when a session is actively recording. Returns `None`
/// (and does zero work beyond one atomic load) otherwise.
pub(crate) fn begin_span(
    kind: EventKind,
    subsystem: Subsystem,
    op: impl Into<String>,
    trace_hint: Option<u64>,
    parent_hint: Option<u64>,
) -> Option<SpanGuard> {
    if !fast_active() {
        return None;
    }
    let recorder = current_session()?;
    if !recorder.is_active() {
        return None;
    }
    let trace_id = match trace_hint {
        Some(t) if t != 0 => t,
        _ => recorder.alloc_trace_id(),
    };
    let span_id = recorder.alloc_span_id();
    let parent_span_id = parent_hint.unwrap_or(0);
    let ev = recorder
        .new_event(kind, subsystem, op)
        .with_trace(trace_id, span_id, parent_span_id);
    Some(SpanGuard {
        recorder,
        event: Some(ev),
        finished: false,
    })
}

/// Record a typed point event. Returns `false` when no session is active or
/// the event was filtered/dropped (the recorder accounts drops itself).
pub(crate) fn record_point(
    kind: EventKind,
    subsystem: Subsystem,
    op: impl Into<String>,
    detail: Option<String>,
) -> bool {
    if !fast_active() {
        return false;
    }
    let Some(recorder) = current_session() else {
        return false;
    };
    let mut ev = recorder.new_event(kind, subsystem, op);
    if let Some(d) = detail {
        ev = ev.with_detail(d);
    }
    recorder.record_event(ev)
}

/// Record a typed point event with frame identity.
pub(crate) fn record_frame_point(
    subsystem: Subsystem,
    op: impl Into<String>,
    frame_index: u64,
    generation: u64,
    revision: u64,
    pts_us: Option<i64>,
    input_id: impl Into<String>,
    output_id: impl Into<String>,
    detail: Option<String>,
) -> bool {
    if !fast_active() {
        return false;
    }
    let Some(recorder) = current_session() else {
        return false;
    };
    let mut ev = recorder
        .new_event(EventKind::FrameStage, subsystem, op)
        .with_frame(frame_index, generation, revision, pts_us)
        .with_ids(input_id, output_id);
    if let Some(d) = detail {
        ev = ev.with_detail(d);
    }
    recorder.record_event(ev)
}

// ---------------------------------------------------------------------------
// Activity helpers
// ---------------------------------------------------------------------------

pub(crate) fn note_interaction(kind: InteractionKind) -> bool {
    let meaningful = activity().note_interaction(kind, clock::mono_ms());
    if meaningful && fast_active() {
        activity().note_runtime_activity(clock::mono_ms());
    }
    meaningful
}

pub(crate) fn note_pointer_move() {
    activity().note_pointer_move(clock::mono_ms());
}

pub(crate) fn note_runtime_activity() {
    activity().note_runtime_activity(clock::mono_ms());
}

/// Begin a runtime work lease on the shared activity manager.
pub(crate) fn begin_work(kind: RuntimeWorkKind) -> octavius_mds::activity::WorkLease<'static> {
    activity().begin_work(kind, clock::mono_ms())
}

// ---------------------------------------------------------------------------
// Pipeline hooks (all guarded by `fast_active()`)
// ---------------------------------------------------------------------------

/// PreviewRing accepted a frame.
pub(crate) fn on_ring_publish(descriptor: &crate::preview_pipeline::FrameDescriptor) {
    if !fast_active() {
        return;
    }
    let Some(recorder) = current_session() else {
        return;
    };
    let ev = recorder
        .new_event(EventKind::FrameStage, Subsystem::ShPreview, "ring_publish")
        .with_frame(
            descriptor.frame_index(),
            descriptor.generation(),
            descriptor.revision(),
            Some(descriptor.timestamp_us()),
        )
        .with_ids(
            format!("ring_seq:{}", descriptor.ring_sequence()),
            format!("slot:{}", descriptor.slot()),
        )
        .with_detail(format!("pixel_source={:?}", descriptor.pixel_source()));
    recorder.record_event(ev);
    activity().note_runtime_activity(clock::mono_ms());
}

/// Delivery worker took a frame out of the ring.
pub(crate) fn on_delivery_take(
    descriptor: &crate::preview_pipeline::FrameDescriptor,
    coalesced: u64,
) {
    if !fast_active() {
        return;
    }
    let Some(recorder) = current_session() else {
        return;
    };
    let ev = recorder
        .new_event(EventKind::FrameStage, Subsystem::ShDelivery, "delivery_take")
        .with_frame(
            descriptor.frame_index(),
            descriptor.generation(),
            descriptor.revision(),
            Some(descriptor.timestamp_us()),
        )
        .with_ids(
            format!("ring_seq:{}", descriptor.ring_sequence()),
            format!("slot:{}", descriptor.slot()),
        )
        .with_detail(format!("coalesced={coalesced}"));
    recorder.record_event(ev);
    activity().note_runtime_activity(clock::mono_ms());
}

/// FrameStream attempted to send a frame over the ORPV channel.
pub(crate) fn on_frame_stream_send(
    width: u32,
    height: u32,
    wire_bytes: u64,
    copy_us: u64,
    send_us: u64,
    sequence: u64,
    identity: &crate::preview_identity::FramePublishIdentity,
    outcome: Outcome,
    error_class: ErrorClass,
) {
    if !fast_active() {
        return;
    }
    let Some(recorder) = current_session() else {
        return;
    };
    let ev = recorder
        .new_event(EventKind::FrameStage, Subsystem::ShDelivery, "frame_stream_send")
        .with_frame(
            identity.frame_index,
            identity.generation,
            identity.revision,
            Some(identity.timestamp_us),
        )
        .with_ids(format!("stream_seq:{sequence}"), format!("context:{}", identity.context_id))
        .with_bytes(wire_bytes, 0, 0)
        .with_outcome(outcome, error_class)
        .with_detail(format!(
            "{}x{} copy_us={} send_us={}",
            width, height, copy_us, send_us
        ));
    recorder.record_event(ev);
    activity().note_runtime_activity(clock::mono_ms());
}

/// Frontend acknowledged (or fetch-confirmed) frames up to `sequence`.
pub(crate) fn on_frame_stream_ack(kind: &str, sequence: u64, released: u64, remaining: u64) {
    if !fast_active() {
        return;
    }
    record_point(
        EventKind::FrameStage,
        Subsystem::ShDelivery,
        "frame_stream_ack",
        Some(format!(
            "kind={kind} seq={sequence} released={released} inflight_remaining={remaining}"
        )),
    );
}

/// Reader decoded one cached preview frame.
pub(crate) fn on_reader_decode(
    frame_index: u64,
    generation: u64,
    revision: u64,
    decode_us: u64,
    bytes: usize,
    queue_len: usize,
) {
    if !fast_active() {
        return;
    }
    let Some(recorder) = current_session() else {
        return;
    };
    let ev = recorder
        .new_event(EventKind::FrameStage, Subsystem::ShPreviewCache, "reader_decode")
        .with_frame(frame_index, generation, revision, None)
        .with_ids(format!("frame:{frame_index}"), format!("queue_len:{queue_len}"))
        .with_bytes(bytes as u64, 0, bytes as u64)
        .with_detail(format!("decode_us={decode_us}"));
    recorder.record_event(ev);
    activity().note_runtime_activity(clock::mono_ms());
}

/// Reader failed to decode a cached frame (serving live instead).
pub(crate) fn on_reader_decode_error(frame_index: u64, error: &str) {
    if !fast_active() {
        return;
    }
    let Some(recorder) = current_session() else {
        return;
    };
    let ev = recorder
        .new_event(EventKind::Error, Subsystem::ShPreviewCache, "reader_decode_error")
        .with_outcome(Outcome::Error, ErrorClass::MediaDecode)
        .with_ids(format!("frame:{frame_index}"), String::new())
        .with_detail(error.to_string());
    recorder.record_event(ev);
}

/// Reader published a cached frame to the PreviewRing.
pub(crate) fn on_reader_publish(
    frame_index: u64,
    generation: u64,
    revision: u64,
    decode_us: u64,
    bytes: usize,
) {
    if !fast_active() {
        return;
    }
    record_frame_point(
        Subsystem::ShPreviewCache,
        "reader_publish",
        frame_index,
        generation,
        revision,
        None,
        format!("frame:{frame_index}"),
        "ring",
        Some(format!("decode_us={decode_us} bytes={bytes}")),
    );
}

// ---------------------------------------------------------------------------
// Frontend event / visual-state ingestion
// ---------------------------------------------------------------------------

/// Accept a batch of typed frontend events. Events already carry their own
/// trace/span/parent ids allocated through `octavius_mds_alloc_ids`; the
/// recorder fills session id, event id, wall clock and thread label.
pub(crate) fn record_frontend_events(events: Vec<serde_json::Value>) -> serde_json::Value {
    let Some(recorder) = current_session() else {
        return serde_json::json!({
            "accepted": 0,
            "rejected": events.len(),
            "reason": "no_active_session",
        });
    };
    let mut accepted = 0usize;
    let mut rejected = 0usize;
    let mut errors: Vec<String> = Vec::new();
    for value in events {
        match serde_json::from_value::<MdsEvent>(value) {
            Ok(ev) => {
                if recorder.record_event(ev) {
                    accepted += 1;
                } else {
                    rejected += 1;
                }
            }
            Err(err) => {
                rejected += 1;
                if errors.len() < 4 {
                    errors.push(err.to_string());
                }
            }
        }
    }
    serde_json::json!({
        "accepted": accepted,
        "rejected": rejected,
        "errors": errors,
    })
}

pub(crate) fn record_visual_state(
    mut record: VisualStateRecord,
) -> Result<serde_json::Value, String> {
    let Some(recorder) = current_session() else {
        return Err("no active MDS session".to_string());
    };
    let mismatches = evaluate_visual_record(&mut record);
    let differences = record.differences.clone();
    let accepted = recorder.record_visual_state(record);
    Ok(serde_json::json!({
        "accepted": accepted,
        "differences": differences,
        "mismatches": mismatches,
    }))
}

/// Allocate a trace id + root span id pair for a frontend operation.
pub(crate) fn alloc_ids() -> Option<serde_json::Value> {
    let recorder = current_session()?;
    if !recorder.is_active() {
        return None;
    }
    Some(serde_json::json!({
        "trace_id": recorder.alloc_trace_id(),
        "span_id": recorder.alloc_span_id(),
    }))
}

pub(crate) fn alloc_span_id() -> Option<u64> {
    let recorder = current_session()?;
    if !recorder.is_active() {
        return None;
    }
    Some(recorder.alloc_span_id())
}

pub(crate) fn parse_profile(raw: Option<&str>) -> Result<MeasurementProfile, String> {
    match raw {
        None => Ok(MeasurementProfile::Active),
        Some(s) => match s.trim().to_ascii_lowercase().as_str() {
            "baseline" => Ok(MeasurementProfile::Baseline),
            "active" => Ok(MeasurementProfile::Active),
            "deep" => Ok(MeasurementProfile::Deep),
            other => Err(format!(
                "unknown MDS profile '{other}' (expected baseline|active|deep)"
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_session_round_trip_and_frontend_batch() {
        let root = std::env::temp_dir().join(format!(
            "octavius-shell-mds-test-{}-{}",
            std::process::id(),
            clock::mono_ms()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let config = SessionConfig {
            output_root: root.clone(),
            profile: MeasurementProfile::Active,
            scenario_id: Some("shell-unit-test".to_string()),
            ..Default::default()
        };
        let status = start_session(config, None).expect("start shell session");
        assert_eq!(status["phase"], "recording");
        assert!(fast_active());

        let ids = alloc_ids().expect("alloc ids");
        let trace_id = ids["trace_id"].as_u64().unwrap();
        let span_id = ids["span_id"].as_u64().unwrap();
        let ev = serde_json::json!({
            "kind": "user_interaction",
            "subsystem": "ui-shell",
            "op": "click",
            "trace_id": trace_id,
            "span_id": span_id,
            "parent_span_id": 0,
            "input_id": "button:preset",
        });
        let result = record_frontend_events(vec![ev]);
        assert_eq!(result["accepted"], 1);
        assert_eq!(result["rejected"], 0);

        let guard = begin_span(
            EventKind::Command,
            Subsystem::ShRuntime,
            "test_command",
            Some(trace_id),
            Some(span_id),
        )
        .expect("span guard");
        guard.finish_ok();

        assert!(note_interaction(InteractionKind::Click));
        let outcome = stop_session().expect("stop shell session");
        assert_eq!(outcome["analysis_ok"], true);
        assert!(!fast_active());
        let dir = std::path::PathBuf::from(outcome["dir"].as_str().unwrap());
        let traces = std::fs::read_to_string(dir.join("traces/runtime/events.jsonl")).unwrap();
        assert!(traces.contains("test_command"));
        assert!(traces.contains(&format!("\"trace_id\":{trace_id}")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hooks_are_noops_without_active_session() {
        assert!(!fast_active());
        assert!(begin_span(
            EventKind::Command,
            Subsystem::ShRuntime,
            "inactive",
            None,
            None
        )
        .is_none());
        assert!(!record_point(
            EventKind::Point,
            Subsystem::ShRuntime,
            "inactive",
            None
        ));
        assert_eq!(record_frontend_events(vec![]).get("reason"), Some(&serde_json::json!("no_active_session")));
        assert!(stop_session().is_err());
    }
}
