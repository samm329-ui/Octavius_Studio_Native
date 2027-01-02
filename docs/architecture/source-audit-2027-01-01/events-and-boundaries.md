# Events and failure boundaries

The [event index](event-index.tsv) lists literal occurrences and locations. These names are notification contracts, not frame-processing stages. The table groups them by their role in the source. A literal alone does not prove that an emitter is active.

| Event names after the `octavius://` prefix | Producer and consumer boundary |
| --- | --- |
| project-changed | Shell publishes a revision and changed slices after a content revision advances. The UI revision mirror rejects older revisions and refreshes projections. |
| vcs-changed | VCS commands notify history UI after version operations. A restore can also publish project-changed. |
| playback-tick, playback-anchor, playback-ended | Playback clock publishes transport information to the native transport client. These events do not carry the live program's pixel data. |
| preview-surface-state | Native surface reports attachment, geometry and presentation status to the UI geometry host. |
| preview-mask-pointer | Native surface interaction reports pointer input for mask editing to the UI. |
| preview-frame | The UI retains a named compatibility event constant. The current live program delivery loop presents to the native surface and does not emit this as its frame transport. |
| preview-render-status | Preview-render service reports status for separately requested preview-render work. |
| export-progress, export-done | Export worker or watchdog reports job progress and terminal outcome to export clients. A job can be cancelled or fail before publishing output. |
| captions-model-event, captions-progress | Caption commands report model or generation work to caption clients. Importing generated captions into the project is a separate edit. |
| clipping-progress, clipping-done | Background clipping worker reports work and results. Project import is a separate command. |
| mask-track-progress | Mask tracking reports background progress. Matte staging and project mutations have separate ownership. |
| browser-download, browser-event, browser-host-state, browser-model, browser-tab-event | Browser/research commands and host lifecycle report browser state to the browser-agent UI. The embedded research browser is separate from the editor WebView. |
| mds-state | Diagnostics report instrumentation state. It is separate from project state. |

## Boundaries that can fail independently

### Edit acceptance

An invoke can fail after the host may have committed the command. The native content router checks the transaction receipt before treating that outcome as unknown. A rejected command need not emit project-changed, so the facade has explicit reconciliation paths. A successful receipt does not mean the UI has already refreshed its projection.

### Playback and presentation

Transport can advance while a frame is unavailable. The render worker checks generation and revision; delivery also checks presentation identity and deadlines. Program video opening is GStreamer-only in the current provider factory. A failed provider is reported and is not silently replaced by FFmpeg there. The native presenter requires a GPU texture. A CPU-rendered frame or an unavailable surface cannot be presented by that native sink. The live delivery loop releases rejected frames without sending them to the source canvas.

The program component currently renders a geometry host and status overlays. Some comments describe an alternate WebGPU canvas, but the component does not mount it. The source monitor does mount the WebGPU canvas. Disabling or failing native presentation therefore requires checking actual program behavior on the target machine.

### Export

The queued job owns a frozen project, its settings and a cancellation token. The runtime can reject unsupported GPU-required features, fail on missing staged mattes, or fail to decode or encode. Output is staged and validated before publication. The watchdog can settle a job as failed before a late worker returns. Check terminal events and output validation together.

### Audio

An audio device can be unavailable, a session can be preparing, or a live buffer can underrun. Audio clock mastery is conditional on session readiness. The offline mixer writes a bounded-window mix to a temporary file and does not use device playback as an export source. Test source-monitor audio and program audio separately.

### Persistence and versioning

Project serialization, native undo history and persistent VCS commits have different boundaries. A project save can fail without creating a version commit. A branch restore can be rejected when the project fence has changed. Historical preview uses its own context and may restrict edits.

## Verification gaps

The audit did not run a desktop session, GPU benchmark, codec matrix or crash test. Source inspection cannot establish actual GPU availability, audio latency, frame cadence, memory pressure or visual parity. For runtime qualification, exercise play, scrub, seek, multitrack transitions, text and masks, audio device changes, export cancellation and save/reload on the target Windows hardware. Compare the actual render backend and presentation counters, not just the GPU initialization log.
