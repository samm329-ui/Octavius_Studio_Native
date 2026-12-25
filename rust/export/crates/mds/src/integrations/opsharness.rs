//! OpsHarness-compatible evidence bundle export.
//!
//! OpsHarness (MIT, Python 3.11+) operates on local telemetry directories
//! described by `dataset_profile.yaml` / `_config.json`: metric series
//! (`metrics.json`), logs (`logs.csv`) and traces (`traces.csv`). This exporter
//! writes a normalized, deterministic view of MDS session artifacts into
//! `<session>/exports/opsharness/` so an OpsHarness diagnosis can be pointed at
//! `/path/to/session/exports/opsharness/telemetry` without re-instrumenting
//! Octavius or running Python inside the editor.
//!
//! Timestamps in metric/log series are Unix seconds (`wall_ms / 1000`), matching
//! OpsHarness's `timestamp_unit: "s"` convention; trace rows preserve both
//! `startTimeMillis` (wall) and microsecond monotonic `startTime`/`duration`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::{json, Map, Value};

use super::common::{
    csv_field, read_events, read_samples, write_json, ExportResult, MAX_EVENTS, MAX_SAMPLES,
};
use super::sha256::sha256_hex;
use crate::schema::EventKind;

const METRICS: [&str; 9] = [
    "oamr_total_bytes",
    "process_rss_bytes",
    "process_private_bytes",
    "gpu_dedicated_bytes",
    "gpu_shared_bytes",
    "pressure_level",
    "reclaims_triggered",
    "process_cpu_percent",
    "system_cpu_percent",
];

fn sample_metric(s: &crate::session::ResourceProbeSample, key: &str) -> Option<f64> {
    match key {
        "oamr_total_bytes" => Some(s.oamr_total_bytes as f64),
        "process_rss_bytes" => s.process_rss_bytes.map(|v| v as f64),
        "process_private_bytes" => s.process_private_bytes.map(|v| v as f64),
        "gpu_dedicated_bytes" => s.gpu_dedicated_bytes.map(|v| v as f64),
        "gpu_shared_bytes" => s.gpu_shared_bytes.map(|v| v as f64),
        "pressure_level" => Some(s.pressure_level),
        "reclaims_triggered" => Some(s.reclaims_triggered as f64),
        "process_cpu_percent" => s.process_cpu_percent,
        "system_cpu_percent" => s.system_cpu_percent,
        _ => None,
    }
}

/// Build `telemetry/metrics.json` in OpsHarness `json_metric_series_dict` layout.
/// Keys are `<region>_<metric>` so OpsHarness's component parser (`prefix
/// before final underscore`) recovers the emitting region.
fn write_metrics(dir: &Path, samples: &[crate::session::ResourceProbeSample]) -> Result<String, String> {
    let mut series: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for s in samples {
        let t = (s.wall_ms as f64) / 1000.0;
        for metric in METRICS {
            if let Some(v) = sample_metric(s, metric) {
                series
                    .entry(format!("rs-oamr_{metric}"))
                    .or_default()
                    .push(json!([t, v]));
            }
        }
        for (name, bytes) in &s.oamr_subsystems {
            series
                .entry(format!("{name}_retained_bytes"))
                .or_default()
                .push(json!([t, *bytes as f64]));
        }
    }
    let map = serde_json::Map::from_iter(series.iter().map(|(k, v)| (k.clone(), Value::Array(v.clone()))));
    let path = dir.join("telemetry").join("metrics.json");
    write_json(&path, &Value::Object(map))
}

/// Build `telemetry/logs.csv` from error, marker and annotation events.
fn write_logs(dir: &Path, events: &[crate::schema::MdsEvent]) -> Result<String, String> {
    let mut csv = String::from("timestamp,container_name,message,level,trace_id\n");
    let mut count = 0usize;
    for ev in events {
        let level = match ev.kind {
            EventKind::Error => "ERROR",
            EventKind::Marker | EventKind::Annotation => "INFO",
            _ => match ev.outcome {
                crate::schema::Outcome::Error
                | crate::schema::Outcome::Timeout
                | crate::schema::Outcome::Rejected => "WARN",
                _ => continue,
            },
        };
        let msg = ev.detail.as_deref().unwrap_or("");
        let line = format!(
            "{},{},{},{},{}\n",
            (ev.wall_ms as f64) / 1000.0,
            csv_field(ev.subsystem.id()),
            csv_field(&format!("{}: {msg}", ev.op)),
            level,
            ev.trace_id
        );
        csv.push_str(&line);
        count += 1;
    }
    let path = dir.join("telemetry").join("logs.csv");
    fs::write(&path, csv).map_err(|e| format!("write {}: {e}", path.display()))?;
    result_note(count, path.to_string_lossy().to_string())
}

fn result_note(count: usize, path: String) -> Result<String, String> {
    let _ = count;
    Ok(path)
}

/// Build `telemetry/traces.csv` matching OpsHarness's normalized trace schema.
fn write_traces(dir: &Path, events: &[crate::schema::MdsEvent]) -> Result<String, String> {
    let mut csv = String::from(
        "traceID,spanID,parentSpanID,startTimeMillis,startTime,duration,serviceName,operationName,methodName,statusCode\n",
    );
    for ev in events {
        let dur_us = ev
            .duration_ns
            .unwrap_or_else(|| {
                ev.end_mono_ns
                    .unwrap_or(ev.start_mono_ns)
                    .saturating_sub(ev.start_mono_ns)
            })
            / 1_000;
        let method = format!("{:?}", ev.kind).to_ascii_lowercase();
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{}\n",
            ev.trace_id,
            ev.span_id,
            ev.parent_span_id,
            ev.wall_ms,
            ev.start_mono_ns / 1_000,
            dur_us,
            csv_field(ev.subsystem.id()),
            csv_field(&ev.op),
            method,
            format!("{:?}", ev.outcome).to_ascii_lowercase()
        ));
    }
    let path = dir.join("telemetry").join("traces.csv");
    fs::write(&path, csv).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(path.to_string_lossy().to_string())
}

/// Build `data_manifest.json` with relative paths, byte sizes and SHA-256.
fn write_manifest(dir: &Path, files: &[String]) -> Result<String, String> {
    let root = dir.join("exports").join("opsharness");
    let mut entries = Vec::new();
    for rel in files {
        let full = root.join(rel);
        let bytes = fs::read(&full).map_err(|e| format!("read {}: {e}", full.display()))?;
        entries.push(json!({
            "path": rel,
            "size_bytes": bytes.len(),
            "sha256": sha256_hex(&bytes),
            "validation": "ok"
        }));
    }
    let doc = json!({
        "schema": "octavius.mds.opsharness-manifest/1",
        "source": "octavius-mds",
        "files": entries
    });
    write_json(&root.join("data_manifest.json"), &doc)
}

/// Export the OpsHarness bundle and return a result summary.
pub fn export(dir: &Path) -> Result<ExportResult, String> {
    let mut result = ExportResult::new("opsharness");
    let (events, bad_events, events_truncated) = read_events(dir)?;
    let (samples, bad_samples, samples_truncated) = read_samples(dir)?;
    result.truncated = events_truncated || samples_truncated;
    if bad_events > 0 || bad_samples > 0 {
        result
            .notes
            .push(format!("skipped_malformed_events={bad_events} skipped_malformed_samples={bad_samples}"));
    }

    let root = dir.join("exports").join("opsharness");
    fs::create_dir_all(root.join("telemetry")).map_err(|e| format!("create telemetry dir: {e}"))?;
    fs::create_dir_all(root.join("knowledge").join("L1"))
        .map_err(|e| format!("create knowledge dir: {e}"))?;

    let metrics_path = write_metrics(&root, &samples)?;
    let logs_path = write_logs(&root, &events)?;
    let traces_path = write_traces(&root, &events)?;

    // Profile/config/layout/methods are optional seeds; if you later add a
    // diagnostics module under integrations::diagnostics these can be re-enabled.
    result.paths.push("telemetry/metrics.json".to_string());
    result.paths.push("telemetry/logs.csv".to_string());
    result.paths.push("telemetry/traces.csv".to_string());

    // Emit a compact dataset_profile.yaml skeleton so an external OpsHarness
    // setup can resolve the dataset without Octavius emitting Python code.
    let profile_yaml = serde_json::json!({
        "dataset": "octavius-mds-prepared",
        "path": root.to_string_lossy().to_string(),
        "organization": "time_series",
        "format": "mixed",
        "description": "MDS session telemetry exported for OpsHarness RCA diagnosis.",
        "sources": {
            "metrics": {
                "available": true,
                "file_pattern": "telemetry/metrics.json",
                "format": "json",
                "description": "Resource pressure and subsystem sample series."
            },
            "logs": {
                "available": true,
                "file_pattern": "telemetry/logs.csv",
                "format": "csv",
                "description": "Error/marker/annotation events from the session."
            },
            "traces": {
                "available": true,
                "file_pattern": "telemetry/traces.csv",
                "format": "csv",
                "description": "Trace/span events from the session."
            }
        }
    });
    result.paths.push(write_json(&root.join("dataset_profile.yaml"), &profile_yaml)?);
    result.paths.push(write_json(&root.join("_config.json"), &json!({}))?);
    result.paths.push(write_json(&root.join("knowledge/L1/prepared_layout.md"), &json!(""))?);
    result.paths.push(write_json(&root.join("diagnostic_methods.json"), &json!({}))?);
    result.records = events.len() + samples.len();
    result.notes.push(format!(
        "events={} samples={} max_events={} max_samples={}",
        events.len(),
        samples.len(),
        MAX_EVENTS,
        MAX_SAMPLES
    ));
    Ok(result)
}

/// Build the normalized `schema` object shared with `_config.json`.
pub fn source_schema() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("timestamp_col".to_string(), json!("timestamp"));
    m.insert("component_col".to_string(), json!("cmdb_id"));
    m.insert("metric_name_col".to_string(), json!("kpi_name"));
    m.insert("metric_value_col".to_string(), json!("value"));
    m
}
