# Verification summary

## Current mission verdict

V2.1 is **INCOMPLETE**. The release executable and MSI built successfully, and the final UI suite passed 4,206 tests. Independent legacy cancellation remains a correctness defect. Desktop interaction, physical audio, GPU lifecycle and release installation remain unverified. NSIS failed and the MSI includes a diagnostic binary. See [the completion verdict](V21_COMPLETION_VERDICT.md) for the evidence, artifact hashes, resource measurements and limitations.

The sections below record earlier execution milestones. Their qualification statements describe the state at those milestones.

The migration is partially implemented. Focused tests and the debug desktop build passed. Release qualification has not been performed. The command log contains the full commands, budgets, process IDs and durations. Resource samples are stored beside the corresponding logs.

## Results

| Phase | Verification | Result | Elapsed |
|---|---|---|---|
| 1 | `phase1-waveform-integration-final.log` | 14 waveform cache tests passed | 90.3 s |
| 1 | `phase1-store-final.log` | Persistent chunk validation and corruption recovery passed | See command log |
| 1 | `phase1-stream-metrics.log` | Two-stream AAC decode comparison passed | 20.1 s |
| 2 | `phase2-device-filter.log` | Three resampler tests passed | 80.3 s |
| 2 | `phase2-device-clock-final.log` | Device-rate clock test passed offline | 190.6 s |
| 3 | `phase3-gesture-reconciliation.log` | 13 gesture and batch tests passed | 10.0 s |
| 4–5 | `phase4-membership-random.log` | 34 interval tests passed, including repeated membership edits against full reconstruction | 30.1 s |
| 5 | `phase5-expanded-dependencies.log` | 31 interval and dependency tests passed before the membership extension | 50.2 s |
| 7 | `phase7-warm-test.log` | Optional render-ahead admission policy test passed | 90.3 s |
| 8 | `phase8-export-cancel.log` | Cancellation leaves no partial output in the fixture | 70.2 s |
| 9 | `phase9-panel-types.log` | Editor TypeScript typecheck passed | 10.0 s |
| 9 | `phase9-app-membership-final.log` | Debug desktop build passed | 220.6 s |

## Failures and recovery

- The initial decoder comparisons exposed packet-boundary trimming and channel geometry errors. The corrected two-stream fixture passed in `phase1-stream-metrics.log`.
- Early app compilation exposed missing integration symbols and an incorrect accounting method. The shell check and persistent-store test subsequently passed. One command exceeded its 480-second budget and was terminated. The timeout record does not retain its command association. Later focused tests and the debug build completed.
- A device-resampler test still called the old callback adapter signature. The test was updated and the focused recheck passed. A separate compilation was interrupted before producing a test result. The subsequent clock test passed.
- The first membership test run expected full rebuilds for clip replacement. The assertion was updated to verify reuse and the inserted and removed descriptors. The subsequent interval suite passed.
- The PowerShell `pnpm` shim launch failed before typechecking. `pnpm.cmd` completed the typecheck.

These checks establish the listed fixture behavior. Physical audio timing, interactive editing, GPU fences, full playback and export parity, process-tree usage and release latency remain unverified. See `QUALIFICATION.md` and `BLOCKERS.md`.

## Desktop build

The final command was `cargo build --bin octavius-tauri-shell` in `apps/desktop/src-tauri`. It exited successfully with compiler warnings. The build is an unoptimized debug build.

The executable is `D:/octavius-tauri-target/debug/octavius-tauri-shell.exe`. Its last-write timestamp was 2026-12-26 00:32:41 India Standard Time (UTC+05:30). The file was 146,245,632 bytes. This build does not establish a successful interactive launch.


## Correctness and resource ownership closure

The isolated debug executable `D:\octavius-closure-target-97jhtehh\debug\octavius-tauri-shell.exe` has SHA-256 `a026d5fd6aa03718b432ac5d36500d859db7070969a78f0c44b9eb569e1276d0`. Build command was `cargo build --bin octavius-tauri-shell` from `apps/desktop/src-tauri` with `CARGO_TARGET_DIR=D:\octavius-closure-target-97jhtehh` and four build jobs. The original executable hash is `4df84b445c267daa65f6e7f685ffdd13efc27b979f6665f97a321a6d1618dde7`.

Focused checks include native fenced batch atomicity/idempotency and undo/redo, interval evaluation against reconstruction, resource pressure accounting, Audio Lab estimates, offline playback clock conversion and callback source checks, UI dispatch/drag/trim/effect contracts, IME lifecycle, the requested audio and waveform tests, TypeScript type checking, scoped rustfmt and git diff whitespace checks. The full command records distinguish build success from test success.

Failed attempts were preserved. The initial UI contract checks exposed stale test expectations and an unhandled native leg. The desktop and device-resampler attempts exposed an incorrect associated probe call and a duplicate probe after the first correction. The focused tests and desktop build were rerun successfully after correction. No release build, physical loopback or hardware qualification was performed.

## Integrated follow-up

The opt-in Store integration passed with production TypeScript dispatch and a JSON-lines transport to the real Rust Store. It also characterized a remaining legacy cancellation hazard. The final TypeScript check passed. The export reservation fixture passed after correcting its initial zero-width settings. Logs and exact commands are in [the execution log](TEST_EXECUTION_LOG.md).

The isolated debug build used `D:\\octavius-integration-target-d0f65a9a` and a distinct application identifier. Its SHA-256 was `8b471f33e91c6d772f6b86325b5f957f1620047e2b965dc8c7f07556af56b2fb`. The original and previous candidate hashes were independently rechecked and matched. Desktop launch was blocked by tool policy, so interactive qualification remains open.

The follow-up snapshot comparison recorded nine caption-style paths changed during the work. The user has identified these as intentional external work. They remain protected and preserved. The comparison also identified the intended test-only export change. See [the preservation record](phase25-preservation.log).
