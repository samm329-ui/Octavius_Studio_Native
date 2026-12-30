# Connection evidence

## Executed checks

From `apps/editor-ui`, Node ran with `--import tsx --test --test-concurrency=1 --test-reporter=spec`. Both runs exited 0.

| Run | Passed | Failed | Test files under `tests/` |
|---|---:|---:|---|
| A | 87 | 0 | `keyframe-native-dispatch-k1a.test.ts`, `keyframe-native-failure-ea05.test.ts`, `keyframe-undo-rehydration.test.ts`, `native-keyframe-track-batch.test.ts`, `native-gesture-batch.test.ts`, `native-projection-transactions.test.ts`, `native-authority-hydrate-contract.test.ts`, `transition-visual-target-guard.test.ts`, `transition-placement-contract.test.ts`, `transition-params.test.ts`, `transition-id-parity.test.ts`, `command-mailbox.test.ts`, `native-preview-drag-regression.test.ts`, `native-audio-structure-invalidation.test.ts` |
| B | 121 | 0 | `integrated-four-panel-workflow.test.ts`, `native-preview-scrub-contract.test.ts`, `native-preview-revision-contract.test.ts`, `native-seek-pathway.test.ts`, `native-seek-session-contract.test.ts`, `native-history-contract.test.ts`, `native-persistence-contract.test.ts`, `export-workspace-contract.test.ts`, `effect-param-coalescer.test.ts`, `adopted-transition-contract.test.ts` |

Run A covered single native calls, rejection and stale rollback, gesture lifecycle, superseded projections, mailbox ordering and saturation, transition guard and ID contracts, and audio callback ownership. Run B covered integrated frontend workflow, seek routing, paused Preview scheduling, persistence and history clients, export response contracts and effect coalescing. Tests use source assertions and/or simulated dependencies. Their execution times do not measure editor latency.

## Coverage limits

No live Tauri round trip, Rust build, desktop GUI, GPU capture, audio-device measurement, export pixel comparison, multitrack stress run or sustained memory measurement was performed for this pass. Tests can cover a helper without proving the entire physical loop. The 208 passing tests do not imply 208 independent end-to-end scenarios.

## Validation

The documentation is checked for local link resolution, unique connection IDs and references from the failure register. Runtime acceptance remains open for each live path identified in the register.
