# GStreamer capability matrix

| Capability | Evidence | Status and required qualification |
| --- | --- | --- |
| Video decoding | `open_gstreamer_video`, `GStreamerVideoProvider` and decoder policy | Source-confirmed for program video. Hardware selection may be demoted by policy. Record actual selected elements, caps and memory type for each fixture. |
| Audio decoding | Staged `avdec_aac` was discovered from `gstlibav.dll` | Verified discovery only. This decoder violates the requested live dependency policy. Qualify non-libav decoders for AAC priming, PCM, MP3, FLAC and multistream containers. Unsupported formats need a clear error. |
| Audio output | Staged `wasapisink` and `wasapi2sink` factories were discovered | Verified discovery only. Neither has been proven equivalent to the current CPAL device lifecycle, selection or latency. Test default and selected devices, switching and unplug/reconnect. |
| Clock and sync | GStreamer clock, base time, buffer timestamps and segments | Official design supports synchronized sinks within a pipeline. Octavius's current per-source appsinks and native presenter are not automatically synchronized to a GStreamer audio sink. Establish one controller clock mapping and measure delay. |
| Seeking | GStreamer flushing seeks, segment events and preroll | Official mechanisms exist. Test accurate versus key-unit seeks, decoder priming, stale buffers and cancellation across independent source windows. |
| Rate and reverse | GStreamer segments can represent rate changes | Support depends on elements and media. Preserve Octavius timeline remapping; qualify reverse and non-unit rates with fixtures. Do not assume arbitrary reverse playback works. |
| Multiple streams | Decodebin/playbin stream selection; current audio uses explicit stream ordinals | Verify audio stream identity, channel layouts and multiple simultaneous clips. A single URI player does not represent the edit timeline. |
| Buffering | Current video provider has bounded windows; appsink offers bounded queues | Verified appsink factory discovery. Verify configured limits, queue pressure, timestamp selection and cancellation. Avoid unbounded appsink buffering. |
| Recovery | GStreamer bus reports errors and clock loss; state transitions can reselect a clock | Application recovery and device handling remain unverified. Preserve session identities, backoff and rollback. |
| Mixing and DSP | Staged `audiomixer` factory discovered | Native Octavius racks remain authoritative. GStreamer mixing does not establish parity for custom effects, automation, preroll or export. |
| Windows deployment | Staged GStreamer 1.28.9, WASAPI plugins and libav plugin | Verified on the inspected staging directory. Installed package, dependency closure and device behavior remain unverified. |

## Official references

* [Clocks and synchronization](https://gstreamer.freedesktop.org/documentation/application-development/advanced/clocks.html) describes clock selection, running time and latency.
* [Pipeline manipulation](https://gstreamer.freedesktop.org/documentation/application-development/advanced/pipeline-manipulation.html) describes appsink queues, seeks and bus handling.
* [Playback components](https://gstreamer.freedesktop.org/documentation/application-development/highlevel/playback-components.html) describes decoding and stream selection.
* [WASAPI sink](https://gstreamer.freedesktop.org/documentation/wasapi/wasapisink.html) and [WASAPI2 sink](https://gstreamer.freedesktop.org/documentation/wasapi2/wasapi2sink.html) describe Windows output elements.
* [FFmpeg plugin](https://gstreamer.freedesktop.org/documentation/libav/index.html) identifies libav decoders.
* [Windows deployment](https://gstreamer.freedesktop.org/documentation/deploying/windows.html) describes deployment options.

## Local verification

The staged `gst-inspect-1.0` reported version 1.28.9. With the staged plugin path, an isolated registry and system plugin search disabled, inspection returned exit 0 for `wasapisink`, `wasapi2sink`, `avdec_aac`, `decodebin`, `appsink` and `audiomixer`. The AAC factory resolved to the staged `gstlibav.dll`. This proves availability in the scanned directory, and does not prove selection by the running application.
