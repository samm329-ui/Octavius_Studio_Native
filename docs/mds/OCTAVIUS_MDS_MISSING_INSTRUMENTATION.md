# OCTAVIUS MDS — Missing Instrumentation

**Purpose:** list every required measurement area that has **no** runtime producer in the current implementation, with the exact code location where the gap exists and what the manual session therefore cannot answer. Companion to `OCTAVIUS_MDS_REQUIREMENT_COVERAGE_MATRIX.md`.

**Definition of "missing":** no code path emits an MDS event, sample field or analysis artefact that measures the quantity. A schema field that exists but is never written (e.g. `queue_delay_ns`) counts as missing. A span around a whole command counts as partial, not as measurement of its internal stages.

---

## 1. Execution path: Media → Actual Presentation

| Stage | Status | Producer (if any) | What is missing |
|---|---|---|---|
| Media ingest / provider | **Missing** | — | No events from `me-ingest`, `me-providers`; no source open, seek, read, or timing events |
| Demux | **Missing** | — | No packet/stream/timebase events |
| Decoder (codec, profile, pixel format, bit depth, chroma, stride) | **Missing** | — | No decode-start/end events; only a pre-computed `decode_us` passed by the reader into `reader_decode` detail |
| Reader | **Partial** | `preview_render/reader.rs:341, 518, 530` -> `mds.rs:695–757` | No PTS (`None`), no queue wait, no decode queue depth history, no frame loss, `decode_us` only as text |
| Frame queue | **Partial** | `queue_len` string inside `reader_decode` detail | No queue length series, no enqueue/dequeue times, no capacity, no high-water mark |
| PreviewRing | **Partial** | `preview_pipeline/ring.rs:687` -> `ring_publish` | No ring full/drop/overwrite events; no publish latency; no trace/parent |
| FrameStream (delivery to frontend) | **Partial** | `frame_stream.rs:606, 350` -> `frame_stream_send`, `frame_stream_ack` | No ack-to-frame identity join, no inflight duration per frame, no stale/skipped frame events, no backpressure state |
| Frontend receipt | **Missing** | — | No event when the WebView receives or decodes a frame; no `requestAnimationFrame`/paint timing; no frame-drop or stale-frame handling events |
| Renderer (effect graph, compositor of preview) | **Missing** | — | No `rg-graph`, `rd-cpu` events; no effect param → renderer state comparison |
| GPU execution (submit, sync, readback) | **Missing** | — | No `gpu-exec` events; no shader/texture upload, submit, fence/sync, readback timing |
| Actual presentation (compositor, WebView paint, vsync, display) | **Missing** | — | No presentation event of any kind. `frame_stream_send` outcome `ok` means the channel accepted the frame. |

**Consequence:** the first milestone trace ("preset select → effective params → rendered output") is only partially observable: frontend operation span → dispatch IPC → backend command span can be correlated by trace/parent ids; frame-stage events can be time-correlated and matched by frame index/generation/revision, but there is **no causal link** from a command to a rendered or presented frame, and **no event proves a frame was shown**.

---

## 2. Visual / UI-state diagnostics

| Required element | Status | Gap |
|---|---|---|
| Interaction → React state change | **Missing** | No state-store/reducer events; only DOM interaction events from global listeners |
| React render / commit timing | **Missing** | No React profiler or render spans; no component render events |
| Component render → DOM | **Partial** | DOM geometry/style captured only for the preset card canvas on preset selection (`preset-gallery-panel.tsx:392–407`) |
| Computed CSS / layout / geometry | **Partial** | Implemented for one element only (`mds-visual.ts:381–450`) |
| Animation / transition state | **Missing** | No animation start/end/frame events; `noteMdsRuntimeActivity` only keeps activity busy |
| Effect parameters → renderer state | **Missing** | No event compares effective parameters against renderer state |
| GPU resources backing the UI | **Missing** | No texture/buffer/VRAM per-element evidence |
| Actual pixels | **Partial, narrow** | 2D canvas `getImageData` only, preset card only; WebGL/WebGPU/compositor pixels not sampled; no whole-screen or player-surface capture |
| "Parameter changed in UI but did not reach renderer" detection | **Missing** | Requires effective-param vs renderer-state comparison that does not exist |
| "CSS correct but GPU result wrong" detection | **Missing** | Requires GPU/presentation pixel evidence that does not exist |

---

## 3. Media fidelity and numerical accuracy

All of the following are **Missing**; `registry.rs::baseline_media_capability_registry()` lists 10 rows, all `Unverified`, and no code writes measurements into them:

- Codec, profile, level, bit depth, chroma subsampling, pixel format (RGB8, RGB10A2, RGB16 UNORM, RGBA16Float, RGBA32Float, planar / semi-planar / packed YUV) as decoded, published, delivered, rendered and presented.
- Resolution, stride, frame rate, timebase, PTS/DTS values, CFR vs VFR detection, rational frame-rate preservation.
- Colour primaries, transfer function, matrix coefficients, range (limited/full), HDR metadata.
- Conversion boundaries, precision loss, clamping, rounding, banding; numerical drift investigation.
- Capability matrix distinguishing end-to-end vs decoder-level vs enum-level support (structure exists; no measured data).
- Decoded vs published vs delivered vs rendered vs presented FPS (no FPS computation exists).

**Consequence:** the manual session cannot qualify media fidelity, colour accuracy or frame-rate behaviour. Any statement about them must come from other evidence, not MDS.

---

## 4. Audio, effects, export, persistence

| Area | Status | Producer | Missing |
|---|---|---|---|
| Audio load | **Partial** | `commands/audio.rs:57, 76` (`octavius_audio_load` span + Audio lease) | No internal stages |
| Audio decode / mixing / buffers | **Missing** | — | No events |
| Audio underruns / buffer starvation | **Missing** | — | No events |
| Audio-video sync / drift | **Missing** | — | `analysis.rs:691–705` reports `UNVERIFIED` (no audio timing events) or `PARTIAL` (op name contains "audio") — no drift value |
| Effects / transitions | **Missing** | — | No `ev-core` events |
| Captions | **Partial** | `caption-template-apply.ts` frontend operation span; `preset-gallery-panel.tsx` visual capture | No caption layout/effect events; visual evidence only for preset card |
| Keyframes / masking | **Partial** | `commands/mask_intel.rs:46, 343, 349` spans + lease | No keyframe/mask render events; no per-frame mask timing |
| Inference / model loading / staging / cancellation | **Partial** | Mask spans, `Cancelled` outcome, lease | No model load/staging timing; no queue wait |
| GPU submissions / sync / readbacks | **Missing** | — | No events |
| Export frame processing | **Partial** | `commands/export.rs:841, 1163` (export start, export job spans) | No per-frame or per-stage export events |
| Export encoder queues / muxing / audio encode / final write | **Missing** | — | No events; `export-done` is not an MDS event |
| Project save / serialization / reopen / persistence | **Missing** | — | No MDS hooks in save/open/serialize paths |
| Worker lifecycle / subprocess shutdown / cleanup | **Missing** | — | No events |
| Lock contention (any subsystem) | **Missing** | — | No lock-wait events; only queue `try_lock` drops are counted |

---

## 5. Dev runtime and hardware

| Required measurement | Status | Gap |
|---|---|---|
| Next.js dev server / bundler / HMR / recompilation | **Missing** | No detection or events; `environment.extra` only has `TAURI_ENV_DEBUG` |
| TypeScript server / compiler workers | **Missing** | Child processes listed with `role: None`, `cpu_percent: None` |
| WebView2 / Chromium version and process attribution | **Missing** | Not in environment; child roles absent |
| Tauri runtime / Rust worker threads | **Partial** | Command spans only; no thread count, no worker lifecycle |
| FFmpeg / GStreamer subprocesses | **Missing** | Not identified or attributed |
| GPU processes | **Missing** | Only system-wide VRAM used and per-engine utilisation |
| MDS collector overhead | **Partial, inflated** | `collector_overhead_ns` double-counts sampling (accuracy audit D2); no controlled enabled/disabled comparison (`controlled_comparison: "not_performed"`) |
| Page faults / hard faults | **Missing** | Not sampled |
| Thread counts | **Missing** | Not sampled |
| Disk I/O / latency | **Missing** | Not sampled |
| Per-process CPU for children | **Missing** | `cpu_percent: None` in `ShellProbe::sample` |
| Cause classification: app vs dev-tool vs hardware vs instrumentation vs mixed | **Missing** | No field, no logic; findings carry subsystem only |
| Hardware characteristics | **Partial** | RAM, GPU adapter/VRAM, logical CPUs, OS/arch present; CPU model from `PROCESSOR_IDENTIFIER` env (generic family), not hardware brand; no disk/display/refresh-rate info |

---

## 6. Memory, caches, ownership

| Required measurement | Status | Gap |
|---|---|---|
| Working set, private bytes | **Present** | — |
| Commit | **Partial** | Field `system_commit_bytes` holds *available* commit |
| System available | **Present** | — |
| Rust allocations | **Missing** | No allocator accounting |
| Buffer length vs capacity per subsystem | **Missing** | Only aggregate OAMR category bytes |
| Shared refs | **Missing** | — |
| CPU/GPU per subsystem | **Missing** | Process/system/GPU-engine totals only |
| Queue-held / cache-retained bytes | **Partial** | OAMR categories include queue/cache bytes; `frame_cache` retained bytes only |
| Retained after cancel/close | **Missing** | No post-cancel/post-close comparison event |
| Per-instance OAMR breakdown (aggregate vs overwrite) | **Missing** | Aggregate per category only |
| Exempt / reclaimable semantics | **Missing** | Not in sample |
| Cache hits / misses / evictions / insertions / replacements / copies / allocations / admission / reclamation | **Missing** | `CacheSnapshot` has retained bytes + free-text note; `admission_rejections` hard-coded 0 |
| Lock contention in caches | **Missing** | — |
| Queue accumulation over time | **Partial** | Only current/peak queued in counters; not a time series |

---

## 7. Reliability / lifecycle gaps

| Item | Status | Note |
|---|---|---|
| Flush durability (`fsync`) | **Missing** | No `sync_all`/`sync_data`; `flushed` is userspace flush |
| Flush error reporting | **Missing** | `flush_all()` error not counted; `flushed` can be true after failure |
| Crash recovery marker | **Missing** | Manifest has status `recording` until finalize; no heartbeat/last-write marker; partial JSONL lines handled by `parse_errors` |
| Frontend loss reporting | **Missing** | `mdsClientStats()` not consumed; queue drops/clears not persisted |
| Visual-queue overflow counter | **Missing** | Drop-oldest without count |
| Worker/subprocess shutdown events | **Missing** | — |
| First failing stage / before-after state in reports | **Missing** | Analysis has no stage-failure attribution or state diff logic |
| Runtime verification of shell bridge / commands / probe / hooks | **Missing evidence** | Tests exist in `mds.rs` but never executed (LLVM OOM); compile check only |

---

## 8. Subsystem registry status (source of truth in code)

From `rust/export/crates/mds/src/registry.rs`:

- **IMPLEMENTED (5):** `fe-bridge`, `ipc`, `sh-runtime`, `sh-delivery`, `rs-oamr`.
- **PARTIAL (39):** all remaining regions, including `me-decode`, `me-providers`, `me-ingest`, `sh-preview`, `sh-preview-cache`, `pb-audio`, `ev-core`, `rd-cpu`, `gpu-exec`, `rg-graph`, `ex-runtime`, `ex-audio`, `ex-encode`, `ex-preflight`, `ui-shell`, `ui-panels`, `ui-timeline`, `ui-player`, `fe-state`, `fe-ai`, and the resource/cache/telemetry regions.

"PARTIAL" in the registry should be read together with this document: for many of those regions the runtime producer is a single span or nothing at all.

---

## 9. What the manual session can and cannot answer

| Question | Answerable from MDS after this audit? |
|---|---|
| Did the session start/stop cleanly and write artifacts? | Yes |
| Did idle/active transitions behave as designed, with reasons? | Yes |
| Which user interaction started an operation, and how long did the frontend operation, IPC round trip and backend command take? | Yes, for preset select/apply and dispatched commands |
| Did frames flow through reader → ring → delivery → stream send, with what identity and outcome? | Yes, as stage events with frame index/generation/revision; not causally linked to commands |
| Was a frame actually presented on screen, and when? | **No** |
| Did the GPU finish the work, or stall in submit/sync/readback? | **No** |
| Was the decoded pixel format / bit depth / colour / precision correct? | **No** |
| Was A/V sync maintained; were there audio underruns? | **No** |
| Did the export complete correctly (encoder queue, mux, final write)? | **No** — only start/job span and cancel point |
| Which caches hit/missed/evicted; was memory a leak or cache warming? | **No** — only retained bytes and OAMR totals |
| Was a slow result caused by the app, the dev server, hardware or MDS? | **No** — no cause classification and no dev-tool attribution |
| Did a visual mismatch occur beyond the preset card's canvas? | **No** |

---

## 10. Prioritised list for any future instrumentation work (not part of this audit)

1. Presentation/ack feedback from the frontend per frame (received, painted, stale/dropped) with frame identity, to close the loop past `frame_stream_send`.
2. Structured fields for `copy_us`, `send_us`, `decode_us`, `queue_len`, PTS on reader events; frame identity on `frame_stream_ack`.
3. Trace/parent propagation into frame-stage events from the originating dispatch span.
4. Flush error accounting and `fsync` policy (or explicit non-durability contract in code and docs).
5. Frontend loss/queue counters persisted into session counters.
6. Cache hit/miss/eviction and capacity fields; remove `admission_rejections: 0` placeholder.
7. Export stage events (encoder queue, mux, audio encode, final write) and audio timing/underrun events.
8. Dev-tool attribution in `child_processes` (roles, CPU) and page-fault/disk sampling if required.
9. Fix pipeline edge `count` and populate or remove `queue_delay_ns`.
10. Correct visual-state path in docs (or code) and reconcile `visual_snapshots` naming.
