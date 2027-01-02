# Sixth GStreamer qualification

## Decision

Keep the legacy live audio reader as the production default. The corrected NSIS candidate passes the tested codec suite and installed playback smoke test. Startup synchronization still has a transient outlier, channel-position warnings remain, and native crash containment is incomplete.

The reader adapter, CPAL device ownership, transport clock ownership, effects and offline FFmpeg ownership remain unchanged.

## Changes and findings

### Presentation and synchronization

The original 105.2 ms measurement compared the device audio cursor with the transport playhead. It did not measure the frame actually presented to the native surface.

The first instrumented run captured a 1,140 ms GStreamer outlier on the first valid device sample after startup. The transport had advanced while the device cursor remained at the earlier position. The next clock tick used a new audio generation after a reseek. This explains the observed sixth-cycle event. The earlier 105.2 ms event lacks equivalent trace data, so its exact cause remains unconfirmed.

The startup policy now requests a reseek when the first valid sample at normal speed differs by more than 50 ms. The existing transport still owns the clock. A [focused policy test](evidence/sixth-startup-unit-tests.log) passed. This policy reduces the time spent using a stale cursor, but it cannot prevent the first stale sample from being emitted.

The final three paired 45-second runs produced the following measurements.

| Measurement | Legacy | GStreamer |
| --- | --- | --- |
| Maximum clock drift per trial | 29.4, 25.6, 30.4 ms | 27.4, 20.9, 741.7 ms |
| Present-time audio/frame proxy p95 | 40.1, 36.8, 34.5 ms | 35.1, 37.7, 34.9 ms |
| Render underruns | 4, 2, 22 | 13, 25, 2 |
| Device underrun frames | 0, 0, 0 | 0, 0, 0 |
| WASAPI loopback discontinuities | 2, 7, 9 | 11, 10, 8 |
| First sink presentation | 218, 165, 877 ms | 583, 919, 147 ms |

The 741.7 ms sample was the first valid audio observation in trial 3 and triggered the new realignment policy. The next observation was invalid in the new generation. Deterministic startup alignment remains open. The present-time proxy correlates the nearest clock sample within 20 ms with the native presentation API return. It does not measure physical scanout or acoustic output. Source video PTS was not independently captured in this run.

[Final paired results](evidence/sixth-final-desktop/qualification-summary.json) and [synchronized trace summary](evidence/sixth-final-desktop/sync-summary.json) retain the raw outlier. Raw per-process traces, playback telemetry, loopback packets and sampled modules are in the trial directories.

### Native surface stall

The FIFO surface path repeatedly spent approximately 250 ms in `get_current_texture` for both readers. The [FIFO runs](evidence/sixth-sync-desktop/sync-summary.json) and [GPU traces](evidence/sixth-sync-desktop) show this was a shared presentation bottleneck. The scene render and queue submission timings do not account for that wait.

An [explicit DX12 comparison](evidence/sixth-dx12-desktop) did not consistently remove the wait. The [Mailbox comparison](evidence/sixth-mailbox-desktop) advertised Mailbox and reduced sampled acquisition medians to approximately 0.07 ms for both readers. Windows now prefers Mailbox when advertised and falls back to FIFO. Set `OCTAVIUS_PRESENT_MODE=fifo` to reproduce the fallback.

The final default-mode runs sampled 46 acquisitions per reader per trial. Acquisition medians ranged from 0.068 to 0.101 ms, with a maximum of 1.449 ms. These are API acquisition timings, not end-to-end display latency. Other GPU drivers and display configurations remain unqualified.

### Audio timestamp correction

The first installed codec run failed the multistream Matroska FLAC test. A 128 ms timestamp followed a buffer whose sample count implied 128.333 ms. A diagnostic comparison also found a 16-sample offset after an accurate seek.

For Matroska requests within the first 10 seconds, the reader now decodes from the origin and counts samples against a bounded timestamp tolerance. The cumulative check rejects larger discontinuities. Longer seeks retain the previous strict seek path. Long Matroska seek accuracy and performance remain unqualified. The short-prefix approach can cost additional decoding time.

The [final decoder suite](evidence/sixth-decoder-prefix.log) passed 11 tests including AAC, ADTS, multichannel, multistream, cancellation and timestamp tests. The installed suite also passed 7 ordinary and 4 explicitly enabled codec tests. The [earlier failure](evidence/sixth-multichannel-diagnostic.log) and [sample-offset trace](evidence/sixth-timestamp-trace.log) document the correction.

### Native containment

A [qualification-only audio worker](../../../rust/export/crates/decoder/src/bin/octavius-gst-audio-worker.rs) executes one bounded request per process. The [worker probe](evidence/sixth-worker-qualification.json) terminated an owned worker, then completed three new PCM-parity requests. Cold startup was approximately 2.4 seconds and warm requests approximately 31 ms on this machine.

This establishes a process boundary for the tested worker termination. It does not demonstrate recovery from an actual native driver crash, isolate the desktop graphics path, or qualify a persistent worker protocol. The desktop reader does not use the worker. Production containment remains incomplete.

### Installed package

The [NSIS build](evidence/sixth-final-mailbox-nsis.log) produced an unsigned debug candidate. It was installed into a unique temporary directory, exercised, and uninstalled. The [installed layout](evidence/sixth-final-installed/installed-layout.json) contained the executable, co-located runtime DLLs, scanner and 38 plugins.

The [installed codec results](evidence/sixth-final-installed/installed-decoder-tests.log) passed. Both installed desktop readers completed a 30-second playback trial with zero device underrun frames. [Installed results](evidence/sixth-final-installed/desktop/installed-summary.json) record sampled module paths and loopback observations. No sampled GStreamer module was outside the installation. The app ran with SDK environment overrides removed.

This is not clean-machine qualification. The development SDK remains installed on the test machine, module sampling can miss transient loads, and no MSI was built. The codec test harness used installed runtime files with a separate test executable. H.264 video appeared in the desktop fixture, but a comprehensive installed H.264 codec matrix remains open.

## Remaining gates

1. Prevent stale audio from reaching the device during startup, then repeat cold and warm startup trials with explicit device readiness and seek-generation traces.
2. Identify the source of the 13 invalid-channel-position warnings per GStreamer desktop trial. Qualify channel mapping across mono, stereo and surround inputs.
3. Investigate render underrun variability and loopback discontinuities. Endpoint discontinuities alone do not prove an audible dropout.
4. Qualify a persistent isolated audio worker under native failure and memory pressure. Investigate graphics isolation separately.
5. Test the release NSIS and MSI packages on a clean Windows machine without the SDK. Extend installed codec coverage and long Matroska seek tests.

## Reproduction

The scripts `tools/run_desktop_audio_qualification.py`, `tools/summarize_sync_qualification.py`, `tools/qualify_nsis_candidate.py` and `tools/qualify_gst_audio_worker.py` contain the qualification procedures. The NSIS script refuses to install when it detects an existing Octavius uninstall entry.

The candidate used the curated runtime from the fifth cycle. The [NSIS configuration](evidence/sixth-nsis-config.json) expects that runtime copied into `apps/desktop/src-tauri/qualification-sixth-gst-runtime` for bundling. The temporary workspace copy was removed after testing. The generated installer is in the external Cargo target directory under `debug/bundle/nsis`.
