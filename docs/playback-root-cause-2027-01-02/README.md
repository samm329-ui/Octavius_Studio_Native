# Playback and preview investigation

## Outcome

The desktop drag path issued a native seek for almost every pointer update. Each accepted seek rearmed the audio plan and invalidated the ring. Limiting intermediate native drag seeks to one per 50 ms reduced the observed seek count and loopback silence in the tested workload. The final release seek remains synchronous and exact. Browser behavior is unchanged.

The persistent black-on-reopen symptom was not conclusively isolated. The native surface sometimes remained inactive until playback began, including one startup with no presented frame across the five pre-interaction samples. Another reopen presented before interaction. A native presentation status alone cannot prove that the displayed image contains the intended pixels. No speculative preview fix was applied.

The longer H.264 fixture rendered at two sampled positions. RGB8 failed the native `gbr` matrix guard. Higher-depth and raw tests encountered timeouts and GStreamer conversion errors. These formats are not qualified for playback by this investigation.

## Navigation measurements

The same four-clip fixture was used for the two observed desktop runs per build. The probe played continuously, dragged the real ruler, captured WASAPI loopback and resumed. Counts below come from `comparison.json`. Silence means a captured packet with RMS below 0.00001. The measured drag interval excludes the first second after the last continuous sample.

| Run | Native seeks | Drag silence | Continuous silence | Recovery silence |
| --- | ---: | ---: | ---: | ---: |
| Baseline seed | 26 | 60 ms | 0 ms | 0 ms |
| Baseline reopen | 26 | 40 ms | 0 ms | 0 ms |
| Updated seed | 14 | 20 ms | 0 ms | 0 ms |
| Updated reopen | 14 | 20 ms | 0 ms | 10 ms |

These are two trials per build, not a guarantee of uninterrupted output. The baseline and updated executables were separately built and other pre-existing workspace changes were present. The results support reducing seek pressure, but do not isolate the limiter as the sole cause of every difference. An earlier comparison used stale embedded frontend assets and is excluded.

The process-tree sampler observed peak private bytes of 0.97–1.03 GB for baseline and 1.04–1.25 GB for updated runs. These are decimal GB and include the shell and descendants. Sampled sums are not GPU memory or allocation ownership. There was no demonstrated memory reduction. CPU time over each sampled run is in `comparison.json`. `thread-check/thread-summary.json` contains per-thread CPU time from an additional run. Thread descriptions were empty on this machine, so the thread IDs cannot reliably be assigned to functions.

## Causal path

1. The ruler, playhead and timeline lane use `useTimelineSeekThrottle` during native dragging. It retains animation-frame coalescing and limits issued intermediate seeks. Release handlers still commit the exact position.
2. `apps/desktop/src-tauri/src/state/transport.rs` accepts the seek and calls `accept_transport_seek` and, when ready, `arm_audio_session_if_ready`.
3. `rust/engine/crates/octavius-playback/src/audio_session.rs` rearms the session through `play_at_observed` and `publish_plan`. The worker adopts the new generation and publishes PCM blocks to the ring. The device callback consumes the ring.
4. Native device journals show repeated `plan_flush` and `plan_adopted` pairs. In the baseline seed, typical examples span roughly 7–19 ms. The loopback recordings show short silent packets during navigation even with all four clips prepared. This establishes repeated rearming as a source of avoidable work. It does not prove every silent packet came from a specific function.

`handoff-baseline` and `verified-after` contain timestamped device journals, loopback levels, process samples and application logs. The audio journals are diagnostic instrumentation and can affect timing. Their device submission events do not confirm physical speaker output.

## Native and browser boundaries

| Path | Observed responsibility |
| --- | --- |
| Timeline and transport | React handles gestures and visible state. Native transport owns playback position and audio session scheduling. The changed drag limiter reduces IPC requests. |
| Project restore | `editor.tsx` installs preview services and restores the UI projection. `commands/project.rs` hydrates native project state and synchronizes assets. Browser local storage still participates in startup recovery. Removing it requires migrating recovery and persistence consumers. |
| Program monitor | `scene/native-preview-surface.tsx` reports geometry and gates visibility. `preview_loop/render.rs` schedules native rendering, and `preview_surface/mod.rs` presents GPU textures. The live path disables GPU readback where possible. Still/manual requests and diagnostics can materialize CPU pixels. |
| Media resolution | `media_providers/resolution.rs` enforces project ownership or registered linked assets. An unregistered external file is refused. `media_providers/slots.rs` currently selects GStreamer exclusively for video preview; FFmpeg remains used in other paths. |
| Waveforms | `timeline/items/audio-waveform.tsx` and `clip-spectrogram.tsx` use native analysis when a native path exists. Browser fallback uses Remotion audio decoding and bounded UI caches. Missing native paths can still enter the fallback. |
| Audio lab | `AudioLabPanel.tsx` calls native processing and apply commands. Its separate audition player uses an HTML audio element and Web Audio analyser. This is active UI functionality. |
| Rotoscope | `panels/rotoscope/rotoscope-panel.tsx` constructs `ClipFrameProvider` and `RotoscopeEngineClient`. Browser video seeking, canvas pixel extraction and a worker support the panel. It is a remaining substantive browser media path. |
| Media import | `media-toolbar.tsx` contains a browser video/canvas thumbnail path. `drag/pointer-media-drag.ts` gates split prewarming off the native shell. These paths require consumer-by-consumer migration before removal. |

This audit traces the listed paths. It does not establish that every browser media API is unreachable in the desktop build. No stores or compatibility paths were deleted without verifying their consumers. The native preview path is not a universal zero-copy guarantee.

## Format checks

`media-manifest.json` records FFprobe metadata. The synthetic RGB16 log curve is a mathematical test curve, not a camera log profile. The uncompressed RGB48 sample is raw pixel video, not camera RAW. The half-float EXR sample is three seconds. No BRAW, R3D, ARRIRAW or other camera originals were available.

| Fixture | Result |
| --- | --- |
| H.264 720p30, 300 s | Native still requests at 1 s and 150 s returned without skipped sources in the linked-asset run. This does not establish five minutes of sustained playback. |
| FFV1 BGR0, 60 s | Both sampled requests failed with `unsupported source matrix tag: gbr`. The GStreamer conversion metadata is intentionally unqualified for this tag. |
| FFV1 GBRP16, 60 s | Requests timed out. The GStreamer conversion path logged video-format assertions. |
| Raw RGB48, 5 s | Requests timed out after the stalled conversion. Independent compatibility remains unverified. |
| Half-float EXR, 3 s | Requests timed out after the stalled conversion. Native float input support remains unverified. |

`qualify-rgb.py` independently tested the SDK's software GStreamer pipeline with known pixels. RGB8 preserved RGB values in the tested outputs, with zero alpha for the BGR0 fixture. The RGB16 pipeline terminated with GStreamer video-format assertions. This does not qualify GPU conversion or general RGB formats. The guarded metadata was left unchanged. `format-check` used unregistered assets and is invalid for decoder qualification. `format-linked` registers linked assets and is the relevant run. It was stopped after repeated 15-second timeouts.

## Verification and limits

- The desktop frontend and Rust shell built successfully. The Rust build required a larger `RUST_MIN_STACK` after the initial compiler failure.
- The focused existing TypeScript contracts passed 95 tests. The new seek-throttle tests passed 2 tests. The final TypeScript typecheck passed.
- The live comparison used a debug desktop build and a legacy audio reader. The frontend helper was subsequently extracted into a pure function for unit testing without changing its behavior.
- WPR failed to enable system profiling with error `0xc5585011`, including the elevated attempt. The thread sampler measures CPU time by thread ID. Native call-stack attribution remains unavailable. Stage wall times cannot be treated as CPU times.
- GPU engine utilization, GPU allocations, system commit, allocation stacks, exact per-function CPU ownership and long-duration drift were not fully measured. High private bytes alone do not establish a leak.
- The reopen probe seeds browser recovery storage and restarts the owned desktop process. It does not reproduce every saved-project open or shutdown path. The probe uses an isolated WebView profile, but the desktop shell can still resolve its normal application-data directory.
- A complete legacy/GStreamer audio A/B, sustained multitrack stress, and clean-machine qualification remain outstanding. No production reader default was changed.

## Reproduction

From the repository root on Windows, build the frontend with `pnpm run build:tauri` in `apps/editor-ui`, then build `apps/desktop/src-tauri/Cargo.toml` with `--features tauri/custom-protocol`. The probe defaults to `D:/octavius-tauri-target/debug/octavius-tauri-shell.exe`; override it with `OCTAVIUS_PROBE_EXE` and set `OCTAVIUS_PROBE_RUNTIME` for the GStreamer SDK location.

Run `probe.mjs` with `OCTAVIUS_PROBE_UI=1`, `OCTAVIUS_PROBE_DEVICE_TRACE=1`, `OCTAVIUS_PROBE_RESOURCES=1` and `OCTAVIUS_PROBE_OUTPUT` pointing to a fresh directory. Set `OCTAVIUS_PROBE_THREADS=1` for thread sampling. The probe launches and terminates its own desktop process. Python needs `psutil` and the loopback tool's dependencies. `generate-fixtures.py <directory>` generates the RGB and raw fixtures with NumPy and FFmpeg. `OCTAVIUS_PROBE_FORMATS` accepts a JSON array of paths, durations in milliseconds and frame rates.

Raw runs are preserved in `raw-evidence.zip`. Extract it alongside this README to inspect the logs. The large generated media are excluded and can be recreated. The manifest and qualification results remain alongside the scripts.
