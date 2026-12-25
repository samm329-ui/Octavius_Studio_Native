## 5. Potential Issues

1. **`process_cpu_percent`/`system_cpu_percent` absent first sample** — top-level keys absent in first metrics sample; present in subsequent 15 samples.

2. **`gpu_engines` dict bloat** — contains hundreds of per-PID/per-LUID/per-engine utilization strings across many processes; inflates 16 samples to 663KB. Redundant with `extra.processes` detail.

3. **`extra.processes` repeats process details** — duplicate information with `caches`/`extra.frame_cache`, inflating payload.

4. **`caches` and `extra.frame_cache` duplicate same frame-cache list** — `frame_cache_snapshot()` supplies `retained_bytes`/`note`; `extra.frame_cache` in `extra` section repeats same data.

5. **`admission_rejections` hardcoded 0** — no actual rejection counting; every session reports 0 regardless of actual admissions.

6. **No queue/backpressure/frame-latency computations** — analysis pipeline has no depth/backpressure/frame-latency metrics. `frame_stream_send`/`ack` timings (`copy_us`/`send_us`) are captured but not consumed by analysis.

7. **`visual_mismatches.visual_records=0`** — no visual state comparison data recorded; `capture_visual_state=true` config flag present but no visual records produced in this session.

8. **`frame_path_latency` skips point events** — analysis only reports latency stats for events with `duration_ns`; point events without duration are excluded from latency stats.

9. **`Outcome::Error` overpromotion** — `ConfirmedDefect` can be assigned for any `Error` outcome without requiring direct error evidence or pixel mismatch.

10. **`system_commit_bytes` field semantics unclear** — mapped from available commit; no dedicated field for actual committed bytes. Users may misinterpret as committed usage when it's available commit.

**Evidence**: Metrics/samples.jsonl structure; analysis.rs finding logic; session artifact inspection