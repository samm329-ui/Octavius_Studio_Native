# WebView2 and audio contention review

## Scope and baseline

Source HEAD `d1a551a1063434d064548e0b35a6bbc1dde548d0`, branch `production-readiness`. Tracked changes were absent at inspection. Existing untracked files were preserved. This review did not run desktop playback or change application behavior.

## Evidence boundary

The historical ETW analysis reported 2.747 s and 4.125 s of FFmpeg post-open ready time for PIDs 25680 and 43108, versus 0.071 s for PID 36368. WebView2 accumulated the largest CPU occupancy during the two slow intervals, followed by Octavius. The initial FFmpeg priority and affinity were 8 and 255 in all three cases. These are interval-level observations, not attribution to a React component.

The recorded capture path `D:\octavius-audio-acquisition-bench-20261230\lifecycle-etw-20261230-060022\desktop.etl` is absent on this machine. The original CPU samples and matching source maps were not available for re-analysis. The prior module-level attribution cannot establish which JavaScript function caused the most CPU work. The image-copy samples overlap and cannot be summed.

## Current source paths

| Path | Observed behavior | Evidence limit |
| --- | --- | --- |
| `player/native-transport.ts` | `installNativeTransport` listens for playback ticks and notifies registered listeners. | No current per-listener CPU measurements. |
| `player/native-transport-driver.ts` | `applyNativeTransport` updates the anchor and playhead; it dispatches playing state only on transitions. | The source already avoids repeated unchanged playing-state dispatch. |
| `player/live-playhead.ts` | `stepNativePlayheadClock` samples the local anchor on rAF. `dispatchStoreThrottled` limits normal store updates to 100 ms. | The older per-frame store cascade was a documented historical issue. Current cost needs measurement. |
| `timeline/playhead.tsx` | `Playhead` writes position through a direct store subscription and a playing-only rAF loop. | The code avoids per-tick React commits for position. No current render cost established. |
| `timeline/items/audio-waveform.tsx` | `AudioWaveform` is memoized. Lane and SVG path calculations use memoized dependencies. | No evidence here that unchanged waveforms are a leading CPU consumer. |
| `panels/session-health-notice.tsx` | `SessionHealthNotice` polls native session stats every 750 ms and records changed snapshots. | This is a recurring IPC path. No measured evidence it dominates CPU. |
| `engine/engine-core/store.ts` | `notify` can attribute synchronous listener time by name when the perf probe is enabled. | This measures listener execution, not all asynchronous React, raster or compositor work. |

All paths in the table are under `apps/editor-ui/src/features/editor/`.

## Existing narrow diagnostic seam

`render/perf-probe.ts` and `engine/engine-core/store.ts` expose a gated `store-listeners` section with listener names, calls, total and maximum elapsed milliseconds. `takePerfProbeSnapshot` returns the published sections. The probe is disabled when performance mode overrides it. The store publishes on a one-second window. A listener name can aggregate multiple subscribers. Elapsed time is not per-thread CPU time.

Use the existing probe on the same project and rapid-seek sequence to identify a costly synchronous subscriber. Use matching WebView2 JavaScript stack/source-map evidence for React commits and browser rendering costs. Collect per-PID CPU and FFmpeg ready/running/waiting intervals separately. If a specific redundant operation is measured, correct that operation and compare equivalent runs. Do not infer a component from `msedge.dll` samples alone.

## Decision

No application change is justified by the available component-level evidence. Preserve live-handoff v5, decoder cancellation, pool ownership, held-frame correction and existing buffer policy. No protected subsystem was modified. No new CPU, audio, endpoint or visual measurements were produced. Seek-to-endpoint recovery and physical A/V sync remain unqualified.
