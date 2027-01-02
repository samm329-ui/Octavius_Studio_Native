# Migration and qualification

## Ordered implementation

1. Freeze a baseline revision and capture desktop traces with representative media. Record output device, driver, codec selection, sample rate, source stream and active effects. Preserve the existing tests.
2. Introduce a live audio reader interface at the preparation boundary. Keep the existing window identity, cancellation, PCM layout and source-time contract. Add a GStreamer implementation using explicit stream selection and bounded appsinks. Qualify timestamps, AAC priming, resampling and errors before selecting it.
3. Introduce a single output adapter around the current PCM producer. Prototype GStreamer appsrc to the selected WASAPI sink with timestamps and bounded backpressure. Keep native DSP and the existing session controller. Check callback and output thread ownership.
4. Integrate the selected sink clock with the transport and native video presentation. Establish a common timeline anchor and generation. Handle clock loss, pause, seek, rate, loops and absent audio explicitly. Only one output backend may be active per session.
5. Exercise device switch and failure rollback, recovery, readiness and deterministic DSP preroll. Test that stale work cannot install after project changes or a newer seek.
6. Migrate thumbnails, waveform/inspection and proxy jobs separately using bounded GStreamer jobs. These jobs have independent job timelines and cannot control the live clock. Preserve stable asset identity and cancellation.
7. Remove live Symphonia/FFmpeg branches and browser fallbacks only after qualification. Keep offline export untouched. Package the allowlisted live runtime and run dependency checks on a clean Windows machine.

Each stage is a rollback point. During development the old backend may be explicitly selected for comparison. A release claiming GStreamer-only live processing must reject unsupported media rather than silently choosing another backend.

## Qualification matrix

| Scenario | Required evidence |
| --- | --- |
| Audio only, video only, simultaneous A/V | Start latency, correct clock selection, audible output and frame timing |
| Repeated seek and scrub | Latest generation wins, seek recovery latency, no stale samples or frames |
| Long playback and loops | Drift distribution, underruns, stable memory and correct wrap |
| VFR, rate changes and reverse clips | Source timestamps, sample counts, alignment and supported behavior |
| Multiple audio streams and tracks | Stream identity, channel mapping, mix and effects parity |
| Device removal and reconnection | Error notification, clock handoff, bounded retry, recovery time and user-visible failure |
| Buffer starvation | Occupancy, silence/hold policy, underrun counts and safe resumption |
| Background pre-bake and concurrent export | Playback deadline misses, CPU/GPU use and memory against baseline |
| Codec and plugin absence | Explicit failure with no libav or browser fallback |
| Preview and export | Same frozen project and timeline samples, with documented tolerances for encoded output |

Record P50, P95, P99 and maximum latency where meaningful. Capture CPU/GPU utilization, memory, buffer occupancy, dropped frames, audio underruns and A/V drift. Use monotonic timestamps and correlate session generation and project revision. Compare cold and warm runs separately on the same hardware. No performance improvement is established yet.

## Test evidence and limits

* Source-confirmed tests include `stage_b_seek_invalidates_queued_audio`, `stage_b_underrun_silence_is_filled_and_counted`, `stage_e_seek_to_destination_matches_continuous_playback_across_chains`, `stage_e_rapid_consecutive_seeks_land_on_the_newest_destination`, and `clock_observation_resets_output_count_on_seek` in [audio_session.rs](../../../rust/engine/crates/octavius-playback/src/audio_session.rs).
* [Transport tests](../../../apps/desktop/src-tauri/src/tests/transport_tests.rs) exercise transport behavior. [GStreamer failure test](../../../apps/desktop/src-tauri/src/media_providers/tests/failure_tests.rs) checks that a failed video opener does not call the injected FFmpeg opener. Neither proves device output or packaged plugin isolation.
* Standalone `rustc --edition=2021 --test` runs of the actual `pcm_ring.rs` and `device_clock.rs` source passed 8/8 and 1/1 tests respectively. These exercise ring behavior and clock estimation in isolation. They do not test the full session, hardware or desktop integration.
* The attempted Cargo test was blocked on the build-directory lock held by another build and was stopped. No Cargo test result is claimed. Run the focused tests after the concurrent build finishes, then run the full native and desktop suites.
* The isolated `gst-inspect` checks passed as recorded in the [capability matrix](gstreamer-capabilities.md). They prove factory discovery only. Actual audio-device and desktop playback qualification remain outstanding.

Example focused command

```powershell
cargo test --locked --manifest-path rust/engine/Cargo.toml -p octavius-playback --lib stage_b_seek_invalidates_queued_audio
```
