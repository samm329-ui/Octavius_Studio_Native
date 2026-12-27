# Additional control traces

These are source traces for specific controls. Native receipts, actual presentation and reopened values still require desktop qualification. The control index includes conditional and hidden instances.

| Control | UI and state path | Native and evaluation boundary |
| --- | --- | --- |
| Motion Position X | `effect-controls/sections/motion-section.tsx:46-59` sends both the legacy `left` detail and transform `x`. `effect-controls-inner.tsx:42-72` throttles updates and dispatches to each selected clip. `effect-controls-panel.tsx:130-175` handles slider, numeric input, reset and keyframe controls. | `UPDATE_CLIP` and `updateTransform` enter the engine dispatch path. Drag begin/end use `player/effect-drag.ts` and `bridge/native-gesture-batch`. Check both stored representations, multi-selection, interruption and one undo entry. The batch ownership finding applies to independently overlapping legacy batches. |
| Position X stopwatch | `effect-controls-panel.tsx:97-119` adds or removes a key at clip-local playhead time. Removal wraps its operation in begin/end keyframe edit. | `store/use-keyframe-store.ts:584-635` updates the local track and calls `mirrorKeyframeOp`. At lines 270-320 the native per-key endpoint is asynchronous and a failed result can roll back. See [keyframe reconciliation](KEYFRAME_RECONCILIATION_FINDING.md). Compare the evaluated transform after receipt and reopen. |
| Keyframe panel previous/next | `panels/keyframe-panel.tsx:256-269,364-388` selects the property and key then seeks to clip display start plus key time. | Navigation changes selection and transport. Verify native presentation generation at the requested frame. |
| Keyframe panel add/delete | `panels/keyframe-panel.tsx:271-310,374-398` resolves the selected property, local time and key identity. | Uses the same per-key mirror path as the stopwatch. Test rejection, repeated edits and undo against the native track. |
| Audio volume in Effect Controls | `effect-controls-inner.tsx:51-64` selects audible targets, clamps to 0–200, dispatches clip details and calls `syncAudioClipVolume`. | Live audio parameter sync and project mutation are separate calls. Verify playback, saved value and offline mix after a failed or superseded mutation. |
| Import button | `panels/project-panel.tsx:798-823` picks a native path in the desktop shell and calls `handleFileUpload`; cancellation returns and pick failure can fall back to the hidden file input. | Follow the import path in [workflow traces](WORKFLOW_TRACES.md). Confirm registered asset identity, cancellation and project-switch behavior. |
| Add media to timeline | `panels/project-panel.tsx:825-858` uses `addVideoWithAudioExtraction` for video and `addFileToTimeline` otherwise. | The panel reports the helper result. Verify source ranges, linked audio, native acceptance and undo for both branches. |
| Source Monitor keyboard | `panels/source-monitor/SourceMonitor.tsx:178-215` ignores editable targets, checks session ownership, and maps J/K/L, I/O, arrows, comma and period to transport or placement actions. | Placement follows the [source overwrite trace](WORKFLOW_TRACES.md). Session replacement and stale close require the [ownership checks](SOURCE_MONITOR_OWNERSHIP.md). Verify focus arbitration with timeline shortcuts. |

The full enabled-control matrix remains open. This register adds representative paths and failure checks to the broader [panel checklist](PANEL_QUALIFICATION.md).

See [additional panel boundary traces](ADDITIONAL_PANEL_BOUNDARIES.md) for Audio Lab, rotoscope and video scopes.
