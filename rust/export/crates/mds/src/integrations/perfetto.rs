//! Chrome JSON trace export for Perfetto (UI + Trace Processor).
//!
//! Perfetto natively ingests Chrome JSON traces (`B`/`E`, `X`, `I`, `C`, `M`,
//! `s`/`t` flow events) and exposes them in the Perfetto UI and Trace
//! Processor SQL tables (`slice`, `counter`, `track`, `process`, `thread`,
//! `args`). This exporter maps the existing MDS event and resource-sample
//! artifacts into that format without adding a Perfetto SDK or new runtime
//! dependency.
//!
//! Clock: MDS monotonic nanoseconds are converted to microseconds relative to
//! the earliest observed timestamp in the session. `wall_ms` correlation is
//! preserved in process metadata for relating to `session_manifest.json`.

use std::path::Path;

use serde_json::{json, Map, Value};

use super::common::{
    event_args, read_events, read_samples, stable_id, write_json, ExportResult, MAX_EVENTS,
};
use crate::schema::{EventKind, MdsEvent};

const PROCESS_ID: u64 = 1;
const MAX_FLOWS: usize = 20_000;

fn is_span(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::Span
            | EventKind::Command
            | EventKind::Ipc
            | EventKind::FrameStage
            | EventKind::CacheOp
            | EventKind::ResourceSample
            | EventKind::MemorySample
            | EventKind::VisualState
            | EventKind::StateTransition
            | EventKind::Lifecycle
    )
}

fn track_for(ev: &MdsEvent) -> u64 {
    let label = format!("{}|{}", ev.thread, ev.subsystem.id());
    let hashed = stable_id(&label) % 4094;
    2 + u64::from(hashed)
}

fn to_us(ns: u64, origin_ns: u64) -> u64 {
    ns.saturating_sub(origin_ns) / 1_000
}

fn counter_value(sample: &crate::session::ResourceProbeSample, metric: &str) -> Option<f64> {
    match metric {
        "oamr_total_bytes" => Some(sample.oamr_total_bytes as f64),
        "process_rss_bytes" => sample.process_rss_bytes.map(|v| v as f64),
        "process_private_bytes" => sample.process_private_bytes.map(|v| v as f64),
        "gpu_dedicated_bytes" => sample.gpu_dedicated_bytes.map(|v| v as f64),
        "gpu_shared_bytes" => sample.gpu_shared_bytes.map(|v| v as f64),
        "pressure_level" => Some(sample.pressure_level),
        "reclaims_triggered" => Some(sample.reclaims_triggered as f64),
        "process_cpu_percent" => sample.process_cpu_percent,
        "system_cpu_percent" => sample.system_cpu_percent,
        "system_available_bytes" => sample.system_available_bytes.map(|v| v as f64),
        _ => None,
    }
}

const COUNTERS: [&str; 10] = [
    "oamr_total_bytes",
    "process_rss_bytes",
    "process_private_bytes",
    "gpu_dedicated_bytes",
    "gpu_shared_bytes",
    "pressure_level",
    "reclaims_triggered",
    "process_cpu_percent",
    "system_cpu_percent",
    "system_available_bytes",
];

/// Write `<session>/exports/perfetto/trace.json`.
pub fn export(dir: &Path) -> Result<ExportResult, String> {
    let mut result = ExportResult::new("perfetto");
    let (events, malformed, events_truncated) = read_events(dir)?;
    let (samples, bad_samples, samples_truncated) = read_samples(dir)?;
    result.truncated = events_truncated || samples_truncated;
    if malformed > 0 || bad_samples > 0 {
        result.notes.push(format!(
            "skipped_malformed_events={malformed} skipped_malformed_samples={bad_samples}"
        ));
    }

    let origin_ns = events
        .iter()
        .map(|e| e.start_mono_ns)
        .chain(samples.iter().map(|s| s.mono_ms.saturating_mul(1_000_000)))
        .min()
        .unwrap_or(0);

    let mut trace: Vec<Value> = Vec::new();
    let mut metadata = Map::new();
    metadata.insert("format".to_string(), json!("chrome-json/traceEvents"));
    metadata.insert("producer".to_string(), json!("octavius-mds/1"));
    metadata.insert("clock_origin_mono_ns".to_string(), json!(origin_ns));
    metadata.insert("clock_unit".to_string(), json!("us"));
    metadata.insert("events_loaded".to_string(), json!(events.len()));
    metadata.insert("samples_loaded".to_string(), json!(samples.len()));
    metadata.insert("truncated".to_string(), json!(result.truncated));
    metadata.insert("mds_max_events".to_string(), json!(MAX_EVENTS));
    trace.push(json!({
        "ph": "M",
        "name": "process_name",
        "pid": PROCESS_ID,
        "args": { "name": "Octavius Studio (MDS)" }
    }));
    trace.push(json!({
        "ph": "M",
        "name": "octavius_mds_metadata",
        "pid": PROCESS_ID,
        "ts": 0,
        "args": metadata
    }));

    let mut threads: Vec<(u64, String)> = Vec::new();
    for label in super::common::distinct_labels(&events, |e| {
        format!("{}|{}", e.thread, e.subsystem.id())
    }) {
        threads.push((2 + u64::from(stable_id(&label) % 4094), label));
    }
    for (tid, label) in &threads {
        trace.push(json!({
            "ph": "M",
            "name": "thread_name",
            "pid": PROCESS_ID,
            "tid": tid,
            "args": { "name": label }
        }));
    }

    let mut span_starts: std::collections::BTreeMap<u64, (u64, u64, String)> =
        std::collections::BTreeMap::new();
    for ev in &events {
        if ev.span_id != 0 {
            span_starts.entry(ev.span_id).or_insert((
                to_us(ev.start_mono_ns, origin_ns),
                track_for(ev),
                ev.op.clone(),
            ));
        }
    }

    let mut flows = 0usize;
    for ev in &events {
        let tid = track_for(ev);
        let ts = to_us(ev.start_mono_ns, origin_ns);
        let mut args = event_args(ev);
        args.insert("mds_subsystem".to_string(), json!(ev.subsystem.id()));
        args.insert("wall_ms".to_string(), json!(ev.wall_ms));

        if is_span(ev.kind) {
            let dur_ns = ev.duration_ns.unwrap_or_else(|| {
                ev.end_mono_ns
                    .unwrap_or(ev.start_mono_ns)
                    .saturating_sub(ev.start_mono_ns)
            });
            trace.push(json!({
                "ph": "X",
                "cat": ev.subsystem.id(),
                "name": ev.op,
                "pid": PROCESS_ID,
                "tid": tid,
                "ts": ts,
                "dur": dur_ns / 1_000,
                "args": args
            }));
        } else {
            trace.push(json!({
                "ph": "I",
                "s": "g",
                "cat": ev.subsystem.id(),
                "name": ev.op,
                "pid": PROCESS_ID,
                "tid": tid,
                "ts": ts,
                "args": args
            }));
        }

        // Causal flow from parent span to child span. Perfetto renders these as
        // connecting arrows across tracks, preserving MDS trace_id chains.
        if ev.parent_span_id != 0 && ev.span_id != 0 && flows < MAX_FLOWS {
            if let Some((parent_ts, parent_tid, parent_op)) = span_starts.get(&ev.parent_span_id) {
                let flow_id = format!("mds:{}:{}", ev.trace_id, ev.span_id);
            trace.push(json!({
                "ph": "s",
                "cat": "mds_causal",
                "name": parent_op,
                "pid": PROCESS_ID,
                "tid": parent_tid,
                "ts": parent_ts,
                "id": flow_id,
                "args": { "mds_trace_id": ev.trace_id }
            }));
            trace.push(json!({
                "ph": "t",
                "cat": "mds_causal",
                "name": ev.op,
                "pid": PROCESS_ID,
                "tid": tid,
                "ts": ts,
                "id": flow_id,
                "args": { "mds_trace_id": ev.trace_id }
            }));
                flows += 1;
            }
        }
    }

    for s in &samples {
        let ts = to_us(s.mono_ms.saturating_mul(1_000_000), origin_ns);
        for metric in COUNTERS {
            if let Some(value) = counter_value(s, metric) {
                let mut args = Map::new();
                args.insert(metric.to_string(), json!(value));
                trace.push(json!({
                    "ph": "C",
                    "cat": "mds_resource",
                    "name": metric,
                    "pid": PROCESS_ID,
                    "tid": 1,
                    "ts": ts,
                    "args": args
                }));
            }
        }
    }

    if result.truncated {
        trace.push(json!({
            "ph": "I",
            "s": "g",
            "cat": "mds_export",
            "name": "mds_export_truncated",
            "pid": PROCESS_ID,
            "tid": 1,
            "ts": 0,
            "args": { "max_events": MAX_EVENTS }
        }));
    }

    let path = dir.join("exports").join("perfetto").join("trace.json");
    result.paths.push(write_json(&path, &Value::Array(trace))?);
    result.records = events.len() + samples.len();
    result.notes.push(format!("flow_arrows={flows}"));
    Ok(result)
}
