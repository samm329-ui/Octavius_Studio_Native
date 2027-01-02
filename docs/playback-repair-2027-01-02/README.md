# Playback repair engineering ledger

## Status

The desktop shell built with the snapshot-join, audio-diagnostic and RGB8 edits. Two updated launches returned frame 0 before interaction. Complete audio, decoder, resource, browser migration, pixel-format and endurance acceptance remain open. The [engineering handoff](HANDOFF.md) records the current scope and remaining work.

React remains the UI. Native transport, rendering and audio ownership remain in Rust. The prior drag-seek throttle was preserved.

## Evidence and implementation

| Issue | Evidence and cause | Implementation | Verification |
| --- | --- | --- | --- |
| First paused frame can fail during project replacement | Both baseline launches returned snapshot unavailable while the new project was being built. The source returned immediately if an outgoing snapshot existed while another build was in flight. New snapshots published successfully. | preview_loop/warmer_and_rebuilder.rs now joins the in-flight build for a foreign cached snapshot within the existing three-second and caller budgets. Outgoing pixels remain rejected. | Updated runtime recorded zero snapshot-unavailable errors in both launches and frame 0 before interaction. A scoped regression test covers the behavior. |
| Repeated failed cold builds | With no published snapshot, the rebuilder treats the build as due on every pass. A failed full build previously had no failure backoff. | preview_pipeline/snapshot.rs records failure by project epoch and revision. The builder and rebuilder respect an eight-second retry interval. New projects and revisions may retry immediately. Short-budget failures do not delay a full build. | A focused test covers scope and clearing. No failed-build runtime trial yet. |
| Snapshot stage attribution missing | Original logs only showed the missing snapshot. | Added opt-in events for source collection, provider preparation, timeline evaluation, fonts, publication and failure. | Runtime capture recorded stage and publication events in both launches. |
| Audio hold or clock realignment can interrupt output | The control path pauses audio when a target is not ready and can reseek on clock realignment. Both probes observed zero reported underruns in sampled continuous intervals. Neither captured physical output. | Added opt-in control-thread transition events for unready-target seeks, holds, resumes and clock/loop realignment in state/transport.rs. No callback behavior changed. | The final probe recorded no such transitions. Physical continuity, drift and the remaining cause of interruptions are unresolved. |
| Drag audio rearming | Prior trace showed repeated plan flush/adoption on accepted seeks. | Existing 50 ms native drag throttle and exact release seek retained. Existing audio session already owns a persistent device and generation-tagged preparation. | Earlier two-run comparison showed 26 to 14 seeks and 40–60 to 20 ms captured drag silence. This does not establish seamless seeking. |
| RGB8 preview | The GStreamer path retained gbr as an unsupported matrix even for full-range RGB input. The decoded RGB channels were already correctly ordered. | ffmpeg.rs now records identity conversion for explicitly full-range, known 8-bit RGB layouts on the GStreamer path. Other layouts and ranges retain the guard. | Native canonical-frame and forced D3D11 conversion tests passed for a tagged BGR0 FFV1 fixture. The D3D11 test checked every RGB pixel against the known input. |
| Higher-depth and raw preview | Prior higher-depth conversion tests asserted or timed out. | No precision reduction or guard bypass added. | RGB16, EXR and raw support remain unqualified. |
| CPU, memory and GPU ownership | Earlier process totals and stage wall times do not attribute allocations or CPU functions. | No resource-ownership fix claimed. | Allocation stacks, CPU stacks and GPU memory accounting remain necessary. |
| Browser media responsibilities | Rotoscope uses browser frame extraction, AudioLab has browser audition, waveform fallback exists and recovery uses browser storage. | No browser migration made in this change. | Active feature costs and remaining consumers require measurement and migration. |

## Runtime observations

The isolated probe used the four-clip fixture with registered linked assets. It launched the built shell twice, seeded a project and reopened it. The shell used an isolated WebView profile and application-data directories. The executable used the existing embedded frontend build.

| Measurement | Seed | Reopen |
| --- | --- | --- |
| New project snapshot build | 1.025 s | 2.469 s |
| Media-provider stage | 1.011 s | 2.456 s |
| Timeline evaluation | 7.6 ms | 8.8 ms |
| Font stage | 3.3 ms | 2.2 ms |
| Early paused render | Snapshot unavailable | Snapshot unavailable |
| Pre-interaction readback | No delivered frame | Frame 0, mean RGB 79.5 |
| Continuous samples | Eight samples, seven with audio stats and zero reported underruns | Eight samples, seven with audio stats and zero reported underruns |

The provider stage dominated these two builds. It includes provider selection and opening. No per-provider CPU attribution was collected. The trace shows successful publication, so it does not establish a failed build as the cause of these two occurrences. The native surface was reported inactive in the seed phase and active in the reopen phase during continuous samples. Readback and presentation status cannot prove what appeared on the physical display. No WASAPI loopback was captured in these baseline trials.

After the join change, both seed and reopen returned frame 0 with mean RGB 79.5 before interaction. The diagnostic files contained zero snapshot-unavailable errors, compared with two and three in the baseline. The native surface reported active during all eight continuous samples in both updated launches. These are two instrumented trials, not an endurance or physical-display guarantee.

A separate updated-build WASAPI loopback run captured approximately 8.2–8.3 seconds per launch at 44.1 kHz stereo. Both launches showed the expected 330, 550 and 770 Hz fixture tones. After the initial approximately 125 ms of silence, no packet fell below RMS 0.001. Each capture reported one discontinuity on its first packet and no subsequent device-position gaps or timestamp errors. This is default-endpoint loopback, so other applications can contribute. It does not qualify dragging, transitions, device changes or long playback.

Evidence is under [runtime](runtime/), [runtime-after](runtime-after/) and [runtime-audio](runtime-audio/). Probe samples and native diagnostics use different clock origins. Each diagnostic file begins with a clock anchor. Audio producer instrumentation can perturb timing.

## Startup flow

~~~text
Before
project replacement → background snapshot build
                    → first paused request sees outgoing snapshot → immediate failure
                    → new snapshot published → paused monitor awaits another request

After
project replacement → background snapshot build
                    → first paused request joins current build within budget
                    → current-epoch snapshot → native render and presentation
~~~

The new path can still time out if the build exceeds its join budget. It does not guarantee first-frame presentation in every case. A publication-driven initial-frame lifecycle and repeated visible-window verification remain to be completed.

## Build and verification

The first full focused test build was interrupted after available system memory fell to approximately 0.54 GiB. Single-job library and test type checks passed. Both baseline and final desktop executable builds with tauri/custom-protocol passed. Each executable was used for its two-launch probe.

Both focused snapshot tests passed. They are failed_snapshot_build_backoff_is_scoped_to_project_and_revision and first_render_joins_new_project_build_without_serving_outgoing_pixels. The RGB identity unit test and both RGB8 integration tests also passed. See rgb8-identity-test.log and rgb8-gpu-integration-retry.log. See cargo-check-tests.log and cargo-tests-build.log for build output. The final Rust desktop build passed with the custom protocol feature. This was a development-profile build.

## Reproduction

From the repository root on Windows, build the frontend with pnpm --dir apps/editor-ui run build:tauri. Build the shell with cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --bin octavius-tauri-shell --features tauri/custom-protocol. Use a single Cargo job on memory-constrained systems.

Run node docs/playback-repair-2027-01-02/probe.mjs with OCTAVIUS_PROBE_EXE pointing to the built executable, OCTAVIUS_PROBE_RUNTIME to the GStreamer runtime, and OCTAVIUS_PROBE_OUTPUT to a fresh directory. The probe starts and stops its own desktop processes. It needs Node with WebSocket support. It enables native diagnostics and uses the existing four-clip fixture media. Set OCTAVIUS_PROBE_LOOPBACK=1 to capture continuous output with Windows WASAPI and Python with NumPy.

## Remaining acceptance

Repeat cold reopen in a visible window and test builds exceeding the join budget. Capture native transition events and WASAPI loopback during playback, seek, pause, clip boundaries and device recovery. Resolve any recorded interruption at its actual transition. Qualify supported pixel formats on the native GPU path, migrate active browser media consumers where appropriate, and measure CPU stacks, allocation stacks, system commit and GPU memory. Run the corrected mixed-media fixture for a full hour with sufficient memory headroom. Clean Windows deployment remains unverified.

## RGB8 fixture

The fixture [rgb8-full.mkv](fixtures/rgb8-full.mkv) contains 24 FFV1 BGR0 frames at 64×64 and 24 fps, tagged full-range RGB. Every pixel has RGB values 21, 93, 201. Set OCTAVIUS_TEST_GST_RGB8 to its absolute path and run the ignored ner-decoder library tests matching rgb8_full_range with the GStreamer SDK on PATH. The D3D11 test explicitly constructs the GPU conversion pipeline without software fallback. The canonical-frame test uses the normal provider.
