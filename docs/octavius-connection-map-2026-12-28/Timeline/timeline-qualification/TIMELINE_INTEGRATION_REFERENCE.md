# Timeline integration reference

## Scope and reading guide

This is the source-level map of the Timeline and its adjacent surfaces. Paths below use these roots.

| Prefix | Repository path |
|---|---|
| T | `apps/editor-ui/src/features/editor/timeline/` |
| B | `apps/editor-ui/src/features/editor/bridge/` |
| E | `apps/editor-ui/src/features/editor/engine/` |
| P | `apps/editor-ui/src/features/editor/panels/` |
| V | `apps/editor-ui/src/features/editor/player/` |
| D | `apps/desktop/src-tauri/src/commands/` |
| R | `rust/engine/crates/octavius-core/src/` |
| A | `rust/engine/crates/octavius-app/src/` |

The entries describe reachable source paths where identified. Shared state links do not imply an IPC call for every render. The native and browser paths differ. Runtime and hardware evidence are tracked separately in the [test ledger](TIMELINE_TEST_EVIDENCE.md) and [release decision](TIMELINE_RELEASE_QUALIFICATION.md).

## State and command ownership

| State | Owner and consumers | Lifetime |
|---|---|---|
| Project clips, tracks, transitions, keyframes and markers | Rust store in desktop native-authority mode, projected into the TypeScript engine for interaction and presentation | Committed revision and project epoch |
| Pointer position, hover, drag ghosts, selection and viewport | React interaction hooks and frontend UI state | Gesture or UI lifetime; some UI commands also mirror to native |
| Clip geometry and source mapping | Project display and trim ranges, playback rate and reverse settings | Project edit; source and display time are distinct |
| Program playhead and playing state | Native transport; frontend receives transport snapshots and maintains display state | Native transport session |
| Audio mix and playback | Native audio session; live parameter updates carry session tokens | Installed audio session and project generation |
| Preview pixels | Native render and presentation path, driven by transport and project revisions | Render request and frame identity |
| Undo and redo | Native history in desktop authority mode; local history in web mode | Project history boundary |

## Editing and reconciliation routes

| ID | Route | Identity and failure handling |
|---|---|---|
| I01 | UI intent → command factory in E/commands → B/dispatch-facade.ts → local engine reducer → B/native-content-driver.ts → Tauri → Rust store | Single commands use fenced dispatch where supported. Native receipt determines acceptance. A decline requests reconciliation. UI-only commands stop locally. |
| I02 | Gesture draft → B/native-projection-transactions.ts → B/native-projection-commit.ts → native batch router → `octavius_dispatch_batch_fenced` → A/dispatch_fenced.rs | Draft identity, project generation and base revision prevent stale commits. The Rust batch rolls back on a declined command. Reconciliation waits for active drafts to settle. |
| I03 | B/command-mailbox.ts queues content operations → B/native-invoke.ts and native-event-bridge → Tauri | Critical edits and persistence use ordered mailbox work. Batch transaction IDs and fences support receipt lookup after uncertain responses. A timeout can leave the native outcome uncertain. |
| I04 | D/dispatch.rs → store mutation → `octavius://project-changed` → B/native-revision-mirror.ts → dependent refresh | Event carries revision and changed slices. The mirror ignores older revisions. A rejected edit may emit no change event, so recovery requests an authoritative envelope. |
| I05 | B/native-projection-transactions.ts → `octavius_project_envelope` through the mailbox → B/native-authority-hydrate.ts → `LOAD_PROJECT` and keyframe/clock/audio refresh | Reads are fenced against newer drafts and project changes. The frontend reloads canonical project content and resets local history. Preview and audio refresh have separate lifetimes. |
| I06 | Timeline ruler, playhead and playback controls → V/native-transport-driver.ts → `octavius_playback_*` → V/native-transport.ts event subscription | Native time drives program playback. Seek, step, play and pause return transport state; ticks update presentation. The audio driver receives related transport intents separately. |
| I07 | Project revision or paused seek → V/native-preview-revision.ts and native-preview-scrub → B/native-preview-render-client.ts and native presentation | Revision refresh is debounced. Preview rendering and surface attachment are separate paths. Correct project state alone cannot establish correct displayed pixels. |
| I08 | Timeline audio controls → B/audio-param-sync.ts → B/native-audio-transport.ts → D/audio.rs | Updates are coalesced by parameter. Sequence, context epoch, project generation and session token guard callbacks. Native handlers validate session ownership under the transport gate. |
| I09 | Timeline waveform or spectrogram → T/audio-data-loader.ts and native-waveform-client → native audio data, or web decode | Asset-keyed caches and pending requests avoid repeated work. Waveform tiles and spectrogram calculations have their own resources. Audio visualization is separate from playback output. |
| I10 | Timeline or Source Monitor → project edits → export workspace → render/tauri-export-adapter → `octavius_export_start` | Export submits a project snapshot and observes export progress/done events. Output parity requires frame and audio comparison. |

## Connected surfaces

| ID | Surface and source | Direction and payload | Ownership, recovery and evidence |
|---|---|---|---|
| C01 | Program Monitor, V/native-transport-driver.ts and native-preview-scrub | Timeline seek/play → transport; transport ticks and render results → monitor | Native clock and renderer own time and pixels. Revision refresh requests new frames. Presentation remains a separate qualification. |
| C02 | Source Monitor, P/source-monitor/source-edit.ts and source-monitor-store.ts | Source In/Out and patching → Timeline insert or overwrite | Source selection and clock remain separate. The edit builds placements, validates ownership and submits one fenced native batch. A successful native batch requests projection reconciliation. |
| C03 | Project Media, T/timeline-media-drop.ts, new-track-drop-resolver.ts, upload-store | Drag payload and target lane → placement | Resolver validates media group and target, optionally creates a track. Placement goes through `placeMediaDrop`. Inspect the result and remove a newly created lane on failure. Drop rollback needs runtime evidence. |
| C04 | Effect Controls, P/effect-controls-panel.tsx and effect-controls/ | Selection and playhead → controls, edits → clip effects and parameter commands | The controls resolve the active clip and selection from the engine. Project effects are canonical. Continuous audio parameters also use I08. An effect control change can invalidate preview. |
| C05 | Transition Panel, P/adopted-transition-panel.tsx and T/use-transition-resize.ts | Selected clip or transition → panel, duration edits → project transition | Resize previews locally and commits through a projection transaction. Escape and blur cancel drafts; rejected commits request reconciliation. |
| C06 | Keyframe Editor, P/keyframe-editor-strip.tsx and keyframe-panel.tsx | Selection and playhead → editor, keyframe edits → clip-local tracks | The strip resolves the active clip and property selection. Keyframe navigation seeks the playhead. Project keyframes own stored values. Split and overwrite partition tracks. Unsupported curves can reject edits. Audio automation may also update the session. |
| C07 | Text Properties, P/text-properties-panel.tsx | Active clip and selection → properties, UPDATE_CLIP or transform commands → clip data | The panel resolves selected IDs and merges nested effects before dispatch. Caption clips are directed to Subtitle controls. Typography and rendering belong to the text subsystem. Integration and export parity remain open. |
| C08 | Subtitles, P/subtitle-panel.tsx and subtitle-edit-panel.tsx | Selected caption IDs → subtitle controls; clip edits → shared project state | The panel resolves caption targets from selection and the active clip. The editor dispatches detail and transform updates. Timeline edits operate on shared clip geometry. Subtitle generation and placement algorithms remain separately owned. Runtime parity is unverified. |
| C09 | Timeline Markers, T/timeline-ruler-overlay.tsx and marker controls | Marker times and selection → ruler; marker actions → project commands | Marker and clip delete shortcuts have separate ownership in T/timeline-delete-ownership.ts. Verify focus and selected-marker behavior. |
| C10 | Audio Workspace, T/audio-range-gesture.ts and P/audio-workspace/ | Range and clip selection ↔ workspace; controls → session updates | Range selection is UI state. Parameter changes use I08, while structural edits require project/audio-plan updates. Device output remains unverified. |
| C11 | Audio Lab, P/audio-lab/AudioLabWrapper.tsx and AudioLabPanel.tsx | Selected clip and media → processing job; result → owned edit batch | Lab output must still match the originating project and clip. Ownership checks precede native commit. External job and audible results require separate evidence. |
| C12 | Rotoscope, P/rotoscope/ and rotoscope/integration.ts | Selected source clip → rotoscope workflow; resulting subject track and clips → Timeline | Track insertion is a project edit. Matte staging after hydration is asynchronous. The rotoscope subsystem owns matte production. |
| C13 | Video Scopes, P/video-scopes-panel/ and video-scopes/compute-scopes.ts | Preview frame capture → scope computation and display | The visible panel subscribes to playback and releases capture work when hidden. Timeline affects the composition through project edits. Actual frame identity requires runtime checks. |
| C14 | Export Workspace, render/tauri-export-adapter.ts and export-workspace/ | Project state and export settings → native export job, progress/done → workspace | Job identity separates export from live edits. The native adapter observes `octavius://export-progress` and `octavius://export-done`. Verify snapshot and output parity. |
| C15 | Captions, T/header.tsx and auto-caption-modal.tsx | Timeline action → caption job, result → project command batch | Job ID and project generation fence results before insertion. Caption generation and text rendering remain separately owned. |
| C16 | Preview cache, B/native-preview-render-client.ts and T/preview-render-bar.tsx | Project revisions → cache invalidation; cache status → render bar | Native cache owns generated segments. Generate, cancel, status and clear use dedicated IPC. Cache status does not establish visible frame correctness. |

## Verification boundaries

The focused tests cover selected planners, reducer behavior, callback ownership and reconciliation scheduling. The Rust fenced-batch test checks exact project restoration after rejection. A separate in-memory frontend check exercised the real hydration path with a simulated authoritative snapshot. These checks do not establish a live Tauri round trip.

The user reported successful desktop smoke operations. No per-operation screenshots, native receipts or measured timings accompanied that report. Playback, export parity, performance and live rollback remain open in the release decision.
