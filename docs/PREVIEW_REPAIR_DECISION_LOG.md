# Preview Repair — Engineering Decision Log

Append-only. Every autonomous technical decision records the problem, evidence, alternatives and outcome.

## 2026-11-19 — Phase 0 resource telemetry

**Decision:** implement resource telemetry as a separate, opt-in sampler with a bounded ring and a minimal raw `pdh.dll` FFI, rather than adding a crate dependency or merging resource data into `PerfReport`.

- **Problem:** v13 Phase 0 requires CPU, GPU-engine, RAM and FFmpeg-child measurements to distinguish "preview slow" from "machine busy"; existing `preview_perf.rs` had memory-only GPU telemetry and cumulative CPU time, no percentages, no sampling loop and no child tracking.
- **Evidence:** `preview_perf.rs:53-129,307-556`; `Cargo.toml:127-133` (windows 0.61.3 features lack `Win32_System_Pdh`); PDH counter paths confirmed on this machine via `Get-Counter -ListSet`.
- **Alternatives rejected:** new `sysinfo`/WMI crate (unnecessary dependency); adding fields to `PerfReport` (v13 explicitly keeps the artifacts separate); sampling in the render loop (per-frame hot-path work).
- **Compatibility:** additive Tauri commands only; no changes to existing telemetry schemas, export, audio, timeline, VCS or preview behaviour.
- **Outcome:** implemented; 6 targeted tests pass; live capture observed 451 GPU engine instances and 9 per-core counters; full shell suite 1107 passed.
- **Regression risk:** low; sampler is opt-in via `OCTAVIUS_RESOURCE_TELEMETRY`, bounded (2048 samples), and off the render thread.

**Decision:** keep process reaping ownership with the decoder; telemetry uses short-lived query-only handles.

- **Problem:** v13 requires exit-time CPU/peak memory for short-lived FFmpeg children without introducing a second `wait()` owner.
- **Evidence:** decoder owns `Stream.child` (`decoder/src/streaming/types.rs:181-202`) and `kill_child_tree` does `kill()` + `wait()` (`decoder/src/ffmpeg.rs:68-72`).
- **Outcome:** telemetry enumerates `ffmpeg*` processes, opens `PROCESS_QUERY_LIMITED_INFORMATION` handles, reads CPU/memory and closes them; exit records use the last observed cumulative values. No competing reaper.

**Decision:** report unsupported GPU values as unavailable.

- **Problem:** GPU Engine PDH counters may be absent or driver-specific.
- **Outcome:** per-engine values are `Option<f64>`; GPU section carries `unavailable_reason`; no VRAM occupancy is substituted for busy time; engine percentages are never summed.

## 2026-11-19 — Dev-server session capture

- **Decision:** preserve the user's dev-server session as debug-only evidence in `PREVIEW_DEV_SESSION_CAPTURE_2026-11-19.md` with verbatim raw logs under `docs/evidence/`, and keep Phase 0 blocked.
- **Evidence:** 709-line frontend log, 4K import of `303976.mp4`, 0.8–1.2 s still ages, 55 s total long-task blocked time in 34 windows, ORPV `arrived` frozen at 8 for ~41 s, 233 render requests / 23 completions, 0 ERROR lines. Native metrics were not captured to a file by `tauri dev`.
- **Rejected:** treating this debug session as the release baseline; deriving numeric targets from it; starting Phase 1.
- **Outcome:** evidence recorded; no behaviour change; packaged GUI matrix still required.

## 2026-11-19 — 720p dev-server session capture

- **Decision:** record the user's 720p normal/expanded-panel session as debug-only evidence in `PREVIEW_DEV_SESSION_720P_2026-11-19.md`; keep Phase 0 blocked.
- **Evidence:** 720×1280@29.97 source, panel 252×449 (zoom 0.280) and 421×749 (zoom 0.468), 720p frame ages 119–649 ms, 40 long-task windows totalling 27,943 ms with worst 4,068 ms, ORPV arrivals frozen at 18 during the heaviest cluster, two ffmpeg children scaled to 252×448, callback-id warnings clustered at resize, 0 ERROR-level lines and no decode error path.
- **Rejected:** treating this debug session as the release baseline or deriving numeric targets from it; starting Phase 1.
- **Outcome:** evidence recorded; no behaviour change; packaged GUI matrix still required.

## 2026-11-19 — Packaged-release 4K root-cause diagnosis (completion directive)

- **Decision:** treat the packaged-release native evidence as the release truth for the decoder path, and classify RC-1 (decoder window coverage failure → 202 media-not-ready, `hits=0`, misses 1→202, restarts 0→13, 34 held-underrun) and RC-2 (cold 4K seek/spawn/decode 0.74–2.5 s vs warm 737 µs) as confirmed root causes. CF-1 (4K Media texture upload 58 ms p50) is a contributing factor. Compositor, ORPV transport, readback, decoder errors, capacity deferral and supersession are rejected as causes.
- **Evidence:** `docs/evidence/RELEASE_CDP_4K_2026-11-19.log` (packaged PID 7256, `profile=release`, 43 s 4K playback); `AB4K_COLD_2026-11-19.out/.err` release harness (5×20 frames, exit 0, 100/100 delivered); 3 fresh-process cold samples (1,974,919 / 849,278 / 734,984 µs); 12 packaged `prime_us` values (15 ms–2,504 ms). Exact source: `decoder/src/streaming/windows.rs:241-320,483-497`, `process.rs:173-187`, `gpu/src/executor/media.rs:194-212`, `streaming.rs:14-45`.
- **Rejected:** promoting the debug-only 720p/4K long-task clusters to release root causes; concluding "switch to NVDEC" (no 4K A/B timing — explicitly NOT MEASURED); claiming the interactive GUI matrix passed.
- **CDP investigation:** `WEBVIEW2_ADDITIONAL_BROWSER_ARGS` probed twice (second time with a unique `--user-data-dir`) — no CDP endpoint exposed in the packaged binary; no AutoHotkey/nircmd/xdotool/UIAutomation installed; native file picker cannot be driven by CDP in any case. Interactive matrix remains a documented human-only gap, not a skipped test.
- **Outcome:** `PREVIEW_DIAGNOSIS_FINAL_REPORT.md` written; no source change; no optimisation; Phase 1 remains blocked.

## Sequence decision (standing)

Phase 0 release baseline precedes all implementation phases. Phase 1 is behavior-neutral instrumentation but does not start early. Conditional phases may close as `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED`. No GUI result is recorded unless a human actually performed the step.

## 2026-11-19 — Supersession by the execution directive; Phase 0 gate closed

- **Problem:** the earlier completion directive froze the programme at diagnosis with Phase 1 blocked on a packaged interactive GUI matrix that is not autonomously executable (CDP unavailable, no native GUI tooling, native file picker undrivable).
- **Evidence:** the user supplied a newer directive explicitly authorising implementation of Phases 0-5 and stating in §3.2 that packaged production/GUI acceptance is intentionally excluded (`SKIPPED_BY_USER_AUTHORIZATION`), and that older "implementation not authorised" statements are superseded.
- **Decision:** treat the newer directive as authoritative; record packaged GUI acceptance as `SKIPPED_BY_USER_AUTHORIZATION` (not passed, not a defect); close Phase 0 as `COMPLETED_WITH_LIMITATIONS` using release-native evidence; record §4b thresholds before implementation; proceed to Phase 1.
- **Rejected:** continuing to treat the GUI matrix as a hard blocker; fabricating GUI results; widening scope into export/audio/timeline/VCS.
- **Risk:** presentation-level (physical display) metrics remain unmeasured; every later claim is limited to native release measurements and is labelled accordingly.
- **Verification:** baseline HEAD `e4f114d5a` reverified; plan baseline `041f4ff8a` differs only by instrumentation/docs.

## 2026-11-19 — Phase 1 implemented: restart-cause attribution (behaviour-neutral)

- **Problem:** 13 decoder restarts in the packaged 4K run had no recorded cause; `hits=0`, `misses` 1->202. v13 Phase 1 requires cause attribution without changing decoder behaviour.
- **Evidence:** `windows.rs:241-320` miss reasons, `:483-497` kill/respawn path; `process.rs:177-187` restart counter; `perf_decoder.rs` `DecodeSample`; schema version `perf.rs:516`.
- **Decision / implementation:** added `StillSourceRef`, `DecoderPts`, `PtsPrecision`, `RespawnCause`, `DecoderOpenKind` in new `perf_decoder_attribution.rs` (keeps `perf_decoder.rs` at 315 <= 320 lines). `DecodeSample` gains additive serde-default fields (`decoder_open_kind`, `target_project_timeline_us`, `target_source_media_us`, `decoder_pts`, `pts_precision`, honest aliases `requested_source_ms` / `stream_seek_source_ms`). `PerfReport.schema_version` 1 -> 2. Cause is attached at the decision point and carried `ensure_live_shared` -> `spawn_stream` -> spawn sample; `note_decoder_open_kind` bumps one cause counter.
- **Compatibility choice (recorded discrepancy):** the plan says "Initial increments decoder_opened() only; Respawn increments decoder_restarted() only". The existing code counts EVERY spawn as an open and additionally counts later spawns as restarts. To honour the stronger behaviour-neutrality gate ("restart counts identical before/after"), I kept those existing counters byte-for-byte and added separate cause counters. This is additive and cannot change spawn/kill decisions.
- **VFR raw-PTS test: DEFERRED.** No integer PTS/timebase reaches `decoder/src`; `pts_ms` is rounded source time or synthetic CFR. `decoder_pts` is always `None` with `PtsPrecision::RoundedMsOrSynthetic`; no test claims recovered precision. The VFR raw-PTS test is parked with the decoder protocol change (plan §10) rather than faked.
- **Rejected:** changing `PREFETCH_CAP`, timeouts, spawn/kill decisions, stream count, or any export/timeline/VCS code; treating cancellation/supersession as a respawn cause.
- **Verification:** targeted `phase1` tests 3 passed / 0 failed; full `ner-protocol` + `ner-decoder` 51 passed / 0 new failures / 2 pre-existing (see ledger); desktop `--all-targets` check EXIT=0. File line counts: `perf_decoder.rs` 315, `perf_decoder_attribution.rs` 115.

## 2026-11-19 — Pre-existing Windows process-control test failures (Phase 1)

- **Symptom:** `tests::bounded_runner_kills_a_hung_child_and_names_the_source` and `tests::bounded_runner_aborts_a_slow_child_when_superseded` fail after ~29.5 s (the full child lifetime) under the debug lib suite.
- **Evidence:** unchanged baseline HEAD `e4f114d5a` in a detached worktree with its own target dir: `--lib` = **50 passed / 2 failed / 29.36 s**, the same two tests; isolated `bounded_runner_` run = 2 passed / 1 failed. Working tree = **51 passed / 2 failed / 29.44 s** (the +1 is the new Phase 1 test). `git diff` confirms no change to `ffmpeg.rs` / `decoder/src/tests.rs`.
- **Root cause:** on Windows the fixture spawns `cmd /C ping -n 30`, and `kill_child_tree` (`ffmpeg.rs:69-72`) calls `child.kill()` + `child.wait()`; killing the shell leaves the grandchild `ping` holding stdout/stderr pipes, so `read_to_end` blocks until it exits. This is a pre-existing test-fixture/process-tree gap, not a regression.
- **Decision:** classify as pre-existing / environment-specific; do not rewrite unrelated tests. Recorded; continue.

## 2026-11-19 — Phase 2 implemented: still raster correction

- **Problem:** E8 — a 3840x2160 still rasterised at full canvas (~33.18 MB) for a ~725x408 monitor because the still branch used cover-style `max()` plus a stale `MIN_RASTER_SCALE=0.4` floor (`state/core.rs:855-878`).
- **Evidence:** plan §Phase 2 source inspection; release baseline GPU Media upload p50 58 ms / max 186 ms; test `still_raster_scale_maps_reason_to_worker_ladder` encoded the old cover policy.
- **Decision / implementation:** added typed `StillQuality { Delivered, InspectRaster }` in `preview_loop/types.rs` with an `from_ipc` boundary (`"inspect"` only). `still_raster_scale` now uses contain policy `min(out_w/canvas_w, out_h/canvas_h).min(1.0)`, removes the Full/MIN floor from the still branch, caps gestures at Half (never above need), and returns 1.0 only for explicit `InspectRaster`. `MIN_RASTER_SCALE` retained but marked dead (governor doc only). The typed quality is threaded through `render_frame_with_app` and the `octavius_render_frame` command as a separate `still_quality` field; the frontend driver forwards it only when supplied (default wire shape unchanged).
- **Rejected:** changing the decode edge / `raster_size` signature, live-path raster policy, export resolution, or any export/timeline/VCS code. `InspectSource` (true full-source fidelity) remains deferred — it needs a new stream; `InspectRaster` is explicitly upscaled, not mislabelled.
- **Verification:** 3 new/updated raster tests pass (contained geometry, gestures/Inspect, IPC boundary); frontend typecheck EXIT=0; driver contract 23/23; authoritative isolated full desktop lib suite **1108 passed / 0 failed / 1 ignored / 1 filtered, 42.51 s**. Two transient failures during the run were resolved: schema-version assertions updated 1->2 (intentional Phase 1 bump); `recording::the_clock_reports_each_paused_span` passed 3/3 in isolation (load-sensitive flake).

## 2026-11-19 — Phase 3 closed: NOT JUSTIFIED (investigated, evidence recorded)

- **Gate (v13):** proceed only if Phase 1 release evidence shows `BufferStarved` respawns dominate and coverage is below the frame deadline.
- **Measured evidence (packaged release log + release harness):**
  - 13 restarts across 43 s at re-prime source positions 2,080 -> 5,680 -> 6,480 -> 7,480 -> 12,360 -> 18,040 -> 21,960 -> 25,560 -> 29,160 -> 32,760 -> 36,440 -> 40,080 ms — large forward repositions, i.e. `RequestedSeek` (target not covered), not starvation-driven respawns.
  - `stream-stall-no-arrival silent_ms=752`: **1** event in the whole run. `BufferStarved` is rare, not dominant.
  - `deferrals=0`, `recycled=0` on all 202 diagnostics: the warm source-window pool / bounded prefetch path is NEVER exercised. The live path kills and respawns (`windows.rs:483-497`) instead of deferring.
  - Peek misses: `buffer-empty` 170, `stream-not-covering` 32 (of 202) — coverage failure at a shallow cursor, not a sustained-throughput deficit.
  - Warm decode p50 737 us (80 frames), far under the 40 ms/25 fps budget; cold establishment p50 1.97 s / max 2.30 s (n=8). The deficit is COLD WINDOW ESTABLISHMENT, not sustained frame production.
  - `PREFETCH_CAP=8` = 320 ms at 25 fps; the aspirational 800 ms coverage is unachievable under the hard ceiling, and 8 frames at scaled 1920x1080 RGBA already approach the provisional 64 MB budget.
- **Decision:** `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED`. No change to prefetch depth/coverage policy, hard cap, or memory budget. Raising the cap cannot help when `deferrals=0` and the live path never defers; the measured bottleneck is cold seek+spawn+decode (RC-2) and window coverage (RC-1), which Phases 4/5 address. This state satisfies the downstream gate per v13 §5.
