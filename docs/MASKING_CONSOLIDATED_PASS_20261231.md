# Masking consolidated pass — implementation and qualification

## Baseline

`production-readiness`, HEAD `d1a551a10`. Existing changes to `engine-core/store.ts` and `menu-bar.tsx`, the prior masking gesture changes, and untracked artifacts were preserved. No commits or dependency changes were made.

## Changes

- `panels/mask-drawing-context.tsx` activates the engine Pen tool when the inspector enters drawing mode and clears inspector ownership when the tool changes. Exiting drawing mode restores selection when Pen is active.
- `panels/effect-controls/effect-controls-inner.tsx` supplies the clip identity for clip-level inspector drawing. Effect-level drawing already supplies the clip and effect identity.
- `player/preview-drawing-overlay.tsx` retains the earlier fixed-anchor and pointer cancellation correction and cancels drafts on window blur. Gesture cleanup also follows tool and target changes.
- `control-item/common/mask-tracking-run.ts` uses the native bounded tracking score when available. Previously the frontend treated mean raw inlier counts as a fraction. Invalid or absent scores remain unknown. This score is heuristic and needs calibration for accuracy claims.

Paths above are relative to `apps/editor-ui/src/features/editor/`.

## Technology inventory

| Component | Source evidence | Decision |
|---|---|---|
| React 19, Next 16, Tailwind 4 | `apps/editor-ui/package.json` | Retain controls and interaction layer |
| Rust/Tauri native application | `apps/desktop/src-tauri/Cargo.toml` | Retain command boundary |
| wgpu 0.19 | `rust/export/Cargo.toml`, `rust/export/crates/gpu/Cargo.toml` | Retain GPU mask renderer |
| Bézier and mask evaluation | `rust/export/crates/mask-intel/src/geometry.rs`, `rust/export/crates/evaluation/src/clip_eval/mask_anim.rs` | Reuse existing paths |
| ONNX Runtime dynamic loading | `rust/export/crates/mask-intel/Cargo.toml`, `src/ort_sys.rs` | Existing `ort` bindings use DirectML when available and a CPU session otherwise |
| Model manifests | `rust/export/crates/mask-intel/src/manifest.rs` | EfficientSAM, MobileSAM, Cutie and SAM 2.1 entries exist. A manifest alone does not establish installed weights or successful inference |
| Matte staging | `apps/desktop/src-tauri/src/commands/mask_intel.rs`, `rust/export/crates/mask-intel/src/staging.rs` | Retain staged publication and ownership checks |
| Lockfiles | `rust/export/Cargo.lock`, `apps/desktop/src-tauri/Cargo.lock` | Include ort, wgpu and zstd. Lockfile presence alone does not establish runtime use |

No new OpenCV, CUDA, Python, LibTorch or rendering dependency was introduced. CUDA availability, actual model assets, redistribution rights, checksums and packaging remain to be verified against shipped artifacts. Manifest license labels are declarations, not a completed legal audit.

## Verification

Targeted Node/TypeScript tests passed 14/14 across rectangle geometry, tracking payload, path animation provenance and matte staging contracts. TypeScript `tsc --noEmit --incremental false` passed after the final clip-target wiring change. No Rust build, physical desktop interaction, real inference or export parity run was performed.

## Remaining work

The native surface still has an editor-ownership suppression condition. A native-compatible interactive overlay and input route needs implementation and physical desktop verification. Do not enable WebView pixel fallback or assume changing the visibility flag solves input composition.

Trace initial AI matte confirmation through durable storage and reload. Complete direct Bézier editing and coordinate qualification, manual/tracking key collision handling, correction and resumed propagation, and preview/export parity. Validate actual model weights and runtime availability. See `MASKING_ROTO_IMPLEMENTATION_PLAN.md` for the acceptance matrix. Release qualification remains open.
