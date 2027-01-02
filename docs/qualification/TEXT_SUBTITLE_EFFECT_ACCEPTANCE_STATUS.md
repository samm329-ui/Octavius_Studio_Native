# Text, Subtitle and Effect acceptance status

## Release gate

**Not qualified.** The native checks and focused integration tests pass. The full frontend suite still fails, and interactive desktop acceptance has not been completed.

## Verified

- Rust core library tests passed 411 tests.
- Rust application library tests passed 332 tests, with 2 ignored.
- The project-file text round-trip test passed.
- The desktop Rust build passed `cargo check`.
- The frontend passed TypeScript checking.
- Focused tests exercised the real Rust Store through the bridge probe, including text changes, multi-selection, scoped cancellation, effect ordering, keyframes, undo and redo.
- Focused tests covered caption parsing, slider coalescing and cancellation, and native preview ownership contracts.

## Changes made

- Bound slider requests to one in-flight update and one pending value. Close or cancel the native edit scope when the gesture ends or the selection changes.
- Avoid allocating a native scope for an untouched slider.
- Preserve the original undo and redo history when a scoped gesture returns to its starting value.
- Allow validated text edits that already match one selected clip to coexist with changes to other selected clips. Invalid edits still reject the atomic batch.
- Flush completed text drafts when the inspector closes before the debounce expires, subject to the project-switch fence.
- Align typography preset presentation with native values and show a status when native preview is unavailable.
- Make duplicate subscription cleanup idempotent.

## Full frontend result

The final run reported 4,075 tests, 3,929 passed and 146 failed. The runner used `--test-force-exit` because earlier runs left test processes alive. The failure count includes suite-level failures.

The detailed local log is at `%TEMP%\\octavius-acceptance-frontend-final.tap`. Failures include legacy frame-stream expectations, tests that still assume synchronous local content mutations, and other contract failures that require individual classification. The remaining failures have not all been proven to be test-only.

## Remaining acceptance work

- Classify and repair the remaining frontend failures while retaining behavioral coverage of the native execution path.
- Verify native presentation with interactive overlays and editing in the actual desktop application. The source currently uses native-only program presentation, so a hidden or unavailable native surface requires runtime verification.
- Verify text and subtitle rendering, font fallback, Unicode, effect animation and preview/export parity on representative projects.
- Verify sustained playback, audible output, seek latency, cancellation, shutdown and resource usage on the target hardware.
- Run the release build and repeat the required desktop acceptance scenarios before declaring the release ready.

## Reproduction

Run the Rust library checks with `cargo test --offline --manifest-path rust/engine/Cargo.toml -p octavius-core -p octavius-app --lib -j 1`.

Build the integration probe with `cargo build --offline --manifest-path rust/engine/Cargo.toml -p octavius-app --example editor_bridge_probe -j 1` and point `OCTAVIUS_STORE_PROBE` at the resulting executable before running the frontend tests.
