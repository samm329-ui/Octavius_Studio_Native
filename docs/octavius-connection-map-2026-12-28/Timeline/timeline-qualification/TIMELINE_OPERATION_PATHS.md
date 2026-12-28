# Timeline operation paths

Read the [integration reference](TIMELINE_INTEGRATION_REFERENCE.md) for path prefixes and route IDs. Each row describes the principal source path and its expected outcome. A source path can be inspected without the corresponding desktop behavior being qualified.

## Interaction and editing

| Operation | Execution path and logic | Outcome and evidence |
|---|---|---|
| Select | T/timeline-clip-interactions.ts → linked IDs from E/engine-core → SET_SELECTION | Updates selection for the clip and its linked group. Selection feeds effects, keyframes and other panels. Local UI state can also mirror to native. |
| Multi-select | T/clip-selection.ts → selectionAfterClipClick or toggleLinkedSelection → SET_SELECTION | Modifier clicks add or remove linked groups. Context clicks preserve an existing selection when appropriate. |
| Track Select Forward | T/timeline-clip-interactions.ts → E/track-forward-selection.ts → `octavius_track_forward_selection` or local computeTrackForwardSelection | Request identity, project generation and clip/track references prevent stale results replacing a newer selection. Native query errors fall back to the local computation. |
| Move | T/timeline-drag-session.ts → T/timeline-drag-manager.ts → MOVE_CLIP draft → RESOLVE_OVERWRITE → I02 | Pointer updates stay local until release. The native batch owns the move and overwrite together. Escape cancels. Rejected plans discard the partial command list. |
| Linked move | T/timeline-drag-manager.ts → moveLinkedClips → drag session → I02 | Linked members move together subject to track compatibility and locks. New-track drops may add paired tracks before moving clips. Check track membership after commit. |
| Trim | T/timeline-trim-handler.ts → TRIM_CLIP_EDGE → E/engine-core reducer → I02 | Pointer delta is quantized to sequence frames, then mapped to the source edge using rate and reverse. Release commits the final command; Escape cancels the draft. |
| Ripple trim | T/timeline-trim-handler.ts → TRIM_CLIP_EDGE with ripple flag → reducer and I02 | The reducer adjusts downstream geometry under the ripple policy. Check linked clips, locks and source windows. |
| Split | T/timeline-split-request.ts → E/split-guard.ts → SPLIT_CLIP → E/engine-core/split-keyframes.ts and reducer → native reducer R/reducer/clips.rs | Plan linked pieces and partition clip-local animation before mutation. Interactive split rejects unsupported curves with an explanation. Color splits and other entry points remain restricted. |
| Overwrite | T/timeline-overwrite.ts → local planner or RESOLVE_OVERWRITE → R/timeline_ops.rs | Covered neighbors are deleted, edge overlaps trimmed and interior overlaps split. Locked linked content rejects the operation. Compare boundaries, membership, keyframes and transitions. |
| Ripple delete | T/timeline-ripple-actions.ts → E/ripple-delete planner → RIPPLE_DELETE → R/ripple_delete/ | Preview the affected regions, tracks and linked clips. Confirmation checks the project has not changed and awaits native acceptance. Shift+Delete shares shortcut ownership with marker handling. |
| Snap | E/subsystems/snap-engine.ts → drag session | Local snap points include relevant boundaries and grid positions. Thresholds are derived from pixel distance and zoom. Magnetic locking uses hysteresis. Overlap may be allowed during the drag and resolved on release. |
| Transition placement | T/timeline-drop-helpers.ts → APPLY_TRANSITION → I01 | Resolve neighboring visual clips or an edge, validate target type and dispatch a transition command. A between transition and an edge transition have different endpoints. |
| Transition resize | T/use-transition-resize.ts → UPDATE_TRANSITION draft → I02 | Duration changes during pointer motion. Release commits once. Escape, blur or unmount cancel the draft. |
| Track changes | T/track-headers/ and add-tracks-modal.tsx / delete-track-modal.tsx → track commands → I01 or I02 | Track order, lock, visibility, mute and solo affect shared project state. Deleting a track can affect clips and dependent transitions. |
| Source insert | P/source-monitor/source-edit.ts → patching and range validation → T/source-insert.ts → owned native batch | Resolve enabled source streams to destination tracks. Insert shifts eligible unlocked clips, handles linked groups and removes transitions crossing the shift boundary. The source monitor keeps its own selection. |
| Source overwrite | P/source-monitor/source-edit.ts → add placements → T/timeline-overwrite.ts → owned native batch | Plan against the placed projection, then submit the complete edit under the captured project fence. Invalid or stale ownership rejects the edit. |
| Media drop | T/timeline.tsx → T/timeline-media-drop.ts → new-track-drop-resolver.ts → upload-store/placeMediaDrop | Resolve real lane or new-track band, validate media group and source range, then place media. Failure can remove a newly created preview track. Full native drop rollback remains open. |
| Copy and cut | T/timeline.tsx → T/clip-clipboard.ts and B/native-content-driver.ts clipboard calls | Local clipboard stores selected clips. Native copy is asynchronous. Cut also dispatches deletion. Verify copy completion and rejection behavior with real IPC. |
| Paste | T/timeline.tsx → native clipboard paste and project hydration, or local clipboard → ADD_CLIP batch | Native paste reads back the project. Local paste checks locked destinations and creates new IDs. An IPC failure can fall back locally, so uncertain outcomes need further qualification. |
| Clip context actions | T/timeline-context-menu-manager.tsx, clip-context-menu.tsx and useClipAdoptionActions.tsx → command factories and I01/I02 | Actions depend on selection, clip type and track locks. Labels, links, effects and speed changes affect different project fields. Check each action's enabled conditions. |
| Attribute operations | T/useClipAdoptionActions.tsx and menu-adoption/actions.ts → selected clip commands | Apply supported properties to the selected targets. Check linked membership, effect IDs and undo grouping for each action. |
| Undo | Native history controls and B/native-content-driver.ts → native history command → project hydration | Rust history is authoritative in desktop mode. Restore geometry, keyframes, transitions and track membership together. Web mode uses the local history. |
| Redo | Same history boundary → native redo → project hydration | Reapply the accepted edit. A declined redo must not create a phantom history entry. |

## Transport, display and resources

| Operation | Execution path and logic | Outcome and evidence |
|---|---|---|
| Layout | T/timeline-geometry-hook.ts → track positions, clip lookup and timeline dimensions | Uses display milliseconds and pixels per millisecond. Track groups and separator heights determine vertical positions. New-track preview is an overlay. |
| Virtualization | T/timeline-tracks-layer.tsx → viewport and overscan filter → T/items/timeline-clip.tsx | Above 40 clips, off-screen clips outside 400 px overscan can be unmounted. Selected and dragged clips remain mounted. Filtering still scans the clip list. |
| Scroll and follow | T/timeline-scroll-sync-hook.ts, scroll-sync.ts and timeline-follow.ts → viewport | Synchronize scroll presentation and follow policy. Scroll state affects hit testing and visible clips. |
| Ruler seek | T/ruler.tsx and timeline.tsx → SET_PLAYHEAD, driveNativeTransport and driveNativeAudio | Convert horizontal position to time. Native seek and audio intents have distinct execution paths. Check actual frame identity after the seek. |
| Playhead drag | T/playhead.tsx → native transport seek and audio seek | Drag updates the playhead and requests seeks. Native transport snapshots drive the playing clock. |
| Play, pause and frame step | T/timeline.tsx and header controls → V/native-transport-driver.ts → `octavius_playback_*` → V/native-transport.ts | Native playback owns the clock. Related audio intents use V/native-audio-driver.ts. Frame step is a native transport operation. |
| Preview refresh | B/native-revision-mirror.ts → V/native-preview-revision.ts → native-preview-scrub.ts and native surface host | Project changes schedule paused-frame refresh. A valid request and successful native render still need visible presentation verification. |
| Audio controls | B/audio-param-sync.ts → B/native-audio-transport.ts → D/audio.rs | Coalesce parameter changes and carry the installed session token. Reject stale callbacks and native ownership mismatches. Structural edits can require a new audio plan. |
| Waveform | T/items/audio-waveform.tsx → B/native-waveform-client.ts → native waveform peaks or audio data | Cache source tiles and render the visible region. Source identity and viewport influence reuse. Decode and cache costs need measurement. |
| Spectrogram | T/items/clip-spectrogram.tsx → T/audio-data-loader.ts and spectrogram-fft.ts | Load audio data and compute frequency display. The loader shares pending requests and caches decoded data. This does not prove audible playback. |
| Audio range | T/audio-range-gesture.ts → T/audio-range-overlay.tsx → Audio Workspace | Local pointer ranges select clip-relative or timeline ranges for audio tools. The overlay presents the selection. |
| Markers | T/timeline-ruler-overlay.tsx and marker controls → marker commands | Marker selection and delete ownership are separate from clip selection. Check T/timeline-delete-ownership.ts for keyboard arbitration. |
| Export | Export Workspace → render/tauri-export-adapter.ts → `octavius_export_start` → progress and completion events | Native export uses a project snapshot and output settings. Compare frames and audio at cuts, transitions and retimed clips. |
| Captions | T/header.tsx → caption job → owned command batch | Job and project generation are checked before inserting results. Caption generation and text placement remain separate subsystem responsibilities. |

## Time and identity checks

Display intervals use milliseconds. Clip-local keyframes are relative to the clip's display start. Source trim ranges describe media time and may differ under speed changes or reverse playback. Frame quantization uses sequence rate. Linked overwrite matching uses a strict difference below 0.5 ms at both display boundaries within the same link group.

The [connection reference](TIMELINE_INTEGRATION_REFERENCE.md) distinguishes native receipts, event-driven updates and local state. The [failure register](TIMELINE_FAILURE_REGISTER.md) records known gaps. A successful UI gesture alone does not establish the native project, output frame or audio state.
