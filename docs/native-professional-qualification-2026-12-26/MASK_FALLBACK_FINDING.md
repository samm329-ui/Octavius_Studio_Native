# Mask tracking without neural checkpoints

**Defective for moving subjects.** In this checkout the default native
segmentation engine had no live neural session. The [probe](verify-mask-fallback.rs)
passes a synthetic 128×128 subject at two positions through the actual
segmentation and propagation APIs. The [recorded output](mask-fallback.log)
reports backend `sam2.1-tiny-video-v1`, live neural false, and GPU
capability false. Propagation changes zero matte pixels and reports
Tracking with confidence 0.85. Fresh segmentation of the moved subject
changes 10,481 pixels relative to the seed.

The first demonstrated failure is propagation. In
`mask-intel/src/inference.rs`, `analytical_propagate_fallback` clones
the prior matte and derives Tracking from its nonzero area. It does not
use the current image. The result does not establish the quality of
fresh analytical segmentation or of a loaded SAM 2 session.

`NativePromptSegmentationEngine::capabilities` reports temporal
propagation support regardless of session availability. The shell's
`octavius_mask_track_sequence` constructs the default engine per call.
The selection overlay describes inference as SAM 2.1. Expose the actual
backend and availability in the response and distinguish a held matte
from tracked output. Require explicit acceptance of a fallback and do
not publish a static matte as successful temporal tracking.

The [selection time probe](MASK_SELECTION_TIME_FINDING.md) demonstrates
the discrepancy on a moved, trimmed clip through registered native IPC.
Reverse and variable-speed cases remain unverified.
The command can retain a placeholder buffer when source decoding fails.
Return a source-specific error before inference and validate dimensions
and sample length together.

The probe links `libner_mask_intel-10d41e09eba043a8.rlib` from
`D:/octavius-tauri-target/debug/deps` with Rust 2021 and the matching
dependency search path. It requires absent neural checkpoints. It does
not exercise Tauri, UI presentation or disk staging. Existing
[matte parity tests](native-matte-parity-tests.log) cover separate
CPU/GPU composition fixtures.
