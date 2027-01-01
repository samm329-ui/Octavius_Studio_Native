# Octavius Studio Native

Octavius Studio is a desktop nonlinear editor with a React/Next.js interface, a Tauri host and Rust editing, playback and export libraries. The Windows Program Monitor presents through a native GPU surface. The WebView owns the editor interface and sends control messages to the host.

## Studio gallery

### Studio features

<table>
  <tr>
    <td align="center" width="16%">
      <a href="docs/assets/readme/welcome.png"><img src="docs/assets/readme/welcome.png" alt="Welcome to Octavius Studio" width="120"></a><br>
      <strong>Welcome</strong>
    </td>
    <td align="center" width="16%">
      <a href="docs/assets/readme/studio-overview.png"><img src="docs/assets/readme/studio-overview.png" alt="Octavius Studio feature overview" width="120"></a><br>
      <strong>Studio overview</strong>
    </td>
    <td align="center" width="16%">
      <a href="docs/assets/readme/professional-editor.png"><img src="docs/assets/readme/professional-editor.png" alt="Professional video editor" width="120"></a><br>
      <strong>Professional editor</strong>
    </td>
    <td align="center" width="16%">
      <a href="docs/assets/readme/version-controlled-timeline.png"><img src="docs/assets/readme/version-controlled-timeline.png" alt="Version-controlled timeline and rollback" width="120"></a><br>
      <strong>Version-controlled timeline</strong>
    </td>
    <td align="center" width="16%">
      <a href="docs/assets/readme/intelligent-clipping.png"><img src="docs/assets/readme/intelligent-clipping.png" alt="Intelligent clipping workflow" width="120"></a><br>
      <strong>Intelligent clipping</strong>
    </td>
    <td align="center" width="16%">
      <a href="docs/assets/readme/intelligent-editing-tools.png"><img src="docs/assets/readme/intelligent-editing-tools.png" alt="Captions, speaker diarization, power-word detection and masking" width="120"></a><br>
      <strong>Intelligent editing tools</strong>
    </td>
  </tr>
</table>

### Desktop screenshots

#### Agent X and browser

<p align="center">
  <a href="docs/assets/readme/agent-browser.jpg"><img src="docs/assets/readme/agent-browser.jpg" alt="Agent X browsing for media in the desktop editor" width="850"></a>
</p>

#### Timeline, captions and effect controls

<p align="center">
  <a href="docs/assets/readme/timeline-and-effects.jpg"><img src="docs/assets/readme/timeline-and-effects.jpg" alt="Desktop timeline with captions, keyframe curves and effect controls" width="850"></a>
</p>

## Contents


- [Studio gallery](#studio-gallery)
- [System architecture](#system-architecture)
- [Repository and ownership](#repository-and-ownership)
- [Project state and IPC](#project-state-and-ipc)
- [Preview and presentation](#preview-and-presentation)
- [Audio](#audio)
- [Media and source monitor](#media-and-source-monitor)
- [Effects, transitions, text and animation](#effects-transitions-text-and-animation)
- [Masking and rotoscoping](#masking-and-rotoscoping)
- [Export and interchange](#export-and-interchange)
- [Captions and clipping](#captions-and-clipping)
- [Agent X, AI and browser](#agent-x-ai-and-browser)
- [Version history and recovery](#version-history-and-recovery)
- [Diagnostics and qualification](#diagnostics-and-qualification)
- [Development and verification](#development-and-verification)
- [Documentation map](#documentation-map)
- [Event reference](#event-reference)
- [Frontend API reference](#frontend-api-reference)
- [Registered Tauri command reference](#registered-tauri-command-reference)

This describes the working tree inspected on 2026-12-31. Source registrations and code paths establish implementation, not successful playback on every device. Local changes may differ from the last commit. The command index is derived from the production registration macro in [app.rs](apps/desktop/src-tauri/src/app.rs). Test builds can substitute commands through `cfg` attributes.

## System architecture

```mermaid
flowchart TB
  subgraph Web["apps/editor-ui · React / Next.js in WebView2"]
    UI["Panels, timeline, monitors, inspector"]
    TS["EngineStore · optimistic projection and selectors"]
    Bridge["Typed clients, command mailbox, event adapter"]
    Agent["Agent X · tools and planning"]
    UI --> TS --> Bridge
    Agent --> Bridge
  end
  subgraph Host["apps/desktop/src-tauri · Tauri host"]
    IPC["Registered commands and channels"]
    State["AppState · project, transport, sessions, jobs"]
    Clock["Playback clock and audio readiness"]
    Render["Preview workers and delivery ring"]
    Surface["Win32 child surface / GPU swapchain"]
    IPC --> State
    State --> Clock --> Render --> Surface
  end
  subgraph Engine["rust/engine · editing libraries"]
    Store["octavius-app · Store and history"]
    Core["octavius-core · project and commands"]
    Playback["octavius-playback · scene and audio sessions"]
    Format["octavius-format / vcs · persistence and history"]
    Store --> Core
    Store --> Format
    Playback --> Core
  end
  subgraph RenderLib["rust/export · shared rendering and media libraries"]
    Decode["ner-decoder · video and audio providers"]
    Eval["ner-evaluation · time, effects, masks"]
    GPU["ner-renderer / gpu · CPU and GPU composition"]
    Encode["ner-encoder / muxer · offline output"]
    Decode --> GPU
    Eval --> GPU --> Encode
  end
  Bridge -->|Tauri invoke| IPC
  State --> Store
  State --> Playback
  Playback --> Eval
  Render --> Decode
  Render --> GPU
  State -->|project, status and progress events| Bridge
  Surface --> Desktop["Windows desktop compositor"]
  Playback --> Audio["CPAL device callback / OS audio endpoint"]
  State --> Export["Export job worker"]
  Export --> Eval
  Export --> Encode
  State --> Browser["Embedded browser host / WebView2"]
  State --> Providers["AI gateway / external providers"]
```

Arrows represent logical control or data dependencies. Workers, queues, locks and asynchronous commands can overlap. Program video is presented by the native surface when active. The UI still supplies layout, controls and editor geometry. Audio samples, GPU textures and project JSON have different ownership and lifetimes.

## Repository and ownership

| Location | Responsibility |
|---|---|
| [apps/editor-ui](apps/editor-ui) | React editor, timeline and panels, local projection, typed native clients, agent tools and interaction state. |
| [apps/desktop/src-tauri](apps/desktop/src-tauri) | Tauri lifecycle, command registration, native window and surface, playback orchestration, filesystem and network boundaries. |
| [rust/engine](rust/engine) | Project model, reducer and undo, persistence, VCS, playback and audio sessions, media, captions, clipping and DSP integration. |
| [rust/export](rust/export) | Shared protocol, snapshots, evaluation, rendering, GPU, decoding, masks, audio, encoding, muxing and offline runtime. Preview consumes selected read/render crates. |
| [rust/vendor/cpal](rust/vendor/cpal) | Patched CPAL dependency shared by the Rust workspaces. |
| [connector](connector) | TypeScript NLE interchange classification, XML, SRT and manifest generation. |
| [specs](specs), [verify](verify), [tools](tools), [scripts](scripts) | Schemas and fixtures, contract gates, audit utilities and development scripts. |
| [packaging](packaging), [.github](.github) | Installer and CI configuration. |
| [docs](docs) | Architecture atlases, qualification records, plans and historical evidence. |

The engine workspace lists 15 members in its [manifest](rust/engine/Cargo.toml). The export workspace lists 20 members including its `tests` member in its [manifest](rust/export/Cargo.toml). The desktop shell is a separate Cargo package. Workspace membership does not imply that every crate runs during playback.

### Native libraries

| Engine crate | Role |
|---|---|
| `octavius-core` | Project types, time, commands, validation and selectors. |
| `octavius-app` | Store, dispatch, history, editing operations and export job state. |
| `octavius-format`, `octavius-vcs` | Project encoding, atomic persistence, version graph, merge and recovery. |
| `octavius-playback` | Transport helpers, scene evaluation, audio session, PCM ring and device adaptation. |
| `octavius-media`, `octavius-preview-cache` | Media identity and indexing, preview render cache contracts. |
| `craft-media`, `craft-audio`, `craft-xml` | Media and interchange primitives. |
| `soundcraft-dsp`, `rnnoise`, `octavius-audio-lab-core` | DSP and audio cleanup integration. |
| `octavius-captions`, `octavius-clipping` | Native caption and clipping workflows. |

The export workspace contains `protocol`, `snapshot`, `evaluation`, `effects`, `color`, `curves`, `curves-wasm`, `render-graph`, `renderer`, `gpu`, `decoder`, `mask-intel`, `audio`, `encoder`, `muxer`, `preflight`, `forensic`, `mds`, `runtime` and `tests`. `bootstrap` is excluded from workspace membership. See each crate manifest for feature gates and dependencies.

## Project state and IPC

The desktop Rust `Store` owns committed project state and undo/redo. The TypeScript `EngineStore` applies an immediate local projection for interaction, then reconciles with native envelopes and revisions. Without Tauri, the local store supports development and tests. Native commands can decline or fail, so the bridge has explicit reconciliation paths.

```mermaid
sequenceDiagram
  participant U as Editor UI
  participant T as TypeScript store
  participant B as Dispatch facade and mailbox
  participant R as Rust Store
  participant P as Preview snapshot
  U->>T: Apply optimistic EditorCommand
  U->>B: Route command through native bridge
  B->>R: dispatch or fenced dispatch
  R-->>B: Applied, declined or error
  R-->>B: project-changed on content revision
  B->>T: Reconcile authoritative projection
  R->>P: Invalidate render-relevant state
```

The [dispatch facade](apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts), [native content driver](apps/editor-ui/src/features/editor/bridge/native-content-driver.ts), [mailbox](apps/editor-ui/src/features/editor/bridge/command-mailbox.ts) and [revision mirror](apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts) define the frontend path. [Native dispatch](apps/desktop/src-tauri/src/commands/dispatch.rs) validates wire commands, dispatches under the store lock and distinguishes content changes from transport mirrors. Fenced calls protect revision and project ownership. Gesture batches group history operations. Transport mirrors do not publish content-change events or invalidate render snapshots for every tick.

Tauri invokes carry command arguments and results. Tauri events carry notifications. Channels carry explicitly attached streams and require their own lifetime and acknowledgement handling. [The event adapter](apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts) unwraps event payloads and [the invoke adapter](apps/editor-ui/src/features/editor/bridge/native-invoke.ts) bounds ordinary calls. Rust argument names in the command index normally become camelCase at the JavaScript boundary. Injected `State`, app handles and windows are supplied by Tauri.

For example, the transport client invokes `octavius_playback_seek` with `timeMs` and an optional `origin`. Project edits should go through the dispatch facade so ordering and reconciliation remain intact. A direct invoke is useful for diagnostics and isolated native commands.

```ts
import { invokeNative, listenNativeEvent } from "./bridge/native-event-bridge";

const unsubscribe = listenNativeEvent("octavius://playback-tick", (transport) => {
  // Update a transport subscriber without rebuilding the project.
});
const transport = await invokeNative("octavius_playback_seek", {
  timeMs: 1000,
  origin: "example",
});
unsubscribe?.();
```

The example assumes an editor module located alongside `bridge/` and a running Tauri host. Off-shell invocation returns `null`. Real callers should retain the subscription for their component lifetime and handle rejected commands.

## Preview and presentation

```mermaid
flowchart LR
  UI["Transport / scrub / layout"] --> IPC["Playback, still and surface commands"]
  IPC --> Clock["Clock and desired frame identity"]
  Clock --> Live["Live render worker"]
  IPC --> Still["Scheduled still request"]
  Live --> Snap["Project snapshot and provider slots"]
  Still --> Snap
  Snap --> Decode["GStreamer video / image provider"]
  Decode --> Scene["Source time, scene evaluation and GPU composition"]
  Scene --> Ring["Bounded live delivery ring"]
  Ring --> Deliver["Identity and deadline checks"]
  Deliver --> Surface["Native swapchain present"]
  Scene -->|still gate| Surface
  Surface --> Display["Desktop compositor"]
  Surface -.-> Tap["Accepted frame inspection / readback"]
```

The [playback clock](apps/desktop/src-tauri/src/playback_clock.rs) publishes desired frame keys. [Preview workers](apps/desktop/src-tauri/src/preview_loop.rs), [snapshots](apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs), [scheduler](apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs), [ring](apps/desktop/src-tauri/src/preview_pipeline/ring.rs) and [delivery](apps/desktop/src-tauri/src/preview_loop/delivery.rs) separate frame requests from rendering and presentation. Project epochs, revisions, generations and cancellation prevent stale work from being accepted. Same-project snapshot rebuilding may temporarily retain an older snapshot under the applicable fences.

The [provider factory](apps/desktop/src-tauri/src/media_providers/slots.rs) selects GStreamer for Program Monitor video and image providers for still assets. Source-time mapping handles clip placement and supported retiming. Video can be held or dropped when a frame is unavailable or late. The native GPU presentation path checks device identity and surface state. A successful present return does not prove physical scanout. Legacy stream and readback commands remain registered for specific uses. The active Program Monitor does not stream each frame through WebView JSON or Base64.

The [surface host](apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts) reports bounds, clipping, occlusions and visibility. [Native surface code](apps/desktop/src-tauri/src/preview_surface) owns the child window and swapchain. Editor-only guides and mask geometry are separate from program pixels. Scopes and eyedropper requests can trigger readback of the accepted frame. [Preview render caching](apps/desktop/src-tauri/src/preview_render) is a separate job/cache service with quarter, half and full tiers, status and cancellation. A cache entry alone does not prove a particular live frame used it.

The [source monitor](apps/desktop/src-tauri/src/source_monitor.rs) has its own asset session, clock, stream and audition audio. Export inspection uses a private still context. Neither is the Program Monitor transport. Surface activation, device loss and visibility changes require desktop qualification.

## Audio

```mermaid
flowchart LR
  UI["Audio controls and transport"] --> IPC["Native audio session commands"]
  IPC --> Session["Program AudioSession and ownership token"]
  Session --> Prep["Preparation worker and source-time windows"]
  Prep --> Decode["Symphonia or FFmpeg audio provider"]
  Decode --> Mix["Clip / track DSP and mix worker"]
  Mix --> Ring["Bounded PCM ring"]
  Ring --> Callback["CPAL callback and device conversion"]
  Callback --> OS["OS audio endpoint"]
  Callback -.-> Clock["Consumed audio clock and stats"]
  Clock -.-> Session
```

[AudioSession](rust/engine/crates/octavius-playback/src/audio_session.rs) prepares clip PCM, mixes live-safe effects through persistent racks and uses rendered fallbacks for processing that needs whole clips. [Audio snapshot mapping](rust/engine/crates/octavius-playback/src/audio_export.rs) carries clip/track placement, trims, rate, stream selection, gain, pan and automation. [The audio provider](rust/export/crates/decoder/src/audio_provider.rs) selects supported decoding paths, with reusable FFmpeg processes and cancellation-aware reads when applicable. First PCM and a complete correctly positioned window are different milestones.

[Transport](apps/desktop/src-tauri/src/state/transport.rs) gates playback on destination readiness, parks audio when needed and retries preparation for the live position. Session ownership and transition tokens reject stale asynchronous work. [The PCM ring](rust/engine/crates/octavius-playback/src/pcm_ring.rs) and [device resampler](rust/engine/crates/octavius-playback/src/device_resampler.rs) serve the callback. Source audition has separate ownership and pauses competing program audio. Device output, seek recovery and physical A/V sync remain subject to hardware verification.

[Audio commands](apps/desktop/src-tauri/src/commands/audio.rs) cover sessions, parameters, stats, waveform and analysis. [Waveform storage](apps/desktop/src-tauri/src/commands/waveform_store.rs) caches compact peaks. [Explicit audio extraction](apps/desktop/src-tauri/src/commands/media.rs) produces a separate asset. Export uses an offline mix. These paths can decode independently. [Audio traces](rust/engine/crates/octavius-playback/src/audio_trace.rs) and [decoder stage traces](rust/export/crates/decoder/src/audio_stage_trace.rs) support investigation of readiness and acquisition latency.

## Media and source monitor

Import and relink commands probe media, register asset identity and resolve paths within project ownership. Browser blob ingestion has start, chunk, finish and abort operations. [Media commands](apps/desktop/src-tauri/src/commands/media.rs), [asset URL bridge](apps/editor-ui/src/features/editor/bridge/native-asset-url.ts) and [ingest client](apps/editor-ui/src/features/editor/bridge/native-ingest.ts) define these boundaries. Asset URLs are subject to Tauri scope and CSP. Missing files can leave a source monitor offline.

The source monitor opens one asset, maintains its own playback position and exposes seek, frame-step, status and stream operations through [source commands](apps/desktop/src-tauri/src/commands/source_monitor.rs) and [stream commands](apps/desktop/src-tauri/src/commands/source_stream.rs). Timeline insertion remains a project edit. Preview proxies, cached renders, original media and export source selection have separate contracts. Verify source identity and freshness when replacing media.

## Editor workspace

| Surface | Implementation and connection |
|---|---|
| Timeline | [Timeline](apps/editor-ui/src/features/editor/timeline) handles tracks, clips, playhead, selection, snapping and edit gestures through the command facade. The playhead uses direct updates and a local clock anchor to limit store churn. |
| Project and source | [Project panel](apps/editor-ui/src/features/editor/panels/project-panel.tsx) manages media and folders. [Source monitor panel](apps/editor-ui/src/features/editor/panels/source-monitor) controls the separate source session. |
| Program | [Scene](apps/editor-ui/src/features/editor/scene/scene.tsx) owns layout, zoom, guides, tool ownership and the native surface host. Some interactive tools still suppress native presentation pending qualification. |
| Effects and animation | [Effect controls](apps/editor-ui/src/features/editor/panels/effect-controls) and [effects tab](apps/editor-ui/src/features/editor/panels/effects-tab) edit effect instances. [Keyframe panel](apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx) and [transition panel](apps/editor-ui/src/features/editor/panels/transition-panel.tsx) edit timed values and placement. |
| Color and audio | [Color workspace](apps/editor-ui/src/features/editor/panels/color-workspace), [scopes](apps/editor-ui/src/features/editor/panels/video-scopes-panel), [audio workspace](apps/editor-ui/src/features/editor/panels/audio-workspace) and [Audio Lab](apps/editor-ui/src/features/editor/panels/audio-lab) connect controls to native evaluation, readback or audio services. |
| Captions and masks | [Subtitle panel](apps/editor-ui/src/features/editor/panels/subtitle-panel.tsx), [mask drawing context](apps/editor-ui/src/features/editor/panels/mask-drawing-context.tsx) and [rotoscope bridge](apps/editor-ui/src/features/editor/rotoscope) manage editable layers and matte references. |
| Export and agent | [Export workspace](apps/editor-ui/src/features/editor/export-workspace) builds output settings. [Agent tools](apps/editor-ui/src/features/editor/ai/tools) operate through the same command and service boundaries. |

The [store](apps/editor-ui/src/features/editor/engine/engine-core/store.ts) indexes subscriptions and supports a gated listener timing probe. [Local playhead interpolation](apps/editor-ui/src/features/editor/player/live-playhead.ts) and the [timeline playhead](apps/editor-ui/src/features/editor/timeline/playhead.tsx) avoid committing the entire React tree on each clock tick. The [audio contention review](docs/audio-system-atlas-d1a551a/WEBVIEW_AUDIO_CONTENTION_REVIEW_2026-12-30.md) records the limits of the existing CPU attribution.

## Effects, transitions, text and animation

The editor organizes effect definitions and controls under [data](apps/editor-ui/src/features/editor/data), [control-item](apps/editor-ui/src/features/editor/control-item) and [panels](apps/editor-ui/src/features/editor/panels). Clip effects, transitions, transforms, grading, text and keyframes are project data. The Rust evaluator resolves them at the requested time. The [evaluation crate](rust/export/crates/evaluation) supplies shared scene values to preview and export, while [GPU execution](rust/export/crates/gpu/src/executor) and the CPU renderer implement composition.

Transitions require valid overlap, source handles and resolved parameters. [Transition parameter conversion](apps/editor-ui/src/features/editor/transitions/params.ts) maps editor values to render uniforms. The native export checks supported transition kinds. Registration in a UI catalog alone does not prove a matching kernel or parity. [Curves](rust/export/crates/curves) and [curves-wasm](rust/export/crates/curves-wasm) provide easing and numeric evaluation contracts, with editor-side adapters under [curves](apps/editor-ui/src/features/editor/curves).

For an edit, the UI creates a command for an effect instance, transition or keyframe. The reducer updates the project projection and the native dispatch advances the content revision. Preview resolves the active clip and source time, samples animation and builds rendering passes. Export resolves the same project data at the output frame time. Supported transitions and effect implementations can differ across backends. Inspect [evaluation](rust/export/crates/evaluation/src/clip_eval) and [GPU shaders](rust/export/crates/gpu/src/shaders) when checking parity.

Text and caption layers share project timing and typography contracts. Font selection, shaping and layout feed render snapshots and the Rust renderer. Check [canonical text fixtures](specs/canonical-text-schema) and [renderer](rust/export/crates/renderer) for supported fields and reference behavior. Editor panels include project media, timeline, monitor, effect controls, transitions, keyframes, color/scopes, audio controls, captions, clipping, export and source control. UI-only guides and selection handles are excluded from program output.

## Masking and rotoscoping

```mermaid
flowchart LR
  UI["Inspector / toolbar / mask gestures"] --> Cmd["Validated project commands and history"]
  Native["Native child pointer capture"] -->|preview-mask-pointer| UI
  UI -->|overlay geometry and input session| Native
  Cmd --> Eval["Timed mask and path evaluation"]
  AI["Segmentation and tracking jobs"] --> Store["Versioned matte staging and storage"]
  Store --> Cmd
  Store --> Eval
  Eval --> GPU["Coverage and compositing"]
  GPU --> Preview["Native preview"]
  GPU --> Export["Offline export"]
```

Manual mask geometry, feather, expansion, opacity, inversion, combination and path keys travel through the project model. [Mask evaluation](rust/export/crates/evaluation/src/clip_eval/masks.rs) and [path animation](rust/export/crates/evaluation/src/clip_eval/mask_anim.rs) feed [mask-intel](rust/export/crates/mask-intel) and GPU compositing. The [native interaction bridge](apps/editor-ui/src/features/editor/player/native-mask-interaction.tsx) translates child-window pointer events back into editor handlers. [Win32 capture](apps/desktop/src-tauri/src/preview_surface/interaction.rs) owns capture and cancellation for an active session. Geometry is sent separately from video pixels.

[Mask commands](apps/desktop/src-tauri/src/commands/mask_intel.rs) support segmentation, stored selection mattes, refinement and tracking. Native-owned R8 mattes use versioned staging and project ownership checks. Browser-owned matte staging remains a separate compatibility path. Tracking keys preserve manual keys at collisions, and confidence is a heuristic score. Model manifests do not establish installed weights, successful inference or redistribution rights.

The December 31 work adds native pointer routing and a durable initial matte path. Physical interaction, save/reopen, temporal correction and resumed tracking, transformed coordinates, VFR/retiming and matched preview/export alpha still need qualification. See [the implementation plan](docs/MASKING_ROTO_IMPLEMENTATION_PLAN.md), [consolidated pass](docs/MASKING_CONSOLIDATED_PASS_20261231.md) and [matte lifecycle follow-up](docs/MASKING_MATTE_LIFECYCLE_FOLLOWUP.md).

## Export and interchange

```mermaid
flowchart LR
  Project["Project at submission"] --> Snap["Immutable export snapshot and configuration"]
  Snap --> Pre["Preflight and format validation"]
  Pre --> Eval["Evaluation and render graph"]
  Eval --> Render["CPU / GPU frame rendering"]
  Snap --> Audio["Offline audio mix"]
  Render --> Enc["Video encoder"]
  Audio --> AEnc["Audio encoding"]
  Enc --> Mux["Muxer and output file"]
  AEnc --> Mux
  Mux --> Status["Job status and completion events"]
```

[Export commands](apps/desktop/src-tauri/src/commands/export.rs) freeze the submitted project and validate format settings before background execution. Cancellation tokens and a watchdog manage job lifecycle. The [export runtime](rust/export/crates/runtime), [preflight](rust/export/crates/preflight), [render graph](rust/export/crates/render-graph), [GPU](rust/export/crates/gpu), [encoder](rust/export/crates/encoder) and [muxer](rust/export/crates/muxer) define the execution path. Capabilities depend on codec/container pairing, build features and installed backends. Use `octavius_export_capabilities` for the current host.

The [connector](connector/README.md) classifies objects for native translation, baking or manual handling and builds XMEML, SRT and a manifest for Premiere/Resolve workflows. The caller supplies media and baked outputs. A package generator does not by itself prove host import or relink success. The standalone export runtime also defines optional loopback HTTP routes, listed below. The desktop control path uses Tauri IPC.

## Captions and clipping

[Native captions](apps/desktop/src-tauri/src/commands/captions.rs) call [octavius-captions](rust/engine/crates/octavius-captions) for model management, transcription and caption layer generation. Heavy work runs off the UI thread, with per-job cancellation and progress events. Inference uses the native path and requires the appropriate local model assets. The former `power-word-detection` service described in the older README is not present at the repository root.

[Clipping commands](apps/desktop/src-tauri/src/commands/clipping.rs) and [worker](apps/desktop/src-tauri/src/commands/clipping_worker.rs) coordinate analysis, results, cancellation and import through [octavius-clipping](rust/engine/crates/octavius-clipping). Caption generation, clipping and timeline edits have separate job and project lifecycles.

## Agent X, AI and browser

Agent X lives under [editor AI](apps/editor-ui/src/features/editor/ai). Its capability registry and tools invoke editor commands or native services. Native dispatch results must be checked before claiming an edit succeeded. The [AI gateway](apps/desktop/src-tauri/src/ai) handles provider configuration, credential storage, request/stream lifecycle, cancellation and diagnostics. Streaming uses a Tauri channel in `octavius_ai_stream`. Secrets belong to the native credential boundary.

The [browser host](apps/desktop/src-tauri/src/browser) and [browser commands](apps/desktop/src-tauri/src/commands/browser_cmd) manage a separate embedded browser surface, session state, control, perception, downloads and authorization. The current `octavius_browser_open` path ensures the embedded WebView2 host. A legacy external Chromium runtime and its bundled payload remain in the tree and configuration. Research commands support acquisition and handoff workflows. Browser event and host-state notifications are distinct from editor WebView events. See [browser control](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs) and [Tauri configuration](apps/desktop/src-tauri/tauri.conf.json).

## Version history and recovery

[octavius-vcs](rust/engine/crates/octavius-vcs) implements version objects, branches, comparison, merge and recovery primitives. [VCS commands](apps/desktop/src-tauri/src/commands/vcs.rs) expose history and historical preview operations, with revision fences when replacing a live project. Historical preview is read-only for content edits. `VCS_ENABLED` is currently `false` in [state/core.rs](apps/desktop/src-tauri/src/state/core.rs). Registration of a command does not mean the feature is enabled in the product. Project persistence and undo remain separate from VCS.

## Diagnostics and qualification

[Master Diagnostic Session](apps/desktop/src-tauri/src/mds.rs) correlates frontend and native spans, interactions, runtime activity and optional visual state. [MDS client](apps/editor-ui/src/features/editor/bridge/mds-client.ts) and the `octavius_mds_*` commands control recording, snapshots, analysis and output. Preview, audio, resource and browser diagnostics have separate commands and bounded collection policies.

The [preview architecture audit](docs/preview-architecture-audit-20261229/README.md), [preview atlas](docs/preview-system-atlas-d1a551a/01-system.md) and [audio atlas](docs/audio-system-atlas-d1a551a/AUDIO_SYSTEM_CODE_AND_DATA_FLOW.md) explain stage ownership. The [contention review](docs/audio-system-atlas-d1a551a/WEBVIEW_AUDIO_CONTENTION_REVIEW_2026-12-30.md) records historical FFmpeg ready-time observations. CPU occupancy alone cannot identify a JavaScript function or establish causation. Use matching traces and controlled runs for performance claims.

Qualification remains open for physical display identity, sustained cadence, audio continuity and A/V sync, device loss, memory/power under load, color/precision parity and masking workflows. Source inspection and passing targeted tests do not establish release readiness. The [qualification record](docs/preview-architecture-audit-20261229/qualification.md) distinguishes historical runtime observations from current source evidence.

## Development and verification

Use the versions and feature requirements in the checked-in manifests, lockfiles and [Rust toolchain](rust-toolchain.toml). Windows desktop development requires the MSVC toolchain, WebView2, Node/pnpm, GStreamer and the configured native media runtimes. Model-backed features also need their model assets and runtime libraries. See [the launch helper](run-tauri-gstreamer.ps1) and [desktop build configuration](apps/desktop/src-tauri/tauri.conf.json) for runtime setup and bundled resources.

The Next app has home, edit and export pages under [src/app](apps/editor-ui/src/app). The static Tauri build script copies the built entry pages and assets into `out`. Empty `api` directories in the checkout do not provide Next route handlers. Desktop service calls use the registered native commands. The main window's CSP and asset protocol scope are configured in `tauri.conf.json`.

```powershell
pnpm install
pnpm dev                    # Tauri development shell
pnpm dev:web                # browser-only editor development
pnpm typecheck              # TypeScript
pnpm test                   # editor tests
pnpm tauri:build            # desktop bundle
cargo test --manifest-path rust/engine/Cargo.toml
cargo test --manifest-path rust/export/Cargo.toml
cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml
node verify/bridge-wiring-gate.mjs --recount
node verify/upload-store-facade-gate.mjs
node verify/production-csp-gate.mjs
```

The root scripts delegate to the corresponding package scripts. Tauri uses `localhost:3001` in its dev configuration. The browser-only path lacks native services. Rust builds can require native SDKs and substantial resources. Review test-specific prerequisites before running full suites. These commands are entry points, not a claim that every suite passed in this documentation pass.

## Documentation map

| Reference | Contents |
|---|---|
| [Preview audit](docs/preview-architecture-audit-20261229/README.md) | Frame walkthrough, scheduling, contracts, Rust/frontend indexes and qualification. |
| [Preview atlas](docs/preview-system-atlas-d1a551a/01-system.md) | Detailed frame, GPU ABI, event and lifecycle references. |
| [Audio atlas](docs/audio-system-atlas-d1a551a/AUDIO_SYSTEM_CODE_AND_DATA_FLOW.md) | Audio control, decode, preparation, handoff and device flow. |
| [Masking plan](docs/MASKING_ROTO_IMPLEMENTATION_PLAN.md) | Interaction, coordinate, tracking and parity acceptance work. |
| [Masking follow-up](docs/MASKING_MATTE_LIFECYCLE_FOLLOWUP.md) | Durable matte ownership and remaining release checks. |
| [Connector](connector/README.md) | Interchange package format and transfer decisions. |
| [Verification](verify) and [specs](specs) | Contract gates, fixtures and parity tooling. |

Historical documents can describe earlier baselines. Check the source before treating their counts, flags or proposed milestones as current behavior.

## Event reference

Events are asynchronous notifications. A listener should subscribe before starting a job and filter by job, request or session identity where provided. Command return values remain authoritative for the corresponding invocation. The following list includes event literals found in the desktop and editor source, including the legacy preview name.

| Event | Producer and meaning |
|---|---|
| `octavius://project-changed` | [Project model](apps/desktop/src-tauri/src/models.rs) publishes revision and changed slices after content changes. |
| `octavius://vcs-changed` | [VCS commands](apps/desktop/src-tauri/src/commands/vcs.rs) announce history changes. |
| `octavius://playback-anchor` | [Clock](apps/desktop/src-tauri/src/playback_clock.rs) publishes a transport anchor for local playhead interpolation. |
| `octavius://playback-tick` | Clock transport updates. |
| `octavius://playback-ended` | Clock reaches the playback boundary. |
| `octavius://preview-surface-state` | [Surface host](apps/desktop/src-tauri/src/preview_surface/mod.rs) reports native presentation state. |
| `octavius://preview-mask-pointer` | [Native capture](apps/desktop/src-tauri/src/preview_surface/interaction.rs) sends session-tagged pointer phases and modifiers to the main window. |
| `octavius://preview-render-status` | [Cache status](apps/desktop/src-tauri/src/preview_render/status.rs) coalesces preview-render segment updates. |
| `octavius://preview-frame` | Legacy frontend identifier. The active Program Monitor uses native presentation. |
| `octavius://export-progress`, `octavius://export-done` | [Export worker](apps/desktop/src-tauri/src/commands/export.rs) reports progress and terminal outcomes. |
| `octavius://captions-model-event`, `octavius://captions-progress` | [Caption jobs](apps/desktop/src-tauri/src/commands/captions.rs) report model and generation progress. |
| `octavius://clipping-progress`, `octavius://clipping-done` | [Clipping worker](apps/desktop/src-tauri/src/commands/clipping_worker.rs) and [job commands](apps/desktop/src-tauri/src/commands/clipping.rs) report progress and completion. |
| `octavius://mask-track-progress` | [Mask tracking](apps/desktop/src-tauri/src/commands/mask_intel.rs) and [tracking dispatch](apps/desktop/src-tauri/src/commands/dispatch.rs) report request-scoped progress. |
| `octavius://browser-event`, `octavius://browser-model` | [Browser control](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs) publishes observations and model updates. |
| `octavius://browser-host-state`, `octavius://browser-tab-event` | [Browser lifecycle](apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs) and [window host](apps/desktop/src-tauri/src/browser/host/imp/windows_imp/lifecycle.rs) report host/tab state. |
| `octavius://browser-download` | [Browser runtime](apps/desktop/src-tauri/src/browser/runtime/types.rs) reports downloads. |
| `octavius://mds-state` | [MDS](apps/desktop/src-tauri/src/mds.rs) reports diagnostic session state. |

AI streaming and preview/source stream channels are distinct from named events. Consult the corresponding command and client for channel payloads, acknowledgements and cancellation.

### Editor-local events

These DOM events stay inside the WebView. They do not cross the Tauri event bridge.

| Event | Use |
|---|---|
| `editor-panel-layout` | [Panel layout](apps/editor-ui/src/features/editor/layout/resizable-panel-wrapper.tsx) notifies the surface host and layout subscribers of geometry changes. |
| `octavius-mask-input-cancel` | [Native mask interaction](apps/editor-ui/src/features/editor/player/native-mask-interaction.tsx) cancels an editor gesture. |
| `octavius-vcs-changed` | [VCS client](apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts) forwards a history refresh to local UI listeners. |
| `preview-render-in-to-out`, `preview-render-cancel` | [Preview render hook](apps/editor-ui/src/features/editor/hooks/use-preview-render-status.ts) handles menu and timeline requests. |
| `timeline-keyframe-editor-toggle` | [Keyframe panel](apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx) requests a layout toggle. |
| `edit-marker`, `toggle-rulers` | [Menu bar](apps/editor-ui/src/features/editor/menu-bar.tsx) sends marker and ruler actions to timeline listeners. |
| `opentrackmodal`, `opendeletetrackmodal` | [Track headers](apps/editor-ui/src/features/editor/timeline/track-headers/part_02.tsx) open track dialogs. |
| `octavius:open-audio-lab` | [Audio Lab wrapper](apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabWrapper.tsx) opens the audio workspace. |
| `opentconnectorexport` | [Agent export tools](apps/editor-ui/src/features/editor/ai/tools/export-tools.ts) request the connector export interface. |
| `octavius:ai-slow` | [AI gateway client](apps/editor-ui/src/features/editor/ai/gateway/gateway-model.ts) signals a slow provider response. |

The [preview and source stream commands](apps/desktop/src-tauri/src/commands/preview_stream.rs) and [source stream commands](apps/desktop/src-tauri/src/commands/source_stream.rs) expose attach, detach, acknowledgement and fetch notifications for their respective channel contracts. The [AI command adapter](apps/desktop/src-tauri/src/commands/ai_cmd.rs) supplies stream events through `on_event`. Channel registration and cancellation are scoped to their owning session.

### Optional runtime HTTP surface

The standalone [HTTP server](rust/export/crates/runtime/src/http_server.rs) binds loopback when started and applies configured CORS handling. It defines `GET /exports/:filename`, `POST /import` and `POST /check-asset`. These routes are not a per-frame desktop preview transport.

## Frontend API reference

These are exported declarations in the bridge modules. Re-exports and internal helpers are omitted. Follow the file links for signatures, DTOs and lifecycle rules.

| Module | Exported declarations |
|---|---|
| [audio-param-sync.ts](apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts) | `AudioParamUpdate`, `AudioClipVolumeUpdate`, `AudioClipKeyframesUpdate`, `AudioClipPanUpdate`, `AudioClipRangeEffectsUpdate`, `AudioTrackEffectParamUpdate`, `AudioSyncUpdate`, `AudioParamSyncOptions`, `AudioParamSyncController`, `defaultAudioParamSync`, `syncAudioEffectParam`, `syncAudioClipVolume`, `syncAudioClipPan`, `syncAudioClipKeyframes`, `syncAudioClipRangeEffects`, `syncTrackEffectParam`, `flushAudioParamSync` |
| [audio-session-owner.ts](apps/editor-ui/src/features/editor/bridge/audio-session-owner.ts) | `getAudioSessionToken`, `setAudioSessionToken` |
| [command-mailbox.ts](apps/editor-ui/src/features/editor/bridge/command-mailbox.ts) | `CommandPriority`, `MailboxSaturatedError`, `CommandMailboxOptions`, `EnqueueOutcomeStatus`, `EnqueueOutcome`, `CommandMailboxStats`, `DEFAULT_MAX_INTERACTIVE_SLOTS`, `DEFAULT_MAX_DISCRETE_QUEUE`, `DEFAULT_MAX_CRITICAL_QUEUE`, `CommandMailbox`, `UnifiedParamScheduler`, `defaultUnifiedParamScheduler` |
| [dispatch-facade.ts](apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts) | `LocalDispatch`, `FacadeDispatchOpts`, `isRenderAffectingCommand`, `FacadeDeps`, `drainPendingNativeDispatches`, `beginNativeTaskBatch`, `endNativeTaskBatch`, `createEditorDispatcher`, `dispatchEditorCommand`, `createEditorBatchDispatcher`, `dispatchEditorCommands`, `OwnedBatchResult`, `submitOwnedNativeBatch`, `stableEditJson`, `OwnedEditSnapshot`, `isOwnedEditCurrent`, `captureOwnedEditSnapshot`, `reconcileOwnedEdit` |
| [mds-client.ts](apps/editor-ui/src/features/editor/bridge/mds-client.ts) | `MdsOutcome`, `MdsErrorClass`, `MdsEventFields`, `MdsClientStats`, `MdsOperationOptions`, `MdsOperationHandle`, `isMdsActive`, `mdsClientStats`, `refreshMdsState`, `flushMdsEvents`, `mdsRecordPoint`, `mdsBeginOperation`, `withMdsOperation`, `currentMdsDispatchTrace`, `withMdsDispatchTrace`, `estimatePayloadBytes`, `mdsTrackIpc`, `noteMdsInteraction`, `noteMdsPointerMove`, `noteMdsRuntimeActivity`, `mdsRecordVisualState`, `installMdsListeners`, `__resetMdsClientForTests`, `__setMdsClientStateForTests`, `__setMdsFlushHandlerForTests` |
| [mds-visual.ts](apps/editor-ui/src/features/editor/bridge/mds-visual.ts) | `MdsGeometry`, `MdsVisualStyle`, `MdsTextLayout`, `MdsRenderEvidence`, `MdsExpectedVisualProps`, `MdsRegionRect`, `MdsFramePixelEvidence`, `MdsVisualStateRecord`, `CaptureVisualOptions`, `fnv1aHex`, `analyzeRgbaRegionTs`, `sampleCanvas2dRegion`, `captureMdsVisualState` |
| [media-reconciliation.ts](apps/editor-ui/src/features/editor/bridge/media-reconciliation.ts) | `MediaReconciliationSkip`, `MediaReconciliationOutcome`, `AdoptionDecision`, `indexRegisteredAssets`, `decideAdoption`, `isInsideProjectAssets`, `pathBehindAssetUrl`, `rowSourcePath`, `reconcileProjectMedia`, `MediaRelinkOutcome`, `MediaRelinkDeps`, `findMissingUploads`, `planRelinkMedia`, `relinkUploadMedia` |
| [native-asset-url.ts](apps/editor-ui/src/features/editor/bridge/native-asset-url.ts) | `looksLikeFilePath`, `nativeFileUrl`, `preferredMediaSrc` |
| [native-audio-analysis-client.ts](apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts) | `AnalysisPeakBucket`, `AnalysisWaveformLevel`, `AnalysisLevels`, `AnalysisLoudness`, `AnalysisTruePeak`, `AnalysisSpectrum`, `AnalysisStereo`, `AnalysisRegion`, `AnalysisDetection`, `AudioAnalysisReport`, `AnalysisOptions`, `DRAWER_ANALYSIS_OPTIONS`, `NativeAudioAnalysisClient`, `createNativeAudioAnalysisClient`, `nativeAudioAnalysisClient`, `finiteOrNull` |
| [native-audio-errors.ts](apps/editor-ui/src/features/editor/bridge/native-audio-errors.ts) | `NativeAudioUnsupportedCode`, `NativeAudioUnsupportedError`, `isNativeAudioUnsupported`, `fromNativeRejection`, `unsupportedFeature` |
| [native-audio-lab-client.ts](apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts) | `AudioLabFxState`, `AudioLabProcessArgs`, `AudioLabApplyArgs`, `AudioLabProcessReport`, `NativeAudioLabClient`, `createNativeAudioLabClient`, `nativeAudioLabClient` |
| [native-audio-output.ts](apps/editor-ui/src/features/editor/bridge/native-audio-output.ts) | `AudioOutputDeviceView`, `listAudioOutputDevices`, `selectAudioOutputDevice` |
| [native-audio-transport.ts](apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts) | `NativeInvoke`, `NativeSessionStats`, `NativeAudioSessionInfo`, `NativeClipPrepState`, `NativeAudioPrepStats`, `NativeWaveColumn`, `NativeTrackTap`, `NativeSessionTap`, `NativeClipPreview`, `NativeEffectPayload`, `NativeAudioTransport`, `createNativeAudioTransport`, `nativeAudioTransport` |
| [native-authority-hydrate.ts](apps/editor-ui/src/features/editor/bridge/native-authority-hydrate.ts) | `hydrateFromNativeProject`, `reconcileNativeProjection`, `DeclineReconcileDeps`, `reconcileNativeDecline` |
| [native-authority.ts](apps/editor-ui/src/features/editor/bridge/native-authority.ts) | `isNativeAuthority` |
| [native-captions-client.ts](apps/editor-ui/src/features/editor/bridge/native-captions-client.ts) | `CaptionProfileId`, `CaptionModelInfo`, `CaptionProfileInfo`, `CaptionCapabilities`, `CaptionProbe`, `CaptionModelEvent`, `CaptionProgressEvent`, `CaptionLayerDto`, `NativeCaptionResult`, `createCaptionGenerateJobId`, `currentCaptionGenerateJobId`, `probeCaptions`, `captionModels`, `downloadCaptionModels`, `cancelCaptionDownload`, `importCaptionModel`, `generateCaptionsNative`, `cancelCaptionGeneration`, `listenCaptionModelEvents`, `listenCaptionProgress`, `isProfileInstalled` |
| [native-clipping-client.ts](apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts) | `CLIPPING_PROGRESS_EVENT`, `CLIPPING_DONE_EVENT`, `ClippingProgressDto`, `ClippingDoneDto`, `ClippingStartDto`, `ClippingStatusDto`, `ClipCandidateDto`, `ClippingRankEvidence`, `ClippingEliminationStage`, `ClippingEliminationReason`, `ClippingEliminationEvidence`, `ClipSetDto`, `ClippingImportDto`, `startClipping`, `cancelClipping`, `clippingStatus`, `clippingResults`, `deleteClipping`, `importClipping`, `listenClippingProgress`, `listenClippingDone` |
| [native-command-scope.ts](apps/editor-ui/src/features/editor/bridge/native-command-scope.ts) | `UiOnlyCommand`, `NATIVE_UI_ONLY_COMMANDS`, `TypedCommand`, `isNativeUiOnly`, `isNativelyRoutable`, `nativeUiOnlyCommandTypes` |
| [native-content-driver.ts](apps/editor-ui/src/features/editor/bridge/native-content-driver.ts) | `NativeInvoke`, `RevisionFence`, `ProjectEnvelope`, `ReceiptOutcome`, `EntityKind`, `IdMapping`, `TransactionReceipt`, `replaceEntityIdsEverywhere`, `reconcileReceipt`, `FencedDispatchResponse`, `ReceiptLookup`, `NativeBatchNotCommitted`, `FencedDispatchOutcome`, `NativeContentRouter`, `createNativeContentRouter`, `nativeContentRouter`, `mirrorCommandToNative` |
| [native-event-bridge.ts](apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts) | `isNativeShell`, `NativeEventEnvelope`, `UnlistenFn`, `reportBootReady`, `NativeEventSubscription`, `subscribeNativeEvent`, `listenNativeEvent` |
| [native-gesture-batch.ts](apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts) | `GestureBatchDeps`, `GestureBatch`, `createGestureBatch`, `editGestureBatch` |
| [native-history-actions.ts](apps/editor-ui/src/features/editor/bridge/native-history-actions.ts) | `performUndo`, `performRedo` |
| [native-history-client.ts](apps/editor-ui/src/features/editor/bridge/native-history-client.ts) | `NativeInvoke`, `NativeUndoRedoState`, `HistoryAuthoritySnapshot`, `NativeHistoryClient`, `createNativeHistoryClient`, `nativeHistoryClient` |
| [native-history-state.ts](apps/editor-ui/src/features/editor/bridge/native-history-state.ts) | `NativeHistorySnapshot`, `subscribeNativeHistoryState`, `getNativeHistorySnapshot`, `refreshNativeHistoryState` |
| [native-ingest.ts](apps/editor-ui/src/features/editor/bridge/native-ingest.ts) | `NATIVE_INGEST_CHUNK_BYTES`, `MAX_NATIVE_BLOB_BYTES`, `streamFileToNativeStorage` |
| [native-invoke.ts](apps/editor-ui/src/features/editor/bridge/native-invoke.ts) | `DEFAULT_INVOKE_TIMEOUT_MS`, `NativeInvokeOptions`, `invokeNative` |
| [native-mask-tracking-client.ts](apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts) | `NativeInvoke`, `MASK_TRACK_PROGRESS_EVENT`, `MaskTrackProgressEvent`, `MaskTrackingMethod`, `NativeMaskKeyframe`, `NativeMaskTrackResult`, `TrackMaskRequest`, `NativeMaskTrackingClient`, `createNativeMaskTrackingClient`, `nativeMaskTrackingClient` |
| [native-media-client.ts](apps/editor-ui/src/features/editor/bridge/native-media-client.ts) | `NativeInvoke`, `NativeProbeResult`, `NativeImportResult`, `NativeMediaRow`, `NativeMediaClient`, `NativeBlobFinishStatus`, `createNativeMediaClient`, `nativeMediaClient` |
| [native-migration.ts](apps/editor-ui/src/features/editor/bridge/native-migration.ts) | `MigrationSkip`, `MigrationOutcome`, `migrateLegacyMediaToNativeStorage` |
| [native-persistence-client.ts](apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts) | `NativeInvoke`, `PersistenceOrdering`, `NativeProjectIo`, `NativeProjectJson`, `LoadRepair`, `LoadedProjectEnvelope`, `ProjectPickerKind`, `ProjectIoBegin`, `NativePersistenceClient`, `fenceProjectSwitch`, `createNativePersistenceClient`, `nativePersistenceClient` |
| [native-preview-render-client.ts](apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts) | `NativeInvoke`, `NATIVE_PREVIEW_RENDER_STATUS_EVENT`, `NativePreviewRenderSegmentState`, `NativePreviewRenderSegmentStatus`, `NativePreviewRenderStatus`, `NativePreviewRenderTier`, `NativePreviewRenderClient`, `createNativePreviewRenderClient`, `defaultNativePreviewRenderClient` |
| [native-projection-commit.ts](apps/editor-ui/src/features/editor/bridge/native-projection-commit.ts) | `matchesProjectionBase`, `commitProjectionBatch` |
| [native-projection-transactions.ts](apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts) | `ProjectionTransaction`, `ProjectionTransactions`, `clipProjectionTarget`, `nativeProjectionTransactions` |
| [native-readback-client.ts](apps/editor-ui/src/features/editor/bridge/native-readback-client.ts) | `NativePreviewReadback`, `NativeReadbackClient`, `PreviewWorkerState`, `PreviewDiagEvent`, `PreviewDiagSnapshot`, `AudioSourceReport`, `NativePreviewDiagnostics`, `createNativeReadbackClient`, `nativeReadbackClient` |
| [native-revision-mirror.ts](apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts) | `NativeProjectChanged`, `WHOLE_PROJECT_SLICE`, `RevisionMirrorDeps`, `NativeProjectChangedListener`, `subscribeNativeProjectChanged`, `getLastSeenNativeRevision`, `getLastSeenAudioRevision`, `getLastSeenChangedSlices`, `lastChangeWasWholeProject`, `lastChangeTouchedSlice`, `__resetRevisionMirrorForTests`, `installNativeRevisionMirror` |
| [native-vcs-client.ts](apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts) | `BranchRef`, `DiffSummary`, `CommitSummary`, `GraphNode`, `GraphEdge`, `GraphView`, `ClipChangeDetail`, `ClipDiffItem`, `TrackDiffItem`, `TransitionDiffItem`, `MarkerDiffItem`, `CaptionDiffItem`, `KeyframeDiffItem`, `DependencyDiffItem`, `SemanticDiffReport`, `MilestoneRef`, `MergeConflict`, `CombineResponse`, `VcsDeltaResponse`, `VcsStateReport`, `SaveVersionResponse`, `RecoveryCandidate`, `HistoricalPreviewBinding`, `HistoricalPreviewFrameAck`, `NativeVcsClient`, `nativeVcsClient` |
| [native-waveform-client.ts](apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts) | `NativeInvoke`, `NativeWaveformBytes`, `NativeWaveformPeakBucket`, `NativeWaveformPeaks`, `NativeWaveformClient`, `createNativeWaveformClient`, `nativeWaveformClient` |
| [preview-diag.ts](apps/editor-ui/src/features/editor/bridge/preview-diag.ts) | `setPreviewDiagMuted`, `__resetPreviewDiagForTests`, `previewDiagEnabled`, `pvLog`, `pvLogThrottled`, `__resetPreviewDiagThrottleForTests`, `pvWarn`, `pvError` |
| [preview-perf-summary.ts](apps/editor-ui/src/features/editor/bridge/preview-perf-summary.ts) | `PerfSummaryRow`, `PerfStageRow`, `PERF_STAGE_ORDER`, `DEFAULT_FRAME_BUDGET_US`, `formatDurationUs`, `formatPercentMilli`, `formatStageRows`, `formatResourceRows`, `formatPerfSummary`, `formatFrameSample` |
| [preview-perf-transport.ts](apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts) | `StageStats`, `ResourceSnapshot`, `FrameSample`, `ImportSample`, `DecodeSample`, `PerfReport`, `TelemetryProcess`, `TelemetrySystem`, `TelemetrySelfProcess`, `TelemetryGpu`, `SystemTelemetry`, `PreviewPerfTransport`, `createPreviewPerfTransport`, `previewPerfTransport` |
| [project-switch.ts](apps/editor-ui/src/features/editor/bridge/project-switch.ts) | `getProjectSwitchGeneration`, `isProjectSwitchInProgress`, `runProjectSwitch` |
| [stage5-telemetry.ts](apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts) | `FrameTimePercentiles`, `CommandLatencySample`, `CommandLatencyPercentiles`, `ClockAnchorSample`, `Stage5TelemetryExport`, `stage5Telemetry` |

### Editor command wire contract

The dispatch payload is an object with `type` and, where applicable, `payload`. The [Rust command enum](rust/engine/crates/octavius-core/src/commands.rs) defines field shapes. The [TypeScript command factories](apps/editor-ui/src/features/editor/engine/commands/index.ts) and reducer must agree with it. The index below lists explicit serde wire names.

- [`LOAD_PROJECT`](rust/engine/crates/octavius-core/src/commands.rs#L95)
- [`ADD_TRACK`](rust/engine/crates/octavius-core/src/commands.rs#L97)
- [`REMOVE_TRACK`](rust/engine/crates/octavius-core/src/commands.rs#L110)
- [`UPDATE_TRACK`](rust/engine/crates/octavius-core/src/commands.rs#L112)
- [`INSERT_TRACK_ABOVE`](rust/engine/crates/octavius-core/src/commands.rs#L130)
- [`INSERT_TRACK_BELOW`](rust/engine/crates/octavius-core/src/commands.rs#L132)
- [`CLONE_CLIP_TO_NEW_LANE`](rust/engine/crates/octavius-core/src/commands.rs#L134)
- [`ADD_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L136)
- [`OVERWRITE_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L142)
- [`RESOLVE_OVERWRITE`](rust/engine/crates/octavius-core/src/commands.rs#L148)
- [`ROLL_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L150)
- [`SLIP_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L156)
- [`SLIDE_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L161)
- [`DELETE_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L166)
- [`CLEAR_ALL`](rust/engine/crates/octavius-core/src/commands.rs#L168)
- [`SPLIT_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L170)
- [`CLONE_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L177)
- [`LINK_CLIPS`](rust/engine/crates/octavius-core/src/commands.rs#L179)
- [`UNLINK_CLIPS`](rust/engine/crates/octavius-core/src/commands.rs#L181)
- [`MERGE_CLIPS`](rust/engine/crates/octavius-core/src/commands.rs#L183)
- [`UNMERGE_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L185)
- [`MOVE_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L187)
- [`UPDATE_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L194)
- [`TRIM_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L214)
- [`TRIM_CLIP_EDGE`](rust/engine/crates/octavius-core/src/commands.rs#L221)
- [`APPLY_EFFECT`](rust/engine/crates/octavius-core/src/commands.rs#L230)
- [`REMOVE_EFFECT`](rust/engine/crates/octavius-core/src/commands.rs#L235)
- [`UPDATE_EFFECT`](rust/engine/crates/octavius-core/src/commands.rs#L237)
- [`TOGGLE_EFFECT`](rust/engine/crates/octavius-core/src/commands.rs#L243)
- [`APPLY_TRANSITION`](rust/engine/crates/octavius-core/src/commands.rs#L249)
- [`REMOVE_TRANSITION`](rust/engine/crates/octavius-core/src/commands.rs#L285)
- [`UPDATE_TRANSITION`](rust/engine/crates/octavius-core/src/commands.rs#L287)
- [`SET_SELECTION`](rust/engine/crates/octavius-core/src/commands.rs#L292)
- [`SET_PLAYHEAD`](rust/engine/crates/octavius-core/src/commands.rs#L294)
- [`SET_PLAYING`](rust/engine/crates/octavius-core/src/commands.rs#L296)
- [`SET_PLAYBACK_RATE`](rust/engine/crates/octavius-core/src/commands.rs#L298)
- [`SET_MARK_IN`](rust/engine/crates/octavius-core/src/commands.rs#L300)
- [`SET_MARK_OUT`](rust/engine/crates/octavius-core/src/commands.rs#L302)
- [`CLEAR_MARKS`](rust/engine/crates/octavius-core/src/commands.rs#L304)
- [`SET_ZOOM`](rust/engine/crates/octavius-core/src/commands.rs#L306)
- [`SET_SCROLL`](rust/engine/crates/octavius-core/src/commands.rs#L308)
- [`SET_CANVAS`](rust/engine/crates/octavius-core/src/commands.rs#L315)
- [`SET_FPS`](rust/engine/crates/octavius-core/src/commands.rs#L317)
- [`SET_SEQUENCE_SETTINGS`](rust/engine/crates/octavius-core/src/commands.rs#L319)
- [`SET_PROJECT_NAME`](rust/engine/crates/octavius-core/src/commands.rs#L332)
- [`UNDO`](rust/engine/crates/octavius-core/src/commands.rs#L334)
- [`REDO`](rust/engine/crates/octavius-core/src/commands.rs#L336)
- [`SET_CLIP_LABEL`](rust/engine/crates/octavius-core/src/commands.rs#L338)
- [`SET_LAYOUT`](rust/engine/crates/octavius-core/src/commands.rs#L343)
- [`SET_GLOBAL_GRADING`](rust/engine/crates/octavius-core/src/commands.rs#L345)
- [`SET_PROJECT_MASTER_VOLUME`](rust/engine/crates/octavius-core/src/commands.rs#L355)
- [`SET_ROTOSCOPE_PANEL_OPEN`](rust/engine/crates/octavius-core/src/commands.rs#L357)
- [`SET_ROTOSCOPE_PANEL_POSITION`](rust/engine/crates/octavius-core/src/commands.rs#L359)
- [`SET_TEXT_BEHIND_ROTOSCOPE`](rust/engine/crates/octavius-core/src/commands.rs#L361)
- [`SET_CLIP_ROTOSCOPE_FLAGS`](rust/engine/crates/octavius-core/src/commands.rs#L363)
- [`SET_AUDIO_GRAPH_PANEL_OPEN`](rust/engine/crates/octavius-core/src/commands.rs#L377)
- [`SET_AUDIO_GRAPH_PANEL_POSITION`](rust/engine/crates/octavius-core/src/commands.rs#L379)
- [`SET_CROP_TARGET`](rust/engine/crates/octavius-core/src/commands.rs#L381)
- [`SET_CROP_AREA`](rust/engine/crates/octavius-core/src/commands.rs#L383)
- [`SET_CROP_SRC`](rust/engine/crates/octavius-core/src/commands.rs#L385)
- [`SET_CROP_ELEMENT`](rust/engine/crates/octavius-core/src/commands.rs#L387)
- [`SET_CROP_STATE`](rust/engine/crates/octavius-core/src/commands.rs#L389)
- [`CLEAR_CROP`](rust/engine/crates/octavius-core/src/commands.rs#L400)
- [`SET_EXPORT_STATE`](rust/engine/crates/octavius-core/src/commands.rs#L402)
- [`SET_FOLDER_STATE`](rust/engine/crates/octavius-core/src/commands.rs#L429)
- [`SET_TOOL`](rust/engine/crates/octavius-core/src/commands.rs#L436)
- [`ADD_UPLOAD`](rust/engine/crates/octavius-core/src/commands.rs#L438)
- [`UPDATE_UPLOAD`](rust/engine/crates/octavius-core/src/commands.rs#L440)
- [`REMOVE_UPLOAD`](rust/engine/crates/octavius-core/src/commands.rs#L442)
- [`CLEAR_UPLOADS`](rust/engine/crates/octavius-core/src/commands.rs#L444)
- [`ADD_FOLDER`](rust/engine/crates/octavius-core/src/commands.rs#L446)
- [`REMOVE_FOLDER`](rust/engine/crates/octavius-core/src/commands.rs#L448)
- [`RENAME_FOLDER`](rust/engine/crates/octavius-core/src/commands.rs#L450)
- [`MOVE_FILE_TO_FOLDER`](rust/engine/crates/octavius-core/src/commands.rs#L452)
- [`ADD_MEDIA_ASSET`](rust/engine/crates/octavius-core/src/commands.rs#L457)
- [`UPDATE_MEDIA_ASSET_SOURCE_REVIEW`](rust/engine/crates/octavius-core/src/commands.rs#L462)
- [`ATTACH_PROXY`](rust/engine/crates/octavius-core/src/commands.rs#L469)
- [`DETACH_PROXY`](rust/engine/crates/octavius-core/src/commands.rs#L475)
- [`SET_PROXY_ACTIVE`](rust/engine/crates/octavius-core/src/commands.rs#L478)
- [`SET_UPLOAD_MODAL`](rust/engine/crates/octavius-core/src/commands.rs#L480)
- [`SET_FONTS`](rust/engine/crates/octavius-core/src/commands.rs#L482)
- [`SET_TRACK_EFFECTS`](rust/engine/crates/octavius-core/src/commands.rs#L484)
- [`SET_KEYFRAME_TRACK`](rust/engine/crates/octavius-core/src/commands.rs#L489)
- [`REMOVE_KEYFRAME_TRACK`](rust/engine/crates/octavius-core/src/commands.rs#L495)
- [`SET_KEYFRAME_TRACKS`](rust/engine/crates/octavius-core/src/commands.rs#L501)
- [`REMOVE_KEYFRAME_TRACKS`](rust/engine/crates/octavius-core/src/commands.rs#L503)
- [`CLEAR_KEYFRAMES_FOR_CLIP`](rust/engine/crates/octavius-core/src/commands.rs#L508)
- [`SET_BACKGROUND`](rust/engine/crates/octavius-core/src/commands.rs#L510)
- [`SET_VIEW_TIMELINE`](rust/engine/crates/octavius-core/src/commands.rs#L512)
- [`ADD_MARKER`](rust/engine/crates/octavius-core/src/commands.rs#L514)
- [`REMOVE_MARKER`](rust/engine/crates/octavius-core/src/commands.rs#L516)
- [`UPDATE_MARKER`](rust/engine/crates/octavius-core/src/commands.rs#L518)
- [`MOVE_MARKER`](rust/engine/crates/octavius-core/src/commands.rs#L520)
- [`CLEAR_MARKERS`](rust/engine/crates/octavius-core/src/commands.rs#L522)
- [`ADD_SOURCE_MARKER`](rust/engine/crates/octavius-core/src/commands.rs#L524)
- [`UPDATE_SOURCE_MARKER`](rust/engine/crates/octavius-core/src/commands.rs#L526)
- [`REMOVE_SOURCE_MARKER`](rust/engine/crates/octavius-core/src/commands.rs#L528)
- [`APPLY_SEGMENT_CACHE`](rust/engine/crates/octavius-core/src/commands.rs#L530)
- [`INVALIDATE_SEGMENT_CACHE`](rust/engine/crates/octavius-core/src/commands.rs#L536)
- [`SET_GUIDES`](rust/engine/crates/octavius-core/src/commands.rs#L538)
- [`RIPPLE_DELETE`](rust/engine/crates/octavius-core/src/commands.rs#L551)
- [`COPY_SELECTION`](rust/engine/crates/octavius-core/src/commands.rs#L574)
- [`PASTE_AT_PLAYHEAD`](rust/engine/crates/octavius-core/src/commands.rs#L583)
- [`CUT_SELECTION`](rust/engine/crates/octavius-core/src/commands.rs#L589)
- [`KEYFRAME_ADD`](rust/engine/crates/octavius-core/src/commands.rs#L595)
- [`KEYFRAME_UPDATE`](rust/engine/crates/octavius-core/src/commands.rs#L609)
- [`KEYFRAME_REMOVE`](rust/engine/crates/octavius-core/src/commands.rs#L620)
- [`KEYFRAME_MOVE`](rust/engine/crates/octavius-core/src/commands.rs#L627)
- [`MASK_ADD`](rust/engine/crates/octavius-core/src/commands.rs#L636)
- [`MASK_UPDATE`](rust/engine/crates/octavius-core/src/commands.rs#L644)
- [`MASK_REMOVE`](rust/engine/crates/octavius-core/src/commands.rs#L652)
- [`MASK_ASSET_CREATE`](rust/engine/crates/octavius-core/src/commands.rs#L661)
- [`MASK_ASSET_UPDATE`](rust/engine/crates/octavius-core/src/commands.rs#L670)
- [`MASK_ASSET_DELETE`](rust/engine/crates/octavius-core/src/commands.rs#L678)
- [`MASK_ASSET_DUPLICATE`](rust/engine/crates/octavius-core/src/commands.rs#L686)
- [`MASK_ASSET_LINK`](rust/engine/crates/octavius-core/src/commands.rs#L695)
- [`MASK_ASSET_UNLINK`](rust/engine/crates/octavius-core/src/commands.rs#L703)
- [`EFFECT_COPY`](rust/engine/crates/octavius-core/src/commands.rs#L711)
- [`EFFECT_COPY_ALL`](rust/engine/crates/octavius-core/src/commands.rs#L717)
- [`EFFECT_PASTE`](rust/engine/crates/octavius-core/src/commands.rs#L721)
- [`SHAPE_ADD`](rust/engine/crates/octavius-core/src/commands.rs#L726)

## Registered Tauri command reference

The tables below list the command names from `octavius_registered_commands!`, grouped by source file. Arguments use Rust spelling and omit injected Tauri state and handles. JavaScript normally uses camelCase argument keys. Follow each source link for full types, validation, optional fields and channel contracts. A registered command may be disabled by a feature, runtime switch or ownership check. Return types describe the Rust boundary, with `Result` errors rejected by invoke.


#### [apps/desktop/src-tauri/src/commands/ai_cmd.rs](apps/desktop/src-tauri/src/commands/ai_cmd.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_ai_status`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L10) | — | `AiStatus` |
| [`octavius_ai_configure`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L15) | `provider_id`, `model`, `api_key`, `persist` | `Result<AiStatus, String>` |
| [`octavius_ai_clear`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L26) | `wipe_vault` | `Result<bool, String>` |
| [`octavius_ai_generate`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L31) | `request` | `Result<LlmResponse, String>` |
| [`octavius_ai_stream`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L39) | `request`, `on_event` | `Result<String, String>` |
| [`octavius_ai_cancel`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L48) | `stream_id` | `Result<bool, String>` |
| [`octavius_ai_discover`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L53) | `provider_id`, `base_url` | `Result<Vec<String>, String>` |
| [`octavius_ai_test`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L62) | `provider_id`, `base_url`, `model` | `Result<ConnectionTest, String>` |
| [`octavius_ai_stream_probe`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L72) | `provider_id`, `base_url`, `model` | `Result<ai::gateway::ProbeReport, String>` |
| [`octavius_ai_trace`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L90) | `event`, `detail` | `String` |
| [`octavius_ai_trace_path`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L98) | — | `String` |
| [`octavius_ai_activate_provider`](apps/desktop/src-tauri/src/commands/ai_cmd.rs#L103) | `provider_id`, `model` | `Result<crate::ai::credentials::AiStatus, String>` |

#### [apps/desktop/src-tauri/src/commands/audio.rs](apps/desktop/src-tauri/src/commands/audio.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_audio_load`](apps/desktop/src-tauri/src/commands/audio.rs#L122) | `assets_dir` | `Result<(), String>` |
| [`octavius_audio_play`](apps/desktop/src-tauri/src/commands/audio.rs#L1930) | — | `Result<(), String>` |
| [`octavius_audio_pause`](apps/desktop/src-tauri/src/commands/audio.rs#L1950) | — | `Result<String, String>` |
| [`octavius_audio_seek`](apps/desktop/src-tauri/src/commands/audio.rs#L1967) | `time_ms` | `Result<(), String>` |
| [`octavius_audio_set_volume`](apps/desktop/src-tauri/src/commands/audio.rs#L1981) | `volume_0_1` | `Result<(), String>` |
| [`octavius_audio_set_fade`](apps/desktop/src-tauri/src/commands/audio.rs#L1995) | `_fade_in_ms`, `_fade_out_ms` | `Result<(), String>` |
| [`octavius_audio_playhead`](apps/desktop/src-tauri/src/commands/audio.rs#L2009) | — | `Result<f64, String>` |
| [`octavius_audio_is_active`](apps/desktop/src-tauri/src/commands/audio.rs#L2020) | — | `Result<bool, String>` |
| [`octavius_audio_session_create`](apps/desktop/src-tauri/src/commands/audio.rs#L353) | `assets_dir`, `follow_transport` | `Result<AudioSessionInfo, String>` |
| [`octavius_audio_session_play`](apps/desktop/src-tauri/src/commands/audio.rs#L510) | `follow_transport` | `Result<String, String>` |
| [`octavius_audio_session_pause`](apps/desktop/src-tauri/src/commands/audio.rs#L549) | — | `Result<String, String>` |
| [`octavius_audio_session_seek`](apps/desktop/src-tauri/src/commands/audio.rs#L562) | `time_ms` | `Result<(), String>` |
| [`octavius_audio_session_playhead`](apps/desktop/src-tauri/src/commands/audio.rs#L588) | — | `Result<f64, String>` |
| [`octavius_audio_session_is_active`](apps/desktop/src-tauri/src/commands/audio.rs#L601) | — | `Result<bool, String>` |
| [`octavius_audio_session_is_playing`](apps/desktop/src-tauri/src/commands/audio.rs#L614) | — | `Result<bool, String>` |
| [`octavius_audio_session_stats`](apps/desktop/src-tauri/src/commands/audio.rs#L627) | — | `Result<Option<octavius_playback::audio_session::StreamStats>, String>` |
| [`octavius_audio_session_prep_stats`](apps/desktop/src-tauri/src/commands/audio.rs#L638) | — | `Result<Option<octavius_playback::audio_session::PrepReadiness>, String>` |
| [`octavius_audio_session_is_rerendering`](apps/desktop/src-tauri/src/commands/audio.rs#L647) | `clip_id` | `Result<bool, String>` |
| [`octavius_audio_session_set_effect_param`](apps/desktop/src-tauri/src/commands/audio.rs#L669) | `session_token`, `clip_id`, `effect_id`, `param`, `value` | `Result<(), String>` |
| [`octavius_audio_session_set_clip_volume`](apps/desktop/src-tauri/src/commands/audio.rs#L701) | `session_token`, `clip_id`, `volume_pct` | `Result<(), String>` |
| [`octavius_audio_session_set_volume`](apps/desktop/src-tauri/src/commands/audio.rs#L720) | `volume01` | `Result<(), String>` |
| [`octavius_audio_session_set_clip_keyframes`](apps/desktop/src-tauri/src/commands/audio.rs#L739) | `session_token`, `clip_id`, `tracks` | `Result<(), String>` |
| [`octavius_audio_session_set_clip_range_effects`](apps/desktop/src-tauri/src/commands/audio.rs#L805) | `session_token`, `clip_id`, `range_effects` | `Result<(), String>` |
| [`octavius_audio_session_set_clip_pan`](apps/desktop/src-tauri/src/commands/audio.rs#L758) | `session_token`, `clip_id`, `pan` | `Result<(), String>` |
| [`octavius_audio_session_set_track_effect_param`](apps/desktop/src-tauri/src/commands/audio.rs#L779) | `session_token`, `track_id`, `effect_id`, `param`, `value` | `Result<(), String>` |
| [`octavius_audio_session_track_tap`](apps/desktop/src-tauri/src/commands/audio.rs#L824) | `track_id` | `Result<Option<octavius_playback::audio_session::TrackTap>, String>` |
| [`octavius_audio_session_tap`](apps/desktop/src-tauri/src/commands/audio.rs#L841) | `frames`, `columns`, `fft_size` | `Result<Option<octavius_playback::audio_session::SessionTap>, String>` |
| [`octavius_audio_effect_curve`](apps/desktop/src-tauri/src/commands/audio.rs#L863) | `kind`, `params`, `x_min`, `x_max`, `points` | `Result<Vec<[f64; 2]>, String>` |
| [`octavius_audio_session_clip_preview`](apps/desktop/src-tauri/src/commands/audio.rs#L877) | `clip_id`, `effect`, `columns` | `Result<octavius_playback::audio_session::ClipPreview, String>` |
| [`octavius_audio_session_dispose`](apps/desktop/src-tauri/src/commands/audio.rs#L901) | — | `Result<(), String>` |
| [`octavius_audio_diagnose`](apps/desktop/src-tauri/src/commands/audio.rs#L940) | — | `Vec<AudioSourceReport>` |
| [`octavius_audio_waveform_bytes`](apps/desktop/src-tauri/src/commands/audio.rs#L1416) | `native_path` | `Result<WaveformBytesView, String>` |
| [`octavius_audio_waveform_peaks`](apps/desktop/src-tauri/src/commands/audio.rs#L1498) | `native_path`, `start_sec`, `duration_sec`, `buckets`, `asset_id`, `audio_stream` | `Result<WaveformPeaksView, String>` |
| [`octavius_audio_waveform_prepare`](apps/desktop/src-tauri/src/commands/audio.rs#L1704) | `native_path`, `duration_secs`, `asset_id`, `audio_stream` | `Result<WaveformPrepareView, String>` |
| [`octavius_audio_analyze`](apps/desktop/src-tauri/src/commands/audio.rs#L1896) | `native_path`, `options` | `Result<ner_audio::analysis::AnalysisReport, String>` |

#### [apps/desktop/src-tauri/src/commands/audio_lab.rs](apps/desktop/src-tauri/src/commands/audio_lab.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_audio_lab_process`](apps/desktop/src-tauri/src/commands/audio_lab.rs#L211) | `native_path`, `in_ms`, `out_ms`, `fx_state` | `Result<serde_json::Value, String>` |
| [`octavius_audio_lab_apply`](apps/desktop/src-tauri/src/commands/audio_lab.rs#L279) | `native_path`, `in_ms`, `out_ms`, `fx_state`, `display_name`, `expected_epoch` | `Result<PreparedAudioLabResult, String>` |

#### [apps/desktop/src-tauri/src/commands/audio_output.rs](apps/desktop/src-tauri/src/commands/audio_output.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_audio_output_devices`](apps/desktop/src-tauri/src/commands/audio_output.rs#L64) | — | `Result<Vec<AudioOutputDeviceView>, String>` |
| [`octavius_audio_output_set`](apps/desktop/src-tauri/src/commands/audio_output.rs#L81) | `name` | `Result<Vec<AudioOutputDeviceView>, String>` |

#### [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_browser_status`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L7) | — | `browser::runtime::BrowserStatus` |
| [`octavius_browser_open`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L27) | — | `Result<browser::runtime::BrowserStatus, String>` |
| [`octavius_browser_close`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L100) | — | `Result<bool, String>` |
| [`octavius_browser_command`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L143) | `command` | `Result<serde_json::Value, String>` |
| [`octavius_browser_perceive`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L171) | `_session_id`, `tab_id`, `level`, `intent` | `Result<browser::perception::model::PageModel, String>` |
| [`octavius_browser_act`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L211) | `command` | `Result<serde_json::Value, String>` |
| [`octavius_browser_diagnostics`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L230) | — | `serde_json::Value` |
| [`octavius_browser_diag_snapshot`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L244) | — | `serde_json::Value` |
| [`octavius_browser_diag_events`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L289) | `subsystem`, `launch_id`, `limit` | `serde_json::Value` |
| [`octavius_browser_spawn_matrix`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L265) | — | `bool` |
| [`octavius_browser_spawn_reproducer`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L278) | — | `bool` |
| [`octavius_browser_stop`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L313) | — | `Result<bool, String>` |
| [`octavius_browser_authorize`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L357) | `action_type`, `target_id` | `Result<String, String>` |
| [`octavius_browser_list_sessions`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L366) | — | `Vec<browser::runtime::BrowserStatus>` |
| [`octavius_browser_clear_session`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L379) | — | `Result<bool, String>` |
| [`octavius_browser_window_minimize`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L401) | — | `Result<bool, String>` |
| [`octavius_browser_window_front`](apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L391) | — | `Result<bool, String>` |

#### [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_browser_host_ensure`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L29) | `entry`, `request_id` | `Result<browser::host::HostSessionInfo, String>` |
| [`octavius_browser_host_set_bounds`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L60) | `x`, `y`, `width`, `height` | `Result<browser::region::RegionPlan, String>` |
| [`octavius_browser_host_set_surface`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L78) | `x`, `y`, `width`, `height`, `visible` | `Result<browser::host::SurfacePlacement, String>` |
| [`octavius_browser_host_geometry_proof`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L139) | `x`, `y`, `width`, `height` | `Result<browser::region::GeometryProof, String>` |
| [`octavius_browser_host_set_visible`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L158) | `visible` | `Result<bool, String>` |
| [`octavius_browser_host_window_state`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L177) | — | `browser::chromium_host::NativeWindowState` |
| [`octavius_browser_host_session_info`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L184) | — | `browser::host::HostSessionInfo` |
| [`octavius_browser_auth_prompt`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L109) | — | `Option<String>` |
| [`octavius_browser_set_popup_policy`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L116) | `policy` | `Result<String, String>` |
| [`octavius_browser_host_destroy`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L192) | — | `Result<bool, String>` |
| [`octavius_browser_host_runtime_version`](apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L206) | — | `Result<String, String>` |

#### [apps/desktop/src-tauri/src/commands/browser_cmd/media.rs](apps/desktop/src-tauri/src/commands/browser_cmd/media.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_web_search`](apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L13) | `query`, `count` | `Result<browser::search::WebSearchReport, String>` |
| [`octavius_media_search`](apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L47) | `query`, `page_size`, `page`, `api_key` | `Result<media_search::MediaSearchResponse, String>` |
| [`octavius_media_fetch`](apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L81) | `url`, `file_name`, `source_page_url` | `Result<ImportResult, String>` |

#### [apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs](apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_browser_research_acquire`](apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L50) | `task_id`, `source_url`, `direct_media_url`, `media_kind`, `requires_human` | `Result<browser::research_acquisition::AcquisitionReport, String>` |
| [`octavius_browser_research_fulfill`](apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L590) | `task_id`, `requested_assets` | `Result<browser::research_fulfillment::FulfillmentVerdict, String>` |
| [`octavius_browser_import_download`](apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L718) | `download_id`, `expected_revision` | `Result<ImportResult, String>` |
| [`octavius_browser_add_to_timeline`](apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L809) | `download_id`, `target_track_id`, `drop_time_ms`, `expected_revision` | `Result<DropMediaResult, String>` |
| [`octavius_research_extract`](apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L910) | `url`, `schema` | `Result<serde_json::Value, String>` |

#### [apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs](apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_browser_research_start`](apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L143) | `query`, `count` | `Result<browser::research_start::ResearchStartReport, String>` |
| [`octavius_browser_research_discover`](apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L215) | `task_id` | `Result<serde_json::Value, String>` |
| [`octavius_browser_research_expand`](apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L29) | `task_id` | `Result<browser::research_expand::ExpandReport, String>` |
| [`octavius_browser_research_status`](apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L12) | `task_id` | `Result<browser::research_session::TaskReport, String>` |
| [`octavius_browser_research_takeover`](apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L54) | `task_id`, `tab_id`, `reason` | `Result<serde_json::Value, String>` |
| [`octavius_browser_research_resume`](apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L119) | `task_id`, `tab_id` | `Result<browser::research_resume::ResumeReport, String>` |

#### [apps/desktop/src-tauri/src/commands/cache.rs](apps/desktop/src-tauri/src/commands/cache.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_cache_stats`](apps/desktop/src-tauri/src/commands/cache.rs#L34) | — | `CacheStats` |
| [`octavius_cache_clear`](apps/desktop/src-tauri/src/commands/cache.rs#L40) | — | `()` |
| [`octavius_cache_set_capacity`](apps/desktop/src-tauri/src/commands/cache.rs#L46) | `capacity` | `CacheStats` |
| [`octavius_cache_invalidate`](apps/desktop/src-tauri/src/commands/cache.rs#L54) | `from_ms` | `()` |
| [`octavius_cache_tier`](apps/desktop/src-tauri/src/commands/cache.rs#L61) | `time_ms` | `String` |

#### [apps/desktop/src-tauri/src/commands/captions.rs](apps/desktop/src-tauri/src/commands/captions.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_captions_probe`](apps/desktop/src-tauri/src/commands/captions.rs#L99) | — | `Result<serde_json::Value, String>` |
| [`octavius_captions_status`](apps/desktop/src-tauri/src/commands/captions.rs#L139) | `profile` | `Result<serde_json::Value, String>` |
| [`octavius_captions_download`](apps/desktop/src-tauri/src/commands/captions.rs#L147) | `profile`, `job_id` | `Result<serde_json::Value, String>` |
| [`octavius_captions_cancel_download`](apps/desktop/src-tauri/src/commands/captions.rs#L187) | `job_id` | `Result<(), String>` |
| [`octavius_captions_import`](apps/desktop/src-tauri/src/commands/captions.rs#L202) | `profile`, `role`, `path` | `Result<serde_json::Value, String>` |
| [`octavius_captions_generate`](apps/desktop/src-tauri/src/commands/captions.rs#L219) | `source_path`, `language`, `intensity`, `profile`, `words_per_line`, `job_id` | `Result<GenerateResult, String>` |
| [`octavius_captions_cancel_generate`](apps/desktop/src-tauri/src/commands/captions.rs#L326) | `job_id` | `Result<(), String>` |

#### [apps/desktop/src-tauri/src/commands/clipping.rs](apps/desktop/src-tauri/src/commands/clipping.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_clipping_start`](apps/desktop/src-tauri/src/commands/clipping.rs#L111) | `clip_id`, `language` | `Result<ClippingStartResult, String>` |
| [`octavius_clipping_cancel`](apps/desktop/src-tauri/src/commands/clipping.rs#L250) | `job_id` | `Result<(), String>` |
| [`octavius_clipping_status`](apps/desktop/src-tauri/src/commands/clipping.rs#L261) | `job_id` | `Result<ClippingStatusDto, String>` |
| [`octavius_clipping_results`](apps/desktop/src-tauri/src/commands/clipping.rs#L274) | `clip_id` | `Result<Option<crate::commands::clipping_dto::ClipSetDto>, String>` |
| [`octavius_clipping_delete`](apps/desktop/src-tauri/src/commands/clipping.rs#L338) | `clip_id` | `Result<(), String>` |

#### [apps/desktop/src-tauri/src/commands/clipping_import.rs](apps/desktop/src-tauri/src/commands/clipping_import.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_clipping_import`](apps/desktop/src-tauri/src/commands/clipping_import.rs#L20) | `clip_id`, `candidate_ids`, `expected_revision` | `Result<ClippingImportResult, String>` |

#### [apps/desktop/src-tauri/src/commands/dispatch.rs](apps/desktop/src-tauri/src/commands/dispatch.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_dispatch`](apps/desktop/src-tauri/src/commands/dispatch.rs#L164) | `command`, `mds_trace_id`, `mds_parent_span_id` | `Result<bool, String>` |
| [`octavius_dispatch_fenced`](apps/desktop/src-tauri/src/commands/dispatch.rs#L920) | `transaction_id`, `expected_fence`, `command`, `mds_trace_id`, `mds_parent_span_id` | `Result<FencedDispatchResponse, crate::error_envelope::CommandErrorEnvelope>` |
| [`octavius_dispatch_batch_fenced`](apps/desktop/src-tauri/src/commands/dispatch.rs#L835) | `transaction_id`, `expected_fence`, `commands` | `Result<FencedDispatchResponse, crate::error_envelope::CommandErrorEnvelope>` |
| [`octavius_project_envelope`](apps/desktop/src-tauri/src/commands/dispatch.rs#L876) | — | `Result<octavius_app::dispatch_fenced::ProjectEnvelope, crate::error_envelope::CommandErrorEnvelope>` |
| [`octavius_transaction_status`](apps/desktop/src-tauri/src/commands/dispatch.rs#L885) | `transaction_id`, `expected_fence`, `commands` | `Result<octavius_app::dispatch_fenced::ReceiptLookup, crate::error_envelope::CommandErrorEnvelope>` |
| [`octavius_undo`](apps/desktop/src-tauri/src/commands/dispatch.rs#L451) | — | `bool` |
| [`octavius_redo`](apps/desktop/src-tauri/src/commands/dispatch.rs#L470) | — | `bool` |
| [`octavius_batch_begin`](apps/desktop/src-tauri/src/commands/dispatch.rs#L492) | — | `()` |
| [`octavius_batch_end`](apps/desktop/src-tauri/src/commands/dispatch.rs#L502) | — | `()` |
| [`octavius_batch_cancel`](apps/desktop/src-tauri/src/commands/dispatch.rs#L524) | `restore` | `()` |
| [`octavius_undo_redo_state`](apps/desktop/src-tauri/src/commands/dispatch.rs#L815) | — | `UndoRedoState` |
| [`octavius_clipboard_copy`](apps/desktop/src-tauri/src/commands/dispatch.rs#L582) | `clip_ids` | `bool` |
| [`octavius_clipboard_paste`](apps/desktop/src-tauri/src/commands/dispatch.rs#L589) | `playhead_ms` | `bool` |
| [`octavius_clipboard_cut`](apps/desktop/src-tauri/src/commands/dispatch.rs#L605) | `clip_ids` | `bool` |
| [`octavius_effect_copy`](apps/desktop/src-tauri/src/commands/dispatch.rs#L619) | `clip_id`, `effect_ids` | `bool` |
| [`octavius_effect_copy_all`](apps/desktop/src-tauri/src/commands/dispatch.rs#L628) | `clip_id` | `bool` |
| [`octavius_effect_paste`](apps/desktop/src-tauri/src/commands/dispatch.rs#L634) | `clip_id` | `bool` |
| [`octavius_keyframe_add`](apps/desktop/src-tauri/src/commands/dispatch.rs#L640) | `clip_id`, `property`, `time_ms`, `value`, `interpolation`, `keyframe_id` | `bool` |
| [`octavius_keyframe_update`](apps/desktop/src-tauri/src/commands/dispatch.rs#L666) | `clip_id`, `property`, `keyframe_id`, `value`, `interpolation` | `bool` |
| [`octavius_keyframe_remove`](apps/desktop/src-tauri/src/commands/dispatch.rs#L690) | `clip_id`, `property`, `keyframe_id` | `bool` |
| [`octavius_keyframe_move`](apps/desktop/src-tauri/src/commands/dispatch.rs#L710) | `clip_id`, `property`, `keyframe_id`, `time_ms` | `bool` |
| [`octavius_mask_add`](apps/desktop/src-tauri/src/commands/dispatch.rs#L732) | `clip_id`, `mask`, `effect_id` | `bool` |
| [`octavius_mask_update`](apps/desktop/src-tauri/src/commands/dispatch.rs#L752) | `clip_id`, `mask_id`, `mask`, `effect_id` | `bool` |
| [`octavius_mask_remove`](apps/desktop/src-tauri/src/commands/dispatch.rs#L774) | `clip_id`, `mask_id`, `effect_id` | `bool` |
| [`octavius_shape_add`](apps/desktop/src-tauri/src/commands/dispatch.rs#L795) | `clip`, `track_id` | `Result<bool, String>` |
| [`octavius_track_mask`](apps/desktop/src-tauri/src/commands/dispatch.rs#L329) | `payload` | `Result<serde_json::Value, String>` |
| [`octavius_track_mask_cancel`](apps/desktop/src-tauri/src/commands/dispatch.rs#L428) | `request_id` | `bool` |

#### [apps/desktop/src-tauri/src/commands/export.rs](apps/desktop/src-tauri/src/commands/export.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_export_start`](apps/desktop/src-tauri/src/commands/export.rs#L879) | `output_path`, `asset_dir`, `fps`, `fps_num`, `fps_den`, `width`, `height`, `container`, `codec`, `audio_codec`, `quality`, `range_in_ms`, `range_out_ms`, `config`, `mds_trace_id`, `mds_parent_span_id` | `Result<String, String>` |
| [`octavius_export_capabilities`](apps/desktop/src-tauri/src/commands/export.rs#L1479) | — | `Result<ner_muxer::capabilities::CapabilitiesSnapshot, String>` |
| [`octavius_export_status`](apps/desktop/src-tauri/src/commands/export.rs#L1512) | — | `Vec<ExportJob>` |
| [`octavius_export_cancel`](apps/desktop/src-tauri/src/commands/export.rs#L1487) | `job_id` | `bool` |
| [`octavius_export_clear`](apps/desktop/src-tauri/src/commands/export.rs#L1518) | — | `()` |
| [`octavius_export_save`](apps/desktop/src-tauri/src/commands/export.rs#L1536) | `job_id`, `suggested_name` | `Result<Option<String>, String>` |

#### [apps/desktop/src-tauri/src/commands/mask_intel.rs](apps/desktop/src-tauri/src/commands/mask_intel.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_mask_segment_frame`](apps/desktop/src-tauri/src/commands/mask_intel.rs#L171) | `clip_id`, `mask_id`, `time_ms`, `prompts` | `Result<SegmentFrameResponse, String>` |
| [`octavius_mask_store_selection_matte`](apps/desktop/src-tauri/src/commands/mask_intel.rs#L86) | `input` | `Result<StoredSelectionMatte, String>` |
| [`octavius_mask_refine_matte`](apps/desktop/src-tauri/src/commands/mask_intel.rs#L306) | `input` | `Result<Vec<u8>, String>` |
| [`octavius_mask_track_sequence`](apps/desktop/src-tauri/src/commands/mask_intel.rs#L425) | `input` | `Result<TrackSequenceResponse, String>` |
| [`octavius_mask_invalidate_range`](apps/desktop/src-tauri/src/commands/mask_intel.rs#L813) | `mask_id`, `from_micros`, `direction` | `usize` |

#### [apps/desktop/src-tauri/src/commands/mattes.rs](apps/desktop/src-tauri/src/commands/mattes.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_matte_stage_begin`](apps/desktop/src-tauri/src/commands/mattes.rs#L372) | `set_id`, `version`, `width`, `height`, `format`, `fps`, `total_frames`, `expected_pts_us` | `Result<MatteStageBegin, String>` |
| [`octavius_matte_stage_append`](apps/desktop/src-tauri/src/commands/mattes.rs#L387) | `staging_id`, `pts_us`, `data_base64` | `Result<usize, String>` |
| [`octavius_matte_stage_finish`](apps/desktop/src-tauri/src/commands/mattes.rs#L400) | `staging_id` | `Result<MatteStageFinished, String>` |
| [`octavius_matte_stage_abort`](apps/desktop/src-tauri/src/commands/mattes.rs#L418) | `staging_id` | `Result<bool, String>` |
| [`octavius_matte_preview_sync`](apps/desktop/src-tauri/src/commands/mattes.rs#L410) | `force` | `Result<bool, String>` |

#### [apps/desktop/src-tauri/src/commands/mds.rs](apps/desktop/src-tauri/src/commands/mds.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_mds_start`](apps/desktop/src-tauri/src/commands/mds.rs#L24) | `output_root`, `profile`, `scenario_id`, `auto_idle_throttle`, `deep_window_ms`, `event_buffer_capacity`, `capture_visual_state` | `Result<serde_json::Value, String>` |
| [`octavius_mds_stop`](apps/desktop/src-tauri/src/commands/mds.rs#L61) | — | `Result<serde_json::Value, String>` |
| [`octavius_mds_pause`](apps/desktop/src-tauri/src/commands/mds.rs#L72) | — | `Result<serde_json::Value, String>` |
| [`octavius_mds_resume`](apps/desktop/src-tauri/src/commands/mds.rs#L80) | — | `Result<serde_json::Value, String>` |
| [`octavius_mds_flush`](apps/desktop/src-tauri/src/commands/mds.rs#L89) | `timeout_ms` | `Result<serde_json::Value, String>` |
| [`octavius_mds_mark`](apps/desktop/src-tauri/src/commands/mds.rs#L107) | `label`, `detail` | `Result<bool, String>` |
| [`octavius_mds_annotate`](apps/desktop/src-tauri/src/commands/mds.rs#L117) | `label`, `detail` | `Result<bool, String>` |
| [`octavius_mds_snapshot`](apps/desktop/src-tauri/src/commands/mds.rs#L128) | `reason` | `Result<serde_json::Value, String>` |
| [`octavius_mds_request_deep`](apps/desktop/src-tauri/src/commands/mds.rs#L135) | `duration_ms` | `Result<serde_json::Value, String>` |
| [`octavius_mds_status`](apps/desktop/src-tauri/src/commands/mds.rs#L144) | — | `serde_json::Value` |
| [`octavius_mds_alloc_ids`](apps/desktop/src-tauri/src/commands/mds.rs#L157) | — | `serde_json::Value` |
| [`octavius_mds_alloc_span`](apps/desktop/src-tauri/src/commands/mds.rs#L166) | — | `serde_json::Value` |
| [`octavius_mds_clock_sync`](apps/desktop/src-tauri/src/commands/mds.rs#L97) | — | `serde_json::Value` |
| [`octavius_mds_record_events`](apps/desktop/src-tauri/src/commands/mds.rs#L176) | `events` | `serde_json::Value` |
| [`octavius_mds_record_interaction`](apps/desktop/src-tauri/src/commands/mds.rs#L187) | `kind`, `event` | `serde_json::Value` |
| [`octavius_mds_note_runtime_activity`](apps/desktop/src-tauri/src/commands/mds.rs#L220) | — | `bool` |
| [`octavius_mds_record_visual_state`](apps/desktop/src-tauri/src/commands/mds.rs#L232) | `record` | `Result<serde_json::Value, String>` |
| [`octavius_mds_analyze`](apps/desktop/src-tauri/src/commands/mds.rs#L243) | `dir` | `Result<serde_json::Value, String>` |
| [`octavius_mds_registry`](apps/desktop/src-tauri/src/commands/mds.rs#L251) | — | `serde_json::Value` |
| [`octavius_mds_self_check`](apps/desktop/src-tauri/src/commands/mds.rs#L267) | `output_root` | `Result<serde_json::Value, String>` |

#### [apps/desktop/src-tauri/src/commands/media.rs](apps/desktop/src-tauri/src/commands/media.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_probe_media`](apps/desktop/src-tauri/src/commands/media.rs#L141) | `path` | `ProbeResult` |
| [`octavius_pick_media`](apps/desktop/src-tauri/src/commands/media.rs#L220) | — | `Option<String>` |
| [`octavius_assets_init`](apps/desktop/src-tauri/src/commands/media.rs#L241) | — | `Result<String, String>` |
| [`octavius_import_media`](apps/desktop/src-tauri/src/commands/media.rs#L646) | `path` | `Result<ImportResult, String>` |
| [`octavius_prepare_relink_media`](apps/desktop/src-tauri/src/commands/media.rs#L728) | `path`, `expected_epoch` | `Result<PreparedRelinkResult, String>` |
| [`octavius_cancel_import`](apps/desktop/src-tauri/src/commands/media.rs#L790) | — | `()` |
| [`octavius_extract_audio`](apps/desktop/src-tauri/src/commands/media.rs#L1158) | `path`, `in_ms`, `out_ms` | `Result<ImportResult, String>` |
| [`octavius_ingest_blob_start`](apps/desktop/src-tauri/src/commands/media.rs#L835) | `file_name` | `Result<String, String>` |
| [`octavius_ingest_blob_chunk`](apps/desktop/src-tauri/src/commands/media.rs#L891) | `upload_id`, `chunk_base64` | `Result<u64, String>` |
| [`octavius_ingest_blob_abort`](apps/desktop/src-tauri/src/commands/media.rs#L918) | `upload_id` | `Result<bool, String>` |
| [`octavius_ingest_blob_finish`](apps/desktop/src-tauri/src/commands/media.rs#L979) | `upload_id` | `Result<ImportResult, String>` |
| [`octavius_ingest_blob_status`](apps/desktop/src-tauri/src/commands/media.rs#L1069) | `upload_id` | `crate::models::BlobFinishStatus` |
| [`octavius_drop_media`](apps/desktop/src-tauri/src/commands/media.rs#L1457) | `intent` | `Result<DropMediaResult, String>` |
| [`octavius_get_media`](apps/desktop/src-tauri/src/commands/media.rs#L1496) | — | `Vec<MediaRowView>` |
| [`octavius_media_slot_metrics`](apps/desktop/src-tauri/src/commands/media.rs#L1516) | — | `serde_json::Value` |
| [`octavius_timeline_metrics`](apps/desktop/src-tauri/src/commands/media.rs#L1523) | — | `serde_json::Value` |
| [`octavius_record_timeline_metric`](apps/desktop/src-tauri/src/commands/media.rs#L1530) | `stage`, `elapsed_ms`, `clip_id` | `()` |
| [`octavius_media_slot_metrics_reset`](apps/desktop/src-tauri/src/commands/media.rs#L1541) | — | `()` |

#### [apps/desktop/src-tauri/src/commands/playback.rs](apps/desktop/src-tauri/src/commands/playback.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_playback_play`](apps/desktop/src-tauri/src/commands/playback.rs#L150) | — | `Result<PlaybackTransport, String>` |
| [`octavius_playback_pause`](apps/desktop/src-tauri/src/commands/playback.rs#L181) | — | `PlaybackTransport` |
| [`octavius_playback_stop`](apps/desktop/src-tauri/src/commands/playback.rs#L194) | — | `PlaybackTransport` |
| [`octavius_playback_seek`](apps/desktop/src-tauri/src/commands/playback.rs#L205) | `time_ms`, `origin` | `PlaybackTransport` |
| [`octavius_playback_step_frame`](apps/desktop/src-tauri/src/commands/playback.rs#L229) | `direction` | `PlaybackTransport` |
| [`octavius_playback_set_rate`](apps/desktop/src-tauri/src/commands/playback.rs#L236) | `rate` | `PlaybackTransport` |
| [`octavius_playback_set_loop`](apps/desktop/src-tauri/src/commands/playback.rs#L244) | `enabled`, `in_ms`, `out_ms` | `PlaybackTransport` |
| [`octavius_playback_get_transport`](apps/desktop/src-tauri/src/commands/playback.rs#L256) | — | `PlaybackTransport` |
| [`octavius_playback_tick`](apps/desktop/src-tauri/src/commands/playback.rs#L270) | `dt_ms` | `PlaybackTransport` |
| [`octavius_playback_sync_from_store`](apps/desktop/src-tauri/src/commands/playback.rs#L283) | `playhead_ms`, `playing`, `rate` | `PlaybackTransport` |

#### [apps/desktop/src-tauri/src/commands/preview.rs](apps/desktop/src-tauri/src/commands/preview.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_preview_diagnostics`](apps/desktop/src-tauri/src/commands/preview.rs#L42) | — | `PreviewDiagnosticsView` |
| [`octavius_evaluate_scene`](apps/desktop/src-tauri/src/commands/preview.rs#L246) | `time_ms` | `EvaluatedSceneView` |
| [`octavius_evaluate_scene_at_playhead`](apps/desktop/src-tauri/src/commands/preview.rs#L256) | — | `EvaluatedSceneView` |
| [`octavius_render_frame`](apps/desktop/src-tauri/src/commands/preview.rs#L560) | `time_ms`, `width`, `height`, `req_id`, `reason`, `still_quality`, `frontend_timing` | `Result<RenderedFrameView, String>` |
| [`octavius_cancel_export_preview`](apps/desktop/src-tauri/src/commands/preview.rs#L549) | `req_id` | `()` |
| [`octavius_preview_readback`](apps/desktop/src-tauri/src/commands/preview.rs#L737) | `expected_sequence` | `Result<PreviewReadbackView, String>` |
| [`octavius_preview_config`](apps/desktop/src-tauri/src/commands/preview.rs#L773) | `enabled`, `width`, `height`, `rendering_profile` | `Result<PreviewConfigResponse, String>` |
| [`octavius_preview_get_config`](apps/desktop/src-tauri/src/commands/preview.rs#L798) | — | `PreviewConfig` |
| [`octavius_preview_perf_snapshot`](apps/desktop/src-tauri/src/commands/preview.rs#L825) | — | `Result<serde_json::Value, String>` |
| [`octavius_preview_perf_export`](apps/desktop/src-tauri/src/commands/preview.rs#L846) | `file_name` | `Result<serde_json::Value, String>` |
| [`octavius_preview_perf_reset`](apps/desktop/src-tauri/src/commands/preview.rs#L875) | — | `Result<serde_json::Value, String>` |
| [`octavius_preview_diag`](apps/desktop/src-tauri/src/commands/preview.rs#L950) | — | `serde_json::Value` |
| [`octavius_preview_decode_diagnosis`](apps/desktop/src-tauri/src/commands/preview.rs#L1027) | `enabled` | `()` |

#### [apps/desktop/src-tauri/src/commands/preview_stream.rs](apps/desktop/src-tauri/src/commands/preview_stream.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_preview_attach_stream`](apps/desktop/src-tauri/src/commands/preview_stream.rs#L29) | `channel` | `Result<PreviewStreamBinding, String>` |
| [`octavius_preview_detach_stream`](apps/desktop/src-tauri/src/commands/preview_stream.rs#L100) | `context_id` | `Result<(), String>` |
| [`octavius_preview_stream_status`](apps/desktop/src-tauri/src/commands/preview_stream.rs#L122) | — | `Result<bool, String>` |
| [`octavius_preview_ack`](apps/desktop/src-tauri/src/commands/preview_stream.rs#L147) | `context_id`, `sequence` | `Result<serde_json::Value, String>` |
| [`octavius_preview_fetched`](apps/desktop/src-tauri/src/commands/preview_stream.rs#L132) | `context_id`, `sequence` | `Result<(), String>` |
| [`octavius_preview_presentation_status`](apps/desktop/src-tauri/src/commands/preview_stream.rs#L218) | — | `Result<serde_json::Value, String>` |

#### [apps/desktop/src-tauri/src/commands/project.rs](apps/desktop/src-tauri/src/commands/project.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_new_project`](apps/desktop/src-tauri/src/commands/project.rs#L22) | `name` | `Result<serde_json::Value, String>` |
| [`octavius_project_io_begin`](apps/desktop/src-tauri/src/commands/project.rs#L72) | `operation` | `Result<Option<ProjectIoBeginResponse>, String>` |
| [`octavius_project_save`](apps/desktop/src-tauri/src/commands/project.rs#L151) | `token` | `Result<ProjectIo, String>` |
| [`octavius_project_save_copy`](apps/desktop/src-tauri/src/commands/project.rs#L167) | `token` | `Result<ProjectIo, String>` |
| [`octavius_project_save_current`](apps/desktop/src-tauri/src/commands/project.rs#L179) | — | `Result<Option<ProjectIo>, String>` |
| [`octavius_project_load`](apps/desktop/src-tauri/src/commands/project.rs#L273) | `token` | `Result<serde_json::Value, String>` |
| [`octavius_project_hydrate`](apps/desktop/src-tauri/src/commands/project.rs#L373) | `project` | `Result<serde_json::Value, String>` |
| [`octavius_get_project`](apps/desktop/src-tauri/src/commands/project.rs#L549) | — | `Result<serde_json::Value, String>` |
| [`octavius_store_revision`](apps/desktop/src-tauri/src/commands/project.rs#L560) | — | `u64` |
| [`octavius_store_fence`](apps/desktop/src-tauri/src/commands/project.rs#L566) | — | `octavius_app::dispatch_fenced::RevisionFence` |

#### [apps/desktop/src-tauri/src/commands/scopes.rs](apps/desktop/src-tauri/src/commands/scopes.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_compute_scopes`](apps/desktop/src-tauri/src/commands/scopes.rs#L30) | `expected_sequence` | `Result<NativeScopeData, String>` |

#### [apps/desktop/src-tauri/src/commands/snap.rs](apps/desktop/src-tauri/src/commands/snap.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_snap_begin`](apps/desktop/src-tauri/src/commands/snap.rs#L96) | `clips`, `playhead_ms` | `Result<u64, String>` |
| [`octavius_snap_evaluate`](apps/desktop/src-tauri/src/commands/snap.rs#L119) | `session_id`, `desired_ms`, `clip_duration_ms`, `pixels_per_ms`, `exclude_clip_id`, `track_id`, `snap_enabled`, `allow_overlap` | `Result<SnapEvaluateOut, String>` |
| [`octavius_snap_end`](apps/desktop/src-tauri/src/commands/snap.rs#L164) | `session_id` | `bool` |

#### [apps/desktop/src-tauri/src/commands/source_monitor.rs](apps/desktop/src-tauri/src/commands/source_monitor.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_source_open`](apps/desktop/src-tauri/src/commands/source_monitor.rs#L29) | `asset_id`, `restore_position_ms` | `Result<SourceOpenResult, String>` |
| [`octavius_source_close`](apps/desktop/src-tauri/src/commands/source_monitor.rs#L272) | `session_id` | `Result<(), String>` |
| [`octavius_source_play`](apps/desktop/src-tauri/src/commands/source_monitor.rs#L288) | `session_id`, `rate` | `Result<SourceClockSnapshot, String>` |
| [`octavius_source_pause`](apps/desktop/src-tauri/src/commands/source_monitor.rs#L335) | `session_id` | `Result<SourceClockSnapshot, String>` |
| [`octavius_source_seek`](apps/desktop/src-tauri/src/commands/source_monitor.rs#L356) | `session_id`, `position_ms` | `Result<SourceClockSnapshot, String>` |
| [`octavius_source_step_frame`](apps/desktop/src-tauri/src/commands/source_monitor.rs#L385) | `session_id`, `frames` | `Result<SourceClockSnapshot, String>` |

#### [apps/desktop/src-tauri/src/commands/source_stream.rs](apps/desktop/src-tauri/src/commands/source_stream.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_source_status`](apps/desktop/src-tauri/src/commands/source_stream.rs#L15) | `session_id` | `Result<serde_json::Value, String>` |
| [`octavius_source_attach_stream`](apps/desktop/src-tauri/src/commands/source_stream.rs#L70) | `channel` | `Result<PreviewStreamBinding, String>` |
| [`octavius_source_detach_stream`](apps/desktop/src-tauri/src/commands/source_stream.rs#L103) | `context_id` | `Result<(), String>` |
| [`octavius_source_ack`](apps/desktop/src-tauri/src/commands/source_stream.rs#L130) | `context_id`, `sequence` | `Result<serde_json::Value, String>` |
| [`octavius_source_fetched`](apps/desktop/src-tauri/src/commands/source_stream.rs#L118) | `context_id`, `sequence` | `Result<(), String>` |

#### [apps/desktop/src-tauri/src/commands/system.rs](apps/desktop/src-tauri/src/commands/system.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_ping`](apps/desktop/src-tauri/src/commands/system.rs#L10) | — | `String` |
| [`octavius_clock_anchor`](apps/desktop/src-tauri/src/commands/system.rs#L18) | — | `serde_json::Value` |
| [`octavius_versions`](apps/desktop/src-tauri/src/commands/system.rs#L25) | — | `Versions` |
| [`octavius_runtime_status`](apps/desktop/src-tauri/src/commands/system.rs#L37) | — | `RuntimeStatus` |
| [`octavius_system_telemetry`](apps/desktop/src-tauri/src/commands/system.rs#L57) | — | `Result<serde_json::Value, String>` |
| [`octavius_resource_telemetry_start`](apps/desktop/src-tauri/src/commands/system.rs#L64) | — | `serde_json::Value` |
| [`octavius_resource_telemetry_stop`](apps/desktop/src-tauri/src/commands/system.rs#L75) | — | `serde_json::Value` |
| [`octavius_resource_telemetry_summary`](apps/desktop/src-tauri/src/commands/system.rs#L82) | — | `Result<serde_json::Value, String>` |
| [`octavius_resource_telemetry_export`](apps/desktop/src-tauri/src/commands/system.rs#L104) | `file_name` | `Result<serde_json::Value, String>` |
| [`octavius_perf_snapshot`](apps/desktop/src-tauri/src/commands/system.rs#L160) | — | `std::collections::HashMap<String, u64>` |
| [`octavius_clock_probe`](apps/desktop/src-tauri/src/commands/system.rs#L155) | — | `u64` |

#### [apps/desktop/src-tauri/src/commands/track_forward.rs](apps/desktop/src-tauri/src/commands/track_forward.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_track_forward_selection`](apps/desktop/src-tauri/src/commands/track_forward.rs#L21) | `anchor_clip_id`, `origin_ms`, `all_tracks` | `Result<Vec<String>, String>` |

#### [apps/desktop/src-tauri/src/commands/vcs.rs](apps/desktop/src-tauri/src/commands/vcs.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_vcs_current_state`](apps/desktop/src-tauri/src/commands/vcs.rs#L132) | — | `Result<VcsStateReport, String>` |
| [`octavius_vcs_save_version`](apps/desktop/src-tauri/src/commands/vcs.rs#L169) | `message`, `description`, `thumbnail_base64` | `Result<SaveVersionResponse, String>` |
| [`octavius_vcs_get_graph`](apps/desktop/src-tauri/src/commands/vcs.rs#L243) | — | `Result<GraphView, String>` |
| [`octavius_vcs_list_versions`](apps/desktop/src-tauri/src/commands/vcs.rs#L252) | — | `Result<Vec<CommitSummary>, String>` |
| [`octavius_vcs_compare_versions`](apps/desktop/src-tauri/src/commands/vcs.rs#L261) | `base_commit_id`, `target_commit_id` | `Result<SemanticDiffReport, String>` |
| [`octavius_vcs_switch_branch`](apps/desktop/src-tauri/src/commands/vcs.rs#L285) | `target_branch_id` | `Result<Option<serde_json::Value>, String>` |
| [`octavius_vcs_create_branch`](apps/desktop/src-tauri/src/commands/vcs.rs#L333) | `name`, `from_commit_id`, `color` | `Result<BranchRef, String>` |
| [`octavius_vcs_restore_version`](apps/desktop/src-tauri/src/commands/vcs.rs#L350) | `commit_id`, `create_new_version` | `Result<serde_json::Value, String>` |
| [`octavius_vcs_preview_version`](apps/desktop/src-tauri/src/commands/vcs.rs#L372) | `commit_id` | `Result<serde_json::Value, String>` |
| [`octavius_vcs_historical_export`](apps/desktop/src-tauri/src/commands/vcs.rs#L386) | `commit_id`, `output_path`, `asset_dir`, `fps`, `width`, `height`, `container`, `codec`, `audio_codec`, `quality` | `Result<String, String>` |
| [`octavius_vcs_combine_branches`](apps/desktop/src-tauri/src/commands/vcs.rs#L451) | `source_commit_id`, `resolutions`, `expected_head_commit_id` | `Result<CombineResponse, VcsCommandError>` |
| [`octavius_vcs_revert_commit`](apps/desktop/src-tauri/src/commands/vcs.rs#L807) | `commit_id`, `resolutions`, `expected_head_commit_id` | `Result<VcsDeltaResponse, VcsCommandError>` |
| [`octavius_vcs_cherry_pick`](apps/desktop/src-tauri/src/commands/vcs.rs#L825) | `source_commit_id`, `resolutions`, `expected_head_commit_id` | `Result<VcsDeltaResponse, VcsCommandError>` |
| [`octavius_vcs_list_milestones`](apps/desktop/src-tauri/src/commands/vcs.rs#L843) | — | `Result<Vec<MilestoneRef>, VcsCommandError>` |
| [`octavius_vcs_render_dependency_manifest`](apps/desktop/src-tauri/src/commands/vcs.rs#L853) | — | `Result<RenderManifest, VcsCommandError>` |
| [`octavius_vcs_verify_render_dependencies`](apps/desktop/src-tauri/src/commands/vcs.rs#L873) | `request` | `Result<ManifestVerificationReport, VcsCommandError>` |
| [`octavius_vcs_create_milestone`](apps/desktop/src-tauri/src/commands/vcs.rs#L499) | `commit_id`, `name`, `description`, `color`, `is_protected` | `Result<MilestoneRef, String>` |
| [`octavius_vcs_delete_milestone`](apps/desktop/src-tauri/src/commands/vcs.rs#L518) | `milestone_id` | `Result<(), String>` |
| [`octavius_vcs_rollback_branch`](apps/desktop/src-tauri/src/commands/vcs.rs#L533) | `branch_id`, `target_commit_id` | `Result<serde_json::Value, String>` |
| [`octavius_vcs_scan_recovery`](apps/desktop/src-tauri/src/commands/vcs.rs#L555) | — | `Result<Vec<RecoveryCandidate>, String>` |
| [`octavius_vcs_recover_candidate`](apps/desktop/src-tauri/src/commands/vcs.rs#L567) | `candidate_path` | `Result<serde_json::Value, String>` |
| [`octavius_vcs_discard_recovery_candidate`](apps/desktop/src-tauri/src/commands/vcs.rs#L606) | `candidate_path` | `Result<bool, String>` |
| [`octavius_vcs_trigger_recovery_snapshot`](apps/desktop/src-tauri/src/commands/vcs.rs#L622) | — | `Result<bool, String>` |
| [`octavius_vcs_history_page`](apps/desktop/src-tauri/src/commands/vcs.rs#L905) | `anchor`, `offset`, `limit` | `Result<Vec<DagIndexEntry>, VcsCommandError>` |
| [`octavius_vcs_update_milestone`](apps/desktop/src-tauri/src/commands/vcs.rs#L919) | `milestone_id`, `name`, `description`, `protected` | `Result<MilestoneRef, VcsCommandError>` |
| [`octavius_vcs_unprotect_milestone`](apps/desktop/src-tauri/src/commands/vcs.rs#L937) | `milestone_id` | `Result<MilestoneRef, VcsCommandError>` |
| [`octavius_vcs_verify_integrity`](apps/desktop/src-tauri/src/commands/vcs.rs#L950) | — | `Result<IntegrityReport, VcsCommandError>` |
| [`octavius_vcs_garbage_collect`](apps/desktop/src-tauri/src/commands/vcs.rs#L960) | `grace_period_secs`, `dry_run` | `Result<GcReport, VcsCommandError>` |
| [`octavius_vcs_list_blocking_transactions`](apps/desktop/src-tauri/src/commands/vcs.rs#L972) | — | `Result<Vec<BlockingTransactionSummary>, VcsCommandError>` |
| [`octavius_vcs_abandon_conflict`](apps/desktop/src-tauri/src/commands/vcs.rs#L982) | `txn_id` | `Result<bool, VcsCommandError>` |
| [`octavius_vcs_resolve_conflict`](apps/desktop/src-tauri/src/commands/vcs.rs#L1004) | `txn_id`, `resolved_project` | `Result<serde_json::Value, VcsCommandError>` |

#### [apps/desktop/src-tauri/src/historical_preview.rs](apps/desktop/src-tauri/src/historical_preview.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_vcs_preview_begin`](apps/desktop/src-tauri/src/historical_preview.rs#L205) | `project`, `commit_id` | `Result<PreviewStreamBinding, String>` |
| [`octavius_vcs_preview_frame`](apps/desktop/src-tauri/src/historical_preview.rs#L214) | `time_ms`, `width`, `height` | `Result<HistoricalPreviewFrameAck, String>` |
| [`octavius_vcs_preview_end`](apps/desktop/src-tauri/src/historical_preview.rs#L229) | — | `Result<(), String>` |

#### [apps/desktop/src-tauri/src/preview_render/commands.rs](apps/desktop/src-tauri/src/preview_render/commands.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_preview_render_set_enabled`](apps/desktop/src-tauri/src/preview_render/commands.rs#L24) | `enabled` | `Result<(), String>` |
| [`octavius_preview_render_generate`](apps/desktop/src-tauri/src/preview_render/commands.rs#L42) | `from_ms`, `to_ms`, `tier` | `Result<String, String>` |
| [`octavius_preview_render_cancel`](apps/desktop/src-tauri/src/preview_render/commands.rs#L71) | `job_id` | `Result<(), String>` |
| [`octavius_preview_render_status`](apps/desktop/src-tauri/src/preview_render/commands.rs#L83) | — | `Result<PreviewRenderStatusWire, String>` |
| [`octavius_preview_render_clear`](apps/desktop/src-tauri/src/preview_render/commands.rs#L129) | — | `Result<(), String>` |

#### [apps/desktop/src-tauri/src/preview_surface/commands.rs](apps/desktop/src-tauri/src/preview_surface/commands.rs)

| Command | Caller arguments (Rust names) | Return type |
|---|---|---|
| [`octavius_preview_surface_status`](apps/desktop/src-tauri/src/preview_surface/commands.rs#L8) | — | `PreviewSurfaceStatus` |
| [`octavius_preview_surface_attach`](apps/desktop/src-tauri/src/preview_surface/commands.rs#L14) | — | `Result<PreviewSurfaceStatus, String>` |
| [`octavius_preview_surface_set_bounds`](apps/desktop/src-tauri/src/preview_surface/commands.rs#L23) | `x`, `y`, `width`, `height`, `occlusions`, `clip` | `Result<PreviewSurfaceStatus, String>` |
| [`octavius_preview_surface_set_visible`](apps/desktop/src-tauri/src/preview_surface/commands.rs#L45) | `visible` | `Result<PreviewSurfaceStatus, String>` |
| [`octavius_preview_surface_set_overlay`](apps/desktop/src-tauri/src/preview_surface/commands.rs#L79) | `overlay` | `Result<(), String>` |
| [`octavius_preview_surface_mask_input`](apps/desktop/src-tauri/src/preview_surface/commands.rs#L55) | `session`, `cancel` | `Result<(), String>` |
| [`octavius_preview_surface_detach`](apps/desktop/src-tauri/src/preview_surface/commands.rs#L98) | — | `Result<PreviewSurfaceStatus, String>` |
| [`octavius_preview_surface_geometry_proof`](apps/desktop/src-tauri/src/preview_surface/commands.rs#L107) | `x`, `y`, `width`, `height` | `Result<win32::GeometryProof, String>` |
