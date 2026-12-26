# Remaining work and qualification limits

## Current blockers

| Severity | Blocker | Cause and closure evidence |
|---|---|---|
| P0 | Independent legacy cancellation | `dispatch.rs::begin_batch` and `cancel_batch` share one project snapshot and a nesting stack without producer identity. Checkpoints handle properly nested calls, but independent edits can be captured by another control. `engine-core/store.ts` has the same lifetime limitation. The long-lived task in `ai/runtime/agent-tasks.ts` and gesture bridges use shared boundaries. Introduce explicit ownership through each producer and command path, with isolated staging or a verified serialized lease. Test overlapping edits in both close orders, cancellation, stale requests, undo/redo and replacement. Preserve independent edits and history. Atomic fenced batches already reject an open legacy batch. |
| P0 | Desktop integration | Previous launch was rejected with `blocked by policy`. The real Store fixture uses JSON-lines transport and cannot verify Tauri, WebView, IME, input or presentation. Run the release through an approved interactive session when available. Do not bypass the restriction. |
| P1 | Physical audio and GPU lifecycle | No supported physical loopback was established. Offline audio tests and a real GPU pipeline creation test do not measure AV drift, callback deadlines, device loss or queue completion. Qualify on supported hardware. GPU counter samples matched no test PID. |
| P1 | Release packaging | NSIS default and zlib attempts failed with a datablock mapping error. The unsigned MSI contains `chrome_launch_probe.exe` and WiX ICE40, ICE57 and ICE61 warnings. Resolve the distribution decision for the on-demand diagnostic, investigate NSIS resource size and validate signed install/upgrade on a clean machine. Preserve existing diagnostic functionality during any change. |
| P1 | Integrated resource and export qualification | The synthetic index benchmark and modeled export reservation do not establish concurrent OAMR behavior, actual desktop admission, complete PCM/caption parity or process-tree runtime usage. Exercise the workload and cleanup matrix in `QUALIFICATION.md`. |

The historical sections below retain earlier findings and their original context. Current outcomes are recorded in [the completion verdict](V21_COMPLETION_VERDICT.md).

## Source work still needed

- Coordinate gesture identity, native receipts and cancellation across overlapping editing controls. Qualify linked edits, IME and undo in the desktop UI.
- Extend store-originated change descriptors and incremental topology handling for ripple and overwrite. Small membership changes reuse sorted span order without transitions, while complex changes safely rebuild the interval index.
- Complete dependency expansion and intermediate cache contracts for adjustment layers, animated text, effects and routing. Compare against full evaluation and rendered pixels.
- Complete GPU allocation and child-process accounting, other background admission integrations, and preview fence and residency qualification.
- Establish playback/export parity across representative projects and complete browser process and remaining panel measurements.

## Runtime qualification limits

No physical device loopback, target GPU stress, or interactive desktop editing session has been performed. The offline resampler tests cannot establish device latency, callback cost, underruns or the ±20 ms synchronization target. Long-source waveform and memory behavior remain unqualified. These require representative media and the target hardware or an interactive session.

Failed and interrupted commands, their logs and recovery are recorded in `TEST_EXECUTION_LOG.md`. A successful build establishes compilation only.

## Integrated follow-up

- The real Store round trip reproduced a shared legacy batch cancelling another control's effect change. Independent ownership for effect and agent interactions remains open. The characterization test records the current behavior and does not establish a fix.
- The export fixture covers the reservation scope around a running pipeline and failure. Admission-wait cancellation, the shell's actual worker scope, and stale preview publication still need integrated coverage.
- The isolated desktop launch was rejected with “blocked by policy.” The WebView/Tauri round trip and physical device and GPU gates remain unverified.


## Correctness and resource ownership closure

- Editing closure remains incomplete. The legacy effect and agent batch APIs still share global boundaries. Overlapping live effect controls and cancellation may interact with them. Native trim and curve drafts no longer send live native writes before commit, so native preview follow during these gestures needs desktop verification and an interaction-scoped preview contract if required.
- The transaction tests exercise the coordinator with an injected authoritative reader. Native Store batch tests exercise real receipts and history separately. A full UI → Tauri → Store → descriptor → evaluation integration test, including linked ripple/overwrite, undo during reconciliation and project switch, remains required.
- Evaluation uses conservative signature comparisons and a bounded clip result cache. Store-originated dependency propagation for all routing, adjustment and topology cases is not established. Preview cost on large projects remains unmeasured.
- Audio Lab uses a planning estimate, not allocator telemetry. Whole-buffer processing is not interruptible throughout DSP. Long or high-channel-count jobs may be denied by the shared budget. Windowed processing and cancellation latency need qualification.
- Export cancellation/output cleanup is tested separately from the desktop admission boundary. Full admission → render → cancellation → release integration and stale preview publication need end-to-end tests. GPU device loss, physical fence completion and actual residency require hardware evidence.
- Physical audio loopback, callback timing, AV synchronization, pixel/PCM parity and integrated large-timeline workloads remain unverified. The historical 480-second timeout remains UNKNOWN with no inferred command association.

### Next qualification milestone

Run a desktop integration harness that drives overlapping linked moves, ripple trim, effect controls, IME composition, undo/redo and project replacement through the real Store. Compare the final native envelope and UI projection, then evaluate the same snapshot at affected and unaffected times. Exercise cancellation after export admission and assert reservation release and stale-preview rejection. Capture process-tree private memory and separate GPU estimates from physical GPU counters.

Source inspection of `ReadbackLease::drop` shows that mapped or mapping-pending buffers are dropped and accounted once. Clean buffers may return to the bounded owner-local ring. The executor only pools a texture when its Arc has a single owner, and checks pressure before pooling. These checks do not establish physical submission completion. Verify queue completion, device loss and cancellation on target GPUs before approving the hardware gate. Decoder cursors remain independently owned.
