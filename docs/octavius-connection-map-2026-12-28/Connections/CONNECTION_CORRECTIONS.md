# Connection correctness corrections

## Scope and decision

The existing Tauri commands, native store, binary frame channels and job events remain in use. Native status records supply recovery where events or invoke responses can arrive late. Changes are confined to communication and lifecycle handling. Caption placement and rendering algorithms were left unchanged.

## Corrections

| Boundary | Implementation and resulting contract |
| --- | --- |
| Export | `native-event-bridge.ts::subscribeNativeEvent` exposes native registration readiness and disposal. `tauri-export-adapter.ts::tryTauriExport` waits for both listeners before starting, filters by job ID, and polls `octavius_export_status` for missed terminal events. An unavailable or expired record rejects with the job ID. The existing native snapshot is retained. |
| Export worker | `export.rs` prevents a late worker from registering an artifact after watchdog failure and removes queued cancelled requests. Explicit clearing of finished queue records can still make an old status unknown. |
| Caption generation | `captions_dto.rs`, `captions.rs`, `native-captions-client.ts` and `timeline/header.tsx` carry the same job ID through progress and result. The UI filters progress, cancels the matching job, disposes the listener, and checks project-switch generation before dispatching results. |
| Clipping | `clipping.rs` reserves a clip under one lock, rolls back failed thread launch and records worker panic as failure. `clipping_worker.rs` fences publication against project changes and cancellation. `clipping_import.rs` verifies the source fingerprint and rechecks the project epoch and source path before mutation. |
| Audio | `audio.rs`, `state/core.rs`, `project.rs` and `vcs.rs` track the installed project epoch and audio revision, reject stale play/seek, and invalidate sessions on project replacement. Session play reports armed or buffering, and pause distinguishes no session and already paused. `native-audio-transport.ts` exposes these results. Device output remains native. |
| AI stream | `ai/gateway/stream.rs` rejects duplicate active IDs, signals cancellation on channel send failure and removes the registration on return. `stream_sink.rs` stops reading after cancellation during event delivery. The frontend cancellation path reports unconfirmed cancellation. |
| Voice | `ai-voice-add.ts` reports unconfigured generation directly. The absent HTTP route is no longer called. |
| Preview | `frame_stream.rs` serializes attachment changes with accounting and releases only the acknowledged context/sequence. Retired entries stay charged until their own receipt arrives. `webgpu-preview-canvas.tsx` retries idempotent fetch/upload receipts and reports persistent failure. Fetch and GPU submission remain separate stages. |
| Blob ingest | `models.rs`, `state/core.rs`, `media.rs` and `app.rs` bind uploads to the starting project epoch and retain bounded terminal results. `native-media-client.ts` and `native-ingest.ts` recover a timed-out finish through `octavius_ingest_blob_status`, validate chunk counts, and avoid aborting an uncertain finish. |
| Desktop export routing | `tauri-export-adapter.ts` selects IPC in the desktop shell. The legacy loopback WebSocket is outside the packaged CSP and has no established packaged listener. Browser-only legacy routing remains available. |
| Telemetry | `mds-client.ts::flushMdsEvents` counts accepted events as sent and rejected events as dropped. Invalid receipts count as failed delivery. |

## Verification and limits

Focused TypeScript syntactic and semantic checks cover the changed frontend source files, including the WebGPU ambient declaration. Rust files were parsed with `rustfmt --emit stdout` without rewriting them. Focused Node contract tests cover ingest, audio transport and export. No broad build or test suite was run.

Native compilation and hardware behavior remain unverified. In particular, observe device playback, GPU submission and native surface fallback on the packaged desktop application. Acknowledgement retry exhaustion remains visible to the monitor and native accounting stays bounded until a receipt arrives or the process exits. Status records are process-local and can expire. Upload recovery cannot establish a result after process termination.

The command inventory and earlier assessment describe the wider architecture. This pass does not establish complete runtime coverage of every registered command, browser worker, HTTP route or playback event. Project replacement and missed-event behavior still require integrated runtime checks. No release qualification is claimed.

## Evidence and remaining work

- Branch before and after the work was `production-readiness` at `eae75f6bd6b4ce48b8ba08a729d9d04bffd2da81`. No commits or pushes were made. The working tree already contained extensive changes, including changes in several files touched here.
- Focused Node runs passed 49 tests across `native-asset-ingest-contract`, `native-audio-transport-contract`, `native-export-driver-contract`, `native-audio-stale-play` and `native-audio-structure-invalidation`. New cases cover early export completion, listener rejection and recovery after an ingest finish timeout. Audio test doubles now return the native armed outcome.
- Selected-file TypeScript checking reported zero diagnostics. The check included the audio driver and WebGPU ambient declarations. Rust syntax parsing succeeded for the changed native files. Native type checking and Rust unit tests have not been run.
- The frame-stream unit test for a retired attachment receipt was added for a future focused native test run. Real IPC loss, device readiness, source-monitor behavior and GPU presentation remain unverified.
- Remaining acceptance work includes native compilation, runtime project-switch and playback-ended recovery checks, validation of all browser worker and local-service lifecycles, and full command-by-command coverage. A failed frame acknowledgement is retried a bounded number of times. Persistent failure is reported and retained bytes remain charged.
- Existing mailbox transaction recovery, revision fences and native project authority were retained. Their integrated behavior under delayed responses and project replacement has not been established by these checks.

## Files touched

Under `apps/desktop/src-tauri/src/` the changes are in `ai/gateway/stream.rs`, `ai/gateway/stream_sink.rs`, `app.rs`, `models.rs`, `state/core.rs`, `frame_stream.rs`, and the following `commands/` files

- `audio.rs`, `captions.rs`, `captions_dto.rs`
- `clipping.rs`, `clipping_import.rs`, `clipping_worker.rs`
- `export.rs`, `media.rs`, `project.rs`, `vcs.rs`

Under `apps/editor-ui/src/features/editor/` the changes are in

- `bridge/native-event-bridge.ts`, `bridge/native-audio-transport.ts`, `bridge/native-captions-client.ts`, `bridge/native-media-client.ts`, `bridge/native-ingest.ts`, `bridge/mds-client.ts`
- `player/native-audio-driver.ts`, `player/webgpu-preview-canvas.tsx`, `timeline/header.tsx`
- `render/tauri-export-adapter.ts`, `menu-item/ai-voice-add.ts`, `ai/gateway/gateway-client/part_02.ts`

The changed tests are `apps/editor-ui/tests/native-asset-ingest-contract.test.ts`, `native-export-driver-contract.test.ts`, `native-audio-stale-play.test.ts` and `native-audio-structure-invalidation.test.ts`. This document and the assessment link were updated under `docs/octavius-connection-map-2026-12-28/`.
