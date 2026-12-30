# Preview production qualification

## Decision

**Release gate open / not qualified.** Production scrubbing delivered visible frames in sampled desktop interactions. Four native decoder acquisitions failed in the captured session. The initial monitor was observed black until interaction. The underlying causes remain unproven. Continuous motion, audio continuity and synchronization have not been established on the physical desktop.

No application code was changed. Fullscreen composition remains frozen. No Timeline or caption/text code was modified, and no fallback or Stage B work was introduced.

## Baseline

- Repository: D:/Octavius_Studio_Native
- Branch: production-readiness
- HEAD: eae75f6bd6b4ce48b8ba08a729d9d04bffd2da81
- The working tree was already extensively modified. baseline.txt and git-status.txt contain the initial full status. final-git-status.txt and status-differences.txt capture the later state.
- Concurrent changes to animation-panel documentation appeared during the audit. They were left untouched. Status comparison excludes this report directory.
- preview-baseline.txt and path-map.txt record relevant existing changes and call sites. fullscreen-frozen-hashes.txt records the initial hashes. The frozen files were not edited by this audit, and the recorded hashes were found unchanged.
- Existing composition changes register occluding editor surfaces, compute native window regions and coordinate visibility on the UI thread. The swapchain remains the sole program-image path.
- Test project: Octavius-preview-integration-qualification-20261228.octavius in the temporary directory. Its video clips cover 0–8 s and 21.375–29.375 s, with a still at 11.775–16.775 s. Additional media are listed in media.txt.

## Production path

| Boundary | Owner and behavior |
| --- | --- |
| Interaction and transport | The existing editor playhead/transport supplies the requested timeline time. Native transport notifications enter native-preview-scrub.ts; while playing, the live stream owns presentation. |
| Paused request | native-preview-scrub.ts gates on enabled, installed and ready state, coalesces pending requests and invalidates obsolete work. A seek can cancel the in-flight render. native-preview-driver.ts invokes octavius_render_frame. |
| IPC and rendering | commands/preview.rs dispatches to the cancellable native render path in state/render.rs. The paused snapshot is rendered through a still-acquisition provider. |
| Decode | state/still_acquisition_provider.rs checks the shared nonblocking peek first, then submits a bounded private still request. state/still_acquisition_types.rs calls the provider's decode_still_for. The GStreamer provider owns its still window, seek and frame memo. |
| Identity and presentation | The native render and preview_loop/delivery.rs carry generation/revision and composition identity through the presentation decision. The native surface presents the GPU texture to the swapchain. The surface host controls geometry and visibility. No WebView pixel transport is involved. |
| Playback | The native clock advances transport and schedules live rendering. The delivery loop checks current identity and presents the newest accepted frame. A presentation acknowledgement alone does not prove physical pixels. |

Paths above are relative to apps/editor-ui/src/features/editor/player, apps/desktop/src-tauri/src, and rust/export/crates/decoder/src as appropriate. The source paths and references are also recorded in path-map.txt.

## Production scrub and desktop observations

Direct desktop observation showed the editor, a black monitor initially, and visible bars after a nonzero timeline seek. A seek into the motion clip produced a visibly different frame. The trace also recorded native visibility transitions. Interaction was subsequently interrupted by input in another window, so the remaining visual checks were not completed. The observations came from visually inspecting the desktop window. No DOM inspection was used.

The production native trace is in production-native-trace.jsonl. production-frame-samples.csv extracts provider and presentation samples without changing the original trace. Clip IDs below are inferred by comparing source times and timeline ranges with the test project. The trace itself records source fingerprints rather than clip IDs.

| Timeline / source | Native evidence | Desktop evidence |
| --- | --- | --- |
| 1.554 s / 1.554 s, bars clip 82d172e1277d42c79a1c9 | generation 13, revision 3, returned PTS 1553 ms, frame 46 presented | Bars visible after seek |
| 24.114 s / 2.739 s, motion clip b398b5744b3e47ae830e5 | generation 18, revision 3, returned PTS 2738 ms, frame 723 presented | Different image visible in motion clip |
| 28.014 s / 6.639 s, same motion clip | generation 21, revision 3, returned PTS 6625 ms, frame 840 presented | A visible frame was sampled; not a continuous-motion proof |
| Repeated forward/reverse requests | Source requests include 3778.75, 5758.75, 4538.75 and 5138.75 ms with errors and no PTS | Individual failures were not all visually correlated |
| Still-image clip 8bf5ecbc4065487caa89f | rgba_peek returned PTS 0 for multiple source requests | Native evidence only for these samples |

The trace contains 50 provider events, 46 frames and 4 errors. All 24 sampled qualified frames reported presented. Trace readback is capped and stalls the GPU, so these samples are unsuitable for measuring realtime performance. The first reported present was frame 0 on a small initial surface. The first qualified nonempty frame appears after the first observed seek. This does not establish whether an initial request was absent, delayed or rejected.

### Latency follow-up

The user's observation that a direct time-scale click can appear faster than normal live changes is consistent with a cost difference between requests. A separate probe of the same GStreamer provider and motion file took 1134 ms for the first 2738.75 ms request, 1329 ms for a subsequent 6638.75 ms request, and 40–59 ms for several nearby requests. Repeated memoized requests took about 2 ms. See decoder-probe.txt and decoder-probe.rs.

This probe bypasses production IPC, scheduling, GPU presentation and the desktop. It establishes variable provider cost on this file, and does not establish the cause of the four production failures or a UI latency distribution. The provider can seek an existing window or rebuild one; the trace does not separate those costs.

## Continuous playback

The desktop was observed with the play control active and later paused. The trace contains live-kind frames 121–145, with increasing timeline timestamps and successful presentation outcomes. These samples are from the bars video, whose source image is static. source-frame-hashes.txt confirms identical decoded source hashes at the sampled times. An advancing frame index therefore cannot establish visible motion.

The in-process streaming test passed with a real media fixture, but bypasses the physical swapchain and audio device. Playback from zero and nonzero, pause/resume, seek-to-play, moving clip boundaries, resize/zoom, and fullscreen transitions still require a controlled visual run. The limited surface visibility transitions in the trace do not qualify these scenarios. Audible continuity, A/V sync, actual dropped frames and black-frame duration remain unmeasured.

## Defects and boundaries

| Finding | Last correct stage | First incorrect or missing stage | Root-cause status |
| --- | --- | --- | --- |
| Initial black monitor | Native surface reported visible and an initial present succeeded | No visibly correct initial image until interaction | Reproduced symptom. Startup request/gate timing is not captured sufficiently to assign a cause. |
| Scrub failures | Requested source timestamps reached the native executor | executor_decode returned error with no frame or PTS | Reproduced at the provider boundary. The diagnostic trace omits the underlying error cause, so seek failure, cancellation and timeout cannot be distinguished from this evidence. |
| Slow changes | Provider returned valid frames in the isolated probe | Some provider calls took over one second | Variable acquisition latency measured. Production bottleneck and physical latency remain unproven. |

No speculative repair was made. The next diagnostic run should capture the underlying provider error category, request start/end and current generation at the same boundary, then reproduce with the production editor. Capture startup request admission and first visible frame separately. Only change the responsible subsystem once the failure is isolated.

## Regression results

- Frontend targeted contract tests: 114 passed, 0 failed. See frontend-tests.txt.
- Existing native test executable: 18 still-acquisition tests and one streaming playback test passed. See native-tests.txt. This was a prebuilt test binary, so the run does not independently establish that the current working tree was rebuilt.
- The separate decoder probe returned frames for the tested sequence. This is supplemental evidence only.

## Files and remaining gate

Only files in this qualification report directory were added by this audit. The native application, fullscreen implementation, Timeline and caption/text subsystems were left unchanged. The temporary qualification process was stopped after observation.

Before release, repeat the production desktop matrix with uninterrupted access, moving test media and audible output. Record request-to-present latency, source PTS, clip identity, generation/revision, actual presented progression, drop counters and audio drift. Resolve the initial black state and decode errors with a regression test and repeat the relevant desktop checks. Current evidence is insufficient to close the Preview gate.
