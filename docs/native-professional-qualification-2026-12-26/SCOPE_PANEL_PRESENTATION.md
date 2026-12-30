# Video scopes presentation and source selection

## Paused layout and resize clear the canvases

**Defective in the mounted panel test.** The [headless run](scope-panel-layout.log)
mounts the production Video Scopes component and its real scope computation
and drawing functions. A controlled preview source delivers one frame while
paused. Changing the layout resets the canvas backing stores. All three
canvases become transparent and the capture count stays at one. A new frame
repaints them. Resizing the panel clears them again without a new capture.

The canvas width and height change during React rendering. The capture effect
depends on visibility, enabled scopes and playback state, and does not rerun
for layout or size changes. A paused preview may publish no further frame.
Repaint the last valid scope data whenever canvas geometry changes, or schedule
a capture after resizing. Keep the frame identity attached to the cached data.
Verify all layouts, scope toggles, resize and paused/playing transitions.

The run also returns no frame after a valid capture. The capture count advances
from three to four, while all three canvas hashes remain unchanged. The
no-image branch paints `getScopeData()`, which retains the previous frame's
measurements. Clear or mark the display unavailable when the current source
has no matching frame. Test this across project and preview-context changes.

## DOM fallback can analyze an unrelated video

The same run calls the production `captureFrameForScopes` with two visible,
playing video elements. The first is red and the designated program surface
is green. With native readback unavailable, capture returns red and a null
sequence. Removing the first video returns green. The fallback chooses the
first drawable `video` in document order. The project panel also renders
video elements for some thumbnails. Their actual visibility and readiness
depend on the workspace state.

Identify the program surface explicitly and carry its frame identity through
capture. If no matching program frame exists, report that state. Test multiple
visible media elements and native-readback failure with the actual workspace.

Run `node docs/native-professional-qualification-2026-12-26/run-scope-panel.cjs`
from the repository root. The harness uses an isolated headless Edge profile.
Panel visibility, preview notifications and the layout fixture are controlled
adapters. The DOM fallback test uses actual video elements and canvas streams.
Native monitor presentation and physical display remain unverified.
