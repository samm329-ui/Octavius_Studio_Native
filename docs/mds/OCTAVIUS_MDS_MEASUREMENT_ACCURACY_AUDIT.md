# OCTAVIUS MDS — Measurement Accuracy Audit

**Purpose:** for every measurement the implementation actually produces, state what it measures, where, on which clock, in which units, where its boundaries are, whether it is observed or estimated, whether it can be lost or double-counted, and whether its name is honest. Evidence is source-level (`file:line`); see `OCTAVIUS_MDS_FINAL_AUDIT.md` for the defect list referenced here as D1–D13.

---

## 1. Clock domains and timestamp comparability

| Domain | Source | Clock | Notes |
|---|---|---|---|
| Rust core / shell | `clock::mono_ns()` / `mono_ms()` (`clock.rs`) | `Instant` since process-local `OnceLock` base | Monotonic, nanoseconds. `mono_ms` is `mono_ns / 1_000_000`. Not comparable across processes. |
| Rust wall time | `clock::wall_ms()` | System wall clock | Used for manifest start/stop, event `wall_ms` fallback, `format_utc_ms`; subject to wall-clock adjustment. |
| Frontend | `performance.now()` (`mds-client.ts:146–150`, `native-invoke.ts:38–40`) | WebView performance timeline | Converted to MDS mono by adding `monoOffsetNs` captured once at `syncClock()` (`mds-client.ts:216–233`): `offset = mds_mono_ns - perfMid`, where `perfMid` is the midpoint of the `octavius_mds_clock_sync` round trip. |
| Cross-process comparability | Anchor round-trip | `clock_anchor_extra` holds `mds_clock_anchor` and `protocol_clock_anchor` | Precision bounded by half the IPC round trip at anchor time (one-shot). No periodic re-sync; drift between WebView `performance.now()` and Rust `Instant` over a long session is not measured or corrected. `clockSynced` is a boolean; no uncertainty value is stored per event. |

**Consequences for comparability**

- Frontend spans and Rust spans can be placed on one timeline, but ordering of two events less than roughly the anchor round-trip apart (typically single-digit ms) is not reliable.
- `duration_ns` is computed **within** one clock domain (frontend: `endPerfNs - startPerfNs`; Rust: `end - start` from `mono_ns`), so durations do not depend on anchor accuracy.
- `wall_ms` on frontend events uses `Date.now()` (epoch ms) while Rust events use `clock::wall_ms()`; both are wall clock and can disagree by clock granularity/adjustment.
- Frontend events emitted before the first clock sync (e.g. `pendingFirstInteraction` built while inactive) carry raw `performance.now()`-based `startPerfNs` and are serialized after sync with the offset applied — consistent, because the perf timebase is unchanged. If sync fails, `monoOffsetNs` stays 0 and frontend timestamps are **not** in the Rust mono domain; the code does not mark events as unsynchronized (`clockSynced` is not written into events).

---

## 2. Measurement-by-measurement table

Columns: **Name** (event/field) · **Actual quantity** · **Where measured** · **Units** · **Observed/Estimated** · **Boundary** · **Loss / double-count risk** · **Name honest?**

### 2.1 Session and activity

| Name | Actual quantity | Where | Units | Type | Boundary | Risks | Honest? |
|---|---|---|---|---|---|---|---|
| `started_at_ms` / `stopped_at_ms` | Wall-clock epoch ms at start/finalize | `session.rs:485, 930` | ms (epoch) | Observed | Session lifetime | Duration computed from wall clock (`analysis.rs:919–922`), so wall-clock adjustment can skew duration | Yes |
| `duration_ms` (session) | `stopped_at_ms - started_at_ms` | `analysis.rs:919–922` | ms | Observed | Wall-clock difference | Not monotonic; clock changes affect it | Mostly (labelled duration) |
| `StateTransition` event | Idle/active state change of the measurement controller | `session.rs:1042–1063` from `activity.poll` | event at `wall_ms` | Observed | State change detected at collector poll (50–500 ms granularity) | Transition timestamp is the poll time, not the exact threshold-crossing time; up to one poll interval late. Recorded directly to pending batch, not dropped by queue | Yes; `reason` strings are accurate (`deep_window_active`, `deep_window_expired`, `meaningful_input_within_hysteresis`, `runtime_work_active`, `no_input_and_no_runtime_work`) |
| `activity.*` in status/snapshot | Snapshot of computed state at call time | `activity.rs` `compute_snapshot` | JSON | Observed | Call instant | — | Yes |
| `note_interaction` / `note_pointer_move` / `note_runtime_activity` | Update activity stamps | `mds.rs:564–578`; `commands/mds.rs:187–226` | mono ms | Observed | IPC arrival time of interaction (not DOM event time) | Interaction timestamp on backend is IPC arrival; frontend `user_interaction` event carries perf-based time. Pointer moves never extend interaction; throttled to 1/s on frontend | Yes |

### 2.2 Latency / span measurements

| Name | Actual quantity | Where | Units | Type | Boundary | Risks | Honest? |
|---|---|---|---|---|---|---|---|
| Rust `SpanGuard` `duration_ns` | Elapsed wall time between `begin_span` (or guard construction) and `finish`/`Drop` on the calling thread | `mds.rs:458–467, 481–509`; `clock::mono_ns` | ns (monotonic) | Observed | Function/operation body on that thread; excludes queueing before the handler starts, scheduling delay before `begin_span`, and any work after finish | `Drop` path records `Outcome::Unknown` so unfinished spans are visible, not lost; duration includes lock waits inside the body, so a lock wait is indistinguishable from compute | **Partly:** labelled by `op` (e.g. `octavius_dispatch`), but includes everything inside the function (locks, I/O, child work) |
| Frontend `span`/`ipc` `duration_ns` | `performance.now()` difference between start and promise resolution | `mds-client.ts:409–465, 634–664, 335–341` | ns | Observed (browser clock) | Frontend call site to promise settlement; for `ipc` includes argument serialization, IPC transit, Rust command execution, response deserialization | `ipc` overlaps backend command span (D8); event is enqueued only at completion; if queue overflows the oldest event (possibly this one) is dropped | **Partly:** `op` is command name under subsystem `ipc`; duration is round trip, not IPC transit |
| `mdsTrackIpc` `payload_bytes` | Recursive size estimate of arguments | `mds-client.ts:599–632` | bytes (approx) | **Estimated** | Walks up to 5000 nodes / 1 MB budget; strings counted as 2 bytes/char; arrays >200 counted as `len*8` plus first/last | Not serialized size; typed arrays counted exactly; underestimates for large arrays, overestimates for ASCII strings; labelled `payload_bytes` without "estimated" | **No** — reads as exact bytes; it is an estimate |
| `latency_stat` (`samples`, `mean_ns`, `p50_ns`, `p95_ns`, `p99_ns`, `max_ns`) | Aggregates over events that have `duration_ns` only | `analysis.rs:378–401` (collection), `latency_stat` | ns | Derived from observed | Only events with `duration_ns` (spans/commands/ipc); point/frame-stage events without duration are excluded | `p99_ns` is `None` below 20 samples; `percentile_confidence` = `ok` / `low_sample_count` / `no_samples`; findings require >= 5 samples, confidence 0.55 below 20, 0.8 at/above 20 | Yes; uncertainty flags are present |
| `queue_delay_ns` | Intended: time waiting in a queue | Schema field only | ns | **Never produced** | No producer in crate, shell or frontend (grep) | Pipeline edge `avg_queue_delay_ns` always `None` / `-` | **No** — field/column exists but no data; readers may assume it is measured and zero/absent for another reason |
| `copy_us` / `send_us` in `frame_stream_send` | `copy_us`: elapsed time to append pixel bytes to the ORPV message; `send_us`: elapsed time of `channel.send(...)` | `frame_stream.rs:584–591` (measured outside MDS, passed to hook) | µs | Observed (source code comment says "MEASUREMENT ONLY") | Copy of full frame into message; channel send call. `channel.send` returning `Ok` means the frame was **submitted** to the channel/transport, not delivered, not rendered, not presented | Stored only in the free-text `detail` string (`mds.rs:671–674`), not structured fields, so analysis cannot aggregate them; `wire_bytes` is exact message length | **Mostly:** `send_us` is send-call time, not IPC delivery; not labelled as such in report |

### 2.3 Frame-path events (identity, stage, outcome)

| Name | Actual quantity | Where | Units | Type | Boundary | Risks | Honest? |
|---|---|---|---|---|---|---|---|
| `ring_publish` | PreviewRing accepted a frame | `preview_pipeline/ring.rs:687` -> `mds.rs:590–612` | frame_stage at `wall_ms` | Observed | Inside ring publish, after acceptance | No trace/parent; no duration; `pts_us` from descriptor timestamp; `detail` includes `pixel_source` | Yes (stage name is precise) |
| `delivery_take` | Delivery worker removed a frame from the ring | `preview_loop/delivery.rs:258` -> `mds.rs:615–640` | frame_stage | Observed | At take | `coalesced` count in `detail` string; no duration; no trace/parent; no `pts` gap info | Yes |
| `frame_stream_send` | FrameStream attempted to send a frame | `frame_stream.rs:606` -> `mds.rs:643–677` | frame_stage | Observed | After `channel.send` returned; outcome `ok` = send returned `Ok`, `error` = channel rejected / stream dead | Submission, **not** delivery or presentation; no trace/parent; `sequence` in `input_id` string | **Name could mislead:** "send ok" does not mean received or shown |
| `frame_stream_ack` | Frontend acknowledged / fetch-confirmed up to `sequence` | `frame_stream.rs:350` -> `mds.rs:680–692` | point | Observed | Ack receipt in shell | No frame identity fields; `seq`, `released`, `remaining` only in detail string; cannot be joined to a specific frame's index/generation/revision without parsing text | **Partly:** ack is receipt, not render |
| `reader_decode` | Reader decoded a cached preview frame | `preview_render/reader.rs:518–525` -> `mds.rs:695–717` | frame_stage | Observed stage; `decode_us` measured in reader before hook (actual boundary inside reader's decode call not audited line-by-line) | After decode, before queue push? (hook is called after `queue.push_back`, line 505–517) | `pts_us = None`; `decode_us` and `queue_len` in strings; bytes passed as both payload and output (`with_bytes(bytes, 0, bytes)`), so input+output byte sums double-count the same frame | **Partly** |
| `reader_decode_error` | Cached-segment decode failure (serving live instead) | `reader.rs:530` -> `mds.rs:720–733` | error event | Observed | Error branch | No frame/generation/revision identity; no timestamp beyond event time | Yes |
| `reader_publish` | Reader published a cached frame to PreviewRing | `reader.rs:341` -> `mds.rs:736–757` | frame_stage | Observed | Publish call | No PTS; `decode_us`/`bytes` in detail string; frame index as identity | Yes |
| Frame index regressions | Count of `frame_index < previous frame_index` across frame-stage events in file order | `analysis.rs:412–421` | count | Derived | Global sequence across all frame-stage events | Not a drop/dup/reorder measurement; note explicitly says loop wrap/seeks move indices backward legitimately. File order is collector write order, not necessarily event timestamp order | Yes (honest note), but low diagnostic value |
| Dropped / duplicated / stale / reordered frames | **Not measured** | — | — | — | — | Only `coalesced` count and non-OK outcomes exist; no per-frame drop events, no presentation feedback | Absent |

### 2.4 Visual-state measurements

| Name | Actual quantity | Where | Units | Type | Boundary | Risks | Honest? |
|---|---|---|---|---|---|---|---|
| Geometry (`x,y,width,height,transformed_bounds,overflow,clipping_bounds`) | Layout box of one element at capture time | `mds-visual.ts:388–400` | CSS px (rounded to 0.01) | Observed (DOM) | Viewport-relative `getBoundingClientRect`; clipping bounds from ancestor overflow | Reflects layout, not painted output; devicePixelRatio not applied | Yes |
| Style (`foreground_color, background_color, background_opacity, opacity, border, shadow, blur, blend_mode, visibility, transform, z_index, clip_path`) | Computed CSS values | `mds-visual.ts:389, 402–419` | CSS strings / numbers | Observed | Computed style at capture | `background_opacity` parsed from CSS alpha (not element opacity × colour alpha); rounded/float compare with 0.02 tolerance | Mostly |
| Text (`content_hash, font_family, font_size, line_count, clipped, overflow, render_path`) | Hash of text content and layout metadata | `mds-visual.ts:211+`; `fnv1aHex` | hash/strings | Observed (DOM) | Text content hash is not a layout proof; `render_path` is "canvas" if element or descendant is canvas, else "dom" | `render_path` is inferred from DOM presence, not from actual render path | **Partly** |
| Pixel evidence (`mean_rgba, min_alpha, max_alpha, non_transparent_ratio, semi_transparent_ratio, opaque_ratio, background_detected, sampling_stride`) | Statistics of RGBA pixels in a region of a **2D canvas** via `getImageData` | `mds-visual.ts:279–374`; `visual.rs` `analyze_rgba_region` | 0–255 RGBA / ratios | Observed (canvas backing store) | Region clamped to canvas; stride subsampling; max 65,536 samples; alpha thresholds 8 / 248; background ratio 0.05 | Only when element is an `HTMLCanvasElement` with 2D context; WebGL/WebGPU canvas returns no evidence (caught → null); canvas pixels are the app's own 2D drawing, not the composited screen; no dpr scaling | Yes (source tags `pixel_evidence`) |
| `compare_expected` differences | Field-by-field differences vs `expected` | `visual.rs:500–655` | structured | Derived | Only fields present in `expected`; colour compare is normalised string compare (not numeric colour space) | A colour expressed differently (e.g. `#fff` vs `rgb(255,255,255)`) could be flagged; alpha threshold 0.02 | Yes; each difference carries `source` (`dom_computed_style`, `text_layout`, `pixel_evidence`) and confidence |
| `VisualMismatch` | Merged mismatches for report | `visual.rs:659–694` | structured | Derived | Pixel or style background differences | `evaluate_visual_record` is called on the **shell command thread** before queueing (`mds.rs:801–815`) — not a media thread; capture itself happens in the renderer's click handler on the frontend | Yes |

### 2.5 Resource and memory measurements

| Name | Actual quantity | Where | Units | Type | Boundary | Risks | Honest? |
|---|---|---|---|---|---|---|---|
| `process_rss_bytes` | Process working set | `mds.rs:240` from `resource_telemetry::capture_fresh()` | bytes | Observed (OS) | Current process at sample time | No breakdown by subsystem; includes caches/queues | Yes |
| `process_private_bytes` | Process private bytes | `mds.rs:241` | bytes | Observed | Current process | — | Yes |
| `process_cpu_percent` | `process_percent_per_core` | `mds.rs:242` | % per core | Observed | Sampling interval of existing telemetry (not specified in MDS) | Different normalisation from `system_cpu_percent`; sample carries no unit tag; interval not recorded in sample | **Partly** |
| `system_cpu_percent` | Normalised system CPU (fallback per-core) | `mds.rs:255–258` | % | Observed | Existing telemetry | Fallback may change normalisation basis without marking which was used | **Partly** |
| `system_available_bytes` | Available physical RAM | `mds.rs:243–249` | bytes | Observed | System | — | Yes |
| `system_commit_bytes` | **Available** commit charge (`system_commit_available_bytes`) | `mds.rs:250–254` | bytes | Observed | System | **Misleading name:** reads like total/used commit; it is available commit | **No** |
| `gpu_engines` | Per-engine utilisation % keyed `instance:class` | `mds.rs:212–220` | % | Observed (OS counter) | Adapter engines | Engine key format; no process attribution; availability depends on OS counters | Yes |
| `gpu_dedicated_bytes` / `gpu_shared_bytes` | Adapter dedicated / shared memory totals | `mds.rs:260–273` | bytes | Observed | Adapter capacity/report | **Not per-process usage**; name does not say so | **Partly** |
| `gpu_used_vram_bytes`, `gpu_vram_budget_bytes` | System-wide used VRAM / budget from `preview_perf` telemetry | `mds.rs:291–292` in `extra` | bytes | Observed/estimate per OS API | System-wide | Placed in `extra`; report prints raw | Partly (not labelled estimate in report) |
| `oamr_total_bytes` | Sum of OAMR accounted bytes | `mds.rs:274` from `global_resource_snapshot()` | bytes | Observed (accounting) | OAMR accounting domain | Accounting may be conservative/estimated by OAMR itself; only total | Yes |
| `oamr_subsystems` (14 keys) | Per-category OAMR bytes (`decoder_memo`, `gpu_texture_pool`, `gpu_held_media`, `frame_cache`, `audio_session`, `readback_ring`, `preview_ring`, `temporal_frame_cache`, `decoded_audio_cache`, `matte_cache`, `reader_queue`, `frame_stream_inflight`, `preview_tap`, `delivery_held_frame`) | `mds.rs:191–210` | bytes | Observed (accounting) | Aggregate per category across instances | Zero values omitted (`if bytes > 0`), so absence means zero or not tracked; no per-instance breakdown; no capacity/reclaimable/exempt breakdown | Mostly |
| `pressure_tier`, `pressure_level`, `reclaims_triggered` | OAMR pressure state and reclaim count | `mds.rs:234–235, 276–278` | tier / 0–1 / count | Observed (derived) | OAMR | `pressure_level = total/hard_ceiling` clamped | Yes |
| `admission_rejections` | Hard-coded `0` | `mds.rs:279` | count | **Placeholder** | — | Always zero regardless of actual behaviour | **No** |
| `caches` (`frame_cache`) | Retained bytes + free-text note (`frames`, `frame_capacity`, `revision`) | `mds.rs:112–132` | bytes | Observed | One cache only | `capacity_bytes = 0`; no hit/miss/eviction/insertion; `note` is a formatted string, not structured | **Partly** |
| `child_processes` | PIDs, names, working set from existing telemetry | `mds.rs:222–232` | bytes | Observed | System telemetry children | `role: None`, `cpu_percent: None`; no dev-tool attribution | Partly |
| `pressure_events_total`, `bytes_reclaimed_total`, `system_headroom`, ceilings | Pass-through in `extra` | `mds.rs:282–296` | mixed | Observed | OAMR | Not analysed into findings except tier string | Yes |

### 2.6 Counters and loss

| Name | Actual quantity | Where | Risks | Honest? |
|---|---|---|---|---|
| `events_emitted` / `events_dropped` / `overflow_events` / `lock_contention_drops` / `dropped_bytes` | Queue push attempts/outcomes | `buffer.rs` | `analysis.rs:709` uses `max(events_dropped, overflow_events)` as total dropped to avoid double counting — good. Frontend drops, visual-queue overflow and pause-time clearing are **not** included (D3) | Partly: "events_dropped" is backend queue only; report does not say so |
| `filtered_by_profile` | Events rejected by Baseline/Active retention | `session.rs:640–642` | Not a loss; reported separately | Yes |
| `write_errors` | Event/metric/visual write failures counted by collector | `session.rs:1077–1080, 1102–1110, 1134–1138, 1146–1149` | Does **not** include `flush_all()` failures or metrics `f.flush()` failures; not a per-interval delta | **Partly** |
| `bytes_written` / `events_written` | Bytes/lines accepted by `write_event` | `session.rs:1072–1076` | Bytes = serialized line length + 1; does not include bytes still in BufWriter at time of read | Yes as "written to writer" |
| `collector_ticks`, `flush_count`, `total_flush_ns`, `max_flush_ns` | Collector loop iterations and `BufWriter::flush()` durations | `session.rs:1156–1170` | `flush_count` increments even when `flush_all()` fails (D1); `total_flush_ns` includes failed flush time | Partly |
| `collector_overhead_ns` | Sum of `sample_start.elapsed()` **plus** full `tick_ns` | `session.rs:1152, 1168–1169` | **Double-counts probe sampling** (D2); excludes time blocked in `wait_timeout` (correct) | **No** — inflated upper bound |
| `collector_overhead_ratio_of_wall` | `collector_overhead_ns / session_duration_wall` | `analysis.rs:934–936` | Inherits D2; session duration from wall clock | **No** (upper bound) |
| Frontend `droppedCount`, `flushFailureCount`, `sentCount` | Frontend queue/backoff statistics | `mds-client.ts:162–166, 196–214` | **Never sent to backend or persisted**; no consumer of `mdsClientStats()` in production | Not available in reports |

---

## 3. What is explicitly *not* measured (and must not be inferred)

| Category | Status | Where the gap is visible |
|---|---|---|
| Queue residence time / lock wait / scheduling delay | Not separated from span duration; `queue_delay_ns` never emitted | `analysis.rs:470–472` always empty |
| IPC transfer time separate from command execution | Not separated; `ipc` span is round trip | `mds-client.ts:634–664` |
| Serialization time | Not measured (frontend `JSON`/Tauri invoke internal; Rust serde in collector not timed separately) | — |
| GPU submission, GPU sync, GPU readback | No events | No `gpu-exec`/`rg-graph` producers |
| Actual presentation (compositor, WebView paint, vsync, display) | No events; `frame_stream_send ok` is submission only | `frame_stream.rs:590–619` |
| Filesystem write completion / durability | Not measured; `flush` is userspace flush only | `session.rs:456–461, 1156–1162` |
| Decode internals (demux, codec, pixel format, bit depth, stride, colour conversion) | Not measured | Reader passes a pre-computed `decode_us` and byte count only |
| Audio decode/mix/underrun/A-V sync | Not measured | `analysis.rs:691–705` reports `UNVERIFIED`/`PARTIAL` |
| Cache hits/misses/evictions/insertions/replacements/copies/allocations/admission/reclamation | Not measured | `CacheSnapshot` has retained bytes + note only |
| Export encoder queue, muxing, audio encode, final write | Not measured | Export spans only |
| Page faults, hard faults, thread counts, disk I/O/latency | Not sampled | `ShellProbe::sample` fields |
| React render/commit, dev-server/HMR, TS workers, WebView process attribution | Not measured | No frontend render hooks; child `role: None` |

---

## 4. Double-counting and aggregation issues

1. **Collector overhead** — probe sampling counted twice (D2).
2. **`ipc` vs backend command span** — same command time appears in two subsystems; not merged per op, but any manual sum double-counts (D8).
3. **Pipeline edge `transfer_bytes`** — per event `max(payload, input, output)` then summed (`analysis.rs:465`); when a producer sets payload and output to the same value (`reader_decode` sets `bytes` as payload and output), the edge reports the frame size once per event (max, not sum) — acceptable — but a reader may expect "bytes moved" and get "largest byte field per event". Approximate, labelled `transfer_bytes`.
4. **Pipeline edge `count`** — `acc.durations.len().max(1)` (`analysis.rs:496`): child events without duration (e.g. frame-stage children) count as 1 no matter how many occurred. **Incorrect count** for such edges.
5. **`visual_snapshots` counter** — includes both visual-state records and manual diagnostic snapshots (D12); `visual_records` counts visual-state records. Analysis `snapshot_files` counts snapshot files separately. Names overlap.
6. **`events_dropped` vs `overflow_events`** — analysis takes max, avoiding double count; but `overflow_events` is a subset of drops and `lock_contention_drops` is the other part; `events_dropped` is authoritative. Fine.

---

## 5. Misleading or approximate names (summary list)

| Name | Problem | Suggested reading until fixed |
|---|---|---|
| `flush().flushed` | Userspace flush; true even if `flush_all()` failed; not fsync | "collector drained queue and performed a flush call"; verify `write_errors` and artifacts; not a crash barrier |
| `system_commit_bytes` | Holds **available** commit | "system commit available" |
| `collector_overhead_ns` / `_ratio_of_wall` | Double-counts sampling | Upper bound |
| `admission_rejections` | Hard-coded 0 | Not measured |
| `payload_bytes` (frontend) | Heuristic estimate | Approximate |
| `frame_stream_send` outcome `ok` | Channel accepted (submission) | "submitted to transport" |
| `ipc` span | Full round trip including command execution | "IPC round trip" |
| `queue_delay_ns` / edge queue delay | Never populated | Not measured |
| `pipeline edge count` | `max(1)` when children lack durations | Do not cite for edges with point children |
| `reader_decode` bytes | Same bytes as payload and output | Approximate |
| `visual_snapshots` | Mixed counter | See D12 |
| `write_errors` | Excludes flush failures | Lower bound |
| `events_dropped` | Backend queue only | Lower bound on total loss |
| `process_cpu_percent` / `system_cpu_percent` | Possible differing normalisation, no unit tag | Read with care |

---

## 6. Measurement-boundary verification against the required distinctions

| Required distinction | Supported? | Evidence |
|---|---|---|
| Processing duration vs queue residence | **No** | Spans measure only in-function time; no queue residence emitted |
| Processing duration vs lock wait | **No** | Lock waits inside a span are included and not separated |
| Processing duration vs scheduling delay | **No** | Pre-begin scheduling delay not measured |
| IPC transfer vs serialization vs command execution | **No** | Single round-trip `ipc` span |
| Serialization vs transport | **No** | — |
| GPU sync vs GPU execution | **No** | No GPU events |
| Actual presentation vs submitted | **No** (submission only) | `frame_stream_send` |
| Filesystem write completion vs userspace flush vs durable storage | **Partial** | `flush()` = userspace `BufWriter::flush` only; no fsync; write completion only indirectly via `write_errors`/counters; durability not provided |
| Decoded vs delivered vs rendered vs presented FPS | **No** | No FPS computation of any kind |
| Observed vs estimated vs inferred | **Partial** | Visual differences carry `source`; edges `inferred=false`; `payload_bytes` estimate unlabelled; most resource samples observed |

---

## 7. Accuracy verdict

- **Trustworthy as measured:** session lifecycle, idle/activity transitions and their reasons, event schema integrity, bounded-queue drop counters for the Rust queue, Rust span durations (as "in-function elapsed time"), frontend span durations (as "frontend observed elapsed time"), frame stage presence/outcome/identity at ring/delivery/stream/reader, DOM/CSS geometry/style/text differences for the preset card, 2D-canvas pixel-region statistics for that card, process RSS/private/CPU, system available RAM, GPU engine utilisation, OAMR total and category bytes, pressure tier.
- **Usable only with the caveats above:** flush result, collector overhead, pipeline edge count/bytes/queue delay, frontend payload bytes, `ipc` latency interpretation, cache section, audio sync section, frame delivery drop inference.
- **Not measurable with this implementation:** presentation, GPU execution, media fidelity/colour/precision, audio timing, export internals, cache efficiency, dev-tool cause attribution, page faults/disk I/O.
