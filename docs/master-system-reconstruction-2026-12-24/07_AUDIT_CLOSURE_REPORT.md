# Octavius Studio — Independent Master System Reconstruction: Audit Closure Report

> **Update 2026-12-26:** This is the original 2026-12-24 audit record and is preserved unchanged for history. For the current system state see `10_UPDATE_2026-12-26.md` in this folder (diagram, registers and data files there carry `update2026-12-26` blocks).

**Date:** 2026-12-24
**Repository:** `D:\Octavius_Studio_Native`
**Branch:** `production-readiness`
**Audited HEAD:** `580b2983ce29e351c98b5b8d2c14832e40af645a`
**Working tree at audit start:** 21 modified tracked files and untracked audit/forensic artifacts. Nothing was staged, committed, reverted, cleaned or stashed. No production source file was modified.

---

## 1. Scope

Independent, source-code-first reconstruction of the whole Octavius Studio video editor, replacing the previous static Mermaid master diagram with one navigable, evidence-annotated master system model.

The source code was the only evidence for existence and behavior. Documentation was read only after the reconstruction, for the discrepancy comparison (deliverable 4).

## 2. Execution surfaces inspected

| Workspace | Surface | Language |
|---|---|---|
| `apps/editor-ui` | Next.js 16 / React 19 editor UI, all editor features, bridge, AI runtime, export workspace | TypeScript/TSX |
| `apps/desktop/src-tauri` | Tauri 2 native shell: 274 IPC commands, AppState, preview/playback pipeline, browser host, AI gateway, captions/clipping/mask/export/audio/VCS command domains | Rust |
| `rust/engine` | 15 workspace crates: core model + reducer, app store, format, media, playback, preview cache, VCS, captions, clipping, audio lab, DSP and codec crates | Rust |
| `rust/export` | 19 workspace crates: decoder, renderer, GPU executor, evaluation, effects, color, curves, render graph, snapshot, protocol, runtime, audio, encoder, muxer, preflight, forensic, mask-intel | Rust |
| `rust/vendor/cpal` | Vendored cpal 0.16 fork | Rust |
| `connector` | FCP7 XML interchange package | TypeScript |
| `native/cef-host` | Empty directory skeleton (CEF host removed from git) | none |
| `scripts`, `tools`, `verify`, `specs`, `packaging`, `.github` | Gates, generators, QC harnesses, canonical text fixtures, WiX MSI packaging, CI | mixed |

**Complete source inventory:** 3,281 source files (code extensions) totalling about 995,000 code lines; the wider inventory with data/fixtures is 3,613 files and 1.6M lines (`data/file-inventory.json`). The complete AST index (`graft/.graph/wiring.json`) holds 41,912 nodes and 69,720 edges.

## 3. Method

1. Repository identity and execution-surface inventory (manifests, entry points, workspace members).
2. Twelve parallel subsystem sweeps over the real source; every file in scope enumerated, key files deep-read, callers and callees traced.
3. Lead deep reads of the central spine: `AppState` (77 fields), playback clock/engine, preview pipeline (scheduler, ring, snapshot, delivery, governor), native dispatch, export pipeline, OAMR (`ner_protocol::resource_pressure`).
4. Machine extraction of the IPC surface from `app.rs` (274 unique commands, 0 duplicates, 0 missing definitions, grouped into 17 domains).
5. Merge into one node/edge model with per-item evidence, then a consistency build (0 dangling references).
6. Coverage cross-check against the file inventory and the AST graph.
7. Discrepancy comparison against the existing master diagram (271 nodes / 296 edges) and module documentation.

## 4. Result statistics

- **Master model:** 44 regions, **590 nodes**, **564 edges** (`data/system-model.json`).
- Node status: 570 confirmed, 6 gated, 5 partial, 5 declared-unused, 4 dead.
- Edge semantics: 27 distinct connection types (data 205, control 80, resource 70, IPC 44, state 36, UI 20, process 17, GPU 14, persist 11, thread 11, network 8, audio 6, storage 6, build 6, cache 5, media 5, model 4, gated 3, runtime 3, feedback 2, sync 2, device 2, and policy/lock/security/test 1 each).
- **Regions by subsystem family:** UI (4), frontend runtime (3), IPC (1), shell (6), engine state (5), playback/audio (2), media (3), evaluation/render (4), export (4), resources (2), AI/creative (4), persistence/VCS (3), technology/build/connector (3).

## 5. Diagram changes versus the previous master

The previous master (`docs/architecture-forensics-2026-12-23/MASTER_DEEP_ARCHITECTURE.md`) was preserved untouched; its format (a static Mermaid flowchart) cannot express per-node evidence, status classes, collapsible hierarchy, edge semantics or navigation at this scale. The replacement is `MASTER_SYSTEM_DIAGRAM.html`, a self-contained interactive viewer (pan/zoom, region collapse, search, edge-type legend, inspector with evidence).

35 register entries in `data/discrepancy-register.json` record what changed, including:

- **Missing subsystems added:** connector, packaging/CI/verification, Source Monitor, Export Workspace, Audio Lab/DSP/codec layers, VCS internals, preview artifact cache workers, fenced dispatch/mailbox, ONNX/DirectML, whisper.cpp, MediaPipe rotoscope, packaged Chromium.
- **Incorrect dependencies corrected:** mask intelligence is SAM2/ONNX, not MediaPipe; Skia is feature-gated, not default.
- **Incorrect execution paths corrected:** the authoritative preview presentation is ORPV IPC to the WebGPU canvas; the native Win32 wgpu surface is opt-in. The revision mirror has no debounce; the 33/120 ms throttle belongs to the paused-preview scrubber.
- **Stale counts corrected:** browser commands 42 (not 38), clipping files 34 (not 24).
- **Duplicates recorded:** two export pipelines (`pipeline.rs` / legacy `job.rs`), two frontend export adapters, two rate models, two resamplers.

## 6. Systems discovered and represented

Editor shell and 9 menus; 10 toggleable panels plus AI chat and browser workspace; 8 editing tools; the timeline interaction model (43 traced interactions, 21 time-conversion functions); the 95-variant TS command union and 121-variant Rust union; the frontend store/mirror and fenced native bridge (mailbox 128/256/512); Agent X (187 capabilities, 184 tools, 43 approval-gated, 17 tool profiles); the 274-command IPC surface and 19 event names; the Tauri AppState (77 fields) and worker supervisor; the live preview pipeline (8 ms clock, newest-wins scheduler, 4–8-slot ring, 64/256 MiB frame stream, 12-entry sidecar, 4 MiB/64 MiB delivery gates, 500 ms preroll); persistent preview cache (10 GiB store, bake/reader/status workers, 192 MiB reader queue); the browser host (packaged Chromium over CDP, AX/DOM perception); the Rust AI gateway (7 provider presets, SSE, retry policy); the project model and reducer; the versioned project format and crash recovery; media import/identity; the playback engine and AudioSession (SPSC ring, 128-frame quantum, 31 DSP plugins); the export decode stack (FFmpeg streaming + GStreamer preview, HW policy); evaluation (SceneIR, interval index, keyframe sampling, text IR); CPU renderer and wgpu GPU executor (FP16 quality path, 4-slot readback ring); the export runtime pipeline and validation; audio analysis (BS.1770, true peak, waveform pyramid); encoder/muxer (ffmpeg subprocess); preflight; forensic tracing; OAMR (tiers, headroom, latch, 10 subsystem counters, 4 registered reclaimers + 6 exemptions, admission); VCS (content-addressed DAG, three-way merge, transactions/recovery/GC); captions; clipping; mask intelligence; rotoscope; connector.

## 7. Notable findings

- **VCS is disabled in the product**: `VCS_ENABLED = false` at `state/core.rs:44` while 34 VCS commands are registered and a comment claims the opposite. The VCS library itself is complete.
- **The only real video encoder is FFmpeg**: `ner_encoder::VideoEncoderBackend` has zero implementations; `ner_muxer` pipes raw RGBA to an ffmpeg child.
- **Two presentation paths**: ORPV binary IPC (authoritative) and an opt-in native Win32/wgpu surface. A stale `octavius://preview-frame` event path still exists in the frontend.
- **Two decode stacks** for the same media: FFmpeg streaming for export, GStreamer for preview.
- **OAMR is a library, not a central controller**: 10 tracked subsystems, 4 registered reclaimers, 6 documented exemptions; several subsystems reclaim inside their owners.
- **State authority is split by design**: Rust is the sole writer in the shell; TS keeps an optimistic non-undoable mirror; local history (10) and native history (120) differ 12×.
- **Subprocess lifetime is an explicit boundary**: ffmpeg children live in a kill-on-close Windows job object, with staging sweep at boot.

## 8. Unverified areas and runtime-only questions

Static analysis cannot settle these; each needs a runtime experiment (also listed in the failure register):

1. Whether shaped text runs are cached across frames.
2. Whether `octavius://preview-frame` is ever emitted (code says it is not).
3. Real playback/export performance at 4K and on 4-hour projects; the measured numbers in the old master were not re-measured here.
4. Actual GPU decode benefit on the target machine (code documents HW as 0.21x end-to-end).
5. Whether the DirectML execution provider is genuinely active per session.
6. Export cancel latency during mux/validation.
7. MSI/portable artifact reproducibility and version drift.
8. Whether the connector native bake/package server exists outside this repository.
9. Runtime behavior of the VCS when enabled (it is disabled today).
10. WebView2/Chromium boundary behavior on other Windows builds.

## 9. Known limitations

- No application binary was run, no tests were executed, and no code was compiled. Findings are static, plus small Node tooling runs (IPC extraction, model build, diagram build, index generation).
- A literal line-by-line read of ~995,000 code lines in one session is not physically possible; coverage is full-file structural across all 3,281 code files plus deep reads of every central path and the files that define behavior. Components understood only from structure are grouped at region level rather than invented as confirmed edges.
- Evidence snippets are repository-relative paths and symbols; line numbers were kept only where the reports provided them.
- The working tree had pre-existing modifications from other workstreams; the reconstruction describes the tree as found and does not attribute those changes.

## 10. Completeness assessment

Every top-level area of the repository is assigned to at least one region; the model builds with zero dangling edges; every region carries multiple evidence-backed nodes; and every major runtime (UI, bridge, IPC, shell, preview, delivery, cache, browser, AI gateway, engine store, playback, audio, decode, evaluation, renderer, GPU, export runtime/mux/encode, OAMR, VCS, persistence, captions, clipping, mask, rotoscope, connector) is represented. The remaining uncertainty is behavioral and runtime-dependent, and is classified as such rather than asserted.

**VERDICT: PASS (static reconstruction complete) — runtime qualification pending on the items in §8.**
