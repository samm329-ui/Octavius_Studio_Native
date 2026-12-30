
# Track header control qualification

The [mounted track header run](track-panel-verified.log) exercises hide,
show, lock, unlock, mute, unmute, solo and unsolo through the production
React component, dispatch facade and registered Tauri mock IPC. Each command
was applied to native state and checked after project save and reopen.
The native scene omitted the video clips while the track was hidden and
included them again when shown.

False solo values can be omitted by serialization. The test treats an
absent solo value as the default false. The audio track in this fixture
contains no audio clips, so mute and solo state persistence is established
without a PCM output claim. Lock persistence was checked without a
subsequent locked edit. Verify both against actual edits and mixed audio,
including hidden and solo interactions.

The harness uses an isolated test build with the unrelated audio capture
hook disabled in the disposable test copy. The application source is
unchanged. Set `OCTAVIUS_PANEL_TRACKS=1` and run
`python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --effects`.

## Locked edit enforcement

The [native lock probe](verify-track-lock.rs) and [result](track-lock.log)
exercise the authoritative store after locking a populated video track.
Move, trim, split, delete and label commands each return false and leave
the clip unchanged. After unlocking, move succeeds at 500 ms.
The [mounted control run](TRACK_HEADER_CONTROLS.md) separately verifies
lock state after save and reopen. This probe does not exercise every edit
type or linked-track combinations.

## Audio output controls

The [two-track PCM probe](verify-track-mix.rs) and [capture](track-mix.log)
run the native project-to-snapshot and offline audio mixer with identical
200 ms stereo tones. Both tracks produce twice the single-track RMS.
Muting one track and soloing the other each produce the single-track RMS.
Muting the soloed track produces an empty sample vector in this route.
Check the export caller's duration handling for an all-silent mix.

The audio header's **Disable track audio** button toggles `hidden`.
With one audio track hidden, the measured mix remains twice the
single-track RMS. The mixer checks `muted` and `solo`, and the
prepared live-audio path uses the same flags. The header therefore
does not disable audio in the tested offline route. Live device
output and the combined hidden/mute/solo policy require separate checks.

Align the header action with the authoritative audio enablement contract.
If hidden and muted are distinct controls, define their interaction in
both mixer routes and test the resulting PCM and output duration.
The existing mute and solo controls must retain their measured behavior.

### Export range and silence

The [streaming comparison](track-mix-stream.log) supplies the explicit
0–6 frame range at 30 fps used by the export runtime contract. The
all-muted fixture produces 19,200 zero-valued interleaved samples at
48 kHz stereo, with no reported failures. This covers 200 ms of silence.
The unbounded offline helper returned an empty vector for the same flags.
The runtime supplies a range and checks the resulting count before
selecting the audio file for muxing. Encoded container duration and
physical playback remain unverified for this fixture.

### Disabled audio control boundary

The [mounted disable/enable run](track-disabled-ui.log) confirms the
audio header dispatches `hidden=true` and then `hidden=false` through
registered native IPC and retains both values after reopen. The
[PCM probe](track-mix-stream.log) establishes that this same hidden
state does not silence the offline mix. The context-menu
`Toggle Audio Output` also writes `hidden` for audio tracks in
`track-headers/part_02.tsx:198`. Its batch and mixed-state behavior
remain unverified.

### Encoded delivery

The [native export probe](verify-track-audio-export.rs) and
[decoded MP4 results](track-audio-export.log) verify one-second AAC
delivery with audible, muted and hidden audio tracks. All three files
report 1.000 s audio and container duration. Decoded RMS is 0.06237
for audible and hidden, and 0 for muted. This establishes the hidden
control mismatch through the encoded file.

The generated video has no embedded audio. The exporter reports a
warning for that video stream in each run. The separate WAV supplies
the tested audio. This test does not establish live playback behavior.
Reproduce using the compiled Rust probe and the pinned FFmpeg and
ffprobe executables as arguments to `verify-track-audio-export.py`.

### Live session preparation

The [session tap probe](track-live-tap.log) uses the public
`AudioSession::create` and `tap` APIs without opening a device.
The two-track fixture reports −16.9915 dB RMS with both tracks enabled
and with one hidden. Muting one track or soloing the other reports
−23.0121 dB and one registered clip. Hidden state retains both clips.
The tap reads prepared session PCM at the cursor while transport is
paused. This establishes the mismatch in live-session preparation.
Device callback and physical output remain unverified for this fixture.

### Batch output menu

The [mounted context-menu run](track-batch-ui.log) exercises Toggle Audio
Output and Toggle Video Output in both directions through native IPC and
save/reopen. With one track of each type, both state changes persisted.
The audio action writes the same hidden flag as the individual disable
button and shares its measured PCM mismatch.

The handler in `track-headers/part_02.tsx` inverts each target's current
hidden value inside a batch. With mixed initial states this expression
preserves the mixture with the values reversed. The menu is labeled
Toggle, so the intended mixed-state policy needs specification before
changing it. The test used one track per type and did not establish
one-step undo or behavior under overlapping batch requests. The separate
[batch ownership finding](NATIVE_BATCH_REPRO.md) covers overlapping owners.

### Batch undo and redo

The [two-track history run](track-batch-history-enabled.log) starts
with A1 visible and A2 hidden. The mounted Toggle Audio Output action
reverses both flags. One native undo restores both original flags,
and one native redo reapplies both changes. Each result was saved
and reopened. The test invokes the registered native history handlers
directly after the menu action. It does not exercise the keyboard
shortcut or UI history reconciliation.

The disposable test build enables the production batch-end and history
handlers and adapts their AppHandle types to Tauri MockRuntime. Their
mutation bodies remain unchanged. Overlapping independent batch owners
remain subject to the [separate finding](NATIVE_BATCH_REPRO.md).

Run with `OCTAVIUS_PANEL_TRACKS=1` and `OCTAVIUS_TRACK_HISTORY=1`
using the isolated Tauri command in this report.

### UI history reconciliation

The [shared history action run](track-history-hydration.log) exercises
`performUndo` and `performRedo` after the mounted two-track batch.
Both actions reread the native project and refresh history state.
The local engine projection matches native and reopened track flags
after each action. These are the shared actions called by the navbar
and keyboard bindings. Keyboard focus and shortcut arbitration remain
unverified.

The [injected reread failure](track-history-reread-failure.log) occurs
after native undo has succeeded. The action returns false and reports
an error. Native flags are restored while the local projection still
contains the batch result. The harness does not deliver native events,
so it establishes the failed reread path and the immediate divergence.
The revision mirror updates revision and history information. Verify
any subsequent reconciliation in a real shell before claiming recovery.

The history action should distinguish an applied native operation with
a failed projection refresh from an operation that never applied.
Schedule a fenced authoritative reread and hydration without repeating
undo. Preserve the current project generation and avoid overwriting
newer edits. Test the same failure on redo and during project switching.

The [redo reread failure](track-redo-reread-failure.log) reproduces the
same divergence in the other direction after a successful undo.
The native redo is applied, the UI action reports failure, and the
local projection retains the undone state. Both tests use an injected
IPC failure and a harness without native event delivery.

### Keyboard focus

The [shortcut focus run](track-shortcut-focus.log) mounts the production
shortcut hook with the three registrations used by `editor.tsx`.
Ctrl+Z in a focused input undoes the typed text without invoking native
history. With focus outside the field, Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y
invoke the shared history actions and restore the tested track states.
This uses isolated registrations in the harness. Conflicts with other
shortcuts, dialogs and the complete editor mount remain unverified.
