# Reverse and retimed overwrite

**Defective** The frontend overwrite planner in `timeline/timeline-overwrite.ts:105-140` computes source positions, then uses them as ordered trim endpoints. For a reversed clip, `trimCommand` produces descending endpoints, while `tailPiece` retains the original upper endpoint. Both contradict the ordered source window used by the native evaluator and split reducer.

The actual TypeScript planner was executed with a reversed clip displayed at 0–1000 ms, source trim 100–1100 ms, and an overwrite at 200–400 ms. `verify-overwrite-reverse.mjs` returned head trim 1100–900 and tail trim 700–1100. The expected ordered source windows are 900–1100 and 100–700 respectively. The harness asserts this observed defect and exits successfully. Run it from `apps/editor-ui` with `node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-overwrite-reverse.mjs`.

**Confirmed** The planner is used by `engine/engine-core/reducer.ts:2309` for RESOLVE_OVERWRITE and by `panels/source-monitor/source-edit.ts:230` for source overwrite. Native `timeline_ops.rs:36-52,459 onward` uses its own source mapping and similarly constructs head and tail trims in display order. The native split implementation in `reducer/clips.rs:462-490` explicitly swaps source-window endpoints for reversed clips.

**Defective** `verify-native-overwrite.rs` also exercised the actual native overwrite function in an existing debug artifact. For the same case it returned head 100–900 and tail 700–1100. Both differ from the expected ordered source windows. The native and TypeScript results also differ from each other. The harness asserts the observed native results and exited 0. The linked `liboctavius_core-d6f29ee5d22080bf.rlib` had SHA-256 `C686EFBF2657E92F83D515836FA7FE0D505F0C82AECFB3B05865A5CE3B8DCE1D`. The artifact has no source-build attestation. Current source independently exhibits the same endpoint construction. Native desktop behavior after validation remains unverified.

**Partial** The planner and native overwrite map using `details.speed`, while evaluation uses `timeRemap` and `playbackRate` in `clip_eval/source_time.rs:96-110`. Static rate parity and keyframed speed require separate tests. The source hashes for this review were `90BB30EEB55C5147177F1854835707F886E0521F81DC7204F62FC3E7A7CDC13C` for timeline_ops.rs and `83D23B01793B26F58D534283E18C015E295238423BCFAE782D5DEC2134D2005D` for timeline-overwrite.ts.

## Correction specification

Use the existing authoritative time mapping and an ordered source interval for each surviving display interval. Preserve reverse direction as clip metadata. For time-varying speed, integrate over the original clip-local time domain and rebase the surviving automation, including boundary values. Reject unsupported cases explicitly until the native owner can represent them correctly. Avoid adding another independent mapping.

Compare native and UI plans for forward, reverse, static rate, variable rate, linked clips, transition handles and overwrite at either edge. Check source samples on both sides of each boundary, undo/redo, and persisted reopen. Keep frame rounding and exclusive endpoints consistent with the evaluator.
