# Marker drag loses the final pointer position

**Defective** In the mounted marker pin, a 30 px move followed by release
before the next animation frame leaves the marker at 4600.274 ms. At
0.11390625 px/ms the requested position is 4863.649 ms. The local state,
native project and saved file all retain the old position.

With a 100 ms wait before release, the same move reaches 4863.649 ms in
all three places. The [runtime trace](timeline-drag-stage.log) also verifies
Add Marker at the ruler playhead, label, notes and color editing, cancel,
deletion and native undo restoring the edited marker.

## Boundary and cause

`panels/timeline-markers.tsx::MarkerPin` stores the latest mouse delta and
queues an animation-frame update. Its mouseup handler cancels the queued
callback without applying the latest delta. The first incorrect output is
the missing final marker update in the UI gesture. Native persistence
correctly retains the state it was given.

## Correction specification

On release, cancel the scheduled frame and commit the latest pointer position
once. Keep the preview updates coalesced. Specify cancellation and unmount
behavior and group the gesture into one native undo transaction. Check rapid
release, delayed release, pointer leaving the surface, and native rejection.
Verify the final marker time in local state, native state and the saved file.

The [runner](run-timeline-drag-stage.py) dispatches synthetic mouse events to
the production mounted pin and uses the Tauri MockRuntime IPC server. It
does not measure physical pointer latency or WebView presentation.
