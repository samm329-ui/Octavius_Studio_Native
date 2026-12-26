# Historical diagram reconciliation

The supplied reference is the 24 December interactive master (`docs/master-system-reconstruction-2026-12-24/MASTER_SYSTEM_DIAGRAM.html` and `data/system-model.json`). Its predecessor is `docs/architecture-forensics-2026-12-23/MASTER_DEEP_ARCHITECTURE.md`. The earlier 35-entry discrepancy register compares those two. The following is a new comparison against the present working tree, with the register retained as historical context. A declaration establishes existence. A reachable call or data path establishes static wiring. Configuration determines possible activation, and a runtime trace establishes execution.

| Component or edge | Classification | Current evidence and consequence |
|---|---|---|
| Rust store and React mirror | Verified current | `octavius-app/src/dispatch.rs` and `bridge/dispatch-facade.ts` retain native authority with optimistic UI. The web-only path is still present. |
| Fenced dispatch and mailbox | Verified current | `octavius-app/src/dispatch_fenced.rs`, `bridge/command-mailbox.ts`, shell `commands/dispatch.rs`. Legacy dispatch is also registered, so a diagram showing only one fenced route is incomplete. |
| Revision mirror | Modified | `bridge/native-revision-mirror.ts` now carries a separate audio watermark and refreshes history on advancing content revisions. The scrub throttle is in `player/native-preview-revision.ts`. |
| Audio lifecycle | Modified | `state/transport.rs`, `commands/audio.rs`, `octavius-playback/src/audio_session.rs` and `player/native-audio-driver.ts` now gate readiness, fence creation and distinguish structural changes. Review the uncommitted implementation before using older audio measurements. |
| Waveforms | Modified | `commands/audio.rs` windowed cache and generation slots, `timeline/items/audio-waveform.tsx` and new `waveform-envelope.ts`. Current tree adds scale/window handling. Full decode and cancellation behavior require runtime checks. |
| Live preview | Verified current | `preview_loop/render.rs`, `preview_pipeline/snapshot.rs`, `preview_loop/delivery.rs`. Snapshot can be stale while rebuilding, frame gates check identity. |
| ORPV vs native surface | Verified current | `frame_stream.rs`, `player/webgpu-preview-canvas.tsx`, `preview_surface/mod.rs`. ORPV is the normal path, with WebGL2 canvas fallback. Native surface is opt-in via environment and can fall through. |
| Persistent preview | Verified current | `preview_render/{service,worker,reader}.rs` share the ring with live rendering, using content keys and current presentation identity. Runtime enabled state is unverified. |
| Speculative prime | Disabled intentionally | `preview_loop/render.rs` has `SPECULATIVE_PRIME_ENABLED=false`, comments describe risk of starving playback and caching incomplete results. Preserve and qualify before any activation. |
| VCS | Disabled intentionally | `state/core.rs` has `VCS_ENABLED=false`, `bridge/native-vcs-client.ts` mirrors it. Library and registered commands remain. The adjacent D-27 comment conflicts with the constant. No enablement proposed. |
| Non-edit workspace shells | Disabled intentionally | `editor.tsx` normalizes non-edit workspace to edit and explicitly says other shells are not rendered. `menu-adoption/workspace-storage.ts` still stores panel visibility snapshots and `useMenuAdoptions.tsx` loads them. Preserve both, reason beyond the documented boundary is unverified. |
| Audio, color, Agent workspace UI | Modified | The edit-only shell does not render those workspace shells. Individual panel and export workspace functionality remains in the tree. Do not infer that audio processing or grading engines are absent. `editor.tsx`, `layout/editor-areas.tsx`. |
| VCS historical preview | Unverified | `history/historical-preview.ts` declares availability, but the VCS client is disabled. No end-to-end preview activation was tested. Preserve without enabling. |
| Preview/export decoders | Verified current | `media_providers/cache.rs`, decoder `gstreamer_provider.rs`, `streaming/provider.rs`, runtime `provider_map.rs`. Shared trait and pressure policy coexist with different cursor lifecycles. Exact backend depends on configuration and source. |
| Export | Modified | Desktop `commands/export.rs` calls `run_export_job` in `runtime/src/pipeline.rs`. Legacy `job.rs` remains, binary and compatibility callers require separate verification before consolidation. |
| OAMR | Modified | `protocol/src/resource_pressure.rs` now enumerates 14 tracked categories, including reader queue, frame-stream inflight, tap and delivery-held frames. Historical count of 10 is stale. `resource_governor.rs` samples system headroom. |
| Browser | Verified current | `browser/host/facade.rs` wraps Chromium host, `browser/chromium_host/process.rs` resolves and launches it. WebView2 is the Tauri shell. Some comments still describe WebView2 for browser hosting. |
| Native browser CEF skeleton | Removed | Earlier reconstruction found an empty `native/cef-host` skeleton. Current browser source uses Chromium/CDP. No CEF activation or removal proposed. |
| Mask intelligence and rotoscope | Verified current | `rust/export/crates/mask-intel/src/sam2_engine.rs` and `rotoscope/browser/engine/mediapipe-engine.ts` are distinct. Do not conflate ONNX/DirectML with MediaPipe. |
| Text backends | Verified current | `evaluation/src/text_render_ir.rs`, renderer font code and feature-gated Skia. Cross-frame shaping reuse remains unverified. |
| Source monitor | Newly introduced relative to older master | `commands/source_monitor.rs`, `commands/source_audio.rs`, `panels/source-monitor/SourceMonitor.tsx` provide separate session and patching. Current layout includes it. |
| FCP7 connector | Newly introduced relative to older master | `connector/src`, `interchange/adapter.ts`, preserve interchange and its separate packaging contract. |
| Audio Lab and DSP | Newly introduced relative to older master | `octavius-audio-lab-core`, `soundcraft-dsp`, `commands/audio_lab.rs` are offline work, separate from device callback. |
| Captions, clipping, AI gateway | Verified current | `octavius-captions`, `octavius-clipping`, `commands/captions.rs`, `src/ai`, inference and provider work are outside playback. Actual model availability is unverified. |
| Project format | Verified current | `octavius-format/src` versioned envelope and legacy read compatibility. Preserve schema and recovery paths. |
| Export workspace | Verified current | `export-workspace/use-export-workspace.ts` and `render/tauri-export-adapter.ts`, separate UI controls feed native export. Legacy adapter remains to be checked. |

## Classification limits

Paths shortened to a crate or UI feature above use their workspace locations in the current architecture map. The historical register below is preserved as a crosswalk. Its statements are historical evidence, including findings about feature gates and counts. They should not be treated as fresh runtime measurements. The current table identifies the aspects rechecked here. No source was removed or enabled.

## Historical discrepancy crosswalk

An automated locator check of the supplied JSON found 44 regions, 589 unique nodes and 640 edges with zero dangling node IDs. The historical README reports 590 nodes and 564 edges. The JSON contains 591 distinct file-like evidence locators, of which 23 node-level occurrences did not resolve as root-relative literal files. Several are abbreviated paths or globs, such as `menu-bar.tsx` and `connector/tests/*.test.ts`. Others need correction, including `native-preview-surface-host.tsx` (the current file is `apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts`) and `rust/engine/crates/octavius-app/src/staging.rs` (the current file is under `src/asset_store/`). The locator check does not establish edge behavior or confirm that a missing path means a removed capability. Of 32 tracked changed paths at the later check, 21 were directly listed as node evidence. The model cannot stand in for review of the remaining changes.

| Prior entry | Prior category | Evidence locator |
|---|---|---|
| DISC-001 | incorrectly-represented-feature | `apps/desktop/src-tauri/src/state/core.rs:44`<br>`apps/desktop/src-tauri/src/state/core.rs:653`<br>`docs/master-system-reconstruction-2026-12-24/data/ipc-surface.json` |
| DISC-002 | incorrect-dependency | `rust/export/crates/mask-intel/src/sam2_engine.rs`<br>`rust/export/crates/mask-intel/src/ort_sys.rs`<br>`apps/editor-ui/src/features/editor/rotoscope/browser/engine/mediapipe-engine.ts` |
| DISC-003 | missing-technology | `docs/master-system-reconstruction-2026-12-24/data/technology-map.json`<br>`rust/export/crates/mask-intel/src/ort_probe.rs`<br>`rust/engine/crates/octavius-captions/src/inference/whisper.rs` |
| DISC-004 | missing-subsystem | `connector/src/index.ts`<br>`apps/editor-ui/src/features/editor/interchange/adapter.ts` |
| DISC-005 | missing-subsystem | `rust/engine/Cargo.toml`<br>`rust/export/Cargo.toml`<br>`apps/desktop/src-tauri/Cargo.toml`<br>`.github/workflows/`<br>`packaging/scripts/build-release.ps1` |
| DISC-006 | incorrect-execution-path | `apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts`<br>`apps/editor-ui/src/features/editor/player/native-preview-revision.ts` |
| DISC-007 | stale-architecture | `apps/desktop/src-tauri/src/preview_loop/delivery.rs`<br>`apps/desktop/src-tauri/src/frame_stream.rs`<br>`apps/desktop/src-tauri/src/preview_surface/mod.rs` |
| DISC-008 | missing-orchestration-relationship | `apps/desktop/src-tauri/src/commands/dispatch.rs`<br>`rust/engine/crates/octavius-app/src/dispatch_fenced.rs`<br>`apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts`<br>`apps/editor-ui/src/features/editor/bridge/command-mailbox.ts` |
| DISC-009 | missing-data-structure | `rust/export/crates/protocol/src/resource_pressure.rs` |
| DISC-010 | unverified-assumption | `rust/export/crates/evaluation/src/text_renderer/`<br>`rust/export/crates/evaluation/src/typography_eval/` |
| DISC-011 | missing-subsystem | `rust/engine/crates/octavius-audio-lab-core/src/process.rs`<br>`rust/engine/crates/soundcraft-dsp/src/plugins.rs`<br>`rust/engine/crates/craft-media/src/lib.rs`<br>`rust/engine/crates/craft-audio/src/lib.rs` |
| DISC-012 | duplicate-implementation | `rust/export/crates/runtime/src/pipeline.rs`<br>`rust/export/crates/runtime/src/job.rs`<br>`apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts`<br>`apps/editor-ui/src/features/editor/render/native-export-adapter/` |
| DISC-013 | incorrect-dependency | `rust/export/crates/evaluation/src/text_renderer/skia_paint.rs`<br>`rust/export/crates/renderer/src/fonts.rs` |
| DISC-014 | stale-architecture | `apps/desktop/src-tauri/src/app.rs`<br>`docs/master-system-reconstruction-2026-12-24/data/ipc-surface.json` |
| DISC-015 | stale-architecture | `rust/engine/crates/octavius-clipping` |
| DISC-016 | missing-data-structure | `apps/editor-ui/src/features/editor/engine/engine-core/commands.ts`<br>`rust/engine/crates/octavius-core/src/commands.rs`<br>`rust/engine/crates/octavius-core/src/command_registry.rs` |
| DISC-017 | missing-orchestration-relationship | `rust/engine/crates/octavius-core/src/history.rs`<br>`apps/editor-ui/src/features/editor/engine/engine-core/store.ts` |
| DISC-018 | missing-subsystem | `apps/desktop/src-tauri/src/source_monitor.rs`<br>`apps/editor-ui/src/features/editor/panels/source-monitor/`<br>`apps/desktop/src-tauri/src/commands/source_monitor.rs` |
| DISC-019 | missing-subsystem | `apps/editor-ui/src/features/editor/export-workspace/`<br>`apps/editor-ui/src/app/export/page.tsx` |
| DISC-020 | missing-orchestration-relationship | `apps/desktop/src-tauri/src/preview_render/reader.rs`<br>`apps/desktop/src-tauri/src/preview_render/worker.rs`<br>`rust/engine/crates/octavius-preview-cache/src/store.rs` |
| DISC-021 | missing-failure-boundary | `rust/export/crates/encoder/src/backend.rs`<br>`rust/export/crates/encoder/src/lib.rs`<br>`rust/export/crates/muxer/src/lib.rs` |
| DISC-022 | incorrect-dependency | `apps/desktop/src-tauri/src/state/core.rs:351-372`<br>`apps/desktop/src-tauri/src/browser/chromium_host.rs`<br>`apps/desktop/src-tauri/src/browser/host/facade.rs` |
| DISC-023 | stale-architecture | `apps/desktop/src-tauri/src/lib.rs`<br>`apps/editor-ui/src/features/editor/bridge/` |
| DISC-024 | stale-architecture | `rust/engine/crates/octavius-app/src/persistence_ops.rs`<br>`rust/engine/crates/octavius-format/src/lib.rs` |
| DISC-025 | incorrect-ownership | `rust/engine/crates/octavius-playback/src/audio_session.rs` |
| DISC-026 | missing-technology | `rust/export/crates/decoder/src/asset_store.rs`<br>`rust/export/crates/decoder/src/streaming/provider.rs`<br>`rust/export/crates/decoder/src/gstreamer_provider.rs` |
| DISC-027 | missing-data-structure | `rust/engine/crates/octavius-core/src/model.rs`<br>`rust/engine/crates/octavius-format/src/lib.rs` |
| DISC-028 | missing-failure-boundary | `rust/engine/crates/octavius-vcs/src/objects.rs` |
| DISC-029 | missing-orchestration-relationship | `rust/engine/crates/octavius-captions/src/models/manager.rs`<br>`rust/engine/crates/octavius-captions/src/models/resolver.rs`<br>`rust/engine/crates/octavius-captions/src/models/download.rs` |
| DISC-030 | unverified-assumption | `apps/editor-ui/src/features/editor/player/native-preview-always-on.ts`<br>`apps/editor-ui/src/features/editor/player/native-preview-driver.ts` |
| DISC-031 | missing-subsystem | `verify/bridge-wiring-gate.mjs`<br>`verify/timeline-parity.mjs`<br>`graft/.graph/wiring.json` |
| DISC-032 | incorrectly-represented-feature | `apps/editor-ui/src/features/editor/ai/gateway/gateway-model.ts`<br>`apps/desktop/src-tauri/src/ai/gateway/`<br>`apps/editor-ui/package.json` |
| DISC-033 | missing-panel-or-control | `apps/editor-ui/src/features/editor/panel-visibility-context.tsx`<br>`apps/editor-ui/src/features/editor/menu-bar.tsx`<br>`apps/editor-ui/src/features/editor/layout/sidebar-panels.tsx`<br>`apps/editor-ui/src/features/editor/menu-item/` |
| DISC-034 | missing-technology | `apps/desktop/src-tauri/tauri.conf.json`<br>`packaging/scripts/build-release.ps1`<br>`apps/editor-ui/package.json`<br>`package.json` |
| DISC-035 | missing-failure-boundary | `apps/desktop/src-tauri/src/process_lifecycle.rs` |

## V2 connection ledger

Evidence classes are **D** for declaration or registration, **S** for a static call or data path, and **C** for a conditional branch. **R** requires a runtime trace with build and workload identity. A static path is not proof of activation. The table records source inspection for this working tree. Historical measurements in [qualification](07_QUALIFICATION.md) are separate evidence and do not establish current runtime activation.

Paths below use the repository root. UI paths are relative to `apps/editor-ui/src/features/editor`, shell paths to `apps/desktop/src-tauri/src`, app paths to `rust/engine/crates/octavius-app/src`, and export paths to `rust/export/crates`.

| From → to | Evidence | Connection and condition |
|---|---|---|
| `timeline/timeline-drag-session.ts::flush` → local engine | S | Animation-frame projection during drag. |
| Drag finalizer → native batch bridge | S, C | Ordered gesture commands on commit, cancellation and hydration on failure. |
| `timeline/timeline-trim-handler.ts` → dispatch facade | S | Separate trim lifecycle. |
| `store/use-keyframe-store.ts::mirrorKeyframeOp` → engine | S | Keyframe operations enter command flow. |
| `engine/effect-param-coalescer.ts` → dispatch | S | Latest keyed values flush on frame or commit. |
| `bridge/audio-param-sync.ts` → audio parameter command | S, C | Separate bounded live update path with sequence fencing. |
| `bridge/dispatch-facade.ts::createEditorDispatcher` → Tauri dispatch | S, C | Native authority routes committed commands, browser fallback stays local. |
| `commands/dispatch.rs::octavius_dispatch` → `dispatch.rs::Store::dispatch` | S | Store lock and reducer, history and revisions. |
| `dispatch_fenced.rs` → receipt | S, C | Fenced route validates identity and tracks bounded receipts. Legacy route remains registered. |
| `changed_slices.rs::changed_slices` → shell invalidation | S | Conservative command classification feeds render relevance checks. |
| `state/core.rs::note_preview_content_edit` → snapshot and frame fences | S | Advances content identity and wakes preview. |
| Native project event → `bridge/native-revision-mirror.ts` | S | Monotonic revision mirror refreshes history. |
| `preview_loop/warmer_and_rebuilder.rs` → `preview_pipeline/snapshot.rs::build_snapshot_with_registry` | S, C | Rebuilds project projection and resolves providers/fonts. |
| `playback_clock.rs` → `preview_pipeline/scheduler.rs::FrameScheduler` | S | Publishes desired frame. |
| `preview_loop/render.rs::render_worker_main` → `preview_pipeline/render.rs::render_frame_fast` | S, C | Cache, fast or general render depends on availability and compatibility. Speculative prime stays disabled. |
| Render worker → `preview_pipeline/ring.rs` → `preview_loop/delivery.rs` | S | Identity checks and latest useful delivery. |
| Delivery → `frame_stream.rs` → `player/webgpu-preview-canvas.tsx` | S, C | ORPV payload and acknowledgments, WebGPU or WebGL2. Native surface is opt-in and has fallback. |
| `commands/preview.rs` → `state/render_scheduler.rs` | S | Still requests have a distinct bounded scheduler. |
| `preview_render/worker.rs` → preview-cache store → `preview_render/reader.rs` | S, C | Validated artifact path may publish into the live ring. |
| `media_providers/cache.rs` → decoder provider | S, C | Preview owns cursor routing, backend chosen by source and configuration. |
| `runtime/src/provider_map.rs::build_provider_map` → decoder provider | S | Export creates cursor slots and enables sequential fetch. |
| `evaluation/src/lib.rs::index_for` → interval index | S | Revision-keyed lookup, debug structural check. |
| `renderer/src/pipeline.rs::RenderPipeline::graph_for` → GPU executor | S, C | Render graph and texture execution depend on backend. |
| `commands/audio.rs::octavius_audio_session_create` → audio session | S | Blocking preparation is off callback, installation checks identity. |
| `octavius-playback/src/audio_session.rs::render_worker_main` → device ring → `fill_f32` | S | Prepared output crosses into CPAL callback. |
| `audio/src/lib.rs::AudioMixer::prepare_dry_clip` → `decode_audio_range` | S | Symphonia first, FFmpeg float pipe on failure. |
| `commands/audio.rs::octavius_audio_waveform_peaks` → waveform cache and decode | S, C | Windowed analysis is separate from playback. |
| `commands/media.rs::octavius_extract_audio` → FFmpeg WAV staging | S, C | Explicit extraction only. |
| `commands/captions.rs` → temporary WAV → caption pipeline | S, C | Offline transcription job. |
| `commands/export.rs::spawn_export_worker` → `runtime/src/pipeline.rs::run_export_job` | S | Frozen snapshot, frame stream, mux and validation. |
| Export audio mixer → raw f32le file → muxer | S, C | Enabled audio is streamed to a temporary raw file when frames are produced. It is not WAV. |
| `resource_governor.rs` → `protocol/src/resource_pressure.rs` | S, C | Samples headroom and triggers pressure enforcement. Admission can also synchronously reclaim. |
| `browser/host/facade.rs` → `browser/chromium_host/process.rs` | S, C | Separate Chromium process on demand, controlled through CDP. |
| `state/core.rs::VCS_ENABLED` → VCS command gate | D, C | False in this tree. Non-edit workspace shells and speculative prime also remain suppressed. |

No fresh R evidence was collected. Historical device capture and headless measurements cannot establish runtime behavior of these exact edges in this checkout. Record activated branch, owner, timestamps and IDs during qualification.

## Model provenance

The historical JSON declares HEAD `580b2983ce29e351c98b5b8d2c14832e40af645a`. Counting its current arrays gives 44 regions, 589 nodes and 640 edges. Node IDs are unique and all edge endpoints resolve. The historical README reports 590 nodes and 564 edges. The provenance is documented in `08_VERIFICATION_REPORT.md` section 156–165 of the historical reconstruction. It says the HTML was rebuilt from the corrected 589/640 model, previously 590/564. It records removal of duplicate nodes `cache-fast` and `cache-shader`, addition of `cache-reader-queue`, and edge corrections and additions for GPU, preview, IPC, menus, audio and other paths. The net node change is −1 and edge change +76. The report does not provide a complete old edge diff, so individual additions and removals cannot be counted independently from the available corrected model. The README and closure report retain the earlier counts. This is a version discrepancy, not duplicate IDs in the current JSON. The 35 entries above are preserved as the historical crosswalk.


## Connection complexity

The historical model provides a reproducible topology proxy. Direct counts are distinct outgoing regions across model edges, excluding self. Indirect counts are other reachable regions after excluding direct regions and self. Edges have heterogeneous meanings and directions, so these counts describe the diagram and do not measure current runtime calls or cost. They were computed from the corrected JSON using a visited-set traversal. Large indirect counts are expected in a connected model.

| Major region | Direct | Indirect |
|---|---:|---:|
| Timeline UI | 4 | 36 |
| Panels | 9 | 31 |
| Player UI | 3 | 37 |
| Frontend state | 5 | 35 |
| Bridge | 3 | 37 |
| IPC | 5 | 35 |
| Shell runtime | 17 | 23 |
| Preview | 9 | 31 |
| Delivery | 2 | 38 |
| Persistent preview | 7 | 35 |
| Store | 4 | 36 |
| Playback | 7 | 33 |
| Audio | 2 | 38 |
| Decoder | 2 | 38 |
| Evaluation | 1 | 39 |
| GPU executor | 3 | 37 |
| Export | 9 | 31 |
| OAMR | 2 | 38 |
| Browser | 1 | 39 |

The following counts cover the named static path only, not every internal operation. P is process crossings, O is independent state owners, S is schedulers, Y is synchronization boundaries and C is explicit copies or format conversions. Counts are lower bounds where implementation details or transport copies are not established. A zero means none identified on that path. These paths overlap and must not be summed into a system total.

| Path and counted boundaries | P | O | S | Y | C |
|---|---:|---:|---:|---:|---:|
| Drag → native commit, UI draft and Store, animation frame | 1 | 2 | 1 | 1 | 1 JSON command |
| Keyframe/effect → commit, control store, facade, Store | 1 | 3 | 1 | 1 | 1 JSON command |
| Text edit → Store → preview projection, UI and Store and snapshot | 1 | 3 | 1 | 2 | 1 projection |
| Live preview → canvas, snapshot, render worker, ring, canvas | 1 | 4 | 2 | 2 | 2 RGBA transport and upload |
| Still request → response, scheduler and render | 1 | 2 | 1 | 2 | 1 PNG/base64 encoding |
| Bake → artifact reader → ring | 0 | 3 | 2 | 2 | 1 disk serialization |
| Preview decode → frame, cursor and renderer | 0 | 2 | 0 | 1 | 0 known |
| Export → decoder and muxer, job and cursor and muxer | 2 | 3 | 1 | 2 | 1 raw audio serialization when enabled |
| Audio session → refill → callback, session and ring | 0 | 2 | 1 | 1 | 1 PCM ring transfer |
| Waveform request → analysis → UI, cache and UI | 1–2 | 2 | 1 | 2 | 1 envelope serialization |
| Browser control → Chromium, host and browser | 1 | 2 | 1 | 1 | 1 CDP serialization |
| OAMR governor → registered reclaimers, policy and owner | 0 | 2 | 1 | 1 | 0 known |

P counts distinct process interfaces on the representative path, including the shell-to-child interface when applicable. The still and waveform paths cross one UI-to-shell interface, with an additional interface only if a child decoder is used. Decoder and GPU driver internals, allocation copies, lock acquisitions and scheduler wakeups need runtime tracing. The ledger identifies actual source boundaries to instrument, not a complete measured count. Direct and indirect model counts are historical proxies. Rebuild current call graphs and correlate traces before using counts to prioritize work.



## Audio connection evidence

| Connection | Status | What remains unverified |
|---|---|---|
| Native waveform client to peaks command to memory LRU | S, C | Actual cache hit rate and selected source during a failing session. |
| Peaks miss to `decode_range_to_waveform` to `decode_audio_range` | S, C | Sample alignment and channel behavior on the reported media. |
| Symphonia failure to FFmpeg range pipe | S, C | Backend selection, fallback reason and selected stream on the same source. No fresh runtime trace. |
| Whole-asset prepare to fine envelope cache | S, C | Whether precompute runs, fits the budget or survives reopening. No persistent waveform store confirmed. |
| Cached fine level to `slice_and_merge` to UI source mapping | S | Boundary accuracy, split and zoom behavior require independent fixture checks. |
| Callback consumed source counter to playback clock drift correction | S, C | Device presentation latency, valid sample intervals and long-run drift require capture. |
| Session eligibility to whole-clip or windowed preparation | S, C | Actual fallback reasons and peak residency depend on clip processing. |

The source proves these branches exist. It does not identify the backend responsible for a particular faulty waveform or establish current-device synchronization. Compare both decoders with the same stream and range before attributing the fault.

