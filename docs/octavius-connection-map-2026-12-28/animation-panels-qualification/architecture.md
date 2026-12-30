# Architecture and panel behavior

## Shared surface

`layout/sidebar-panels.tsx` mounts `panels/transition-panel.tsx`. That component hosts the Transitions, Keyframes and Curve tabs. A keyframe focus request selects the Keyframes tab, and selecting a transition selects the Transitions tab. The separate `panels/keyframe-editor-strip.tsx` opens through the `timeline-keyframe-editor-toggle` window event handled in `layout/editor-areas.tsx`.

Paths below are relative to `apps/editor-ui/src/features/editor/` unless stated otherwise.

## Keyframes

`panels/keyframe-panel.tsx` selects the active clip, or the first selected clip when no single active clip exists. It discovers animated properties from `store/use-keyframe-store.ts`, groups them and shares property/key selection through `store/use-keyframe-selection.ts`. The playhead is timeline time in milliseconds. The panel subtracts `clip.display.from` for local time and adds it back when seeking to a key. Add samples the selected property's current value at local time. Delete uses selected keys on the active clip or a key near the playhead. The strip and effect controls are additional editing surfaces.

The store updates its local keyframe bag, notifies subscribers and synchronizes the editor projection. Add, remove, move, value and interpolation changes have dedicated native endpoints. Handle and preset edits use whole-track commands. Per-key failures attempt to restore the prior local track only while the applied track is still current. Gesture batching has a separate `createGestureBatch` instance. Volume and effect-property edits also request audio keyframe synchronization.

## Curve

`curves/graph/curve-tab.tsx` reads the active clip and shared property selection, sorts keys and selects an adjacent pair. It provides a graph, pair navigation, presets, parameter controls, node editing and clipboard Bezier data. Discrete properties and non-monotonic presets for time remapping/playback rate have guards. The tab uses `curves/use-curve-staging.ts` for staged handle and preset changes.

The staging hook coalesces draft track writes through the unified animation-frame scheduler. In the native shell it opens a projection transaction tied to a native revision, previews locally and commits a `SET_KEYFRAME_TRACK` batch on Apply. It requests reconciliation after commit or cancellation. Outside the native shell it uses the editor batch mechanism. Node add/delete instead use the keyframe store and gesture batching. Reset and Revert have distinct handlers and should be tested separately.

## Transitions

`panels/adopted-transition-panel.tsx` chooses a visual target, searches for the next same-track clip, chooses BETWEEN or OUT, checks duplicates and overlap, then dispatches `APPLY_TRANSITION`. It waits for the editor store to contain the result before showing success and selecting it. This wait is a projection check, not by itself proof of a native receipt. The browser excludes pending-kernel entries from application. The host kind and defaults come from the transition catalogs.

`panels/transition-panel.tsx` edits selected transition duration, alignment, easing, reverse and typed parameters, removes it, or resets parameters. It dispatches editor commands. `timeline/use-transition-resize.ts` provides a separate drag path with a local draft and revision-bound native commit. Rust `octavius-core/src/reducer/transitions.rs` validates visual clip types, same-track pairing, duplicates and overlap, clamps duration to available handles and rejects durations below 0.5 ms. The caller's transition ID is retained when supplied.

## Native and rendering boundaries

`bridge/dispatch-facade.ts` applies an optimistic local command and routes content edits through `bridge/native-content-driver.ts`. Native authority suppresses local undo history. The fenced route tracks receipts and reconciles declined or uncertain render-affecting edits. Dedicated keyframe endpoints instead return a boolean through their own native commands. Native `commands/dispatch.rs::dispatch_content` dispatches under the store lock, clears frame coverage on application, supersedes relevant Preview work and emits a project-changed event when revision advances.

After a successful `UPDATE_CLIP`, `syncCommittedClipAudio` routes finite `details.volume` and `details.pan` values to the live audio synchronization helpers. It also runs after successful batch dispatch. This covers that command shape; track controls and structural audio changes require their own traces. Native audio parameter commands validate a session token under the transport gate. Device output has not been verified here.

The event is `octavius://project-changed`, emitted in `apps/desktop/src-tauri/src/models.rs` and listened to by `bridge/native-revision-mirror.ts`. `bridge/native-authority-hydrate.ts` reconciles the project and hydrates the keyframe store, with a fresh Preview request available during reconciliation. Preview work can be superseded by later edits. The native scene bridge in `rust/engine/crates/octavius-playback/src/scene.rs` maps canonical tracks and transitions into render state. `octavius-core/src/keyframes.rs` maps tracks to the shared `ner_curves` sampler and to typed snapshot data. Export snapshot conversion lives in `rust/export/crates/snapshot/src/project_state.rs`; transition backend selection and fallback policy are in `rust/export/crates/runtime/src/pipeline.rs`. The GPU executor handles transition render nodes in `rust/export/crates/gpu/src/executor/core.rs`.

The current program monitor uses the native swapchain as its sole presentation sink. `apps/desktop/src-tauri/src/preview_loop/delivery.rs` drops unsuccessful native presents. It does not send the program frame to a WebView fallback. Explicit snapshot and export-inspection PNG requests remain separate. Native overlay ownership can hide the program surface, as described in the [native presentation status](../PREVIEW/PREVIEW_NATIVE_ONLY_STATUS.md). Older ORPV fallback descriptions are superseded for this path.

These are source paths. The physical Preview surface, decoded frames and exported audio/video have not been measured in this audit.
