# Source insertion can report success without a native write

## Successful native path

The [mounted Source Monitor run](source-mounted-insert.log) opens a
generated one-second audio source and clicks Insert in the production panel.
The loopback adapter forwards the legacy batch and dispatch
commands to registered Tauri MockRuntime handlers. The local, native and
reopened clips share the ID, asset, track and 0–1,000 ms display and trim
windows. The native command sequence completes with batch end.

This successful path establishes the normal case only. The test does not
verify audio device output, physical presentation or other Source Monitor
controls.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --source-edit`.

## Project-switch barrier reproduction

The [controlled mounted switch run](source-mounted-switch.log) raises the real
project-switch barrier after native batch begin. The source insert has already
updated the local store. The router returns null for each blocked content
dispatch, and the native batch ends without those commands. The Source Monitor
store reports no error. The local clip is present while native and reopened
projects contain no matching clip.

The harness holds the switch barrier without replacing the project. This
isolates the suppressed dispatch and false success. It does not establish
the timing of a complete desktop project replacement.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --source-switch`.

**Defective under a project-switch interleaving.** source-monitor-store.ts:420-435 calls executeSourceEdit and clears its error when the result is ok. source-edit.ts:166-260 validates the source, applies local commands in a batch, then replays them using the legacy native router. The replay is not the fenced batch path.

In engine/audio-range-replay.ts:137-173, replayRecordedBatch treats only false as a declined dispatch. The router contract permits null when no native leg is available. native-content-driver.ts:456-469 also returns null when a project switch is in progress. The batch endpoints return null on completion, so their return value cannot establish that a native transaction opened or closed.

The controlled barrier run reproduces this sequence. The router resolves null,
replay continues through endBatch and executeSourceEdit returns ok with local
clip IDs. A complete desktop project replacement may also replace the local
state before the operation finishes. Its timing remains unverified.

## Correction specification

The replay function was also executed with injected native dependencies
returning null. It resolved normally and called endBatch. Reproduce with
verify-source-replay.mjs from apps/editor-ui using node --import tsx.

Carry the project generation through the operation, reject an unsent native content command in the desktop path, and fence the entire source edit as one native transaction. Reuse the existing fenced batch and projection receipt machinery where it supports the planned operations and ID mapping. Confirm that planned overwrite and insert commands preserve native IDs and undo semantics. Keep off-shell behavior explicit.

Test switch before begin, during replay and before receipt, a declined command, lost reply after commit and ID translation for split operations. Compare native project, source UI, timeline, history and save/reopen. Preserve the current source-range and track-patching validation.
