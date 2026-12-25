## 7. Normal Behaviour

1. **Session duration 29.872s** — reasonable for automatic diagnostic capture from app launch to graceful close.

2. **3 events emitted, 5 events written** — `dispatch:SET_FONTS` (1 sample), two `activity_transition` events, `frame_stream_send`, `frame_stream_ack` — consistent with minimal activity during this session run.

3. **No overflow events or write errors** — `events_dropped=0`, `overflow_events=0`, `write_errors=0`. Data integrity preserved throughout collector operation.

4. **GPU constants expected for static hardware** — `gpu_dedicated_bytes=134217728` (128 MiB) and `gpu_shared_bytes=4209512448` (~3.92 GiB) constant across all samples, reflecting fixed adapter configuration.

5. **RSS/private bytes baseline with gradual increase** — baseline RSS 169680896 → current 188346368, peak 189259776; private baseline 121303040 → current 145219584, peak 170688512. Normal memory growth during session.

6. **Available RAM 2438725632 → 1985150976** — ~1.8 GiB decrease during session, within expected bounds for 8 GiB RAM machine.

7. **Clock anchors consistent** — `wall_clock_ms=1798151539600` anchored at session start; `mds_monotonic_ms=22` at session start.

8. **Protocol version 1.0, scenario octavius-studio-auto** — correct protocol and scenario identification.

9. **Graceful shutdown via `CloseMainWindow()`** — log showed `[shutdown_diag] phase=run_event_exit pid=30604 tid=ThreadId(1)`; background BAT job completed cleanly.

10. **8 logical CPUs, total RAM 8419024896, available RAM 2439176192** — correct system information reflected in session environment.

**Evidence**: Session manifest, environment, metrics samples, trace files

---
## 8. Missing Instrumentation Gaps (Priority Order)

### Highest Value Gaps:

1. **`parent_span_id` field in events** — Highest value. Enables causal pipeline graph, latency stats across frames, backpressure analysis, audio sync, visual records. Without it, pipeline_graph is empty and no causal relationships can be inferred. *Implementation*: Add `parent_span_id` propagation at each hook site (ring publish → delivery take → reader decode → frame stream send/ack).

2. **`duration_ns` in frame_stage events** — `frame_stream_send`/`ack` detail needs `duration_ns` for latency computation and backpressure analysis. Currently send has `copy_us`/`send_us` but no `duration_ns`; ack has none. *Implementation*: Add `duration_ns` computation as `send_us - copy_us` or explicit measurement at send/ack boundary.

3. **Frame identity in `frame_stream_ack`** — Needs `frame_index`, `revision`, `generation` fields for correlation with send events and enable frame-path latency tracking. *Implementation*: Propagate frame identity from `send_rgba_sequenced` through inflight state into ack event detail.

4. **Actual used VRAM reporting** — `gpu_dedicated_bytes` should reflect used VRAM, not adapter capacity; or add `used_vram_bytes` to top-level `ResourceProbeSample` (currently only in `extra.gpu_used_vram_bytes`). *Implementation*: Either re-map `gpu_dedicated_bytes` from usage data or add dedicated field.

5. **`admission_rejections` tracking** — Replace hardcoded 0 with actual rejection counter from renderer/present pipeline. *Implementation*: Add rejection count at presentation boundary.

6. **`system_commit_bytes` vs `system_commit_available_bytes` clarification** — Fix mapping or add both fields clearly distinguished. *Implementation*: Keep `system_commit_bytes` as actual committed bytes, add `system_commit_available_bytes` as separate field (already partially present).

7. **`private_bytes` via correct `GetProcessMemoryInfo` size** — Fix `preview_perf.rs` `read_memory_counters` to use `size_of::<PROCESS_MEMORY_COUNTERS_EX>()` instead of `size_of::<PROCESS_MEMORY_COUNTERS>()`. *Implementation*: Change one function parameter in `preview_perf.rs`.

8. **Audio timing events** — Need A/V drift calculations and sync events beyond `audio_event_count`. *Implementation*: Add A/V sync event emission at decode/present boundary with timestamps.

9. **Visual state recording** — Enable `record_visual_state` and frontend event generation for interactive sessions. *Implementation*: Verify frontend MDS client activation and visual state capture path.

10. **Queue/backpressure metrics** — Add depth/backpressure/frame-latency counters at ring/delivery/reader boundaries. *Implementation*: Add queue depth tracking at each pipeline stage.

### Implementation Priority:

| Priority | Gap | Effort | Impact |
|----------|-----|--------|--------|
| P0 | `parent_span_id` in events | Medium (propagation through hooks) | Enables all causal analysis |
| P0 | `duration_ns` in frame events | Low (timing diff) | Enables latency/backpressure |
| P0 | Frame identity in ack | Medium (state propagation) | Enables frame-path analysis |
| P1 | Used VRAM reporting | Low (field rename) | Fixes misleading GPU metric |
| P1 | Admission rejections | Low (add counter) | Fixes hardcoded 0 |
| P1 | system_commit_bytesclarity | Low (reorganize) | Fixes misinterpretation |
| P2 | Private bytes fix | Trivial (1 size change) | Fixes all private_bytes=0 |
| P2 | Audio timing events | High (new event type) | A/V sync diagnosis |
| P2 | Visual state recording | Medium (frontend + Rust) | Enables visual mismatches |
| P3 | Queue/backpressure metrics | High (new counters) | Backpressure analysis |