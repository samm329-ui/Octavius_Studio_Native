# Performance evidence and limits

The [in-process overlap measurements](RESOURCE_OVERLAP_MEASUREMENTS.md) add current native export process-tree samples, backend counters and decoded output hashes. Desktop mixed-workload and per-process GPU residency remain unqualified.

The [native device overlap run](RESOURCE_OVERLAP_MEASUREMENTS.md#native-device-export-and-waveform-overlap)
adds real WASAPI callbacks during repeated GPU exports and waveform analysis.
It reports zero callback underruns in the sampled 15-second window, with
619.8 MiB peak sampled process-tree private memory versus 31.6 MiB for device
playback alone. Physical output and Program Monitor deadlines remain unmeasured.

## Desktop execution boundary

At 11:42 local time on 2026-12-26, Windows reported 8,221,704 KiB visible RAM and 688,836 KiB free physical memory. The host enumerated a GTX 1650 and Intel UHD Graphics 630. This is a single system observation, not an application benchmark or GPU selection trace. The debug shell executable on disk has a 2026-12-26 11:30:55 timestamp, while the exported frontend directory is from 2026-12-25. Neither timestamp establishes a matching build of the current frontend and native source. The dev shell targets localhost:3001 and no listener was present. Starting the memory-intensive Next development server under this pressure was deferred to protect the host. Interactive desktop qualification remains unverified.

The latest available controlled export records are more informative than the older 720p multilayer figure in the main report. They measure a different, four-second workload. These are recorded historical results, with explicit provenance limits, rather than new measurements of this checkout.

## Export

The [native export exploration](EXPORT_PIPELINE_EXPLORATION.md) adds two disposable debug-artifact runs and independent output inspection. Its forced-link provenance prevents release qualification.

| Record | Evidence | Interpretation |
| --- | --- | --- |
| EO03 TEPA-A Part C | 120 frames, 720p30, 5,685.5 ms pipeline total, 3,280.2 ms render/evaluation, 1,041.2 ms media fetch only, 515.4 ms readback. One run. | Identifies large stages on that workload. No binary hash was recorded. The earlier baseline ranged from 8.0 to 14.5 s, so instrumentation overhead cannot be inferred. |
| EO07 sequential fetch | Three runs, mean 5,686.3 ms total and 548.1 ms media fetch only. GPU frame count 120, readback 442,368,000 bytes. | Fetch stage fell relative to the single historical Part C run, while mean total was unchanged. Host pressure differed and the historical run lacks binary hash. The result cannot establish an end-to-end speedup. |
| EO10 audio visual-node skip | Three before and three after runs. Mean total 5,430.2 to 4,090.3 ms, other_nodes 1,377.9 to 246.7 ms, readback 628.9 to 462.9 ms. | Large stage reduction consistent with skipping audio-only visual nodes. Mean total difference is 24.7%, confounded by free RAM 0.86 vs 1.47 GB. other_nodes is a residual bucket. |

The EO07 and EO10 reports identify release binaries by SHA-256 and pin media and FFmpeg. All six EO10 outputs matched the reference MP4 and decoded video/audio hashes. Current render-graph/src/builder.rs:83-87 explicitly skips audio-only clips for visual graph construction. Preserve this separation and keep audio mixing independently tested.

Sources are docs/architecture-replacement-audit/execution-03/tepa-a/EO03_TEPA_A_CLOSEOUT_ADDENDUM.md, eo07-sequential-720p/EO07_SEQUENTIAL_QUALIFICATION_REPORT.md and eo10-audio-node-skip-720p/EO10_AUDIO_NODE_SKIP_QUALIFICATION_REPORT.md. These historical results do not certify 4K, long projects, preview latency or concurrent workloads. The separate overlap probe above measures a limited current native export workload.

## Playback and memory

The [silent native device run](AUDIO_DEVICE_CLOCK_EVIDENCE.md) measures real
WASAPI callback startup, playhead, pause and seek on the host's default output.
It covers one ten-second silent workload. Physical loopback and video sync
remain unverified.
The [waveform overlap run](audio-waveform-device-overlap.log) adds one
concurrent analysis worker and reports 127 passes with zero device underruns.

The audio investigation's forced-hold and simulated playback probes establish specific headless behavior. Its desktop follow-up describes an additional session-install race and visible-window waveform changes. Neither report establishes physical device output or the affected user's running binary. See docs/implementation/audio-playback-waveform-investigation-2026-12-26/REPORT.md and DESKTOP_FOLLOWUP.md.

The new preview-canvas-backing test passed five cases in this checkout. It checks geometry calculations without a real GPU. The raster scale diff requires native and desktop qualification. Capture actual displayed frame dimensions, GPU completion, readback, upload and presentation timestamps on the same run.

The OAMR production qualification identifies a historical software decoder concurrency cliff on a 4C/8T host. Current reservation primitives and decoder policy have changed. Measure the current active decoder count, queue wait, pressure tier and process-tree memory under mixed work before revising limits.

## Next measurement boundary

The [preview overlap measurements](RESOURCE_OVERLAP_MEASUREMENTS.md#preview-under-contention)
compare CPU and live-policy GPU contexts with matched and unmatched canvas
geometry. The headless loop records render latency and skipped deadlines
alongside actual silent device callbacks. It does not validate presented
frame identity. The [live frame memo probe](LIVE_FRAME_MEMO_IDENTITY.md)
demonstrates why timing and buffer shape alone are insufficient.

Use the existing export_profile and MDS instrumentation with source and binary hashes. Compare interleaved runs at identical output profile, source, driver, power policy and comparable host pressure. Include cold and warm runs. Check decoded output and timestamps before interpreting speed. Capture process-tree memory and GPU residency independently of tracked allocations. Desktop playback needs presented-frame and physical audio evidence. Record any unavailable hardware or interrupted runs as unqualified.
