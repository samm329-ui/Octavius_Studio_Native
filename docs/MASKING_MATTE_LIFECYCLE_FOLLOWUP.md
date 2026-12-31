# Masking matte lifecycle follow-up

## Implemented

- `commands/mask_intel.rs` adds `octavius_mask_store_selection_matte`. A blocking worker validates R8 dimensions and byte count, stages the exact alpha under a unique versioned set, and checks project epoch/revision before publication. It uses the existing project matte store.
- `app.rs` registers the command.
- `player/object-selection-overlay.tsx` retains the segmentation alpha and decoded PTS, publishes it on confirmation, and attaches the version, dimensions, timestamp and fail-on-missing policy to the clip or effect mask. The initial matte is pinned to the selected source PTS until tracking replaces it.
- `engine/engine-core/types/part_02.ts` records native storage ownership. `rotoscope/bridge/matte-stage-client.ts` and `matte-revision-plan.ts` keep native-owned sets out of browser IndexedDB staging.
- `control-item/common/mask-track-controls.tsx` clears the seed timestamp pin when adopting a tracked matte sequence and retains native storage ownership.
- `control-item/common/mask-tracking-keyframes.ts` and `merge-mask-tracking-keys.ts` preserve manual keys over generated tracking keys at coincident times.

## Verification

- `cargo check --offline -j 1 --manifest-path apps/desktop/src-tauri/Cargo.toml` passed, including a second check after moving staging off the UI thread.
- TypeScript `tsc --noEmit --incremental false` passed.
- Six targeted Node test files passed 18/18, including native/browser matte ownership and key collision regression tests.
- The native build script reported pinned ONNX Runtime and DirectML verification. Real model inference and redistribution qualification remain open.

## Remaining release blockers

The Win32 preview child still has no interactive pointer handler. The React mask overlays are mounted only when the native surface is inactive. Native overlay drawing, input capture/routing and direct editing while video remains visible still require implementation and desktop verification.

The new matte path has source and compile checks, plus staging ownership tests. A real selection → confirm → save → reopen → preview/export alpha comparison remains unverified. Tracking correction/resumed propagation, full coordinate transforms, VFR/retiming parity and full native build/desktop qualification remain open. No physical success is claimed.
