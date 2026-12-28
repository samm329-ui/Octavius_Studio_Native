# Command and event contracts

These are the wire shapes used by the registered routes, with optional fields omitted for clarity. Editor commands inside an IPC envelope use `type` and `payload`. The source types in `apps/editor-ui/src/features/editor/engine/engine-core/commands.ts` and `bridge/native-content-driver.ts` remain authoritative.

## Editing commands

| Route | Command and payload | Consumer and result |
|---|---|---|
| C08 | `octavius_keyframe_add` with `clipId, property, timeMs, value, interpolation, keyframeId` | `D/commands/dispatch.rs` builds `KeyframeAdd`; boolean result. Local update precedes result. |
| C08 | `octavius_keyframe_update` with `clipId, property, keyframeId, value, interpolation` | `KeyframeUpdate`; boolean result. Null optional fields leave the corresponding change unspecified. |
| C08 | `octavius_keyframe_move` with `clipId, property, keyframeId, timeMs` | `KeyframeMove`; interactive coalescing scoped to that key. Boolean result. |
| C08 | `octavius_keyframe_remove` with `clipId, property, keyframeId` | `KeyframeRemove`; boolean result. |
| C09/C10 | `SET_KEYFRAME_TRACK` with `{clipId, property, track}`; `SET_KEYFRAME_TRACKS` with `{clipId, tracks}` | General editor dispatch, or a fenced batch on staged Apply. Whole-track payload carries key data and interpolation metadata. Removal commands address the clip and property or property list. |
| C12/C13 | `APPLY_TRANSITION` with outgoing/incoming IDs, kind, durationMs, transitionId and optional alignment/easing/params/reverse/placement | Rust validates visual targets, track pairing, duplicate/overlap and duration/handles. Caller-generated ID is retained. Incoming ID can be null. |
| C13/C14 | `UPDATE_TRANSITION` with `{transitionId, changes}`; `REMOVE_TRANSITION` with `{transitionId}` | Changes can include durationMs, alignment, easing, params and reverse. Resize submits a revision-checked batch. |
| C27 | `UPDATE_EFFECT` with `{clipId, effectId, params}` | Applied-effect row merges dotted parameter paths before dispatch. Numeric audio changes also queue a session update. The effect's keyframe property path identifies the effect instance. |

## Fences and receipts

| API | Request | Response and failure |
|---|---|---|
| `octavius_dispatch_fenced` | `transactionId, expectedFence, command` | `applied, fence, receipt, changed`. Fence includes epoch and revision. Receipt records command tag, digest, base, result, outcome and optional ID mappings. A no-op is distinct from a committed change. |
| `octavius_dispatch_batch_fenced` | `transactionId, expectedFence, commands` | Same response family. Used by staged curve and transition resize commits. Precondition rejection prevents applying the batch. |
| `octavius_store_fence` | No payload | Current revision fence for the draft's base comparison. |
| `octavius_project_envelope` | No payload | `{fence, project}` for authoritative reconciliation. Reads are ordered behind queued edits in the projection recovery path. |
| `octavius_transaction_status` | Transaction ID, with batch context when applicable | Found receipt or unknown status. A lost response can be resolved from a receipt. Unavailable status requires a reread where supported. |

## Events and local notifications

| Signal | Producer → consumer | Payload and handling |
|---|---|---|
| `requestKeyframePanelFocus` | Effect controls → `use-keyframe-selection` subscribers → sidebar | `{clipId, property, seq}`. Local module state, no native request or acknowledgement. Repeated requests increment `seq`. |
| `timeline-keyframe-editor-toggle` | Keyframe panel / strip → `layout/editor-areas.tsx` | Window `CustomEvent` with boolean `detail` to open or close the strip. |
| Keyframe selection/store notifications | `use-keyframe-store` and `use-keyframe-selection` → React subscribers | Key references use clip ID, property and keyframe ID. Subscribers read current snapshots. Local notification can precede native acceptance. |
| `octavius://project-changed` | Native `models.rs` → revision mirror → editor subscribers | `revision, changed, audio_revision?`. Older/equal revisions are ignored. Editor invalidates Preview and notifies structural audio handling. The event carries no full project. |
| `octavius://playback-tick` / `octavius://playback-anchor` | Native clock → transport driver / anchor clock | Tick carries transport state; anchor supports local playhead motion. Sequence and intent guards reject stale transport updates. A final tick carries `playing=false` at end. The separate `playback-ended` emitter has no literal frontend listener in the inspected source. |

## Other native consumers

| Route | API and payload | Completion boundary |
|---|---|---|
| C19/C20 | `octavius_playback_seek` and `octavius_audio_session_seek` with `timeMs`; `octavius_render_frame` for on-demand Preview | Transport acknowledgement and presentation are separate. Playback uses native rendering; paused refresh coalesces requests. |
| C23/C24 | `octavius_audio_session_set_clip_keyframes` with `sessionToken, clipId, tracks`; `_set_clip_volume` with `sessionToken, clipId, volumePct`; `_set_clip_pan` with `sessionToken, clipId, pan`; `_set_effect_param` with `sessionToken, clipId, effectId, param, value` | Session ownership is validated under the native transport gate. Queue completion cannot prove audible output. |
| C25/C26 | `octavius_project_io_begin` with operation; save/load/save-copy use a token. `octavius_project_hydrate` takes project; `octavius_get_project` reads it. `octavius_undo` / `_redo` return boolean. | Load may return `{project, repairs}`. History rereads project after a successful native operation. File persistence and hydration are distinct. |
| C22 | `octavius_export_start` takes snapshot/config arguments; `octavius_export_status` and cancel manage jobs. `octavius_render_frame` with `reason: export-workspace-preview` and `reqId` requests a private still. | Job progress/done events and status recovery are separate from still PNG responses and program presentation. Empty PNG is rejected by the export client. |

The table lists request fields relevant to these routes. Native error types and optional diagnostic fields are defined in the source. See the [register](connection-register.md) for callers and ownership.
