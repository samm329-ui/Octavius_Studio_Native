# Defective nonlinear time-remap integration

The [scalar scene comparison](SCENE_RETIME_PARITY.md) additionally records
reverse-time disagreement with the export evaluator. Active preview caller
coverage remains open.

The [current-source build](CURRENT_SOURCE_BUILD.md) independently reproduced the native result with a freshly built evaluation library and default features disabled. The older artifact evidence below remains historical.

## Source evidence

rust/export/crates/evaluation/src/clip_eval/source_time.rs:82-107 calls compute_source_time_at_frame_structured with 16 integration steps for a keyed timeRemap track. In evaluation/src/keyframe_eval.rs:387-414, the linear branch scales progress to the full keyframe span. The nonlinear branch instead samples segment_progress at s / steps over the entire 0..1 range even when segment_end precedes the next keyframe. It multiplies these samples by the truncated duration.

The authoritative segment_progress in rust/export/crates/curves/src/sampler.rs:25-44 evaluates normalized progress on the full authored segment. Consequently, partial integration stretches the whole easing curve into each requested partial interval. The derivative of the returned source time does not generally equal the authored speed at that time.

## Reproducible numerical counterexample

Use two time-remap keys at 0 and 1000 ms, values 0 and 100 percent, outgoing interpolation ease-in-out, with source trim zero. At output time 500 ms:

- The source algorithm integrates 500 ms using progress from 0 to 1. Symmetry of the cubic-bezier(0.42,0,0.58,1) curve gives approximately 250 ms.
- The reference integrates the same curve only from normalized time 0 to 0.5. Numerical quadrature gives approximately 85.625 ms.
- At 1000 ms both give approximately 500 ms. Agreement at the end hides the interior error.

The difference at 500 ms is approximately 164.375 ms of source time. The standalone numerical reproduction in verify-time-remap.cjs models the source algorithm and the documented easing curve. The native artifact and TypeScript checks below provide additional evidence. Impact on every UI path remains unverified.

The actual TypeScript computeSourceTimeAtFrame was also executed with this track through tsx. It returned 250 ms at 500 ms and 500 ms at 1000 ms. Reproduce using verify-actual-time-remap.mjs. The TypeScript integration in engine/keyframe-engine/part_02.ts:234-255 has the same full-interval sampling pattern. Existing parity fixtures can preserve the same error on both sides.

## Native execution evidence

`verify-native-time-remap.rs` was linked against existing Windows debug `ner_evaluation` and `ner_curves` artifacts. The actual native function returned 250.000000 ms at 500 ms and 500.000000 ms at 1000 ms, with harness exit 0. The harness asserts the observed behavior. This is stronger than a reimplementation, although the artifacts have no recorded source-build attestation. The current source independently contains the same integration error.

The artifacts were `libner_evaluation-90af0caa7b5f343f.rlib` with SHA-256 `B2252B2DD4691F39C2C9467C98466579F07DA8916E92F615AF2BEB8D89C38935` and `libner_curves-82489284c937b481.rlib` with SHA-256 `94BEEB0BE1FFD112379876DDB03EF3448893D4B4B17A2384D89BE02FA6B6DE5F`. The source hashes were `5F03A726B3CBD4FF4616F8CE753C42EF5C79DF6A7DE4E319B28BCF19E776C522` for keyframe_eval.rs and `EAA9ECFF07DF9293B38CD37CB6D3B7209DC129047B22CBA69D4D5F0C0862B547` for sampler.rs. The toolchain was rustc 1.97.1. The link required the Skia native library search directory from the existing Cargo build. Rebuild the matching artifacts before using this harness as a release gate.

## Correction specification

At each quadrature sample compute u = (sampleTime - key0.time) / (key1.time - key0.time). For a truncated segment, the upper bound is (segmentEnd - key0.time) / fullSpan. Use the same segment_progress authority as sampling. Preserve hold and linear behavior. Apply the equivalent correction to the legacy tuple integrator if it has active callers. Define numerical tolerance and avoid changing protected text work.

Acceptance requires direct evaluator tests at interior and boundary times for ease-in, ease-out, ease-in-out, custom handles and presets. Compare against independent quadrature and finite differences. Check reverse, trims, splits and preview/export source frame selection. Verify actual preset endpoint semantics before changing the implementation.
