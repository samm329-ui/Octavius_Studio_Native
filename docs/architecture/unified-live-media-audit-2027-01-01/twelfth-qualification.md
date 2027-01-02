# Twelfth GStreamer qualification

## Decision

Keep the legacy live audio reader as the production default and GStreamer opt-in. The controlled runs did not establish a repeatable cause of preview starvation or demonstrate performance equivalence. Decode and shared-memory writes both have long tails. Their overlap with a burst is evidence for investigation, and does not establish causation.

Rust media ownership, CPAL output, the transport clock, the existing reader adapter and offline FFmpeg export remain unchanged. The installer was not rebuilt or modified in this cycle. Clean Windows deployment and general multichannel compatibility remain unqualified.

## Scope and method

The desktop ran a 65-second active-edit workload with two repetitions per mode. Main modes ran in alternating order. A failed-to-start legacy control was preserved and replaced in a separate run. That replacement was not counterbalanced with the original sequence. A separate GStreamer pair measured pipeline-tracing overhead. All valid runs reported zero device underrun frames, which does not establish audible continuity.

The replay modes added a worker to legacy playback. They exercised the real decode or mapping-write routines with a fixed schedule of 95 requests derived from the prior cycle. Publish-only used PCM decoded before the timed run. Both used decode and publication. All six replay runs completed 95 requests. Replay is synthetic and does not reproduce the full live worker lifecycle.

QPC timestamps align the desktop, worker and resource samples. The runner observes the playback start signal by polling, so the analysis window boundary has some uncertainty. Preview underruns are counted separately from audio device underruns. A burst groups preview underrun events separated by at most 100 ms.

## Desktop results

Each cell lists repetition 1 / repetition 2. CPU is sampled desktop process-tree CPU seconds, excluding the separately launched replay worker and resource sampler. These are CPU seconds across threads, not elapsed time. The counter column shows the first and last sampled cumulative preview-underrun counts. The first sample may miss early events.

| Mode | Desktop CPU seconds | Preview counter, first → last |
| --- | --- | --- |
| Legacy, pipeline and resources off | 159.81 / 143.06 | 29 → 468 / 30 → 43 |
| Legacy, pipeline on | 167.33 / 157.53 | 34 → 60 / 4 → 12 |
| Legacy, pipeline and resources on | 146.55 / 162.36 | 3 → 15 / 33 → 59 |
| Decode replay | 153.33 / 146.52 | 40 → 46 / 2 → 30 |
| Publish replay | 149.88 / 146.00 | 28 → 37 / 28 → 121 |
| Decode and publish replay | 162.62 / 154.48 | 6 → 168 / 41 → 44 |
| Live GStreamer | 175.89 / 171.59 | 47 → 69 / 1 → 13 |

The first legacy control was invalid because playback never started. Its raw evidence is retained under desktop/rep-01/legacy-untraced. The replacement is under replacement/rep-01/legacy-untraced. Pipeline-window event counts and sampled counter differences can differ because the latter exclude events before the first sample.

## Stage timing and burst evidence

| Stage | p95 milliseconds, repetition 1 / 2 |
| --- | --- |
| Live GStreamer decode wall time | 190.179 / 160.078 |
| Live GStreamer write wall time | 127.842 / 108.833 |
| Live GStreamer write thread CPU time | 109.375 / 93.750 |
| Decode replay wall time | 224.022 / 181.933 |
| Publish replay write wall time | 110.669 / 118.427 |
| Combined replay decode wall time | 225.603 / 194.160 |
| Combined replay write wall time | 165.872 / 119.354 |

Write CPU time is measured around the mapping write with Windows thread times. Its coarse resolution limits individual comparisons with wall time. Combined replay had p95 scheduling lateness of 216.578 / 166.794 ms, with maxima of 2768.546 / 1896.666 ms. Publish-only p95 lateness was 0.636 / 0.948 ms.

The combined replay in repetition 1 contained a 129-frame burst lasting 4459.854 ms. A decode began 2408.199 ms into the burst and its write began at 2622.774 ms. The burst was already underway. The publish-only repetition 2 had a 77-frame burst lasting about 2565 ms. Several writes overlapped it, including one beginning about 1252 ms in. The live GStreamer repetition 1 and decode-only repetition 1 also had bursts without overlapping decode spans. These observations do not isolate a single cause.

Each run's contention-summary.json includes the largest burst timelines, overlapping request events, nearby preview events and the nearest resource sample where available. Raw traces retain events outside the summarized window. Incomplete or unmatched events cannot be treated as completed requests. Matching publication and adoption is best effort using the recorded request context.

## Resource evidence and limitations

The Windows sampler collected process and thread CPU, thread state and context-switch counters, system commit and available memory, page faults and page input, disk read latency and queue depth, and GPU engine and memory counters. Resource samples share the QPC clock with pipeline events.

For live GStreamer, the two runs sampled median available memory of about 0.99 and 1.15 GB. The disk read latency p95 was 2 and 1 ms. The pooled per-engine 3D utilization p95 was about 26% and 25%, and copy-engine p95 about 2% and 13%. These pooled counters include multiple engine instances and do not measure individual GPU submissions. In the first run, sampled shell CPU was about 61 seconds, the GStreamer worker about 26 seconds and the two busiest WebView2 processes about 44 and 22 seconds. These values describe the sampled interval and exclude time before the first resource sample.

Windows Performance Recorder could not start the CPU/GPU/DiskIO recording. It returned 0xc5585011, stating that the policy to profile system performance could not be enabled. No ETW recording was started. The sampler provides thread-state snapshots and sampled engine utilization, which cannot establish CPU ready duration, GPU execution intervals or allocation call stacks.

The sampler itself consumed roughly 39–43 CPU seconds per approximately 70-second run. Sampling took about 1.2–2.3 seconds at the median in the measured runs, with some samples taking several seconds. A nearby sample cannot explain a subsecond burst. Memory pressure was present in the sampled system state, but its causal role is unproven. Disk and GPU counters likewise cannot rule in or rule out short-lived contention.

## Instrumentation overhead

The separate GStreamer overhead runs recorded desktop CPU of 162.14 / 158.80 seconds without the new pipeline trace and 157.48 / 159.19 seconds with it. Sampled preview-counter increases were 8 / 13 and 11 / 18 respectively. Existing preview diagnostics remained enabled in both groups. Two repetitions are insufficient to estimate a reliable tracing overhead. The resource sampler adds a much larger observed load and was disabled in these runs.

## Next investigation

1. Obtain an authorized Windows performance recording with CPU scheduling and GPU activity enabled. Confirm the recording captures the shell, worker, renderer and DWM before repeating the workload.
2. Replace the expensive Python sampler with a low-overhead capture. Record untraced controls and verify that the capture does not materially change playback behavior.
3. Correlate exact request IDs, CPU running and ready intervals, mapping writes, preview scheduling, render completion and available presentation events for repeated bursts. Preserve unmatched events.
4. Only change the implicated stage after a repeatable comparison. Repeat legacy and opt-in tests before considering a production change.

## Evidence and reproduction

The [evidence directory](evidence/twelfth/) contains per-run summaries, the request schedule, runtime manifest, build log and the raw trace archive. The archive contents were verified against [the SHA-256 manifest](evidence/twelfth/raw-traces-manifest.json). It includes the invalid control. Paths embedded in logs refer to the original temporary staging directory.

The runner is `tools/run_contention_qualification.py`. Supply the desktop executable, built worker, staged runtime, fixture project, schedule and a new output directory. Use `--modes legacy-untraced legacy-pipeline legacy-resources decode publish both gstreamer` for the main comparison and `--modes gstreamer-untraced gstreamer-pipeline` for the overhead comparison. The default is two repetitions and 65 seconds. Run `tools/analyze_contention_qualification.py OUTPUT --seconds 65` on each output group.

The fixture is generated by `tools/make_desktop_audio_fixture.py` with `--duration-seconds 60 --matroska-gaps`. The schedule can be reconstructed with `tools/make_audio_stage_replay.py` from the prior cycle's archived traces. The worker's replay option is a debug-only qualification facility.
