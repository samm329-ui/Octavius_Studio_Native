# Test evidence

Windows, Node 24.12.0, Cargo 1.97.1. Branch `production-readiness`, baseline `eae75f6bd`. Tests ran sequentially. Durations below are test execution times and do not measure editor latency.

## TypeScript

From `apps/editor-ui`

```powershell
node --import tsx --test --test-reporter=spec tests/timeline-overwrite-keyframes.test.ts tests/timeline-audio-ownership-regression.test.ts tests/command-mailbox.test.ts tests/timeline-locked-overwrite-regression.test.ts tests/timeline-overwrite.test.ts tests/timeline-drag-session-contract.test.ts tests/timeline-trim-lifecycle.test.ts tests/timeline-delete-ownership.test.ts tests/timeline-facade-contract.test.ts tests/timeline-native-authority-contract.test.ts tests/ripple-delete.test.ts tests/audio-param-sync.test.ts
node node_modules/typescript/bin/tsc --noEmit --incremental false --pretty false
```

102 tests passed, zero failed, 12 suites, approximately 5.8 seconds. Typecheck exited 0 in approximately 29 seconds. An earlier run of the three previously failing tests reproduced all three failures before the fixture and assertion corrections.

The tests cover locked linked companions, shared boundary fixtures, numeric animation samples around trims, malformed animation rejection, unsupported interactive color splits, superseded audio responses, project/session changes, mailbox ordering and selected gesture contracts. Source-contract tests establish wiring only. They do not establish GUI or IPC behavior.

An additional run from `apps/editor-ui` used

```powershell
node --import tsx --test --test-reporter=spec tests/native-projection-transactions.test.ts tests/native-authority-hydrate-contract.test.ts tests/timeline-drag-session-contract.test.ts tests/timeline-locked-overwrite-regression.test.ts
```

32 tests passed. These overlap the earlier run and should not be added to it as unique coverage. A separate in-memory check invoked `reconcileNativeProjection` with a simulated authoritative snapshot after an optimistic move and compared restored clips and tracks. It passed. This check did not use a live Rust or Tauri endpoint.

The user subsequently reported that desktop smoke operations were working. No per-operation artifacts were supplied.

## Rust

From `rust/engine`

```powershell
cargo test --locked -p octavius-app locked_linked_overwrite_rolls_back_the_preceding_move --lib
cargo test --offline -p octavius-core resolve_overwrite --lib
```

The first command passed one test. It applies a move to a probe, confirms overwrite rejection, and checks the fenced store restores the complete serialized project and fence after rejection. It ran before the GPU manifest/lock mismatch was observed.

The second command passed five tests. The shared JSON fixtures cover exact, sub-millisecond, frame-sized and unrelated-group boundaries. The offline command temporarily added the existing GPU manifest's serde dependency to the lockfile. The generated lockfile change was removed after verification, preserving the original lockfile. With the current manifest, `--locked` fails before compiling. Rust emitted existing unused-code warnings.

## Coverage limits

The store test does not exercise Tauri IPC. Native audio ownership enforcement was inspected in the handlers; device playback and delayed native application were not tested. No actual desktop GUI, screenshot, export parity or application resource measurements were collected. Earlier in-memory experiments used seeds 123456789 and 40321 for selected geometry and edit paths. These did not cover exhaustive permutations.
