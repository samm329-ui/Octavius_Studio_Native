# Media relink recovery

## Defective retry and identity boundaries

`bridge/media-reconciliation.ts:514-664` performs the upload update, asset
registration and clip updates as separate dispatches. The first two may
succeed before a later dispatch fails. On retry, the function captures the
already-updated upload path as its old reference. Clips still naming the
original path no longer match. With native no-op semantics, the identical
upload update returns false and the retry stops before repairing the clips.

The [executable reproduction](verify-media-relink-retry.ts) runs the actual
TypeScript function and engine reducer with an injected media client and
dispatch outcomes. It independently rejects `ADD_MEDIA_ASSET` and `UPDATE_CLIP`.
In both cases the retry reports `native-dispatch-rejected` and the clip retains
its original missing path. The harness models the native no-op on an identical
upload patch. The separate [native reducer probe](verify-native-relink-noop.rs)
confirms the first update applies and the identical retry returns false.
The earlier all-success dispatch simulation overstated the retry outcome.
The [mounted native run](relink-native-mounted.log) additionally sends the
production relink function through the production dispatch facade to registered
Tauri MockRuntime commands. The upload and asset commits succeed. The test
rejects the clip update before native dispatch. On retry, the actual native
`UPDATE_UPLOAD` receipt is `noOp` and the facade returns false. The clip remains
on the original path in the native project and saved/reopened project.
The probe/import client supplies synthetic replacement metadata and a path;
file decoding, the file-picker interaction and live presentation remain untested.
Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --relink`.

The same run seeds distinct assets A and B with the same original path.
During A's relink, the injected failure rejects A's clip update, but B's clip
update commits to A's replacement. A's retry receives the native upload no-op.
Relinking B to a different replacement then reports success with zero clips
updated. Native state and the reopened A clip still name the original path,
while B's clip names A's replacement. This demonstrates the cross-asset
identity defect through actual native receipts as well as the retry defect.
The native probe also saves and reopens a constructed partial state. The
reopened asset names `new.mp4` while the clip retains `old.mp4`. This checks
native persistence of that state, with synthetic paths and no media decode.

The clip loop also matches paths without checking `assetId`. With two distinct
asset IDs naming the same old path, the reproduction relinks both clips while
only one asset is selected. This is a separate identity defect under the
function's stated one-asset relink contract. Native path resolution and actual
rendered output were not exercised.

## Stage evidence

| Boundary | Observation |
| --- | --- |
| Input | Selected row ID, replacement path and original clip references agree. |
| Producer | Probe/import return a stored replacement path. The upload update succeeds. |
| Transport | An injected asset or clip rejection occurs after the upload update. |
| Consumer | A second call captures the new row path and stops at the identical upload no-op. If it proceeds, the old-path lookup misses the original clip. |
| Presentation and final | Preview remains unverified. Native save/reopen preserved the constructed asset/clip path disagreement. |

## Correction specification

The project state owner should make relinking one fenced transaction containing
the row, asset and intended clip references. Capture the selected asset ID and
original references before mutation. Match clips by asset identity where present
and define an explicit policy for legacy clips without it. Fence project
generation during the asynchronous probe/import. Handle a rejected or unknown
receipt by reconciling canonical state before retrying. Preserve undo semantics
and avoid deleting imported files that another asset may reference.

Acceptance requires rejection at each dispatch boundary, retry, overlapping
relink and project switch, duplicate paths with distinct IDs, undo/redo and
save/reopen. Verify decoded preview for the selected asset and unchanged output
for the other asset. The normal success test alone does not cover these cases.

Run from `apps/editor-ui` with `node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-media-relink-retry.ts`.
The native probe links the current desktop graph's `octavius_app-d65ab8c27f29fd8c`,
`octavius_core-91e017d2b875cd4e` and `serde_json-1bd4f5060d517c12` libraries.
Use [the round-trip runner](run-native-relink-roundtrip.py) with its executable
and the GStreamer SDK DLL path configured for the build.
