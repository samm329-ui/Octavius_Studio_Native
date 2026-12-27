# Tauri IPC boundary evidence

## Existing boundary tests

The [isolated run](tauri-ipc-isolated-retry.log) passed all 17 existing
`ipc_boundary_tests`. These use Tauri's mock runtime, registered command
dispatch, JSON argument decoding, managed state and the response envelope.
They cover argument rejection, origin checks, project-save capabilities,
recovery path handling and unknown export jobs. The load test explicitly
asserts that the Wry-only command is unavailable under the mock runtime.
Native dialogs and the real WebView are outside this run.

The original full test build exhausted available host memory before tests
ran. The isolated runner copies the shell sources to a temporary directory
and narrows the test module list. Production source in the repository stays
unchanged. The [build failure](tauri-ipc-build-failed.log) and
[allocation failure](tauri-ipc-codegen-512.log) retain the diagnostics.

## Fenced editing and event publication

The [fenced test](fenced-ipc-audit.rs) and [observed output](tauri-fenced-lean-retry.log)
exercise the registered project envelope, fenced dispatch, transaction
lookup and fenced batch commands in Tauri's mock runtime. A transition
duration edit commits revision 1. Replaying the same transaction returns
the same receipt, and a new transaction with the stale fence is rejected.
A two-command batch commits revision 2 and replay returns its receipt.
The native event listener observes revisions 1 and 2. The first edit
evaluates to incoming opacity 0.25 at 1875 ms. The final project saves
and reopens with the 500 ms duration and reverse flag.

For the fenced test, the disposable copy substitutes `MockRuntime` for
the two fenced commands' Wry app handles and makes the event helper
runtime-generic. It enables the four command entries under test
configuration and removes the Wry builder's handler invocation in that
copy. The command bodies and event payload code are retained. The
test invokes the registration macro with the mock builder. The lean
variant disables unrelated test modules and functions in the copy to
fit host memory. These adaptations limit the claim to mock IPC and
native execution. The real WebView2 transport, frontend event delivery,
GPU presentation and desktop save command remain unverified.

Run from the repository root with the existing Rust and GStreamer SDK
and the cached dependencies.

```powershell
python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py
python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory
```

## Mounted transition panel through mock IPC

The [combined run](panel-tauri-mock-retry.log) mounts the real transition
editor, TypeScript EngineStore, dispatch facade and native content router.
Headless Edge interacts with duration, alignment, reverse and easing.
The loopback adapter forwards each command to Tauri's mock IPC dispatcher
in the isolated native process. The four committed receipts advance
revisions 1 through 4. The test checks the local projection, evaluated
opacity and reopened project fields at the matched times.

The frontend still uses a loopback adapter in place of the WebView2
invoke transport. This run does not establish production event
subscription or pixel presentation. The separate native test above
checks event emission to a Rust listener.

Run the combined test with

```powershell
python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve
```

The runner uses temporary source copies and removes its junctions before
cleanup. It requires Windows and the same SDK prerequisites as the shell
build. The existing test configuration excludes several Wry commands,
so the unadapted suite cannot certify their production registration.
