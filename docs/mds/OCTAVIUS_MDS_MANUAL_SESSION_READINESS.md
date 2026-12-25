# OCTAVIUS MDS — Manual Session Readiness

**Decision: READY WITH DOCUMENTED LIMITATIONS.**

The first manual diagnostic session may proceed. The session is expected to produce trustworthy evidence for the areas listed in §3 and must not be used to claim the areas listed in §4. The limitations below are inherent to the current instrumentation, not to session operation, and none of them prevents starting the session.

---

## 1. Basis for the decision

| Criterion | Result | Evidence |
|---|---|---|
| Core measurement framework implemented | Yes | `rust/export/crates/mds/src/*` (5,678 lines): schema, clock, bounded buffer, activity, session/collector, visual, registry, analysis |
| Core framework exercised by passing tests | Yes | 32/32 core tests pass (`cargo test -p octavius-mds`) |
| Frontend client and visual module implemented and tested | Yes | 13/13 tests pass (`mds-client.test.ts`, `mds-visual.test.ts`); related contract tests 57/57; `tsc --noEmit` EXIT 0 |
| Shell bridge and 20 commands compile | Yes | `cargo check --lib` and `--lib --tests` EXIT 0; all 20 commands registered in `app.rs` |
| Shell bridge runtime-tested | **No** | Two tests exist in `apps/desktop/src-tauri/src/mds.rs:851–930` but the test binary could not be linked (`rustc-LLVM ERROR: out of memory` on the 8 GB audit machine). The manual session will be the first runtime exercise of `ShellProbe`, the hooks and the command wrappers. |
| Session control complete (start/pause/resume/mark/annotate/snapshot/flush/stop/analyze) | Yes | `commands/mds.rs`, `session.rs`; flush test passes |
| Analysis and reports produced with explicit uncertainty | Yes, with known field defects | `analysis.rs`; finding classes; limitations list in `MACHINE_READABLE_SUMMARY.json` |
| Coverage of the editor's actual runtime | **Partial** | 5 of 44 regions IMPLEMENTED, 39 PARTIAL; presentation, GPU, renderer, media fidelity, audio timing, export internals, cache efficiency and dev-tool attribution are not measured (`OCTAVIUS_MDS_MISSING_INSTRUMENTATION.md`) |
| Audit defects affecting interpretation | Known and documented | D1–D13 in `OCTAVIUS_MDS_FINAL_AUDIT.md`; none blocks session start |

There are **no hard blockers** (no missing command, no crash-level defect found in source, no failing core/frontend test).

---

## 2. Conditions under which the session is READY

1. The session is treated as **evidence collection and a first runtime shakeout** of the shell integration, not as a qualification pass for media fidelity, presentation, performance or export correctness.
2. The operator and any reader of the report read this document and `OCTAVIUS_MDS_MEASUREMENT_ACCURACY_AUDIT.md` §5 (misleading names) before drawing conclusions.
3. `flush` is not relied on as a crash-durability barrier; the session ends with `octavius_mds_stop`, and the resulting `analysis_ok`, `write_errors` and artifact presence are checked.
4. Any claim about pixels is limited to the preset card's 2D canvas; DOM/CSS evidence is reported as such and never as proof of GPU output.
5. Any latency number is read as measured at its actual boundary (Rust span = in-function elapsed; frontend `ipc` = round trip including command execution).
6. `events_dropped` is treated as a lower bound on diagnostic event loss (frontend-side loss is not counted).

---

## 3. What the manual session can produce trustworthy evidence for

- **Session lifecycle and activity model:** start/pause/resume/mark/annotate/snapshot/request_deep/stop; idle interaction vs runtime idle behaviour; transition reasons; background work measured while the cursor is stationary; first interaction exiting idle preserved.
- **Event integrity and loss accounting (Rust side):** event counts per subsystem/kind/outcome, queue overflow/lock-contention drops, filtered-by-profile counts, parse errors.
- **Command path for instrumented operations:** preset selection and caption-template apply on the frontend, IPC round-trip spans for non-excluded commands, backend dispatch/playback/audio-load/mask/export spans with trace/parent correlation where the frontend operation scope supplies ids; outcomes and error classes.
- **Preview frame path as stage events:** reader decode/publish (and decode errors), ring publish, delivery take (with `coalesced`), FrameStream send (with width/height/wire bytes/copy/send times in detail and outcome), stream ack points; frame index/generation/revision identity on all but ack.
- **Resource timeline:** process working set, private bytes, process/system CPU, system available RAM, GPU engine utilisation, adapter VRAM, OAMR total and 14 category byte series, pressure tier/level, reclaims, `frame_cache` retained bytes, child process working sets; adaptive sampling per profile; long-session growth slopes (as a heuristic, not leak proof).
- **Visual-state evidence for the preset card:** geometry, clipping bounds, computed style, text metadata, optional 2D canvas pixel-region statistics, differences and mismatches with source tags and confidence.
- **Overhead indicators (as upper bounds):** bytes/event, flush counts and durations, collector tick count, collector overhead (inflated by double-counted sampling — treat as upper bound).
- **Honest absence:** sections with no data are reported as `UNVERIFIED` or empty rather than zero/success (audio sync, cache analysis, visual mismatches when none captured).

---

## 4. What the manual session must NOT be used to claim

| Do not claim | Reason |
|---|---|
| A frame was presented / shown on screen | No presentation event exists; `frame_stream_send ok` = transport submission |
| End-to-end frame latency from command to display | Presentation and frontend receipt are unmeasured; frame events have no causal link to commands |
| GPU execution time, submit/sync/readback behaviour | No GPU events |
| Renderer / effect-graph behaviour or "parameter reached renderer" | No renderer events or param-to-renderer comparison |
| Codec/profile/bit depth/chroma/pixel format correctness | Not measured; capability registry all `Unverified` |
| Colour accuracy, HDR, range, conversion precision | Not measured |
| Decoded/published/delivered/rendered/presented FPS | No FPS computation; only integer frame indices and stage events |
| A/V sync or audio underrun behaviour | No audio timing events; analysis returns `UNVERIFIED`/`PARTIAL` |
| Export completion correctness (encoder queue, mux, audio, final write) | Only start/job spans and cancel point are emitted |
| Cache hit rate / eviction behaviour | No cache operation counters; `frame_cache` capacity is 0 |
| Leak vs cache warming | Only retained-bytes growth heuristic; no cache op or reclamation telemetry |
| Cause classification (app vs dev server vs hardware vs MDS overhead) | No cause field or logic; no dev-tool attribution; no controlled overhead comparison |
| "No events dropped" as proof of complete capture | Frontend drops, visual-queue overflow and pause-time clearing are not counted; `events_dropped` covers only the Rust queue |
| `flush: true` as durable persistence | Userspace flush only; no fsync; flush errors not counted; `flushed` may be true after a failed flush |
| Pipeline edge `count` / `transfer_bytes` / queue delay as precise measurements | `count` uses `max(1)` when children lack durations; bytes approximate; queue delay never populated |
| Audio sync `PARTIAL` as partial timing data | Triggered by op name containing "audio"; carries no timing content |

---

## 5. Known defects to watch in the first session (and after)

| ID | Defect | Effect on the session | Handling |
|---|---|---|---|
| D1 | `flush()` userspace-only; flush errors not counted; `flushed` may be true after failed flush | Flush is not a durability barrier | End session with `stop`; check `write_errors`, manifest status `finalized`, and presence of `reports/`; do not rely on flush after a suspected crash |
| D2 | Collector overhead double-counts probe sampling | Overhead figures inflated | Report as upper bound; do not use to judge instrumentation cost |
| D3 | Frontend loss / visual-queue overflow / pause clearing not counted; `mdsClientStats` unpersisted | `events_dropped` is a lower bound | Cross-check event counts against expected interactions; avoid long pauses with queued frontend events |
| D4 | Frame events lack trace/parent; ack lacks frame identity; reader PTS absent | No causal chain command → frame | Correlate by time and frame index/generation/revision only |
| D5 | Edge `count` = `max(1)`; queue delay always empty; audio `PARTIAL` has no timing | Analysis fields not usable as precise measurements | Ignore these fields when drawing conclusions |
| D6 | `system_commit_bytes` = available commit; `admission_rejections` hard-coded 0; cache capacity 0; child `role/cpu` absent | Some resource fields empty or mislabelled | Read `system_commit_bytes` as available commit; do not cite admission rejections or cache efficiency |
| D7/D11 | Visual capture only preset card canvas; docs say `visual/visual-NNNNN.json` but files are under `visual/state_snapshots/` | Visual coverage narrow; path lookup confusion | Look in `visual/state_snapshots/visual-*.json`; do not generalise visual findings |
| D8 | `ipc` span includes command execution | Possible double-count if summed with backend | Read `ipc` as round trip |
| D9 | `queued` = capacity on lock contention | `flush` may time out and return `flushed: false` under contention | Retry flush or use `status` to confirm; not a data-loss indicator by itself |
| D12 | `visual_snapshots` mixes visual records and manual snapshots | Count ambiguity | Use `visual_records` and `analysis` snapshot file counts |
| D13 | Baseline still builds frame events before filtering | Small hot-path overhead in Baseline | Do not assume Baseline has zero frame-hook cost |
| — | Shell tests never executed | First runtime contact with `ShellProbe`/hooks/commands | Before the real session run `octavius_mds_self_check` and a short `start → status → flush → stop` smoke; check `analysis_ok: true` and `write_errors: 0` |

---

## 6. Pre-session smoke checklist (recommended, cheap)

1. `octavius_mds_self_check` with a temporary `output_root`; verify `analysis_ok: true`, `reports/MASTER_SESSION_REPORT.md` exists, `session_manifest.json` status `finalized`.
2. Start a short `active` session with `scenario_id`; call `octavius_mds_status` (expect `phase: recording`, `active: true`, `effective_profile: active`).
3. Interact once; call `octavius_mds_mark` and `octavius_mds_snapshot`; call `octavius_mds_flush` (expect `queued_after: 0`, `flushed: true` when not contended) and inspect returned `write_errors`.
4. Stop; confirm `analysis_ok: true`, `events_written > 0`, `events_dropped` recorded, `reports/MACHINE_READABLE_SUMMARY.json` limitations present.
5. Confirm the visual path in the session directory (`visual/state_snapshots/`) and record any discrepancy in the session notes.

---

## 7. Recommended session protocol for trustworthy evidence

- Use profile `active` (default) for general operation; `baseline` only when minimal hot-path intrusion is required and frame-stage detail is not needed; `deep` only for bounded windows via `request_deep`.
- Mark scenario boundaries with `octavius_mds_mark` (label = step name) and annotate observations with `octavius_mds_annotate`; markers are not filtered under Baseline.
- Keep the session's scope aligned with §3; write the scenario steps in advance and record the exact user actions performed.
- Stop the session with `octavius_mds_stop`; archive the whole `MDS_SESSION_*` directory (traces, metrics, visual, analysis, reports, manifest) before any cleanup.
- Record the machine characteristics from `system_environment.json` alongside the session; note that `cpu_model` is the `PROCESSOR_IDENTIFIER` string, not a hardware brand.
- In the session write-up, keep observed / derived / estimated / absent explicitly separated, and list the §4 items as "not measured by this session" rather than "normal".

---

## 8. Post-session actions (small, targeted; not blockers)

1. Fix D1 (count and surface `flush_all()`/metrics flush errors; state non-durability in code and docs, or add an explicit sync option).
2. Fix D2 (do not add sample time twice to `collector_overhead_ns`).
3. Persist frontend `mdsClientStats` into the session (or a final frontend event) and count visual-queue overflow / pause clearing (D3).
4. Correct `system_commit_bytes` naming, remove or implement `admission_rejections`, populate or remove `queue_delay_ns`, fix edge `count` (D5, D6).
5. Align visual-state path in docs (D11) and reconcile `visual_snapshots` (D12).
6. When machine memory allows, run the two shell tests (`cargo test --lib mds::`) to convert compile-only evidence into runtime evidence.
7. Plan the next instrumentation increment from `OCTAVIUS_MDS_MISSING_INSTRUMENTATION.md` §10, starting with frontend frame presentation feedback and trace propagation into frame events.

---

## 9. Final statement

The MDS implementation is complete enough, internally consistent, and tested at the core and frontend-client level to begin the first manual diagnostic session now. It is not complete enough to make claims about presentation, GPU execution, media fidelity, audio synchronisation, export correctness, cache efficiency or cause attribution. Proceeding is recommended under the documented limitations above.
