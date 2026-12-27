# Keyframe mirror can retain a rejected earlier edit

## Source-level counterexample

**Defective under the following response ordering.** In store/use-keyframe-store.ts:237-258, rollbackKeyframeTrack only restores the previous track when the current track object is the one installed by the failed operation. This protects a newer edit from being overwritten. At lines 584-607, addKeyframe installs an optimistic track and sends only the newly created key through mirrorKeyframeOp. At lines 274-325 the per-key operation reports a failure and calls the guarded rollback. It does not request a canonical read when that guard fails.

1. Start with an existing track. Add key A, retaining the previous and applied track objects.
2. Before A's response is handled, add distinct key B to the same track. The current track now contains A and B and has a different identity.
3. A is declined or its invocation fails before applying. The identity guard skips rollback because B replaced the track.
4. B succeeds. Its native call carries B alone through native-content-driver.ts:668-678. The local track can still contain A and B while the native track contains B alone.

This is a source-level interleaving, not a recorded desktop failure. A later full hydration can repair the projection. The native revision event by itself does not establish a full hydration on every edit. A lost reply can also follow a successful native mutation, so blindly deleting A is unsafe.

The actual keyframe store was exercised with a mocked Tauri invoke. The first add failed before application and the second succeeded. The local values were [10, 90] while the mock native accepted only [90]. Run verify-keyframe-reconciliation.mjs from apps/editor-ui with node --import tsx. This verifies the local failure handling and mocked acceptance, not a physical desktop session.

## Correction specification

The keyframe mirror owner should request canonical reconciliation after a failed or uncertain operation whose guarded rollback cannot apply. Use the existing project-generation and draft fences in native-projection-transactions.ts, and order the read behind pending native edits. Preserve later successful edits and prevent a stale read from overwriting active gestures. Establish how per-key operations participate in the pending-work barrier before using that barrier. Avoid a second native write of the whole track.

Acceptance requires an injected failure for A followed by success for B, the reverse response order, two failures, a lost acknowledgement after native commit, and a project switch. Compare the keyframe store, engine projection, native envelope, evaluated value, undo and reopened project. The existing identity guard remains useful for preventing stale rollback.
