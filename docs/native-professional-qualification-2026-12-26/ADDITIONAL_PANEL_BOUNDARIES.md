# Additional panel boundary traces

## Audio Lab Apply to Timeline

**Source-demonstrated risk** The Apply confirmation calls `confirmApply` in
`panels/audio-lab/AudioLabPanel.tsx:324-397`. The native bake receives
`fxRef.current` at line 333. After awaiting the bake, lines 339-340 and
382 read the current settings again to remove baked effects and store
provenance. Settings can be changed through the panel's `patch` at line 127.
The first possible divergence is the post-bake state read. An intervening
settings edit can make the stored provenance describe a different operation
from the WAV. Capture the settings identity at submission and compare it with
the bake's settings hash and the committed clip metadata.

The panel dispatches asset, upload and clip updates at lines 361-389, then
reports success without checking the dispatch result. The batch dispatcher in
`bridge/dispatch-facade.ts:490-552` can resolve null after a decline or error.
Verify the receipt and native revision before showing success. The native
`commands/audio_lab.rs:270-420` command performs the bake and registers an
asset. Its project and source identity must be checked again across a project
switch. These are source interleavings. A desktop reproduction and reopened
project comparison remain outstanding.

## Rotoscope automatic frame and apply

The Auto Frame button calls `autoMaskFrame` in
`panels/rotoscope/rotoscope-panel.tsx:296-344,649`. The provider obtains
`local` at the geometry's frame rate. The CPU MediaPipe engine generates
alpha, which is stored with analysis dimensions, rate and frame index or
published as a new revision. Cache invalidation schedules a preview refresh.
Apply at lines 515-536 passes the matte set ID and current head version to
`applyRotoscopeToTimeline` in `rotoscope/integration.ts`. Compare source
frame identity, matte revision and dimensions at each boundary. Verify
replacement during inference, cancelled tracking, and preview/export edges.
Physical presentation and temporal quality remain unverified.

## Video scopes

Scope selection at `panels/video-scopes-panel/part_01.tsx:93,450` changes
local enabled scopes. The capture at lines 200-235 calls
`captureFrameForScopes`, deduplicates by delivered sequence, computes scopes
and paints local canvases. Playback and paused notifications trigger capture
at lines 237-255. Inspect `panels/video-scopes/compute-scopes.ts` for the
capture and calculation contract. Compare the capture's frame identity,
color interpretation and dimensions with the presented frame before judging
the scope calculation. Scope visibility has no project mutation. Check
asynchronous capture across monitor or project switches and measure capture
cost while playing.
