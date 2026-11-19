# Octavius Studio — Performance Baseline & Unified Instrumentation Plan

**Status:** AUTHORISED — instrumentation only, no performance rewrites
**Scope:** establish a reliable runtime performance baseline across import, editing, decoding, rendering, transport and presentation.
**Non-goal:** optimize anything in this phase.
**Completion condition:** the consolidated measured report exists and every proposed fix has been classified `IMPLEMENT`, `BENCHMARK FURTHER`, `DEFER`, or `REJECT`.

> Principle for this phase: **No performance fix based solely on source-code suspicion. Every substantial optimization must have a measured before/after result.**

---

## 0. Accepted diagnosis (source-verified baseline)

Four independent problems plus one ingestion bottleneck. They compound but are not one bug.

| # | Problem | Evidence status |
|---|---|---|
| 1 | **Media ingestion** — serial hash + copy + ffprobe on one global mutex | Confirmed; contribution unmeasured |
| 2 | **Still / parked rendering** — Full-quality raster can produce 4K internal raster + 33 MB readback for a small panel | Strongest confirmed defect |
| 3 | **Live decoder starvation** — non-blocking peek misses, single software decode thread, restart/fallback churn | Strong evidence; impact unquantified |
| 4 | **GPU compositor** — per-frame target/UBO/bind-group allocation, one submit per layer | Unproven contribution; needs release profile |

### Corrections already accepted (do not re-litigate)

- The earlier `requested_source_ms=160` vs `local_ms=400` "240 ms behind" claim is **retracted** — both are clip-local source-media time; the values were from different ticks/frames.
- Decoder output resolution **is** governed by typed `PreviewDecodeConfig`; no path streams 3840×2160 to the GPU.
- Snapshot construction **probes** media; it does **not** spawn the streaming decode child.
- ORPV v2 raw RGBA transport is active; base64/PNG fallback is **not** the live presentation path.
- Cache invalidation does **not** automatically park the renderer — stale-while-revalidate serves the previous snapshot in warm sessions.
- The global `import_slot` is a genuine scheduling bottleneck.

---

## 1. Prerequisite — reconcile and stabilise the baseline

**Do this before any instrumentation.** Do not mix the performance baseline with an unclear set of uncommitted changes.

> **Verification update (2026-11-18) — BASELINE DECISION.**
>
> The reviews that say Section 1.2 identifies *uncommitted* changes and Section 1.4 commits them together are based on an older draft. Re-verified `git status`: the working tree is clean except this plan file; HEAD is `27ff66979d99ff4cc2709b41bfef46a271879a0e`. That commit's body already identifies the three behaviour changes independently (publish-gate release, typed decode-config stamping, 1920 paused-still cap) plus the regression test. They must **not** be bundled into a new commit or have history rewritten — that would discard accepted work. Section 1 is a **verification and recording** task, not a new commit task.
>
> **Decision — Approach B: the measurement baseline INCLUDES the 1920 still cap.** Rationale: (a) it is an accepted, already-committed fix to a reported multi-second still fetch; (b) the purpose of this phase is to decide *remaining* bottlenecks, so the baseline must be current production behaviour; (c) re-proving the cap's own benefit is not needed to decide future work. Record explicitly in the report that the baseline **no longer represents the original full-quality decode path**, and never describe capped measurements as representative of it. If a controlled before/after for the cap is later required, the method is a separate worktree at the pre-cap committed HEAD `c6a0491cd` with the same instrumentation — **do not create that worktree in this phase**.
>
> **Technical correction to the reviews' premise:** the cap is on the **decode edge** (`state/render.rs:236-241`, `full_edge = max(canvas).clamp(16, 1920)`), not on the raster scale. `still_raster_scale` (`state/core.rs:857-860`) still returns `1.0` for `manual`/`seek`/`transport`, so the full-canvas composite and ~33 MB readback **remain**. The cap changes decode/upload dimensions (~33 MB → ~8 MB for a 4K source), not the 4K raster/readback the plan investigates.
>
> One real gap remains: `docs/PREVIEW_RELIABILITY_WORKSTREAM_LEDGER.md` was not updated in that commit — add that record as a docs-only commit before Stage A.

### 1.1 Record repository state

```powershell
git status
git branch --show-current
git rev-parse HEAD
git diff --stat
git diff
```

- [ ] Record branch, HEAD, and complete working-tree status in the report.
- [ ] Cross-check against the earlier session record (branch `fix/preview-and-performance-issues`, previous committed HEAD `c6a0491cd`, performance commit `27ff66979d99ff4cc2709b41bfef46a271879a0e`). Treat actual `git rev-parse HEAD` as authoritative.
- [ ] Preserve all previously accepted commits: `7984f27a2`, `f4d404f05`, `037afb48f`, `bb15cba1a`, `c6a0491cd`, `27ff66979`.
- [ ] Do **not** discard, reset, or overwrite any existing work.
- [ ] Confirm the behaviour-changing 1920 still cap is already inside `BASELINE_COMMIT` before any measurement is attributed to the baseline.

### 1.2 Verify the committed performance change set

Expected files and purpose (verify each against `git show HEAD`):

| File | Expected purpose |
|---|---|
| `apps/desktop/src-tauri/src/preview_loop/delivery.rs` | Release publish gate before `send_frame`; recheck identity without gate; tap after publish decision |
| `apps/desktop/src-tauri/src/preview_loop/render.rs` | Governed decode edge stamped on `state.media` and snapshot providers |
| `apps/desktop/src-tauri/src/state/render.rs` | Paused-still decode edge capped at 1920 |
| `apps/desktop/src-tauri/src/media_providers/slots.rs` | Typed config stamped at provider open, before first decode |
| `apps/desktop/src-tauri/src/media_providers/cache.rs` | Per-cache `decode_config` state, accessor, passed into provider open |
| `apps/desktop/src-tauri/src/tests/worker_clock_tests.rs` | `typed_decode_config_is_applied_before_decode` regression test |
| `docs/PREVIEW_RELIABILITY_WORKSTREAM_LEDGER.md` | Workstream ledger; needs final entry |

- [ ] Confirm each change matches its stated purpose in `git show HEAD` (all six files are in the committed diff).
- [ ] Confirm no unrelated edits are present in the working tree.
- [ ] Note that the 1920 still cap **changes rendering behaviour** — it is already committed in `BASELINE_COMMIT`, so it is part of the baseline, not instrumentation.
- [ ] Add the missing final record to `docs/PREVIEW_RELIABILITY_WORKSTREAM_LEDGER.md` as a docs-only commit **before** Stage A.

### 1.3 Verify

```powershell
cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml -p octavius-tauri-shell --lib
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml -p octavius-tauri-shell --lib worker_clock_tests
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml -p octavius-tauri-shell --lib
cargo test --manifest-path rust/engine/Cargo.toml -p octavius-vcs -p octavius-core -p octavius-format
```

In `apps/editor-ui`: `npm run typecheck`, `npm test`.

- [ ] Targeted `worker_clock_tests` green (previous run: 31 passed).
- [ ] Full shell suite run; classify failures against the known pre-existing set:
  - `bounded_runner_aborts_a_slow_child_when_superseded`
  - `bounded_runner_kills_a_hung_child_and_names_the_source`
  - `perception_parse_runs_in_background_and_measures`
  - one loaded run also showed `a_native_import_asset_url_reaches_the_rendered_frame` and a benchmark test, passing in isolation — verify before classifying.
- [ ] Engine suite green.
- [ ] Frontend typecheck/tests green.

### 1.4 Independent audit and commit

- [ ] Audit publish-gate ordering (gate released before IPC, rechecked without gate).
- [ ] Audit decode-config stamping (typed config applied before first ffmpeg stream opens).
- [ ] Audit still cap (1920 edge, export untouched).
- [ ] Audit regression test (asserts real behavior, not a tautology).
- [ ] Remediate any BLOCKER / HIGH / MEDIUM finding before proceeding.
- [ ] Do **not** create a new performance commit — the change set is already committed at `27ff66979`; splitting it now would rewrite accepted history.
- [ ] Record `27ff66979d99ff4cc2709b41bfef46a271879a0e` as **BASELINE_COMMIT** in the report (or the authoritative `git rev-parse HEAD` if it has changed).
- [ ] Add the ledger record as a docs-only commit; this does not alter the measured baseline.
- [ ] Verify `git status` is clean before Stage A.

---

## 2. Instrumentation architecture (apply to all stages)

- [ ] Use the existing `preview_diag` / `Correlation` infrastructure (`apps/desktop/src-tauri/src/preview_diag.rs:114-136`, stage fields exported at `:765-797`). Do **not** introduce a parallel diagnostics architecture.
- [ ] Keep the ORPV v2 frame identity model unchanged (`preview_identity.rs:9-25`): `context_id`, `generation`, `revision`, `sequence`, `timestamp_us`, `frame_index`, plus `width`/`height`.
- [ ] Use low-overhead counters, bounded histograms and **sampled** structured traces. No synchronous per-frame `info!`/`warn!` in the hot path.
- [ ] No blocking operations in the live render or decode tick.
- [ ] Bound diagnostic memory (fixed-capacity ring/histogram; no unbounded `Vec` growth).
- [ ] Diagnostics must be disableable or sample-rate configurable.
- [ ] Verify instrumentation does not itself materially change playback (release A/B with sampling on vs off).
- [ ] **Overhead acceptance (sampling-on vs sampling-off, same packaged release build, same controlled workload, repeated runs):** compare **both p50 and p95** frame latency, not p50 alone; if **either** regresses by more than **5%**, investigate and reduce overhead before accepting the instrumentation. Retain absolute timings as well as percentages. The 5% figure is a chosen engineering tolerance, not a universal standard or code-derived constant.
- [ ] Keep queue waiting time **separate** from processing time in every stage (a 20 s job that waited 15 s and processed 5 s is a different problem from a 20 s job that processed 20 s).
- [ ] Treat presentation gaps (including >1500 ms) as **symptoms requiring correlation** with decoder misses, snapshot availability, render completion and delivery events — never as independent proof of a root cause.
- [ ] Obey line limits (skill §3): keep touched files ≤320 lines; 321–400 is a warning; >400 needs an architectural exception. Extract new instrumentation into focused modules rather than growing already-large files.
- [ ] Each instrumentation stage is its own focused commit: tests → affected crate → audit.
- [ ] Keep instrumentation **minimal** and tied to existing correlation infrastructure; instrumentation must not become a second large engineering project. Add only hooks that answer a stated performance question.

**Instrumentation correctness (separate from overhead acceptance):**
- [ ] Test correlation-identity continuity: the same ORPV identity appears in every stage event for one frame.
- [ ] Test event ordering: receive → parse/pad → enqueue → GPU completion where measurable → `canvas_raf_observed_us`.
- [ ] Test missing-event detection: a dropped stage is reported, not silently treated as zero.
- [ ] Test bounded diagnostic memory: counters/histograms/trace buffers stay within a fixed cap under sustained playback.
- [ ] Passing a "hook exists" test is **not** sufficient — prove timestamps are correlated and overhead is acceptable.

---

## 3. Stage A — Media ingestion

**Files:** `commands/media.rs` (`import_stored_media_as` `:249-303`, `octavius_import_media` `:317-334`, `octavius_ingest_blob_finish` `:501-541`, `octavius_extract_thumbnail` `:552-582`, `octavius_extract_audio` `:587+`); `rust/engine/crates/octavius-app/src/asset_store.rs` (`ingest_media_file_as` `:179-239`); `rust/engine/crates/octavius-app/src/media_ops.rs` (`prepare_import_with_provenance` `:212-264`); `state/core.rs` (`import_slot` `:107`).

### Fields to record

- [ ] `import_slot` queue wait (time from command start to lock acquisition).
- [ ] SHA-256 duration (the single source hash pass).
- [ ] `fs::copy` duration.
- [ ] FFprobe duration.
- [ ] Project-store insertion / commit duration.
- [ ] Total import duration.
- [ ] File bytes.
- [ ] Deduplication result (hit / miss / re-staged truncated copy).
- [ ] Queue wait for thumbnail generation, blob finalization and audio extraction.

### Checklists

- [ ] Thread a small timing context through `project_ingest_source` → `ingest_media_file_as` → `import_stored_media_as` without changing function semantics.
- [ ] Emit sampled structured trace with all fields above, keyed by import request id.
- [ ] Add a source-scan test that the timing hooks exist and the stage order is unchanged.
- [ ] Run targeted tests → shell lib suite → audit → commit `instrument(import): measure ingestion stages and media-job queue wait`.
- [ ] **Do not** replace the Windows kernel copy (`CopyFileW`) or change the hash/copy algorithm.
- [ ] **Do not** add progress UI in this phase (record timing only).

---

## 4. Stage B — Edit to first correct presentation

**Files:** `commands/media.rs:278`, `commands/dispatch.rs:185,312,329,360,380,413`, `state/core.rs:443-455`, `preview_pipeline/snapshot.rs:206-211,233-247,265-271`, `preview_loop/warmer_and_rebuilder.rs:152-244`, `preview_diag.rs`.

### Fields to record (single correlation chain)

- [ ] Edit revision.
- [ ] Cache invalidation timestamp.
- [ ] Preview generation.
- [ ] Snapshot rebuild start.
- [ ] Snapshot rebuild end.
- [ ] Snapshot publication (or discard as stale).
- [ ] First correct frame publication (ORPV identity).
- [ ] First correct frontend presentation.
- [ ] Cold vs warm session flag.

### Checklists

- [ ] Stamp `edit → invalidation → rebuild → publish → first frame → presentation` with the same correlation id.
- [ ] Separate cold start (nothing ever published) from warm invalidation in the report.
- [ ] Reuse `diag.active_stage_*` and `Correlation`; do not add a second correlation type.
- [ ] Add a test that the chain is emitted and that cold/warm are distinguishable.
- [ ] Run targeted tests → shell lib suite → audit → commit `instrument(preview): correlate edit to first correct presentation`.
- [ ] **Do not** modify cache invalidation semantics or generation safety.
- [ ] **Do not** defer invalidation to make the import command return sooner.

---

## 5. Stage C — Decoder request to returned frame

**Files:** `preview_pipeline/render.rs:236-266`, `octavius-playback/src/fast_path.rs:68-87,307-335`, `decoder/src/streaming/tail.rs:132-145`, `decoder/src/streaming/windows.rs:100-258`, `decoder/src/streaming/provider.rs:475-551`, `decoder/src/streaming/process.rs:61-120,281-324`, `decoder/src/types.rs:125-142`, `gpu/src/executor/media.rs:97,191,329-349`.

### Fields to record (live, still, scrub, historical)

- [ ] Timeline time.
- [ ] Clip display origin (`plan.display_from`).
- [ ] Clip trim origin (`plan.trim_from`).
- [ ] Computed source-media PTS (`source_ms`).
- [ ] Provider key.
- [ ] Actual FFmpeg output dimensions — recorded **at the spawn site** `decoder/src/streaming/process.rs:61-67`, where `preview_stream_dimensions_with(self.width, self.height, *self.decode_config.lock().unwrap())` computes `stream_w`/`stream_h`, and at `:112-114` where `-vf scale=WxH` is added to the command. Do **not** infer them from the source file's 3840×2160 dimensions.
- [ ] Decode configuration (`max_edge`) emitted at the same spawn-site hook.
- [ ] **Returned-frame dimensions recorded independently** from the `VideoFrame` delivered to the renderer (`gpu/src/executor/media.rs:269-270`: `f.width`, `f.height`, `f.data.len()`), not inferred from source metadata or from the spawn configuration. A mismatch between spawn config and returned frame is itself a finding to report.
- [ ] First decoder PTS (`first_pts_ms`).
- [ ] Requested PTS.
- [ ] Returned PTS.
- [ ] Buffer earliest/latest PTS.
- [ ] **Buffer coverage in milliseconds** (latest − earliest).
- [ ] Buffer depth.
- [ ] Pushed and served frame counts.
- [ ] Hit/miss reason (`buffer-empty`, `stream-not-covering`, etc.).
- [ ] Decoder throughput (frames/sec, derived from `pushed` over elapsed).
- [ ] Requested playback FPS.
- [ ] Prime latency (`prime_us`).
- [ ] Fetch latency (`fetch_us`).
- [ ] Stall count.
- [ ] Restart count.
- [ ] Fallback count.

### Checklists

- [ ] Preserve the verified time mapping: `timeline → clip-local → source → decoder → PTS`.
- [ ] **Do not** reintroduce the retracted 240 ms mismatch explanation.
- [ ] Log at sampled intervals, not every frame; use counters/histograms for hits, misses, restarts, stalls.
- [ ] Add a test asserting the time-mapping fields are populated and consistent.
- [ ] Run targeted decoder tests → full decoder crate → audit → commit `instrument(decoder): correlate request, buffer coverage and returned PTS`.
- [ ] **Do not** change decoder scheduling, restart behaviour, `PREFETCH_CAP`, or peek semantics.

---

## 6. Stage D — GPU to actual presentation

**Files:** `renderer/src/pipeline.rs:1126-1145`, `gpu/src/executor/passes.rs:557-690`, `frame_stream.rs:146-202`, `preview_identity.rs:9-25`, `preview_loop/delivery.rs:60-231`, `preview_diag.rs:114-136,693-702`, frontend `player/webgpu-preview-canvas.tsx:110-152`, `player/preview-blit-renderers.ts:114-145`, `player/native-preview.ts:148-151,696-697`, `player/webgpu-preview-state.ts:33-56`.

### Correlate by ORPV v2 identity

`context_id` · `generation` · `revision` · `frame_index` · `sequence` · `timestamp_us`

### Fields to record — as **separate events**

- [ ] Internal raster dimensions.
- [ ] Delivered dimensions.
- [ ] GPU execution time (`gpu_execute_ms`).
- [ ] Readback bytes and duration.
- [ ] ORPV payload bytes.
- [ ] Channel publication duration.
- [ ] Frontend receive time.
- [ ] CPU-side parsing and row-padding copy time.
- [ ] `writeTexture` enqueue duration.
- [ ] GPU completion, where measurable.
- [ ] `canvas_raf_observed_us` — the subsequent **canvas requestAnimationFrame observation timestamp**. This is a browser/WebView rendering-cycle observation, **not** proof of physical display presentation and **not** a GPU completion signal. Name the field `canvas_raf_observed_us`; do **not** name it `actual_presentation_timestamp`. The player has rAF infrastructure at `player/native-preview.ts:503-505` (coalesced flush), `player/live-playhead.ts:196-204` and `player/playback-resource-counters.ts:37-41`.

### Checklists

- [ ] Keep the five presentation events distinct: **receive → parse/pad → writeTexture enqueue → GPU completion → actual presentation (rAF timestamp proxy)**.
- [ ] **Do not** treat `writeTexture()` returning as completed or presented.
- [ ] **Do not** describe `canvas_raf_observed_us` as physical display presentation; it is a rAF observation by the canvas. Keep the full chain: receive → parse/pad → enqueue → GPU completion where measurable → `canvas_raf_observed_us`.
- [ ] Emit a per-frame sampled trace keyed by ORPV identity; add counters for bytes and gaps.
- [ ] Add a frontend test that receive/enqueue/present events are recorded separately.
- [ ] Run targeted tests → affected crates → frontend typecheck/tests → audit → commit `instrument(presentation): correlate ORPV frame from render to canvas`.
- [ ] **Do not** pool compositor resources or combine GPU submissions.
- [ ] **Do not** introduce shared-texture / zero-copy architecture.

---

## 7. Runtime test matrix (packaged release from BASELINE_COMMIT)

- [ ] Build packaged **release** application from `BASELINE_COMMIT`; verify logs show `profile=release`.
- [ ] Record CPU, GPU and memory utilisation alongside all timings.
- [ ] Use repeated runs; report p50 / p95 / **max** with **sample counts and repeated-run counts** alongside every statistic.
- [ ] Set a fixed minimum per scenario: **≥5 repeated runs** and **≥200 sampled frames per run** for playback stages; record the actual counts. A handful of frames cannot produce a meaningful p95.
- [ ] Run the sampling-on vs sampling-off overhead comparison under the same workload and reset conditions, with the same packaged release build.

**Operational definitions by stage (apply to every scenario; record the actual state for each run):**

| Stage | Cold | Warm |
|---|---|---|
| Import | First import of the source file; no staged copy; **dedupe miss** | Repeat import with the file/store state already present; **dedupe hit** |
| Snapshot | Fresh session; no previously published snapshot | Snapshot exists; followed by an edit and invalidation |
| Decoder | Provider not yet opened; no active stream; empty buffer | Provider already open with an established frame buffer |
| Presentation | First frame after a fresh session/context | Subsequent frames in an established presentation session |

Additional run-state requirements:
- [ ] Record `MediaProviderCache` state (open providers / cursors / routes) and snapshot availability (none / stale / fresh) for **every** run.
- [ ] Distinguish **first import (dedupe miss)**, **repeat import (dedupe hit)** and **import while another media job is queued or active** — these are different workloads; do not compare them as if equivalent.
- [ ] Do not compare a cold run against a warm run.

| # | Scenario | Source |
|---|---|---|
| 1 | Import a 4K source | 3840×2160 @ 25 fps, 43.8 s |
| 2 | Import while another media job is active (thumbnail / audio extract) | same |
| 3 | Drop the source onto the timeline | same |
| 4 | Play | same |
| 5 | Pause and resume | same |
| 6 | Seek | same |
| 7 | Scrub | same |
| 8 | Inspect a paused frame | same |
| 9 | Enter and exit historical preview | same |
| 10 | Repeat scenarios 1–9 | 720×1280 @ 29.97 fps, 9.1 s |

- [ ] Mark cold vs warm for every scenario using the definitions above; do not compare a cold run against a warm run.
- [ ] Use the actual media files from the pasted sessions where available.
- [ ] Do not kill a running benchmark; verify hang or stale binary before any process action (skill §4).

---

## 8. Final consolidated report (deliverable)

Produce one report containing:

- [ ] Actual stage timings (Stage A–D), p50/p95/max, with sample counts and repeated-run counts.
- [ ] Explicit baseline statement: `BASELINE_COMMIT` includes the 1920 decode cap; capped measurements are **not** representative of the original full-quality decode path.
- [ ] Queue wait vs processing time reported separately for every media job.
- [ ] Presentation gaps correlated with decoder/snapshot/render/delivery events, not treated as standalone diagnoses.
- [ ] Cold versus warm differences.
- [ ] Queue waiting time for all media jobs.
- [ ] Decoder throughput and buffer coverage (ms).
- [ ] Frame-identity correlation across render → readback → ORPV → receive → enqueue → present.
- [ ] Actual raster and transport dimensions per path (live / still / scrub / historical).
- [ ] Presentation gaps (count and distribution of gaps > 1500 ms).
- [ ] CPU / GPU utilisation and memory behaviour.
- [ ] Confirmed bottlenecks.
- [ ] False leads.
- [ ] Remaining unknowns.

### Decision classification (mandatory for every candidate fix)

| Candidate | Decision |
|---|---|
| One-pass hash + copy | `IMPLEMENT` / `BENCHMARK FURTHER` / `DEFER` / `REJECT` |
| Dependency-aware cache invalidation | `IMPLEMENT` / `BENCHMARK FURTHER` / `DEFER` / `REJECT` |
| Still/parked raster at delivered size | `IMPLEMENT` / `BENCHMARK FURTHER` / `DEFER` / `REJECT` |
| Decoder throughput / respawn | `IMPLEMENT` / `BENCHMARK FURTHER` / `DEFER` / `REJECT` |
| Composite pooling / single submit | `IMPLEMENT` / `BENCHMARK FURTHER` / `DEFER` / `REJECT` |
| Governor hysteresis | `IMPLEMENT` / `BENCHMARK FURTHER` / `DEFER` / `REJECT` |

- [ ] Each decision cites the measured number that justifies it.
- [ ] No decision is based on source-code suspicion alone.

---

## 9. Strict prohibition during this phase

Do **not**:

- [ ] Change rendering quality policy.
- [ ] Change decoder scheduling or restart behaviour.
- [ ] Change governor thresholds.
- [ ] Change frame-cache invalidation.
- [ ] Change the import copy algorithm.
- [ ] Pool compositor resources.
- [ ] Combine GPU submissions.
- [ ] Introduce shared-texture or zero-copy architecture.
- [ ] Modify export.
- [ ] Rewrite the preview system.

These require separate, evidence-based implementation tasks after the measured report exists.

---

## 10. Execution order

1. [ ] **Stabilise the baseline** — reconcile uncommitted changes, test, audit, commit, record `BASELINE_COMMIT`.
2. [ ] **Unified instrumentation** — Stages A–D, behaviour unchanged, one commit per stage.
3. [ ] **Packaged release measurements** — full test matrix, repeated runs.
4. [ ] **Root-cause ranking** — measured costs only.
5. [ ] **Targeted performance fixes** — separate task per confirmed bottleneck, each with tests and audit.
6. [ ] **Final performance acceptance** — repeat the same measurements, compare before/after.

---

## 11. Completion condition

- [ ] Instrumentation implemented and committed.
- [ ] Packaged release measurements executed across the full matrix.
- [ ] Consolidated report delivered with stage correlations, p50/p95/max, and decision classification.
- [ ] No performance fix started during this phase.
- [ ] Workstream ledger updated with baseline commit, instrumentation commits, and measurement results.

**Do not stop halfway to propose another architecture. Do not begin performance fixes during this phase. The next implementation decisions come from the measured results.**

---

## Appendix — verified source anchors

| Topic | File:line |
|---|---|
| Import command + slot | `apps/desktop/src-tauri/src/commands/media.rs:317-334` |
| Ingest (hash + copy + size check) | `rust/engine/crates/octavius-app/src/asset_store.rs:179-239` |
| Probe + precomputed hash | `rust/engine/crates/octavius-app/src/media_ops.rs:212-264` |
| `import_slot` declaration | `apps/desktop/src-tauri/src/state/core.rs:107` |
| Invalidate caches | `apps/desktop/src-tauri/src/state/core.rs:443-455` |
| Snapshot budget / retry | `apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs:11,169` |
| Snapshot invalidate / publish | `apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs:206-211,265-271` |
| Stale-while-revalidate | `apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs:152-244` |
| Still raster policy | `apps/desktop/src-tauri/src/state/core.rs:839-862` |
| Still call site | `apps/desktop/src-tauri/src/state/render.rs:326,357-367` |
| Time mapping | `apps/desktop/src-tauri/src/preview_pipeline/render.rs:236-266`, `octavius-playback/src/fast_path.rs:307-335` |
| Peek-only decoder | `rust/export/crates/decoder/src/streaming/windows.rs:100-258` |
| Spawn / scale filter | `rust/export/crates/decoder/src/streaming/process.rs:61-120,281-324` |
| Decode config → dimensions | `rust/export/crates/decoder/src/types.rs:125-142` |
| GPU execute timer | `rust/export/crates/renderer/src/pipeline.rs:1126-1145` |
| Blocking readback | `rust/export/crates/gpu/src/executor/passes.rs:557-690` |
| ORPV v2 wire header | `apps/desktop/src-tauri/src/preview_identity.rs:9-25` |
| ORPV send | `apps/desktop/src-tauri/src/frame_stream.rs:146-202` |
| Correlation | `apps/desktop/src-tauri/src/preview_diag.rs:114-136,765-797` |
| JS parse / upload | `apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:110-152`, `player/preview-blit-renderers.ts:114-145` |
| Frontend liveness | `apps/editor-ui/src/features/editor/player/webgpu-preview-state.ts:33-56` |
