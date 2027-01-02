# Fourth GStreamer qualification

## Decision

Keep the legacy live reader as the production default. GStreamer remains opt-in. The clean runtime candidate and warm-session recovery tests are useful progress. Installed-package isolation, cold-start reliability, host memory safety and current desktop playback equivalence remain unqualified.

The reader adapter, CPAL, transport clock, effect processing and offline export remain unchanged in ownership.

## Packaging

The release script previously copied the full SDK. `tools/stage_gstreamer_clean_candidate.py` now creates a separate curated Windows runtime by following PE imports and rejecting libav-related libraries. It does not modify the SDK. The candidate contains 38 plugins and 74 runtime DLLs. The [candidate manifest](evidence/fourth-curated-candidate.json) records the selected and omitted plugins.

The [static audit](evidence/fourth-curated-static-audit.json) found zero forbidden imports, unresolved imports or errors in the reviewed audio dependency graph. No forbidden DLLs were found in the candidate runtime. The release script accepts an explicit `-GStreamerCandidate` path and checks it before copying. Its default behavior remains unchanged. The separately bundled offline FFmpeg tools remain part of the existing release workflow.

The candidate passed a [live AAC seek smoke test](evidence/fourth-curated-pressure/pressure-summary.json) at 256 MiB and a [30-frame H.264 smoke test](evidence/fourth-curated-video-smoke.log) using D3D11 decoding. The latter used the SDK's `gst-launch` executable with the candidate plugin path. Neither test proves full codec coverage or installed-app isolation. The candidate is not yet a qualified release package.

Packaged runtime discovery now sets both versioned and unversioned plugin paths and disables the global plugin search path. The updated shell has not been rebuilt and tested with this change. Audit the installed package and sample actual loaded modules before promotion.

## Memory recovery

The new `tools/run_audio_pressure_recovery.py` raises the Windows job limit after two seeks in the same session. It records failure if the initial seeks fail, the process exits early or the remaining seeks do not finish.

With a prewarmed registry for the curated runtime, four clips and three independent AAC sources, [160 to 384 MiB and 96 to 384 MiB](evidence/fourth-recovery-warm/summary.json) both completed all ten seeks. No allocation failure was observed in these successful runs, so they establish continued operation after raising the limit, not recovery from a demonstrated allocation failure.

At [64 MiB](evidence/fourth-recovery-64/summary.json) the process terminated before the limit could be raised. The [stderr log](evidence/fourth-recovery-64/64-stderr.log) reports a stack overflow. The exact originating native stack is unconfirmed. A cold-registry attempt also reported missing AAC decoders and was stopped before completion. The partial logs are in `evidence/fourth-recovery/`. Memory safety remains a failed gate.

## Desktop qualification

The stress harness built successfully in 7 minutes 35 seconds. The frontend and shell builds were attempted with a system-commit guard and stopped when available commit fell below 700 MiB. See [frontend](evidence/fourth-frontend-build.log) and [shell](evidence/fourth-shell-build.log) logs. No current desktop executable or installer was qualified in this cycle.

The desktop runner now accepts `--trials` for alternating isolated A/B runs. The previous [third-cycle results](third-desktop-qualification.md) remain preliminary. First on-screen presentation, actual audio output continuity, sustained A/V drift, render underruns and long-session memory growth still need current-build verification. The intermittent graph warning has not been conclusively explained.

## Remaining work

- Reproduce the 64 MiB native failure with a debugger and establish a containment strategy before production promotion.
- Verify recovery from an actual allocation failure and test cold registry startup separately.
- Build the current frontend and shell when system commit permits, then test the installed candidate with the full supported codec matrix and loaded-module tracing.
- Run repeated desktop A/B trials with actual presentation and audio output verification, active seeks and edits, and long sessions.
- Investigate first-presentation latency and render underruns. Capture a source-correlated trace if the graph warning recurs.
