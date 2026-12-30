# Audio Lab baked source repoint

**Defective for a clip with nonzero source trim.** `AudioLabPanel.confirmApply`
requests a bake of the clip's source range and emits `UPDATE_CLIP` with the
new asset and paths. The payload omits `trim`. The native reducer retains the
old source offset, so evaluation addresses the baked file beyond its intended
position. This is a source-coordinate error, independent of the cleanup DSP.

The [native probe](verify-audio-lab-repoint.rs) decodes a four-second stereo
fixture using the same range API as Audio Lab, then runs the native cleanup
chain with master bypassed. The 1000–3000 ms slice contains 96,000 frames at
48 kHz. The [runner](verify-audio-lab-repoint.py) compares the processed
samples with the independent PCM source slice. Maximum sample error was
0.00001118. The probe mirrors the UI's update payload through the real native
reducer and checks source-time evaluation before and after save/reopen.
See the [run](audio-lab-repoint-native.log).

| Timeline time | Expected baked time | Native result |
| --- | --- | --- |
| 5000 ms | 0 ms | 1000 ms |
| 5500 ms | 500 ms | 1500 ms |
| 6500 ms | 1500 ms | 2500 ms, outside the 2000 ms bake |
| 6999 ms | 1999 ms | 2999 ms, outside the bake |

The [native mixer comparison](verify-audio-lab-mix.rs) uses the corresponding
source and baked PCM slices. The stale trim returns 48,000 stereo frames where
96,000 were expected. Its samples match the latter half of the reference.
Resetting the trim returns all 96,000 frames with zero measured RMS difference.
The mixer fixture uses an independently written PCM slice and a bypassed
cleanup chain. It does not exercise device playback or a complete export job.
The mixer links the Cargo-selected current-source audio library. The combined
reducer/decode probe uses a separate audio artifact to avoid duplicate native
dependency symbols. [Build provenance](audio-lab-build-provenance.json) records
the artifacts and source hashes.

The zero-start control passes. Adding `trim: { from: 0, to: 2000 }` to the
candidate update produces the expected source times before and after reopen.
Preserve the timeline display range and account for rate mapping, reverse,
linked clips and subsequent reapplication when specifying the full correction.
Make asset identity, source-coordinate mapping and the undoable update one
transaction. Verify the resulting samples through live playback and export.

The [mounted panel run](audio-lab-panel.log) also clicks the actual Apply
and confirmation buttons. It uses the production dispatch facade and a
loopback adapter to the native fenced store. The recorded batch omits `trim`,
commits successfully, and retains the wrong source times after reopen. The
panel run mocks the bake response and disables diagnostic collection. The
separate native probe exercises decoding and bypassed processing. Actual WAV
publication, Tauri event delivery, physical playback and export remain
unverified. The native mixer output is measured separately above. The candidate is an audit experiment and has not been applied
to application code.

## Failed dispatch reports success

The [failure run](audio-lab-panel-failure.log) injects an exception before the
native batch is delivered. The facade reports the failure and requests a
reconciliation. The native clip remains on the original asset, while the
button displays `Applied ✓`. `confirmApply` awaits the batch result and sets
the applied ID without checking the result. A failed or uncertain commit
must leave the panel in a retryable state until the authoritative clip points
to the baked asset. Handle the already-published asset separately from the
clip update and preserve its identity for safe retry.

Run `python run-audio-lab-panel.py --fail` for the injected failure. The
successful and failed runs use separate temporary projects.

## Existing effects are removed during bypass

**Defective in the tested bypass case.** The [mounted effects run](audio-lab-effects.log)
starts with enabled parametric EQ and compressor, disabled noise reduction and
an unrelated reverb. With Audio Lab master bypassed, Apply removes the first
three entries and retains reverb. The committed and reopened clip both show
that removal. The UI filters by a fixed set of effect kinds, while the native
bake receives the Audio Lab settings and source range without the clip's
existing effect parameters.

The [native mixer comparison](verify-audio-lab-mix.rs) isolates the enabled
EQ with a 1200 Hz high-pass. With source coordinates corrected, removing EQ
produced RMS error 0.083470062 against the original processed reference.
Retaining EQ produced zero measured RMS error. This uses a PCM bypass bake
and excludes the other effects from the mixer comparison.

Preserve effects unless the bake explicitly incorporates their exact settings,
order and enabled state. Record the baked effect identities and parameters,
and apply removal atomically with the source update. Verify bypass, partial
cleanup, repeated Apply and undo against native mixer output. Run
`python run-audio-lab-panel.py --effects` to reproduce the mounted case.

## Settings change while the bake is pending

The [delayed bake run](audio-lab-settings-race.log) holds the mocked native
Apply response, toggles the master switch, then releases the response. The
request used `master: false`, while the committed and reopened clip records
`master: true`. The handler reads `fxRef.current` again after awaiting the
bake, so the stored settings can describe a different operation. The same
mutable reference also controls which effect kinds are removed.

Capture one immutable settings snapshot when starting Apply. Use it for the
native request, provenance and any effect ownership decisions. Define how
changes made during the bake are presented after completion. Reproduce with
`python run-audio-lab-panel.py --race`.

## Source trim changes while the bake is pending

The [trim race](audio-lab-trim-race.log) holds the bake response, commits a
native trim edit from 1000–3000 ms to 1500–3500 ms, then releases the bake.
The later Apply commits the old bake onto the changed clip and preserves the
new trim. The requested and current source windows no longer describe the
same audio. The fenced receipts protect each dispatch, while the bake itself
has no captured clip revision or source-window precondition.

Capture the source asset, trim and project identity at bake start. Before
repointing, validate that the authoritative clip still matches those inputs.
Reject or explicitly rebase a stale result. Test trim edits, source replacement,
deletion and project switching during a pending bake. Run
`python run-audio-lab-panel.py --trim-race` for the controlled interleaving.

## Project switch during a bake

**Defective under a shared clip ID.** The [switch run](audio-lab-switch-race.log)
holds the bake response, replaces the native project, hydrates the frontend
through the project-switch barrier and unmounts the panel. The pending handler
then commits its old result to the incoming project’s `voice` clip. The native
receipt is valid for the new project. The reopened incoming clip points at the
old bake. The fixture deliberately shares a clip ID across projects.

The test uses an audit-only native project replacement and a mocked bake
response. It exercises the production switch barrier, hydration and dispatch
facade. The pending handler survives unmount. Actual native WAV publication
during a switch remains unverified.

Bind the operation to the starting project epoch and clip source identity.
Reject the result after a project replacement, including after the switch
barrier has cleared. Reconcile or clean up any orphaned baked asset in its
owning project. Run `python run-audio-lab-panel.py --switch-race`.

Run `python run-audio-lab-panel.py` and `python verify-audio-lab-repoint.py`
with the [current-source build artifacts](CURRENT_SOURCE_BUILD.md). The runners
use the recorded Windows dependency hashes and a headless Edge instance.
