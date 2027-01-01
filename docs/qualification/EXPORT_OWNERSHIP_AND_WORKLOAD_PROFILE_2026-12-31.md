# Export ownership and combined workload profile

## Scope and result

The frozen project is captured at export submission. Claiming a job now moves its request out of the queue and into the worker. The former claim path cloned both the request and its project while retaining the queued original. A running job no longer needs those two additional project copies. The worker still constructs its render and audio representations, which are separate allocations.

Queued and running frozen-project payloads have lifetime counters. Optional estimates use the existing partial project-payload estimator. Enable `OCTAVIUS_EXPORT_MEMORY_DIAGNOSTICS=1` to calculate bytes. These estimates exclude allocator overhead and are not process RAM measurements. Queue cancellation and shutdown release queued requests; a claimed request remains owned by its worker until it exits.

Full-file audio analysis previously decoded PCM without an attributed reservation. The blocking worker now probes the source and holds an AudioAnalysis reservation for its lifetime. The estimate allows three overlapping PCM buffers plus 16 MiB. Invalid or missing duration and audio geometry now return an error. Admission under memory pressure can defer analysis. This estimate is approximate and does not bound decoder allocations.

## Desktop observation

An isolated Windows desktop instance was built in debug mode with the existing embedded frontend, a distinct application identifier and a separate WebView2 data directory. The test used the local `verify/parity/media/clip663.mp4` fixture and a 960 × 540 preview. The native timeline was seeded through IPC. Playback looping, audio analysis, repeated seeks, edits during a preview bake, export during playback and a project switch were exercised through the desktop IPC interface.

The machine reported an Intel i5-10300H, 8 logical processors, approximately 8 GiB RAM, NVIDIA GTX 1650 and Intel UHD Graphics. Windows reported version 10.0.26300.

| Observation | Result |
| --- | --- |
| Resource sampling | 112 samples at a configured 500 ms interval |
| Process private bytes | 104–946 MiB across the sampled session, 472 MiB at the final sample |
| Full-file audio analysis | 2,691 ms for the IPC call; 398,665,216 estimated reservation bytes |
| Playback with analysis | Transport playing and 61 additional preview frames between first and last scenario samples |
| Rapid seek | Transport playing and 73 additional preview frames between first and last samples |
| Edit during bake | Bake reservation active, with 69 additional preview frames between samples |
| Export during playback | Both bake and export reservations active, with 78 additional preview frames between samples |
| After cancellation | Export status Cancelled; all five attributed workload counters and queued/running export payload counts were zero at the later checkpoint |

Frame deltas cover the sampled portion of each scenario. The preview latency statistics are rolling session values. The private-byte range covers the entire sampler session, including startup and setup. These observations do not establish a before/after performance gain or a leak-free process.

Raw evidence is in [EXPORT_WORKLOAD_PROFILE_2026-12-31.zip](EXPORT_WORKLOAD_PROFILE_2026-12-31.zip). It contains the native resource samples, scenario observations and the post-cancellation checkpoint. The report contains local test paths.

## Remaining qualification

- This was one short debug run using programmatic IPC. It did not measure actual audible output, underruns, visual presentation quality, seek latency distributions, or user interaction latency.
- The embedded frontend was the existing build output. Repeat with a freshly built release frontend and representative multi-track projects before release qualification.
- No concurrent preview-warm reservation was observed in the scenario samples. Its cumulative attempts were nonzero by the final checkpoint. Audio Lab was not exercised.
- Project switching was issued while bake and export were active. The later checkpoint showed released reservations after cancellation. This does not establish release deadlines for every failure or shutdown path.
- Closing the hidden test instance did not exit within 10 seconds. Only the test process was stopped. Graceful shutdown remains unverified and warrants a visible-window shutdown test.
- Repeat with real audio hardware, sustained playback, measured seek and UI latency, cancellation/failure injection and export/preview parity checks.
