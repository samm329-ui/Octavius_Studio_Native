# Release runtime qualification

## Release startup fix

The release frontend displayed “This page couldn’t load.” WebView2 reported a WebAssembly compilation error for the embedded easing module under the production content security policy. The Tauri policy now allows `wasm-unsafe-eval` in `script-src`. It does not enable general JavaScript evaluation.

The fresh frontend and optimized native release build succeeded. A new isolated WebView2 profile displayed the editor after the fix with CSP enforced. The first native build attempt exited with Windows status `0xc0000409`. Retrying with `RUST_MIN_STACK=67108864` succeeded. The test build used a separate Tauri application identifier.

## Runtime observations

The release run used two video clips and one audio clip, a 960 × 540 preview configuration, and approximately 60 seconds of playback. The local source video is 320 pixels wide. This run does not represent a 4K stress test.

| Check | Observation |
| --- | --- |
| Visible shutdown | Idle debug window exited in 459 ms. Release window exited in 1,338 ms after the active playback run. A separate release diagnostic run exited in 2,592 ms. Native exit handlers were logged. |
| Audio device | Device status reached open and the device callback count advanced to 8,645. The sampled underrun and callback-over-budget counters stayed at zero. |
| Native preview | Surface status was active throughout the sampled playback. The presentation counter advanced from 0 to 1,716 during the sustained phase. |
| Seek | 30 sequential seek requests, each including transport and audio IPC, measured p50 10.5 ms, p95 33.7 ms and max 37.8 ms. These are request round trips. |
| Overlapping work | Bake and export were active during overlap. Both cancellation requests were accepted. The export was still Running at the later status check, so completion of cancellation was not established in this run. |
| Memory | The native sampler recorded 247 samples at a configured 500 ms interval. Peak process private bytes were approximately 1,198 MiB. |

The device's first-nonzero latency field was unavailable. Device callbacks and zero recorded underruns do not establish audible quality or prove that the intended signal reached the speakers.

Raw observations are in [RELEASE_RUNTIME_EVIDENCE_2026-12-31.zip](RELEASE_RUNTIME_EVIDENCE_2026-12-31.zip). The archive contains scenario samples, native resource samples and the close timing. It includes local test paths.

## Parity and remaining work

An initial preview readback succeeded at frame zero. Exporting at the readback's 203 × 360 dimensions failed in the encoder. An independent FFmpeg check confirmed that H.264 with yuv420p rejects the odd width. Subsequent attempts to obtain a current preview readback returned `NO_DELIVERED_FRAME`. No valid preview/export pixel comparison was completed.

- Repeat parity with supported even output dimensions and a confirmed current readback. Compare audio separately.
- Verify audible output or loopback capture and measure audio alignment.
- Repeat sustained playback and presentation checks with representative 4K multi-track projects and actual UI interactions.
- Measure cancellation completion and inject failures for preview baking, export, waveform analysis and Audio Lab. Verify release after each path.
- Validate export dimensions at the command boundary before encoding, using the selected codec and pixel format.

Release qualification remains open. The CSP startup fix and the observed shutdown and device-counter results are verified within the scope above.
