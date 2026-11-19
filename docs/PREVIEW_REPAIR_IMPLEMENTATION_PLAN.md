# Octavius Studio — Preview Repair Implementation Plan

**Status:** Architecture accepted; **plan frozen at v13** (final). Implementation is **not yet authorised** and remains a planning artifact until you explicitly authorise it. No application code was changed.
**Baseline HEAD when this plan was written:** `041f4ff8a` (working tree clean, branch `fix/preview-and-performance-issues`). **This HEAD and the working-tree state must be reverified immediately before the first implementation commit.**
**Scope:** planning artifact only. **No source code, audio, timeline, export or VCS behaviour has been changed by this document.**
**Supersedes:** proxy media, decoder-lifecycle rebuild, frontend transport rewrite, GPU zero-copy proposals.
**Companion evidence:** `PERFORMANCE_BASELINE_MEASURED_REPORT.md`, `RUNTIME_720P_PANEL_RESIZE_OBSERVATION.md`, `PACKAGING_BUILD_HANDOFF.md`.

### Revision log (v13 — final, frozen)

| Correction | Section where resolved |
|---|---|
| 1. Phase 5: separate composition frame index from per-dependency source frame index | Phase 5 → identity definitions, domain-separation rule, matching table, tests |
| 1 (v12). Phase 5: expected per-dependency position set | Phase 5 → `CompositionRequestIdentity.requested_positions`, matching rule |
| 2. Phase 5: remove timeline-position matching terminology | Phase 5 matching rules, tests, identity definition |
| 3. Sidecar acknowledgement outcome counters named | Phase 5 → "Bounded sidecar lifecycle" reporting requirements |
| 1 (v11). Phase 5: composition-level presentation state and decision | Phase 5 → "Identity ownership", decision table, `decide()` |
| 2. Phase 5: per-dependency source-position Layer 2 | Phase 5 → `EvaluatedFramePosition`, two-layer matching |
| 3. Phase 5: frontend→native sidecar acknowledgement | Phase 5 → "Bounded sidecar lifecycle" |
| 1 (v10). Phase 3: unavailable jitter stops coverage calculation | Phase 3 → "Sustained throughput gate" (pseudocode + tests) |
| 2. Phase 5: composition-level expected identity for Still and Live | Phase 5 → "Frame request identity contract" |
| 3. Phase 5: exact structure vs tolerant frame position | Phase 5 → two-layer matching rule |
| 4. Phase 5: bounded sidecar lifecycle contract | Phase 5 → "Bounded sidecar lifecycle" |
| 5. Phase 1: `respawn_cause` → `decoder_open_kind` | Phase 1 additive schema fields |
| 1 (v9). Phase 2: `max()` → `min()` contain-style raster bound | Phase 2 → "Corrected policy" and test cases |
| 2. Phase 3: validate measurement window and sample count | Phase 3 → "Sustained throughput gate" (pseudocode + tests) |
| 3. Phase 5: exact revision/generation/context matching | Phase 5 → "Frame request identity contract" |
| 4. Phase 5: composed-frame identity (multiple providers) | Phase 5 → "Composition identity" |
| 5. Phase 5: source-media identity from evaluated mapping | Phase 5 → "Frame request identity contract" |
| 1 (v8). Phase 3: validate FPS before frame-duration division | Phase 3 → "Sustained throughput gate" (pseudocode + tests) |
| 2. Phase 5: generic playback/still frame-request identity | Phase 5 → "Frame request identity contract" |
| 3. Phase 4: worker release only after reap; quarantine on cleanup timeout | Phase 4 → "Cancellation completion bound" |
| 4. Phase 0: child-process handle ownership | Phase 0 → "Child-process handle ownership" |
| 5a. Phase 4 test wording (render thread, not worker) | Phase 4 test cases |
| 5b. Fixed 4K seek positions with per-position cold/warm counts | Phase 0 test matrix |
| 5c. Portable Cargo PATH in PowerShell commands | Phase 0 build commands |
| 1 (v7). Phase completed vs implemented (`NOT JUSTIFIED` status) | §5 and §6 "Phase-specific gates" |
| 2. Phase 5 asset validity vs frame/request validity | Phase 5 → "Identity ownership", decision table, tests |
| 3. Phase 4 bounded cancellation-to-worker-release | Phase 4 → "Cancellation completion bound" |
| 4. Phase 3 zero-throughput and deficit definition | Phase 3 → "Sustained throughput gate" |
| 5a. Measurable success thresholds from Phase 0 | §4b → "Success thresholds" and §6 acceptance gate |
| 5b. CPU idle-time accounting, per-core reporting, child exit capture | Phase 0 → "CPU percentage convention" and "Required measurements" |
| A (v6). GPU engine-instance precision (multiple instances per class) | Phase 0 → "GPU engine aggregation policy" |
| B. Phase 4 shared-provider cancellation ambiguity | Phase 4 → "Selected design" (single definitive rule) |
| C. Phase 5 identity invalidation on every provider transition | Phase 5 → "Identity ownership" and state-aware rules |
| D. "What we are doing and why" problem statement | §0a |
| E. Reverify baseline HEAD before first implementation commit | Header and §0a |
| A (v5). GPU utilisation aggregation across multiple engines/adapters | Phase 0 → "GPU engine aggregation policy" |
| B. CPU percentage normalisation convention | Phase 0 → "CPU percentage convention" |
| C. Sequencing inconsistency (one definitive rule) | §0 and §5 |
| D. Stale "v3 revised plan" wording | §9 Decision log |
| 0. Phase 0: CPU/GPU/RAM/child-process utilisation baseline missing | Phase 0 → "System Resource Utilisation Baseline" |
| 1. Phase 3: `PREFETCH_CAP=8` vs 800 ms coverage contradiction | Phase 3 → "Hard ceiling vs coverage target (explicit resolution)" |
| 1b. Throughput must participate; detect sustained deficit | Phase 3 → "Sustained throughput gate" |
| 1c. Unique allocation accounting; no double-counting of shared `Arc` | Phase 3 → "Actual memory accounting" |
| 2. Phase 4: obsolete **in-flight** blocking operation monopolises worker | Phase 4 → "Cancellation layers", "Selected design", "Rapid-seek scenario" |
| 3. Phase 1: project/clip/source/PTS time domains explicit; raw PTS preserved | Phase 1 → "Four time domains", "Raw PTS availability" |
| 4. Phase 5: retained pixels vs current media identity | Phase 5 → "Identity ownership", state-aware decision table |
| 5a. Phase 0 precise repetition rules (per operation, not per group) | Phase 0 → "Test matrix" |
| 5b. Phase 3 frame latency vs sustained throughput recorded separately | Phase 3 → "Two distinct decoder measurements" |
| Unresolved uncertainties recorded rather than guessed | §10 |

### Earlier revision (v2, retained for traceability)

| Correction | Section where resolved |
|---|---|
| 1. Phase 2 raster-scale contradiction (`MIN_RASTER_SCALE=0.4`) | Phase 2 → "Resolution of the 0.4 contradiction" |
| 2. Phase 3 capacity/memory model inconsistency | Phase 3 → "Four distinct capacity concepts" |
| 3. Phase 4 bounded executor + concurrency ownership undefined | Phase 4 → "Bounded still-acquisition executor — design prerequisite" |
| 4. Inspect quality not actually defined (1920 decode cap) | Phase 2 → "Three explicit quality levels" |
| 5. Phase 5 empty-monitor + deadline semantics | Phase 5 → "Four monitor states", "Deadline semantics" |
| SourceTick VFR/timebase, InitialCreation separation, serde defaults | Phase 1 |
| Export equivalence vs byte-identical, unique-identity FPS, separate counters, smooth-playback contract | §4, §4a, §4b |
| Don't merge Phases 2/3/4 into one commit | §5 |

---

## 0. How to read this document / evidence states

Every statement is labelled with one of the repository's eight evidence states:

`Implemented · Unit-tested · Contract-tested · Integration-tested · E2E-tested · Independently audited · Deferred · Not implemented`

At the time of writing:

- All **runtime symptom numbers** are **measured** but from `profile=debug` with Stage A–D rings **disabled**.
- All **source conclusions** are **source-inspected** only.
- **No fix in Phases 1–5 is implemented, unit-tested, integration-tested, or audited.**
- The release artifact is **built** and smoke-launched; the packaged acceptance matrix has **not** been run with sampling enabled.

Sequencing rule (resolves the earlier inconsistency):

> **Definitive sequencing rule: complete the Phase 0 release baseline first; only then implement Phase 1 restart attribution; only then use the combined evidence to decide which optimization phases (2–5) are justified. Phase 1 does not start early even though it is behavior-neutral, because an early change would break comparability with the baseline. Phase 4 additionally requires an approved concurrency design specification before coding.**

---

## 0a. What we are doing and why — the main issues we are tackling

**What we are doing:** establishing a measured release-profile baseline of the preview pipeline (render, decoder, delivery, canvas) **and** of the hardware resources it consumes, then fixing only the defects that evidence confirms. This is a staged repair of the existing engine — not a rewrite.

**Why:** the current preview shows stalls and black screens, but a slow frame can be caused by CPU saturation, GPU saturation, decoder starvation, unnecessary raster work or a blocked frontend thread. Those need different fixes. Today we cannot tell them apart because the existing evidence is debug-profile, the sampling rings were off, and no hardware-utilisation history exists. Without that, any optimisation is a guess that may trade slow preview for frame loss or new concurrency bugs.

| Main issue | Measured evidence (debug profile, rings off) | Mechanism / source | Addressed by | Success criterion |
|---|---|---|---|---|
| No preview for 1–2 s after import; black screen on pause/seek/ruler | `fetch_us=1.6–4.2 s`, tagged `PAUSED still (a blocking decode is expected here)` | `get_frame` is synchronous; cold ffmpeg spawn + seek (`decoder/src/types.rs:428-441`, `video_provider.rs:450-469`); still raster at full canvas (`state/core.rs:873-876`) | Phase 1 → 2 → 4 | Last valid frame retained; acquisition off the render thread; no multi-second blank |
| First play stalls 4–7 s, then runs at lower FPS | `play armed 16:42:03.84` → `fetch_us=4,206,679`; tick intervals 91–301 ms | Cold still fetch plus live underruns | Phases 1, 3, 4 | First publication within the buffered window; paced delivery measured |
| Live playback starves and restarts repeatedly | `held-underrun`, `silent_ms≈750`, `restarts=2→9` in ~10 s | Underrun/stall detection exists but restart cause is unrecorded (`streaming/types.rs:231`) | Phase 1 (attribute), Phase 3 only if justified | Every restart has a deterministic cause; starvation distinguished from seek-driven restarts |
| 4K still rasterises far larger than the monitor | decode `1920×1080` (8.3 MB) but raster `3840×2160` (33 MB readback) for a ~725×408 monitor | Decode cap is on the decode edge; `still_raster_scale` hardwired Full (`state/render.rs:236-241`, `state/core.rs:873-876`) | Phase 2 | Raster ≈ delivered geometry; `rgba_bytes` ~1.18 MB; export unchanged |
| Play/pause + panel resize increases lag, then no preview | long tasks 18–25/s up to 4.2 s blocked; `preview_config resize 252x449`; worker waiting, `streamSent=0` | Frontend main-thread saturation and/or worker park; cause not separated | Phase 0 attribution, Phase 5 | Long tasks attributed; last valid identity visible; obsolete images labelled |
| Black screen cause is unproven | four competing hypotheses (reconfigure/reattach, expected park, lost callback, blocked frontend) | No correlated produced→delivered→displayed frame identity | Phase 0 | The central question is answered with frame identities and timestamps |
| Which hardware resource is responsible is unknown | only render/decode durations and GPU adapter recorded | No CPU %, GPU busy %, RAM, child-process sampling | Phase 0 resource baseline | Per-metric, timestamped utilisation; slow preview distinguishable from busy machine |

**What we are deliberately NOT doing:** no proxy-media engine, GPU zero-copy, decoder lifecycle rebuild, React transport rewrite, compositor pooling, governor change, or any export/audio/timeline/VCS modification. These are not the demonstrated problems.

**Gates and status:** this document remains a **planning artifact until implementation is explicitly authorised**. The baseline HEAD above must be reverified immediately before the first implementation commit. Phases 2, 3 and 4 must land as separate commits with independent regression evidence.

---

## 1. Correctness guardrails (non-negotiable)

1. Preserve the current working implementation. No speculative rewrites.
2. Preserve export independence. Export builds its own `AssetStore`/provider map from original media (`rust/export/crates/runtime/src/job.rs:428-452`, `provider_map.rs:1-26`); zero references to preview caches/scheduler/sink. No change in this plan may alter that.
3. Preserve architecture: one HTML canvas, ORPV v2 `FrameStream`, WebGPU primary/WebGL2 fallback, existing Rust compositor/effects/masks/transitions/export.
4. No per-frame synchronous hot-path logging. Reuse bounded rings/counters (`perf.rs`, `perf_import.rs`, `perf_decoder.rs`, `preview_diag.rs`, `preview_edit_trace.rs`, `presentation-trace.ts`). No parallel diagnostics architecture.
5. No behavior change from instrumentation. Phase 1 must leave restart counts, timing and delivery identical.
6. One logical change per commit. Tiered verification: `cargo check` → targeted test binary → affected crate suite → workspace at acceptance → independent audit.
7. Files ≤320 lines; one responsibility per module.
8. No push, PR, or merge without explicit approval. All commits stay local.
9. Never trade correctness for speed. Never clear the last valid frame to make a state transition "clean".

---

## 2. Confirmed evidence register — the errors we are having

All numbers verbatim from logs. **Dev shell / `profile=debug`** unless stated.

| ID | Symptom | Measured evidence | Source mechanism | Status |
|---|---|---|---|---|
| E1 | No preview 1–2 s after import | `fetch_us=2,833,497 / 4,206,679 / 2,239,168 µs`, tagged `PAUSED still (a blocking decode is expected here)` | `get_frame` is synchronous (`decoder/src/types.rs:428-441`); one-shot ffmpeg spawn per miss (`video_provider.rs:450-469,501-506`); synchronous poll (`ffmpeg.rs:75-92`) | Unresolved → Phases 1, 4 |
| E2 | First play stalls 4–7 s then low FPS | `play armed 16:42:03.84` → `fetch_us=4,206,679`; tick intervals 91–301 ms vs 40 ms budget | Cold still fetch on generation change; live path then underruns | Unresolved → Phases 1, 3, 4 |
| E3 | Play/pause repeat → 4–5 s nothing, black screen | Repeated `held-underrun`, `video.stream-stall-no-arrival silent_ms≈750` | `provider.rs:474-491`, `preview_loop/render.rs:880-913` | Unresolved → Phases 1, 3, 5 |
| E4 | Seek / ruler click → black screen | `fetch_us=1,899,483 / 1,760,500 µs`; `req=17 … superseded post-render` | Cold blocking still; supersession (`render.rs:1063-1088`) | Unresolved → Phases 1, 2, 4, 5 |
| E5 | Second 720×1280 clip jittery/laggy | Frames published `720x1280 age=509ms / 996ms`; `arrived=21 delivered=21`, no errors | Timing, not transport failure | Unresolved → Phases 0, 3, 5 |
| E6 | Panel expand + play/pause → lag increases, then no preview | Long tasks `count=18–25`, `totalMs=2916/4223/3322/2524`; `preview_config resize 252x449`; `workerState=waiting`, `workerMsSinceProgress=5518`, `ringDepth=1`, `streamSent=0` | **Frontend main thread** + possible worker park; throttling already exists (`live-playhead.ts:36-47,57-71`) | Unresolved → Phase 0 attribution + Phase 5 |
| E7 | 21× `Couldn't find callback id` warnings at play/pause and resize | Clustered at 00:21:30 and 00:21:49 | Documented Tauri `core.js` reload artifact; 60 s invoke bound + generation fencing exist (`native-invoke.ts:14-21,67-90`) | Symptom to correlate, not proven defect |
| E8 | 1920 cap does not reduce still cost | Decode `1920x1080 bytes=8,294,400`; raster `3840x2160 rgba_bytes=33,177,600` | Cap on decode edge only (`state/render.rs:236-241`); still raster hardwired Full (`state/core.rs:873-876`) | **Confirmed defect** → Phase 2 |
| E9 | Repeated decoder restarts | `restarts=2,3,4,6,7,9` in ~10 s | Single `AtomicU64` with no cause (`streaming/types.rs:231`, `process.rs:177-187`) | Unattributed → Phase 1 |
| E10 | Live frames published at render rate, not 40 ms cadence | `outcome="published"` at 170–300 ms intervals | No deadline drop by deliberate choice (`preview_loop/render.rs:1090-1102`) | Investigate → Phase 5 |
| — | `present_interval_ms` ~1000–1600 ms (one 66115 ms) | Log throttle, **not** a frame-presentation gap | Once-per-second presentation log | Already understood; never use as latency |

### Retracted / resolved false leads (do not reopen)

| Item | Resolution |
|---|---|
| "240 ms time-mapping mismatch" | Retracted; time mapping correct. |
| "Copy/hash is the import bottleneck" | `DEFER`: 22,076 µs ≈1.8 % of 1.22 s cold import; ffprobe ≈98 %. |
| "Debug compositor `comp=118–167 ms` is release truth" | Retracted: release truth ≈4.2 ms; diag-on inflates to ≈21 ms. |
| "4K source absent" | Resolved: 3840×2160@25 fps, 43.8 s located and imported. |
| "Persistent decoder must be built" | Already exists (`streaming/process.rs:61-64,121-139,167-169`). |
| "Frame cache must be built" | Already exists (§3). |
| "Playback-quality UI must be built" | Exists as Perf/Balanced/Quality/Full caps (`preview-quality.ts:37-45`); still-raster effect is the gap. |
| "Frontend transport/React rewrite needed" | Refuted by source: ref-based playhead, 100 ms throttle, gated logging (§3). |

---

## 3. Verified existing infrastructure (do not duplicate)

| Capability | Evidence | Consequence |
|---|---|---|
| Persistent streaming decoder | `decoder/src/streaming/process.rs:61-64,121-139,167-169`; max 2 windows (`types.rs:321-324`) | Do not rebuild decoder lifecycle. |
| Bounded prefetch, 8 frames | `decoder/src/streaming/types.rs:11-13`; backpressure condvar `process.rs:297-305` | Tune by coverage/memory (Phase 3), not blind frame count. |
| Frame-index caches | one-shot `DEFAULT_CACHE_SIZE=32` (`video_provider.rs:22-23,67`); GPU last-good LRU 8 / 256 MB (`gpu/src/resource_budget.rs:26,32`) | Reuse; no new cache system. |
| Render caches (4 layers) | RGBA frame cache (`octavius-playback/src/frame_cache.rs:60-84,135,331-336`); snapshot cache stale-while-revalidate (`preview_pipeline/snapshot.rs:171-180,199-205,307-309`); segment cache with `dependency_hash` (`preview_render/worker.rs:236-266`); `FastPathCache` (`preview_loop/render.rs:224-234`) | Invalidation unchanged; no DAG rewrite. |
| Quality controls | `PreviewQuality` Full/Half/Quarter (`preview_pipeline/settings.rs:14-42`); UI caps 960/1280/1920/null (`preview-quality.ts:37-45`); governor ladder `[1.0,0.75,0.55,0.4]` (`governor.rs:9`) | Phase 2 makes these affect still raster. |
| Clock + pacing | 8 ms desired-frame publish (`playback_clock.rs:33-53,150-158,274`); audio-master 20 ms drift (`playback_clock.rs:389-405`); newest-wins ring cap 4/max 8 (`preview_pipeline/ring.rs:7-15`) | Phase 5 completes policy, not scheduler. |
| Frontend throttling/retention | 100 ms store throttle + `skipPlayhead` (`live-playhead.ts:36-47,57-71`, `store.ts:209-241,333-345`); gated logs (`preview-diag.ts:74-84,98-111`); last frame retained, resize redraws (`webgpu-preview-canvas.tsx:239-244`; `preview-blit-renderers.ts:446-454`) | No React rewrite; Phase 5 makes retention observable. |
| Instrumentation | `perf.rs` (4096-frame ring, 12 stages, verdict classifier), `perf_import.rs` (512), `perf_decoder.rs` (1024), `preview_diag.rs` (256 events), `preview_edit_trace.rs`, `presentation-trace.ts` (512, 5 events) | All new metrics added here. |
| Export independence | `runtime/src/job.rs:428-452`, `provider_map.rs:1-26`, `validate.rs:197-219` | Verify at every acceptance gate. |

**Non-goals:** proxy media engine (TS generator deleted as dead code: `DEAD_CODE_REMOVAL_REPORT.md:49`; no model fields: `PHASE_3_ITEM_12_IMPLEMENTATION_REPORT.md:16-17`); GPU-resident/zero-copy (documented infeasible on wgpu 0.19 safe API + WebView2: `PREVIEW_PHASE3_GPU_RESIDENT_REPORT.md:3-4,22-38,46-57,94`); frontend rewrite; decoder lifecycle redesign; compositor pooling/single-submit; governor hysteresis; any export/timeline/project/VCS change.

---

## 4. Playback-performance contract (required final metrics)

**Principle: measure actual presentation, not how many frames the native renderer produced.** A renderer can report 30 FPS internally while the Program Monitor visibly updates irregularly.

| Metric | Existing source (reuse) | New work | Caveat |
|---|---|---|---|
| Unique presented FPS | `noteFramePresented` accepted identities; `PresentationSample` accepted samples; `PerfCounters.frames_presented`, `orpv_frames` (`perf.rs:273-331`) | Count **unique accepted frame identities** per second | rAF is a proxy only; `gpu_complete_us` stays 0 (`presentation-trace.ts:10-13`). Report rAF-derived FPS separately and label it. |
| Dropped FPS | `frame_dropped()`, `diag.sink_throttled`, `PreviewSinkOutcome::DroppedCongested` | Phase 5 `deadline_dropped` | Must not include supersession/cancellation/starvation (§4a) |
| Decoder buffer coverage | `DecodeSample.buffer_coverage_ms`, `buffer_earliest_ms`, `buffer_latest_ms`, `buffer_depth` (`perf_decoder.rs:24-69`) | None | Sampled, not yet a control |
| Decoder restarts + causes | `perf().decoder_restarted()`, `DecodeSample.restart_count` | Phase 1 `decoder_open_kind` | Initial creation is separate (Phase 1) |
| Render duration p50/p95 | `PerfReport.stages`, `StageStats.p95_us` (`perf.rs:210-236,441-479`), `classify()` | None | Cold vs warm separate |
| Presentation interval p50/p95 | `PresentationSample.canvas_raf_observed_us` deltas | Compute in report | **`present_interval_ms` in logs is a 1 s throttle, never a frame gap** |
| Stale-frame count | `diag.render_reject_stale_generation/revision`, `noteFrameRejectedStale` (`preview-context.ts:166-174`), `frames_superseded` | None | Keep separate from other drop classes |
| Main-thread long tasks | Long Tasks API + perf-probe span attribution (`render/diagnostics.ts:672-695`) | Chrome Performance recording | Attribute to handlers, don't just count |
| Audio/video drift | `playback_clock.rs:389-405` (20 ms threshold) | Add integer-microsecond drift sample | Audio never re-seeked for drift |

Hardware-resource metrics (CPU %, GPU busy %, VRAM/RAM, child-process usage) are captured in a **separate telemetry artifact**, not merged into `PerfReport`: `preview_perf.rs:28-30` explicitly separates "the preview is slow" from "the machine is busy". See Phase 0 → "System Resource Utilisation Baseline". Correlate the two artifacts by timestamp.

### §4a. Counter separation (mandatory)

These must be **distinct** counters in the final report; never summed into one "dropped" number:

- [ ] `frames_superseded` — generation/revision/supersession (ordinary newest-wins).
- [ ] `cancelled_requests` — request-scoped still cancellation (not a decoder failure).
- [ ] `decoder_starvation` — `held-underrun`, `silent stall`, `BufferStarved` respawns.
- [ ] `deadline_dropped` — late frame dropped because a newer frame was available.
- [ ] `deadline_present_late` — late frame presented deliberately.
- [ ] `held_previous` — no new frame; previous valid frame retained.
- [ ] `reject_invalid`, `ring_dropped_overflow` — admission/ring failures.

### §4b. Measurable definition of smooth playback (acceptance contract)

For a 25 FPS timeline: `T = 1000/25 = 40 ms`. For 30 FPS: `T ≈ 33.33 ms`. The selected playback-quality mode must meet its frame-pacing target, or the report must explicitly state that the hardware cannot sustain it. Do **not** require every 4K effect-heavy project to hold full resolution on every machine.

The acceptance report must measure:

- [ ] Unique presented frames per second (accepted identities, not native renders).
- [ ] Inter-presentation interval distribution (p50/p95/max).
- [ ] Frames presented late.
- [ ] Frames dropped because a newer frame was available.
- [ ] Repeated frames caused by decoder starvation.
- [ ] Longest continuous presentation gap.
- [ ] Audio/video drift.
- [ ] Playback recovery time after a seek.
- [ ] Time to first valid preview frame.

Report `p50, p95, max, sample count`, cold and warm separated, ≥5 runs per scenario. If a scenario cannot complete, record the exact blocker — never substitute a headless benchmark.

#### Success thresholds (derived from Phase 0, not invented)

A measurement without a target cannot prove a repair worked. Before each repair is implemented, its success thresholds must be derived from the Phase 0 release baseline and **recorded and approved in this document**:

| Metric | Target basis | Approved before |
|---|---|---|
| Unique presented FPS / inter-presentation interval p95 | Selected playback-quality mode's pacing target (`T = 1000/fps`); hardware ceiling from Phase 0 | Phase 2/3/4/5 work as applicable |
| Time to first valid preview frame | Phase 0 cold-start distribution; target set from measured achievable value | Phase 4 |
| Playback recovery after seek / longest presentation gap | Phase 0 seek/gap distribution | Phases 1, 3, 5 |
| Late/dropped/starvation counts | Phase 0 counters; target = no unexplained starvation or unbounded growth | Phases 3, 5 |
| Audio/video drift | existing 20 ms audio-master threshold (`playback_clock.rs:389-405`) | Phase 5 |
| Main-thread long tasks | Phase 0 Chrome Performance attribution | Phase 5 |

- [ ] Record approved numeric targets in the report **before** the corresponding phase implementation begins; do not invent arbitrary numbers and do not accept "better than before" as success.
- [ ] Targets are per playback-quality mode and per workload (720p / 4K); if the hardware cannot sustain a mode, report that explicitly against the measured ceiling rather than silently relaxing the target.
- [ ] The packaged release acceptance matrix must demonstrate the targets on both 720p and 4K before the repair is declared successful.

---

## 5. Execution sequence (authorised order)

1. Complete **Phase 0** release measurements, including the System Resource Utilisation Baseline (mandatory gate).
2. Implement **Phase 1** restart attribution without changing decoder behavior.
3. Correct **Phase 2** raster sizing and verify actual delivered dimensions.
4. Use Phase 1 evidence to decide whether **Phase 3** buffering changes are justified.
5. Design and review **Phase 4's** bounded asynchronous request executor before implementation.
6. Complete **Phase 5** presentation state and deadline policy, including empty-monitor case.
7. Run the complete packaged GUI acceptance matrix and independently audit the final implementation.

Phase 1 does **not** begin before the Phase 0 gate passes; this is the single authoritative ordering, matching §0. Behaviour-neutral instrumentation still waits, so the baseline remains comparable.

**Phase status vocabulary — "completed" is not "implemented".** Each phase ends in exactly one state:

- `IMPLEMENTED` — code landed and verified.
- `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED` — the investigation was performed, the evidence is in the report, and implementation was deliberately skipped because the data did not justify it. **This state satisfies its downstream gate** exactly as an implementation would; no phase may be implemented merely to satisfy sequencing.
- `BLOCKED` — investigation could not be completed; the blocker is recorded verbatim.

For conditional phases this is explicit: Phase 3 may be `NOT JUSTIFIED` if release evidence does not show starvation-driven restarts; Phase 4 may be `NOT JUSTIFIED` if the concurrency review finds no need for async still acquisition after Phases 1–3. Phase 5 still follows the *completed* (not necessarily implemented) earlier phases.

**Phase 2, 3 and 4 must be separate commits with independent regression boundaries.**

---

## Phase 0 — Release baseline

**Goal:** replace debug evidence with release-profile measurements and answer:

> When the Program Monitor goes black, is the correct frame **not produced**, **not delivered**, or **delivered but not displayed**?

### Steps

- [ ] Record git HEAD, working tree status, release profile + compiler config, GPU backend/adapter, diagnostic settings, HMR state, media properties, preview-panel dimensions.
- [ ] Use the same release binary and workload for every comparison.
- [ ] Launch with `OCTAVIUS_PREVIEW_PERF=1`.
- [ ] Enable in webview console: `localStorage.setItem("octavius.presentationTrace", "1")`.
- [ ] Dump after each scenario: `window.__octaviusPresentationTrace.dump()`.
- [ ] Export unified report with `octavius_preview_perf_export`.
- [ ] Chrome/Edge Performance recording for 720p play/pause + resize; identify longest tasks and call stacks.

Verified build commands (`docs/PACKAGING_BUILD_HANDOFF.md`):

```powershell
pnpm --dir apps/editor-ui build:tauri
$env:PATH = "$env:USERPROFILE\.cargo\bin;" + $env:PATH; pnpm --dir apps/desktop tauri build
```

### Test matrix

"≥5 runs" means **≥5 runs per individual operation**, not five runs for the whole 720p or 4K group. Each operation has its own sample count, recorded in the report; cold and warm are separated.

**A. 720p — per-operation sample counts (≥5 each):**
- [ ] A1 Play 10 s.
- [ ] A2 Pause.
- [ ] A3 Resume.
- [ ] A4 Repeated play/pause (each cycle counted separately).
- [ ] A5 Resize panel while paused.
- [ ] A6 Resize panel while playing (double-click expand).
- [ ] A7 Repeated ruler scrubbing (each scrub gesture counted separately).

**B. 4K — per-operation sample counts (≥5 each):**
- [ ] B1 Import.
- [ ] B2 Add to timeline / initial preview.
- [ ] B3 Play.
- [ ] B4 Pause.
- [ ] B5 Seek to a **fixed set** of in-range positions on the 43.8 s source: **1,000 / 8,000 / 16,000 / 24,000 / 36,000 ms**. Each position has its own cold and warm sample counts (≥5 each, recorded separately). End-of-timeline 43,800 ms is a separate documented probe, not part of the fixed in-range set.
- [ ] B6 Ruler scrubbing (each gesture its own count).
- [ ] B7 Resize Program Monitor.

If an operation cannot reach five runs, record the exact count and blocker; do not substitute a group-level run for a missing per-operation sample.

### Correlation checklist per black-screen event

- [ ] Native produced: `requested_pts_ms`, `returned_pts_ms`, `returned_bytes`, ORPV identity, `[PRESENT]` log.
- [ ] Native worker: running/parked state, ring depth, frames sent.
- [ ] Tauri delivery: callback id, send/receive counts, `diag.sink_shared_ok/err`.
- [ ] Frontend: `receive_us/parse_us/enqueue_us/canvas_raf_observed_us`, `evaluateFrame()` accept/reject, `webgpu-preview-state` status.
- [ ] Canvas: last valid identity before/after; whether it stays displayed.
- [ ] Raster: requested vs actual dimensions, readback bytes/duration.
- [ ] Long tasks with handler attribution.

### System Resource Utilisation Baseline (instrumentation-only)

**Objective:** establish **which hardware resource is actually responsible** for a slowdown. A 200 ms frame could come from CPU saturation, GPU saturation, decoder starvation or a blocked frontend thread — these require different fixes. The existing render/decode/presentation rings cannot distinguish them.

#### Existing telemetry (source-inspected — reuse, do not duplicate)

`apps/desktop/src-tauri/src/preview_perf.rs` already provides:

| Existing | Evidence | Limitation |
|---|---|---|
| `SystemMemory` (total/available physical) | `GlobalMemoryStatusEx` at `:356-380` | Memory only; `committed_bytes` is set from the page-file limit and `commit_limit_bytes`/`commit_permille` are `0` (`:370-374`) |
| `GpuUsage` (adapter name, dedicated VRAM, shared GPU memory, current usage, budget, per-mille) | DXGI `IDXGIAdapter3::QueryVideoMemoryInfo` at `:426-482` | **VRAM memory occupancy only** — comment at `:82-84` explicitly says this is *not* GPU busy time; `driver_version` is never assigned |
| `SelfUsage` / `ProcessUsage` (working set, private bytes, cumulative `cpu_time_ms`) | `GetProcessTimes`, `GetProcessMemoryInfo` at `:382-424,524-556` | Cumulative CPU **duration**, not %; no rate; `thread_count` for self is `available_parallelism()`, not real threads |
| `octavius_system_telemetry` command | `commands/system.rs:48-52` | **On demand only** — one-shot capture, no sampling loop, no ring; not polled by the UI |
| `octavius_preview_perf_export` | `commands/preview.rs:650-669` | Separate report; `PerfReport` has no telemetry field by design (`preview_perf.rs:28-30`) |

Windows crate in the desktop shell is `=0.61.3` with `Win32_Graphics_Dxgi`, `Win32_System_ProcessStatus`, `Win32_System_Diagnostics_ToolHelp`, `Win32_System_SystemInformation`, `Win32_System_Threading` etc. (`Cargo.toml:127-133`) — **no `Win32_System_Pdh`**. No PDH/GPU-Engine/WMI code exists anywhere; `GetSystemTimes` and per-core CPU code do not exist.

#### Required measurements (new instrumentation, gated)

| Category | Required measurements | Reuse / new work |
|---|---|---|
| CPU | Total system %; Octavius process %; per-core %; peak and average | New: rate from `GetSystemTimes` (feature already enabled) for system/process; per-core requires PDH `\Processor(*)\% Processor Time` — record as new feature need |
| GPU | 3D utilisation %; compute utilisation %; dedicated VRAM; shared GPU memory | VRAM from existing `GpuUsage`; busy % from PDH "GPU Engine" counters (`\GPU Engine(*)\Utilization Percentage`) — new feature/code |
| RAM | System usage, Octavius working set, peak process memory | Existing working set/system RAM; add `PeakWorkingSetSize` from the already-used `PROCESS_MEMORY_COUNTERS_EX` (`preview_perf.rs:408-424`) |
| Child processes | Separate CPU and memory for FFmpeg and other native children | New: record `child.id()` at spawn (`decoder/src/streaming/types.rs:181-202`, `process.rs:138,195-202`; one-shot `ffmpeg.rs:92`, `audio_provider.rs:156`, `image_provider.rs:106`), then sample that PID with existing `GetProcessTimes`/`GetProcessMemoryInfo`. **Preserve the process handle/reap path until exit** so exit-time cumulative CPU and **peak memory** (`PeakWorkingSetSize` from `PROCESS_MEMORY_COUNTERS_EX`) are captured; periodic sampling alone misses short-lived children |

#### GPU engine aggregation policy

A GPU can be busy on several engines at once (3D, video decode, video processing, compute). **Do not sum their percentages** — a summed value above 100 % would be meaningless and would misattribute a decode-bound frame to GPU saturation.

- [ ] Measure and report **separate engine classes**: adapter-level 3D; Video Decode; Video Processing (if exposed); Compute (if exposed); and per-process GPU-engine utilisation where Windows exposes it.
- [ ] Identify the **adapter** for every GPU-engine metric (adapter name/LUID, matching existing `GpuUsage.adapter_name` from `preview_perf.rs:448`) and record the PDH engine instance name.
- [ ] Preserve **individual engine-instance measurements**. One adapter can expose several instances of the same class (e.g. multiple 3D engines); one instance's value is **not** the adapter's total.
- [ ] Group instances by **(adapter, engine class)**; keep each instance's PDH path/name and its average/p50/p95/peak.
- [ ] **Do not sum percentages across instances** within a class or across classes.
- [ ] If a maximum across instances is reported, label it exactly **`peak_engine_instance_utilization`** and include the adapter and class; it is a peak over instances, not adapter-wide utilisation.
- [ ] Report **adapter-wide utilisation as `unavailable`** unless a reliable aggregation method is established; never infer it, estimate it, or substitute VRAM occupancy.
- [ ] Keep VRAM metrics separate and named as memory occupancy; report engine-specific average/p50/p95/peak for every engine class.
- [ ] Keep VRAM metrics (`dedicated_vram_bytes`, `shared_gpu_memory_bytes`, `vram_used_permille`) separate and named as **memory occupancy**, never as busy time (`preview_perf.rs:82-84`).

#### CPU percentage convention

Cumulative times from `GetProcessTimes` (`preview_perf.rs:395,537`) and `GetSystemTimes` must be converted to a rate between successive samples; the convention must be explicit.

- [ ] Expose both conventions, or expose one with an unambiguous label — never a bare "CPU %":
  - `cpu_percent_per_core = delta_cpu_time / delta_wall_time × 100` — a multithreaded process may exceed 100 % (up to `100 × logical_processors`).
  - `cpu_percent_normalized = delta_cpu_time / (delta_wall_time × logical_processors) × 100` — 0–100 % of total machine capacity.
- [ ] Record `logical_processor_count` with every CPU sample (existing `SystemMemory.logical_processors` at `preview_perf.rs:376-378`) so a reported 180 % can be read correctly.
- [ ] Report the sample window duration and the raw delta times so percentages are reproducible.
- [ ] Apply the same convention to Octavius process and each FFmpeg child; label which domain each value belongs to.
- [ ] **System-wide utilisation from `GetSystemTimes` must explicitly account for idle time:** `busy% = (total_time_delta − idle_time_delta) / total_time_delta × 100`. Kernel/user time alone must not be used as the system total.
- [ ] **Per-core PDH values are reported as per-core measurements** (`\Processor(*)\% Processor Time`); do **not** apply machine-wide logical-processor normalisation to them. Normalisation applies only to process/system-wide values where it is explicitly requested.
- [ ] Report all three domains separately: system-wide, per-core, and process; never infer one from another.

#### Sampling and reporting requirements

- [ ] Sample every **500 ms or 1 s**; fixed cadence, recorded timestamps (monotonic `preview_diag::now_ms()`, `preview_diag.rs:114-124`) so samples correlate with Stage A–D events and the frontend presentation trace.
- [ ] Dedicated bounded sampler (thread + capped ring), not per-frame hot-path work; no new per-frame logging.
- [ ] Report **average, p50, p95 and peak** for every metric; raw ring retained for correlation.
- [ ] Keep **720p and 4K workloads separate**; label cold vs warm.
- [ ] Compare **idle, import, playback, pause, seek, resize and historical preview** phases.
- [ ] Record GPU adapter **and measurement source** (DXGI / PDH counter path / `GetSystemTimes`) for each metric, plus the GPU **engine class** and CPU **percentage convention** used.
- [ ] If a GPU metric is unavailable on a driver, report **`unavailable`** with the reason. **Never estimate or substitute VRAM occupancy for GPU busy %.**
- [ ] Never report a summed GPU-engine percentage as an aggregate; follow the GPU engine aggregation policy above.
- [ ] Never report an unlabelled CPU percentage; follow the CPU percentage convention above.
- [ ] Keep this a separate telemetry artifact; join with `octavius_preview_perf_export` and the frontend trace by timestamp.
- [ ] Investigate native Windows performance counters and GPU Engine counters; **no Python, no Playwright**, no new external service.
- [ ] Any new dependency/feature (e.g. `Win32_System_Pdh`) must be justified in the commit message and reviewed before use.

#### Data-quality caveats to correct or label during instrumentation

- [ ] `committed_bytes` currently stores the commit limit; rename or fix to true committed bytes, or label it explicitly.
- [ ] `SelfUsage.thread_count` currently reports logical processors; replace with real thread count or rename.
- [ ] `GpuUsage.driver_version` is never populated; report unavailable rather than empty string.
- [ ] Short-lived one-shot ffmpeg children may die between samples — record spawn/exit cumulative CPU time from the child handle so they are not counted as zero.
- [ ] GPU Engine counters may be absent or need adapter-specific counter names; report unavailable per metric.

#### Child-process handle ownership

A PID alone cannot guarantee exit-time accounting. The decoder spawns and owns ffmpeg; the telemetry sampler only observes it.

- [ ] The **decoder's existing process owner keeps sole responsibility** for `wait()`/reaping the child (`kill_child_tree` = `kill()` + `wait()`, `decoder/src/ffmpeg.rs:68-72`; streaming child stored as `Stream.child`, `streaming/types.rs:181-202`). Telemetry must **never** call `wait()` on that child — no second competing wait owner.
- [ ] Telemetry samples a **duplicated handle** (Windows `DuplicateHandle` with the minimum query rights) or uses a decoder-provided read-only sampling callback. Any duplicated handle is closed by telemetry after the final sample; the decoder's original handle remains untouched.
- [ ] The decoder records spawn/exit cumulative CPU time and peak memory from its own child handle and publishes them to the sampler, so short-lived one-shot children that die between samples are still accounted for.
- [ ] Long-lived streaming ffmpeg children are sampled by PID/handle at the 500 ms–1 s cadence; one-shot children are accounted for at exit regardless of sampling cadence.
- [ ] Test both long-lived streaming FFmpeg and short-lived one-shot FFmpeg: verify no double-wait, no handle leak, exit-time CPU and peak memory present, and reaping still performed by the decoder.

### Phase 0 gate

- [ ] Release binary used; no debug-only number quoted as release truth.
- [ ] All nine contract metrics captured or blocker recorded.
- [ ] **System Resource Utilisation Baseline captured for every scenario, with per-metric source labels and explicit `unavailable` entries where needed.**
- [ ] GPU engine metrics reported per engine class and adapter; no unlabelled summed aggregate.
- [ ] CPU percentages labelled with their convention and logical-processor count; no bare "CPU %".
- [ ] Four resize hypotheses distinguishable: reconfigure/reattach; expected park with missing still request; lost/invalid callback; main-thread blockage.
- [ ] Cold vs warm reported separately.

**Commit boundary:** none (measurement), or one evidence-doc commit.

---

## Phase 1 — Restart-cause attribution (instrumentation only)

**Corrections applied:** explicit decision/spawn file scope; integer source-time; initial creation separated from restart; serde compatibility.

### File scope (explicit)

- [ ] `rust/export/crates/protocol/src/perf_decoder.rs` — schema fields + serde defaults.
- [ ] `rust/export/crates/decoder/src/streaming/types.rs` — cause type, counters, `FORWARD_DISCARD_MAX_FRAMES` (`types.rs:17`), live-window data.
- [ ] `rust/export/crates/decoder/src/streaming/windows.rs` — `ensure_live_shared` (`:336-546`), spawn (`:523`), `shared_covers` (`:645-656`).
- [ ] **`rust/export/crates/decoder/src/streaming/process.rs`** — `spawn_stream` (`:61-64`), seek args (`:121-139`), child spawn (`:167-169`), **restart counter (`:177-187`)**, `kill_stream` (`:205-222`).
- [ ] `rust/export/crates/decoder/src/streaming/tail.rs` — `prime_for_consumer` (`:133-156`).
- [ ] `rust/export/crates/decoder/src/streaming/provider.rs` — stall/fallback decision (`:474-491,541-576`).

Cause must be attached at the decision point and carried into `spawn_stream`; recording after the child runs loses it.

### Four time domains (must not be interchangeable)

| Domain | Meaning | Existing fields / sites |
|---|---|---|
| **Project timeline time** | Playhead position of the project/sequence | `FrameContext.time_ms` (`evaluation/src/types/frame.rs:15-17`), `EvaluatedFrame.time_ms` (`:52-53`), `MaskTimes.timeline_ms` (`clip_eval.rs:200`), ORPV `timestamp_us` (`preview_identity.rs:22`; written from playhead `time_ms` at `preview_loop/render.rs:532` and `state/render.rs:48-55`) |
| **Clip-local time** | Time relative to the clip's display start | `clip_time_ms = ctx.time_ms - clip.display.from` (`clip_eval.rs:168`), `MaskTimes.clip_ms` (`clip_eval.rs:195`), `clip_local_time_ms` (`octavius-core/src/time.rs:334-336`) |
| **Source-media time** | Position inside the media file after trim/speed/reverse | `SourceTime.local_ms` (`clip_eval/source_time.rs:15-21`), `MediaRef.local_time_ms` (`frame.rs:169`), `DecodeSample.source_ms`, `MaskTimes.source_ms` — a clip at project 10 s referencing source 40 s has `display.from=10000` and `trim.from=40000`; the decoder is sought with **40000** (`fast_path.rs:374-379,394`) |
| **Decoder PTS + timebase** | Timestamp attached to a decoded frame | `VideoFrame.pts_ms` (`decoder/src/types.rs:7-12`), `Shared.first_pts_ms` (`streaming/types.rs:150-171`), `last_pts_ms` from ffprobe (`ffmpeg.rs:57-59,303-346`) |

- [ ] Rename the ambiguous `timeline_us` field to `project_timeline_us`; never let it carry source-media time.
- [ ] Name source positions `source_media_us`, never `timeline_us` or `pts_us`.
- [ ] Keep `frame_index` opaque; `-1` means unknown. Never derive a source position from `fps`.
- [ ] Rename misleading perf fields additively: `requested_pts_ms` actually holds **source-media time** (set from `source_ms` at `fast_path.rs:83` and `requested_ms` at `windows.rs:30`); `first_pts_ms` actually holds the **stream seek position** in source time (`process.rs:159`). Add `requested_source_ms` and `stream_seek_source_ms` with serde defaults; retain old names as deprecated aliases. `returned_pts_ms` is a decoder PTS and stays named as such, with its synthetic nature documented.

```rust
/// Identity of the frame a paused still request wants. No fps-derived rounding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StillSourceRef {
    /// Project timeline position, in integer microseconds.
    pub project_timeline_us: i64,
    /// Source-media position handed to the provider, in integer microseconds.
    pub source_media_us: i64,
    /// Raw decoder PTS only when genuinely available (see below); None otherwise.
    pub decoder_pts: Option<DecoderPts>,
    /// Opaque source frame index; -1 when unknown.
    pub frame_index: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecoderPts {
    pub ticks: i64,
    pub time_base_num: i32,
    pub time_base_den: i32,
}
```

### Raw PTS availability (source-inspected — do not invent precision)

- [ ] `VideoFrame.pts_ms` is **not** a raw decoder PTS. One-shot decode sets it to the requested/clamped source time (`video_provider.rs:553-559,591-597,694-700,760-766`); the streaming reader synthesises `seek_ms + n × (1000/fps)` from a frame counter (`process.rs:307-326`) — a CFR assumption with no per-frame PTS.
- [ ] The only raw-PTS read is `ffprobe packet=pts_time` as `f64` seconds → `f64` ms for the **last packet** (`ffmpeg.rs:303-346`); no integer PTS/timebase reaches the decoder. Searches for `pts: i64`, `time_base`, `pts_us`, `pts_ticks` in `decoder/src` found none.
- [ ] Therefore `decoder_pts` is `None` with an explicit `precision = RoundedMsOrSynthetic` marker until a decoder protocol change carries real PTS. **Never convert an already rounded `pts_ms` to microseconds and imply precision was recovered.**
- [ ] An existing precedent for raw PTS + rational timebase is `MediaTime { pts, time_base_num, time_base_den }` (`mask-intel/src/time.rs:3-14`); reuse that shape rather than inventing a new one.
- [ ] Adding fields to `DecodeSample` is additive (it derives `Default`); adding a field to `VideoFrame` is source-breaking at every struct literal (`video_provider.rs:553,591,694,760`, `process.rs:320`, `image_provider.rs:51`, `prefetch.rs:217` and tests) — record as an unresolved design choice in §10 rather than assuming it is free.

### Event model — initial creation is not a restart

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecoderOpenKind {
    /// First live window for this provider. Not a restart, not a failure.
    Initial,
    /// Replacement of a previous stream, with its reason.
    Respawn(RespawnCause),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RespawnCause {
    RequestedSeek { from: StillSourceRef, to: StillSourceRef, generation: u64 },
    BufferStarved { silent_us: i64, underruns: u32, coverage_us: i64 },
    StaleWindow { coverage_us: i64, to: StillSourceRef, discarded_frames: u32 },
    DeadProcess { exit_code: Option<i32> },
}
```

- [ ] Cancellation/supersession is **not** a `RespawnCause`; recorded in `frames_superseded` / `cancelled_requests` (§4a).
- [ ] `Initial` increments `decoder_opened()` only; `Respawn(_)` increments `decoder_restarted()` only.

### Additive schema fields and compatibility

```rust
#[serde(default, skip_serializing_if = "Option::is_none")]
pub decoder_open_kind: Option<DecoderOpenKind>,
#[serde(default)]
pub target_project_timeline_us: i64,
#[serde(default)]
pub target_source_media_us: i64,
```

- [ ] Add `decoder_pts: Option<DecoderPts>` and `pts_precision: PtsPrecision` with serde defaults; `DecodeSample` derives `Default`, so this is additive.
- [ ] Bump `schema_version` in `PerfReport`.
- [ ] Older samples deserialize with `None` / `0`; no silent defaulting to a cause.
- [ ] Document: older readers ignore new fields; new readers treat missing cause as "unknown", never as a failure; old `requested_pts_ms`/`first_pts_ms` names remain as deprecated aliases (§ "Four time domains").

### Behavior-neutrality

- [ ] No change to spawn/kill decisions, `PREFETCH_CAP`, timeouts, or stream count.
- [ ] Restart counts identical before/after in the same workload.
- [ ] No new per-frame logging; only the existing 1024-ring and counters.

### Test cases

- [ ] Each cause forced and read back from ring; `Initial` never counted as restart.
- [ ] Integer fields round-trip through serde; no non-finite values.
- [ ] Older serialized sample without new fields deserializes; deprecated aliases resolve.
- [ ] Field-domain test: clip at project 10 s with `trim.from=40 s` → `project_timeline_us=10_000_000`, `source_media_us=40_000_000`; provider is sought to source time, never project time.
- [ ] **VFR test** (source PTS, seek mapping and gaps): use a VFR fixture (detection exists at `media_probe.rs:349-377`, flag `vfr: bool` at `:56-59`). Assert seek-to-source-time maps correctly across a PTS gap; assert frames either side of the gap are not assigned a synthetic constant-step PTS as if it were real; assert `decoder_pts = None` with the precision marker while raw PTS capture is absent. If true VFR PTS is required to pass, the test is **deferred with the decoder protocol change** recorded in §10 — it must not be made to pass by relabelling synthetic `pts_ms` as raw PTS.
- [ ] Cancellation produces no cause and no failure counter.
- [ ] Cause survives decision → `ensure_live_shared` → `spawn_stream` → counter.
- [ ] Targeted decoder binary → full decoder suite → independent source audit.

**Commit boundary:** one instrumentation commit. **Gate:** Phase 0 baseline before analysis is used to authorize Phase 3.

---

## Phase 2 — Still raster correction (highest-confidence fix)

**Corrections applied:** resolve the `MIN_RASTER_SCALE=0.4` contradiction; prove the quality cap is included; define Inspect honestly; use output equivalence for export verification.

### Resolution of the 0.4 contradiction (source-inspected)

| Fact | Evidence |
|---|---|
| `MIN_RASTER_SCALE = 0.4` | `preview_loop/types.rs:71` |
| It has **exactly one executable use** — the Full still branch | `state/core.rs:873-876`; only other references are a doc comment (`governor.rs:80`) and docs |
| Live and drag/attach use `DRAG_MIN_RASTER_SCALE = 0.25`, not 0.4 | `state/core.rs:870-872`; `preview_loop/render.rs:362-367`; constant at `types.rs:77` |
| The governor ladder is its own literal `[1.0,0.75,0.55,0.4]` | `governor.rs:9` |
| `out_w/out_h` **are** already quality-capped | UI caps via `applyPreviewQualityCap` (`native-preview-surface.tsx:297`) → `resizeNativePreview` (`native-preview-driver.ts:402-410`) → `octavius_preview_config` → `config.width/height`; Rust substitutes them when callers pass `0,0` (`state/render.rs:178-180`); scrub passes `0,0` (`native-preview-scrub.ts:521`) |

**Conclusion:** 0.4 is **not** a global quality floor; it is a stale floor on one still branch. With `need ≈ 0.189` for a 3840×2160 canvas delivered at 725×408, `need.clamp(0.4, 1.0)` yields 1536×864 — exactly the contradiction. The floor must be removed from the still path.

### Three explicit quality levels

| Level | Raster | Decode edge | Meaning (must be reported honestly) |
|---|---|---|---|
| `Delivered` (default) | capped delivered geometry | existing 1920 cap | Normal paused preview |
| `InspectRaster` | full canvas (3840×2160) | existing 1920 cap | "Full compositor raster over capped decode" — **upscaled, not full source fidelity** |
| `InspectSource` | full canvas | source-native (requires raising the clamp) | True full-fidelity inspection; new stream required because decoded stream dimensions are fixed once open (`decoder/src/types.rs:431-434`); slower |

- [ ] Keep the 1920 cap for normal playback and `Delivered`.
- [ ] Define `InspectRaster` now; defer `InspectSource` to a separate, measured requirement (no silent implication that Full raster = full source fidelity).
- [ ] No `"inspect"` reason exists today; reasons are `"drag"|"attach"` and a default branch covering `"transport"|"seek"|"revision"|"manual"|"snapshot"|"export"` (`native-preview-scrub.ts:81-82`, `state/render.rs:196-204`). Add an explicit typed quality parameter rather than overloading reason strings.

### Corrected policy

```rust
pub(crate) fn still_raster_scale(
    quality: StillQuality,          // Delivered | InspectRaster
    out_w: u32, out_h: u32,
    canvas_w: u32, canvas_h: u32,
) -> f64 {
    if quality == StillQuality::InspectRaster {
        return 1.0;                 // canvas-sized compositor raster
    }
    // `need` is already the quality-capped delivered geometry / canvas.
    // Contain/fit policy: BOTH axes fit inside the delivered geometry.
    // max() would cover one axis (3840x2160 into 800x400 => 800x450).
    let need = (out_w.max(1) as f64 / canvas_w.max(1) as f64)
        .min(out_h.max(1) as f64 / canvas_h.max(1) as f64)
        .min(1.0);
    need                            // NO MIN_RASTER_SCALE floor
}

// Provisional gestures also follow delivered geometry (capped at Half for speed):
// Some("drag") | Some("attach") => need.min(PreviewQuality::Half.scale()),
```

- [ ] **Verified rationale:** the Program Monitor's default display mode is `fit = min(fitW, fitH)` (contain/letterbox, `preview-geometry.ts:101-145`, default at `:34`); it does not require the raster to cover the panel. The existing `max()` in `state/core.rs:862-864` and `preview_loop/render.rs:355-357` is a cover-style policy, **not** the bound this plan promises. This change affects the still path only; the live path is out of scope. In `"fill"` (cover/crop) mode a cover-style raster may be preferable — that is a separate measured decision, not an excuse to keep `max()` while promising contain.
- [ ] Remove `MIN_RASTER_SCALE` from all executable use; leave the constant only if the governor doc needs it.
- [ ] Do **not** change decode edge (`state/render.rs:236-241`) or the signature of `raster_size`.
- [ ] `raster_size` preserves aspect ratio (`octavius-playback/src/scene/rendering.rs:167-174`); it clamps to ≥1 px.
- [ ] Verify the cap assumption: still requests must pass `0,0` so the capped config is authoritative. Add a `debug_assert` and a test for nonzero callers; if any caller passes explicit dimensions, apply the same cap in Rust before computing `need`.
- [ ] Effects, masks, transforms, colour, transitions unchanged — only raster dimensions differ.
- [ ] Export verification: compare decoded frames / rendered output equivalence, **not byte-identical files** (encoder metadata and nondeterminism make byte equality unreliable).

### Test cases

- [ ] 3840×2160 canvas, delivered 725×408 → raster ≈725×408 (≈1,183,200 bytes, not 33,177,600) because the two aspect ratios nearly match; assert `raster_w <= out_w` **and** `raster_h <= out_h`.
- [ ] 720×1280 canvas, delivered 252×449 → raster ≈252×448 (contain), not 252×449 from a cover-style max.
- [ ] Matching aspect ratios: raster ≤ delivered on both axes with no letterbox loss.
- [ ] Wider delivered region (800×400 from 3840×2160): raster ≈711×400, **not** 800×450.
- [ ] Taller delivered region (400×800 from 3840×2160): raster ≈400×225.
- [ ] Landscape canvas inside portrait panel and portrait canvas inside landscape panel: both assert `raster_w <= out_w && raster_h <= out_h`.
- [ ] Gesture/drag and attach also never exceed delivered geometry.
- [ ] `InspectRaster` → 3840×2160 raster with 1920 decode; report explicitly as upscaled.
- [ ] Aspect ratio correct for portrait and landscape.
- [ ] Visual/frame equivalence against current Full raster at same delivered size.
- [ ] Export output equivalence check.
- [ ] Targeted tests → affected crate suite → independent audit of all raster call sites.

**Commit boundary:** one policy commit. **Gate:** Phase 0 baseline.

---

## Phase 3 — Coverage-driven bounded prefetch (conditional)

**Corrections applied (v3):** hard ceiling vs coverage contradiction resolved explicitly; throughput participates and a sustained deficit is reported; unique allocation accounting; frame latency and sustained throughput recorded separately.

### Gate

Proceed only if Phase 1 release evidence shows `BufferStarved` respawns dominate and coverage is below the frame deadline.

### Hard ceiling vs coverage target (explicit resolution)

**The hard maximum frame count remains `PREFETCH_CAP = 8` (`decoder/src/streaming/types.rs:13`) in this change.** Raising it is a **separate, evidence-gated decision**; it is not smuggled in with the adaptive policy.

- [ ] At 25 FPS, 8 frames = 320 ms. Therefore **800 ms of coverage is NOT achievable under the current ceiling** (800 ms needs 20 frames at 25 FPS). The plan makes no such claim.
- [ ] `DECODER_MAX_COVERAGE_US` remains a provisional *aspiration* clamped by the ceiling: `effective_max_coverage_us = min(DECODER_MAX_COVERAGE_US, hard_max_frames × frame_duration_us)`.
- [ ] Report both the requested coverage target and the achievable coverage after clamping; never report an unachievable target as a result.
- [ ] Only release evidence showing sustained underrun at 320 ms can justify a later change to the hard maximum; that change gets its own commit and its own memory-bound analysis.

### Four capacity concepts (kept separate)

| Concept | Meaning | Value in this change |
|---|---|---|
| Hard maximum frame count | Safety ceiling; never exceeded | **8** (`PREFETCH_CAP`, unchanged) |
| Dynamic target frame count | Computed from coverage, throughput and jitter | computed; ≤ hard max |
| Memory-derived maximum | From unique actual retained allocations | computed; ≤ hard max |
| Desired coverage duration | Microseconds of source time to keep ahead | clamped by hard max and memory |

`effective_cap = min(hard_max_frames, memory_max_frames, target_frames)`.

### Actual memory accounting (unique allocations only)

`source_w * source_h * 4` is wrong: frames are retained at **scaled decode dimensions** (`preview_stream_dimensions_with`, max edge 1920; `process.rs:65,165,295-327`), so a 4K source yields ~1920×1080 ≈ 8.3 MB/frame, not 33 MB.

- [ ] Size frames from `VideoFrame.data.len()` (`returned_bytes`, `perf_decoder.rs:54-58`; set at `windows.rs:46`, `fast_path.rs:97`).
- [ ] Count **unique** allocations: deduplicate by allocation identity (frame buffer address / `Arc::as_ptr`) so a `VideoFrame` visible through more than one owner is counted once. The shared `Arc<Shared>` control block itself is one allocation, not one per owner.
- [ ] Include all owners: `Shared.buf` (`streaming/types.rs:132`), `StreamingVideoProvider.cache` (`types.rs:221`), `PrefetchBuffer` deque (`prefetch.rs:14,33`), and in-flight `vec![0u8; frame_bytes]` per reader (`process.rs:306`).
- [ ] Decoder process memory and NVDEC surfaces are a **separate pool**, reported separately, not folded into the frame budget.
- [ ] The 256 MB GPU cache budget (`gpu/src/resource_budget.rs:26,32`) is **not** the decoder budget.

### Two distinct decoder measurements (do not substitute one for the other)

- [ ] **Frame latency:** time to produce one individual frame (`decode_us`, p50/p95/p95−p50 jitter).
- [ ] **Sustained throughput:** frames produced over a measured window, from `DecodeSample` event timestamps (`frames / window_s`), with window length and sample count recorded.
- [ ] Both are recorded in the perf ring; jitter does not stand in for throughput.

### Sustained throughput gate

```rust
// Provisional — MUST be replaced by Phase 0 + Phase 1 measurements.
pub const DECODER_FRAME_BUDGET_BYTES: usize = 64 * 1024 * 1024;
pub const DECODER_MIN_COVERAGE_US: i64 = 120_000;   // provisional
pub const DECODER_MAX_COVERAGE_US: i64 = 800_000;   // aspirational; clamped by ceiling

// 1. VALIDATE FIRST — nothing below may divide by or convert an invalid rate.
if !timeline_fps.is_finite() || timeline_fps <= 0.0 {
    report(InvalidTimelineFps { timeline_fps });
    return; // no frame_duration, coverage, target_frames or cap computation
}

// 2. Validate the measurement window independently of timeline FPS.
if !measured_window_s.is_finite() || measured_window_s <= 0.0 {
    report(InvalidMeasurementWindow { measured_window_s });
    return; // no throughput, jitter-derived coverage or target frames
}

// 3. Only now derive frame duration and throughput.
frame_duration_us  = 1_000_000 / timeline_fps;
throughput_fps     = produced_frames / measured_window_s;

// 4. Throughput deficits FIRST: neither needs jitter; never grow the buffer.
if throughput_fps <= 0.0 {
    report(InsufficientDecodeThroughput {
        state: ZeroThroughput,
        throughput_fps: 0.0, timeline_fps,
        measured_window_s, sample_count,
        // deficit_ratio OMITTED: division by zero is undefined
    });
    return; // no jitter or coverage computation for a stalled decoder
}
if throughput_fps < timeline_fps * (1.0 - DEFICIT_TOLERANCE) {
    // multiplier REQUIRED to meet the target, NOT the percentage shortfall.
    let deficit_ratio = timeline_fps / throughput_fps;
    report(InsufficientDecodeThroughput {
        state: SustainedBelowDemand,
        throughput_fps, timeline_fps, deficit_ratio,
        measured_window_s, sample_count,
    });
    return; // buffering cannot fix a permanent throughput deficit
}

// 5. Jitter requires enough real samples. UNAVAILABLE NEVER enters coverage math.
if sample_count < MIN_JITTER_SAMPLES {   // provisional; set from Phase 0
    report(InsufficientJitterSamples { sample_count, required: MIN_JITTER_SAMPLES });
    // Default policy: stop. No jitter-derived coverage, target_frames or cap.
    return;
    // Optional fallback ONLY if separately enabled and explicitly reported:
    // desired_us = FALLBACK_COVERAGE_US;  // independent of jitter
    // report(JitterFallbackUsed { policy, desired_us });
}
jitter_us          = p95(decode_us) - p50(decode_us);
desired_us         = clamp(frame_duration_us + jitter_sink_term(jitter_us) + sink_slack_us,
                           DECODER_MIN_COVERAGE_US, DECODER_MAX_COVERAGE_US);
coverage_us        = min(desired_us, hard_max_frames * frame_duration_us,
                         memory_max_frames * frame_duration_us);
target_frames      = ceil(coverage_us / frame_duration_us);
effective_cap      = min(hard_max_frames, memory_max_frames, target_frames);
```

- [ ] `deficit_ratio = timeline_fps / throughput_fps` is the **throughput multiplier required** to meet the target (e.g. 25/18 = 1.39×), **not** the percentage shortfall; label it explicitly in the report.
- [ ] Validate `measured_window_s` **before** computing throughput: require finite and strictly positive; otherwise report `InvalidMeasurementWindow` and return without throughput, jitter-derived coverage or target-frame calculation.
- [ ] Require at least `MIN_JITTER_SAMPLES` (provisional, set from Phase 0) before reporting p50/p95 jitter. Empty or insufficient samples produce `InsufficientJitterSamples`; the calculation **returns** — no `jitter_sink_term`, no `desired_us`, no `target_frames`, no `effective_cap`. Never assign `UNAVAILABLE` to a numeric jitter variable and pass it onward.
- [ ] A fallback coverage policy is allowed only if it is **independent of jitter**, enabled explicitly, and reported as `JitterFallbackUsed` with the policy name and resulting `desired_us`. It is not the default.
- [ ] If throughput is zero (startup, stalled process, or a window with no decoded frames), report `ZeroThroughput`: never divide by zero, never emit infinity/NaN, omit `deficit_ratio`, and keep `measured_window_s` and `sample_count` in the report.
- [ ] Reject invalid or non-positive timeline FPS before any calculation; record `InvalidTimelineFps`.
- [ ] Never increase buffering in either deficit state.

Inputs: sustained throughput, timeline FPS, measured buffer coverage µs, decode jitter, unique retained bytes, playback position and seek direction (forward vs backward changes discard behaviour), and timeline-tail lead (`lead_frames_for`, `MAX_LEAD_FRAMES=4`, `PRESENT_SLACK_US=16_000`).

- [ ] All numerical limits (`64 MB`, `120–800 ms`, tolerance) remain **provisional until release evidence** supports them.
- [ ] Backpressure condvar preserved (`process.rs:297-305`); no busy loop.
- [ ] Kill/respawn policy unchanged; only retained depth changes.

### Test cases

- [ ] Effective cap never exceeds any of the four concepts; at 25 FPS with cap 8, reported coverage ≤ 320 ms.
- [ ] A request for 800 ms is reported as clamped, never as achieved.
- [ ] Peak unique retained bytes ≤ decoder budget at 1920×1080 and 3840×2160; no double-counting of shared buffers.
- [ ] Frame latency and sustained throughput recorded as separate measurements.
- [ ] Synthetic test with throughput 18 FPS vs timeline 25 FPS → `InsufficientDecodeThroughput(SustainedBelowDemand)`, `deficit_ratio = 1.39` labelled as a required multiplier, cap does not grow.
- [ ] Zero-throughput window (no decoded frames) → `ZeroThroughput`, no `deficit_ratio`, no infinity/NaN, window and sample count present, cap does not grow.
- [ ] Invalid timeline FPS (0, negative, +/−infinity, NaN) → `InvalidTimelineFps` **before any computation**; assert no frame-duration division, coverage, target-frame or cap calculation is entered (instrumented counter stays zero), and no NaN/infinity reaches the ring.
- [ ] Invalid measurement window (0, negative, infinity, NaN) with otherwise valid FPS → `InvalidMeasurementWindow`; assert no throughput division, no jitter coverage and no target-frame computation is entered.
- [ ] Empty and below-threshold jitter sample sets → `InsufficientJitterSamples`; assert `jitter_sink_term()` is never called, no `desired_us`/`target_frames`/`effective_cap` is computed, and no fabricated coverage target reaches the ring.
- [ ] Zero-throughput and sustained-below-demand states are reported **before** jitter evaluation; no coverage calculation runs in either state.
- [ ] Coverage stays within clamped bounds under steady playback.
- [ ] VFR source and backward seek handled.
- [ ] Seek still drops obsolete frames; no stale frame served.
- [ ] Restart count does not increase versus baseline.
- [ ] Targeted decoder tests → full decoder suite → memory-ownership audit.

**Commit boundary:** one buffering commit. **Gate:** Phase 1 evidence + Phase 0 baseline.

---

## Phase 4 — Asynchronous, generation-safe still acquisition (conditional, highest risk)

**Corrections applied (v3):** obsolete **in-flight** blocking operations resolved; four cancellation layers distinguished; selected design compatible with the existing provider architecture; rapid-seek and adversarial-ordering tests added.

### Gate — design before code

A concurrency design specification must be written and reviewed before implementation. Do **not** solve this by spawning one blocking task per seek.

### Available concurrency primitives (source-inspected)

- Desktop `Cargo.toml:54`: `tokio = { features = ["time","fs","io-util"] }` — no `rt`, `sync`, `macros`; Tauri owns the runtime. `tokio-util = "0.7"` (`:110`).
- Blocking IPC work uses `tauri::async_runtime::spawn_blocking` (e.g. `commands/preview.rs:546`).
- No `rayon`, no `Semaphore`, no `ThreadPool`, no `tokio::spawn` in desktop/decoder source.
- Existing pattern: dedicated `std::thread::Builder` workers plus bounded ring; warmer drains a request queue and parks 25 ms (`preview_loop/warmer_and_rebuilder.rs:24-85`). Reusable `PreviewWaker` provides generation + condvar + deadline waits (`preview_pipeline/waker.rs:20-98`).

### Cancellation layers (a flag alone is NOT sufficient)

| Layer | What it cancels | Existing mechanism | Limitation |
|---|---|---|---|
| 1. Pending request | Queued, not yet started | Remove from bounded queue; `cancelled_requests` counter | Does nothing for a running call |
| 2. In-flight request | Logical render request | Existing still token `cancel_flag_for_still()` / `cancel_still_render()` (`state/render.rs:222-226`) checked at stage boundaries before/after `get_frame` (`renderer/src/timeline/clips.rs:69-71,120-139`) | **Does not abort the synchronous `get_frame()` itself** |
| 3. Decoder operation | The blocking child/wait | One-shot: `set_cancel_flag(Some(Arc<AtomicBool>))` (`decoder/src/types.rs:570`, `video_provider.rs:848-854`) → polled every 10 ms in `run_ffmpeg_bounded` → `kill_child_tree` (`ffmpeg.rs:111-157,68-72`). Streaming wait: flag checked at entry and each 250 ms cvar slice (`provider.rs:249-255,466-473,503-509`) | Streaming cancel path calls `park_stream()` which **kills the shared playback child** (`provider.rs:529-542`, `process.rs:30-48,205-217`). The still path therefore deliberately does **not** install its token into shared providers (`state/render.rs:346-349`, `state/core.rs:721-726`). |
| 4. Publication | A completed result | Newest-wins gate by `request_id`/generation/revision/provider/source-time | Must also prevent an obsolete result from being shown while a newer one is pending |

- [ ] **Never** install a still's cancel token into the shared snapshot providers. Cancelling a still must not kill the playback decoder.
- [ ] No command channel exists to reposition or interrupt a live ffmpeg child (`decoder/src/streaming.rs:32-38`); stdin is null (`process.rs:135`). The only interrupts are flag→kill (private child) or flag→break wait (shared child, without killing it).
- [ ] An `Arc<AtomicBool>` does not itself interrupt anything: it works only because `run_ffmpeg_bounded` **polls** it. Do not claim cancellation where no polling/wakeup exists.

### Selected design (compatible with the existing provider)

- [ ] Dedicated bounded queue, single consumer (existing-worker pattern), **not** per-seek task spawn. Maximum concurrent blocking operations: **1**.
- [ ] **Definitive primary rule — shared lookup is strictly non-blocking.** Try `try_get_frame_for` on the already-warm shared provider. If the target is covered, publish. If not covered, go **immediately** to the private fallback below. A still never blocks on the shared provider's `get_frame`.
- [ ] **Private fallback path (the only blocking path):** use a **private, cancellable** one-shot provider (precedent: `single_frame_fallback`, `process.rs:262-289`). Install the request's own flag; supersession kills **that private child only** via the existing 10 ms poll. Never kill the shared child.
- [ ] **Secondary shared-wait path is not permitted by default.** It may be added only if separately justified in the concurrency design spec, demonstrably bounded, and cancellable **without** calling `park_stream()` or terminating the shared playback decoder (e.g. flag break at the next 250 ms cvar slice, `provider.rs:466-473,503-509`, leaving playback's child alive). Until that justification exists, there is exactly one blocking path: the private fallback.
- [ ] Maximum blocking duration: bounded by the existing `FFMPEG_DECODE_TIMEOUT = 15 s` (`ffmpeg.rs:66`) per attempt; the still request's own deadline is **provisional and must be set from Phase 0/1 evidence**, always shorter than that bound. On deadline, kill the private child, reject the result, release the worker.
- [ ] Newest request never waits several seconds behind obsolete work: superseding request C immediately marks in-flight A obsolete and sets A's **private** flag; A's result is rejected at publication. C is processed as soon as the worker is released; A and B can never publish.
- [ ] Queue-full policy: newest wins — drop oldest superseded pending; if all pending are newer than the incoming request, drop the incoming one and increment `cancelled_requests`; never block the render thread.
- [ ] Explicit ownership: request holds provider identity (`provider_key_for`, `evaluation/src/types/frame.rs:140-161`) and an `Arc` to the cached provider; private fallback owns its own provider/child; frame buffers move into the result slot.
- [ ] Priority separation: live playback served first; still executor parks while live underrun is active (counter recorded).
- [ ] Result lifetime: owned by the publication gate, dropped on rejection.

### Rapid-seek scenario (required behaviour)

1. Request A (5 s) starts a private, cancellable decode.
2. Request B (15 s) supersedes A → A's flag set, pending B queued.
3. Request C (25 s) supersedes B → only C remains pending; A's **private** child is killed at the next 10 ms poll. The shared playback decoder is never touched. (If the separately justified secondary shared-wait path is ever added, its wait is aborted at the next 250 ms cvar slice without `park_stream()`.)
4. A and B produce no publication; C is processed next. No unbounded task creation; playback decoder survives.

### Cancellation completion bound

Setting a flag is not completion. The 10 ms poll interval is only the *detection* cadence; it does not bound process teardown, reaping or worker release. Define and record these timestamps for every superseded request:

| Timestamp | Meaning |
|---|---|
| `cancel_requested_us` | Supersession decision recorded |
| `cancel_observed_us` | Flag detected by the decoder poll or cvar wakeup |
| `child_terminated_us` | `kill_child_tree` issued / child exited |
| `child_reaped_us` | `child.wait()` completed; no zombie |
| `worker_released_us` | Blocking operation ended **and** the private child is confirmed terminated and reaped — the worker is safe to reuse |
| `worker_quarantined_us` | Cleanup exceeded its bound; worker marked `Quarantined`/`Unavailable` and NOT reused |
| `next_request_start_us` | C begins processing |

- [ ] Report `cancel_to_worker_release_us = worker_released_us − cancel_requested_us` and the full interval table in the perf artifact.
- [ ] Require a **bounded** cancellation-to-release duration; the limit is **provisional until Phase 0/1 evidence**, and must be far shorter than the 15 s `FFMPEG_DECODE_TIMEOUT`, which is only an outer safety limit, **not** an acceptable rapid-seek recovery target.
- [ ] No unbounded `join()` or pipe wait: use the existing bounded join pattern (`JOIN_SLICE = 10 ms`, `JOIN_BUDGET = 3 s`, `warmer_and_rebuilder.rs:190-201`) or equivalent.
- [ ] **A worker is released only after its blocking operation has ended and its private child is confirmed terminated and reaped.** A cancellation flag set, or a join that merely timed out, does NOT constitute release.
- [ ] If cleanup exceeds the bound, mark the worker **`Quarantined` / `Unavailable` and do not reuse it** while the old child may still be active. Record the timeout and cleanup failure explicitly (`worker_quarantined_us`), never silently reuse the worker.
- [ ] Recovery path: confirm termination/reaping of the old child, then restore the worker to service. If that cannot be established, report a **`StillAcquisitionUnavailable`** failure for the service rather than starting another blocking operation on a possibly occupied worker.
- [ ] Reaping is mandatory: a superseded private child must not be left as a zombie.
- [ ] Test repeated rapid A → B → C seeks and assert every interval is present and within the bound; assert the shared playback decoder is untouched.

### Request identity — which sequence, precisely

`sequence` in `FrameIdentity` is **monotonic per published frame for the whole attachment** (`preview-context.ts:44-54`, field comment at `:50-51`) and changes on transport ticks. Therefore:

- [ ] **Do not** use `sequence` to decide whether a paused still is obsolete — a valid still would be invalidated by an unrelated transport event.
- [ ] `sequence` is used **only** for publication ordering after admission (matching `evaluateFrame`, `preview-context.ts:166-174`).
- [ ] Obsolescence uses: `request_id` (newest-wins), `generation` + `revision` (stable epochs, `state/core.rs:142-150`), `provider_key` (media identity), and `StillSourceRef` (project/source-time identity).
- [ ] Admission verifies provider identity **and** source-media identity before publication; `generation` is bumped on transitions, never on 8 ms clock ticks.

```rust
pub struct StillRequest {
    pub request_id: u64,
    pub generation: u64,
    pub revision: u64,
    pub provider_key: String,
    pub source_ref: StillSourceRef,
    pub quality: StillQuality,       // Delivered | InspectRaster
    pub cancel: Arc<AtomicBool>,     // private fallback child only; never the shared provider
    pub correlation: Correlation,    // preview_diag.rs:116
}
```

### Six invariants (all must be tested)

- [ ] Only the newest request can publish (by `request_id`, `generation`, `revision`).
- [ ] An obsolete request cannot overwrite a newer frame.
- [ ] Cancellation cannot terminate a shared decoder needed by playback.
- [ ] A failed seek retains the last valid frame (`native-preview-scrub.ts:529-536`).
- [ ] Replacing the media asset invalidates the old asset's presentation identity.
- [ ] Paused inspection can still request a high-quality frame (`InspectRaster`, no render-thread block).

### Test cases

- [ ] Overlapping requests: older completes last → rejected.
- [ ] **Rapid successive seeks (5 s → 15 s → 25 s) under adversarial completion ordering:** A's private child is flagged/killed, B never publishes, C publishes; worker released once; no per-seek task spawn.
- [ ] **In-flight supersession:** flag set while a private decode is blocked; child dies within the polling bound; no orphan or zombie child; result rejected.
- [ ] **Cancellation completion:** all timestamps recorded; `cancel_to_worker_release_us` within the provisional bound; no unbounded join/pipe wait; repeated A→B→C seeks all pass; shared decoder untouched.
- [ ] **Delayed-termination child:** a child that ignores termination long enough to exceed the cleanup bound causes `Quarantined`, not reuse; concurrency limit of one blocking operation is never violated; timeout is recorded; recovery requires confirmed reaping or `StillAcquisitionUnavailable`.
- [ ] **Shared-wait supersession:** abort at the next 250 ms cvar slice **without** `park_stream()`; playback decoder remains alive and continues producing frames.
- [ ] Cancel during live playback → stream unaffected; no `kill_stream`/`kill_child_tree` on the shared child.
- [ ] Failed/cancelled seek → last valid frame displayed, no black screen.
- [ ] New media asset mid-flight → old result rejected by identity.
- [ ] Queue-full policy never blocks render thread; counters accurate.
- [ ] Maximum blocking duration: request deadline enforced; worker released; result rejected.
- [ ] `InspectRaster` returns canvas-sized raster without blocking the **render thread**; the bounded still worker may legitimately be occupied by its private decode.
- [ ] Fresh-process recovery after cancellation.
- [ ] Adversarial concurrency audit: "what silent frame loss is still possible?"

**Commit boundary:** contract commit, then caller-migration commit (separate). **Gate:** approved concurrency design spec + Phases 0–3.

---

## Phase 5 — Monitor presentation reliability + frame-deadline policy

**Corrections applied (v3):** retained pixels are explicitly distinguishable from a valid current presentation; decision function is state-aware; deadline relative to intended presentation time; audio master not blanket permission; H1 regression preserved.

### 5a. Identity ownership — retained pixels are not current validity

Four distinct things must be represented separately. A physically visible old image is **not** a valid preview of the new media.

| Concept | Field | Meaning |
|---|---|---|
| Last successfully displayed image | `last_displayed: DisplayedImage` | The pixels actually uploaded (`noteFramePresented`, `webgpu-preview-canvas.tsx:300-303`) |
| Current expected presentation | `expected: Option<PreviewFrameRequestIdentity>` | Covers **both** discrete still requests and continuously advancing live playback frames |
| Current expected composition | `expected_composition: Option<CompositionRequestIdentity>` | Authoritative composition identity for the current presentation |
| **Asset validity** | `last_displayed.valid_for_current_asset: bool` | Displayed composition **structure** belongs to the currently expected composition structure |
| **Frame validity** | `last_displayed.valid_for_current_request: bool` | Image matches the currently requested source position/frame — can be **false while asset validity remains true** |
| Obsolete retained image | `!valid_for_current_asset` | Visible pixels whose composition **structure** no longer matches the current expected structure |

```rust
struct DisplayedImage {
    /// Authoritative: full accepted composition identity of these pixels.
    composition: CompositionIdentity,
    /// Optional diagnostic metadata for genuinely single-provider frames only.
    provider_key_diagnostic: Option<String>,
    /// False when the displayed composition structure belongs to an earlier
    /// composition. Pixels stay, but it is not the current asset's preview.
    valid_for_current_asset: bool,
    /// False when the image is not the frame currently requested —
    /// e.g. after a seek within the SAME clip, or as playback advances.
    /// Pixels stay visible, but it is not a current-frame match.
    valid_for_current_request: bool,
}

enum MonitorPresentation {
    NeverReceived,
    FirstFramePending { request_id: u64 },
    Displaying { image: DisplayedImage },
    Obsolete    { image: DisplayedImage }, // visible but not current
    Failed      { reason: String, image: Option<DisplayedImage> },
}
```

Existing signals: `WebGPUPreviewStatus = "idle"|"waiting"|"live"|"failed"` (`webgpu-preview-state.ts:13-21`); `PreviewSurfaceState` uses `lastFrameAt` with 0 → `"waiting"` (`native-preview.ts:404-424`, comment at `:417-422`: "Presence of a past frame record is NOT proof of a working monitor"); `texWidth === 0` early return (`preview-blit-renderers.ts:443-450`); `evaluateFrame` returns false when `!observed` (`preview-context.ts:166-174`).

- [ ] Add state, `last_displayed` and the validity flag to `webgpu-preview-state.ts` and to `PresentationSample` (`presentation-trace.ts:24-45`), so DevTools can see that visible pixels are obsolete.
- [ ] Retain pixels on seek/resize/reconfigure — there is no `clearRect` today; preserve that.
- [ ] An obsolete image may remain physically visible, but diagnostics/UI must label it "previous asset" and it must not satisfy "current asset has a valid preview".
- [ ] **Invalidate presentation identity on every composition transition, not only an explicit asset-replacement command.** Whenever the current expected composition **structure** changes (clip change, asset replacement, timeline navigation/seek into another clip, media relink, or a relevant project revision), compare it with `last_displayed.composition.structure`; if they differ, transition to `Obsolete`. A single `provider_key` is never the comparison key for a composed frame.
- [ ] Retain the pixels, but never count an obsolete image as a valid preview of the new composition.
- [ ] Restore `Displaying` **only** when a frame whose full `CompositionIdentity` matches the current expected composition (exact structure plus per-dependency source positions) is successfully accepted and uploaded (`noteFramePresented`, `webgpu-preview-canvas.tsx:300-303`).
- [ ] **Asset validity and frame validity are independent.** On a seek within the same clip (provider unchanged), `valid_for_current_asset` may remain true while `valid_for_current_request` becomes false because the displayed frame no longer matches the requested source position.
- [ ] Keep those pixels visible, but do not classify them as a current-frame match; report both flags in diagnostics.
- [ ] The same rule applies during playback, where the requested source position advances continuously: a held frame is asset-valid but not request-valid until the matching frame is accepted.
- [ ] Restore `valid_for_current_request` only after accepting and uploading the matching replacement for the current request; a stale frame must never set it.
- [ ] An explicit new-asset command remains a valid reset trigger (`native-preview.ts:431-434`) but is not the only one.
- [ ] Distinguish "intentionally empty" from "frame lost"; never clear the canvas to signal a state change.

#### Frame request identity contract

`StillRequest` is the Phase 4 **acquisition** request; it is not a universal playback identity. Define one expected-presentation identity covering both cases:

```rust
/// Authoritative expected-presentation identity. BOTH still and live requests
/// use this same composition-level definition; a single provider_key is only
/// a convenience for single-provider operations, never the monitor identity.
struct CompositionRequestIdentity {
    kind: PreviewContextKind,           // Live | PausedStill | ...
    context_id: u64,
    generation: u64,
    revision: u64,
    /// Exact composition STRUCTURE: clip instances, providers, trims and
    /// mapping identity. Per-frame position is NOT part of this set.
    structure: Vec<CompositionStructureEntry>,
    /// Expected source-media position for EVERY dependency, keyed to the
    /// corresponding exact structure entry (Layer 2 of the matching rule).
    requested_positions: EvaluatedFramePosition,
    /// Project timeline time is retained for SCHEDULING AND DEADLINES ONLY.
    /// It is never a substitute for per-dependency source positions.
    requested_project_timeline_us: i64, // scheduling/deadlines only
    // No singular requested_frame_index here: composition-level order is
    // carried by the ORPV FramePublishIdentity/sequence, and source-frame
    // matching lives in the per-dependency requested_positions below.
    sequence_at_decision: u64,          // ordering only, NOT a match condition
}

/// (clip_id, provider_key, trim_from_ms, trim_to_ms, source_mapping_id)
struct CompositionStructureEntry { /* exact-match fields from evaluated MediaRefs */ }

enum PreviewFrameRequestIdentity {
    /// Discrete paused-still acquisition; wraps the composition identity and
    /// keeps StillRequest's acquisition fields (request_id, cancel, etc.).
    Still { acquisition: StillRequest, expected: CompositionRequestIdentity },
    /// Continuously advancing live-playback target.
    Live(CompositionRequestIdentity),
}
```

- [ ] `StillRequest.provider_key` and any single-provider fields remain **convenience/acquisition metadata**; authoritative matching always uses `CompositionRequestIdentity`.

Available candidate identity fields are the ORPV v2 contract: `context_kind` (Live=1, PausedStill=2, CachedPreview=3, HistoricalVcs=4), `context_id`, `generation`, `revision`, `sequence`, `timestamp_us` (project-timeline time) and `frame_index` (`preview_identity.rs:17-24,57-93`). `provider_key` is **not** in the wire header.

#### Composition identity (source-verified — do not guess)

A published frame is a **composition**, not a single media provider: `EvaluatedFrame` holds `clips: Vec<EvaluatedClip>` (`evaluation/src/types/frame.rs:52-58`), each with its own `MediaRef { provider_key, local_time_ms, trim_from_ms, trim_to_ms }` (`:163-184`), the render graph emits one `RenderNode::Media` per visible clip (`render-graph/src/builder.rs:454-486`; `renderer/src/pipeline.rs:970-999` counts `media_inputs`), while `FramePublishIdentity` carries only context/generation/revision/frame_index/timestamp_us (`preview_identity.rs:84-93`). Therefore one `provider_key` **cannot** identify a composed frame.

Define a composition-level identity used identically by expected and candidate:

```rust
struct CompositionIdentity {
    publish: FramePublishIdentity, // kind, context_id, generation, revision, frame_index, timestamp_us
    sequence: u64,
    /// Layer 1 — exact composition STRUCTURE (no per-frame source position):
    /// (clip_id, provider_key, trim_from_ms, trim_to_ms, source_mapping_id).
    structure: Vec<CompositionStructureEntry>,
    /// Layer 2 — per-frame source position from the EVALUATED mapping:
    /// frame_index when known; otherwise bounded source-media position.
    frame_position: EvaluatedFramePosition,
}

/// Layer 2 is a SET keyed by exact structure entry, never one project timestamp.
struct EvaluatedFramePosition {
    /// One entry per composition structure entry.
    per_dependency: Vec<DependencyPosition>,
}

struct DependencyPosition {
    /// Exact structure entry this position belongs to.
    structure_index: usize,
    /// SOURCE-frame identity of this individual dependency, NOT the ORPV
    /// composition frame_index. -1 when no genuine source frame id exists.
    /// See the domain-separation rule below.
    /// Evaluated source-media position from clip_eval/source_time.rs.
    source_media_us: i64,
    frame_index: i64, // source frame id only; -1 when unknown/unavailable
}
```

- [ ] Build `structure` (Layer 1) from the evaluated frame's `MediaRef`s (`evaluation/src/types/frame.rs:163-184`, built at `clip_eval.rs:369-414`), not from decoder `pts_ms`. Structure holds clip instance, provider, trim boundaries and mapping id — **no per-frame source position**.
- [ ] Build `frame_position` (Layer 2) **only** from the evaluated source-time mapping (`clip_eval/source_time.rs:24-31,49-126`) for each media dependency. Do **not** copy the published ORPV `frame_index` or project `timestamp_us` into a dependency position.
- [ ] **Domain separation (mandatory):** ORPV `frame_index` in `FramePublishIdentity` identifies the **published composition frame** for composition-level ordering/identity. `DependencyPosition.frame_index` identifies an individual dependency's **source frame** only when a genuine source-frame identity is available; otherwise it is `-1` and that dependency is matched by `source_media_us` with the bounded source-position tolerance. A composition frame index can never prove that underlying media frames match.
- [ ] `clip_id` distinguishes different clip instances; `provider_key` is `(source, clip)` (`provider_key_for`, `evaluation/src/types/frame.rs:140-161`); trims and mapping id come from evaluation. The same media file at two timeline positions with different trims yields different **structure** entries.
- [ ] The offline segment cache's `dependency_hash` (`octavius-preview-cache/src/key.rs:28-40,74-89`) is an existing precedent for a composition digest; reusing its shape is preferred over inventing a new one, but it currently exists only for cached segments and must be carried onto the monitor publication path if used.

#### Bounded sidecar lifecycle

- [ ] A sidecar entry is registered **before** its frame can be published. The association `(context_id, sequence) → CompositionIdentity` is made **atomically with publication identity assignment**, not by a later async step.
- [ ] Capacity is derived from actual bounded transport/in-flight behaviour: preview ring `DEFAULT_PREVIEW_RING_CAPACITY = 4`, `MAX_PREVIEW_RING_CAPACITY = 8` (`preview_pipeline/ring.rs:12,15`) plus the number of frames that can be in delivery/upload at once. No arbitrary large cache.
- [ ] **Acknowledgement contract (frontend → native):** (1) native registers the sidecar entry before publication; (2) frontend validates with `evaluateFrame` and **successfully uploads** the frame; (3) frontend sends an acknowledgement carrying the exact `(context_id, sequence)` identity — after upload, not merely after receive/parse; (4) native removes the matching entry on acknowledgement; (5) bounded expiry derived from in-flight capacity removes entries that were never acknowledged.
- [ ] The smallest supported mechanism must be documented before coding: reuse the existing `octavius_preview_attach_stream` channel or an existing typed Tauri command; no new transport framework. If the current channel cannot carry the acknowledgement, record that as a blocker before implementation rather than assuming it.
- [ ] Acknowledgements for unknown, duplicate or already-expired entries are **harmless** and must never remove another frame's entry (match on the full `(context_id, sequence)` pair).
- [ ] Separate outcomes/counters for: acknowledged removal, expiry removal, eviction, missing entry, duplicate ack, unknown ack, rejected frame, and current depth. Never merge these counters.
- [ ] Report separate counters: `sidecar_registered`, `sidecar_removed_acknowledged`, `sidecar_removed_expired`, `sidecar_evicted`, `sidecar_missing_entry`, `sidecar_ack_duplicate`, `sidecar_ack_unknown`, `sidecar_frame_rejected`, plus current depth. Acknowledgement, expiry, eviction, duplicate, unknown and rejection counts must never be merged.
- [ ] A missing entry **fails closed**: the candidate is not a current-frame match. Never fall back to a single `provider_key` or to timing alone.

Matching rules:

**Two-layer matching rule:**

| Layer | Fields | Rule |
|---|---|---|
| Composition structure | `context_kind`, `context_id`, `generation`, `revision`, full `structure` set (clip instances, providers, trims, mapping id) | **Exact equality** — `revision == expected.revision`, never `>=` |
| Per-frame source position | `requested_positions` vs candidate `frame_position`, per dependency | **Per-dependency source** `frame_index` equality when both are genuine; otherwise bounded **source-media-position** tolerance. Never the ORPV composition `frame_index` |

- [ ] Matching order is explicit: (1) exact composition structure equality; (2) for **every** dependency, compare the candidate `DependencyPosition` with the corresponding `requested_positions` entry — frame-index equality when both indices are reliable, otherwise bounded source-media-position tolerance; (3) any unmapped or unmatched dependency means the candidate is **not** a full composition match.
- [ ] A candidate from a newer revision is **not** automatically valid; update the expected identity explicitly first. Never accept via `>=`.
- [ ] Tolerance applies **only** to Layer 2 and **only after** Layer 1 matched exactly. It must never permit a different clip instance, provider, trim, or source mapping to match — even if the timeline timestamp is close.
- [ ] **Layer 2 is per dependency.** For every structure entry, compare the matching `DependencyPosition`: use frame-index equality when both indices are known; otherwise compare `source_media_us` from the evaluated mapping with an explicitly bounded `source_position_tolerance_us` derived from frame duration and measured jitter. All dependencies must match for a full composition match; if any dependency's source mapping cannot be established, the candidate is **not** a full match.
- [ ] Project-timeline `timestamp_us` remains for scheduling and presentation deadlines. It must **not** substitute for source-position matching: a close project timestamp cannot prove that every dependency in a transition is correctly mapped. Raw decoder PTS is unavailable, so no exact-PTS claim is made.
- [ ] `sequence` is ordering only, never a match condition.
- [ ] **Source-media identity comes from the evaluated frame/request mapping** (`MediaRef.local_time_ms`, `trim_from_ms`, `trim_to_ms`, `clip_id`, from `clip_eval/source_time.rs`), **never** inferred from project-timeline time or the rounded/synthetic decoder `pts_ms`. Different trims or timeline placements of the same media file must produce different composition identities.
- [ ] Raw decoder PTS is unavailable today (`pts_ms` is requested source time or a synthetic CFR counter); `timestamp_us` is project-timeline time, not source PTS. The match is therefore a bounded **source-media-position** match, not a frame-exact PTS match. Project timeline time is excluded from matching. Never represent it as one.
- [ ] `sequence` is used only for ordering/supersession, never as the match condition — it changes on transport ticks and would invalidate a valid frame.
- [ ] Live expected identity advances when the transport clock publishes a new desired frame index (`playback_clock.rs:33-53,150-158,274`, 8 ms cadence). A frame accepted after the playhead advanced but still within tolerance remains `valid_for_current_request=true`; outside tolerance it becomes request-invalid while asset-valid.
- [ ] Still expected identity advances only when a newer still request wins (Phase 4 newest-request-wins). 
- [ ] `decide()` receives both the expected identity and the **candidate frame's identity** so it can establish the match independently, rather than relying on state alone.

### 5b. Deadline semantics

- [ ] Deadline is measured against the **intended presentation time**, not wall clock minus a source timestamp. Never subtract media/source time from a wall clock (`preview_pipeline/ring.rs:85-92` warns against mixing clock domains).
- [ ] Documentation discrepancy to resolve, not guess (§10): `ring.rs:85-92` calls ORPV `timestamp_us` "the frame's position in the MEDIA timeline", but assignments use the **project playhead** (`time_ms`) at `preview_loop/render.rs:532` and `state/render.rs:48-55`. Treat it as project timeline time until verified; the deadline itself uses monotonic scheduled time regardless.
- [ ] Use monotonic intended time from the clock's scheduled tick + lead: `next_tick = loop_t0 + budget` (`render.rs:381-383`), `frame_deadline_rate` / `deadline_exceeded_rate` (`settings.rs:189-209`), `lead_frames_for` / `leaded_target_index` with `PRESENT_SLACK_US = 16_000`, `MAX_LEAD_FRAMES = 4` (`settings.rs:229-269`, `types.rs:78-84`).
- [ ] `age_us = now_monotonic_us - intended_present_monotonic_us`.
- [ ] `audio_master` influences decisions only within the grace window; beyond grace, frame age and availability of a newer frame are decisive.
- [ ] Thresholds (`grace_us`, coverage floor) are **provisional until Phase 0 measurements define them**; do not hard-code arbitrary values.

### 5c. State-aware decision table (retained pixels vs current validity)

| Monitor condition | Correct behaviour |
|---|---|
| No frame ever received (`NeverReceived`) | Present the first usable frame **even if late**; never stay blank |
| First frame pending (`FirstFramePending`) | Retain waiting state; accept a usable frame when it arrives |
| Current asset has a frame matching the current request (`Displaying`, both flags true) | Retain it until a replacement is ready; hold previous on a late frame with no newer frame |
| Same provider, different requested position (seek 5 s → 20 s; playback advancing) — `valid_for_current_asset=true`, `valid_for_current_request=false` | Keep pixels visible; **do not report them as a current-frame match**; restore request validity only after the matching frame is accepted and uploaded |
| Previous composition is obsolete (`Obsolete`) — including a timeline/seek transition into a different clip with no explicit asset command | Compare expected composition **structure** with displayed `composition.structure`; keep pixels visible, but **do not represent them as the current composition's valid preview**; request a matching frame |
| Current acquisition failed (`Failed`) | Retain valid pixels where safe and report the failure; do not clear |

```rust
enum PresentationDecision { Present, PresentLate, Drop, HoldPrevious, ReportFailure }

/// The incoming frame's composition identity: ORPV header plus the exact
/// dependency set recovered from the bounded sidecar keyed by (context, sequence).
/// One provider_key cannot identify a composed frame.
// candidate: CompositionIdentity  (defined in the identity contract above)

fn decide(
    state: &MonitorPresentation,
    expected: Option<&PreviewFrameRequestIdentity>,
    candidate: &CompositionIdentity,
    expected_composition: Option<&CompositionRequestIdentity>,
    age_us: i64, deadline_us: i64, grace_us: i64,
    audio_master: bool, drift_us: i64,
    newer_available: bool, coverage_us: i64,
) -> PresentationDecision;
```

Rules:

- [ ] The function receives the **full state and the candidate identity**; `age_us` alone is never sufficient.
- [ ] Compute `matches_expected` from the identity contract above before any presentation decision; a candidate that does not match cannot set `valid_for_current_request=true`.
- [ ] `NeverReceived`/`FirstFramePending` + usable frame → `Present` or `PresentLate` (never blank); an unmatched candidate still cannot be labelled a match.
- [ ] `Displaying` with `valid_for_current_asset=true` **and** `valid_for_current_request=true` → retain until a checked replacement is ready.
- [ ] Asset-valid but request-invalid (same-provider seek or advancing playback) → retain pixels, but the image is not a current-frame match; set `valid_for_current_request=false` until the matching frame is accepted.
- [ ] `Obsolete` → pixels remain, but the image is not admitted as current; require a composition match (exact epochs + dependency set) before claiming validity.
- [ ] `valid_for_current_request=true` requires the candidate's `CompositionIdentity` to match the expected identity exactly, including all composition dependencies; a single matching `provider_key` is insufficient for a composed frame.
- [ ] `Failed` → `ReportFailure` while retaining pixels where safe.
- [ ] `age <= deadline` → `Present`; `deadline < age <= grace` and (`audio_master` or low coverage) → `PresentLate`.
- [ ] `age > grace` and `newer_available` → `Drop`; no newer frame → `HoldPrevious` (preserves measured H1 finding).
- [ ] Late frames never enqueue behind newer frames; newest-wins ring (`preview_pipeline/ring.rs:7-15`) remains the only queue; queue cannot grow.
- [ ] Audio continuity preserved; audio never re-seeked for drift (`playback_clock.rs:389-405`).
- [ ] New counters: `deadline_present_late`, `deadline_dropped`, `held_previous`, `first_frame_late_presented`, `obsolete_image_visible` (§4a).

### 5d. Mandatory H1 regression

- [ ] Historical failure: **22 renders, 21 drops, zero publications** while the clock advanced (audio over a frozen frame). The new policy must never recreate it; keep the exact scenario as a named regression test.

### Test cases

- [ ] Empty monitor with usable late frame → presented, not blank.
- [ ] Pending first frame + late frame → presented.
- [ ] Within deadline → presented.
- [ ] Slightly late with audio → presented late, audio continuous.
- [ ] Far late with newer buffered frame → dropped, newer presented.
- [ ] Far late with empty buffer → hold previous, no black screen.
- [ ] **Asset replacement:** old frame stays visible but `valid_for_current_asset=false`; diagnostics report `obsolete_image_visible`; the image is not counted as a valid preview of the new asset.
- [ ] **New asset with no replacement yet:** monitor is `Obsolete`, not `Displaying`; a still of the new asset is requested.
- [ ] **Timeline transition into another clip without any asset command:** displayed pixels from clip A remain visible but are `Obsolete`; the monitor does **not** report a valid preview of clip B until a frame with clip B's provider and source identity is accepted.
- [ ] **Seek within the same clip (5 s → 20 s):** pixels remain visible; `valid_for_current_asset=true`, `valid_for_current_request=false`; no "current frame" claim until the 20 s frame is accepted.
- [ ] **Playback advancing:** held frames are asset-valid but not request-valid; request validity is restored only on acceptance of the frame matching the advanced source position.
- [ ] **Identity contract:** candidate matching is tested for both `Still` and `Live` expected identities; generation/revision/provider/context mismatches are rejected; matching within the bounded **source-media-position tolerance** is accepted; project-timeline timestamps never substitute; unknown `frame_index` (VFR) uses source-position tolerance, never an exact-PTS claim.
- [ ] A candidate with **newer revision** than the expected request is rejected, not treated as a match; the expected identity must be updated explicitly first.
- [ ] **Multi-provider composition:** a published frame with two visible media nodes and a transition has a composition `structure` covering both; a candidate matching only one `provider_key` is rejected; sidecar absence fails closed.
- [ ] **Two-layer matching:** identical structure with a slightly different per-frame source position within tolerance is accepted; any structure difference (clip instance, provider, trim, mapping id) is rejected even when timeline timestamps are close; `revision > expected` is rejected.
- [ ] **Sidecar lifecycle:** entry registered before publication and atomically with identity assignment; capacity derived from the bounded ring + in-flight count; eviction produces a non-match with no single-provider fallback.
- [ ] **Acknowledgement:** ack sent only after successful upload; native removes only the exact `(context_id, sequence)` entry; unknown/duplicate/expired acks are harmless; rejected frames, expiry, eviction, missing entries and ack outcomes have separate counters.
- [ ] **Per-dependency Layer 2:** a composition with two clips at different source positions matches only when each `DependencyPosition` matches (per-dependency source frame index or bounded source-media tolerance); a close project timestamp with one wrong dependency position is rejected; an unestablished dependency mapping is not a full match.
- [ ] **Domain separation:** copying the ORPV composition `frame_index` into dependency positions is rejected by test; dependencies with no genuine source frame id use `-1` and compare `source_media_us`; ORPV `frame_index` remains composition-level ordering only.
- [ ] **Same media, different trims/timeline positions:** dependency entries differ by `clip_id`/`provider_key`/`local_time_ms`/trim; source-position tolerance cannot make the wrong mapping a valid match.
- [ ] `decide()` is called with a candidate identity and rejects a frame that state alone would have accepted.
- [ ] Failed acquisition → `ReportFailure`, valid pixels retained where safe, no indefinite blank.
- [ ] Ring depth bounded; H1 scenario produces publications.
- [ ] Resize keeps last valid identity visible.
- [ ] Targeted shell + protocol tests → affected suites → independent audit.

**Commit boundary:** state-observability commit, then deadline-policy commit. **Gate:** Phases 0–4 complete.

---

## 6. Master verification checklist

### Per-commit

- [ ] One logical change; no unrelated refactor/rename/reformat.
- [ ] No export, timeline, project-state, or VCS change.
- [ ] No new dependency; no per-frame logging.
- [ ] Files ≤320 lines; one responsibility per module.
- [ ] `cargo check` → targeted test binary → affected crate suite.
- [ ] Line-count check for touched Rust files.
- [ ] Commit message states what changed, why, and which evidence justifies it.

### Phase-specific gates

- [ ] Phase 0: release evidence complete before any optimization.
- [ ] Phase 1: behavior-neutral; restart counts identical.
- [ ] Phase 2: raster ≤ delivered geometry (except explicit Inspect); cap assumption proven.
- [ ] Phase 3: separate decision from Phase 2; actual allocation accounting; constants provisional. May close as `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED`; that state satisfies downstream gates.
- [ ] Phase 4: concurrency design spec reviewed **before** code; separate commits from Phases 2/3; same `NOT JUSTIFIED` option if evidence does not warrant async stills.
- [ ] Phase 5: empty-monitor case, asset-vs-frame validity and H1 regression covered.
- [ ] Every phase records one of `IMPLEMENTED` / `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED` / `BLOCKED`.
- [ ] Approved Phase 0-derived success thresholds exist before each repair implementation (§4b).

### Acceptance gate (end of all phases)

- [ ] Full shell suite, frontend suite, frontend typecheck, protocol/decoder/playback suites at recorded baseline counts.
- [ ] Workspace suite only at acceptance boundary.
- [ ] Independent audit (different session) asks "what silent frame loss is still possible?" and verifies production call paths.
- [ ] All contract metrics + §4b acceptance set reported with p50/p95/max/sample count.
- [ ] Export output equivalence verified.
- [ ] Documentation updated in same commit as code.
- [ ] No push/PR/merge.

### Regression checklist

- [ ] No blocking still fetch on render thread for ordinary pause/seek.
- [ ] No black screen on resize, seek, failed request, or empty monitor.
- [ ] No restart without a recorded cause; `Initial` never counted as restart.
- [ ] No overlap between decoder and GPU memory budgets.
- [ ] No audio re-seek for drift; no queue growth from late frames.
- [ ] No stale frame publication; no cancellation of a shared decoder.

---

## 7. Error-resolution tracker

| ID | Resolution phase | Expected measurable result | Verified? |
|---|---|---|---|
| E1 | Phase 4 | Still fetch no longer blocks render thread | ☐ |
| E2 | Phases 1,3,4 | First play publication within buffer window | ☐ |
| E3 | Phases 1,3,5 | `held-underrun` reduced; no multi-second black gaps | ☐ |
| E4 | Phases 2,4,5 | Seek keeps last frame; replacement without clear | ☐ |
| E5 | Phases 0,3,5 | Unique presented FPS stable; dropped FPS reported | ☐ |
| E6 | Phase 0 attribution + Phase 5 | Long tasks attributed; resize keeps identity | ☐ |
| E7 | Phase 5 diagnosis | Callback warnings correlated, not assumed causal | ☐ |
| E8 | Phase 2 | 4K still raster ≈ delivered; ~1.18 MB not 33 MB | ☐ |
| E9 | Phase 1 | Every restart has deterministic cause; cancel excluded | ☐ |
| E10 | Phase 5 | present/present-late/drop/hold counts reported | ☐ |

---

## 8. Risk register

| Risk | Mitigation |
|---|---|
| Phase 4 concurrency/lifecycle defects | Bounded executor spec, six invariants, adversarial tests, independent audit |
| Deadline policy recreates H1 starvation | `HoldPrevious`; never drop into vacuum; named H1 regression test |
| Decoder memory growth at 4K | Decoder-owned ceiling from actual allocations; min of four concepts; peak test |
| Debug measurements read as release truth | Phase 0 gate; quote profile with every number |
| Restart cause lost before spawn | Attach at decision point; carry through `ensure_live_shared` → `spawn_stream` |
| Non-finite/fps-derived time fields | Integer `StillSourceRef` with named domains, VFR support, serde defaults |
| Raster floor silently upscales delivered size | Remove 0.4 floor; assert `raster <= delivered` |
| "Full" raster mistaken for full source fidelity | Three explicit levels; `InspectSource` deferred and labelled |
| Supersession/starvation/drops conflated | §4a separate counters |
| Scope creep into rejected features | Explicit non-goals (§3); per-commit check |
| Claimed coverage exceeds hard ceiling | Coverage clamped by `PREFETCH_CAP=8`; report requested and achievable separately |
| Still cancel kills playback decoder | Private cancellable child only; shared-provider wait aborted without `park_stream()` |
| Flag treated as an interrupt | Cancellation only where polling/wakeup exists (10 ms poll / 250 ms cvar slice) |
| Rounded `pts_ms` presented as raw PTS | `decoder_pts=None` with precision marker; raw PTS deferred to §10 |
| Retained image mistaken for current preview | `valid_for_current_asset` flag; `Obsolete` state; diagnostics label |
| Resource bottleneck misattributed | Separate telemetry artifact with per-metric measurement-source labels; never substitute VRAM occupancy for GPU busy % |
| Unavailable GPU counters estimated | Report `unavailable` with reason; no estimation |
| Short-lived ffmpeg children undercounted | Record child PID and cumulative CPU at spawn/exit |
| GPU engines summed into misleading aggregate | Per-engine-class and per-adapter reporting; aggregate only with a defined reliable method, else `unavailable` |
| One engine instance mistaken for adapter total | Preserve per-instance values; group by (adapter, class); label max as `peak_engine_instance_utilization`; adapter-wide `unavailable` by default |
| Bare CPU % misread as machine saturation | Both percentage conventions labelled with logical-processor count and raw sample deltas |
| Competing Phase 4 shared-wait interpretations | Strictly non-blocking shared lookup; one blocking path (private child); secondary wait only with separate justification |
| Timeline transition leaves old image looking valid | Invalidate on any provider-identity change; restore `Displaying` only on matching provider + source identity |
| Same-clip seek leaves old frame reported as current | Separate `valid_for_current_asset` from `valid_for_current_request`; held frames are not current-frame matches |
| Flag set but worker never released | Six cancellation timestamps, bounded cleanup, no unbounded join/pipe wait, mandatory reaping |
| Zero throughput causes NaN/infinity | `ZeroThroughput` state with omitted ratio; invalid timeline FPS rejected; window and sample count retained |
| Conditional phase forced into unnecessary implementation | `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED` satisfies downstream gates |
| Repair declared successful on "better than before" | Phase 0-derived numeric targets approved before each repair; release acceptance on 720p and 4K |
| Cover-style `max()` raster violates contain bound | `min()` contain policy for stills; assert both axes ≤ delivered on five aspect-ratio cases |
| Invalid measurement window creates NaN/infinity throughput | Validate window before division; `InvalidMeasurementWindow`; insufficient samples → unavailable jitter, never zero |
| Newer revision accepted as current frame | Exact equality on revision/generation/context/dependencies; explicit expected-identity update required |
| One provider key mistaken for composed-frame identity | Composition `structure` from evaluated `MediaRef`s with bounded sidecar; fail closed on missing data |
| Unavailable jitter enters coverage math | Deficit states return first; insufficient jitter returns before `jitter_sink_term`; fallback only as reported independent policy |
| Tolerance admits a different clip/trim mapping | Exact structure layer before tolerant per-frame position layer |
| Sidecar evicts a still-in-flight frame | Atomic registration with publication; capacity from bounded ring plus in-flight count; separate eviction/missing counters; fail closed |

---

## 9. Decision log

- **Sequencing (v5, definitive):** complete the Phase 0 release baseline first, then implement Phase 1 restart attribution, then use the combined evidence to decide Phases 2–5. Phase 1 does not start early even though it is behavior-neutral, so the baseline stays comparable; Phase 4 still requires a concurrency design review first.
- **Correction 1:** 0.4 is a single stale still-branch floor, not a global bound; delivered geometry is already quality-capped; floor removed, `raster <= delivered` asserted.
- **Correction 2:** four separate capacity concepts; memory from actual `VideoFrame.data.len()` across four owners; throughput/jitter/coverage/FPS/seek-direction inputs; constants provisional.
- **Correction 3:** bounded single-consumer executor, explicit ownership, queue-full policy, priority separation; `sequence` excluded from still obsolescence (generation/revision/provider/source-time used); no per-seek task spawn.
- **Correction 4:** three quality levels; 1920 decode cap retained for normal playback; `InspectRaster` is upscaled and labelled; `InspectSource` deferred.
- **Correction 5:** four monitor states including empty/pending; usable late frame presented when empty; audio master influences only within grace; deadline from intended presentation time; H1 regression preserved.
- **Additional (v2 retained):** `Initial` separated from `Respawn`; serde defaults + schema version; export output equivalence; unique-identity FPS; nine metrics plus §4b contract; separate counters (§4a).
- **v3 correction 1:** hard frame ceiling stays at 8; 800 ms is explicitly **not achievable** at 25 FPS under that ceiling; coverage is clamped and reported; sustained throughput deficit is detected and reported instead of growing the buffer; allocations counted once by identity.
- **v3 correction 2:** four cancellation layers distinguished; a flag is not an interrupt without polling/wakeup; obsolete in-flight work is killed only for a **private** child, or aborted at the next 250 ms cvar slice **without** killing playback's shared decoder; rapid-seek A→B→C with adversarial completion is a required test.
- **v3 correction 3:** project/clip/source/PTS domains named explicitly; `timeline_us` renamed `project_timeline_us`; raw PTS is **not available today**, so it is never synthesised from rounded `pts_ms`; VFR test included with deferred raw-PTS dependency recorded in §10.
- **v3 correction 4:** retained pixels carry a `valid_for_current_asset` flag; `Obsolete` is a distinct presentation state; decision function is state-aware; H1 regression preserved.
- **v3 small improvements:** Phase 0 ≥5 runs **per operation** with per-operation sample counts; frame latency and sustained throughput recorded as two different measurements.
- **v4 addition:** Phase 0 System Resource Utilisation Baseline — CPU (system/process/per-core %), GPU (3D/compute busy %, dedicated VRAM, shared memory), RAM (system, working set, peak) and FFmpeg/native child process CPU/RAM; sampled every 500 ms–1 s with monotonic timestamps, average/p50/p95/peak, per workload and per phase, per-metric measurement source, explicit `unavailable` for unsupported drivers. Reuses existing `preview_perf.rs` telemetry; adds bounded sampler, PDH/GPU-Engine counters and child-PID capture. Instrumentation only; separate artifact joined by timestamp; no Python/Playwright.
- **v5 correction A:** GPU engine utilisation reported per engine class (3D, Video Decode, Video Processing, Compute, per-process where exposed) and adapter; engine percentages are never summed into one aggregate; unreliable aggregate reported `unavailable`.
- **v5 correction B:** CPU percentages use explicit conventions — per-logical-processor (may exceed 100 %) and/or normalized to total capacity — with logical processor count and sample deltas recorded; no bare "CPU %".
- **v5 correction C:** single definitive sequencing rule — Phase 0 gate → Phase 1 → evidence-gated optimizations; no early Phase 1.
- **v5 correction D:** stale revision wording corrected.
- **v6 correction A:** preserve individual GPU engine-instance values, group by (adapter, class), no summing across instances; label max `peak_engine_instance_utilization`; adapter-wide utilisation `unavailable` unless reliably aggregated.
- **v6 correction B:** definitive Phase 4 rule — shared lookup strictly non-blocking, private cancellable child is the only blocking path; a retained shared wait requires separate justification, bounded duration and cancellation without `park_stream()`.
- **v6 correction C:** presentation identity invalidated whenever expected provider identity changes (clip change, seek/timeline navigation, asset replacement, relink, relevant revision); pixels retained but `Obsolete`; `Displaying` only on a matching provider + source identity.
- **v6 additions:** §0a problem statement (what/why/main issues); baseline HEAD reverification requirement before the first implementation commit.
- **v7 correction 1:** phase status vocabulary — `IMPLEMENTED` / `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED` / `BLOCKED`; "completed" is not "implemented", and the skip states satisfy downstream gates.
- **v7 correction 2:** `valid_for_current_asset` and `valid_for_current_request` are independent; same-clip seeks and advancing playback make held frames request-invalid while asset-valid.
- **v7 correction 3:** cancellation completion bounded and measured with six timestamps; no unbounded join/pipe wait; mandatory reaping; 15 s timeout is only an outer safety limit.
- **v7 correction 4:** zero-throughput and invalid-FPS states; `deficit_ratio` defined as the required throughput multiplier, never divided by zero; window and sample count retained.
- **v7 acceptance A:** numeric success thresholds derived from Phase 0 and approved before each repair; release acceptance on 720p and 4K; "better than before" is not success.
- **v7 acceptance B:** `GetSystemTimes` system CPU accounts for idle time; per-core PDH values reported as per-core without machine-wide normalisation; child process handles preserved to exit for exit-time CPU and peak memory.
- **Rejected:** proxy media, frontend rewrite, decoder lifecycle redesign, GPU zero-copy, compositor pooling, governor hysteresis.
- **v8 corrections:** timeline FPS validated before any division or conversion; generic `PreviewFrameRequestIdentity` covering still and continuously advancing playback with candidate identity passed into `decide()` and no exact-PTS claim; worker released only after confirmed termination/reaping, otherwise `Quarantined` with recorded timeout and `StillAcquisitionUnavailable` recovery; decoder keeps sole `wait()` ownership of ffmpeg children, telemetry uses duplicated handle/callback; fixed 4K seek set; portable `$env:USERPROFILE` Cargo PATH.
- **v9 corrections:** still raster uses contain-style `min()` because the monitor defaults to fit/letterbox; assert both axes ≤ delivered across five aspect cases. Measurement window validated before throughput division; insufficient samples make jitter unavailable, never zero. Exact revision/generation/context/composition matching; a newer revision is rejected. Published frames are compositions: identity is the evaluated dependency set (clip_id/provider/source time/trims) carried in a bounded sidecar, with source-media identity taken from the evaluated mapping, not timeline time or synthetic PTS.
- **v10 corrections:** insufficient jitter samples stop the calculation before `jitter_sink_term`, coverage, target frames or cap; fallback only via an explicit independent policy reported as `JitterFallbackUsed`. Expected presentation identity is composition-level for both Still and Live (`CompositionRequestIdentity`); two-layer matching makes structure exact and only per-frame source position tolerant; bounded sidecar has atomic registration, capacity from the bounded ring, defined removal and separate eviction/missing counters. Phase 1 field renamed `decoder_open_kind`.
- **v11 corrections:** `DisplayedImage` and presentation state are composition-level; obsolete comparison uses composition structure, not a single provider key; Layer 2 is a per-dependency source-position set with frame-index or bounded source-position matching and project timestamps used only for scheduling; sidecar cleanup uses a frontend acknowledgement after successful upload with harmless duplicate/unknown acks and separate outcome counters. Asset validity and request validity remain distinct.
- **v12 corrections:** `CompositionRequestIdentity` now carries `requested_positions: EvaluatedFramePosition` for every dependency plus a project-timeline field used only for scheduling; matching requires exact structure then per-dependency frame-index or bounded source-media-position comparison; all timeline-position matching language removed; acknowledgement outcome counters explicitly named.
- **v13 correction:** ORPV `frame_index` is strictly composition-level; `DependencyPosition.frame_index` is a per-dependency source-frame identity populated only when genuinely available, otherwise `-1` with `source_media_us` tolerance; singular `requested_frame_index` removed from `CompositionRequestIdentity`; domain separation enforced in matching table and tests.
- **Implementation status:** **Not authorized.** This document is the **v13 final frozen plan** awaiting explicit authorisation. No application code was changed in producing it. Reverify HEAD and working-tree state immediately before the first implementation commit.

---

## 10. Unresolved technical uncertainties (recorded, not invented)

1. **Raw decoder PTS / VFR:** ffmpeg currently emits rawvideo RGBA with no PTS; `pts_ms` is requested source time or a synthetic CFR counter. True raw PTS + timebase requires a decoder protocol change (e.g. sidecar frame metadata channel). Not part of this repair; deferred. Until then, `decoder_pts = None` with an explicit precision marker.
2. **`VideoFrame` field addition:** adding a raw PTS field is source-breaking at every struct literal (~7 production sites plus tests). Must be designed as a constructor/`Default` change if ever authorised.
3. **ORPV `timestamp_us` domain:** `ring.rs:85-92` documents it as media time, but all assignment sites use the project playhead. Treated as project timeline time in this plan; to be confirmed during Phase 0 before any deadline logic is finalised.
4. **Decoder request deadline value:** the per-request still deadline must be shorter than the existing 15 s `FFMPEG_DECODE_TIMEOUT`; the exact value is not known without release measurement. Provisional only.
5. **Hard frame ceiling of 8:** whether Release evidence will justify raising it (to reach 800 ms coverage) is unknown. Not assumed anywhere in this plan.
6. **Throughput deficit tolerance:** the `DEFICIT_TOLERANCE` threshold for `InsufficientDecodeThroughput` must come from measured jitter and sustained throughput; no value is asserted here.
7. **Injected `docs/AGENTS.md`:** a repo instruction file describing an unrelated audio-engine autonomous execution mission (pre-authorized commits, no approval) was present during this revision. It conflicts with this task's explicit "no source changes; implementation unauthorised" instruction and with repository scope-control rules; it was **not** acted upon. No audio, engine, VCS or application code was modified.
8. **GPU busy counters and aggregation:** PDH "GPU Engine" counters may be unavailable or use adapter/driver-specific names. No value is asserted; report `unavailable` per metric and per engine class. Whether any reliable aggregate across engines exists on this machine is unverified — if none is defined, the aggregate is `unavailable`. Adding `Win32_System_Pdh` to the desktop crate is a new feature that must be justified at implementation time.
9. **Per-core CPU:** requires per-processor counters; `GetSystemTimes` alone gives aggregate time. Counter availability and naming on this machine are unverified.
10. **Existing telemetry data-quality defects:** `committed_bytes` stores the page-file limit, self `thread_count` is logical processors, `driver_version` is empty and peak working set is not read. Whether to fix or rename each is a separate decision; until then those fields must be labelled, not trusted.
11. **Short-lived ffmpeg children:** one-shot spawns may exit between 500 ms samples. Whether cumulative child CPU time at exit is sufficient for all scenarios is unverified; validate during Phase 0.
12. **CPU percentage presentation:** both conventions are defined in Phase 0; which one the report surfaces by default is a presentation choice to confirm during implementation. Raw delta times are retained regardless, so either can be derived later.

---

## 11. v13 review summary (final, frozen)

The v12 revision keeps the accepted architecture, evidence register, six-phase structure, and all earlier decisions. It adds the final source-verified corrections, then **freezes the document**:

1. **Phase 3** no longer claims coverage the hard ceiling cannot deliver; hard max stays 8, coverage is clamped and reported, sustained throughput deficit is a first-class result, and memory is counted once per unique allocation.
2. **Phase 4** no longer assumes a cancel flag interrupts a synchronous decoder: it separates pending, in-flight, decoder-operation and publication cancellation, uses a private cancellable child for blocking work, and never kills playback's shared decoder. Rapid seeks under adversarial completion are tested.
3. **Phase 1** names all four time domains, renames ambiguous fields, preserves raw PTS only when genuinely available, and adds a VFR test whose full form is explicitly deferred to the raw-PTS capture change.
4. **Phase 5** separates visible retained pixels from valid current presentation, with a state-aware decision table and the H1 regression preserved.
5. **Phase 0** includes a System Resource Utilisation Baseline: CPU (system/process/per-core %), GPU (3D/compute busy %, dedicated VRAM, shared memory), RAM (system, working set, peak) and FFmpeg/child-process CPU/RAM, sampled every 500 ms–1 s with timestamps, p50/p95/peak, per workload and phase, per-metric source labels and honest `unavailable` reporting. It reuses existing `preview_perf.rs` telemetry and keeps the artifact separate from `PerfReport`, so a slow preview can be distinguished from a busy machine.
6. **v5 precision:** GPU engine utilisation is reported per engine class and adapter with no summed aggregate; CPU percentages carry an explicit convention and logical-processor count; and one definitive sequencing rule (Phase 0 gate → Phase 1 → evidence-gated optimizations) replaces the earlier ambiguous wording.

The existing gates are unchanged: release baseline, per-operation repetition, bounded concurrency design review, independent audit, export independence, and separate commits for instrumentation, raster correction, decoder buffering, asynchronous still acquisition and presentation policy.

7. **v6 precision:** individual GPU engine instances are preserved and grouped by (adapter, class) without summation; Phase 4 has one blocking path (private cancellable child) with strictly non-blocking shared lookup; Phase 5 invalidates presentation identity on every provider transition, not just explicit asset replacement. §0a states what we are doing and why, listing the main issues, their evidence and success criteria.

8. **v7 corrections:** conditional phases may close as `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED` and still satisfy downstream gates; asset validity and request/frame validity are separate (same-clip seeks and advancing playback); cancellation completion is bounded and measured with six timestamps; zero throughput and invalid FPS are explicit states with no division by zero. Success thresholds derive from Phase 0 and are approved before each repair; system CPU accounts for idle time, per-core PDH stays per-core, and short-lived child handles are preserved to exit for CPU and peak memory.

The freeze means no further architectural changes are planned in this document. Successful implementation must produce: no multi-second blocking still acquisition; no full-resolution raster for ordinary paused preview; no unexplained restarts or uncontrolled buffering; no stale image reported as the current requested frame; no cancellation of the shared playback decoder; measured CPU/GPU/VRAM/RAM/FFmpeg consumption; stable presentation with explicit late/drop/starvation accounting; and no regression to export, audio, timeline or VCS.

**A completed plan is not a completed repair.** The packaged release acceptance matrix must still demonstrate the improvements on both 720p and 4K.

9. **v8 final corrections:** FPS validation moved ahead of all frame-duration arithmetic; a single `PreviewFrameRequestIdentity` covers discrete stills and advancing playback, with the candidate identity supplied to `decide()` and honest handling of unavailable raw PTS; cancellation releases the worker only after confirmed child termination and reaping, with quarantine/recovery on timeout; child-process `wait()` ownership stays with the decoder and telemetry observes via duplicated handle or callback; fixed 4K seek set and portable Cargo PATH.

10. **v9 final corrections (source-verified):** still raster uses contain-style `min()` because the monitor defaults to fit/letterbox (`preview-geometry.ts:101-145`); five aspect-ratio tests assert both axes ≤ delivered. Measurement-window validation precedes throughput division, and insufficient jitter samples are unavailable rather than zero. Matching is exact on revision/generation/context and composition dependencies; a newer revision is not a match. Published frames are compositions (multiple `RenderNode::Media` per `FramePublishIdentity`), so identity is the evaluated `MediaRef` dependency set carried in a bounded sidecar; source-media identity comes from the evaluated mapping, never timeline time or synthetic PTS.

11. **v10 final contract corrections:** jitter-unavailable stops all coverage arithmetic (fallback only as an explicitly reported independent policy); expected identity is composition-level for both Still and Live; exact structure matching is separated from tolerant per-frame source-position matching; the bounded sidecar has atomic registration, transport-derived capacity, defined retention/removal and separate eviction/missing counters; Phase 1 field renamed `decoder_open_kind`.

12. **v11 final corrections:** presentation state and obsolescence are composition-level; Layer 2 matching is per dependency using evaluated source media positions (frame index where reliable, bounded tolerance otherwise) and never substitutes project-timeline timestamps; sidecar entries are removed by an explicit frontend acknowledgement after successful upload with harmless duplicate/unknown acks and separate outcome counters.

This is the final revision. No further architecture changes are planned unless Phase 0 reveals a concrete contradiction.

13. **v12 final data-contract correction:** the expected composition identity carries per-dependency source positions, enabling the candidate-vs-expected Layer 2 comparison for multi-provider compositions; project timeline time is scheduling-only, and acknowledgement outcome counters are explicitly named.

14. **v13 final data-contract clarification:** composition-level ORPV `frame_index` is separated from per-dependency source-frame identity; unavailable source frame ids are `-1` and matched by evaluated `source_media_us` tolerance; no composition index is copied into dependency positions.

**Implementation remains unauthorised.** This v13 plan is a frozen planning artifact; **authorise Phase 0 alone** after rechecking HEAD and working-tree state. Do not start Phase 1 or any optimisation until the release baseline and numeric targets are approved. Keep phases independently testable in separate commits, and remember that a completed plan is not a completed repair — the packaged 720p/4K acceptance matrix must still demonstrate the improvements.
