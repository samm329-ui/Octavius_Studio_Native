# Native playback repair handoff

## Executive summary

The first-frame snapshot race and the tested full-range RGB8 metadata rejection were corrected. The desktop development build and focused tests passed. The audio device remains persistent, but ordinary drag seeks still flush plans. Full playback acceptance has not been reached. See the [engineering ledger](README.md) for the evidence and commands.

## Architecture

~~~text
React controls and timeline
        | bounded commands and state events
        v
Rust project and transport
        |                    |
        v                    v
Snapshot and providers     Audio preparation and PCM ring
        |                    |
        v                    v
Native decoder and GPU       CPAL callback and device
        |
        v
Native preview surface
~~~

Before the change, a first paused render could immediately reject an outgoing snapshot while the replacement was already being built. The request now joins the current build within its existing budget. A failed full build is retried with a bounded delay for the same project and revision. This does not yet implement the requested visible-source-only initialization lifecycle.

## Issue records

### First preview

**Root cause** — The first request could return before an in-flight replacement snapshot was published. The outgoing snapshot could not safely serve the new project. Two baseline builds eventually published successfully.

**Fix** — Join the in-flight build for the current project, reject outgoing pixels, and scope failed-build backoff to project epoch and revision. Add stage timing and publication diagnostics.

**Source files** — `preview_loop/warmer_and_rebuilder.rs`, `preview_pipeline/snapshot.rs`, and `preview_pipeline/tests.rs` under the desktop shell.

**Verification** — Both focused tests passed. Baseline launches logged two and three unavailable-snapshot errors. Updated launches logged zero and returned frame 0 before interaction.

**Limit** — Readback confirms a nonblack frame, not physical display correctness or exact reference pixels. The join can time out. Source preparation still covers the project rather than only initial visible sources. Provider preparation took about 1.0 and 2.5 seconds in baseline builds, far longer than timeline evaluation.

### Audio and seeking

**Root cause** — Each accepted drag seek can publish a new plan and flush queued PCM. The native trace during UI-driven dragging recorded 14 seeks and 14 plan flushes per launch. This is consistent with the previously established interruption mechanism.

**Fix** — The existing 50 ms throttle, exact release seek, persistent device and generation fences remain in place. Added opt-in transport hold, resume and realignment diagnostics in `state/transport.rs`. No new audio handoff architecture was implemented.

**Verification** — Default-endpoint WASAPI loopback captured the expected fixture tones during continuous playback. In separate UI drag trials, low-RMS runs during the gesture reached 30 ms and 80 ms respectively across the two launches. A further instrumented run had 10–20 ms low-RMS runs. Native underrun counters alone did not capture all of this silence. Instrumentation and other endpoint audio can affect the result.

**Limit** — The trace does not establish a unique cause for every low-RMS packet. A bounded, prepared handoff that avoids repeated destructive flushes still needs implementation and verification. Device recovery, multitrack boundary alignment and long-run drift remain open.

### Decoder and RGB8

**Root cause** — Full-range RGB tagged gbr was rejected by the GStreamer metadata contract even when decoded channels were already RGB.

**Fix** — `rust/export/crates/decoder/src/ffmpeg.rs` records identity conversion for known full-range 8-bit RGB layouts on the GStreamer path. Unsupported layouts, limited range and higher-depth GStreamer input retain the guard. Added tests in `gstreamer_provider.rs`.

**Verification** — The identity unit test, native canonical-frame test and explicitly forced D3D11 conversion test passed with the included tagged BGR0 FFV1 fixture. The D3D11 test checked all RGB pixels against known values.

**Limit** — This is one fixture, not general alpha, HDR, RGB16, EXR or camera-raw qualification. The persistent decoder and bounded scheduling mechanisms were inspected, but no new scheduler was implemented or VFR/B-frame qualification completed.

### Browser responsibilities

**Fix** — Removed an unreferenced video/Canvas thumbnail helper and its unused state from `apps/editor-ui/src/features/editor/media-toolbar.tsx`. Repository search found no call site. No runtime saving is claimed.

**Limit** — Rotoscope frame extraction, Audio Lab audition and waveform fallbacks remain. Browser recovery and project mirrors still need a consumer-by-consumer migration or justification. React remains responsible for UI controls and presentation.

### CPU, memory and GPU

**Evidence** — Snapshot provider wall time is measured. It is not CPU stack attribution. Existing process totals do not identify allocation owners. The forced D3D11 test verifies conversion pixels and does not measure GPU residency or presentation latency.

**Limit** — Function-level CPU stacks, allocation stacks, GPU memory ownership and comparable resource trends remain unmeasured. Windows Performance Recorder was present and idle, but the Windows Performance Analyzer export tools were unavailable in the checked environment.

## Build and runtime evidence

- Rust library and test type checks passed, as did both focused snapshot tests.
- The Rust desktop custom-protocol development build passed. See `cargo-rgb8-build.log`.
- The frontend TypeScript check passed. The frontend production bundle and release installer have not been rebuilt and qualified for the final source tree.
- [runtime-ui-play](runtime-ui-play/) contains UI-initiated playback, initial readback and WASAPI captures.
- [runtime-ui-device](runtime-ui-device/) contains a separate UI drag run with native audio ownership events.
- The earlier direct-command probe produced an intermittent paused transport on reopen. It bypassed the UI intent path and did not reproduce in the UI-driven run. Its cause is unconfirmed. Use UI-driven mode for gesture qualification.

## Endurance and remaining acceptance

The one-hour mixed-media run was not started. Available system memory was approximately 0.51–0.77 GiB during the final checks, below the existing 1 GiB guard. The guard was retained. The generated mixed project was also absent. No one-hour performance or stability claim follows from the short runs.

Complete the prepared audio handoff and visible-source startup work, then qualify correct frames, boundary mixing, device recovery and long seeks. Capture symbolized CPU and allocation stacks and GPU memory. Migrate the active browser media consumers, verify high-depth formats independently, and run the corrected one-hour fixture on a machine with sufficient headroom. The mixed qualification instructions are in [its README](../mixed-playback-qualification/README.md).

For the short UI run, set `OCTAVIUS_PROBE_UI=1` and run `node docs/playback-repair-2027-01-02/probe.mjs` with a fresh `OCTAVIUS_PROBE_OUTPUT`. Set `OCTAVIUS_PROBE_DEVICE_TRACE=1` for native audio ownership events. The probe requires the built desktop executable, GStreamer runtime, Node, Python and NumPy. Default-endpoint loopback can include other applications.
