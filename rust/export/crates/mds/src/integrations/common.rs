//! Shared, bounded readers and deterministic helpers for external-tool exports.
//!
//! All exporters consume the same finalized MDS artifacts and never mutate the
//! original session traces, metrics or reports.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::schema::MdsEvent;
use crate::session::{write_json_atomic, ResourceProbeSample};

/// Upper bound on events loaded from one session directory.
pub const MAX_EVENTS: usize = 200_000;
/// Upper bound on resource samples loaded from one session directory.
pub const MAX_SAMPLES: usize = 100_000;

/// Summary of what an individual exporter produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportResult {
    pub name: &'static str,
    pub paths: Vec<String>,
    pub records: usize,
    pub truncated: bool,
    pub notes: Vec<String>,
}

impl ExportResult {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            paths: Vec::new(),
            records: 0,
            truncated: false,
            notes: Vec::new(),
        }
    }
}

/// Load MDS events from all trace categories in deterministic path order.
pub fn read_events(dir: &Path) -> Result<(Vec<MdsEvent>, usize, bool), String> {
    let traces = dir.join("traces");
    let mut cat_dirs: Vec<_> = fs::read_dir(&traces)
        .map_err(|e| format!("read {}: {e}", traces.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    cat_dirs.sort();

    let mut events = Vec::new();
    let mut malformed = 0usize;
    let mut truncated = false;
    for cat in cat_dirs {
        let file = cat.join("events.jsonl");
        let Ok(content) = fs::read_to_string(&file) else {
            continue;
        };
        for line in content.lines() {
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<MdsEvent>(line) {
                Ok(ev) => {
                    if events.len() < MAX_EVENTS {
                        events.push(ev);
                    } else {
                        truncated = true;
                    }
                }
                Err(_) => malformed += 1,
            }
        }
    }
    events.sort_by_key(|e| (e.start_mono_ns, e.event_id));
    Ok((events, malformed, truncated))
}

/// Load resource probe samples in deterministic order.
pub fn read_samples(dir: &Path) -> Result<(Vec<ResourceProbeSample>, usize, bool), String> {
    let file = dir.join("metrics").join("samples.jsonl");
    let Ok(content) = fs::read_to_string(&file) else {
        return Ok((Vec::new(), 0, false));
    };
    let mut out = Vec::new();
    let mut malformed = 0usize;
    let mut truncated = false;
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<ResourceProbeSample>(line) {
            Ok(s) => {
                if out.len() < MAX_SAMPLES {
                    out.push(s);
                } else {
                    truncated = true;
                }
            }
            Err(_) => malformed += 1,
        }
    }
    Ok((out, malformed, truncated))
}

/// Read a JSON artifact, returning `None` when absent. Parse errors are errors.
pub fn read_json_optional(path: &Path) -> Result<Option<Value>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let value: Value =
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?;
    Ok(Some(value))
}

/// Write a JSON artifact atomically and return its display path.
pub fn write_json(path: &Path, value: &Value) -> Result<String, String> {
    write_json_atomic(path, value)?;
    Ok(path.to_string_lossy().to_string())
}

/// Deterministic 32-bit FNV-1a for mapping string labels into bounded track ids.
pub fn stable_id(label: &str) -> u32 {
    let mut hash = 0x811c_9dc5u32;
    for byte in label.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Quote a field for RFC 4180 CSV output.
pub fn csv_field(raw: &str) -> String {
    if raw.contains(',') || raw.contains('"') || raw.contains('\n') || raw.contains('\r') {
        format!("\"{}\"", raw.replace('"', "\"\""))
    } else {
        raw.to_string()
    }
}

/// Collect distinct sorted labels from events.
pub fn distinct_labels(events: &[MdsEvent], f: impl Fn(&MdsEvent) -> String) -> Vec<String> {
    let mut out = BTreeSet::new();
    for ev in events {
        let label = f(ev);
        if !label.is_empty() {
            out.insert(label);
        }
    }
    out.into_iter().collect()
}

/// Build a compact, deterministic `args` object for a single MDS event.
pub fn event_args(ev: &MdsEvent) -> Map<String, Value> {
    let mut args = Map::new();
    args.insert("mds_event_id".to_string(), Value::from(ev.event_id));
    args.insert("mds_kind".to_string(), Value::from(format!("{:?}", ev.kind)));
    args.insert("mds_trace_id".to_string(), Value::from(ev.trace_id));
    args.insert("mds_span_id".to_string(), Value::from(ev.span_id));
    if ev.parent_span_id != 0 {
        args.insert("mds_parent_span_id".to_string(), Value::from(ev.parent_span_id));
    }
    args.insert("mds_outcome".to_string(), Value::from(format!("{:?}", ev.outcome)));
    if ev.error_class != crate::schema::ErrorClass::None {
        args.insert("mds_error_class".to_string(), Value::from(format!("{:?}", ev.error_class)));
    }
    if !ev.session_id.is_empty() {
        args.insert("mds_session_id".to_string(), Value::from(ev.session_id.clone()));
    }
    if !ev.input_id.is_empty() {
        args.insert("mds_input_id".to_string(), Value::from(ev.input_id.clone()));
    }
    if !ev.output_id.is_empty() {
        args.insert("mds_output_id".to_string(), Value::from(ev.output_id.clone()));
    }
    if let Some(frame) = ev.frame_index {
        args.insert("mds_frame_index".to_string(), Value::from(frame));
    }
    if let Some(pts) = ev.pts_us {
        args.insert("mds_pts_us".to_string(), Value::from(pts));
    }
    if let Some(delay) = ev.queue_delay_ns {
        args.insert("mds_queue_delay_ns".to_string(), Value::from(delay));
    }
    if let Some(detail) = &ev.detail {
        args.insert("mds_detail".to_string(), Value::from(detail.clone()));
    }
    args
}
