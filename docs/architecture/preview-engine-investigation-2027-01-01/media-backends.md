# Media backend inventory

## What to retain and what to replace

| Capability | Source path and observed behavior | Decision |
| --- | --- | --- |
| Program video preview | [provider slots](../../../apps/desktop/src-tauri/src/media_providers/slots.rs), [GStreamer provider](../../../rust/export/crates/decoder/src/gstreamer_provider.rs) | Keep GStreamer. The provider checks required elements. Decoder policy can demote hardware decoders to software, so hardware acceleration is not guaranteed. Record the actual decoder and negotiated formats. |
| Export video decode | [asset store](../../../rust/export/crates/decoder/src/asset_store.rs), [streaming process](../../../rust/export/crates/decoder/src/streaming/process.rs) | The inspected export path opens a streaming FFmpeg-backed provider. It keeps a decode child for sequential reads and can restart on seeks. Preserve this until a replacement passes seek and frame parity tests. Avoid per-frame process spawning. |
| Export encode and mux | [muxer](../../../rust/export/crates/muxer/src/lib.rs), [encoder capabilities](../../../rust/export/crates/muxer/src/capabilities.rs), [export pipeline](../../../rust/export/crates/runtime/src/pipeline.rs) | FFmpeg provides encoding/muxing and encoder probing. Introduce or retain a narrow encoder/mux interface. Test a GStreamer implementation against required containers, codecs, timestamps, color and audio before switching. Keep an explicit capability fallback. |
| Audio decode | [audio crate](../../../rust/export/crates/audio/src/lib.rs), [native audio session](../../../rust/engine/crates/octavius-playback/src/audio_session.rs) | The audio crate includes Symphonia and FFmpeg fallback paths. Establish format coverage and exact range/seek behavior before retiring fallback. The native audio session owns preparation and device timing. |
| Import, probe, proxy and captions | [media commands](../../../apps/desktop/src-tauri/src/commands/media.rs), [proxy implementation](../../../apps/desktop/src-tauri/src/proxy.rs), [caption commands](../../../apps/desktop/src-tauri/src/commands/captions.rs) | Probe/transcode and audio extraction still use FFmpeg or ffprobe in these areas. Separate metadata probing, extraction and proxy generation contracts. Replace individually after fixture tests. Run background jobs with cancellation and bounded concurrency. |
| Packaging | [Tauri configuration](../../../apps/desktop/src-tauri/tauri.conf.json) | Bundling includes media runtimes. Retain dependencies needed by shipping paths. Verify installed builds and plugin discovery on a clean machine before removing binaries. |

## What “Rust-owned” means

Rust owns scheduling, policy, project semantics and the interfaces to codecs, GPU APIs and audio devices. Mature native libraries can implement codecs and device access. A pure-Rust codec rewrite is outside the required boundary and would need separate justification.

GStreamer can load plugins backed by FFmpeg/libav. Replacing an FFmpeg subprocess with a GStreamer pipeline does not by itself establish that the deployed application is FFmpeg-free. Inventory the actual plugins and dependencies in the packaged build. Record licenses and distribution obligations separately.

## Recommended adapter contracts

* Decoder opens a media asset and returns metadata, timestamped frames, format and explicit capability/error information. Bound outstanding frames and memory. Support cancellation and seek generation IDs.
* Audio reader returns timestamped PCM windows with sample rate, channel layout and generation. Mixer owns gain, effects and alignment. Device callback must not block on decoding, IPC or disk.
* Encoder/muxer accepts timestamped video and audio, reports backpressure, finalizes atomically and cleans partial output on cancellation.
* Probe/proxy jobs return progress and stable asset references. Proxy selection remains a native policy using project identity and quality settings.

These are proposed boundaries. Reuse existing interfaces where they already provide these guarantees.

## Decision gates

1. Capture the installed runtime's selected decoder, memory format, encoder and plugin versions for each fixture.
2. Compare timestamps, frame selection, pixel color and audio sample counts against the current path.
3. Test long-GOP seeks, variable frame rate, rotated media, 10-bit footage, missing codecs and cancellation.
4. Compare startup latency, CPU time, peak memory and throughput under simultaneous playback and export.
5. Remove a dependency only when no supported production path requires it and packaged acceptance passes. Keep a documented fallback or an actionable unsupported-format error.
