# Splitting animated properties

**Defective** The native split partitions existing keyframes by local time. It does not synthesize a key at the cut or preserve the original segment's interpolation across the new boundary. See `octavius-core/src/reducer/keyframes.rs:152` and its use in `reducer/clips.rs:516`.

The [scene ramp split trace](SCENE_RETIME_PARITY.md#split-and-move) also
checks source-time evaluation after a speed-ramp split, move and JSON reopen.

`verify-native-animated-split.rs` used the native reducer and the native `ner_curves::sample_track` against existing debug artifacts. An opacity ramp from 0 to 1 over 1000 ms sampled at 250 and 750 ms returned 0.25 and 0.75 before the split. After splitting at 500 ms, the corresponding piece-local samples returned 0 and 1. The harness exited 0 after asserting the observed defect. `evaluation/src/clip_eval/compositing.rs:39-43` uses the opacity property in composition.

The artifacts and hashes are recorded in [reverse overwrite](REVERSE_OVERWRITE_FINDING.md) and [time remap](TIME_REMAP_FINDING.md). They lack source-build attestation. Current source independently shows the partition behavior. No rendered frame or desktop session was tested.

## Correction specification

Preserve the original curve on each surviving interval. Derive boundary values through the authoritative sampler and split the segment's interpolation and handles where required. Retain stable identities for authored keys and assign identities to generated boundary keys. Rebase the right piece to its local origin. Apply the same principle to overwrite, trim and linked edits without changing protected text work.

Check samples throughout both pieces for linear, hold, preset and custom Bézier curves, including cuts exactly on a key. Verify undo, redo and save/reopen. Use an independent curve reference as well as native and UI parity tests.
