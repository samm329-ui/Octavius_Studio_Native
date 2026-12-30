# Qualification and recommendations

## Evidence and release status

**Release gate remains open.** This audit examined source and existing evidence. It did not launch the app, run tests, compile, measure power, or observe the physical monitor. No new defect is claimed reproduced by this audit. The source describes the implemented contracts and recovery decisions. It cannot establish that the user's current machine displays the correct pixels.

| Classification | Evidence in this audit |
|---|---|
| Source verified | The linked source establishes the described code paths, checks, bounds and ownership. Reachability depends on configuration and runtime state. |
| Unit-test verified | Existing test definitions cover GPU permit limits, decoder queue budgets, ring and deadline policy, canonical conversions and transport. They were not executed here. No new passing test result is claimed. |
| Integration-test verified | No new integration run. Existing diagnostics are historical observations and cannot certify this working tree. |
| Runtime observed | A prior manual-audio session and prior qualification reports exist. The executable identity and measurement limitations below apply. |
| Physically verified | No new direct observation. Earlier manual fullscreen observations were limited qualification of the observed interactions only. |
| Unverified | Current physical scanout, sustained frame cadence, device-loss recovery, audio continuity, format coverage, export parity, power and memory peaks. |
| Proposed improvement | The actions below are recommendations contingent on controlled evidence. No implementation changes were made. |

## Prior runtime evidence

The external session at `D:/octavius-manual-audio-20261229-150348` records executable SHA256 `3DBE1D4184230CE6F9AFDEFED981005E8A1F288496171B50924F87724294A7EE`. Its `correlation-summary.json` contains 62 resource samples and 49 audio samples. System CPU p50 was 97.15%, p95 100%. Available memory reached 453.957 MiB, process-tree private memory peaked at 2006.762 MiB, and system page reads peaked at 4862.977/s. Those are system/process observations, and do not attribute a particular stall to one subsystem.

The session recorded 7 seeks, 2 during playback. Two closely spaced seek commands reported audio parked. The nearest resource sample was CPU 100% with about 1193 MiB available. A nearby audio sample was parked with 8192 of 8192 ring frames, and sampled underrun and callback-overbudget maxima were zero. These samples cannot prove physical audio continuity or destination PCM readiness. A startup preparation log was about 3.057 s; it cannot be assigned to those seeks. GPU sampling failed because its command option was unsupported.

The same summary reports 558 full-HD render samples, p50 61.829 ms, p95 103.394 ms and maximum 138.654 ms. This is a render-span measurement, not GPU execution or physical display latency. The session's binary and current working-tree source are not proven identical. Earlier reports live under [qualification history](../preview-native-presentation-qualification/). Treat historical observations as evidence for their own runs.

## Failure boundaries and available evidence

| Boundary | Existing signal | Missing observation or recovery limit |
|---|---|---|
| Resolve and snapshot | Typed missing asset/provider failures, build logs, epoch and revision fences | Measure cold probe, lock wait and rebuild duration separately; a prior snapshot may remain active during same-project rebuilding. |
| Decode and queue | Provider errors, PTS, window/queue statistics, cancellation and acquisition spans | Correlate request ID, actual source PTS, seek/preroll and queue waits with the same production request. Native calls can block after cancellation. |
| Render and conversion | Stage timings, source skips, format and render errors | Validate known frame content and colour at each conversion. Missing source coverage can produce black pixels without a swapchain error. |
| GPU | Device generation, flight budget, optional timestamp and completion diagnostics | Distinguish CPU submission, GPU execution, queued work and present wait. GPU queue completion alone does not prove display. |
| Ring and delivery | Publish, rejection, deadline, hold/drop and presentation counters | A held frame can appear frozen. Correlate requested and accepted identity with actual visible frame. |
| Window | Visibility/bounds, surface acquisition result and presentation acknowledgement | HWND visibility and successful present do not establish DWM composition, occlusion or physical pixels. Inspect native window state and directly observe the desktop. |
| Audio | Session ownership, transport state, ring occupancy, callback and underrun counters | Trace generation, flush and destination readiness at transitions. Hardware clock and audible continuity need independent observation. |
| Resource exhaustion | Queue/permit limits and some resource diagnostics | No whole-process/GPU residency ceiling is established. Capture peaks, retained allocations and system pressure under a bounded workload. |
| Device loss | Typed surface loss and GPU device generation checks | Recreate/rebind behavior and displayed recovery need a controlled device-loss run. A skipped frame can leave the previous image visible. |

## Prioritized recommendations

These are proposed verification or localized corrections if the indicated failure is confirmed. They do not authorize source changes.

| Priority and finding | Evidence and confidence | Impact | Recommended action and files | Regression risk and required verification |
|---|---|---|---|---|
| P0 Physical presentation and identity remain unqualified for this checkpoint | Source verified fences and prior native acknowledgements. Physical root cause unproven. | Black, stale or obscured monitor despite a successful API call. | Run bounded known-frame desktop checks through [delivery](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs), [surface host](../../apps/desktop/src-tauri/src/preview_surface/mod.rs) and [swapchain](../../rust/export/crates/gpu/src/surface.rs). Correct only the first failed boundary. | Window geometry and z-order can regress fullscreen. Verify normal/fullscreen, menus, resize, clip changes and actual visible frame identity. |
| P0 Acquisition and cancellation latency | Historical slow spans; source verified cooperative cancellation. Exact current bottleneck unproven. | Initial black or stale frames, delayed scrub. | Correlate cold/reused GStreamer seek, preroll, queue wait and cancellation-to-release in [provider](../../rust/export/crates/decoder/src/gstreamer_provider.rs) and [render worker](../../apps/desktop/src-tauri/src/preview_loop/render.rs). Fix a demonstrated blocking or stale-publication boundary locally. | Seek changes can break frame accuracy and reverse scrubs. Test nonzero first seek, forward/reverse, rapid supersession and clip switches. |
| P0 Audio transition continuity | Prior parked seeks and high CPU observed; causal relationship unproven. Current transport changes are user work. | Audible gap or drift during playback seeks. | Measure transition generation, ring flush, PCM readiness and callback consumption in [transport](../../apps/desktop/src-tauri/src/state/transport.rs) and [audio session](../../rust/engine/crates/octavius-playback/src/audio_session.rs). Obtain audible observations. | Avoid changing real-time callback behavior without evidence. Verify real device output and timestamped seek/recovery. |
| P1 Colour and precision parity | Source verified compatibility and FP16 paths; HDR and parity unverified. | Quantization, range or compositing mismatch. | Compare fixed-frame references across [canonical conversion](../../rust/export/crates/gpu/src/canonical.rs), [GPU executor](../../rust/export/crates/gpu/src/executor/core.rs) and export. Correct the first divergent conversion. | Colour changes alter existing projects. Use SDR, high-depth, alpha, limited-range and HDR reference fixtures. |
| P1 Resource and frame cadence qualification | Source verified bounded local queues; historical resource pressure observed. Causal confidence low. | Slow interaction and retained memory. | Measure queue residency, allocation lifetimes, GPU timestamps and CPU spans around [GPU flights](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs) and [governor](../../apps/desktop/src-tauri/src/preview_loop/governor.rs). Optimize only the demonstrated dominant cost. | Lower raster quality or premature resource release can regress image quality and device stability. Compare matched workloads and monitor peak residency. |
| P1 Device and surface recovery | Source verified error paths. Hardware recovery unverified. | Persistent blank output after device or window change. | Exercise [surface](../../rust/export/crates/gpu/src/surface.rs) and [native surface](../../apps/desktop/src-tauri/src/preview_surface/mod.rs) recovery on supported hardware. Localize recovery to the failed ownership boundary. | Recreated resources must reject old device generations. Verify visibility and correct frame after recovery. |

## Existing tests and future evidence

Relevant test definitions include [GPU flight tests](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L130), [decoder tests](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3128), [canonical GPU tests](../../rust/export/crates/gpu/src/canonical_tests.rs), [ring tests](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs), and [still acquisition tests](../../apps/desktop/src-tauri/src/tests/still_acquisition_tests.rs). Test definitions establish coverage intent only. No test or build was run for this audit.

For a later authorized qualification run, use the same project, media and device, record requested timeline time, clip/source PTS, generation, revision, decode outcome, render identity, present result and direct desktop observation. Collect audio and hardware timing independently. Use separate fixed-frame comparisons for export and reference colour. Report sampling limitations and any unverified boundary before closing the gate.
