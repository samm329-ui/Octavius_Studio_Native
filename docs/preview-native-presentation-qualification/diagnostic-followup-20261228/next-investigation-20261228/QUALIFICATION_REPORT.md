# Preview targeted qualification

**Release gate OPEN.** A project-switch stale-snapshot presentation was reproduced. Cold GStreamer acquisition and cancellation latency were measured independently. A two-minute run reported an audio underrun. No presentation transport or editing behavior was changed in this investigation.

## Baseline and scope

- Repository `D:\Octavius_Studio_Native`, branch `production-readiness`, HEAD `b060c35b300ba9984ab069a138880ba8d59f2e64`.
- Initial full status, staged patch and unstaged patch are in [baseline-status.txt](baseline-status.txt), [baseline-staged.patch](baseline-staged.patch) and [baseline-unstaged.patch](baseline-unstaged.patch). The staged patch was empty. The working tree already contained extensive changes and untracked files.
- No reset, clean, stash, branch switch, commit or push. Fullscreen/native-only presentation was preserved. Timeline, caption, text, subtitle, transcription, typography and animation were untouched.
- Existing test media included the 720p30 long-GOP and intra fixtures under `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures`, plus the isolated preview integration project. A new local 120-second flash/tone fixture was generated in the temporary directory.

## Reproduced stale initial presentation

The first desktop run opened the isolated integration project at 22,822.573 ms. The physical monitor was black. Requests 4 and 5 completed with zero visible/rendered clips, zero decode time and `Ok(Presented)`. Seeking into the clip produced a visible image. This first trace alone could not identify the upstream cause.

The repeat added snapshot identity logging. In [snapshot-desktop-trace.jsonl](snapshot-desktop-trace.jsonl), request 4 / generation 16 / requested revision 5 used **snapshot revision 3** at 22,822.573 ms. Its active clip ranges were 0–120,000 ms from the preceding long fixture (project `e321c3e8b4ce4ef0a05ba3`). The decoder returned source PTS 22,822 ms from fingerprint `16494224327308989357`. Presentation reported `Ok(Presented)` and the monitor was black. The newly opened project's active clip ranges were 21,375–29,375 ms (project `bc0d93eff0534d288e327`). After rebuilding, request 5 / generation 19 used snapshot revision 5, source time and PTS 3,200 ms at timeline 24,575 ms, fingerprint `8128316403043995580`. Request 5 was superseded. Request 6 / generation 21 presented that target and the expected color bars were visible. A return to 22,775 ms used the new source at 1,400 ms (returned PTS 1,416.667 ms) and visibly showed the clip.

Example timings relative to request admission, in ms

| Event | Stale request 4 | Current request 6 |
|---|---:|---:|
| Scheduler start | 0.232 | 0.063 |
| Snapshot ready | 0.275 | 0.120 |
| Decoder start | 2.011 | 1.117 |
| Decoder end | 44.201 | 2.665 |
| Raster complete | 95.798 | 23.604 |
| Present returned | 101.218 | 26.711 |

The clip ID `b398b5744b3e47ae830e5` occurs in both fixture projects, so the ID alone cannot distinguish their source. Snapshot revision and source fingerprint expose the mismatch.

The first incorrect boundary is snapshot selection on a project change. `apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs::ensure_snapshot_with_budget` can return the previous snapshot while a build is in progress. `apps/desktop/src-tauri/src/state/render.rs` checks the requested generation/revision through `render_output_is_current` but does not require the selected snapshot to belong to that project/revision before presentation. The current-request label therefore does not prove the image came from the current project. See also `state/core.rs::render_output_is_current`. The trace proves the revision mismatch. The exact upstream circumstances of the first run's zero-visible snapshot were not recorded.

The stale-while-revalidate policy is deliberate for edits within a project. A correction needs to distinguish project lifetime from ordinary content revision, reject cross-project snapshots and arrange a current-project retry. It should include a project-replacement regression test. No behavioral change was made in this measurement pass.

## Production scrub and playback

[desktop-scrub-trace.jsonl](desktop-scrub-trace.jsonl) records the first run. [production-summary.json](production-summary.json) contains per-request identities, PTS, timings and outcomes. Forward and reverse desktop drags and nonzero seeks were visibly checked. Dragging into the timeline gap at 17,575 ms correctly showed black and no decoder work. Dragging back into the last clip showed the image. This does not establish continuous hover performance. The desktop tool's drag generated a limited number of requests, and rapid hover without clicking was not independently reproduced.

First run, 15 completed rasters, 12 still presentations, 8 decoder acquisitions. Requests 6, 8 and 12 completed raster work but were superseded before presentation. A separate IPC entry had no admitted render. Latest-target cancellation prevented the superseded outputs in the observed cases. The first run's successful decoder request 6 was superseded before presentation. Request 7 then used the same target. Do not infer an exact cancellation instant from completion alone.

CPU-observed wall spans in ms, nearest-rank percentiles. These samples include empty timeline frames and are not a representative performance benchmark.

| Stage | n | p50 | p95 | max |
|---|---:|---:|---:|---:|
| Scheduler queue | 15 | 0.041 | 0.437 | 0.437 |
| Scene evaluation | 15 | 0.101 | 6.928 | 6.928 |
| Scene decode | 15 | 1.602 | 637.812 | 637.812 |
| Fetch-only | 15 | 0.734 | 631.280 | 631.280 |
| Composition/dispatch | 15 | 8.839 | 16.142 | 16.142 |
| GPU upload, CPU-observed | 15 | 0.418 | 3.890 | 3.890 |
| Raster total | 15 | 15.238 | 654.980 | 654.980 |
| Still presentation call | 12 | 1.179 | 8.108 | 8.108 |

These spans overlap. Do not sum them. Request identities and requested source PTS are in the raw decoder events. Raster success and present acknowledgement alone do not establish physical pixels.

## Matched GStreamer acquisition

Standalone probe uses the production `GStreamerVideoProvider::decode_still_for` implementation, with 12 matched targets from 500–4,350 ms on `fixture_720p30_longgop_10s.mp4`. This isolates acquisition and does not prove editor behavior. Each mode opens a provider. Provider-open time is logged separately. The first open of each process included initialization and was 2,477.585 ms in the first run and 10,299.042 ms in the geometry run. Subsequent opens were generally sub-ms. Startup variance is substantial.

| Geometry run, 640×360 | n | p50 ms | p95 ms |
|---|---:|---:|---:|
| Cold window | 12 | 74.114 | 1,261.658 |
| Nearby reuse, primed 50 ms earlier | 12 | 2.339 | 4.939 |
| Distant seek, primed 1,200 ms later | 12 | 26.264 | 48.318 |
| Rebuild after 320×180 → 640×360 | 12 | 82.071 | 111.171 |
| Exact memo repeat | 48 | 1.019 | 1.671 |

All 12 rebuilds retired the old window and built a new one. Reuse and seek were confirmed by stage markers. All 96 non-cancellation rows returned frames. The process then crashed with Windows access violation `0xC0000005` after two cancellation rows. An earlier intra-fixture probe also exited with this code. The standalone crash location and cause are unknown. This is not evidence of an editor crash. The earlier `geometry.tsv` run lacked the plugin path and returned errors, so its timings are invalid.

| First long-GOP cold run, nested spans | n | p50 ms | p95 ms |
|---|---:|---:|---:|
| Total acquisition | 12 | 97.051 | 2,419.699 |
| Window build, inclusive | 12 | 54.887 | 2,385.875 |
| Preroll, inclusive | 12 | 51.550 | 1,389.152 |
| Paused state transition | 12 | 25.066 | 1,286.261 |
| Preroll sample pull | 12 | 24.273 | 101.157 |
| Initial seek call | 12 | 1.846 | 2.632 |
| Initial seek state | 12 | 0.002 | 0.004 |
| Poll sleep, cumulative | 12 | 28.973 | 48.686 |
| Time after final build/seek to frame | 12 | 35.752 | 59.844 |
| Distant reuse seek call | 12 | 2.954 | 5.516 |

Build contains preroll, which contains state and pull/seek work. Poll sleep is part of the final wait, not an additional independent stage. The first cold sample includes process initialization. The evidence implicates pipeline startup/preroll and, after positioning, waiting for a queued frame. It does not isolate the decoder's internal hardware work. Raw data are [longgop.tsv](longgop.tsv), [geometry-valid.tsv](geometry-valid.tsv), and [geometry-valid-summary.json](geometry-valid-summary.json).

## Cancellation

Six controlled cold requests were cancelled after 10 or 50 ms. All returned cancellation errors. Return occurred 3.114–44.554 ms after cancellation. State/preroll/initial-seek steps continued after the flag was set. The code in `gstreamer_provider.rs::decode_still_for` checks cancellation around `ensure_still_window`, whose synchronous `build_window` and `seek` can block. A failed seek retires and rebuilds before the next outer cancellation check. That failed-seek/rebuild race was identified in source but was not reproduced in these trials.

No stale frame was published in the observed superseded requests. The work after cancellation is latency/wasted work evidence, not a measured CPU utilization or a demonstrated speedup. No cancellation behavior was changed.

## GPU and physical presentation

Opt-in queue completion callbacks were sampled every 30 submissions, capped at 3,600 submissions. In the long run, 107 samples reported CPU submit p50/p95 1.051/7.042 ms, submit-start to completion-callback 9.516/28.189 ms (max 247.576 ms), and CPU present-return 1.432/7.817 ms. Scrub run had 8 samples with callback p50/p95 2.421/8.244 ms.

The callback confirms submitted queue work completed by callback observation. It includes CPU submit, queue backlog, polling and scheduling delay. It is not a GPU timestamp or a scanout measurement. No hardware GPU execution duration or compositor completion was established. The desktop was directly observed showing color bars after seeks and showing the stale initial black frame. No fullscreen architecture was changed.

## Continuous playback and A/V

The 120-second 640×360, 30 fps H.264/AAC fixture contains a 100 ms white flash and 1 kHz tone every 2 seconds. It is at `%TEMP%/oct-preview-120s-av-qualification.mp4`, SHA-256 `28243c21a4b76398ff204ec9bdcec7c07ec90c683c57aa2c7bd84be830b323c7`. The isolated project and generator are recorded in [fixture.txt](fixture.txt) and [make_long_fixture.py](make_long_fixture.py).

The desktop timeline reached 1:59:29. The UI displayed **Audio stopped. The audio buffer ran out (616 missing audio frames)**. The native trace recorded 3,190 successful presentation calls, 3,147 unique frame indices from 9 to 3,599, and a ring-drop counter reaching 5. These are not physical display frame counts. The trace has 773 valid audio-clock drift samples, absolute p50/p95 11.069/15.702 ms, max 36.061 ms. The rest have no valid audio-clock sample. The last reported video frame does not establish continuous audio.

WASAPI loopback capture and desktop luma sampling ran alongside playback. Audio contained 14 detected pulses spanning 26.040 s, while screen capture contained 59 pulses spanning 118.134 s. Pairing by order gives screen-read arrival minus audio capture p50 110.104 ms, p95 206.858 ms for 14 pairs. The periodic signals make absolute pairing ambiguous, desktop capture has unknown latency, and read arrival is not scanout. This is **not** a qualified two-minute A/V sync result. Audio callback QPC and capture QPC are separately recorded in [audio-qpc.csv](audio-qpc.csv). Screen read-arrival QPC is in [screen-qpc.csv](screen-qpc.csv). No audio redesign was made. Pause/resume, seek-to-play and all resize/fullscreen combinations remain incompletely qualified.

## Changes and verification

Only diagnostic additions were made in these production files, on top of the pre-existing changes:

- `rust/export/crates/decoder/src/still_timeline.rs` — bounded opt-in stage trace and test.
- `rust/export/crates/decoder/src/gstreamer_provider.rs` — stage markers for state, preroll, seek, retire/build and queue sleeps.
- `rust/export/crates/gpu/src/surface.rs` — opt-in sampled queue completion observation.
- `apps/desktop/src-tauri/src/state/render.rs` — opt-in snapshot revision, project/state clip ranges and identities.

All new investigation artifacts are in this directory. The serial desktop build passed twice, including the final snapshot diagnostic build. See [build.txt](build.txt) and [build-snapshot-diagnostic.txt](build-snapshot-diagnostic.txt). No production behavior fix or performance gain is claimed.

The targeted `still_timeline::tests` run passed 2 tests, including the opt-in bounded-stage test. See [decoder-tests.txt](decoder-tests.txt). The geometry probe compiled successfully. No regression test for the cross-project defect has been added because the behavioral correction remains outstanding.

The final repository status and staged patch are in [final-status.txt](final-status.txt) and [final-staged.patch](final-staged.patch). The targeted `git diff --check` passed. The pre-existing modified files remained in place.

## Remaining release blockers

1. Correct and regression-test cross-project stale snapshot selection and retry.
2. Investigate synchronous GStreamer cancellation and the standalone access violation with a native debugger. The failed-seek-to-rebuild cancellation boundary remains untested.
3. Reproduce rapid hover with sufficiently dense input and verify latest-target pixels after load and fullscreen transitions.
4. Diagnose the observed audio underrun and repeat long-duration A/V qualification with reliable presentation and hardware timestamps.
5. Obtain GPU timestamp/compositor evidence where supported, and complete remaining playback interaction coverage.

The release gate remains open. Passing the build and isolated probes does not establish release readiness.
