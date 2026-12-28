# Native Program Monitor black-frame investigation

## Result

Stage A stays frozen and Stage B stays blocked. The tested native swapchain accepted the diagnostic pattern and several nonblack imported-media textures. The native desktop capture still showed a black monitor, including during the native-pattern run. Physical display and capture fidelity remain unverified.

## Controlled runs

| Input | Evidence | Remaining uncertainty |
| --- | --- | --- |
| Native eight-bar pattern | Existing presenter, 711 × 400, Rgba8UnormSrgb, Presented; Win32 visibility true. Pattern mode holds normal frame submissions out of the swapchain. | Window capture was black. No physical observer confirmed the pixels. |
| Static PNG | Independent ImageProvider returned 1280 × 720, non-synthetic pixels at all three requests, with 827739 nonblack pixels and the same hash. A paused provider peek was recorded at generation 18, revision 3. Presentation sequence 4 had 255206 nonblack pixels in the 711 × 400 GPU texture. | The capture was black. No swapchain-image or physical-display pixel readback was established. |
| Moving CFR video | H.264, 1280 × 720, 24/1 fps, 192 frames, 8 seconds. Independent GStreamer requests at 0, 1000 and 2000 ms returned non-synthetic, distinct hashes with PTS 0, 958.333 and 1958.333 ms. Native sequences 9 and 11 at timeline 23.855 and 26.895 seconds had distinct nonblack GPU hashes. | The requested seek times and returned PTS differ by approximately one frame. The native trace did not capture a matching per-source decoder event for these video frames. Physical display remains unverified. |

The native trace also recorded a presented texture with zero nonblack pixels at timeline 29.375 seconds, at the end of the test sequence. A successful presentation alone does not imply nonblack content. The desktop scrub diagnostics reported a DecodeError at source time 3440 ms during the moving-video run. The independent GStreamer probe returned frames at the tested times, which did not include 3440 ms. The available trace does not establish whether that scrub failure was a failed seek or a decode failure after seeking.

## Evidence and limits

## Follow-up

The user confirmed that the physical desktop was also black during the test. Physical presentation therefore failed in that observed run. The native child now explicitly requests the top sibling position when shown. The desktop shell builds with this change, but physical presentation after the change remains unverified.

The decoder probe reproduced `Failed to seek` when the first request was nonzero on the moving test clip. Starting at zero and then seeking to the reported static-video timestamps returned frames. Two attempts to change the initial seek lifecycle did not resolve the failure and were reverted. The seek and playback defects remain open.

- [Native pattern trace](BLACK_FRAME_PATTERN_TRACE.jsonl)
- [Media presentation trace](BLACK_FRAME_MEDIA_TRACE.jsonl)
- Frame records include generation, revision, timeline frame and time, presentation sequence, GPU format and dimensions, GPU readback hash and nonblack count. The source-set fingerprint identifies the snapshot's set of sources, not the active source of each frame. Paused provider events include a source fingerprint, requested source time, status and available PTS. Generation and revision permit joining these records where present.
- GPU summaries read the source texture after the presentation call. They do not inspect the swapchain image, prove physical display, or independently trace every upload operation. The sampled GPU readback stalls the queue, so this run cannot qualify performance.
- The standalone decoder probe exercises the real image and GStreamer providers independently. It establishes decoder behavior for the tested inputs and times, including PTS and payload hashes. It cannot establish that a particular decoder result was uploaded to a particular presented texture.
- A capture that omits a native child surface and a physically black surface remain distinguishable only with direct physical observation or suitable independent display evidence. Neither was established here.
- No changes were made to the overlay renderer's geometry or to the RGB16/FP16 pipeline. Interactive overlays, guide alignment against visible footage, DPI and resize qualification remain open.

## Reproduction

The shell's opt-in diagnostic modes require the temporary marker `octavius-preview-ownership-trace.enable` in the process temporary directory. With the marker present, set `OCTAVIUS_PREVIEW_TEST_PATTERN=1` to hold the native bars on the existing swapchain. For normal media tests set it to 0 and set `OCTAVIUS_PREVIEW_QUALIFY=1`. Traces are written to the temporary directory as `octavius-preview-ownership-<pid>.jsonl`. Qualification readback is bounded to 24 distinct frame records per process. These modes are disabled by default.

Run the decoder probe from `rust/export` with `cargo run -p ner-decoder --example preview_qualification -- <media-path>`. The workspace GStreamer runner configures the runtime. The moving clip was generated with FFmpeg's `testsrc2=size=1280x720:rate=24:duration=8`, libx264, yuv420p and a 24-frame GOP.

The desktop test used a separate WebView profile and a test project. Direct desktop inspection used native window capture. The visible capture remained black. The native pattern instance can be inspected on the physical desktop to determine whether eight vertical bars actually appear.
