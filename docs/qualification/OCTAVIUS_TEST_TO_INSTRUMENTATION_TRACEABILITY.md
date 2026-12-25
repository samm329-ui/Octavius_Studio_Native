# OCTAVIUS OAMR — Test-to-Instrumentation Traceability

**Status:** Design reconciliation deliverable. **No test case has been implemented or executed.**
**Companion:** `OCTAVIUS_QUALIFICATION_DESIGN_RECONCILIATION.md`, `OCTAVIUS_QUALIFICATION_READINESS_GATE.md`, and the eight reconciled documents in `docs/qualification/`.

---

## 1. Measurement-source classification and epistemic rules

Every test is classified by **where its measurements come from** (six exclusive/ combinable classes):

| Code | Class | Meaning |
|---|---|---|
| **N-ver** | Existing verified native telemetry | Direct timer/counter/ring at source-verified boundary in current checkout (`measured_direct` once runtime smoke passes) |
| **N-rt** | Existing telemetry requiring runtime verification | Hook or accessor exists in source but has not been executed in the real app (`unverified` until Gate G-0.2 / boundary audit passes) |
| **NEW** | New instrumentation required | Additive harness flag, feature-gated counter, read-only getter, per-frame sink or new driver (Buckets 2/3/4) |
| **OS** | External OS measurement | Win32 `GetProcessTimes`/`GetProcessMemoryInfo`/`GetProcessIoCounters`/Toolhelp32, DXGI `QueryVideoMemoryInfo`, `EnumDisplaySettings` |
| **ORACLE** | Independent media/output oracle | Full-path pinned FFmpeg 9.0.2 `ffprobe -count_frames`/`-show_frames`, raw RGBA/PCM decode, 40-cell CRC-8 barcode, closed-form ITU-R colour vectors, `parity_runner` state replay |
| **L5** | Actual manual editor interaction | Human-operated Tauri dev runtime / WebView2 / audio device; rAF and DevTools handle capture |

Epistemic tags on every metric: `measured_direct`, `calculated`, `estimated`, `inferred`, `unavailable`, `unverified`. **A test is never marked ready because an event name or telemetry field exists** — the boundary, completeness check and correctness oracle must all be real and independently testable.

**Readiness codes:** `B1-READY` (reusable as-is with external wrapper), `PREREQ` (blocked on named B2/B4/N item or fixture/model/hardware gate), `L5-GATED` (requires manual editor session + G-0.1/0.2/0.3), `LIMITED` (required metric explicitly `UNAVAILABLE`/`UNVERIFIED`, e.g. physical presentation).

---

## 2. Instrumentation dependency graph

```text
[Preflight: PF-1..PF-4 RAM/commit/disk/AC + pinned FFmpeg 9.0.2 + fresh binary SHA]
                                    │
                                    ▼
Stage -1: provenance, environment, sequential -j 1 builds  ──► binary_manifest.json
                                    │
                                    ▼
Stage 0: G-0.1 clock │ G-0.2 MDS smoke (L5) │ G-0.3 A/B (Arm A = MDS OFF) │ G-0.4 boundary_audit
       + FIXTURE_VALIDATION (8pt) + oracle negative controls + capability matrix
                                    │
                                    ▼
Stage 1: M0_current + empirical self-noise band (N>=5 process runs, context_key SHA)
                                    │
      ┌─────────────────────────────┼─────────────────────────────────────────┐
      ▼                             ▼                                         ▼
N-ver + OS + ORACLE            PREREQ: B2-1..B2-9 / P0-1..P0-6 / P1-1..P1-6   L5-GATED: operator
(history getters,              (decode_stress warm/list/barrier,                (presentation-trace,
 decode_stress stock,           FrameTimings P1-5, qual_render_loop N-05,       preview_perf export,
 StageGuard aggregate,          history_matrix B2-4, qual_export_project N-11,  AudioSession device,
 PerfReport, CRC-8 barcode)     audio prepass N-07, role sampler N-01)          window visibility)
      └─────────────────────────────┼─────────────────────────────────────────┘
                                    ▼
       3 verdict axes + 12-field ScenarioGateSpec + DAG stop-on-failure
       (correctness FAIL or required measurement INCOMPLETE ⇒ dag_continue_allowed = false)
```

**Non-duplication rule:** existing reliable native instruments (`History` public counters, `DecodeRing::snapshot()` via `PerfReport`, `StageGuard`, `presentation-trace.ts` handle, `decode_stress`, `stress_campaign`, `project_scale_bench`, Win32 process sampler) are reused; no parallel observability system is created. MDS is optional/additive for L1–L4 and used only under the §3 field gate for L5.

---

## 3. Complete 39 + 1 test cross-reference (test ID × matrix × gap × instrumentation)

### 3.1 History (Domain 1)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-HIS-01` | L1 | D.1 | `octavius-core/src/history.rs:858,875,880`; `octavius-app/examples/project_scale_bench.rs:782,836–837` | N-ver (`snapshot_pushes`/`delta_pushes`/`bytes`), NEW (`qual_counters` optional), ORACLE (`f64::to_bits()`) | B1 (`splitcompare` 2 cases) + **B2-4** `history_matrix_bench` (new example); P0-4 **resolved (zero getter)**; `qual_counters` only for sub-kind/batch clone count | `Instant` around `Store::dispatch`/`undo`/`redo` outside ULP oracle; `(Δsnap, Δdelta)` outside timers; fallback reason `derived_from_command_type`; exact 0-ULP undo/redo + delta inverse; `PERF-005` pre-fix drift ⇒ `failed_correctness` strict contract with `pass_for_decode_and_render`/`pass_for_state_integrity` split | **PREREQ** (B2-4 for full matrix; stock 2 cases B1-READY) |
| `TC-HIS-02` | L2 | D.1 | `octavius-core/src/history.rs`, `octavius-app/examples/parity_runner.rs`, `dispatch.rs:216–220,448–570` | N-ver (public `History` getters), NEW (test allocator / optional `qual_counters`), ORACLE (`Project` equality + `to_bits`) | B1 (core tests, `parity_runner`) + tiny batch replay test; P0-4 resolved | Full undo→initial and redo→final exact equality; `snapshot_pushes` matches recorded fallback list; non-inverse delta rejected; `batch_clone_bytes` `unavailable` without allocator/counter | **PREREQ** (small new test; push counts B1-READY) |
| `TC-HIS-03` | L1/L2 | D.1 | `octavius-app/src/persistence_ops.rs:61–83,171–182`; shell `commands/project.rs:170–185` (`PERF-010` 2nd serialize) | N-ver (`Instant` spans, file metadata), ORACLE (reopen `Project` equality), L5 (shell save arm) | B1 (`stress_campaign --reload-every` exact save/reload) + small fault injection + optional `qual_counters` serialize count; L5 shell arm separate | Save/parse/reopen timers outside library; file bytes == `metadata().len()`; failed save never clobbers last-good file; `serialize_calls_per_save == 1` only with counter | **PREREQ** (L1/L2 timing + oracle B1-READY; shell `PERF-010` arm L5-GATED) |
| `TC-HIS-04` | L5 | D.1 | `apps/desktop/src-tauri/src/commands/dispatch.rs`; `mds-client.ts:634–664` | L5, N-rt (MDS command span / frontend `ipc` span), OS (Win32 monitor) | B5; G-0.1 clock anchor, G-0.2 MDS smoke, G-0.3 A/B non-intrusiveness; `FX-PROJ-LARGE-2000` | MDS `ipc` span = round trip (not transfer), never summed with backend command span (D8); visual edit count + undo/redo layout equality; `events_dropped` lower bound only (D3) | **L5-GATED** |

### 3.2 Decoder (Domain 2)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-DEC-01` | L3 | D.2 | `decoder/examples/decode_stress.rs:422–486,598–607,877,890–932`; `decoder/src/streaming/process.rs:189,245`; `video_provider.rs:66–71,105–108` | N-ver (stock `seq` cold-inclusive, `first_frame_us`, `open_us`, `outcome`), NEW (**B2-9** warm/list/raw samples), OS (100 ms tree sampler), ORACLE (external CRC-8 barcode, 0 orphan children) | B1 stock + **B2-9 prerequisite** for warm-excluded p95 & `--media-list`; PF-3 ≥3.5 GiB for **N=12** cell (`aborted_preflight` otherwise); `FX-VID-30-LONGGOP-720P` | `--media` single PathBuf replicated (no cross-stream isolation in stock); `i=0` included in `seq_us`; exit 0 AND `outcome == PASS` AND `sequential.count == streams*300` AND barcode dims/identity; zero orphan `ffmpeg.exe`/`ffprobe.exe` | **PREREQ** (stock concurrency B1-READY; warm/cross-stream `unavailable` until B2-9) |
| `TC-DEC-02` | L3 | D.2 | `decode_stress.rs:520,622–633,906` | N-ver (seek latency, `max_abs_seek_delta_ms`), NEW (**B2-9** per-seek barrier & `seek_delta_ms` distribution), ORACLE (seek barcode) | B1 stock first-barrier arm + **B2-9 prerequisite** for per-seek simultaneous release and `seek_pts_error_ms` percentiles; PF-3 for N=12 | Stock barrier once before seek loop; `seek_delta_ms` internally computed but summary exposes only `max_abs`; tolerance from code seek contract; 0 decode errors; zero cross-stream mix-ups | **PREREQ** (stock arm B1-READY; per-seek/delta `unavailable` until B2-9) |
| `TC-DEC-03` | L2 | D.2/D.5 | `decoder/src/ffmpeg/resolver.rs`, `types.rs:823,884`, `color/src/frame.rs:49–64`, `examples/bitdepth_probe.rs` | N-ver (`canonical_source_bits`, `DecodeSample` fields), NEW (matrix runner), ORACLE (pinned `ffprobe` metadata + patch RGB) | B1 (decoder lib/resolver tests) + B3 matrix runner + N-02 fixtures + 5-state capability table | `SUPPORTED_END_TO_END` only with real pixel/PTS pass; `ENUM_OR_METADATA_ONLY` never promoted; dimensions match output box (`with_output_box` / `max_edge`) | **PREREQ** (N-02 fixtures + matrix runner) |
| `TC-DEC-04` | L5 | D.2/D.3 | `commands/preview.rs:719,740,769`; `preview_perf.rs`; `perf_decoder.rs:18,195` | L5, N-ver (`PerfReport.decode_samples`, `decode_counters`, `FrameSample`), NEW (**P0-2** observed-count wrap proof), OS (governor state) | B5 + P0-2 segment drain rule; `DECODE_RING_CAPACITY = 1024` → ≤1–2 s segments at 12 streams; `editor_governor_active` | `octavius_preview_perf_reset` then `export` per segment; lifetime counter deltas (`reset` does not clear counters); `frames_observed` vs retained length proves no wrap; 0 `reader_decode_error` flood or explained fallback; no >2 s stuck preview | **L5-GATED** (P0-2 wrap check required) |

### 3.3 Rendering, transport, GPU and presentation (Domain 3)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-RND-01` | L2/L3 | D.3 | `runtime/src/profile.rs`, `pipeline.rs`, `renderer/src/pipeline.rs:1492,1511–1531`; new `qual_render_loop.rs` | N-ver (`StageGuard` aggregate mean/min/max), NEW (**N-05** per-frame `Instant` + `last_node_timings()`), OS (GPU util), ORACLE (golden pixels) | B1 (`export_profile` coarse reference) + B3 **N-05** (primary per-frame p95) + B6 adapter gate | `render_eval` p50/p95 from per-frame series, **not** `StageGuard` avg; cold 30 frames separated; producer tag enforced; pixel hash/PSNR on frames 0/60/119; backend matches requested | **PREREQ** (N-05) |
| `TC-RND-02` | L2 | D.3 | `gpu/src/executor/*`, `readback_ring.rs`; `qual_render_loop.rs` | NEW (submit vs poll/map timers, `TIMESTAMP_QUERY` probe), OS (DXGI local VRAM), ORACLE (readback reference pixels) | B3 **N-05** + B6 discrete adapter | Pure GPU fence timing **`UNAVAILABLE` unless wgpu `TIMESTAMP_QUERY` resolves**; CPU submit + blocking readback wall reported with exact boundary; `in_flight_bytes == 0` after drain | **PREREQ** (N-05; pure GPU exec `LIMITED`) |
| `TC-RND-03` | L2/L3 | D.3 | `preview_pipeline/ring.rs:629,636,669`; `frame_stream.rs`; `protocol/src/perf.rs` | N-ver (`PerfRing`/`DecodeRing` wrappers, `note_ipc`), NEW (**P1-5** non-consuming `FrameTimings` export at `ring.rs:636`; **N-06** ring/queue driver), L5 (`presentation-trace`) | B3 **N-06** (headless `PerfRing`/`DecodeRing` only) + **P1-5** (product `PreviewRing` residency) + L5 cross-check; shell test link only under PF-3 single attempt | Never call destructive `take_frame_timings` externally (256-slot wrap + production consumer race); newest-wins delivery within same generation; monotonic sequence; embedded counter pixel integrity; all inflight released | **PREREQ** (N-06 + P1-5) |
| `TC-RND-04` | L5 | D.3 | `presentation-trace.ts:22,52,88–99,133,140–173`; `commands/preview.rs:740`; `webgpu-preview-state.ts` | L5, N-ver (`__octaviusPresentationTrace` DevTools handle, `PerfReport`), N-rt (`valid_for_current_request` runtime check) | B5; G-0.1/G-0.2/G-0.3; segment ≤8 s (`count == retained.length`); `localStorage["octavius.presentationTrace"]="1"` or `.enable(true)` | `receive_us`, `parse_us`, `padding_us`, `enqueue_us`, `ack_rtt_us`, rAF proxy; `FrameSample.presented` → `published_to_ring`; **`gpu_complete_us` and physical presented FPS `UNAVAILABLE`**; frozen canvas >1500 ms failure | **L5-GATED / LIMITED** |

### 3.4 Frame-rate pacing, VFR and seeking (Domain 4)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-PAC-01` | L3 + L5 | D.4 | `preview_perf.rs` (`FrameSample.deadline_miss`, `superseded`, `total_us`, `dropped_frames`), `preview_diag.rs` | N-ver (`FrameSample`), NEW (`coalesced` structured export / `octavius_perf_snapshot` key check), L5 (playhead + `presentationTrace`) | B3 N-06 headless pace reference + B5 L5 + B6 display Hz/visibility | Accounting equation `scheduled_unique == delivered_unique + coalesced + explicitly_dropped`; no generation regression; per-phase budget miss rate; recovery after overload | **PREREQ/L5-GATED** |
| `TC-PAC-02` | L2 + L5 | D.4 | `octavius-core/src/{time.rs,timebase.rs,wire_time.rs}`; `decode_stress` provider loop | N-ver (`DecodeSample`/`get_frame` PTS), ORACLE (`FX-VID-VFR-PATTERN` exact `pts_truth_ticks` + CRC-8 barcode), L5 (playback timestamp) | B3 VFR selection-rule test + N-02 VFR fixture + B5 L5 arm | Exact frame count; no duplicate PTS; VFR pattern preserved within half source tick; `30000/1001` frame `k` error <1 ms after 1,000 frames via rational arithmetic; player frame-selection rule asserted from source | **PREREQ** (L2; L5-GATED) |
| `TC-PAC-03` | L5 + L2 | D.4 | `preview_pipeline/ring.rs` generation fences; `presentation-trace.ts:60–61`; `webgpu-preview-state.ts` | N-rt (generation fence unit arm + `valid_for_current_request` runtime proof), L5 (seek storm), ORACLE (final colour C pixel patch) | B3 N-06 L2 fence tests + B5 L5 seek storm + Stage 0 `FrameSample.generation` real-path verification | Final settled frame = colour C with `valid_for_current_asset == true`; 0 pre-seek generation painted after fence; `seek_command_response_ms` distinct from `first_frame_after_seek_ms` | **L5-GATED** (runtime validity flags unverified) |

### 3.5 Colour and precision (Domain 5)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-COL-01` | L1/L2 | D.5 | `color/src/{spaces.rs,transform.rs,lib.rs}` (`Matrix`/`Transfer`/`Primaries` `from_code`) | N-ver (`ner-color` 65 tests), NEW (**N-03** golden vectors), ORACLE (closed-form ITU-R formulas) | B1 + B3 N-03 + Stage 0 code-map verification | ≤1 LSB target-depth error from independent formula (never calling production conversion as oracle); negative control wrong matrix must fail; `from_code` unknown → `None` | **PREREQ** (N-03; unit slice B1-READY) |
| `TC-COL-02` | L2 (+L5) | D.5 | `color/src/frame.rs:49–64`; `decoder/src/types.rs` `canonical_source_bits`; `bitdepth_probe` | N-ver (`canonical_source_bits`, `PixelFormat`), NEW (pipeline raw RGBA readback), ORACLE (pinned FFmpeg swscale at matched frame index + patch RGB + barcode alignment) | B1 (`bitdepth_probe` pilot) + B3 N-03 + N-02 lossless 8/10-bit fixtures + B6 adapter | `canonical_source_bits() >= 10` on 10-bit canonical path; >256 distinguishable ramp levels in `Rgba16FloatQuality`; matrix/range tag **and** patch pixel check; never metadata alone | **PREREQ** (N-03 + N-02) |
| `TC-COL-03` | L2 | D.5 | `color/src/spaces.rs` `from_code` (PQ 16 / HLG 18 code verified before use) | NEW (**N-04** PQ/HLG capability probe), ORACLE (known nits patch transfer ratio + `ffprobe color_trc`) | B3 N-04 + N-02 HDR fixtures (encoder/tag probe) | Strict 5-state outcome; `DECODER_LEVEL_ONLY` when transfer ignored; `SUPPORTED_END_TO_END` only when pixel transfer curve verified | **PREREQ** (N-04 + N-02) |

### 3.6 Audio (Domain 6)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-AUD-01` | L2 + L5 | D.6 | `audio_session.rs:382,1451–1530,2668–2682,3795,3894,4465–4485,9119–9157` | N-ver (`StreamStats.underruns` = silence-filled frames, `underrun_autopaused` non-destructive, `clock_playhead_ms()`), NEW (calibrated CPU-load arm), OS (device endpoint), L5 (real device) | B1 in-crate `#[cfg(test)]` overload hook (`inject_worker_delay_ns` is test-only — external examples cannot use it) + B5 real-device arm + B6 endpoint check | ≥3 underruns/1 s ⇒ auto-pause (in-crate unit test); `was_underrun_autopaused()` once at window end; `playhead` monotonic; **no audio device ⇒ `UNVERIFIED`**, never PASS with 0 underruns | **PREREQ** (L2 unit) / **L5-GATED** (device) |
| `TC-AUD-02` | L5 (+L2) | D.6 | `audio_session.rs:2668,2675,1530`; `presentation-trace.ts`; `native-playhead-anchor.ts`; fixture `av_sync_events` | L5, NEW (**N-08** paired sampler + optional WASAPI loopback), ORACLE (`FX-AV-SYNC-PCM.mov`/`AAC.mp4` click+flash `k_m`), N-rt (shell status command) | B3 N-08 + B5 real editor + audio device + B6 physical loopback rig | Pair click `m` (`s_m = m*sample_rate`) to flash frame `k_m = ceil(m*fps_num/fps_den)` and subtract exact fixture quantization; `digital_pipeline_offset_ms` reported; physical acoustic/HDMI chain **`UNAVAILABLE`** without rig; numeric pass threshold `REQUIRES_OWNER_APPROVAL` | **L5-GATED / LIMITED** (N-08 + target approval) |
| `TC-AUD-03` | L2 | D.6 | `audio/src/lib.rs:1337–1404,1522–1531` (`ClipVoice::new` / `DryVoice` pre-pass) | N-ver (`ner-audio` tests + `PERF-011` 5× parallel runs), NEW (**N-07** test-internal construction vs loop timers + PCM byte equality), ORACLE (bit-exact PCM SHA/byte equality) | B1 + B3 N-07 + B2-8/P1-1 test-internal timing preferred (zero production edit) | `ClipVoice` construction vs streaming mix separated; bit-exact PCM (byte equality, first mismatch index; no hash needed); all samples finite; exact sample count; L/R 440/554 Hz Goertzel; `PERF-004` ~50% is `engineering_expected_result` | **PREREQ** (N-07) |

### 3.7 Effects, compositing, transitions, captions, masks (Domain 7)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-FX-01` | L2 | D.7 | `ner-effects` registry, `ner-evaluation`, `ner-renderer`, `gpu/src/executor/{passes.rs,effects/shader.rs}`; protected `transitions.rs` read-only | N-ver (`StageGuard` means), NEW (**N-09** pixel-oracle scaling + `gpu_submits_per_frame` atomic), NEW (caption stage timer), ORACLE (CPU vs GPU / directional + blend math) | B1 renderer/evaluation/captions tests + B3 N-09 + N-05 timed engine + B6 adapter | Only registered effects/transitions; hue rotate 0°≡360°, linear dissolve midpoint = 0.5 blend, `roll`/`slide` clamp/NaN via public APIs (never editing protected `transitions.rs`); format-derived tolerance | **PREREQ** (N-09/N-05) |
| `TC-FX-02` | L2 | D.7/D.9 | `mask-intel/src/cache.rs:120–145,186,223–241,404–408`; `commands/mask_intel.rs`; `commands/mattes.rs` | N-ver (`byte_budget()`, `effective_budget_for_tier()`, `retained_bytes()`, `accounting_bytes()`), NEW (hit/miss/eviction atomics), ORACLE (matte pixel vs uncached) | B1 `ner-mask-intel --lib cache` tests as-is + small coherency test | `retained_bytes() <= effective_budget_for_tier(tier)` (`B/4` Critical); deterministic `evict_lru_to` equality; 0 stale hits after param/range invalidation; 0 deadlock under concurrent get/put; `still_cancel_to_release_us` **never** reused for mask cancel | **PREREQ** (unit slice B1-READY) |
| `TC-FX-03` | L2/L5 conditional | D.7 | `commands/mask_intel.rs:46,349`; `mask-intel` provider | NEW (preprocess/model/postprocess timers), N-rt (MDS mask spans), L5 (mask UI) | B6 **local model weights gate** — absent ⇒ `status = aborted_preflight`, `MODEL_WEIGHTS_UNAVAILABLE`, TC `UNVERIFIED` (never mock as end-to-end proof) | Mask IoU on synthetic geometric shape > fixture-derived threshold; cancel→quiescence bounded; cached matte pixel-equals uncached; `still_*` fields not applicable | **PREREQ** (model weights + N-new timer) |

### 3.8 Export (Domain 8)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-EXP-01` | L1/L2 | D.8 | `runtime/examples/export_profile.rs:329–475` (exit 0 on `Err` at `:441`); `runtime/src/profile.rs`; `runtime/src/pipeline.rs` | N-ver (`StageGuard` aggregate, wall ms), NEW (B2-1/B2-2 per-frame or JSON summary), OS (byte-exact WS/private), ORACLE (pinned `ffprobe -count_frames` on **every** `out-<i>.mp4`) | B1 rebuilt release `export_profile` + external wrapper (mandatory) + B2-2/P1-2 optional + P0-5 optional; `OCTAVIUS_PROFILE_*` explicit | Parse stdout `RUN n: FAILED` (exit 0 is **not** success); `ffprobe -count_frames` == 60/120; PTS monotonic; `export_profile` internal `testsrc2` recipe never mixed on Axis 3 with external CRF-18 fixtures; H-1 release historical only as `CROSS_REVISION_HISTORICAL_REFERENCE` | **B1-READY** (with mandatory wrapper) |
| `TC-EXP-02` | L2 | D.8 | `runtime/src/validate.rs:583–599,606,611`; `pipeline.rs:2278`; `export_profile` | N-ver (validate tests + `StageGuard`), OS (100 ms memory guardrail), ORACLE (pinned `ffmpeg`/`ffprobe` full-res decode bytes) | B1 + PF-3 ≥3.5 GiB + live guardrail (0.8 GiB/10 s) | `decoded_bytes == w*h*4` exact (14,745,600 @1440p; 33,177,600 @4K); final promoted MP4 valid; `ffprobe -count_frames` exact; centre-pixel internal check is weaker than external full-frame check | **PREREQ** (PF-3 + guardrail) |
| `TC-EXP-03` | L2 | D.8 | `muxer/src/lib.rs`, `runtime/examples/qual_export_project.rs` (N-11), `protocol/src/messages.rs:113–145` (`ExportSettings`) | N-ver (`ner-muxer` 40 tests), NEW (N-11 cancel/summary), OS (Win32 child census + partial-file lock-release proof), ORACLE (pinned `ffprobe`) | B1 + B3 **N-11** + external fault-injection runner; real `ExportSettings` tuples (no `ExportPreset` enum) | 0 surviving `ffmpeg` children after cancel grace; stderr drain no pipe deadlock; failed/cancelled job never overwrites valid destination; `abs(audio_duration - video_duration)` within derived codec priming tolerance; partial file deletable (lock released) | **PREREQ** (N-11) |
| `TC-EXP-04` | L2 (+L5) | D.5/D.8 | `ner-color`, `runtime/src/pipeline.rs`, `crates/snapshot` (candidate) | N-ver (render pipeline APIs), NEW (canonical preview headless readback; avoid `render_monitor_with_providers` trap), ORACLE (sequential raw RGBA decode at matched frame index + patch MAE/PSNR) | B3 N-03 + L5 optional spot check (**no OS screenshots for pixel truth**) | Barcode frame-index alignment before PSNR; global colour-cast absence; differences classified by config (`Rgba8Fast` vs working `Rgba16Float`, `max_edge` preview cap) vs defect | **PREREQ** (N-03) |

### 3.9 Memory, caches, ownership, admission (Domain 9)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-MEM-01` | L2 | D.9 | `resource_pressure.rs:41–71,175,533,562`; `frame_cache.rs:294–300,680`; `renderer/src/types.rs`; `audio/src/lib.rs`; `mask-intel/src/cache.rs:120–145` | N-ver (OAMR `SubsystemAccounting`, public cache getters), NEW (**P1-4** read-only getters only where private + cache counters), OS (Win32 WS/private), ORACLE (hit content equality) | B1 filtered per-crate cache tests serialized (`--test-threads=1` for global state) + B2-7/P1-4 + Stage -1 count-vs-byte cap audit | `retained_bytes <= effective_budget_for_tier` per actual cache contract (never assume all byte-capped); `TemporalFrameCache` count-cap labelled `estimated` bytes if count-capped; `accounting_bytes()` balanced on drop; `PERF-009` 0 deep-copy allocations on hit via test allocator + `Arc::ptr_eq` | **PREREQ** (getter/cap audit) |
| `TC-MEM-02` | L2 + L5 | D.9 | `global_resource_snapshot()`, `resource_telemetry.rs`; `runtime/src/pipeline.rs:189–204` (`run_export_job`) | N-ver (OAMR categories), OS (N-01 WS/private/handles/threads + child PIDs), NEW (**N-10** 2 warm + 30 measured cycles), L5 (project close) | B3 **N-10** + N-01 + B5 L5 close-project arm + MDS off on primary arm | 0 orphan children; OAMR close-owned categories return to baseline; plateau vs monotonic slope with moving-block CI; OS allocator retention caveat (`inferred`, not confirmed leak from RSS alone) | **PREREQ** (N-10/N-01) |
| `TC-MEM-03` | L2 | D.9 | `resource_pressure.rs:41–71,175–180,235–284,533–562` | N-ver (`ner-protocol` 68 tests as-is), NEW (tiny synthetic 16 GiB `MachineProfile` ceiling test only if gap) | B1 as-is | 14/14 `RECLAIMER_POLICY` rows with non-empty `Exempt` reasons; `TIER_RISE_SAMPLES = 2`, `TIER_FALL_SAMPLES = 4`; `DEFAULT_HARD_CEILING_BYTES = 768 MiB`; API tier injection (never exhaust real OS RAM); `Essential` bypass | **B1-READY** |

### 3.10 Threads, locks, queues, scheduling, subprocesses (Domain 10)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-THR-01` | L3 support | D.10 | `decode_stress.rs` built-in 100 ms monitor; `tools/qual-orchestrator` N-01 Win32 sampler | N-ver (`decode_stress` process stats), OS (N-01 `GetProcessTimes`/`GetProcessMemoryInfo`/`GetProcessIoCounters`/Toolhelp32) | B1 + B3 N-01 (extends stock sampler, no duplicate); runs only alongside parent L3 scenario | CPU% normalized explicitly (0–100% of all logical CPUs **and** raw core-equivalents); `process_private_bytes` sum caveat stated; page-fault/I/O bursts correlated to p95 latency; sampler self-overhead <5% of one core | **PREREQ** (N-01) |
| `TC-THR-02` | L2/L3 | D.10 | `decoder/src/streaming/process.rs:103–120,408–427` (`kill_child_tree`); `muxer/src/lib.rs`; `qual_export_project --cancel-after-s` | N-ver (crate cancel tests), NEW (N-11 cancel wrapper), OS (PID/creation-time census + handle lock proof) | B1 + B3 N-11 + N-01; 12-session arm requires **PF-3 ≥3.5 GiB** | 0 surviving `ffmpeg`/`ffprobe` children after code-derived grace; 0 leaked threads beyond declared pools; `worker_panics == 0`; `lock_poison_recovered == 0`; partial file delete/rename succeeds | **PREREQ** (N-11/N-01) |
| `TC-THR-03` | L2 | D.10 | `protocol/src/perf_decoder.rs`, `preview_diag.rs:578–590`; `WindowLimiter`/bounded channel (visibility check) | NEW (**N-06** headless producer/consumer queue + `GetThreadTimes` idle CPU), N-ver (`preview_diag::worker_wait_exit` where shell path) | B3 N-06; synthetic queue model explicitly labelled `synthetic_queue_model` if product queue not publicly reachable | Residence + service time ≈ end-to-end delay; FIFO where policy specifies; queue bound holds; idle `thread_cpu_delta / wall_delta` near measured OS floor (no busy-spin); no deadlock | **PREREQ** (N-06) |

### 3.11 Development runtime (Domain 11)

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-DEV-01` | L5 | D.11 | `tauri dev`, Next.js dev server, WebView2 processes, `ShellProbe.extra` (D10 thin) | L5, OS (**N-01** role-aware sampler via command line/PPID), N-rt (MDS environment hints only) | B5 + B3 N-01; DevTools closed for baseline, recorded if open | 100% descendant PIDs classified (`unclassified_child` bucket with command line); sum of private bytes reported with shared-page caveat; never blame WebView2 helpers on "Octavius leak" | **L5-GATED** |
| `TC-DEV-02` | L5 | D.11 | `apps/editor-ui` React/dev runtime; `PerformanceObserver("longtask")`; Next.js dev log | L5, N-ver (browser Long Tasks API ≥50 ms W3C definition), ORACLE (`source_fingerprint` before == after) | B5 + DevTools read-only snippet + **passive HMR only (zero repo edits)** | Any HMR/reload overlapping window flagged `dev_runtime_contaminated: true` and excluded; `HMR_NOT_OBSERVED` when none; `tracked_diff_sha256` and `untracked_source_manifest_sha256` bit-identical before/after (harness violation if changed) | **L5-GATED** |

### 3.12 Long-session stability (Domain 12) + dedicated 4-hour scenario

| TC ID | Level | Matrix | Real source path (verified) | Measurement source class | Gap bucket & prerequisite | Boundaries / correctness oracle | Readiness |
|---|---|---|---|---|---|---|---|
| `TC-LNG-01` | L6 | D.12 | `stress_campaign.rs` (media-free oracle), `parity_runner.rs`, `global_resource_snapshot()`; `FX-PROJ-2640-4H-STRUCTURE` | N-ver (OAMR + History counters), OS (N-01 10 s), NEW (**N-11** media-bound time-bounded soak driver), ORACLE (`parity_runner` state hash) | B1 structural arm + B3 N-11/N-01 + **PF-4** + MDS off primary; exact `total_wall_s = 9000`, `warmup_wall_s = 1800` (2 cycles), `measured_wall_s = 7200` (8 measured cycles), +60 s post-cleanup | 10 cycles total (2 warm + 8 measured); 0 panics/deadlocks/orphan children; OAMR budgets respected; final save/reopen equality; moving-block bootstrap slope; `RESOURCE ANOMALY` labelled `inferred` | **PREREQ** (N-11 + PF-4 host RAM) |
| `TC-LNG-02` | L6 + L5 | D.12 | Real Tauri/WebView2 session + MDS terminal session | L5, N-rt (MDS baseline profile D1/D3/D9), OS (N-01 role sampler), NEW (two arms L/M) | B5 **human operator** + G-0.2 (Arm L) + PF-4 + canonical disk formula | **Arm L** (MDS on, memory growth tagged `MDS_ON_MEMORY_GROWTH`) vs **Arm M** (MDS off, clean retention slope) — catalog compliance and measurement purity both preserved; 0 `write_errors` for MDS quantitative claims; round 1 warm-up excluded from rounds 2–6 slope | **L5-GATED** (operator + PF-4) |
| `TC-LNG-03` | L3 | D.12 | `qual_export_project.rs` (N-11), `FX-VID-LONG-720P-{10MIN,30MIN,60MIN}` | NEW (**N-11** external project CLI with strict exit + `CancellationToken`), N-ver (`OCTAVIUS_EXPORT_PROFILE=1`), OS (N-01 1 s), ORACLE (pinned `ffprobe -count_frames` + ≥100 barcode spot checks + audio clicks) | B3 N-11 + N-02 long fixture + PF-3/PF-4 + canonical disk formula | 10-min gate before 30/60 min; exact decoded frame count; non-silent audio stream with derived duration tolerance; 5-min sliding throughput buckets; validation time outside export wall timer | **PREREQ** (N-11 + N-02) |
| `TC-LNG-04` | L6 + L3 + L5 | D.12 | `FX-PROJ-2640-4H-STRUCTURE` (14,400,000 ms timeline, 2,640 bound clips), `parity_runner.rs`, `qual_export_project.rs` | N-ver (OAMR + History), OS (N-01 10 s), NEW (N-11 excerpt export + soak driver), ORACLE (`parity_runner` state replay + pinned `ffprobe -count_frames` + CRC-8 barcode), L5 (3×600 s playback windows) | B3 N-11/N-01 + B5 playback windows + **PF-4** (PF-3 for 12-stream arms) + `Gate S2.pass_for_state_integrity` or owner waiver + MDS off primary | Four dimensions separate: timeline 14,400 s / 432,000 frames; playback screening 1,800 s (or owner-scheduled 4 h continuous); editing soak `total_wall_s = 16,200` = 1,800 warm (2 cycles) + **14,400 s measured (16 cycles)** + 60 s post-cleanup; export 60 s/1,800-frame excerpt(s), full 432,000-frame export `DEFERRED_OWNER_SCHEDULED`; state-hash checkpoints, cache budgets at hour 0 & 4, 0 orphans, moving-block slope CI | **PREREQ** (N-11 + PF-4 + bound fixture) |

---

## 4. MDS instrumentation dependency gate (mandatory final audit input)

MDS is **not** used as an authoritative measurement source until its audit defects are resolved or an independent source is used. Source: `docs/mds/OCTAVIUS_MDS_FINAL_AUDIT.md` (D1–D13), `OCTAVIUS_MEASUREMENT_TRUSTWORTHINESS.md` §3.

| Audit concern | Gate for qualification | Required workaround / fix | Affected TCs |
|---|---|---|---|
| **D1 flush semantics** (`flush_all()` errors ignored; `flushed: true` not durable; no `fsync`) | RESTRICTED | Never treat `flushed` as proof; require `stop` + collector joined + `write_errors == 0` + parsed JSONL line count vs `events_written`; add `flush_ok`/`flush_errors` if MDS quantitative reliance needed | `TC-HIS-04`, `TC-LNG-02` Arm L |
| **D3 event-loss accounting** (visual overflow, frontend `onBecameInactive`, `mdsClientStats()` unconsumed) | LOWER BOUND ONLY | Report `events_dropped` as `backend_queue_dropped`, `presentationTraceDropped()` and `filtered_by_profile` separately; frontend losses uncounted until fixed; never claim complete MDS capture | `TC-HIS-04`, `TC-DEV-02`, `TC-LNG-02` Arm L |
| **D4 frame identity & trace correlation** (no `trace_id`/`parent_span_id` on frame hooks; `frame_stream_ack` no frame identity; `pts_us = None` on reader hooks; sync-only frontend op propagation) | BLOCKED for causal graph | Join by composite `(context_id, generation, revision, sequence)` / `(frame_index, generation)`; causal root cause only via controlled A/B; structured frame fields fix optional (D4-fields S) | `TC-RND-03`, `TC-RND-04`, `TC-PAC-03`, `TC-DEC-04` |
| **D5 edge count / queue delay / audio sync** (`count = durations.len().max(1)`; `queue_delay_ns` never produced; `audio_sync` PARTIAL on `audio_load` alone) | BLOCKED for numeric claims | Never cite MDS `pipeline_graph` edge `count`, `avg_queue_delay_ns`, or `audio_sync`; measure queue residence from same-process `Instant` and A/V offset via N-08 pairs | `TC-AUD-02`, `TC-RND-03`, `TC-THR-03`, Stage 9 IW-02 |
| **D6 / D10 environment & resource probe** (`system_commit_bytes` = available commit, `admission_rejections = 0`, `capacity_bytes = 0`, VRAM capacity not process usage, child `role`/`cpu_percent` None, thin env) | RENAMED / HINTS ONLY | Rename to `system_commit_available_bytes`; block `admission_rejections` and cache efficiency; use N-01 external Win32 role sampler + `environment.json` for all Axis 1/3 evidence | `TC-DEV-01`, `TC-MEM-01/02`, `TC-THR-01` |
| **D2 / D8 / D9 / D12 / D13** (overhead double count; `ipc` vs backend span overlap; `EventQueue::stats()` `queued = capacity` under contention; mixed `visual_snapshots`; Baseline profile still constructs hot-path events) | BLOCKED / PROTOCOL-SOLVED | Block `collector_overhead_ns`; label `ipc` as round trip and never sum overlapping spans; use external heartbeat for hang attribution; parse only typed visual fields; **G-0.3 Arm A = MDS stopped**, never active Baseline | `TC-HIS-04`, `TC-RND-04`, `TC-LNG-02`, G-0.3 |
| **GPU timing** (`gpu_complete_us = 0`; export `FrameSample.gpu_execute_us` = node-timer sum incl. `readback_us`) | `UNAVAILABLE` / RELABEL | Report `gpu_complete_us` and physical presented FPS as `UNAVAILABLE`; tag producer `export_renderer_pipeline` and rename to `node_timer_sum_incl_readback_us`; never sum overlapping stage columns | `TC-RND-01/02/04`, `TC-FX-01` |
| **Export completion** (`export_profile` exit 0 on `Err`; production `validate.rs` ±1 frame / optional `nb_frames` / one mid frame) | ORACLE-ONLY | Mandatory external pinned 9.0.2 `ffprobe -count_frames` + stdout `FAILED` scan + PTS/audio/barcode oracles; MDS `Outcome::Ok` and exit 0 never prove success | `TC-EXP-01..04`, `TC-LNG-03/04` |
| **Frontend instrumentation** (`__octaviusPresentationTrace` handle exists; shell `mds.rs` bridge compile-only, never runtime-executed due to LLVM OOM) | N-rt until G-0.2 | G-0.2 MDS smoke (`octavius_mds_self_check` + 20 marks + `write_errors == 0`) before any MDS quantitative L5 claim; prefer native `octavius_preview_perf_*` + presentation-trace handle + N-01 | All L5 TCs |

---

## 5. Summary readiness counts (design-level, not execution-level)

| Readiness category | Count | Meaning |
|---|---:|---|
| `B1-READY` (full primary path as-is with external wrapper) | 2 | `TC-EXP-01` (rebuilt release `export_profile` + mandatory external wrapper), `TC-MEM-03` (`ner-protocol` `resource_pressure` tests as-is) |
| `PREREQ` (named B2/B4/N/fixture/hardware prerequisite) | 30 | All remaining headless/soak cases (`TC-HIS-01/02/03`, `TC-DEC-01/02/03`, `TC-RND-01/02/03`, `TC-PAC-01/02`, `TC-COL-01/02/03`, `TC-AUD-01/03`, `TC-FX-01/02/03`, `TC-EXP-02/03/04`, `TC-MEM-01/02`, `TC-THR-01/02/03`, `TC-LNG-01/03/04`) require the named B2/B4/N/fixture/PF item before their declared metric set is available; several retain as-is Bucket 1 native/test slices where noted in §3 |
| `L5-GATED` (actual editor / operator, primary path) | 8 | `TC-HIS-04`, `TC-DEC-04`, `TC-RND-04`, `TC-AUD-02`, `TC-PAC-03`, `TC-DEV-01`, `TC-DEV-02`, `TC-LNG-02`; additional L5 playback-window arm on `TC-LNG-04` and optional/hybrid L5 arms on `TC-PAC-01/02`, `TC-AUD-01`, `TC-MEM-02`, `TC-EXP-04`, `TC-FX-03`, `TC-COL-02`, `TC-RND-03` |
| `LIMITED` (explicit `UNAVAILABLE`/approval) | 4 named boundaries | Physical presentation & GPU completion (`TC-RND-01/02/04`); physical acoustic A/V chain (`TC-AUD-02`); warm-excluded / per-seek / cross-stream decode (`TC-DEC-01/02` until B2-9); T4 numeric targets (`approved_targets.json` all null) |

**No test is marked ready solely because a corresponding event name or telemetry field exists.** See `OCTAVIUS_QUALIFICATION_READINESS_GATE.md` for the final decision and unresolved-issues table.
