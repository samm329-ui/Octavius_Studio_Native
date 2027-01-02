# Supplied diagram assessment

Diagram 1 is the attachment beginning with “Editing interface” and “Project and preview” in one subgraph. Diagram 2 is the attachment beginning with “Editing interface” and “Native command and project state” as separate subgraphs. The verdicts assess the arrow as labeled, including its direction.

**Valid** means the relationship exists at the indicated abstraction. **Partial** means a real relationship is missing an intermediary, condition or distinction. **Incorrect** means the stated relationship is reversed, misidentified or unsupported as a general path. See [execution traces](execution-traces.md) for linked implementation evidence.

## Diagram 1

| Supplied arrow | Verdict | Actual relationship |
| --- | --- | --- |
| User → workspace, edits project | Valid | The workspace mounts the editor and controls. |
| Workspace → native bridge, sends commands | Partial | Components call the dispatch facade or specialized clients. Some UI state stays local. |
| Panels → bridge, requests preview | Partial | Panels dispatch edits and specialized operations. Preview refresh often follows a revision change rather than a direct render request. |
| Timeline → bridge, submits edits | Valid | Timeline uses dispatch helpers and transport clients. |
| Bridge → Tauri commands, invokes | Valid | The adapter uses injected Tauri invoke. Event subscriptions use the event plugin. |
| Tauri commands → editor state, updates | Partial | Commands access managed AppState and the locked Store. The UI projection is separately refreshed. |
| Tauri commands → preview renderer, queues | Partial | Render-relevant commits invalidate preview state; the worker consumes snapshots. Still and preview-render requests have separate scheduling. |
| Handlers → project operations, applies changes | Partial | Dispatch handlers call Store methods and the core reducer. Other commands perform specialized operations. The diagram omits the edge from registered commands to handlers. |
| Handlers → project model, creates project | Valid | Project creation and hydration construct or replace the Store project through project commands. |
| Handlers → playback engine, refreshes playback | Partial | Transport commands and state methods coordinate transport. Content edits invalidate render snapshots; the playback clock and audio session are separate owners. |
| Project operations → model, updates | Valid | Store dispatch reduces commands against the project model. |
| Project operations → versioned timeline, tracks revisions | Partial | Store revisions and undo history advance on edits. Persistent VCS commits are separate explicit operations. |
| Preview renderer → playback engine, renders preview | Partial | Shell preview code calls PreviewRenderContext in the playback crate. The transport PlaybackEngine is not the sole renderer. |
| Preview renderer → media engine, reads media | Partial | Render contexts use cached FrameProvider objects and decoder implementations. A generic craft-media call does not describe the complete path. |
| Playback engine → media decoder, decodes | Partial | The preview render context and source paths use providers. Playback transport alone does not decode every frame. |
| Playback engine → audio engine, streams | Partial | Shell transport/clock coordinates AudioSession and its output sink, with conditional audio clock mastery. |
| Native audio reader → audio engine, reads audio frames | Incorrect | The reader is a lower-level implementation under craft-audio. The consuming audio path opens/reads it when applicable. |
| Player monitor → bridge, subscribes to preview | Partial | Native program monitor reports geometry and visibility. A separate source/canvas stream can subscribe via IPC. |
| Player monitor → playback engine, displays frames | Incorrect | Native presentation draws the rendered texture to a child surface. The monitor is a consumer, not the playback engine's display function. |
| Export runtime → effect evaluation, evaluates effects | Valid | The export loop evaluates the frozen project per frame, including animated properties and effects. |
| Export runtime → render pipeline, runs | Valid | The job calls RenderPipeline after evaluation. |
| Export runtime → audio export, renders audio | Valid | Offline mixing is part of export. |
| Render pipeline → GPU renderer, renders GPU frames | Partial | GPU execution is conditional; CPU fallback or rejection depends on backend and required features. |
| Render pipeline → media decoder, decodes media | Partial | Renderer requests frames from provider interfaces; concrete decoder selection is indirect. |
| Render pipeline → mask processing, processes masks | Partial | Masks may be evaluated/composited using staged matte providers. The linked ONNX C header is an API declaration, not the processing stage. |
| Effect evaluation → render protocol, records performance | Incorrect | perf.rs defines protocol data. Profiling and tracing are recorded at execution stages, not an evaluation-to-protocol processing call. |
| Effect evaluation → font registry, resolves fonts | Partial | Preview/export build renderer font stores from project font metadata and cached font bytes. The linked registry is only part of that path. |
| Effect evaluation → noise reduction, reduces noise | Incorrect | RNNoise and audio-lab processing belong to audio paths. Video effect evaluation does not generally invoke noise reduction. |
| Audio export → render protocol, records performance | Partial | Audio and runtime stages can report metrics using shared profiling infrastructure. The protocol type is not the recorder. |

## Diagram 2

| Supplied arrow | Verdict | Actual relationship |
| --- | --- | --- |
| User → workspace, edits project | Valid | The editor workspace hosts the interactive UI. |
| Panels → bridge, sends editor commands | Valid | Content clients route commands through the native dispatch path. Local controls and specialized commands also exist. |
| Timeline → bridge, commits changes | Valid | Timeline actions use the dispatch facade and separate transport operations. |
| AI workflows → bridge, requests project actions | Partial | AI tools use scoped dispatch and approval logic for edits, while provider calls and browser/research tools use separate clients. |
| Bridge → editor commands, dispatches | Valid | Tauri invoke targets registered command handlers. |
| Editor commands → project state, updates | Valid | Fenced dispatch validates inputs and mutates the native Store through the reducer. |
| Editor commands → timeline history, tracks | Partial | Undo/redo lives in Store history. Durable VCS requires explicit VCS operations and separate storage. |
| Editor commands → native host, hosts operations | Incorrect | The host registers and executes commands. Commands do not host the host. |
| Player monitor → bridge, requests preview | Valid | UI requests stills, reports native surface geometry and uses transport clients. |
| Player monitor → preview renderer, displays frames | Incorrect | Renderer produces pixels/textures; the native presenter or an explicitly attached canvas displays them. |
| Preview renderer → playback engine, renders preview | Partial | Shell calls the playback crate's render context, not necessarily its transport engine. |
| Playback engine → media codecs, decodes | Partial | Frame providers used by the renderer perform decoding. The linked craft-media crate is not the complete decoder implementation. |
| Playback engine → audio engine, streams audio | Partial | The shell coordinates AudioSession, output devices and clock state. Offline audio mixing is separate. |
| Native host → project model, supplies project | Valid | AppState holds Store and provides a frozen project to consumers. |
| Effect application → project model, evaluates effects | Partial | Edits mutate canonical effect state in the reducer. Frame evaluation reads projected state and renderer executes effects. These are different operations. |
| Export runtime → render pipeline, renders output | Valid | The runtime's frame loop calls RenderPipeline. |
| Export runtime → export evaluation, evaluates project | Valid | EvaluationEngine evaluates job-local state at each output time. |
| Export runtime → audio export, renders audio | Valid | The runtime mixes offline audio for the export window. |
| Render pipeline → GPU rendering, renders frames | Partial | GPU is a conditional backend with CPU paths and GPU-required failure cases. |
| Render pipeline → export evaluation, evaluates frames | Incorrect | The runtime evaluates first and passes the evaluated frame to the renderer. |
| Render pipeline → export decoding, decodes media | Partial | The pipeline requests decoded frames through provider interfaces. |
| Audio export → performance protocol, records | Partial | Profiling code records stages. Protocol definitions describe the data. |
| Export evaluation → performance protocol, records | Partial | Runtime instrumentation wraps evaluation. A protocol type alone does not record events. |
| Playback engine → audio export, renders audio streaming | Incorrect | Live playback uses the audio session and device sink. Offline export renders or streams a mix independently. |

## Link and grouping findings

The supplied click targets resolve to existing local paths in this working tree. Existence does not validate their labels. The mask link points to an ONNX Runtime C header, the performance link points to protocol definitions, and the render.rs link points to a shell worker rather than the complete renderer. The first diagram has a disconnected command-handler node. The second has a disconnected AI workflow ingress from the workspace and mixes project-model and host concerns into the export group. Both omit revision notifications, acknowledgements, cancellation, native presentation and the separate source monitor path.
