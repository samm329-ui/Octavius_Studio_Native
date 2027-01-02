# Mixed playback qualification and root-cause findings

## Result

**One-hour seamless playback is not qualified.** The pilot created and hydrated a one-hour, 1,206-clip project. It did not complete a sustained playback test. Its pixel and audio checks also had defects, corrected in the harness after the pilot. The corrected harness has passed syntax checks only and needs a new desktop run.

The earlier seek-throttling change remains in place. The earlier report and its evidence are in [the playback investigation](../playback-root-cause-2027-01-02/README.md). The review supplied by the user was included in this assessment. Its suggested causes are treated as unverified unless supported by source or traces.

## What was exercised

The generated timeline has a 30 fps timebase, three video tracks and four audio tracks. Video uses H.264 YUV420 at 720p24, 720p30, 1080p25, 1080p60 and 4K24. The four WAV sources are 24-bit PCM at 44.1 kHz mono, 48 kHz stereo, 48 kHz six-channel and 96 kHz stereo. Distinct tones permit loopback checks. The project repeats short source segments across an hour. This does not test an hour-long individual source, variable frame rate, or genuine camera log/raw footage. See [media manifest](media-manifest.json) for actual stream metadata and hashes.

The pilot ran on the development machine under substantial system memory pressure. It stopped at the 1 GiB available-memory guard after playback was started. There is no completed 90-second or one-hour continuity result, no usable loopback samples and no complete process-tree resource capture. The pilot is not a clean performance benchmark.

## Confirmed findings

| Finding | Evidence and scope |
| --- | --- |
| Excessive seeks during native dragging caused repeated audio-plan rearming. | The previous controlled workload recorded 26 versus 14 seeks per drag and 40–60 versus 20 ms of captured drag silence. Source traces showed plan flush/adoption. Two runs per build do not establish complete continuity or isolate every difference. Keep the 50 ms intermediate throttle and exact release seek. |
| The native preview could not serve an initial render snapshot during the pilot. | Three early scheduler completions returned `preview snapshot unavailable: no render state has been built yet`. The native log also reported no snapshot at issues 1, 60 and 120. Source returns that error when `ensure_snapshot_with_budget` returns no snapshot. The live loop skips presentation when no snapshot exists. The trace does not identify which build stage delayed publication. |
| Several pilot still requests were cancelled before decoding completed. | Three `decoder_end` events report `stream wait cancelled: preview generation superseded mid-wait`. The corresponding fetches report `DecodeError` and log blank-texture fallback. The pilot itself moved transport during pixel checks, so these cancellations cannot be generalized to ordinary paused seeks. |
| The original pilot audio fixture was invalid for project-scoped resolution. | Its audio clips carried external `nativePath` values without registered asset IDs. The resolver refuses paths outside project storage when no asset identity exists. The updated generator registers audio assets and assigns their IDs. This is a test defect and does not establish a production audio defect. |
| The original pixel check could accept an unrelated black frame. | It played during the check and allowed a 10-second frame mismatch. Its sole recorded pixel result was frame 108000 at the 3600-second end, where the trace shows no active clips. The updated check pauses, requests a native still, requires no skipped sources and matches frame and revision. A nonblack check is only a smoke test. |
| Memory improvement and function-level CPU ownership remain unproven. | Earlier sampled private bytes were 0.97–1.03 GB before and 1.04–1.25 GB after the seek change. They are process-tree totals, not allocation ownership or GPU memory. The mixed pilot stopped at its system memory guard. Neither run proves a leak or attributes CPU to a particular function. |

The pilot diagnostic file contains 1,132 live underrun events, 447 live render events and 445 live present events. These are event counts across a disrupted, instrumented preflight, not a sustained frame rate or an audio-underrun count. The first `snapshot_ready` event records a lookup, not the duration of snapshot construction. See [summary](pilot-diagnostic-summary.json) and [raw pilot evidence](pilot-evidence.zip).

## Native and browser ownership

| Area | Source behavior | Consequence |
| --- | --- | --- |
| Preview snapshot | `preview_loop/warmer_and_rebuilder.rs` permits one builder, joins a cold build for at most three seconds for competing callers, and can return no snapshot. `preview_pipeline/snapshot.rs` obtains media providers, converts the project to render state and resolves fonts before publication. | Measure each build stage and the publication/first-present boundary. The pilot proves absence, not which stage caused it. |
| Provider preparation | `media_providers/cache.rs` allocates slots from the project and opens missing cursors sequentially with the remaining deadline. Failed opens are recorded separately from deadline-skipped sources. | This is a concrete scaling boundary. Its share of pilot startup time was not measured. A snapshot marked complete is not proof that every source decoded. |
| Project restore | `editor.tsx` reads the browser recovery projection and hydrates Rust. `commands/project.rs` replaces native project state and invalidates preview state. `initialize-project-media.ts` initializes, migrates and reconciles media before audio prewarm. | Browser recovery remains a startup dependency. No evidence yet shows divergent project versions caused the black monitor. |
| Program monitor | `preview_loop/render.rs` schedules native rendering. `preview_surface` handles native presentation. Still requests have a separate scheduled path. | Check the intended frame identity and actual pixels. A successful presentation alone does not prove the correct image. |
| Rotoscope | `panels/rotoscope/rotoscope-panel.tsx` constructs `ClipFrameProvider` and `RotoscopeEngineClient`, and draws extracted pixels to Canvas. | Browser media processing remains in this feature. Its CPU contribution to the pilot was not measured. |
| Audio lab | `panels/audio-lab/AudioLabPanel.tsx` uses native processing commands and a separate HTML audio audition player with a Web Audio analyser. | Audition has a separate browser playback path. Main transport performance cannot be inferred from its existence. |
| Waveforms and spectrograms | `timeline/items/audio-waveform.tsx` and `clip-spectrogram.tsx` use native analysis when a native path exists, with browser fallback. | Audit the missing-native-path cases before removing fallback consumers. |
| Media toolbar | `media-toolbar.tsx` defines a browser video/Canvas thumbnail helper. No call to that helper was found in the file. | Treat this as unused code pending a repository-wide consumer check. Its presence alone does not establish runtime cost. |
| Drag prewarming | `drag/pointer-media-drag.ts` invokes web prewarming only outside the native shell. | This is a compatibility branch. No native-shell cost was established. |

## Pixel formats

The earlier native H.264 still checks succeeded at two positions. RGB8/BGR0 was rejected at the `gbr` matrix guard. `rust/export/crates/decoder/src/ffmpeg.rs` qualifies identity RGB metadata for the FFmpeg swscale conversion path, while the GStreamer conversion case remains rejected by the existing test. `frame.rs` requires an identity conversion without YUV-to-RGB for `gbr`. This is a confirmed contract mismatch at that guard for the tested path.

The independent RGB8 software conversion preserved tested RGB values. That does not qualify GPU upload, alpha handling or the displayed native frame. RGB16 encountered GStreamer conversion assertions or timeouts. Raw RGB48 and half-float EXR timed out in the earlier tests. These results do not establish a common root cause for all formats. Vendor camera raw requires the relevant decoder/SDK; `media_providers/resolution.rs` reports unsupported vendor formats explicitly. No genuine camera-log or vendor-raw playback pass was obtained.

## Work to close the remaining findings

1. **Preview startup** — Record snapshot build start/end, project epoch, provider open durations and outcomes, project conversion, font resolution, publication and first correct present. Test repeated cold reopen without user interaction. Fix the stage that the trace identifies.
2. **Audio correctness** — Run with registered assets and wait for a native audio session. Capture loopback and native readiness, underrun, clock and drift data. Test four simultaneous tracks, channel mapping, clip boundaries and seeks. The original pilot cannot answer this.
3. **Resource ownership** — Capture synchronized CPU stacks with symbols, allocation stacks, system commit and GPU dedicated/shared memory. Separate shell, WebView2, compositor and decoder costs. Compare equivalent builds and workloads over a sustained run. Current process totals do not establish the responsible functions or allocation owners.
4. **Pixel contract** — Verify RGB8 channel order, alpha, range, transfer and GPU texture format end to end. Test RGB16, half-float, log metadata and each supported camera SDK independently with known reference pixels. Reject unsupported inputs explicitly.
5. **Native boundaries** — Trace actual rotoscope, audition and fallback consumers. Move media work to native contracts where required while retaining React controls. Review recovery persistence and remove unused helpers only after confirming consumers.
6. **Endurance and deployment** — On a machine with sufficient headroom, complete a real-time 3,600-second run and repeated seek/overlap tests. Record frame deadlines, visible pixels, audio continuity and resource trends. Repeat on a clean Windows installation without development SDKs. No clean-machine result is established here.

## Reproduction

From the repository root on Windows, install the project's desktop build prerequisites, Node, Python with `psutil` and the dependencies of `tools/measure_wasapi_loopback.py`, and FFmpeg/FFprobe for fixture generation. The test needs the repository's two referenced video fixtures. Build the Tauri frontend and shell as described in the previous investigation. The probe expects a built shell and GStreamer runtime.

~~~powershell
python docs/mixed-playback-qualification/generate.py docs/mixed-playback-qualification/generated
$env:OCTAVIUS_PROBE_EXE = 'D:/octavius-tauri-target/debug/octavius-tauri-shell.exe'
$env:OCTAVIUS_PROBE_RUNTIME = 'C:/path/to/gstreamer/runtime'
$env:MIXED_OUTPUT = 'D:/Octavius_Studio_Native/docs/mixed-playback-qualification/run-new'
$env:MIXED_SECONDS = '3600'
node docs/mixed-playback-qualification/run.mjs
~~~

Use a fresh output directory. The probe starts and stops its own desktop process and uses a temporary WebView profile. The shell can still use normal application data for its uniquely named test project. The probe refuses to start below 1 GiB of available system memory and stops on its memory guard. It does not replace a clean-machine qualification. The loopback capture observes the default Windows output device, so other audio should be quiet during measurement.

The archived pilot contains the original fixture project and logs. The corrected generator can reuse existing generated media with `--reuse-media`. Large synthetic media are excluded from the evidence archive and can be regenerated. `summarize.py` creates the media manifest and pilot event summary when the generated files and extracted pilot logs are present.
