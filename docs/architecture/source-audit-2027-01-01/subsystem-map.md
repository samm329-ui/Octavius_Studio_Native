# Subsystem map

This map distinguishes a crate's responsibility from a verified live execution path. The [manifest index](crate-index.tsv) and [path dependency index](crate-dependencies.tsv) show compile-time relationships, including development and target-specific dependencies. A dependency is not proof that a function executes. The [execution traces](execution-traces.md) identify the runtime edges.

## Editor and host

| Area | Ownership and data boundary |
| --- | --- |
| Editor shell and layout | React mounts panels, the timeline and monitor. Selection, focus, menus and geometry include local presentation state. Native boot hydration and driver installation are coordinated in editor.tsx. |
| Timeline and panels | Timeline interactions construct commands. Clip placement, trims, selection, snapping and drag previews use UI hooks and specialized commands. Committed content goes through the facade; gesture batches group related mutations. |
| Native bridge | The facade, native content router, invoke adapter, revision mirror and projection transactions are separate modules. Tauri commands return receipts or results. Events notify subscribers. The project envelope carries authoritative state. |
| Desktop shell | AppState owns Store, transport, rendering resources, queues, provider caches and service handles. The command registration macro defines the exposed surface. A registered command may be diagnostic or unused by the current UI. |
| Program monitor | The UI provides layout and input. Native presentation uses a Win32 child and GPU surface when active. Still rendering, source-monitor stream and explicit readback have distinct contracts. |
| Source monitor | Independent source review state and source transport feed a canvas through source commands and a stream. Source review is not the program timeline clock. |
| Export workspace | UI chooses settings and subscribes to job events. Shell validates and freezes the project. Runtime runs the export independently of the live render worker. |
| AI and research | React owns conversation, tool selection and scoped edit orchestration. Native gateway owns provider transport and credential operations. Browser/research services and media acquisition have distinct commands and lifecycle. |
| Media and interchange | Media import, probing, proxy generation, waveform preparation and relinking are service operations. Connector source contains package and interchange writers. These paths are not required for every render. |

## Engine crates

| Crate | Responsibility |
| --- | --- |
| octavius-core | Project model, commands, reducer, history, selectors, time, keyframes, effects, text, captions and mask data. Canonical editing is distinct from raster execution. |
| octavius-app | Stateful Store, fenced dispatch, receipts, batch and undo operations, persistence, media and timeline operations, export job management. |
| octavius-playback | Transport engine, scene projection and render context, frame caches, audio session, device sink and audio projection. The shell coordinates these components. |
| octavius-format | Project format and migration support used by persistence and versioning. |
| octavius-vcs | Version graph, commits, branches, comparison, recovery and restoration. Persistent version operations are separate from undo history. |
| octavius-media | Media records and media-related domain operations. File decoding is delegated through provider boundaries. |
| octavius-preview-cache | Preview cache data structures and policy. The shell also has its own scheduling, snapshot and delivery state. |
| octavius-captions | Caption generation and model integration. Editing and file planning also use core and shell commands. |
| octavius-clipping | Clip discovery and clipping domain work, invoked through background commands. Import into a project is a separate step. |
| octavius-audio-lab-core | Audio Lab processing capabilities. The shell exposes audio-lab operations. |
| craft-audio | Audio format reading, buffers, conversion and related utilities. A reader is selected by the audio path for supported formats. |
| craft-media | Media container and source utilities used by audio and media operations. |
| craft-xml | XML support for interchange-related operations. |
| soundcraft-dsp | DSP primitives used by audio processing. |
| rnnoise | Noise suppression implementation used by audio processing, not video effect evaluation. |

## Rendering and export crates

| Crate | Responsibility |
| --- | --- |
| ner-protocol | Shared settings, data contracts, resource and performance types. Types do not schedule work. |
| ner-snapshot | Export-oriented project and audio snapshot structures. |
| ner-evaluation | Time-dependent frame evaluation, clip selection, transitions and cursor planning. Produces evaluated frames for rendering. |
| ner-effects | Effect definitions and evaluation helpers used by the rendering stack. |
| ner-renderer | Raster orchestration, CPU rendering, compositing, text and font handling, effect execution, GPU integration and backend selection. |
| ner-gpu | GPU resources, render operations and surface presentation. Native presentation is a separate operation from rasterization. |
| ner-render-graph | Render graph representation and planning used by renderer/runtime paths. |
| ner-decoder | Frame-provider contracts, image, GStreamer and FFmpeg streaming implementations, asset resolution and audio providers. The caller selects the factory. |
| ner-color | Pixel formats and color conversions at processing boundaries. |
| ner-curves | Curve and interpolation operations. |
| ner-curves-wasm | WebAssembly bindings for curves. Presence in the workspace does not establish use by native playback. |
| ner-mask-intel | Matte and mask inference/provider integration. Rendering can consume staged matte data. |
| ner-audio | Offline audio mixing and processing for export and shared audio paths. |
| ner-encoder | Encoding-related implementation and codec configuration. |
| ner-muxer | Output container, streaming encode/mux and sequence publishing paths. |
| ner-preflight | Export validation and readiness checks. |
| ner-runtime | Job execution, frame loop, audio phase, progress and output publication. Shell export commands call its pipeline. |
| ner-forensic | Diagnostic and forensic helpers used by rendering and evaluation. |
| octavius-mds | Diagnostic event schemas and registry. Instrumentation emits observations independently of project mutation. |
| trimora-bootstrap | Separate bootstrap package in the export tree. Its manifest alone does not establish a desktop editor runtime path. |
