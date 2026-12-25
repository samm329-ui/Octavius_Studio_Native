//! Automated post-session analysis.
//!
//! Reads the session directory (works for finalized AND crashed/unfinalized
//! sessions) and writes:
//! - `analysis/session_summary.json`
//! - `analysis/pipeline_graph.json`
//! - `analysis/latency_breakdown.json`
//! - `analysis/memory_analysis.json`
//! - `analysis/cache_analysis.json`
//! - `analysis/visual_mismatches.json`
//! - `analysis/subsystem_findings.json`
//! - `analysis/regression_findings.json`
//! - `reports/MACHINE_READABLE_SUMMARY.json`
//! - `reports/MASTER_SESSION_REPORT.md`
//!
//! Statistical anomalies are never promoted to confirmed defects without
//! direct evidence (recorded error outcome or pixel evidence). Insufficient
//! sample counts are flagged explicitly.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::clock;
use crate::schema::{EventKind, MdsEvent, Outcome, Subsystem};
use crate::session::{
    write_json_atomic, CacheSnapshot, ResourceProbeSample, SessionManifest,
};
use crate::visual::{detect_background_mismatch, evaluate_visual_record, VisualMismatch, VisualStateRecord};

/// Minimum sample count before percentile/trend conclusions are trusted.
pub const MIN_CONFIDENT_SAMPLES: usize = 20;
/// Below this count latency stats are reported but conclusions are UNVERIFIED.
pub const MIN_SAMPLES_FOR_FINDING: usize = 5;
/// Default p95 threshold for preview/render frame-path stages (33.3 ms).
pub const FRAME_PATH_P95_THRESHOLD_NS: u64 = 33_333_333;
/// Default p95 threshold for general command/span stages (100 ms).
pub const GENERAL_P95_THRESHOLD_NS: u64 = 100_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FindingClass {
    ConfirmedDefect,
    MeasuredBottleneck,
    VisualMismatch,
    ResourceAnomaly,
    PotentialIssue,
    Unverified,
    NormalBehaviour,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub class: FindingClass,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subsystem: Option<String>,
    pub title: String,
    pub detail: String,
    pub confidence: f64,
    #[serde(default)]
    pub evidence: serde_json::Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LatencyStat {
    pub samples: usize,
    pub total_ns: u64,
    pub min_ns: u64,
    pub max_ns: u64,
    pub mean_ns: u64,
    pub p50_ns: u64,
    pub p95_ns: u64,
    /// Only computed when `samples >= MIN_CONFIDENT_SAMPLES`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p99_ns: Option<u64>,
    pub percentile_confidence: String,
}

fn percentile(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = ((p * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    sorted[rank - 1]
}

pub fn latency_stat(mut values: Vec<u64>) -> LatencyStat {
    if values.is_empty() {
        return LatencyStat {
            percentile_confidence: "no_samples".to_string(),
            ..Default::default()
        };
    }
    values.sort_unstable();
    let samples = values.len();
    let total: u64 = values.iter().sum();
    let stat = LatencyStat {
        samples,
        total_ns: total,
        min_ns: values[0],
        max_ns: values[samples - 1],
        mean_ns: total / samples as u64,
        p50_ns: percentile(&values, 0.50),
        p95_ns: percentile(&values, 0.95),
        p99_ns: if samples >= MIN_CONFIDENT_SAMPLES {
            Some(percentile(&values, 0.99))
        } else {
            None
        },
        percentile_confidence: if samples >= MIN_CONFIDENT_SAMPLES {
            "ok".to_string()
        } else {
            "low_sample_count".to_string()
        },
    };
    stat
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineEdge {
    pub source_subsystem: String,
    pub source_op: String,
    pub destination_subsystem: String,
    pub destination_op: String,
    pub payload_type: String,
    pub transfer_bytes: u64,
    pub copy_bytes: u64,
    pub count: usize,
    pub failures: usize,
    pub latency: LatencyStat,
    pub avg_queue_delay_ns: Option<u64>,
    /// `false` when derived from explicit parent_span_id causality.
    pub inferred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionAnalysisReport {
    pub events_parsed: usize,
    pub resource_samples: usize,
    pub visual_snapshots: usize,
    pub findings: Vec<Finding>,
    pub report_path: String,
    pub summary_path: String,
    pub summary: serde_json::Value,
}

fn read_events(dir: &Path) -> (Vec<MdsEvent>, Vec<String>, usize) {
    let mut events = Vec::new();
    let mut sources = Vec::new();
    let mut parse_errors = 0usize;
    let traces_dir = dir.join("traces");
    let Ok(cats) = fs::read_dir(&traces_dir) else {
        return (events, sources, parse_errors);
    };
    let mut cat_paths: Vec<PathBuf> = cats
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    cat_paths.sort();
    for cat in cat_paths {
        let file = cat.join("events.jsonl");
        let Ok(content) = fs::read_to_string(&file) else {
            continue;
        };
        sources.push(file.to_string_lossy().to_string());
        for line in content.lines() {
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<MdsEvent>(line) {
                Ok(ev) => events.push(ev),
                Err(_) => parse_errors += 1,
            }
        }
    }
    events.sort_by_key(|e| (e.start_mono_ns, e.event_id));
    (events, sources, parse_errors)
}

fn read_resource_samples(dir: &Path) -> Vec<ResourceProbeSample> {
    let mut out = Vec::new();
    let Ok(content) = fs::read_to_string(dir.join("metrics").join("samples.jsonl")) else {
        return out;
    };
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(s) = serde_json::from_str::<ResourceProbeSample>(line) {
            out.push(s);
        }
    }
    out
}

fn read_visual_records(dir: &Path) -> (Vec<VisualStateRecord>, usize) {
    let mut records = Vec::new();
    let snap_dir = dir.join("visual").join("state_snapshots");
    let mut snapshots = 0usize;
    let Ok(entries) = fs::read_dir(&snap_dir) else {
        return (records, snapshots);
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    paths.sort();
    for p in paths {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Ok(content) = fs::read_to_string(&p) else {
            continue;
        };
        if name.starts_with("visual-") {
            if let Ok(rec) = serde_json::from_str::<VisualStateRecord>(&content) {
                records.push(rec);
            }
        } else if name.starts_with("snapshot-") {
            snapshots += 1;
        }
    }
    (records, snapshots)
}

fn collect_visual_mismatches(records: &[VisualStateRecord]) -> (Vec<VisualMismatch>, usize) {
    let mut mismatches = Vec::new();
    let mut mismatch_records = 0usize;
    for rec in records {
        let mut clone = rec.clone();
        if clone.differences.is_empty() {
            let mut ms = evaluate_visual_record(&mut clone);
            if !ms.is_empty() || !clone.differences.is_empty() {
                mismatch_records += 1;
            }
            mismatches.append(&mut ms);
        } else {
            let mut ms = Vec::new();
            if let (Some(expected), Some(evidence)) =
                (rec.expected.as_ref(), rec.pixel_evidence.as_ref())
            {
                if let Some(bg) = expected.background_transparent {
                    if let Some(m) = detect_background_mismatch(&rec.object_id, evidence, bg, 0.05) {
                        ms.push(m);
                    }
                }
            }
            if ms.is_empty() {
                for d in &rec.differences {
                    ms.push(VisualMismatch {
                        kind: if d.field.contains("background") {
                            "background_mismatch".to_string()
                        } else {
                            "visual_property_mismatch".to_string()
                        },
                        object_id: rec.object_id.clone(),
                        frame_id: rec.frame_id.clone(),
                        expected: d.expected.clone(),
                        observed: d.actual.clone(),
                        severity: d.severity.clone(),
                        confidence: d.confidence,
                        source: d.source.clone(),
                        pixel_evidence: rec.pixel_evidence.clone(),
                    });
                }
            }
            mismatch_records += 1;
            mismatches.append(&mut ms);
        }
    }
    (mismatches, mismatch_records)
}

fn is_frame_path_subsystem(s: Subsystem) -> bool {
    matches!(
        s,
        Subsystem::ShPreview
            | Subsystem::ShDelivery
            | Subsystem::ShPreviewCache
            | Subsystem::MeDecode
            | Subsystem::PbEngine
            | Subsystem::RdCpu
            | Subsystem::GpuExec
            | Subsystem::RgGraph
    )
}

fn series_stats(values: &[u64]) -> serde_json::Value {
    if values.is_empty() {
        return serde_json::json!({ "samples": 0 });
    }
    let first = values[0];
    let last = *values.last().unwrap();
    let peak = *values.iter().max().unwrap();
    let min = *values.iter().min().unwrap();
    let mean = values.iter().sum::<u64>() / values.len() as u64;
    serde_json::json!({
        "samples": values.len(),
        "baseline": first,
        "current": last,
        "peak": peak,
        "min": min,
        "mean": mean,
        "delta": last as i64 - first as i64,
    })
}

fn growth_bytes_per_min(values: &[(u64, u64)]) -> Option<f64> {
    if values.len() < 2 {
        return None;
    }
    let (t0, v0) = values[0];
    let (t1, v1) = *values.last().unwrap();
    if t1 <= t0 {
        return None;
    }
    let minutes = (t1 - t0) as f64 / 60_000.0;
    Some((v1 as f64 - v0 as f64) / minutes)
}


#[allow(clippy::too_many_arguments)]
fn push_finding(
    findings: &mut Vec<Finding>,
    seq: &mut usize,
    class: FindingClass,
    subsystem: Option<String>,
    title: &str,
    detail: String,
    confidence: f64,
    evidence: serde_json::Value,
) {
    *seq += 1;
    findings.push(Finding {
        id: format!("MDS-F{:03}", *seq),
        class,
        subsystem,
        title: title.to_string(),
        detail,
        confidence,
        evidence,
    });
}

/// Analyze a session directory and write all analysis + report artifacts.
pub fn analyze_session_dir(dir: &Path) -> Result<SessionAnalysisReport, String> {
    let manifest_raw = fs::read_to_string(dir.join("session_manifest.json"))
        .map_err(|e| format!("read session_manifest.json: {e}"))?;
    let manifest: SessionManifest = serde_json::from_str(&manifest_raw)
        .map_err(|e| format!("parse session_manifest.json: {e}"))?;
    let (events, trace_sources, parse_errors) = read_events(dir);
    let samples = read_resource_samples(dir);
    let (visual_records, snapshot_files) = read_visual_records(dir);
    let (visual_mismatches, mismatch_record_count) = collect_visual_mismatches(&visual_records);

    let mut findings: Vec<Finding> = Vec::new();
    let mut finding_seq = 0usize;

    // ---- Event / subsystem / outcome summary ----
    let mut by_subsystem: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_kind: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_outcome: BTreeMap<String, u64> = BTreeMap::new();
    let mut error_events: Vec<&MdsEvent> = Vec::new();
    let mut trace_ids: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut spans_by_id: HashMap<u64, &MdsEvent> = HashMap::new();
    let mut latency_by_subsystem: HashMap<Subsystem, Vec<u64>> = HashMap::new();
    let mut latency_by_op: HashMap<(Subsystem, String), Vec<u64>> = HashMap::new();
    let mut frame_stage_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut frame_outcomes: BTreeMap<String, u64> = BTreeMap::new();
    let mut audio_event_count = 0u64;
    let mut idle_transitions = 0u64;
    let mut transition_events: Vec<&MdsEvent> = Vec::new();
    let mut frame_indices: std::collections::BTreeSet<u64> = std::collections::BTreeSet::new();
    let mut last_frame_index: Option<u64> = None;
    let mut frame_index_regressions = 0u64;

    for ev in &events {
        *by_subsystem.entry(ev.subsystem.id().to_string()).or_insert(0) += 1;
        *by_kind
            .entry(serde_json::to_value(ev.kind).ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default())
            .or_insert(0) += 1;
        *by_outcome
            .entry(serde_json::to_value(ev.outcome).ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default())
            .or_insert(0) += 1;
        if ev.trace_id != 0 {
            trace_ids.insert(ev.trace_id);
        }
        if ev.span_id != 0 {
            spans_by_id.insert(ev.span_id, ev);
        }
        if matches!(ev.outcome, Outcome::Error | Outcome::Cancelled | Outcome::Timeout) {
            error_events.push(ev);
        }
        if let Some(d) = ev.duration_ns {
            latency_by_subsystem.entry(ev.subsystem).or_default().push(d);
            latency_by_op
                .entry((ev.subsystem, ev.op.clone()))
                .or_default()
                .push(d);
        }
        if ev.kind == EventKind::FrameStage {
            *frame_stage_counts.entry(ev.op.clone()).or_insert(0) += 1;
            *frame_outcomes
                .entry(
                    serde_json::to_value(ev.outcome)
                        .ok()
                        .and_then(|v| v.as_str().map(|s| s.to_string()))
                        .unwrap_or_default(),
                )
                .or_insert(0) += 1;
            if let Some(f) = ev.frame_index {
                frame_indices.insert(f);
                if let Some(prev) = last_frame_index {
                    if f < prev {
                        frame_index_regressions += 1;
                    }
                }
                last_frame_index = Some(f);
            }
        }
        if matches!(ev.subsystem, Subsystem::PbAudio | Subsystem::ExAudio) || ev.op.contains("audio")
        {
            audio_event_count += 1;
        }
        if ev.kind == EventKind::StateTransition {
            transition_events.push(ev);
            if ev.detail.as_deref().unwrap_or("").contains("\"genuine_idle\"") {
                idle_transitions += 1;
            }
        }
    }

    // ---- Pipeline graph from explicit parent_span_id causality ----
    struct EdgeAcc {
        bytes: u64,
        copies: u64,
        durations: Vec<u64>,
        queue_delays: Vec<u64>,
        failures: usize,
    }
    let mut edge_acc: HashMap<(String, String, String, String), EdgeAcc> = HashMap::new();
    let mut explicit_edges = 0usize;
    let mut unknown_parent = 0usize;
    for ev in &events {
        if ev.parent_span_id == 0 {
            continue;
        }
        match spans_by_id.get(&ev.parent_span_id) {
            Some(parent) => {
                explicit_edges += 1;
                let key = (
                    parent.subsystem.id().to_string(),
                    parent.op.clone(),
                    ev.subsystem.id().to_string(),
                    ev.op.clone(),
                );
                let acc = edge_acc.entry(key).or_insert_with(|| EdgeAcc {
                    bytes: 0,
                    copies: 0,
                    durations: Vec::new(),
                    queue_delays: Vec::new(),
                    failures: 0,
                });
                acc.bytes += ev.payload_bytes.max(ev.output_bytes).max(ev.input_bytes);
                acc.copies += ev.copy_bytes.unwrap_or(0);
                if let Some(d) = ev.duration_ns {
                    acc.durations.push(d);
                }
                if let Some(q) = ev.queue_delay_ns {
                    acc.queue_delays.push(q);
                }
                if !matches!(ev.outcome, Outcome::Ok | Outcome::Skipped) {
                    acc.failures += 1;
                }
            }
            None => unknown_parent += 1,
        }
    }
    let mut pipeline_edges: Vec<PipelineEdge> = edge_acc
        .into_iter()
        .map(|((ss, sop, ds, dop), acc)| {
            let avg_q = if acc.queue_delays.is_empty() {
                None
            } else {
                Some(acc.queue_delays.iter().sum::<u64>() / acc.queue_delays.len() as u64)
            };
            PipelineEdge {
                source_subsystem: ss,
                source_op: sop,
                destination_subsystem: ds,
                destination_op: dop.clone(),
                payload_type: dop,
                transfer_bytes: acc.bytes,
                copy_bytes: acc.copies,
                count: acc.durations.len().max(1),
                failures: acc.failures,
                latency: latency_stat(acc.durations),
                avg_queue_delay_ns: avg_q,
                inferred: false,
            }
        })
        .collect();
    pipeline_edges.sort_by(|a, b| b.latency.p95_ns.cmp(&a.latency.p95_ns));

    // ---- Latency breakdown ----
    let mut subsystem_latency: Vec<serde_json::Value> = latency_by_subsystem
        .iter()
        .map(|(s, v)| {
            serde_json::json!({
                "subsystem": s.id(),
                "latency": latency_stat(v.clone()),
            })
        })
        .collect();
    subsystem_latency.sort_by(|a, b| {
        b["latency"]["p95_ns"]
            .as_u64()
            .cmp(&a["latency"]["p95_ns"].as_u64())
    });
    let mut op_latency: Vec<serde_json::Value> = latency_by_op
        .iter()
        .map(|((s, op), v)| {
            let stat = latency_stat(v.clone());
            serde_json::json!({
                "subsystem": s.id(),
                "op": op,
                "latency": stat,
                "frame_path": is_frame_path_subsystem(*s),
            })
        })
        .collect();
    op_latency.sort_by(|a, b| {
        b["latency"]["p95_ns"]
            .as_u64()
            .cmp(&a["latency"]["p95_ns"].as_u64())
    });

    // ---- Memory / resource analysis ----
    let rss: Vec<u64> = samples.iter().filter_map(|s| s.process_rss_bytes).collect();
    let private: Vec<u64> = samples.iter().filter_map(|s| s.process_private_bytes).collect();
    let avail: Vec<u64> = samples.iter().filter_map(|s| s.system_available_bytes).collect();
    let commit: Vec<u64> = samples.iter().filter_map(|s| s.system_commit_bytes).collect();
    let oamr: Vec<u64> = samples.iter().map(|s| s.oamr_total_bytes).collect();
    let vram: Vec<u64> = samples.iter().filter_map(|s| s.gpu_dedicated_bytes).collect();
    let rss_series: Vec<(u64, u64)> = samples
        .iter()
        .filter_map(|s| s.process_rss_bytes.map(|v| (s.wall_ms, v)))
        .collect();
    let oamr_series: Vec<(u64, u64)> = samples
        .iter()
        .map(|s| (s.wall_ms, s.oamr_total_bytes))
        .collect();

    let mut subsystem_peak: BTreeMap<String, u64> = BTreeMap::new();
    let mut subsystem_last: BTreeMap<String, u64> = BTreeMap::new();
    let mut tier_counts: BTreeMap<String, u64> = BTreeMap::new();
    for s in &samples {
        for (k, v) in &s.oamr_subsystems {
            let e = subsystem_peak.entry(k.clone()).or_insert(0);
            *e = (*e).max(*v);
            subsystem_last.insert(k.clone(), *v);
        }
        if !s.pressure_tier.is_empty() {
            *tier_counts.entry(s.pressure_tier.clone()).or_insert(0) += 1;
        }
    }
    let reclaims_first = samples.first().map(|s| s.reclaims_triggered).unwrap_or(0);
    let reclaims_last = samples.last().map(|s| s.reclaims_triggered).unwrap_or(0);
    let rejections_first = samples.first().map(|s| s.admission_rejections).unwrap_or(0);
    let rejections_last = samples.last().map(|s| s.admission_rejections).unwrap_or(0);

    let memory_analysis = serde_json::json!({
        "schema": "octavius.mds.memory_analysis/1",
        "resource_samples": samples.len(),
        "process_rss_bytes": series_stats(&rss),
        "process_private_bytes": series_stats(&private),
        "system_available_bytes": series_stats(&avail),
        "system_commit_bytes": series_stats(&commit),
        "oamr_total_bytes": series_stats(&oamr),
        "gpu_dedicated_bytes": series_stats(&vram),
        "rss_growth_bytes_per_min": growth_bytes_per_min(&rss_series),
        "oamr_growth_bytes_per_min": growth_bytes_per_min(&oamr_series),
        "oamr_subsystems_peak": subsystem_peak,
        "oamr_subsystems_last": subsystem_last,
        "pressure_tier_counts": tier_counts,
        "reclaims_triggered_delta": reclaims_last.saturating_sub(reclaims_first),
        "admission_rejections_delta": rejections_last.saturating_sub(rejections_first),
        "note": "OAMR totals are subsystem-accounted retained bytes; they are NOT added to OS process RSS (overlapping categories must not be summed as physical memory)."
    });

    // ---- Cache analysis ----
    let mut cache_acc: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    let mut cache_latest: BTreeMap<String, CacheSnapshot> = BTreeMap::new();
    let mut cache_max_retained: BTreeMap<String, u64> = BTreeMap::new();
    let mut cache_samples_count: BTreeMap<String, u64> = BTreeMap::new();
    for s in &samples {
        for c in &s.caches {
            cache_latest.insert(c.name.clone(), c.clone());
            let max_r = cache_max_retained.entry(c.name.clone()).or_insert(0);
            *max_r = (*max_r).max(c.retained_bytes);
            *cache_samples_count.entry(c.name.clone()).or_insert(0) += 1;
        }
    }
    for (name, c) in &cache_latest {
        let lookups = c.hits + c.misses;
        let hit_rate = if lookups > 0 {
            Some(c.hits as f64 / lookups as f64)
        } else {
            None
        };
        let peak = c.peak_bytes.max(cache_max_retained.get(name).copied().unwrap_or(0));
        cache_acc.insert(
            name.clone(),
            serde_json::json!({
                "latest": c,
                "max_retained_bytes": cache_max_retained.get(name).copied().unwrap_or(c.retained_bytes),
                "peak_bytes": peak,
                "capacity_bytes": c.capacity_bytes,
                "samples": cache_samples_count.get(name).copied().unwrap_or(0),
                "hit_rate": hit_rate,
                "over_budget": c.capacity_bytes > 0 && c.retained_bytes > c.capacity_bytes,
                "hit_miss_available": lookups > 0,
            }),
        );
    }
    let cache_analysis = serde_json::json!({
        "schema": "octavius.mds.cache_analysis/1",
        "caches": cache_acc,
        "note": "Fields unavailable from the source cache are omitted or zero; zero hits/misses with hit_miss_available=false means the cache does not expose counters yet, not a 0% hit rate."
    });

    // ---- CPU / GPU / children ----
    let proc_cpu: Vec<f64> = samples.iter().filter_map(|s| s.process_cpu_percent).collect();
    let sys_cpu: Vec<f64> = samples.iter().filter_map(|s| s.system_cpu_percent).collect();
    let mut gpu_engine_vals: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut child_peak: BTreeMap<u32, serde_json::Value> = BTreeMap::new();
    for s in &samples {
        for (k, v) in &s.gpu_engines {
            gpu_engine_vals.entry(k.clone()).or_default().push(*v);
        }
        for c in &s.child_processes {
            let entry = child_peak.entry(c.pid).or_insert_with(|| {
                serde_json::json!({ "pid": c.pid, "name": c.name, "role": c.role, "peak_rss_bytes": 0u64, "peak_cpu_percent": 0.0f64 })
            });
            if let Some(ws) = c.working_set_bytes {
                let cur = entry["peak_rss_bytes"].as_u64().unwrap_or(0);
                if ws > cur {
                    entry["peak_rss_bytes"] = serde_json::json!(ws);
                }
            }
            if let Some(cpu) = c.cpu_percent {
                let cur = entry["peak_cpu_percent"].as_f64().unwrap_or(0.0);
                if cpu > cur {
                    entry["peak_cpu_percent"] = serde_json::json!(cpu);
                }
            }
        }
    }
    let f64_stat = |vals: &[f64]| -> serde_json::Value {
        if vals.is_empty() {
            return serde_json::json!({ "samples": 0 });
        }
        let sum: f64 = vals.iter().sum();
        let max = vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let min = vals.iter().cloned().fold(f64::INFINITY, f64::min);
        serde_json::json!({ "samples": vals.len(), "mean": sum / vals.len() as f64, "min": min, "max": max })
    };
    let gpu_summary: BTreeMap<String, serde_json::Value> = gpu_engine_vals
        .iter()
        .map(|(k, v)| (k.clone(), f64_stat(v)))
        .collect();
    let resource_summary = serde_json::json!({
        "schema": "octavius.mds.resource_summary/1",
        "process_cpu_percent": f64_stat(&proc_cpu),
        "system_cpu_percent": f64_stat(&sys_cpu),
        "gpu_engines": gpu_summary,
        "child_processes": child_peak.values().collect::<Vec<_>>(),
    });

    // ---- Frame delivery report ----
    let frame_delivery = serde_json::json!({
        "schema": "octavius.mds.frame_delivery/1",
        "frame_stage_counts": frame_stage_counts,
        "frame_stage_outcomes": frame_outcomes,
        "unique_frame_indices": frame_indices.len(),
        "frame_index_regressions_observed": frame_index_regressions,
        "note": "Frame index regressions are NOT treated as defects: loop wrap and seeks legitimately move indices backward. Use generation/revision semantics and PublishRecord classification for ordering conclusions.",
    });

    // ---- Audio sync ----
    let audio_sync = if audio_event_count == 0 {
        serde_json::json!({
            "schema": "octavius.mds.audio_sync/1",
            "status": "UNVERIFIED",
            "reason": "no audio timing events captured in this session",
        })
    } else {
        serde_json::json!({
            "schema": "octavius.mds.audio_sync/1",
            "status": "PARTIAL",
            "audio_event_count": audio_event_count,
            "note": "audio events present; A/V drift requires dedicated audio timing events (not yet emitted by all paths)",
        })
    };

    // ---- Findings ----
    let counters = &manifest.counters;
    let total_dropped = counters.events_dropped.max(counters.overflow_events);
    if total_dropped > 0 {
        push_finding(
            &mut findings,
            &mut finding_seq,
            FindingClass::PotentialIssue,
            Some("sh-runtime".to_string()),
            "Diagnostic event loss detected",
            format!(
                "{} diagnostic events were dropped (overflow={}, lock_contention={}, dropped_bytes={}). This is a measurement limitation, not an application defect; reduce hot-path event volume or increase buffer capacity.",
                total_dropped, counters.overflow_events, counters.lock_contention_drops, counters.dropped_bytes
            ),
            0.99,
            serde_json::json!({ "events_dropped": counters.events_dropped, "overflow_events": counters.overflow_events }),
        );
    }
    if parse_errors > 0 {
        push_finding(
            &mut findings,
            &mut finding_seq,
            FindingClass::PotentialIssue,
            Some("sh-runtime".to_string()),
            "Malformed trace lines skipped during analysis",
            format!("{parse_errors} JSONL lines could not be parsed (partial/crash write or schema mismatch)."),
            0.9,
            serde_json::json!({ "parse_errors": parse_errors }),
        );
    }
    // Errors recorded directly by operations.
    let mut error_groups: BTreeMap<(String, String, String, String), Vec<u64>> = BTreeMap::new();
    for ev in &error_events {
        let key = (
            ev.subsystem.id().to_string(),
            ev.op.clone(),
            serde_json::to_value(ev.outcome).ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default(),
            serde_json::to_value(ev.error_class).ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default(),
        );
        error_groups.entry(key).or_default().push(ev.event_id);
    }
    for ((sub, op, outcome, err_class), ids) in &error_groups {
        let direct_defect = outcome == "error"
            && !matches!(err_class.as_str(), "none" | "user_input" | "cancelled" | "unknown");
        let class = if direct_defect {
            FindingClass::ConfirmedDefect
        } else if outcome == "error" || outcome == "timeout" {
            FindingClass::PotentialIssue
        } else {
            FindingClass::NormalBehaviour
        };
        push_finding(
            &mut findings,
            &mut finding_seq,
            class,
            Some(sub.clone()),
            &format!("{outcome} outcome in {sub}::{op}"),
            format!(
                "{} recorded event(s) with outcome={outcome}, error_class={err_class}.",
                ids.len()
            ),
            if direct_defect { 0.9 } else { 0.7 },
            serde_json::json!({ "event_ids": ids, "outcome": outcome, "error_class": err_class }),
        );
    }
    // Latency bottlenecks from op stats.
    for entry in &op_latency {
        let stat: LatencyStat = serde_json::from_value(entry["latency"].clone()).unwrap_or_default();
        let sub = entry["subsystem"].as_str().unwrap_or("");
        let op = entry["op"].as_str().unwrap_or("");
        let frame_path = entry["frame_path"].as_bool().unwrap_or(false);
        let threshold = if frame_path {
            FRAME_PATH_P95_THRESHOLD_NS
        } else {
            GENERAL_P95_THRESHOLD_NS
        };
        if stat.samples >= MIN_SAMPLES_FOR_FINDING && stat.p95_ns > threshold {
            push_finding(
            &mut findings,
            &mut finding_seq,
                FindingClass::MeasuredBottleneck,
                Some(sub.to_string()),
                &format!("High p95 latency in {sub}::{op}"),
                format!(
                    "p95={:.2}ms max={:.2}ms samples={} (threshold {:.1}ms, confidence={}).",
                    stat.p95_ns as f64 / 1e6,
                    stat.max_ns as f64 / 1e6,
                    stat.samples,
                    threshold as f64 / 1e6,
                    stat.percentile_confidence
                ),
                if stat.samples >= MIN_CONFIDENT_SAMPLES { 0.8 } else { 0.55 },
                serde_json::json!({ "latency": stat }),
            );
        } else if stat.samples > 0 && stat.samples < MIN_SAMPLES_FOR_FINDING {
            push_finding(
            &mut findings,
            &mut finding_seq,
                FindingClass::Unverified,
                Some(sub.to_string()),
                &format!("Insufficient latency samples for {sub}::{op}"),
                format!(
                    "only {} sample(s); latency conclusions need at least {} samples.",
                    stat.samples, MIN_SAMPLES_FOR_FINDING
                ),
                0.5,
                serde_json::json!({ "samples": stat.samples }),
            );
        }
    }
    // Memory findings.
    if samples.len() >= MIN_SAMPLES_FOR_FINDING {
        if let Some(growth) = growth_bytes_per_min(&oamr_series) {
            if let (Some(peak), Some(last)) = (oamr.iter().max(), oamr.last()) {
                if growth > 0.0 && *peak > 0 && (*last as f64) >= (*peak as f64) * 0.95 {
                    push_finding(
            &mut findings,
            &mut finding_seq,
                        FindingClass::ResourceAnomaly,
                        Some("rs-oamr".to_string()),
                        "OAMR retained bytes grew without reclamation plateau",
                        format!(
                            "growth={:.1} bytes/min, current={} peak={} over {} samples; verify whether this is bounded cache warming or unbounded retention.",
                            growth, last, peak, samples.len()
                        ),
                        0.6,
                        serde_json::json!({ "growth_bytes_per_min": growth, "current": last, "peak": peak }),
                    );
                }
            }
        }
    }
    for (name, c) in &cache_latest {
        if c.capacity_bytes > 0 && c.retained_bytes > c.capacity_bytes {
            push_finding(
            &mut findings,
            &mut finding_seq,
                FindingClass::ResourceAnomaly,
                Some("rs-caches".to_string()),
                &format!("Cache '{name}' retained bytes exceed capacity"),
                format!(
                    "retained={} capacity={} peak={}",
                    c.retained_bytes, c.capacity_bytes, c.peak_bytes
                ),
                0.85,
                serde_json::json!({ "cache": name, "retained_bytes": c.retained_bytes, "capacity_bytes": c.capacity_bytes }),
            );
        }
    }
    for (tier, count) in &tier_counts {
        let lower = tier.to_ascii_lowercase();
        if lower.contains("hard") || lower.contains("critical") {
            push_finding(
            &mut findings,
            &mut finding_seq,
                FindingClass::ResourceAnomaly,
                Some("rs-oamr".to_string()),
                &format!("Memory pressure tier '{tier}' observed"),
                format!("{count} resource sample(s) recorded pressure tier '{tier}'."),
                0.7,
                serde_json::json!({ "tier": tier, "samples": count }),
            );
        }
    }
    // Frame drops / rejections.
    let dropped_frame_ops: u64 = frame_outcomes
        .iter()
        .filter(|(k, _)| k.as_str() != "ok")
        .map(|(_, v)| *v)
        .sum();
    if dropped_frame_ops > 0 {
        push_finding(
            &mut findings,
            &mut finding_seq,
            FindingClass::PotentialIssue,
            Some("sh-delivery".to_string()),
            "Frame stages reported non-OK outcomes",
            format!("{dropped_frame_ops} frame-stage event(s) had non-OK outcome (dropped/rejected/skipped/cancelled)."),
            0.65,
            serde_json::json!({ "frame_stage_outcomes": frame_outcomes }),
        );
    }
    // Visual mismatches.
    for m in &visual_mismatches {
        push_finding(
            &mut findings,
            &mut finding_seq,
            FindingClass::VisualMismatch,
            Some("ui-player".to_string()),
            &format!("Visual mismatch on '{}': {}", m.object_id, m.kind),
            format!(
                "expected={} observed={} (source={}, confidence={:.2})",
                m.expected, m.observed, m.source, m.confidence
            ),
            m.confidence,
            serde_json::to_value(m).unwrap_or(serde_json::Value::Null),
        );
    }
    if findings.is_empty() {
        push_finding(
            &mut findings,
            &mut finding_seq,
            FindingClass::NormalBehaviour,
            None,
            "No anomalies detected in captured evidence",
            "No error outcomes, visual mismatches, resource anomalies or latency threshold breaches were found in the captured data. This does not prove absence of defects outside the measured coverage.".to_string(),
            0.5,
            serde_json::json!({ "events": events.len(), "resource_samples": samples.len() }),
        );
    }

    // ---- Overhead report ----
    let session_duration_ms = manifest
        .stopped_at_ms
        .unwrap_or_else(clock::wall_ms)
        .saturating_sub(manifest.started_at_ms);
    let overhead = serde_json::json!({
        "schema": "octavius.mds.overhead/1",
        "events_written": counters.events_written,
        "events_dropped": counters.events_dropped,
        "bytes_written": counters.bytes_written,
        "bytes_per_event": if counters.events_written > 0 { Some(counters.bytes_written / counters.events_written) } else { None },
        "flush_count": counters.flush_count,
        "avg_flush_ns": if counters.flush_count > 0 { Some(counters.total_flush_ns / counters.flush_count) } else { None },
        "max_flush_ns": counters.max_flush_ns,
        "collector_ticks": counters.collector_ticks,
        "collector_overhead_ns": counters.collector_overhead_ns,
        "collector_overhead_ratio_of_wall": if session_duration_ms > 0 {
            Some(counters.collector_overhead_ns as f64 / (session_duration_ms as f64 * 1_000_000.0))
        } else { None },
        "controlled_comparison": "not_performed",
        "note": "Collector overhead is measured on the background collector thread; controlled enabled/disabled comparison was not performed in this session. Frame-path overhead is bounded by an atomic check + non-blocking try_push when active.",
    });

    // ---- Write analysis artifacts ----
    let analysis_dir = dir.join("analysis");
    let session_summary = serde_json::json!({
        "schema": "octavius.mds.session_summary/1",
        "session_id": manifest.session_id,
        "scenario_id": manifest.scenario_id,
        "status": manifest.status,
        "started_at_ms": manifest.started_at_ms,
        "stopped_at_ms": manifest.stopped_at_ms,
        "started_at_utc": clock::format_utc_ms(manifest.started_at_ms),
        "stopped_at_utc": manifest.stopped_at_ms.map(clock::format_utc_ms),
        "duration_ms": session_duration_ms,
        "events_parsed": events.len(),
        "trace_files": trace_sources,
        "parse_errors": parse_errors,
        "traces": trace_ids.len(),
        "spans": spans_by_id.len(),
        "events_by_subsystem": by_subsystem,
        "events_by_kind": by_kind,
        "events_by_outcome": by_outcome,
        "error_event_count": error_events.len(),
        "state_transitions": transition_events.len(),
        "genuine_idle_transitions": idle_transitions,
        "explicit_parent_edges": explicit_edges,
        "unknown_parent_span_references": unknown_parent,
        "resource_samples": samples.len(),
        "visual_records": visual_records.len(),
        "visual_snapshots": snapshot_files,
        "counters": counters,
        "clock_anchor": manifest.clock_anchor,
        "clock_anchor_extra": manifest.clock_anchor_extra,
        "environment": manifest.environment,
        "config": manifest.config,
    });
    let pipeline_graph = serde_json::json!({
        "schema": "octavius.mds.pipeline_graph/1",
        "nodes": by_subsystem.keys().collect::<Vec<_>>(),
        "edges": pipeline_edges,
        "note": if explicit_edges == 0 {
            "No explicit parent_span_id links were recorded; no causal edges are inferred."
        } else {
            "Edges derive from explicit parent_span_id links only (inferred=false)."
        },
        "unknown_parent_span_references": unknown_parent,
    });
    let latency_breakdown = serde_json::json!({
        "schema": "octavius.mds.latency_breakdown/1",
        "by_subsystem": subsystem_latency,
        "by_operation": op_latency,
        "thresholds_ns": {
            "frame_path_p95": FRAME_PATH_P95_THRESHOLD_NS,
            "general_p95": GENERAL_P95_THRESHOLD_NS,
            "min_confident_samples": MIN_CONFIDENT_SAMPLES,
            "min_samples_for_finding": MIN_SAMPLES_FOR_FINDING,
        },
    });
    let visual_doc = serde_json::json!({
        "schema": "octavius.mds.visual_mismatches/1",
        "mismatches": visual_mismatches,
        "visual_records": visual_records.len(),
        "mismatched_records": mismatch_record_count,
        "note": "Mismatches combine DOM/computed-style evidence (lower confidence) and actual rendered pixel-region evidence (higher confidence). CSS alone never proves GPU output.",
    });
    let findings_doc = serde_json::json!({
        "schema": "octavius.mds.subsystem_findings/1",
        "findings": findings,
        "counts_by_class": {
            "CONFIRMED_DEFECT": findings.iter().filter(|f| f.class == FindingClass::ConfirmedDefect).count(),
            "MEASURED_BOTTLENECK": findings.iter().filter(|f| f.class == FindingClass::MeasuredBottleneck).count(),
            "VISUAL_MISMATCH": findings.iter().filter(|f| f.class == FindingClass::VisualMismatch).count(),
            "RESOURCE_ANOMALY": findings.iter().filter(|f| f.class == FindingClass::ResourceAnomaly).count(),
            "POTENTIAL_ISSUE": findings.iter().filter(|f| f.class == FindingClass::PotentialIssue).count(),
            "UNVERIFIED": findings.iter().filter(|f| f.class == FindingClass::Unverified).count(),
            "NORMAL_BEHAVIOUR": findings.iter().filter(|f| f.class == FindingClass::NormalBehaviour).count(),
        },
    });

    write_json_atomic(&analysis_dir.join("session_summary.json"), &session_summary)?;
    write_json_atomic(&analysis_dir.join("pipeline_graph.json"), &pipeline_graph)?;
    write_json_atomic(&analysis_dir.join("latency_breakdown.json"), &latency_breakdown)?;
    write_json_atomic(&analysis_dir.join("memory_analysis.json"), &memory_analysis)?;
    write_json_atomic(&analysis_dir.join("cache_analysis.json"), &cache_analysis)?;
    write_json_atomic(&analysis_dir.join("visual_mismatches.json"), &visual_doc)?;
    write_json_atomic(&analysis_dir.join("subsystem_findings.json"), &findings_doc)?;
    write_json_atomic(
        &analysis_dir.join("regression_findings.json"),
        &serde_json::json!({
            "schema": "octavius.mds.regression_findings/1",
            "findings": findings,
            "note": "Includes all findings; CONFIRMED_DEFECT entries have direct recorded error/pixel evidence, MEASURED_BOTTLENECK entries meet the minimum sample threshold.",
        }),
    )?;

    let summary = serde_json::json!({
        "schema": "octavius.mds.machine_summary/1",
        "session_id": manifest.session_id,
        "scenario_id": manifest.scenario_id,
        "status": manifest.status,
        "duration_ms": session_duration_ms,
        "events_parsed": events.len(),
        "resource_samples": samples.len(),
        "visual_records": visual_records.len(),
        "event_loss": {
            "events_written": counters.events_written,
            "events_dropped": counters.events_dropped,
            "overflow_events": counters.overflow_events,
            "lock_contention_drops": counters.lock_contention_drops,
            "dropped_bytes": counters.dropped_bytes,
        },
        "subsystems_active": by_subsystem,
        "outcomes": by_outcome,
        "frame_delivery": frame_delivery,
        "audio_sync": audio_sync,
        "visual_mismatch_count": visual_mismatches.len(),
        "top_latency_operations": op_latency.iter().take(10).cloned().collect::<Vec<_>>(),
        "memory": {
            "process_rss_bytes": series_stats(&rss),
            "oamr_total_bytes": series_stats(&oamr),
            "rss_growth_bytes_per_min": growth_bytes_per_min(&rss_series),
            "oamr_growth_bytes_per_min": growth_bytes_per_min(&oamr_series),
        },
        "caches": cache_analysis["caches"],
        "findings": findings,
        "overhead": overhead,
        "limitations": [
            "Coverage is limited to implemented measurement points (see subsystem_registry.json).",
            "Cross-process clock correlation precision is bounded by IPC round-trip at anchor time.",
            "Controlled instrumentation-overhead comparison (enabled vs disabled) was not performed in this session.",
            "Statistical anomalies are classified POTENTIAL ISSUE / UNVERIFIED unless direct error or pixel evidence exists.",
        ],
        "artifacts": {
            "manifest": dir.join("session_manifest.json").to_string_lossy(),
            "analysis_dir": analysis_dir.to_string_lossy(),
        },
    });

    let reports_dir = dir.join("reports");
    let summary_path = reports_dir.join("MACHINE_READABLE_SUMMARY.json");
    write_json_atomic(&summary_path, &summary)?;

    let report_md = render_markdown_report(
        &manifest,
        &session_summary,
        &pipeline_edges,
        &op_latency,
        &memory_analysis,
        &cache_analysis,
        &resource_summary,
        &frame_delivery,
        &audio_sync,
        &visual_doc,
        &overhead,
        &findings,
        session_duration_ms,
    );
    let report_path = reports_dir.join("MASTER_SESSION_REPORT.md");
    fs::write(&report_path, report_md)
        .map_err(|e| format!("write {}: {e}", report_path.display()))?;

    Ok(SessionAnalysisReport {
        events_parsed: events.len(),
        resource_samples: samples.len(),
        visual_snapshots: snapshot_files,
        findings,
        report_path: report_path.to_string_lossy().to_string(),
        summary_path: summary_path.to_string_lossy().to_string(),
        summary,
    })
}

#[allow(clippy::too_many_arguments)]
fn render_markdown_report(
    manifest: &SessionManifest,
    session_summary: &serde_json::Value,
    edges: &[PipelineEdge],
    op_latency: &[serde_json::Value],
    memory: &serde_json::Value,
    cache: &serde_json::Value,
    resources: &serde_json::Value,
    frame_delivery: &serde_json::Value,
    audio_sync: &serde_json::Value,
    visual: &serde_json::Value,
    overhead: &serde_json::Value,
    findings: &[Finding],
    duration_ms: u64,
) -> String {
    let mut md = String::new();
    md.push_str("# Octavius MDS — Master Session Report\n\n");
    md.push_str(&format!(
        "- **Session ID:** `{}`\n- **Scenario:** `{}`\n- **Status:** {}\n- **Started:** {} ({} ms)\n- **Stopped:** {}\n- **Duration:** {:.3} s\n- **Schema:** event v{} / artifact v{}\n",
        manifest.session_id,
        manifest.scenario_id.as_deref().unwrap_or("-"),
        manifest.status,
        clock::format_utc_ms(manifest.started_at_ms),
        manifest.started_at_ms,
        manifest
            .stopped_at_ms
            .map(clock::format_utc_ms)
            .unwrap_or_else(|| "-".to_string()),
        duration_ms as f64 / 1000.0,
        manifest.event_schema_version,
        manifest.artifact_schema_version
    ));
    md.push_str(&format!(
        "- **Environment:** {} {} | repo HEAD `{}` branch `{}` | build `{}` | app {} | protocol {}\n- **Config profile:** {} | auto_idle_throttle={} | buffer_capacity={}\n\n",
        manifest.environment.os,
        manifest.environment.arch,
        manifest.environment.repo_head,
        manifest.environment.branch,
        manifest.environment.build_profile,
        manifest.environment.app_version,
        manifest.environment.protocol_version,
        manifest.config.profile.as_str(),
        manifest.config.auto_idle_throttle,
        manifest.config.event_buffer_capacity
    ));

    md.push_str("## 1. Session Timeline & Activity\n\n");
    md.push_str(&format!(
        "- Events parsed: **{}** across {} trace(s); spans: {}\n- State transitions: {} (genuine idle transitions: {})\n- Events by kind: `{}`\n- Outcomes: `{}`\n\n",
        session_summary["events_parsed"],
        session_summary["traces"],
        session_summary["spans"],
        session_summary["state_transitions"],
        session_summary["genuine_idle_transitions"],
        session_summary["events_by_kind"],
        session_summary["events_by_outcome"]
    ));

    md.push_str("## 2. Subsystem Activity\n\n| Subsystem | Events |\n|---|---|\n");
    if let Some(map) = session_summary["events_by_subsystem"].as_object() {
        for (k, v) in map {
            md.push_str(&format!("| `{k}` | {v} |\n"));
        }
    }
    md.push_str("\nCoverage status for all 44 regions is in `subsystem_registry.json`; partial coverage is explicitly marked there.\n\n");

    md.push_str("## 3. Pipeline Dependency Graph\n\n");
    if edges.is_empty() {
        md.push_str("No explicit causal edges (`parent_span_id`) were recorded in this session.\n\n");
    } else {
        md.push_str("| Source | Destination | Payload | Count | Failures | Avg | p50 | p95 | Max | Bytes | Queue delay avg |\n|---|---|---|---|---|---|---|---|---|---|---|\n");
        for e in edges {
            md.push_str(&format!(
                "| `{}::{}` | `{}::{}` | `{}` | {} | {} | {:.3}ms | {:.3}ms | {:.3}ms | {:.3}ms | {} | {} |\n",
                e.source_subsystem, e.source_op, e.destination_subsystem, e.destination_op,
                e.payload_type, e.count, e.failures,
                e.latency.mean_ns as f64 / 1e6, e.latency.p50_ns as f64 / 1e6,
                e.latency.p95_ns as f64 / 1e6, e.latency.max_ns as f64 / 1e6,
                e.transfer_bytes,
                e.avg_queue_delay_ns.map(|q| format!("{:.3}ms", q as f64 / 1e6)).unwrap_or_else(|| "-".to_string())
            ));
        }
        md.push_str("\nEdges derive from explicit `parent_span_id` links only (`inferred=false`).\n\n");
    }

    md.push_str("## 4. Latency Breakdown (top operations)\n\n| Subsystem | Operation | Samples | Mean | p50 | p95 | Max | Confidence |\n|---|---|---|---|---|---|---|---|\n");
    for entry in op_latency.iter().take(15) {
        let st: LatencyStat = serde_json::from_value(entry["latency"].clone()).unwrap_or_default();
        md.push_str(&format!(
            "| `{}` | `{}` | {} | {:.3}ms | {:.3}ms | {:.3}ms | {:.3}ms | {} |\n",
            entry["subsystem"].as_str().unwrap_or("-"),
            entry["op"].as_str().unwrap_or("-"),
            st.samples,
            st.mean_ns as f64 / 1e6,
            st.p50_ns as f64 / 1e6,
            st.p95_ns as f64 / 1e6,
            st.max_ns as f64 / 1e6,
            st.percentile_confidence
        ));
    }
    md.push_str("\nPercentiles with fewer than 20 samples are flagged `low_sample_count`; p99 is only reported at >= 20 samples.\n\n");

    md.push_str("## 5. Queue, Backpressure & Event Loss\n\n");
    md.push_str(&format!("```json\n{}\n```\n\n", serde_json::to_string_pretty(overhead).unwrap_or_default()));

    md.push_str("## 6. Memory Timeline\n\n");
    md.push_str(&format!("```json\n{}\n```\n\n", serde_json::to_string_pretty(memory).unwrap_or_default()));

    md.push_str("## 7. Cache Efficiency\n\n");
    md.push_str(&format!("```json\n{}\n```\n\n", serde_json::to_string_pretty(cache).unwrap_or_default()));

    md.push_str("## 8. CPU / GPU / Child Processes\n\n");
    md.push_str(&format!("```json\n{}\n```\n\n", serde_json::to_string_pretty(resources).unwrap_or_default()));

    md.push_str("## 9. Frame Delivery\n\n");
    md.push_str(&format!("```json\n{}\n```\n\n", serde_json::to_string_pretty(frame_delivery).unwrap_or_default()));

    md.push_str("## 10. Audio Synchronization\n\n");
    md.push_str(&format!("```json\n{}\n```\n\n", serde_json::to_string_pretty(audio_sync).unwrap_or_default()));

    md.push_str("## 11. Visual-State Discrepancies\n\n");
    md.push_str(&format!("```json\n{}\n```\n\n", serde_json::to_string_pretty(visual).unwrap_or_default()));

    md.push_str("## 12. Findings\n\n| ID | Class | Subsystem | Title | Confidence |\n|---|---|---|---|---|\n");
    for f in findings {
        md.push_str(&format!(
            "| {} | `{}` | {} | {} | {:.2} |\n",
            f.id,
            serde_json::to_value(f.class).ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default(),
            f.subsystem.as_deref().unwrap_or("-"),
            f.title,
            f.confidence
        ));
    }
    md.push_str("\n### Finding details\n\n");
    for f in findings {
        md.push_str(&format!(
            "- **{} [{}]** {} — {}\n  Evidence: `{}`\n",
            f.id,
            serde_json::to_value(f.class).ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default(),
            f.title,
            f.detail,
            f.evidence
        ));
    }

    md.push_str("\n## 13. Measurement Limitations\n\n");
    md.push_str("- Coverage is limited to implemented measurement points (see `subsystem_registry.json`); a named subsystem is not a claim of complete coverage.\n");
    md.push_str("- Controlled instrumentation-overhead comparison (enabled vs disabled) was not performed in this session.\n");
    md.push_str("- Cross-process clock correlation precision is bounded by the IPC round-trip used to take the clock anchor.\n");
    md.push_str("- Statistical anomalies are never promoted to CONFIRMED DEFECT without direct recorded error or pixel evidence.\n");
    md.push_str("- No runtime performance improvement or long-duration (4-hour) qualification is claimed by this report.\n");
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{NoopProbe, ResourceProbe, SessionConfig, SessionRecorder};
    use crate::schema::{ErrorClass, EventKind, Outcome};
    use crate::activity::MeasurementProfile;
    use std::sync::Arc;

    struct FixedProbe {
        samples: Vec<ResourceProbeSample>,
    }
    impl ResourceProbe for FixedProbe {
        fn sample(&self) -> ResourceProbeSample {
            self.samples
                .first()
                .cloned()
                .unwrap_or_default()
        }
    }

    #[test]
    fn latency_stat_percentiles_and_confidence() {
        let stat = latency_stat((1..=100).collect());
        assert_eq!(stat.samples, 100);
        assert_eq!(stat.p50_ns, 50);
        assert_eq!(stat.p95_ns, 95);
        assert_eq!(stat.p99_ns, Some(99));
        assert_eq!(stat.percentile_confidence, "ok");

        let low = latency_stat(vec![10, 20, 30]);
        assert_eq!(low.p99_ns, None);
        assert_eq!(low.percentile_confidence, "low_sample_count");
        let empty = latency_stat(vec![]);
        assert_eq!(empty.samples, 0);
        assert_eq!(empty.percentile_confidence, "no_samples");
    }

    #[test]
    fn analysis_builds_pipeline_graph_and_findings_from_traces() {
        let root = std::env::temp_dir().join(format!(
            "octavius-mds-analysis-{}-{}",
            std::process::id(),
            clock::mono_ns()
        ));
        let _ = fs::remove_dir_all(&root);
        let sample = ResourceProbeSample {
            wall_ms: clock::wall_ms(),
            mono_ms: clock::mono_ms(),
            process_rss_bytes: Some(200 * 1024 * 1024),
            process_private_bytes: Some(150 * 1024 * 1024),
            system_available_bytes: Some(900 * 1024 * 1024),
            oamr_total_bytes: 64 * 1024 * 1024,
            oamr_subsystems: BTreeMap::from([("matte_cache".to_string(), 8 * 1024 * 1024)]),
            pressure_tier: "Normal".to_string(),
            caches: vec![CacheSnapshot {
                name: "matte_cache".to_string(),
                retained_bytes: 8 * 1024 * 1024,
                peak_bytes: 8 * 1024 * 1024,
                capacity_bytes: 64 * 1024 * 1024,
                ..Default::default()
            }],
            ..Default::default()
        };
        let probe = Arc::new(FixedProbe { samples: vec![sample] });
        let recorder = SessionRecorder::start(
            SessionConfig {
                output_root: root.clone(),
                profile: MeasurementProfile::Active,
                ..Default::default()
            },
            probe,
        )
        .unwrap();

        // Explicit causal chain: frontend command -> ipc -> runtime -> renderer.
        let trace = recorder.alloc_trace_id();
        let s_cmd = recorder.alloc_span_id();
        let s_ipc = recorder.alloc_span_id();
        let s_rt = recorder.alloc_span_id();
        let s_rd = recorder.alloc_span_id();
        let t0 = clock::mono_ns();
        let cmd = recorder
            .new_event(EventKind::Command, Subsystem::FeBridge, "dispatchEditorCommand")
            .with_trace(trace, s_cmd, 0)
            .with_ids("preset:caption-1", "trace")
            .with_bytes(256, 0, 0)
            .finish_span(t0 + 1_000_000);
        recorder.record_event(cmd);
        let ipc = recorder
            .new_event(EventKind::Ipc, Subsystem::Ipc, "invoke:octavius_dispatch")
            .with_trace(trace, s_ipc, s_cmd)
            .with_bytes(256, 0, 0)
            .finish_span(t0 + 1_000_000 + 3_000_000);
        recorder.record_event(ipc);
        let rt = recorder
            .new_event(EventKind::Command, Subsystem::ShRuntime, "octavius_dispatch:UpdateDetails")
            .with_trace(trace, s_rt, s_ipc)
            .with_bytes(256, 0, 0)
            .with_ids("cmd:UpdateDetails", "rev:5")
            .finish_span(t0 + 1_000_000 + 3_000_000 + 4_000_000);
        recorder.record_event(rt);
        let rd = recorder
            .new_event(EventKind::Span, Subsystem::RdCpu, "render_text")
            .with_trace(trace, s_rd, s_rt)
            .with_frame(12, 1, 5, Some(480_000))
            .with_bytes(0, 4096, 8192)
            .finish_span(t0 + 1_000_000 + 3_000_000 + 4_000_000 + 20_000_000);
        recorder.record_event(rd);
        // Recorded render error -> CONFIRMED_DEFECT.
        let err = recorder
            .new_event(EventKind::Error, Subsystem::GpuExec, "upload_texture")
            .with_trace(trace, recorder.alloc_span_id(), s_rd)
            .with_outcome(Outcome::Error, ErrorClass::Gpu)
            .finish_span(t0 + 30_000_000);
        recorder.record_event(err);
        // Frame stage event for delivery report.
        let fs_ev = recorder
            .new_event(EventKind::FrameStage, Subsystem::ShDelivery, "delivery_take")
            .with_trace(trace, recorder.alloc_span_id(), s_rd)
            .with_frame(12, 1, 5, Some(480_000))
            .finish_span(t0 + 31_000_000);
        recorder.record_event(fs_ev);
        // Wait one collector tick so the resource sample is captured.
        let wait_start = std::time::Instant::now();
        while wait_start.elapsed() < std::time::Duration::from_millis(1_200) {
            if recorder.status()["counters"]["resource_samples"].as_u64().unwrap_or(0) >= 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let outcome = recorder.stop().unwrap();
        assert!(outcome.analysis_ok, "{:?}", outcome.analysis_error);

        let dir = PathBuf::from(&outcome.dir);
        let graph: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join("analysis/pipeline_graph.json")).unwrap())
                .unwrap();
        let edges = graph["edges"].as_array().unwrap();
        assert!(edges.len() >= 3, "expected causal edges, got {}", edges.len());
        let edge_pairs: Vec<(String, String)> = edges
            .iter()
            .map(|e| {
                (
                    e["source_subsystem"].as_str().unwrap_or("").to_string(),
                    e["destination_subsystem"].as_str().unwrap_or("").to_string(),
                )
            })
            .collect();
        assert!(edge_pairs.contains(&("fe-bridge".to_string(), "ipc".to_string())));
        assert!(edge_pairs.contains(&("ipc".to_string(), "sh-runtime".to_string())));
        assert!(edge_pairs.contains(&("sh-runtime".to_string(), "rd-cpu".to_string())));
        assert!(edges.iter().all(|e| e["inferred"] == false));

        let findings_doc: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(dir.join("analysis/subsystem_findings.json")).unwrap(),
        )
        .unwrap();
        let classes: Vec<String> = findings_doc["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["class"].as_str().unwrap_or("").to_string())
            .collect();
        assert!(classes.contains(&"CONFIRMED_DEFECT".to_string()), "classes={classes:?}");
        assert!(classes.iter().any(|c| c == "UNVERIFIED" || c == "MEASURED_BOTTLENECK" || c == "POTENTIAL_ISSUE"));

        let memory: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(dir.join("analysis/memory_analysis.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(memory["oamr_total_bytes"]["current"], 64 * 1024 * 1024);
        let cache_doc: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(dir.join("analysis/cache_analysis.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(cache_doc["caches"]["matte_cache"]["capacity_bytes"], 64 * 1024 * 1024);

        let report = fs::read_to_string(dir.join("reports/MASTER_SESSION_REPORT.md")).unwrap();
        assert!(report.contains("Master Session Report"));
        assert!(report.contains("Pipeline Dependency Graph"));
        assert!(report.contains("Measurement Limitations"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn analysis_handles_missing_metrics_and_unfinalized_manifest() {
        let root = std::env::temp_dir().join(format!(
            "octavius-mds-unfinalized-{}-{}",
            std::process::id(),
            clock::mono_ns()
        ));
        let _ = fs::remove_dir_all(&root);
        let recorder = SessionRecorder::start(
            SessionConfig {
                output_root: root.clone(),
                ..Default::default()
            },
            Arc::new(NoopProbe),
        )
        .unwrap();
        let dir = recorder.dir().to_path_buf();
        // Stop cleanly, then simulate a crashed session by reverting the
        // manifest to `recording` without stop time/counters.
        let outcome = recorder.stop().expect("stop");
        let manifest_path = dir.join("session_manifest.json");
        let mut manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
        manifest["status"] = serde_json::json!("recording");
        manifest["stopped_at_ms"] = serde_json::Value::Null;
        write_json_atomic(&manifest_path, &manifest).unwrap();
        let report = analyze_session_dir(&dir).expect("unfinalized dir must analyze");
        assert!(outcome.analysis_ok);
        assert!(report.events_parsed == 0);
        assert!(Path::new(&report.report_path).is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
