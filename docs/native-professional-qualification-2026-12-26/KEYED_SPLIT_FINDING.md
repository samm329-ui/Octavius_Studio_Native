# Splitting a keyed speed ramp

**Defective** The native split reducer calculates its source boundary from the static `clip_source_rate` at `rust/engine/crates/octavius-core/src/reducer/clips.rs:462-489`. Its keyframe partition at `reducer/keyframes.rs:152` separates keys without synthesizing the interpolated boundary value. The source evaluator at `rust/export/crates/evaluation/src/clip_eval/source_time.rs:74-96` integrates a time-remap track only when it has more than one key.

The executed `verify-native-keyed-split.rs` uses a 1000 ms clip with a linear speed ramp from 0% to 100% and a source range of 0–500 ms. At a 500 ms split the integrated source boundary is 125 ms, from the area of the first half of the ramp. The native reducer instead produces head trim 0–500 and tail trim 500–500. Each piece receives one key. The tail key remains at local time 500 ms and the evaluator takes the static fallback for a single-key track. This breaks source continuity and can collapse the tail's source window.

The harness ran against the existing `liboctavius_core-d6f29ee5d22080bf.rlib` whose SHA-256 is recorded in [reverse overwrite](REVERSE_OVERWRITE_FINDING.md). It asserts the observed behavior and exited 0. The artifact lacks a source-build attestation. Current source independently shows the static boundary and partition behavior. This run did not render a frame or exercise desktop IPC.

## Correction specification

Use the same source-time mapping as evaluation to derive the boundary from the original clip-local time. Split the speed curve with a boundary key on both pieces, preserving outgoing and incoming interpolation and handles. Rebase the right track to zero and preserve its source origin. For nonlinear curves, subdivide the curve without changing its sampled values. Reconcile the evaluator's single-key semantics with constant-speed pieces.

Qualify linear, held, eased and reverse ramps at interior and exact-key boundaries. Compare original source samples with the concatenated pieces, including undo and redo. Apply the same contract to overwrite, trim and linked clips. Reject an unsupported edit before mutation until it can preserve the authored mapping.
