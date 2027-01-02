# Fifth GStreamer qualification

## Decision

Keep the legacy live reader as the production default. The final portable build passed the tested recovery and cold-start scenarios. Native memory containment, installed-package qualification and playback equivalence remain open.

The reader adapter, CPAL, transport clock, effects and offline FFmpeg ownership remain unchanged. The curated runtime is still a separate candidate.

## Native failure investigation

The original 64 MiB stack-overflow report was not reproduced as the same exception under the debugger. Native traces found several failure paths under restricted job memory.

- [64 MiB allocation trace](evidence/fifth-native-unwind/native-stack.json) showed Rust's allocation-error handler in Rubato resampling, reached through audio window preparation.
- [Another 64 MiB trace](evidence/fifth-fixed-native-64/native-stack.json) showed an access violation on a Media Foundation, D3D12 and NVIDIA driver call path.
- [96 MiB trace](evidence/fifth-native-96-1/native-stack.json) showed a fatal exception with graphics-driver frames. One other debug trial timed out. The underlying driver behavior is unconfirmed.

Live resampling now uses bounded blocks and fallibly reserved PCM buffers. The experimental reader defers under an explicit Windows job memory cap below 160 MiB. The existing worker retries typed pressure errors. The threshold is based on these tests. It does not guarantee safety for unrestricted processes or other native allocations.

## Recovery and cold startup

- [64 and 96 MiB deferred sessions](evidence/fifth-final-deferred/summary.json) reported pressure, survived, and completed ten seeks after the limit rose to 384 MiB.
- [160 to 384 MiB](evidence/fifth-final-warm/summary.json) completed ten seeks without deferral.
- A [real 80 MiB PCM reservation](evidence/fifth-allocation-recovery/summary.json) failed at a 64 MiB job limit and succeeded after the same process received a 384 MiB limit. This tests the allocation helper separately from the live reader's admission guard.
- [Three cold registry trials](evidence/fifth-final-cold/summary.json) passed without a job cap. The final [decoder tests](evidence/fifth-decoder-tests-fixed.log) passed 10/10. The [resampling tests](evidence/fifth-resample-tests.log) passed length, impulse and interior signal comparisons.

The guard only examines explicit limits on the calling process's job. While a low limit persists, affected windows remain pending and contribute silence until retried successfully. It does not isolate GStreamer or graphics drivers in a separate process. Actual native allocation failure inside those components can still terminate the host. GStreamer also reported invalid channel positions during some pressure runs.

## Current desktop and runtime

The [frontend](evidence/fifth-frontend-offline-build.log), [shell](evidence/fifth-final-shell-build.log) and [stress harness](evidence/fifth-final-stress-build.log) built successfully. The frontend now uses local font files for Inter and Geist Mono because Google Fonts could not be reached during the build.

The [portable runtime static audit](evidence/fifth-final-portable-audit.json) passed. Three alternating A/B pairs ran for 45 seconds per reader using the final portable build. [Trial data and summary](evidence/fifth-final-desktop/qualification-summary.json) include process-tree samples, module samples, playback telemetry and WASAPI endpoint measurements.

| Observation | Legacy | GStreamer |
| --- | --- | --- |
| Median first successful sink presentation | 396 ms | 228 ms |
| Maximum sampled valid A/V drift across trials | 19.5 ms | 105.2 ms |
| Render underruns by trial | 29, 3, 6 | 3, 2, 17 |
| Device underrun frames | 0, 0, 0 | 0, 0, 0 |
| Peak private memory by trial, MiB | 974, 1076, 1103 | 1223, 1224, 1007 |
| WASAPI discontinuity flags by trial | 1, 12, 8 | 8, 8, 8 |

The first-sink metric polls successful presentation counters. It cannot prove when the display showed a specific frame. WASAPI measures the shared endpoint mix, including test-tone strength and discontinuity flags. Other applications can affect it. No acoustic measurement was made. The sampled module lists contained no forbidden libav DLLs or GStreamer modules outside the portable deployment. One trial had two process-exit sampling errors. Short-lived loads may have been missed.

The tested deployment used the release-style portable DLL layout. No MSI or NSIS installer was built or installed, so installer behavior remains unqualified. The 105.2 ms drift observation and variable render underruns need investigation before claiming equivalence.

## Remaining gates

1. Verify the actual installer and installed application with loaded-module tracing and the supported codec matrix.
2. Investigate the high-drift trial, render underrun variability and channel-position warnings.
3. Establish stronger containment for native decoder and graphics-driver failures. The admission guard covers the tested explicit job caps only.
4. Verify presentation identity and output continuity over longer sessions with active edits and seeks.

Production promotion remains unapproved.
