# Performance qualification

## Baseline protocol

Proposed targets below are engineering acceptance candidates. They have not been measured for this checkout. Establish the baseline before enforcing them. Record cold and warm runs separately, at least five repetitions per scenario, with p50/p95/p99 and worst case. Use release builds for product qualification and label debug results separately. Capture Windows 11 i5-10300H, 8 GB RAM, GTX 1650 and a higher-end workstation. Record power mode, drivers, display refresh, storage, audio endpoint, enabled features, media hashes and process-tree memory. Never compare different profiles as a speedup.

Historical context from `docs/oamr-forensics-2026-12-23/PERFORMANCE_MEASUREMENT_BASELINE.md` reports release 720p multilayer render_eval 40.47 ms/frame and 13.69 ms/frame combined upload/readback. Its debug project-scale test reports 2,000-clip add p95 1,129 µs. These are historical results for different workloads and builds. `docs/performance-investigation/19_STAGE0_AUDIO_CAPTURE.md` reports a headless 27-minute seek capture, including 117.5 ms and 100.6 ms readiness at 14 and 26 minutes. This is not a device or UI latency measurement. The separate remediation status reports a device loopback probe and explicitly leaves full UI playback unmeasured.

## Workload matrix

Use versioned fixtures with 100, 2,000 and 10,000 clips, sparse and dense tracks, linked AV, transitions, 1080p and 4K long-GOP and intra media, 8/10-bit inputs, variable audio layouts and long recordings. Include captions with animated words, effects and keyframes, proxy toggles and cold cache. Run drag, trim, split, multiselect, seek bursts and panel changes both idle and during playback. Repeat with waveform, bake, export and AI jobs separately and together. Use local fixed inputs and offline AI fixtures for reproducibility.

| Measure | Proposed gate or baseline procedure |
|---|---|
| Timeline input to paint | p95 ≤ 16.7 ms at 60 Hz for local draft, p99 ≤ 33.3 ms on 2,000 clips. Record commit latency separately. |
| Edit to correct preview | Target p95 ≤ 100 ms for warm simple edits at 720p. For complex scenes record baseline and require no regression before tightening. |
| Frame delivery | At 30 fps, p95 inter-present ≤ 40 ms in a qualified simple 720p scene. Report dropped and duplicate frames and frame age. |
| Seek | Warm p95 ≤ 150 ms to first correct frame, cold p95 ≤ 500 ms as initial targets. Record source open and decode separately. |
| Playback continuity | Ten-minute run with no unexplained stalls. Count missed deadlines, stale frames and AV drift. Compare constrained and high-end machines. |
| Audio | Zero unexpected device underruns in a 10-minute qualified run. Record callback duration, ring depth, buffering, drift and audible onset. Device loopback verifies signal. |
| Keyframes and effects | p95 local control response ≤ 16.7 ms. Measure committed parameter-to-present latency and count full snapshot rebuilds. |
| Subtitles | p95 typing-to-paint ≤ 50 ms. Measure text layout/shaping counts and preview correctness for word animation. |
| Cache | Record hit/miss by tier, bytes retained, eviction, duplicate decode and stale rejection. Require zero stale hits and no unbounded growth. Set hit-rate targets per access pattern after baseline. |
| Memory | Sample process-tree working set and private commit, tracked OAMR bytes and GPU memory separately. No monotonic growth across repeated seek/edit cycles. Record peak and pressure tier. |
| CPU and GPU | Record per-thread CPU, GPU submit/wait, decode slots, queue wait and background duty cycle. Compare playback deadline misses with and without competing jobs. |
| Export | Exact frame count and rational timing, audio sample alignment, pixel/color parity, no corrupt output or replacement on failure. Record wall time, memory and cancel-to-terminal time. |

## Instrumentation and correctness

Correlate input, command ID, store revision, audio structure revision, preview generation, frame index and presentation sequence. Use monotonic timestamps in each process and calibrate clocks before cross-process subtraction. Measure actual canvas presentation where possible, and label upload completion as a proxy when presentation cannot be observed. Avoid counting headless render time as UI response.

Use full evaluation as the oracle for incremental changes. Verify random edit sequences, undo/redo, project switches, cancellation and delayed out-of-order responses. Compare lossless pre-encode frames with profile-specific tolerances and audio against aligned reference PCM. Test source monitor and program mutual exclusion. Test disk artifact key changes and corrupted entries.

## Existing validation entry points

- Editor package `apps/editor-ui/package.json` exposes `pnpm typecheck` and `pnpm test` from that directory. Focus on native revision mirror, audio split, waveform scale and structural invalidation tests.
- Rust tests live in the engine, export and shell workspaces. Run the affected crate tests and shell transport tests in the matching workspace. Use serial execution on constrained hosts where appropriate and record any parallel failure.
- Audio-specific capture and WASAPI loopback procedures are described in `docs/performance-investigation/19_RUNTIME_VERIFICATION_WORKFLOW.md`. Confirm device availability and fixture conditions before using the results.
- Export runtime tests include cancellation, source correctness, exact frame counts and output preservation in `rust/export/crates/runtime/src/pipeline.rs`.

## Release gate

Require correctness parity first. Compare paired baseline/candidate runs using the same fixture and build profile. Investigate regressions beyond run-to-run variation. Capture at least one mixed-workload trace on each target machine. A successful compile alone cannot qualify real-time behavior.

## V2 simultaneous-workload qualification

Run each workload alone and then in combinations on the same fixtures. Include playback plus linked drag and trim, keyframe and effect animation, subtitle typing, waveform zoom, persistent bake, export and optional browser activity. Include rapid seeks, cancellation, project switches, source audition and hidden-panel reopening. Test cold and warm caches, pressure transitions and low-memory conditions.

| Dimension | Evidence and acceptance |
|---|---|
| End-to-end input | Correlate pointer or key event, local paint, command receipt, snapshot publication, evaluation, GPU completion, delivery, upload and actual presentation. Report p50/p95/p99 and worst case. Mark presentation proxies explicitly. |
| Interactive correctness | Compare final native and UI state, undo/redo and cancelled gestures. Compare incremental indices and output against full rebuild. Require zero stale frames or lost final values. |
| Cache effectiveness | Per-owner requests, hit/miss, bytes, evictions, pinned bytes, duplicate decode, invalidation scope and rejected stale commits. Compare cold and warm results and detect repeated full rebuilds. Require correct pixels and bounded retained memory. |
| Protected paths | Capture callback and refill duration, underruns, ring depth, audio onset and AV drift. Instrument or assert absence of global policy calls, blocking waits and reclamation on protected paths. Verify device loopback and compare aligned PCM. |
| Process tree | Sample host, WebView2, Chromium, FFmpeg and other child processes. Record private commit, working set, CPU and GPU engine use, dedicated/shared GPU memory, thread counts and peak totals. Report OAMR tracked bytes separately and avoid summing shared memory twice. |
| Work scheduling | Record queue depth, wait, cancellation, fairness and permit lifetime per domain. Compare foreground p95/p99 and export progress with competing jobs. Confirm background work eventually resumes. |
| Audio decode | Record source container, selected stream, backend, seek range, decoded bytes, subprocess count and file creation. Exercise embedded audio, unsupported codecs, long files and explicit WAV extraction. Verify no mandatory WAV on ordinary playback. |
| Resource release | Repeat edit/seek/export/cancel cycles. Check process commit, GPU allocations, cache pins and child process exits after settling. Investigate sustained growth. |

Use paired baseline and candidate runs with identical media, hardware, build and instrumentation. Initial numeric gates above remain candidates until baseline variance is established. Correctness, device continuity and project compatibility are mandatory. A faster local draft cannot substitute for a correct presented frame.


## V2.1 audio correctness gates

Use independent analytic fixtures with known expected values. Record the checkout, source fingerprint, selected stream and backend for every run. These are proposed gates and procedures, with no new audio execution results claimed.

| Test | Required evidence |
|---|---|
| Embedded audio import | Native import and playback work without a mandatory extracted WAV. Explicit extraction remains available. |
| Silence, sine, impulse, left-only and right-only | Compare per-channel extrema and RMS against independently calculated values at multiple sample rates. Verify bucket edges and partial ranges. |
| Zoom and reopen | Warm zoom uses existing peaks without full-source decode. Reopening validates persistent chunks and reuses them. Source replacement rejects stale chunks. |
| Split, trim and reverse | Compare source-relative display and playback positions, including nonzero in points and stable amplitude. |
| Decoder comparison | Force Symphonia and FFmpeg separately on the same stream and range, then run auto. Compare frame counts, sample rate, layout, start/end, peak, RMS, continuity and errors. Set codec-appropriate lossy tolerances. |
| Long automated clip | Record dry, rendered, window, scratch and ring bytes. Compare bounded processing to whole-clip reference at boundaries. Require bounded residency where supported and explicit admission for fallback. |
| Seek and edit races | Repeated seeks, structural edits and project switches reject stale session installs. Verify audible onset, PCM position and parameter ordering. |
| AV synchronization | Capture output rate, consumed output frames, media anchor, epoch, audio and video presentation timestamps. Measure startup offset and drift over time separately. Proposed steady-state gate ±20 ms, pending device validation. |
| Mixed load | Play while exporting and generating waveform peaks. Require no unexpected device underruns and no blocking callback/refill work. Verify audio/video offset with device loopback and presentation capture. |
| Export parity | Compare aligned playback and export PCM for trim, channel routing, automation and effects. Account for codec delay and output sample rate. |

Callback-consumed frames are not proof of acoustic presentation. Measure device latency or label the estimate, and correlate video presentation on a calibrated clock. Headless readiness measurements cannot satisfy the device gate.

