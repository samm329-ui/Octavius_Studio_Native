# Timeline drag retains an invalid transition pairing

**Defective** The mounted timeline moves clip A from 0–2000 ms to
4000–6000 ms. Clip B remains at 2000–4000 ms. The original between-transition
still names A as outgoing and B as incoming. The pair no longer describes
the original adjacent cut.

The [runtime log](timeline-drag-stage.log) captures the same gesture through
the local preview, production IPC adapter, native project, saved and reopened
clip data, scene evaluation and native undo/redo. With snapping disabled, the
preview reaches 3950.617 ms and Escape restores A to 0. With snapping enabled,
the preview snaps to 4000 ms. The committed batch contains MOVE_CLIP and
RESOLVE_OVERWRITE. The transition remains in both the local preview and native
project. Undo restores A to 0 and redo returns it to 4000 ms.

At 5999 ms, the native scene evaluator reports B with opacity 0.499, despite
its displayed interval ending at 4000 ms. At 6250 ms, it reports both clips
after A's displayed end. An independent scene call with the transition removed
reports only A at 5999 ms and no clips at 6250 ms. The fixture has no source
for B, so the original test establishes scene membership and opacity only.
A separate counterfactual adding a synthetic B source returns source time
4000 ms for B at 5999 ms. Actual decoded pixels and display remain unverified.

## Boundary and cause

The first observed mismatch is the local move preview retaining the old
between-transition after changing the clip interval. The production drag
commits the same move plus overwrite resolution. The native
`reducer/clips.rs::move_clip` changes display and track identity without
updating the transition. The native interval mapping in
`octavius-core/src/model.rs::transition_interval_ms` anchors a between
transition to the outgoing end and does not use the incoming position.
The scene evaluation consequently continues to use the stale pairing.
Saving and loading preserves the issue.

## Correction specification

Define the existing edit owner's policy for transitions when a clip moves,
changes lanes or is overwritten. Revalidate the pair, direction, lane,
adjacency and available handles as part of the same edit transaction. Remove
or explicitly rebind invalid between-transitions according to that policy.
Keep the local preview and native result consistent. Apply the same rule
during undo/redo and load validation. Avoid silently turning a between
transition into an edge fade.

Test both directions of a move, cross-lane moves, grouped clips, overlap,
trim and split, valid retained transitions, and unavailable handles. Compare
scene membership and decoded pixels at the original cut and both new edges.
Verify the persisted file and undo/redo as separate boundaries.

## Reproduction and limits

Run `python run-timeline-drag-stage.py <fenced-ui-server-test-executable>`
from this directory. The executable must expose the audit server and native
history commands, as in the track-history build documented in
[run-isolated-tauri-ipc.py](run-isolated-tauri-ipc.py). The runner builds the
[mounted timeline harness](timeline-panel-harness.tsx) and
[scene probe](verify-timeline-drag-scene.rs). It uses headless Edge, a
synthetic two-clip project, the production React timeline, and native Tauri
MockRuntime IPC. CSS geometry is supplied by the harness and mouse events are
dispatched to the mounted handlers. The scene probe links existing debug
rlibs with the provenance limits in [RUN_EVIDENCE.md](RUN_EVIDENCE.md).
The test does not establish physical presentation or release-build behavior.

## Ruler seek evidence

The same mounted timeline receives a pointer press, move and immediate
release. At a horizontal scroll offset of 239 px and a scale of
0.11390625 px/ms, the final pointer maps to 4600.274 ms. The local playhead,
native project and final native seek agree. The final seek has the
`rulerDrag` origin. The transport driver is installed with mock event
registration. Playback, audio output and presented pixels remain unverified.

The separate [trim-window evidence](TIMELINE_TRIM_WINDOW_EVIDENCE.md) records
the fixture's unequal source and display windows.
