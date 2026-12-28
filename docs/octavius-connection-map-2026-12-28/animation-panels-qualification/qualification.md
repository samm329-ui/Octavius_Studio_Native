# Risks and verification

## Findings

| ID | Evidence and scope | Verification needed |
| --- | --- | --- |
| AP-01 | Confirmed source behavior: `octavius-core/src/keyframes.rs::sample_number` sets `preset_params: None`, while `canonical_keyframe_tracks` passes parameters to the snapshot. The same file contains `phase0_core_sampler_drops_preset_params`, which explicitly characterizes the former behavior. A search within `rust/engine/crates` found references in tests and the definition, including split/edit tests. No direct non-test caller was found in that search. This does not establish a rendered-frame defect. | Trace any indirect or external callers and compare parameterized spring samples in the panel, native render and export. Correct only the affected path if divergence is reproduced. |
| AP-02 | Risk: per-key native commands use boolean acknowledgements and conditional local rollback. Multiple edits to the same track can overlap; a failed older edit will not overwrite a newer local track. Source inspection alone cannot establish convergence for all response orders. | Delay and reject add/move/update responses in both orders, then compare native envelope, editor projection and keyframe store. Include undo and project replacement. |
| AP-03 | Risk: curve commit clears staging while the native commit runs asynchronously. Revision fencing and reconciliation are present. Selection changes and another gesture during that interval need integration evidence. | Delay batch completion, change clip/property, start another edit and reject the first. Verify no stale track or Preview remains. |
| AP-04 | Risk: transition application waits for the local store to contain a transition. Optimistic projection can precede native acceptance. | Reject native apply after local insertion. Check toast, selection, revision, persisted transition and Preview after reconciliation. |
| AP-05 | Risk: transition parameter updates merge against the currently rendered `transition.params` in `panels/transition-panel.tsx`. Rapid updates may use an older closure. | Exercise simultaneous parameter edits and delayed IPC. Compare both values in the final native project. |
| AP-06 | Source behavior: runtime export can use CPU fallback or require GPU for certain transition kinds. Catalog availability alone cannot establish visual parity. | Verify each enabled host kind at start, midpoint and end, including unsupported hardware and preview/export comparisons. |

Only AP-01 is a confirmed difference between the two source conversion paths. Its runtime impact is unproven. AP-02 through AP-05 are investigation risks. AP-06 describes backend capability limits and an outstanding parity check. No runtime reproduction is claimed.

## Existing test evidence to inspect

The following tests exist in `apps/editor-ui/tests/`. They were not run for this audit.

- `keyframe-native-dispatch-k1a.test.ts`, `keyframe-native-failure-ea05.test.ts`, `keyframe-undo-rehydration.test.ts`
- `keyframe-editing.test.ts`, `keyframe-typed-roundtrip.test.ts`, `keyframe-segment-golden.test.ts`
- `curve-evaluator.test.ts`, `easing-parity.test.ts`, `source-time-easing-parity.test.ts`
- `transition-visual-target-guard.test.ts`, `transition-placement-contract.test.ts`, `transition-params.test.ts`, `transition-easing-parity.test.ts`
- `native-keyframe-track-batch.test.ts`, `native-gesture-batch.test.ts`, `command-mailbox.test.ts`

Native candidates include `rust/engine/crates/octavius-playback/src/keyframe_chain.rs`, `transition_chain.rs`, `octavius-core/src/reducer/tests/transition_tests.rs`, and `octavius-app/tests/transition_visual_guard.rs` under the same crates root. Test presence does not establish a passing result.

## Qualification sequence

1. Verify keyframe add, delete, move, value and interpolation on clips starting after zero. Check selection, locked tracks, undo/redo and persisted reload.
2. Verify curve handle edits, presets with custom parameters, each-pair edits, clipboard paste, Apply, Reset and Revert. Include discrete and time-remapped properties.
3. Verify transition BETWEEN and OUT placement, handle limits, duplicate and overlapping windows, duration drag cancellation, reverse and parameters.
4. Inject delayed and failed IPC while switching selection and projects. Compare canonical project state with all frontend projections after each operation.
5. Compare Preview and exported frames at exact key times, segment interiors and transition boundaries. Capture audio where animated audio properties are involved.
6. Measure pointer-to-visual latency, IPC rate, frame time and queue depth on representative large projects. Record hardware, build and percentiles before ranking paths by speed.

Desktop, physical Preview and export qualification remain open. No source fixes or test executions are represented by this audit.
