# Control inventory

This inventory describes source handlers. Desktop availability and actual rendering remain unverified. Paths are relative to `apps/editor-ui/src/features/editor/`.

| Surface | Control or interaction | Behavior |
| --- | --- | --- |
| `panels/keyframe-panel.tsx` | Clip and property selection | Reads active clip and discovered animated properties; shared selection chooses the property displayed by Curve. |
| Same | Previous / next key | Finds a key in the selected property scope, selects it and seeks to clip start plus local key time. |
| Same | Add / delete | Samples the property at the local playhead for add. Delete removes selected keys on the active clip or a key near the playhead. |
| Same | Expand keyframe editor | Emits `timeline-keyframe-editor-toggle` to open the strip. Collapsing the local display changes UI state. |
| `panels/keyframe-editor-strip.tsx` | Add, delete, previous, next | Edits or navigates clip keys through the shared store. Zoom, fit, resize and close control the editor view. |
| `panels/components/keyframe-timeline-lane.tsx` | Click / double-click lane | Selects property and seeks on click; double-click adds a sampled value at snapped local time. |
| Same | Drag diamond | Snaps against siblings and frame grid, moves keys and wraps the drag in a history gesture. Cancel/unmount closes the gesture through cancellation. |
| `curves/graph/curve-tab.tsx` | Property, pair and view selection | Chooses a track and adjacent pair; view modes change graph presentation. No content mutation is needed for navigation. |
| Same | Preset and parameter controls | Stage an easing preset or parameters for the active pair or each pair. Time-remap and playback-rate presets are restricted to monotonic ones. |
| `curves/graph/curve-graph.tsx` | Drag handles | Converts pointer coordinates to normalized graph values and stages handle updates. Handle editing is limited to value view. |
| Same | Double-click graph / node controls | Adds a node on the interpolated curve. The tab prevents deleting endpoints or reducing the track below two keys through its node delete handler. |
| `curves/graph/curve-tab.tsx` | Copy / paste, Apply / Reset / Revert | Clipboard carries Bezier text. Paste stages both handles. Apply commits the draft, Reset stages the committed track and Revert cancels the batch. |
| `panels/adopted-transition-panel.tsx` | Search and apply | Filters catalog entries and applies a supported host kind to the selected visual clip, pairing the next eligible same-track clip or using an outgoing edge. Pending-kernel entries cannot be applied. |
| `panels/transition-panel.tsx` | Duration, alignment, easing, reverse | Dispatches `UPDATE_TRANSITION` with the changed field. Available controls depend on selected transition and catalog definition. |
| Same | Advanced parameters, reset, remove, back | Parameter widgets merge typed values into `params`; reset restores catalog defaults. Remove dispatches removal and clears selection. Back clears selection. |
| `timeline/use-transition-resize.ts` | Resize transition edge | Previews duration locally on mouse move, commits at mouseup against a revision fence, and cancels on Escape, blur or unmount. |
| `panels/effect-controls-panel.tsx` and `panels/components/effect-keyframe-control.tsx` | Animation focus | Requests keyframe panel focus for a clip/property when enabling or opening animation. The shared focus store selects the Keyframes tab. |

The color-grading curve controls under `panels/components/lumetri-color/` are a separate surface. This audit covers temporal keyframe curves and their animated properties, not the color curve editing engine itself.
