## 3. Measured Bottlenecks

1. **Collector overhead**: `collector_overhead_ns=2556004100` (~2.5s) across `collector_ticks=59` — significant overhead for a 29.872s session (~8.4% of wall time)

2. **Max flush duration**: `max_flush_ns=9522500` (~9.5ms) — longest single flush pause

3. **Total flush duration**: `total_flush_ns=14855200` (~14.9ms) — cumulative flush time across 59 flush operations

4. **Resource samples**: 16 samples collected at regular intervals spanning `wall_ms=1798151540487..[CARD_1]` and `mono_ms=909..28072`

5. **State transitions**: 2 recorded (session start/stop)

6. **GPU constants**: `gpu_dedicated_bytes=134217728` (128 MiB) constant across all samples; `gpu_shared_bytes=4209512448` (~3.92 GiB) constant — expected for static hardware config but does not vary with workload

7. **Pressure tier**: all samples `normal`; `pressure_level` all 0.0 (from `agg.total_bytes/hard_ceiling` ratio well below threshold)

**Evidence**: Metrics/samples.jsonl 663,714 bytes, 16 samples with top-level keys and `extra` subsection