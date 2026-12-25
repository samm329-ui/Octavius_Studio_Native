//! Versioned MDS event schema.
//!
//! Events are compact typed records. Hot paths avoid string formatting where
//! possible (op names are `&'static str` at call sites and converted once).
//! Human-readable formatting is deferred to the collector/analysis stage.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Version of the `MdsEvent` wire schema. Bumped on breaking changes.
pub const EVENT_SCHEMA_VERSION: u16 = 1;

/// Version of session artifacts (manifest/analysis).
pub const ARTIFACT_SCHEMA_VERSION: u32 = 1;

/// The 44 architecture regions from the reconstructed system model.
///
/// Serialized kebab-case so IDs match `system-model.json` region IDs exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Subsystem {
    UiShell,
    UiPanels,
    UiTimeline,
    UiPlayer,
    FeState,
    FeBridge,
    FeAi,
    Ipc,
    ShRuntime,
    ShPreview,
    ShDelivery,
    ShPreviewCache,
    ShBrowser,
    ShAiGateway,
    EngCore,
    EngApp,
    EngFormat,
    EngMedia,
    EngPreviewCache,
    PbEngine,
    PbAudio,
    MeDecode,
    MeProviders,
    MeIngest,
    EvCore,
    RdCpu,
    GpuExec,
    RgGraph,
    ExRuntime,
    ExAudio,
    ExEncode,
    ExPreflight,
    RsOamr,
    RsCaches,
    AiCaptions,
    AiClipping,
    AiMask,
    AiRotoscope,
    Vcs,
    Persist,
    Fs,
    TechExt,
    BuildTooling,
    Connector,
}

impl Subsystem {
    /// Canonical kebab-case region ID.
    pub fn id(self) -> &'static str {
        match self {
            Subsystem::UiShell => "ui-shell",
            Subsystem::UiPanels => "ui-panels",
            Subsystem::UiTimeline => "ui-timeline",
            Subsystem::UiPlayer => "ui-player",
            Subsystem::FeState => "fe-state",
            Subsystem::FeBridge => "fe-bridge",
            Subsystem::FeAi => "fe-ai",
            Subsystem::Ipc => "ipc",
            Subsystem::ShRuntime => "sh-runtime",
            Subsystem::ShPreview => "sh-preview",
            Subsystem::ShDelivery => "sh-delivery",
            Subsystem::ShPreviewCache => "sh-preview-cache",
            Subsystem::ShBrowser => "sh-browser",
            Subsystem::ShAiGateway => "sh-ai-gateway",
            Subsystem::EngCore => "eng-core",
            Subsystem::EngApp => "eng-app",
            Subsystem::EngFormat => "eng-format",
            Subsystem::EngMedia => "eng-media",
            Subsystem::EngPreviewCache => "eng-preview-cache",
            Subsystem::PbEngine => "pb-engine",
            Subsystem::PbAudio => "pb-audio",
            Subsystem::MeDecode => "me-decode",
            Subsystem::MeProviders => "me-providers",
            Subsystem::MeIngest => "me-ingest",
            Subsystem::EvCore => "ev-core",
            Subsystem::RdCpu => "rd-cpu",
            Subsystem::GpuExec => "gpu-exec",
            Subsystem::RgGraph => "rg-graph",
            Subsystem::ExRuntime => "ex-runtime",
            Subsystem::ExAudio => "ex-audio",
            Subsystem::ExEncode => "ex-encode",
            Subsystem::ExPreflight => "ex-preflight",
            Subsystem::RsOamr => "rs-oamr",
            Subsystem::RsCaches => "rs-caches",
            Subsystem::AiCaptions => "ai-captions",
            Subsystem::AiClipping => "ai-clipping",
            Subsystem::AiMask => "ai-mask",
            Subsystem::AiRotoscope => "ai-rotoscope",
            Subsystem::Vcs => "vcs",
            Subsystem::Persist => "persist",
            Subsystem::Fs => "fs",
            Subsystem::TechExt => "tech-ext",
            Subsystem::BuildTooling => "build-tooling",
            Subsystem::Connector => "connector",
        }
    }

    /// All regions in layer order (matches `system-model.json`).
    pub const ALL: [Subsystem; 44] = [
        Subsystem::UiShell,
        Subsystem::UiPanels,
        Subsystem::UiTimeline,
        Subsystem::UiPlayer,
        Subsystem::FeState,
        Subsystem::FeBridge,
        Subsystem::FeAi,
        Subsystem::Ipc,
        Subsystem::ShRuntime,
        Subsystem::ShPreview,
        Subsystem::ShDelivery,
        Subsystem::ShPreviewCache,
        Subsystem::ShBrowser,
        Subsystem::ShAiGateway,
        Subsystem::EngCore,
        Subsystem::EngApp,
        Subsystem::EngFormat,
        Subsystem::EngMedia,
        Subsystem::EngPreviewCache,
        Subsystem::PbEngine,
        Subsystem::PbAudio,
        Subsystem::MeDecode,
        Subsystem::MeProviders,
        Subsystem::MeIngest,
        Subsystem::EvCore,
        Subsystem::RdCpu,
        Subsystem::GpuExec,
        Subsystem::RgGraph,
        Subsystem::ExRuntime,
        Subsystem::ExAudio,
        Subsystem::ExEncode,
        Subsystem::ExPreflight,
        Subsystem::RsOamr,
        Subsystem::RsCaches,
        Subsystem::AiCaptions,
        Subsystem::AiClipping,
        Subsystem::AiMask,
        Subsystem::AiRotoscope,
        Subsystem::Vcs,
        Subsystem::Persist,
        Subsystem::Fs,
        Subsystem::TechExt,
        Subsystem::BuildTooling,
        Subsystem::Connector,
    ];

    /// Parse a kebab-case region ID.
    pub fn from_id(id: &str) -> Option<Subsystem> {
        Subsystem::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// Compact event category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Span,
    Point,
    UserInteraction,
    Command,
    Ipc,
    FrameStage,
    CacheOp,
    ResourceSample,
    MemorySample,
    VisualState,
    Marker,
    Annotation,
    Error,
    Lifecycle,
    StateTransition,
    SessionControl,
    Counter,
}

/// Operation outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    #[default]
    Ok,
    Error,
    Cancelled,
    Timeout,
    Rejected,
    Skipped,
    Unknown,
}

/// Coarse error classification (avoids free-form strings on hot paths).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    #[default]
    None,
    UserInput,
    Timeout,
    Cancelled,
    Io,
    Serialization,
    Ipc,
    MediaDecode,
    MediaFormat,
    Render,
    Gpu,
    MemoryPressure,
    Lock,
    Inference,
    Export,
    Unknown,
}

fn default_schema_version() -> u16 {
    EVENT_SCHEMA_VERSION
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

/// One typed MDS event / span.
///
/// `start_mono_ns` + `end_mono_ns` + `duration_ns` describe spans; point
/// events leave `end_mono_ns`/`duration_ns` absent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MdsEvent {
    #[serde(default = "default_schema_version")]
    pub schema_version: u16,
    #[serde(default)]
    pub event_id: u64,
    #[serde(default)]
    pub session_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scenario_id: String,
    #[serde(default)]
    pub trace_id: u64,
    #[serde(default)]
    pub span_id: u64,
    #[serde(default)]
    pub parent_span_id: u64,
    pub kind: EventKind,
    pub subsystem: Subsystem,
    #[serde(default)]
    pub op: String,
    #[serde(default)]
    pub thread: String,
    #[serde(default)]
    pub start_mono_ns: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_mono_ns: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ns: Option<u64>,
    #[serde(default)]
    pub wall_ms: u64,
    #[serde(default)]
    pub outcome: Outcome,
    #[serde(default)]
    pub error_class: ErrorClass,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub input_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output_id: String,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub payload_bytes: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub input_bytes: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub output_bytes: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub generation: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_index: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pts_us: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue_delay_ns: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alloc_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl MdsEvent {
    /// New point/span skeleton at `mono_ns()`.
    pub fn new(kind: EventKind, subsystem: Subsystem, op: impl Into<String>) -> Self {
        Self {
            schema_version: EVENT_SCHEMA_VERSION,
            event_id: 0,
            session_id: String::new(),
            scenario_id: String::new(),
            trace_id: 0,
            span_id: 0,
            parent_span_id: 0,
            kind,
            subsystem,
            op: op.into(),
            thread: current_thread_label(),
            start_mono_ns: crate::clock::mono_ns(),
            end_mono_ns: None,
            duration_ns: None,
            wall_ms: crate::clock::wall_ms(),
            outcome: Outcome::Ok,
            error_class: ErrorClass::None,
            input_id: String::new(),
            output_id: String::new(),
            payload_bytes: 0,
            input_bytes: 0,
            output_bytes: 0,
            generation: 0,
            revision: 0,
            frame_index: None,
            pts_us: None,
            queue_delay_ns: None,
            copy_bytes: None,
            alloc_bytes: None,
            detail: None,
        }
    }

    /// Complete a span by stamping end time and duration.
    pub fn finish_span(mut self, end_mono_ns: u64) -> Self {
        self.end_mono_ns = Some(end_mono_ns);
        self.duration_ns = Some(end_mono_ns.saturating_sub(self.start_mono_ns));
        self
    }

    pub fn with_trace(mut self, trace_id: u64, span_id: u64, parent_span_id: u64) -> Self {
        self.trace_id = trace_id;
        self.span_id = span_id;
        self.parent_span_id = parent_span_id;
        self
    }

    pub fn with_ids(mut self, input_id: impl Into<String>, output_id: impl Into<String>) -> Self {
        self.input_id = input_id.into();
        self.output_id = output_id.into();
        self
    }

    pub fn with_outcome(mut self, outcome: Outcome, error_class: ErrorClass) -> Self {
        self.outcome = outcome;
        self.error_class = error_class;
        self
    }

    pub fn with_bytes(mut self, payload_bytes: u64, input_bytes: u64, output_bytes: u64) -> Self {
        self.payload_bytes = payload_bytes;
        self.input_bytes = input_bytes;
        self.output_bytes = output_bytes;
        self
    }

    pub fn with_frame(
        mut self,
        frame_index: u64,
        generation: u64,
        revision: u64,
        pts_us: Option<i64>,
    ) -> Self {
        self.frame_index = Some(frame_index);
        self.generation = generation;
        self.revision = revision;
        self.pts_us = pts_us;
        self
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Rough retained size estimate used for buffer/queue byte accounting.
    pub fn estimated_bytes(&self) -> usize {
        let mut n = 160;
        n += self.session_id.len() + self.scenario_id.len() + self.op.len() + self.thread.len();
        n += self.input_id.len() + self.output_id.len();
        if let Some(d) = &self.detail {
            n += d.len();
        }
        n
    }

    /// Human-friendly one-line rendering for markdown reports (analysis only).
    pub fn summary_line(&self) -> String {
        let dur = self
            .duration_ns
            .map(|ns| format!("{:.3}ms", ns as f64 / 1_000_000.0))
            .unwrap_or_else(|| "-".to_string());
        let frame = self
            .frame_index
            .map(|f| format!(" frame={f}"))
            .unwrap_or_default();
        format!(
            "{} [{}] {}::{} trace={} span={} dur={}{} outcome={:?}",
            crate::clock::format_utc_ms(self.wall_ms),
            self.subsystem.id(),
            self.kind as u8,
            self.op,
            self.trace_id,
            self.span_id,
            dur,
            frame,
            self.outcome
        )
    }
}

/// Thread label: OS thread name when set, otherwise `unnamed`.
pub fn current_thread_label() -> String {
    std::thread::current()
        .name()
        .map(|s| s.to_string())
        .unwrap_or_else(|| "unnamed".to_string())
}

/// Versioned event schema description written into every session as
/// `event_schema.json`.
pub fn event_schema_json() -> serde_json::Value {
    serde_json::json!({
        "schema": "octavius.mds.event/1",
        "schema_version": EVENT_SCHEMA_VERSION,
        "artifact_schema_version": ARTIFACT_SCHEMA_VERSION,
        "clock": {
            "ordering": "start_mono_ns / end_mono_ns / duration_ns (process monotonic, nanoseconds)",
            "correlation": "wall_ms (Unix epoch ms); manifest.clock_anchor pairs MDS monotonic with wall clock and ner_protocol::resource_pressure::clock_anchor pairs Rust monotonic with wall for WebView performance.now() correlation",
            "cross_process_precision": "bounded by the IPC round-trip used to take the clock anchor (typically single-digit ms)"
        },
        "correlation_fields": {
            "session_id": "unique diagnostic session id",
            "scenario_id": "optional named scenario from session config",
            "trace_id": "causal chain id (0 = untraced / unknown)",
            "span_id": "unique span id within session (0 = point event)",
            "parent_span_id": "0 = root/unknown; otherwise explicit causal parent",
            "event_id": "monotonic event sequence assigned by the recorder"
        },
        "fields": {
            "kind": ["span","point","user_interaction","command","ipc","frame_stage","cache_op","resource_sample","memory_sample","visual_state","marker","annotation","error","lifecycle","state_transition","session_control","counter"],
            "outcome": ["ok","error","cancelled","timeout","rejected","skipped","unknown"],
            "error_class": ["none","user_input","timeout","cancelled","io","serialization","ipc","media_decode","media_format","render","gpu","memory_pressure","lock","inference","export","unknown"],
            "subsystems": Subsystem::ALL.iter().map(|s| s.id()).collect::<Vec<_>>()
        },
        "retention": {
            "buffer": "bounded in-memory queue; overflow drops oldest queued event and increments dropped/overflow counters",
            "profiles": ["baseline","active","deep"]
        },
        "attributes": BTreeMap::<String, String>::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subsystem_ids_round_trip_and_match_region_names() {
        assert_eq!(Subsystem::ALL.len(), 44);
        for s in Subsystem::ALL {
            let id = s.id();
            assert_eq!(Subsystem::from_id(id), Some(s), "round trip {id}");
            let json = serde_json::to_string(&s).unwrap();
            assert_eq!(json, format!("\"{id}\""));
        }
        assert_eq!(Subsystem::from_id("not-a-subsystem"), None);
    }

    #[test]
    fn event_round_trips_and_omits_zero_fields() {
        let ev = MdsEvent::new(EventKind::Span, Subsystem::ShRuntime, "octavius_dispatch")
            .with_trace(42, 7, 3)
            .with_ids("cmd:UpdateDetails", "rev:12")
            .with_frame(10, 2, 12, Some(400_000));
        let end = ev.start_mono_ns + 2_500_000;
        let ev = ev.finish_span(end);
        let json = serde_json::to_string(&ev).unwrap();
        assert!(!json.contains("payload_bytes"));
        assert!(!json.contains("scenario_id"));
        let back: MdsEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ev);
        assert_eq!(back.duration_ns, Some(2_500_000));
        assert_eq!(back.schema_version, EVENT_SCHEMA_VERSION);
    }

    #[test]
    fn old_events_without_schema_version_still_deserialize() {
        let json = r#"{"kind":"point","subsystem":"ipc","op":"ping"}"#;
        let ev: MdsEvent = serde_json::from_str(json).unwrap();
        assert_eq!(ev.schema_version, EVENT_SCHEMA_VERSION);
        assert_eq!(ev.outcome, Outcome::Ok);
        assert_eq!(ev.error_class, ErrorClass::None);
    }
}
