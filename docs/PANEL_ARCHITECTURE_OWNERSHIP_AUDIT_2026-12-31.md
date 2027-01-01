# Panel architecture and native ownership audit

## Executive assessment

The editor is a React/TypeScript interface over a Rust/Tauri engine, with remaining browser computation and compatibility paths. The TypeScript project reducer has been removed in the working tree. The remaining frontend store is a projection and presentation store, but its size and the work performed by its subscribers still matter. Removing the reducer does not by itself consolidate all processing.

The strongest actionable finding is the active rotoscope workflow. The panel constructs `RotoscopeEngineClient`, which starts a module worker and runs MediaPipe segmentation through WASM with a CPU or GPU delegate. Native mask inference and tracking also exist. Their outputs and workflows are not proven interchangeable. Migrate and validate the complete workflow before removing the worker.

Scopes already use native computation in the desktop shell. Waveforms prefer native peaks when a native path exists. Audio transport and analysis have native owners, while Audio Lab audition still creates a browser AudioContext. Caption regrouping has a native mutation path but receives browser font measurements. Keyframe and easing code remains in TypeScript for interactive evaluation and curve editing, including a WASM solver. Some of it duplicates native mathematics, but removing it without caller and parity work would break controls.

**Recommended immediate action** — retain the UI and native dispatch boundary, instrument the real desktop workflows, then migrate rotoscope inference and Audio Lab audition in separate changes. Treat caption layout parity and keyframe evaluation as subsequent work. Do not delete browser fallbacks, change Chromium flags, or replace WebView2 based on this audit alone.

## Scope and evidence

This is a source audit of the current working tree on 2026-12-31. The tree already contains extensive edits and deletions. Findings describe that tree, not a clean release. No product source was changed for this report. Attached architectural suggestions and charts were treated as context. They do not establish current runtime bottlenecks.

The review followed entry points, callers, command routing, native implementations and rendering boundaries. Static reachability was checked with the TypeScript parser and local module resolution from app page/layout roots, including literal dynamic imports. Type-only edges were excluded where identifiable. This is a conservative graph, not a runtime trace. It can miss framework entry points, computed imports, worker URLs, assets and mixed imports. An unreachable result is not deletion evidence by itself.

No broad test suite, fresh production build, GPU trace or playback benchmark was run. Native implementation existence is distinct from end-to-end parity. The test names below are pointers to existing coverage, not claims that those tests passed.

### Path conventions

Paths prefixed `E/` are relative to `apps/editor-ui/src/features/editor/`. `T/` means `apps/desktop/src-tauri/src/`. `C/` means `rust/engine/crates/octavius-core/src/`. `V/` means `rust/export/crates/evaluation/src/`. Other paths are repository-relative. Paths refer to source files unless explicitly labeled as proposed.

### Ownership classes

| Class | Meaning | Decision |
| --- | --- | --- |
| A | UI-only | Keep in React/TypeScript |
| B | Native authoritative | Keep native owner |
| C | Duplicate computation | Compare semantics before consolidation |
| D | Browser computation better owned by native | Migrate after a working native path exists |
| E | Frontend projection | Keep minimal, read-only derived state |
| F | Temporary interaction | Keep local and commit at gesture boundaries |
| G | Compatibility path | Retain until supported workflows are covered |
| H | Obsolete or dead candidate | Remove only after checking all entry points |
| I | Native capability missing or not exposed | Implement or expose before removal |
| J | Unverified | Gather evidence before deciding |

## Panel inventory

The main workspace mounts the source monitor, program monitor, project panel, timeline and sidebar through `E/layout/editor-areas.tsx` and `E/layout/sidebar-panels.tsx`. Visibility and workspace state determine which controls are mounted. The inventory includes contextual controls and secondary workspaces.

| Surface | Entry and related components | Ownership and route |
| --- | --- | --- |
| Effect Controls / inspector | `E/panels/effect-controls-panel.tsx` → `effect-controls/effect-controls-inner.tsx` → `sections/applied-effects-section.tsx` and `applied-effect-row.tsx` | A/F controls, E values, B committed effects and rendering |
| Motion, opacity, crop and time | `E/panels/effect-controls/sections/` and `panels/components/transform-section.tsx` | A/F handles and inputs, B clip state and evaluation |
| Effects library | `E/panels/effects-tab/index.tsx` → `part_01.tsx` / `part_02.tsx` | A catalog search and selection, B applied stack, C metadata contracts to reconcile |
| Text properties | `E/panels/text-properties-panel.tsx` → `components/text-section.tsx`, `format-section.tsx`, `colors-section.tsx`, `transform-section.tsx` | A/F editing, E selected text, B native layout and render |
| Subtitle and caption | `E/panels/subtitle-panel.tsx` → `subtitle-edit-panel.tsx`, `caption-preview.tsx`, preset and animation galleries | A/F styling, B regroup and generation, C import planning and font metrics |
| Caption contextual controls | `E/control-item/common/caption-words.tsx`, `caption-words-edit.ts`, `caption-colors.tsx` | F interaction, B regroup mutation, D/I measurement contract |
| Project / media bin | `E/panels/project-panel.tsx`, `project-panel-menu-model.ts`, `E/bridge/native-media-client.ts` | A bin UI, B import and probing, G legacy migration |
| Source monitor | `E/panels/source-monitor/SourceMonitor.tsx` → `source-monitor-controls.tsx`, `source-edit.ts`, `source-monitor-store.ts` | A/F marks and transport UI, B source edit and playback |
| Program monitor | `E/player/`, `E/preview-readback/`, `E/render/` | E presentation and interaction overlays, B native render and presentation |
| Timeline | `E/timeline/`, `E/engine/engine-core/commands.ts`, `E/bridge/dispatch-facade.ts` | A/F geometry, selection and drag; B mutations; E projection |
| Audio workspace | `E/panels/audio-workspace/audio-editor-store.ts`, `audio-graph-panel.tsx`, `audio-graph-mount.tsx`, `audio-scope.tsx` | A/F knobs and graphs, B DSP, E metering |
| Audio Lab | `E/panels/audio-lab/AudioLabWrapper.tsx` → `AudioLabPanel.tsx`, `components.tsx`, `Waveform.tsx` | B processing and bake, G/D browser audition |
| Color grading workspace | `E/panels/color-workspace/`, `panels/components/lumetri-color/`, `lumetri-color-panel.tsx` | A/F curves and wheels, B grading and rendering |
| Video scopes | `E/panels/video-scopes-panel/part_01.tsx` → `video-scopes/compute-scopes.ts` and `render-scopes.ts` | B native compute, A canvas drawing, G browser compute |
| Masking and selection | `E/panels/components/effect-mask-editor.tsx`, `panels/mask-drawing-context.tsx`, `player/object-selection-overlay.tsx`, `player/native-mask-interaction.tsx` | F drawing, B inference and mask evaluation |
| Rotoscope | `E/panels/rotoscope/rotoscope-panel.tsx` → `rotoscope/browser/` and `rotoscope/bridge/` | D active browser inference, B native matte consumption, I workflow parity |
| Keyframes | `E/panels/keyframe-panel.tsx` → `components/keyframe-timeline-lane.tsx`, `selected-keyframe-detail.tsx`, `keyframe-editor-strip.tsx` | A/F editing, E projected tracks, C interpolation, B mutation |
| Transitions | `E/panels/transition-panel.tsx`, `adopted-transition-panel.tsx`, `E/timeline/use-transition-resize.ts` | A/F editing and placement, B transition state and rendering, C easing |
| Presets and animation gallery | `E/panels/preset-gallery-panel.tsx`, `animation-gallery-panel/`, `components/animations-section/` | A discovery, F previews, B committed changes; inspect preset payload compatibility |
| Context controls and markers | `E/control-item/`, `control-item-horizontal/`, `panels/timeline-markers.tsx`, `marker-shortcut-action.ts`, `menu-item/` | A/F controls, B persistent edits and markers |
| Crop and drawing overlays | `E/crop-modal/`, `E/player/`, `panels/mask-drawing-context.tsx` | F pointer geometry and selection, B committed transforms and masks |
| Export workspace | `E/export-workspace/`, `E/native-export/` | A export settings and progress, B render/encode/mux |
| AI and chat | `E/ai/`, especially `ai/tools/` and `ai/runtime/` | A/F chat and planning, B mutations through native dispatch, J frame capture cost |
| Settings, layout and history | `E/settings/`, `layout/`, `history/`, `bridge/native-history-actions.ts` | A layout/preferences, B edit history, E displayed status |
| Contextual tools | `E/panels/ripple-delete-preview-panel.tsx`, `session-health-notice.tsx`, `timeline/` and `toolbox/` | A/F preview and status, B edit commands; verify each tool's route |

Workspace visibility is not proof that a module is unused. Context menus, shortcuts, AI tools and import flows can reach the same domain functions without mounting a panel.

## Shared state and IPC

The project mutation path is control or tool → command construction → `E/bridge/dispatch-facade.ts` → `native-content-driver.ts` → Tauri dispatch in `T/commands/dispatch.rs` → `C/reducer/reduce.rs` and domain modules → native receipt and projection reconciliation via `native-authority-hydrate.ts` and `native-authority.ts`. The native content router snapshots commands, prioritizes interactive work and coalesces certain per-property edits. Batch and revision ownership prevent stale edits from being treated as committed.

`E/engine/engine-core/store.ts` retains the projected project and UI subscriptions. `presentation.ts` handles presentation commands. Inspect `isPresentationCommand` and `applyPresentation` when changing a command. Local projection updates are not a substitute for native commit. UI-only state such as selection, panel visibility, drag handles and playhead presentation should remain local. Avoid sending full project snapshots or frame pixels on every pointer move.

A native command can be asynchronous or rejected. The facade tracks pending dispatches and reconciles native state. `submitOwnedNativeBatch`, `captureOwnedEditSnapshot` and `reconcileOwnedEdit` support operations that create assets or require a revision fence. Undo and redo must go through native history. Audit any direct store write before relying on it to affect preview or export.

The program monitor uses native rendering and presentation. Rust evaluation in `rust/export/crates/evaluation/src/` resolves clip properties, effects, text and transitions. The renderer and GPU crates consume the resolved frame; the export path uses the native render graph and encoder/muxer. A committed project change must invalidate the appropriate native render state. A panel showing the right value is insufficient evidence that preview and export agree.

## Workstream A — Effect controls and effects

**Execution path.** The library selects catalog metadata from `E/data/video-effects/` or `data/audio-effects/`. Applying an effect constructs an applied-effect record with defaults and dispatches an edit. The controls select the active clip and render the stack. `applied-effect-row.tsx` updates parameter values, uses keyframe controls for animated properties and coalesces numeric gestures through `E/engine/effect-param-coalescer.ts`. Audio controls also send live parameter updates to the transport. The committed edit travels through the native router to the Rust reducer. The evaluator resolves animated values at the requested time and the renderer applies supported effects in order. Native export uses the same project effect state.

**Ownership.** Catalog labels, grouping, ranges, widgets and drag reorder are A/F. Effect IDs, parameter data and stack order become B after native acceptance. `E/engine/adjustment-effects.ts` maps adjustment fields into effects. This is a compatibility representation with potential duplicated state, not a second renderer. Consolidate only after mapping old projects and every writer. `C/reducer/reduce.rs` handles effect updates and keyframe commands. `V/effect_eval.rs` and `V/effect_domain.rs` are key evaluation boundaries. GPU and renderer code under `rust/export/crates/gpu/src/` and `rust/export/crates/renderer/src/` implement pixel processing.

**Findings.** TypeScript still computes control defaults, bounds, parameter paths, gesture patches and animation previews. UI validation and native validation serve different purposes. The catalog’s execution-profile metadata does not prove a browser renderer is active. Check the native effect registry and render support per effect before claiming parity. Effect dependency scheduling belongs to the native render graph; UI ordering remains an edit intent. Transition math and color transforms are covered separately below.

**Migration gate.** Compare default values, nested parameters, ordering, disabled effects, keyframed values, adjustment compatibility and audio effects between native preview and export. Preserve one undo step per gesture. Existing pointers include `apps/editor-ui/tests/native-effect-contract.test.ts` and `native-keyframe-track-batch.test.ts`. These contract tests do not replace rendered output checks.


## Workstream B — Text, typography and captions

**Text path.** Text creation and contextual editing feed clip details through the command facade. `E/panels/text-properties-panel.tsx` resolves the selected text clips, calls `ensureTextFaces` from `E/utils/fonts.ts` and composes the format, text, color, transform, effects and animation sections. `E/panels/utils/text-composition.ts` and `per-word-effects.ts` support editing and per-word data. Geometry handles and input composition remain UI responsibilities. The native evaluator’s `V/typography_eval.rs`, `text_render_ir.rs`, `word_resolve.rs` and `word_animation.rs` feed native rendering. Font registration and availability must match native `rust/export/crates/renderer/src/fonts.rs`. Browser font loading is still necessary for browser controls and text entry.

**Caption path.** `E/panels/subtitle-panel.tsx` resolves explicit caption selection through `panels/utils/caption-targets.ts`, then uses `subtitle-edit-panel.tsx` and the preset/animation controls. `E/hooks/use-caption-import.ts` uses `captions/caption-file-import.ts`, `caption-import-adapter.ts`, `caption-import-command.ts` and `caption-clip-factory.ts` to parse and plan imported clips. `caption-timeline.ts::resolveNonOverlappingRanges` adjusts timing, and import adaptation can synthesize word timings. The resulting batch is committed through the native facade. Native speech generation is a separate path through `bridge/native-captions-client.ts` and `T/commands/captions.rs` into `rust/engine/crates/octavius-captions/`. Generation and model operations have job IDs, progress and cancellation. Import planning and speech recognition are different responsibilities.

**Regrouping.** `E/control-item/common/caption-words-edit.ts::planCaptionWordsEdit` distinguishes an in-place display change from a regroup request. `caption-words.tsx` measures words with a canvas using the first caption’s font, then sends clip IDs, word widths, space width and a maximum width for line-based grouping. Other modes send the regroup intent. `C/reducer/captions.rs::regroup` validates the request, groups on the original track and handles identity, keyframe partitioning and transition retargeting. Locked tracks and invalid requests are rejected. Existing transitions and animation are significant constraints, and the reducer attempts to preserve them. Do not assume arbitrary heterogeneous caption styling or speaker metadata survives every split and merge. Test that explicitly.

**Ownership and gaps.** UI text entry, selection, handles and font measurement for controls are A/F. Grouping and committed edits are B. Import range normalization and word timing planning are D/I where native parity is absent. Browser metrics currently affect committed grouping, so they are not purely presentational. The native font/layout contract needs matching font files, shaping, fallback, spacing and rounding before moving measurement. Speaker boundaries can be preserved only if input carries attribution. The caption generation DTO examined here has word timing and score fields without a speaker identifier. Full diarization parity is J. Avoid inferring speakers from punctuation.

**Safe migration.** Keep file parsing and UI while moving timeline normalization to a native import planning command only after fixtures match existing SRT/VTT and word timing behavior. Preserve manual word edits, overlaps, very short cues, Unicode, RTL, font fallback, per-word styles, transitions and keyframes. For regroup, check original IDs where relevant, track locks, undo, timing boundaries, transition endpoints and keyframe values at both sides. Compare actual native preview/export typography. Existing native tests in `C/reducer/captions.rs` cover measured lines, invalid requests and locked tracks. The UI contract pointer is `apps/editor-ui/tests/native-captions-contract.test.ts`.

## Workstream C — Media and assets

**Path.** `E/panels/project-panel.tsx` displays and organizes the bin, and `bridge/native-media-client.ts` exposes pick, probe, import, relink, extract and asset operations to `T/commands/media.rs`. Native import resolves project-owned media and metadata. Dragging a bin item creates an edit intent for the timeline through the same command boundary. Source marks and insert/overwrite are exposed in `E/panels/source-monitor/source-edit.ts` and the source monitor store and controls. Native playback owns decoded frames.

**Thumbnails and proxies.** The bin’s thumbnail presentation and cache keys are UI concerns. Native preview/cache and decoder crates provide processing infrastructure, including `rust/engine/crates/octavius-preview-cache/` and `rust/export/crates/decoder/`. This audit did not establish that every thumbnail and proxy generation path uses a single native service. Automatic proxy creation on import, proxy selection and invalidation require an end-to-end trace and fixture before being called complete. Class J. Check import, relink, changed source identity and proxy switching before retiring any fallback.

**Waveforms.** `E/timeline/items/audio-waveform.tsx` checks a native path and shell, then calls `bridge/native-waveform-client.ts` for compact peak buckets. It draws and caches visible tiles in the frontend. Without the native path it calls `getAudioData` from `@remotion/media-utils` and builds waveform tiles in JavaScript. `clip-spectrogram.tsx` also gates native analysis. `timeline/audio-data-loader.ts` is another browser audio-data cache. Drawing and viewport tiling are A/E, decoding and peak extraction are B or G depending on the branch. The native peak path avoids transferring full PCM for that use, but desktop imports with missing native paths still need investigation.

**Legacy and ingestion.** `E/bridge/native-migration.ts::migrateLegacyMediaToNativeStorage` is dynamically called by `editor.tsx`. It reads OPFS via `media/storage/opfs-media-store.ts` and rewrites upload and clip paths after native acceptance. This is a live migration path, class G. `bridge/native-ingest.ts` and the native media client also support blob chunks encoded as Base64 for ingestion. This is a separate potentially expensive path from continuous video playback. Measure large blob imports and prefer native path selection where available. A binary transfer alternative needs an actual supported transport and cancellation/cleanup tests.

**Gate.** Preserve old projects and missing-file reporting. Test multistream media, variable frame rate, relink, cancellation, waveform zoom and source trims. Do not delete OPFS or the browser waveform branch until legacy migration and supported non-native modes have an explicit policy. Existing pointer `apps/editor-ui/tests/native-audio-waveform-peaks-contract.test.ts`.

## Workstream D — Audio and Audio Lab

**Playback and analysis.** Native transport in `E/bridge/native-audio-transport.ts` and the audio session owner drive Rust playback. `rust/engine/crates/octavius-playback/src/audio_session.rs` and `pcm_ring.rs` manage native session data. `rust/export/crates/decoder/src/audio_provider.rs` supplies decoded audio. `E/panels/audio-analysis-engine.ts` requests native session and track taps and projects compact arrays for meters. The audio workspace store and graph controls hold selected track, knobs and visualization state. Audio effects and automation commit through native commands. Keep UI meter drawing and graph interactions.

**Lab.** `E/panels/audio-lab/AudioLabWrapper.tsx` resolves source ownership and `AudioLabPanel.tsx` manages settings and audition. `bridge/native-audio-lab-client.ts` invokes `octavius_audio_lab_process` and `octavius_audio_lab_apply` in `T/commands/audio_lab.rs`. Native processing produces assets that are attached through an owned edit batch. The native audio lab lives in `rust/engine/crates/octavius-audio-lab-core/` with DSP support in `soundcraft-dsp` and `rnnoise`. The panel separately creates an AudioContext and analyser for audition, including repeated float-array work. That is an active browser audio path, distinct from native timeline transport.

**Analysis and silence.** `E/engine/silence-native.ts` invokes native audio analysis and folds returned RMS windows for UI decisions. Silence edits use native command routing. `utils/media-extraction.ts` contains two AudioContext creation sites. Verify their callers and supported source types before removal. Browser decoding may still service import or compatibility tasks.

**Recommended migration.** Expose a bounded native audition session with start, seek, stop, cancellation, level taps and explicit ownership of processed vs original audio. Reuse the existing session where semantics fit. Switch the Lab UI only after A/B comparison and transport isolation are verified. Test sample rates, channel layouts, gain, level matching, seek accuracy, cancellation and undo after bake. Existing test pointers include `apps/editor-ui/tests/native-audio-lab-contract.test.ts`, `native-audio-analysis-contract.test.ts` and `native-audio-transport-contract.test.ts`. A native DSP command alone does not provide an interactive audition session.

## Workstream E — Color, scopes and rendering controls

**Grading.** `E/panels/components/lumetri-color/` contains the basic, creative, wheels, HSL, curve and vignette controls. `use-curve-raf-sync.ts` stages rapid pointer changes. Values are serialized into effect or clip edits and dispatched to Rust. `V/grading.rs` and `rust/export/crates/renderer/src/lumetri.rs` and GPU passes own rendered color processing. Curve drawing and dragging are UI work. Check curve interpolation and color space agreement for each native render path. A displayed curve is not proof that every parameter affects output.

**Scopes.** `E/panels/video-scopes-panel/part_01.tsx` explicitly branches on `isNativeShell()`. Desktop uses `fetchNativeScopes` from `video-scopes/compute-scopes.ts`, which invokes `octavius_compute_scopes`. `T/commands/scopes.rs::compute_current_scopes` reads the current native preview tap, checks sequence and revision, caches by frame identity and calls `C/scopes.rs`. The UI paints returned waveform, parade, histogram and vectorscope arrays using canvas. Native readback may still incur GPU/CPU synchronization and IPC array copies.

The non-native branch calls `captureFrameForScopes` and `computeScopes` in TypeScript, including pixel traversal and readback. It is an active compatibility branch, class G. `captureFromDomPreview` returns null in the inspected implementation. Do not delete it until browser support and all callers are addressed. Native errors retain the last frame or show empty data rather than silently falling back to browser computation.

**Gate.** Compare known color patches, curves and scopes at preview and export, including linear vs display-referred interpretation, alpha, HDR handling and stale-frame rejection. Scope updates during playback use a timer and pause updates subscribe to native preview changes. Measure capture/readback time and scope payload size before adjusting cadence.


## Workstream F — Masking, segmentation and tracking

**Interaction.** `E/panels/mask-drawing-context.tsx` coordinates drawing tools. `E/player/object-selection-overlay.tsx` and `native-mask-interaction.tsx` collect prompts and geometry. `E/panels/components/effect-mask-editor.tsx` edits mask properties. Pointer sampling, handles, overlay hit testing and temporary geometry are F. Committed masks and their animation belong to native state and evaluation.

**Native path.** Native mask operations are exposed in `T/commands/mask_intel.rs`. The `rust/export/crates/mask-intel/` implementation provides model inference and tracking infrastructure. Selection prompts and resulting matte data are separate from ordinary vector-mask editing. Native preview and export consume canonical mask state through `V/clip_eval.rs` and mask evaluation code. Trace model setup, segment, refine, track and cancellation separately. The presence of native inference does not prove all rotoscope operations use it.

**Confirmed active browser path.** `E/panels/rotoscope/rotoscope-panel.tsx::autoMaskAll` constructs `RotoscopeEngineClient` from `rotoscope/browser/worker-client.ts`. Its worker loads `engine/mediapipe-engine.ts`, which creates a MediaPipe ImageSegmenter using WASM assets and a model. Frame capture in `rotoscope/browser/frame-capture.ts` creates ImageBitmaps. Chunk scheduling, revision handling and matte persistence live in `rotoscope/browser/` and `rotoscope/bridge/`. `rotoscope/integration.ts` attaches matte references to clips so the native renderer can consume them. The panel also supports corrections and immutable revisions. This is D/C for inference, with G for existing stored mattes and J for model parity.

**Migration gate.** First map the exact auto-mask model, input geometry, output alpha, frame cadence and chunk boundary behavior against native segmentation and tracking. Native must expose a cancellable job with progress, revision-aware persistence and correction/undo semantics. Validate old matte sets, brush edits, seek and export. Compare quality on hair, motion, occlusion and non-person subjects. Only after parity should the worker client, worker, MediaPipe engine, compatibility probe, frame provider and their assets be retired. Shared matte storage and revision code may still be needed.

## Workstream G — Keyframes, animation and transitions

**Keyframes.** `E/panels/keyframe-panel.tsx` discovers animated properties through `store/use-keyframe-store.ts` and draws lanes and selected-key details. `keyframe-editor-strip.tsx` and `components/keyframe-timeline-lane.tsx` support selection, drag and snapping. `engine/keyframe-engine/part_01.ts` implements segment progress, interpolation and typed sampling. `part_02.ts` includes editing, snapping and source-time integration. `curves/bezier-core.ts` and `curves/easing-wasm.ts` use the embedded `easing.wasm.generated.ts` solver. The WASM is generated from `rust/export/crates/curves/` via `apps/editor-ui/scripts/build-easing-wasm.mjs`. This is a browser execution dependency even though its source is Rust.

The keyframe store and curve staging controls send track edits through the native command route. `C/reducer/keyframes.rs` and `reduce.rs` own committed mutations. `V/keyframe_eval.rs` and `animation_eval.rs` resolve values for rendering. The frontend sampling code drives control values and curve previews and may support editing operations. It duplicates mathematical responsibility with native evaluation, class C. Retain it until a specific caller has a native value/curve contract or an explicit UI-only approximation. Do not put a blocking native round trip on every pointer event.

**Transitions.** `E/panels/transition-panel.tsx` and `adopted-transition-panel.tsx` expose parameter controls. `data/video-transitions/` and `data/adopted-transitions/` define catalog metadata. `transitions/params.ts` supplies control values and `timeline/use-transition-resize.ts` handles drag interaction. `transitions/easing.ts::applyTransitionEasing` is called by `apps/editor-ui/src/lib/animation/core/easing.ts`. `V/transition_eval.rs` evaluates native transitions and easing; `C/reducer/transitions.rs` and `transition_retarget.rs` manage committed placement and retargeting. Catalog IDs and parameter defaults must match across languages. Check the actual preview and export paths for each transition family.

**Migration gate.** Preserve time units, clip/source time mapping, reverse and speed changes, hold/discrete values, typed values, tangent handles, extrapolation and epsilon behavior. Compare golden samples at segment boundaries and midpoints. Existing pointers include `apps/editor-ui/tests/keyframe-segment-golden.test.ts`, `keyframe-typed-roundtrip.test.ts`, `transition-easing-parity.test.ts` and `native-keyframe-track-batch.test.ts`. Rust reducer tests live under `C/reducer/tests/`. A shared Rust solver can reduce drift, but a UI graph still needs local interaction feedback.

## Workstream H — Shared state, workers and background infrastructure

| Responsibility | Evidence and execution | Classification |
| --- | --- | --- |
| Project mutation | `E/engine/engine-core/store.ts` and `presentation.ts` retain projection and presentation. `engine/engine-core/reducer.ts` is removed in this working tree. Native content routing remains in `bridge/native-content-driver.ts`. | B/E, direct writes J |
| Command transport | `bridge/dispatch-facade.ts` snapshots and tracks edits. `native-content-driver.ts::classifyEditorCommand` assigns priority and coalescing. `T/commands/dispatch.rs` applies native changes. | E/F/B |
| Projection and history | `bridge/native-authority-hydrate.ts`, `native-authority.ts` and `native-history-actions.ts` reconcile committed state and history. | E/B |
| Worker inference | `rotoscope/browser/worker-client.ts` → `rotoscope.worker.ts` → `engine/mediapipe-engine.ts`. Active auto-mask path. | D/C, G for compatibility |
| Curve WASM | `curves/easing.wasm.generated.ts` and `bezier-core.ts` are imported by the curve/easing layer. | C/F |
| Native frame analysis | `panels/video-scopes/compute-scopes.ts::fetchNativeScopes` requests compact scope arrays. Browser capture remains off shell. | B/E/G |
| Browser audio decoding | `timeline/items/audio-waveform.tsx::loadAudioData` and `timeline/audio-data-loader.ts` use `getAudioData`. Audio Lab creates its own AudioContext. | G/D |
| Legacy media migration | `bridge/native-migration.ts` dynamically loaded from `editor.tsx` reads OPFS and commits native paths. | G |
| Blob ingestion | `bridge/native-ingest.ts` sends encoded chunks to native ingest endpoints. | D/G |
| Frame capture | `ai/runtime/frame-capture.ts` and `preview-readback/` support explicit capture consumers. Native program rendering is separate. | J/G |
| Timers and subscriptions | Scope playback timer, waveform caches, audio taps and store listeners have bounded or gated behavior in inspected paths. Measure subscription fan-out and timer lifetimes. | E/F/J |

Native rendering and preview are separate from DOM drawing. UI canvases for graphs, waveforms, text measurements and pointer overlays should not be counted as a second video renderer. The browser fallback and capture paths can still allocate or copy pixels. Establish whether each is invoked in a desktop session before attributing CPU to it.

## Responsibility matrix

| Domain | React/TypeScript today | Rust today | Consolidation decision |
| --- | --- | --- | --- |
| Effects | Metadata, parameter patches, reorder intent, live controls | Persisted stack, evaluation and rendering | Keep UI. Reconcile adjustment representations and verify effect coverage |
| Text | Editing, font loading, per-word controls, layout measurements | Typography evaluation and rendering | Keep input and measurements until font parity exists |
| Captions | Import parsing, timing planning, word widths | Generation and regrouping, committed state | Move domain planning only with fixture parity |
| Media | Bin UI, blob ingestion, legacy OPFS migration | Probe, import, media resolution and decode | Preserve migration; evaluate binary ingestion |
| Audio | Controls, graph drawing, Lab audition, fallback waveform decode | Transport, DSP, analysis, bake, peak extraction | Native audition is the first audio gap |
| Color | Curve and wheel interactions, parameter staging | Grading and GPU/CPU render paths | Validate color-space and parameter parity |
| Scopes | Native response painting, browser pixel computation | Native frame analysis | Desktop consolidated for computation, browser branch retained |
| Masks | Prompt and shape editing, browser rotoscope inference | Mask inference, tracking and compositing | Migrate full rotoscope workflow before worker removal |
| Animation | Sampling, curve editing, snapping | Keyframe storage and render evaluation | Compare math and migrate authoritative evaluation |
| Transitions | Catalog, placement interaction, easing | Placement mutations and rendering | Verify catalog and easing agreement |
| History | UI projection and gesture batching | Native undo/redo and batch application | Route all persisted writes through native |
| Export | Settings, progress, cancellation | Native render, encode and mux | Preserve shared project semantics |

## Duplicate execution inventory

| Finding | Evidence level | Scope |
| --- | --- | --- |
| Keyframe easing and interpolation | Confirmed overlapping math | TS segment sampling and Rust render evaluation. Actual parity needs fixtures |
| Transition easing | Confirmed overlapping math | TS helper and native transition evaluation. UI callers can be legitimate |
| Rotoscope inference | Confirmed parallel capabilities | Active MediaPipe worker and native mask inference. Models and full workflow equivalence unverified |
| Scope computation | Confirmed alternate execution | Browser pixel loop and native computation. Desktop branch selects native |
| Waveform extraction | Confirmed alternate execution | Browser audio decode and native peaks. Native path requires a native source |
| Audio audition | Confirmed separate browser path | Audio Lab AudioContext and native transport exist, with different responsibilities |
| Caption layout and grouping | Partial overlap | Native regroup consumes browser measurements. Import timing is still planned in TS |
| Adjustment/effect state | Suspected duplication | `engine/adjustment-effects.ts` maps representations. Not evidence of two active renderers |
| Legacy animation styles | Unverified | `player/animated/css-keyframes/` and `panels/utils/animation-preview-style.ts` need caller tracing before removal |
| Browser media extraction | Unverified | `utils/media-extraction.ts` contains AudioContext paths. Confirm invocation and source support |

## Browser computation and background inventory

- **Pixel work** — scope fallback in `panels/video-scopes/compute-scopes.ts::computeScopes`, readback capture, AI frame capture, rotoscope frame capture and image bitmaps. Desktop scopes bypass the fallback. Capture is legitimate for explicit analysis, but its frequency and byte size need measurement.
- **Audio work** — `AudioLabPanel.tsx` analyser and float arrays, `utils/media-extraction.ts` decoding, `timeline/items/audio-waveform.tsx` fallback and tile computation. Native peak envelopes still require UI drawing.
- **Geometry** — crop and mask overlays, timeline hit testing, curve handles, text placement and keyframe snapping. Keep interaction geometry local. Compare committed geometry and time transforms with native code before moving calculation.
- **Text measurement** — `caption-words.tsx` measures font widths for native grouping. UI font loading and composition remain needed. Native font parity is a prerequisite for removing the committed-layout dependency.
- **Serialization** — `native-ingest.ts` Base64 chunks, `rotoscope/bridge/matte-plan.ts` matte staging and `preview-readback/` capture paths can carry large payloads. Check actual desktop branches and payload sizes. Do not conflate these with native continuous video presentation.
- **Workers** — the rotoscope worker is active. The static source scan found one direct `new Worker` site and one generated WASM module. This does not cover workers loaded by dependencies or dynamic runtime URLs.
- **Polling** — scope updates coalesce in-flight requests and stop continuous capture when paused. Inspect audio tap cadence, transport subscriptions and long-running jobs with panels hidden. A timer found in source is not proof it runs continuously.


## Dependency and bundle contribution

Measured on the current checkout with a TypeScript syntax-tree import graph rooted at app pages and layouts, including literal dynamic imports. These counts are source references, not bytes shipped or executed.

| Measure | Observed |
| --- | ---: |
| TypeScript/JavaScript source files scanned under editor UI src | 938 |
| Statically reachable files | 866 |
| Total scanned source bytes | 7,426,784 |
| Direct worker construction sites matching the scan | 1 |
| Generated WASM source files matching the scan | 1 |
| Files matching AudioContext creation | 2 |
| Files matching canvas patterns | 31 |
| Files matching Base64 patterns | 6 |

| Package | Referencing source files | Reachable referencing files | Interpretation |
| --- | ---: | ---: | --- |
| react | 338 | 321 | Core UI |
| react-dom | 22 | 22 | Core UI |
| zustand | 8 | 8 | Frontend state, audit stores individually |
| @mediapipe/tasks-vision | 2 | 2 | Rotoscope inference and related worker code |
| @remotion/media-utils | 2 | 2 | Browser audio-data paths |
| lucide-react | 95 | 90 | UI icons |
| lodash | 4 | 2 | Check imported methods and remaining callers |

The existing `apps/editor-ui/.next/static/chunks` output contained 323 JavaScript chunks totaling 18,863,439 bytes, or 4,214,517 bytes when each chunk is gzipped independently. This is an existing build artifact and its correspondence to the current source tree was not established. It includes all routes and lazy chunks. It cannot identify the incremental cost of a package or predict resident memory. A worker URL can be outside the source graph, and type-only/mixed import handling has limitations.

For package attribution, produce a matching production build and inspect its module/chunk graph, including worker assets, WASM, model downloads and shared chunks. Compare the same build configuration before and after each migration. Record initial-load bytes, total emitted bytes and loaded bytes per workflow separately. Removal of MediaPipe from a workflow may eliminate its direct use, but package removal requires checking all remaining imports and assets. No byte or speed savings are claimed here.

## Missing or unverified native functionality

| Capability | Evidence and status | Requirement before removal |
| --- | --- | --- |
| Rotoscope auto-mask workflow | Native inference/tracking exists, but the active panel uses MediaPipe. Model parity and packaged weights are unverified | Cancellable native sequence job, progressive results, revisions, correction and export parity |
| Audio Lab audition | Native process/apply exists. Browser audition is separate | Native isolated audition transport, seeking, level taps and cancellation |
| Caption measurement and planning | Native regroup exists, but input widths come from browser and import planning remains in TS | Font/shaping parity and native import plan with equivalent timing |
| Keyframe UI evaluation | Both implementations exist | Nonblocking native sampling or a shared solver with typed values and consistent timing |
| Automatic proxies | Native media and cache infrastructure exist | Verify actual import-to-proxy-to-playback path, invalidation and export source selection |
| Speaker attribution | The examined generation DTO lacks speaker fields | Verify product requirements and native model output before promising diarization |
| Native preview interaction | Prior masking handoff reports missing Win32 child pointer routing | Verify current native surface input, coordinate transforms and overlays on desktop |

The latest `docs/MASKING_MATTE_LIFECYCLE_FOLLOWUP.md` reports compile and targeted contract checks, while leaving real inference and desktop interaction unqualified. `docs/MASKING_CONSOLIDATED_PASS_20261231.md` records model manifests and DirectML/CPU support. These are useful prior evidence, not a fresh runtime qualification. The native surface interaction issue is particularly important for preserving masking controls.

## Removal candidates and prerequisites

No product code is removed by this audit. The following are ordered migration candidates. Each deletion is conditional on the listed checks. A file being absent from the static graph is insufficient evidence.

### 1. Browser rotoscope inference — high architectural value, parity unverified

- Candidate files: `E/rotoscope/browser/worker-client.ts`, `rotoscope.worker.ts`, `engine/mediapipe-engine.ts`, `engine/compat.ts`, `frame-capture.ts`, `chunk-scheduler.ts` and related browser-only helpers. Inspect `index.ts` exports and `rotoscope/browser/engine/temporal.ts` callers before deleting helpers.
- Live caller: `E/panels/rotoscope/rotoscope-panel.tsx::autoMaskAll` creates `RotoscopeEngineClient`, initializes it and processes a range. The worker uses MediaPipe and WASM. The browser bridge can stage alpha data to native storage.
- Native counterpart: `T/commands/mask_intel.rs` and `rust/export/crates/mask-intel/`. Native selection and tracking operations exist, but exact auto-mask workflow and model quality parity are unverified.
- Migrate the panel’s job lifecycle, frame provider, progress, cancellation and correction flows to native operations. Keep existing matte revisions and read paths. Verify old projects and save/reopen, native preview/export and brush edits. Test motion and occlusions with actual packaged models. Only then remove unused worker assets and `@mediapipe/tasks-vision` if no other references remain.
- Benefit is one inference owner and fewer browser frame transfers. Measure peak process memory and job time on the same clips before making a performance claim.

### 2. Audio Lab browser audition — focused change, native session gap

- Candidate code: `E/panels/audio-lab/AudioLabPanel.tsx` AudioContext/analyser setup and animation-frame float-array sampling. Keep the component, settings and waveform UI.
- Current caller: the Lab audition controls. Native `T/commands/audio_lab.rs::octavius_audio_lab_process` and `octavius_audio_lab_apply` process and bake assets. Native transport and audio session taps provide related infrastructure, but an isolated equivalent audition session is unverified.
- Add only the missing native audition operations, then migrate the controls. Test A/B sound, seek, sample rate, channels, levels, cancellation and timeline transport isolation. Remove the AudioContext branch after parity. No new JS dependency is required to be removed by this change.
- Benefit is consolidated audio ownership. Measure audition CPU, memory and latency separately from playback.

### 3. Browser waveform decoding — compatibility gated

- Candidate code: `E/timeline/items/audio-waveform.tsx::loadAudioData`, its `WaveformLruCache` and loading map, plus `timeline/audio-data-loader.ts` and dependent browser tile code. Inspect `timeline/items/clip-spectrogram.tsx` and all remaining loader callers.
- Current route: native peaks when a native path and shell are available, browser `getAudioData` otherwise. Native equivalent is `bridge/native-waveform-client.ts` and `octavius_audio_waveform_peaks` / `octavius_audio_waveform_prepare`.
- Migrate supported desktop sources to native-owned paths and native peak/spectrogram commands. Preserve web mode or explicitly retire it. Test old blob projects, zoom, channel views, reverse, trims, missing media and cache invalidation. Remove `@remotion/media-utils` only after all callers and modes are covered.
- Benefit is bounded peak transfer for the migrated cases. UI tile caches remain useful.

### 4. Caption planning and measurement — high regression sensitivity

- Candidate code: `E/captions/caption-timeline.ts::resolveNonOverlappingRanges`, `caption-import-adapter.ts` timing synthesis and `control-item/common/caption-words.tsx` canvas measurement.
- Current callers include import adapter, caption utilities and regroup controls. `C/reducer/captions.rs::regroup` handles regroup mutation, but does not replace all import planning or supply browser font metrics.
- Provide native planning and measurement only after font and timing contracts are explicit. Compare SRT/VTT, word confidence, speaker boundaries, per-word styling, keyframes and transitions. Retain parsing and presentation where appropriate. Do not delete `caption-words-edit.ts` merely because it contains planning.
- Benefit is a single authoritative timing policy. No current performance saving has been measured.

### 5. Keyframe and transition math — compare before replacement

- Candidate code: `E/engine/keyframe-engine/part_01.ts::segmentProgress`, `sampleKeyValue`, `sampleKeyframeTrack`, `part_02.ts::computeSourceTimeAtFrame` and `integrateUpTo`, plus `transitions/easing.ts::applyTransitionEasing` and `curves/easing.wasm.generated.ts`.
- Callers include `store/use-keyframe-store.ts`, controls and curve editors, and `apps/editor-ui/src/lib/animation/core/easing.ts`. Native counterparts include `V/keyframe_eval.rs`, `V/animation_eval.rs`, `V/transition_eval.rs` and `rust/export/crates/curves/`.
- Separate editing utilities from value evaluation. Compare typed interpolation, handles, discrete values, time mapping and reverse playback. A shared WASM solver may remain useful for interactive curves. Do not remove snapping, selection or drag behavior. Remove generated WASM only after its last caller migrates.
- Benefit is less semantic drift. Verify keyframe and transition golden fixtures and preview/export output.

### 6. Legacy paths — retain pending evidence

- `E/bridge/native-migration.ts::migrateLegacyMediaToNativeStorage` and `media/storage/opfs-media-store.ts` are live at boot for old media. Keep until supported project migration is proven complete.
- `E/panels/video-scopes/compute-scopes.ts::captureFrameForScopes` and `computeScopes` are used off shell. Keep while browser mode is supported. Desktop uses `fetchNativeScopes`.
- `E/utils/media-extraction.ts` contains browser AudioContext code. Reachability and source coverage require verification before removal. Test each caller independently.
- `E/rotoscope/bridge/matte-stage-client.ts` supports Base64 staging for browser-owned mattes. Native-owned sets bypass staging. Keep legacy matte read and migration support until parity is demonstrated.
- `E/engine/adjustment-effects.ts` maps adjustment representations. Audit all writers and saved projects before canonicalizing. Its existence alone does not establish duplicate rendering.
- `E/player/animated/css-keyframes/` and `panels/utils/animation-preview-style.ts` are unverified legacy candidates. Trace dynamic callers, gallery previews and tests before deletion.


## IPC and event map

The bridge `E/bridge/native-event-bridge.ts` uses Tauri-injected invocation and event callbacks. `native-invoke.ts` supplies timeouts and scheduling. Outside the shell, calls can return null. Event subscriptions are push based and require cleanup. Several analysis surfaces also poll explicitly. Commands below are entry points, not a complete list of every registered Tauri command.

| Consumer | Commands or events | Boundary |
| --- | --- | --- |
| Project edits | `octavius_dispatch`, `octavius_dispatch_batch_fenced`, `octavius_transaction_status`, `octavius_project_envelope`, edit-scope and batch commands | Native acceptance, revision fence and reconciliation |
| Project projection | `octavius://project-changed` | Changed entities and revision trigger projection refresh |
| Playback | `octavius://playback-anchor`, `octavius://playback-tick`, `octavius://playback-ended` | Native clock to UI playhead and transport |
| Preview | `octavius://preview-surface-state`, `octavius://preview-render-status` | Surface lifecycle and render/cache job status |
| Mask editing | `octavius_mask_segment_frame`, `octavius_mask_store_selection_matte`, `octavius_track_mask`, `octavius://mask-track-progress` | Native inference, matte publication and tracking |
| Native mask pointer | `octavius://preview-mask-pointer` | Native child pointer events carry session, phase, parent-client coordinates and modifiers |
| Captions | `octavius_captions_generate`, `octavius_captions_cancel_generate`, model probe/status/download/import | `octavius://captions-progress` and `octavius://captions-model-event` |
| Media | `octavius_pick_media`, `octavius_probe_media`, `octavius_import_media`, `octavius_ingest_blob_*` | Native file selection/import or chunked blob staging |
| Audio | `octavius_audio_session_create`, play/pause/seek, session/track taps, parameter updates | Native transport and analysis, live controls plus committed edits |
| Audio Lab | `octavius_audio_lab_process`, `octavius_audio_lab_apply` | Native processing and baked asset application |
| Waveforms | `octavius_audio_waveform_peaks`, `octavius_audio_waveform_prepare` | Peak envelopes rather than full decoded PCM |
| Scopes | `octavius_compute_scopes` | Frame identity and computed scope arrays |
| Legacy mattes | `octavius_matte_stage_begin`, `append`, `finish`, `abort` | Base64 staging for browser-owned mattes |

The native pointer implementation now exists in `T/preview_surface/interaction.rs`. Earlier handoff notes describe a missing handler. The current code emits pointer events for an active session. Its presence does not establish correct UI mapping or actual interaction on a desktop device. Verify the listener, coordinate conversion, capture cancellation and overlay lifecycle on Windows.

## Implementation order

### Phase 0 — Establish a comparable baseline

1. Record the exact commit, working tree, build mode, hardware, GPU driver, media and project revision. Capture cold and warm runs separately.
2. Measure time to first audio and video, seek-to-present latency, frame pacing, dropped frames and audio underruns. Record process CPU and private memory for host, WebView renderer/GPU and FFmpeg. Use elapsed time and CPU-seconds separately.
3. Record IPC command latency, bytes, queue depth, render/readback time, active subscriptions and long tasks. Measure playback with panels closed and with scopes, Lab and rotoscope open.
4. The supplied charts show variable FFmpeg time to first PCM and post-open CPU wait. They are small samples and do not establish a single root cause. Investigate scheduling and parallel startup using a Windows CPU trace with thread stacks. Do not infer that swapping Chromium shells or using command flags will fix it.

### Phase 1 — Independent workstreams

- **F, native rotoscope** — define job ownership, progressive results, cancellation and revision persistence. Qualify models and the native surface. Replace panel inference only after end-to-end comparison.
- **D, audio audition** — expose or reuse an isolated native audition session. Keep timeline playback independent. Remove browser audio processing after A/B tests.
- **C, media** — verify native paths for desktop imports, proxy selection and waveform requests. Retire desktop fallback only for sources proven covered.
- **H, transport instrumentation** — inspect queue pressure, large payloads and hidden-panel work. Optimize demonstrated hotspots without changing project semantics.

### Phase 2 — Shared semantics

- **B, captions** — establish native font and timing fixtures, then move committed import/grouping policy. Keep UI text input and measurement where needed for editing.
- **G, animation** — compare typed keyframe and transition samples. Migrate authoritative evaluation while retaining local gesture feedback and curve drawing.
- **A and E, effects and grading** — verify catalog IDs, defaults, order, parameter ranges and preview/export equivalence. Consolidate adjustment state only after old project compatibility is covered.

### Phase 3 — Remove proven obsolete code

For each candidate, remove the migrated caller first, check static and dynamic references, run focused tests and verify packaged assets. Remove a dependency only after checking the entire workspace and lockfile impact. Keep rollback changes separate. Avoid introducing another generic abstraction unless a concrete shared contract requires it.

## Feature preservation and focused verification

| Area | Required checks |
| --- | --- |
| Effects and color | Ordered stacks, enable/disable, nested parameters, adjustment compatibility, animated values, preview/export color agreement |
| Text and captions | Unicode, RTL, font fallback, per-word styles, SRT/VTT timing, speaker metadata, regroup with locks, transitions and keyframes, undo and reopen |
| Media | Native and legacy imports, relink, missing files, multistream and VFR, proxy switch, full-resolution export |
| Audio | A/V sync, seek, reverse, channel layouts, automation, A/B audition, underruns, bake and undo |
| Masks | Seed selection, tracking, correction, cancel, version references, saved projects, native pointer capture, preview/export alpha |
| Animation | Typed values, hold, tangent handles, segment edges, retiming, reverse, transition IDs and defaults |
| Shared state | Rejected commands, stale revisions, coalescing, undo/redo, project switches during jobs, hidden-panel cleanup |

Run only relevant tests for each change. Existing coverage includes `apps/editor-ui/tests/native-effect-contract.test.ts`, `native-captions-contract.test.ts`, `native-mask-segment-contract.test.ts`, `native-mask-tracking-payload.test.ts`, `native-audio-lab-contract.test.ts`, `native-audio-waveform-peaks-contract.test.ts`, `keyframe-segment-golden.test.ts` and `transition-easing-parity.test.ts`. Inspect their assertions before interpreting results. Contract tests and compile checks do not replace physical playback or model qualification.

## Target architecture

~~~text
React / TypeScript
  panels, timeline, inspector, gestures, text entry
  local interaction state and read-only native projections
        |
        | commands, bounded parameter updates, job requests
        v
Tauri bridge and native command ownership
  revision fences, batching, cancellation, events
        |
        v
Rust editor engine
  project state and history
  media and asset management
  effects, animation, captions, masks and audio
  native evaluation and render graph
        |
        +--> native preview surface and playback
        +--> native analysis results and progress events
        +--> export renderer, encoder and muxer
~~~

The UI remains fully interactive in React. The destination is a single authoritative project and processing engine. Use compact results for graphs and meters, native surfaces for continuous video, and explicit bounded capture only for tools that need pixels. Establish native parity before removing compatibility implementations. The audit identifies opportunities, with runtime cost and model parity still requiring measurement.


## Additional execution findings

- Single-frame rotoscope also constructs `MediaPipeSegmentationEngine` directly in `E/panels/rotoscope/rotoscope-panel.tsx::autoMaskFrame`. Migrating only the range worker would leave this browser inference path active. The panel probes MediaPipe on open and renders its edit preview through a canvas using captured frame and matte data. Include these paths in the native migration.
- `apps/editor-ui/src/store/upload-store.ts` places video first, then creates the audio companion in the background. For a registered native asset it references the original media directly. For another native path it attempts `octavius_extract_audio`. If no native asset is obtained it calls `extractAudioOnly` in `E/utils/media-extraction.ts`, which can fetch and decode the whole source and encode a WAV. `E/drag/pointer-media-drag.ts::begin` prewarms only off shell. Desktop fallback can still be reached after native extraction failure. Record the failure reason and memory cost before deciding whether to fail closed or preserve fallback.
- `E/export-workspace/export-client.ts` uses `octavius_export_capabilities`, `octavius_export_status`, `octavius_export_start` and `octavius_export_cancel`. Its explicit `octavius_render_frame` preview returns Base64 PNG. That is a separate export-workspace preview path. The continuous program monitor uses the native surface. Check request frequency and cancellation in `E/export-workspace/use-export-workspace.ts` before treating PNG transfer as a playback bottleneck.
- Native mask interaction has a concrete UI adapter in `E/player/native-mask-interaction.tsx`. It listens for the native pointer event and maps it into editor interactions. The native child captures and releases the pointer in `T/preview_surface/interaction.rs`. Both sides require a Windows interaction test.

### Low-risk investigation candidates

`E/utils/media-extraction.ts::extractVideoOnly` has no direct source caller in the inspected editor UI search. It is an H candidate, subject to checking tests, external imports, dynamic entry points and build exports. Do not remove the file. `extractAudioOnly` and `prewarmSplit` have live callers. If the video-only export is confirmed unused, remove just that function and its exclusive helpers, then run focused media tests.

`E/rotoscope/browser/engine/temporal.ts`, `revision-chain.ts`, `mask-ops.ts` and `composite.ts` are shared or potentially shared helpers. Their presence in the browser folder does not establish that they can be deleted with the worker. Trace imports from matte persistence, preview and correction first.

### Measurement checklist for the first implementation pass

| Change | Before and after evidence |
| --- | --- |
| Native rotoscope | Same source and model settings, inference wall time, peak host/WebView memory, transfer bytes, alpha comparison and cancellation latency |
| Native Lab audition | First audible sample, seek latency, audio underruns, peak memory, A/B level and transport independence |
| Native media fallback reduction | Import and audio-companion readiness, peak memory, native failure handling, old project behavior |
| Scopes | Request rate, payload bytes, GPU readback wait, host CPU and UI paint time with the panel open and closed |
| Animation | Golden sample error at boundaries and midpoints, interaction latency, preview/export agreement |

These measurements are proposed. No gains are asserted from source inspection alone.


## Preview transport and the supplied performance proposal

The current desktop program surface is controlled by native activation status in `E/player/native-preview-surface-host.ts` and positioned by `E/scene/native-preview-surface.tsx`. `E/scene/scene.tsx` mounts mask interaction according to that status. Native surface activation and occlusion are important when measuring the program monitor.

The source monitor separately mounts `E/player/webgpu-preview-canvas.tsx` from `E/panels/source-monitor/SourceMonitor.tsx`. It attaches `octavius_source_attach_stream` and uploads native RGBA frames through `preview-blit-renderers.ts` using WebGPU or WebGL2. Its latest-wins mailbox bounds pending presentation. This still moves pixel data through the WebView and GPU upload path. Do not infer zero-copy from native decoding. The same canvas module also contains a program-stream attachment path. Verify whether that path is mounted in the configuration being profiled before attributing program-monitor traffic to it.

The supplied proposal is partly implemented for native rendering and UI gesture staging. For one 1920×1080 RGBA8 frame, 25 full-frame transfers per second carry 207.36 MB/s of pixel payload. RGBA with 16 bits per channel carries 414.72 MB/s. A 960×540 RGBA8 stream carries 51.84 MB/s. These are decimal payload rates for one transfer per frame. They exclude read/write memory traffic, copies, alignment and synchronization. The actual source monitor and program paths must be measured separately.

The program preview already computes a bounded delivery resolution using quality caps, device pixel ratio and zoom in `scene/native-preview-surface.tsx`. Check actual delivered dimensions and the source monitor independently. A native child surface avoids the WebView upload for its own presentation, but requires correct window geometry, input and occlusion handling. Native surface activation does not prove that every tool or secondary monitor avoids readback.

The proposed WebView2 SharedBuffer path is not established by the current Tauri host integration. A shared CPU buffer alone cannot guarantee zero-copy GPU upload or zero allocation. A binary socket still crosses a transport boundary and requires lifetime and backpressure management. Check host API support and measure before adding either. The proposed flags do not establish a performance fix. Disabling SmartScreen weakens protection, disabling timer throttling can increase background work, and a smaller V8 heap can increase collection pressure. Keep default security settings and profile before changing supported flags.

For the reported audio delay, trace the first PCM request from source open through decoder startup, scheduling, buffering and device output. The charts contain a few fresh-process observations and aggregate CPU activity. They cannot establish that frame copying caused the audio wait. Capture thread-level CPU and wait stacks with simultaneous native and WebView timings. Compare cold and warm starts and a native-surface versus source-monitor session.

