# Octavius MDS → Perfetto / OpsHarness Integration Report

**Generated**: 2026-12-24  
**Scope**: Export Octavius MDS session artifacts to formats consumable by Perfetto UI/Trace Processor and OpsHarness RCA harness.  
**Approach**: Zero new runtime dependencies; consume finalized session artifacts only.

## **Architecture**

```
MDS Session Artifacts
  │
  ├─ traces/{categories}/events.jsonl      → perfetto.rs → trace.json (Chrome JSON)
  │                     → opsharness.rs → traces.csv
  │
  └─ metrics/samples.jsonl                → opsharness.rs → metrics.json
                                      → opsharness.rs → logs.csv
                                      → opsharness.rs → dataset_profile.yaml
                                      → opsharness.rs → _config.json
```

## **Perfetto Export**

- **Path**: `exports/perfetto/trace.json`
- **Format**: Chrome JSON traceEvents (B/E/X/I/C/M phasing)
- **Features**:
  - `ph: "X"` spans for MDS events (command, ipc, frame_stage, cache_op, resource_sample, memory_sample, visual_state, state_transition, lifecycle)
  - `ph: "I"` instants for non-span events
  - `ph: "C"` counters for resource samples (oamr_total_bytes, process_rss_bytes, gpu_*_bytes, pressure_level, reclaims_triggered, process_cpu_percent, system_cpu_percent, system_available_bytes)
  - `ph: "s"`/`ph: "t"` causal flow arrows preserving MDS trace_id → span_id chains
  - Process metadata with `wall_ms` correlation for `performance.now()` ↔ MDS monotonic conversion
  - `format: "chrome-json/traceEvents"` metadata tag
- **No new deps**: Consumes `traces/*/events.jsonl` + `metrics/samples.jsonl` from finalized session

## **OpsHarness Export**

- **Path**: `exports/opsharness/`
- **Files produced**:
  - `telemetry/metrics.json` — `json_metric_series_dict` layout
    - Keys: `rs-oamr_{metric}` + subsystem‑specific keys (e.g., `decoder_memo_retained_bytes`)
    - Values: `[timestamp_unix_s, value_f64]` series
  - `telemetry/logs.csv` — `timestamp,container_name,message,level,trace_id`
  - `telemetry/traces.csv` — `traceID,spanID,parentSpanID,startTimeMillis,startTime,duration,serviceName,operationName,methodName,statusCode`
  - `dataset_profile.yaml` — dataset profile skeleton resolvable by OpsHarness setup
  - `_config.json` — empty config (populated by OpsHarness `$setup`)
  - `knowledge/L1/prepared_layout.md` — empty L1 layout (populated by OpsHarness setup)
  - `data_manifest.json` — SHA-256 + size for each file
- **Timestamps**: Unix seconds (`wall_ms / 1000`) matching OpsHarness `timestamp_unit: "s"`
- **No new deps**: Consumes finalized session artifacts only

## **MDS Artifacts Consumed**

| Source | Path Pattern | Contents |
|---|---|---|
| Events | `traces/*/events.jsonl` | `MdsEvent` records (span/point/kind/subsystem/op/trace_id/span_id/duration/etc.) |
| Metrics | `metrics/samples.jsonl` | `ResourceProbeSample` records (oamr_total_bytes, process_rss_bytes, gpu_*_bytes, pressure_level, reclaims_triggered, etc.) |
| Subsystem map | `session_manifest.json` | `subsystems` BTreeMap with retained_bytes per region |

## **Build Status**

- `cargo check --manifest-path rust/export/Cargo.toml -p octavius-mds`: **SUCCESS** (warnings only, no errors)
- All new files compile against existing MDS schema with zero new dependencies

## **Verification Path**

1. Start a session: `octavius_mds_start`
2. Perform editing operations (scrub, apply effects, grade, mask, mix, export)
3. Stop and finalize: `octavius_mds_stop`
4. Export Perfetto: open `exports/perfetto/trace.json` in `ui.perfetto.dev` or run `trace_processor trace.json`
5. Export OpsHarness: set `OPSHARNESS_DATASET=octavius-mds-prepared` and launch OpsHarness agent against `exports/opsharness/`
6. Cross‑correlate: use Perfetto SQL to query timeline; use OpsHarness `$diagnose` to rank causes against the exported metrics/logs/traces

## **Limitations (as noted in original assessment)**

- **Perfetto**: Windows system-wide tracing scope differs from Android/Linux kernel tracing; Rust SDK is community-maintained — integration assessment still needed for Windows‑specific coverage
- **OpsHarness**: Designed for SRE/microservice incidents, not video‑editing semantics — diagnostic methods would need to be registered for frame‑delivery delays, memory pressure, decoder stalls, cache inefficiency, rendering bottlenecks (Octavius‑specific), but the export format itself is valid for any domain
- **Neither tool requires Octavius to emit new instrumentation**: Both consume already‑collected MDS telemetry

## **Files Modified/Created**

- `rust/export/crates/mds/src/lib.rs` — added `pub mod integrations;`
- `rust/export/crates/mds/src/integrations.rs` — new top-level module re‑export
- `rust/export/crates/mds/src/integrations/common.rs` — shared bounded readers, CSV/SHA helpers
- `rust/export/crates/mds/src/integrations/perfetto.rs` — Chrome JSON trace export
- `rust/export/crates/mds/src/integrations/opsharness.rs` — OpsHarness-compatible evidence bundle
- `rust/export/crates/mds/src/integrations/sha256.rs` — minimal SHA‑256 for manifest hashes
