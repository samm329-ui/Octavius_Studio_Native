# Audio and preview path investigation

## Source evidence

The screenshot's named MP4 was found in Downloads. FFprobe reported H.264 video and one stereo AAC stream at 44,100 Hz, lasting approximately 1,630.75 seconds. Its audio starts at zero.

FFmpeg decoded the first 45 seconds. The interval 0–1 seconds measured −18.6 dBFS RMS, the interval 5–6 seconds measured −22.6 dBFS RMS, and seconds 30–39 all contained nonzero audio. The source therefore does not explain the reported initial silence. A 0.4-second decode with two seconds of seek preroll matched the origin decode at 5.72, 30.123 and 40.123 seconds with zero measured sample RMS error.

These measurements establish source and decoder output for this file. They do not establish what the audio device played or what the monitor displayed.

## Boundary map

| Boundary | Current route and finding |
| --- | --- |
| Source and stream selection | Source Monitor stores the selected audio ordinal on each clip. Native playback, export and waveform analysis now use that ordinal. The screenshot's source has one audio stream. |
| Decode | Native Symphonia with FFmpeg fallback. AAC uses FFmpeg for qualified range decoding and streaming. AAC window seeks now use preroll. |
| Timeline waveform | Desktop requests native peak tiles by native path and stream. The web-only route still uses browser decoding. Native tiles are cached by stream as well as asset and window. |
| Spectrogram | The optional spectrogram still obtains PCM through the webview and computes FFTs in TypeScript. Its full-buffer memory cost and selected-stream handling remain open. |
| Live analysis | The live meter reads the native session mix tap. The asset-analysis command uses native decoding and measurement on a blocking worker. |
| Playback | Native session prepares eligible audio clips and mixes them into the device path. The driver no longer disables the entire native session because a clip retains a web URL. Non-audio and muted tracks no longer occupy preparation slots. |
| Presentation | Paused preview retains presented pixels without a waiting overlay after a frame has been displayed. Same-position drag refreshes can present intermediate frames and then request the latest revision. |

## Verification and remaining evidence

The multistream Rust regression exercises selected-stream decoding, waveform analysis and streamed mixing. Focused UI tests cover native audio routing, preview coalescing and source stream mapping. TypeScript and Rust checks cover the desktop bridge.

Physical device output, actual display presentation, sustained playback under load and the screenshot's precise project state remain unverified. Capture the same project revision, playhead, sample position and output format at each boundary before attributing any remaining lag or silence. The optional spectrogram and asset-analysis routes need separate long-file qualification.

## Reference material

- [FFmpeg seeking and stream selection](https://ffmpeg.org/ffmpeg.html)
- [CPAL output streams and callbacks](https://docs.rs/cpal/latest/cpal/)
- [GStreamer audiomixer synchronization](https://gstreamer.freedesktop.org/documentation/audiomixer/audiomixer.html)
