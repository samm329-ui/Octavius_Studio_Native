# V2.1 mission implementation inventory

## Final additions

- `apps/editor-ui/tests/scoped-cancellation-integration.test.ts` exercises rejected atomic edits through the production facade and a real Rust Store, checking independent edits and undo history. The clipboard contract also checks missing local boundaries and shared native batches. `phase50-scoped-regression` and `phase52-ui-suite-final` passed.
- `stage-isolated-frontend.mjs` stages the existing frontend output in an isolated build copy. `tauri-bundle-override.json` and `tauri-nsis-zlib-override.json` retain the packaging experiments. The default MSI passed, and both NSIS compression attempts failed. The MSI includes the diagnostic probe. No existing application or diagnostic entry point was removed.
- `inspect-release.ps1` reads executable hashes, version and MSI metadata without installing or launching. `inspect-pe-imports.py` reads PE imports. The initial Windows PowerShell inspection failed and the `pwsh` retry passed.
- `gpu-counter-probe.ps1` and `gpu-counter-probe.py` collected Windows process GPU counters during a real-adapter test. No test PID matched a counter instance, so the result does not establish GPU memory use.
- `mission-runner.py`, `summarize-mission-resources.py` and `verify-mission-preservation.py` record bounded execution, sampled resources and baseline comparisons. The scripts and logs reside in this directory. The release source fingerprint and the later test-only fingerprint are identified in [the verdict](V21_COMPLETION_VERDICT.md).

This inventory describes the changes made during this mission. Earlier working-tree changes remain in place. The baseline patches and inventory are stored in the temporary directory recorded in the preservation report.

## Transaction boundaries

| Files | Cause and change | Verification and limits |
|---|---|---|
| `rust/engine/crates/octavius-app/src/dispatch.rs` | Nested legacy cancellation previously reused a caller-supplied snapshot while retaining the outer batch bookkeeping. The store now keeps nested checkpoints for project state, clip edits and audio-structure changes. Closing a nested batch consumes its checkpoint. | `phase26-store-suite` passed. This protects properly nested operations. Independent controls still share the global batch and can be cancelled together. Checkpoint copies also have project-size cost. |
| `rust/engine/crates/octavius-app/src/dispatch_fenced.rs` | Rejected gesture identities were not retained, permitting a changed payload to reuse an ID. Rejected receipts are now recorded and nested checkpoints are cleared when the store resets or rolls back. | Store suite covers repeat rejection and payload reuse. Fenced batches hold the store lock for the entire mutation and reject an open legacy batch. |
| `apps/editor-ui/src/features/editor/engine/engine-core/store.ts` | Mirror nested checkpoints locally and clear batch lifetime on project load. | `phase27-nested-ui` and `phase31-ui-suite` passed. Independent ownership remains unresolved. |
| `apps/editor-ui/src/features/editor/timeline/timeline.tsx` | Construct paste commands before opening the synchronous local batch and submit one fenced native batch. Previously the native global batch could overlap other controls. | UI suite and Store integration passed. Desktop interaction and native clipboard fallback remain unverified. |

The new `apps/editor-ui/tests/nested-batch-ownership.test.ts` exercises nested cancellation, undo/redo and replacement. The existing real-Store integration test still reproduces the independent-control defect. No claim of full legacy ownership closure is warranted.

## Qualification contracts

| Files | Cause and change | Verification |
|---|---|---|
| `rust/engine/crates/octavius-playback/src/scene/tests.rs` | The old test expected every revision to rebuild an interval index even when structure was unchanged. The replacement checks reuse, changed tracks and same-revision structural changes. | `phase28-cache-contract` passed. The full `phase32-playback` run was interrupted by its memory guard. |
| `rust/export/crates/evaluation/examples/timeline_scaling.rs` | Added a synthetic CPU timeline scaling measurement with reference comparisons and edit timing. | `phase28-timeline-scaling` passed at 100, 2,000 and 10,000 clips. It measures evaluation, not input-to-presentation or real media. |
| `apps/editor-ui/tests/animation-gestures.test.ts`, `apps/editor-ui/tests/clipboard-batch-contract.test.ts`, `apps/editor-ui/tests/editor-dispatch-authority.test.ts`, `apps/editor-ui/tests/native-command-snapshot.test.ts`, `apps/editor-ui/tests/native-content-driver-contract.test.ts`, `apps/editor-ui/tests/timeline-facade-contract.test.ts` | Updated source-contract checks and transport doubles to the scoped projection and atomic batch APIs. Kept negative checks for bypassed boundaries and stale direct dispatch sites. | The full UI suite passed in `phase31-ui-suite`. These structural checks supplement the real Store fixture and do not establish WebView behavior. |
| `rust/engine/vendor/transit/TRANSIT-ATTRIBUTION.md` | The expected legal attribution file was absent. Recovered the exact historical file from Git into a previously missing path. Its SHA-256 matches the existing preservation test. | The file hash is `1343464ae5a68d9182e129e873dd7fda5edfa53f255ae9da9c80aea846b9f252`. The UI suite includes its preservation check. |

## Build and evidence tooling

The mission runner records commands, working directories, timestamps, exit codes, logs, source fingerprints and sampled process-tree resources. Its guard terminates only its own child tree when memory or disk falls below the configured limits. The isolated frontend and target directories keep previous candidates untouched. The frontend source copy matched all 936 editor source files and 17 connector source files at the time of the build.

The production Webpack build passed after the default Turbopack build failed resolving Next font modules. The isolated staging script reproduces the output-copy portion of the existing Tauri frontend script without deleting the original output. The release build uses the normal application identity and the staged frontend path.

## Recovery

The mission baseline preserves the original staged and unstaged patches. Review the per-file diff sections in `mission-preservation.json` before reversing any individual mission hunk. Preserve unrelated changes and external caption and text work. No Git index or history operations were performed.
