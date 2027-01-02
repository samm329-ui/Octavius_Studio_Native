# Dependency and removal matrix

| Dependency or path | Current use | Live policy and replacement |
| --- | --- | --- |
| GStreamer | Program video providers, appsink decoding and staging | Retain. Add qualified audio reader/output adapter and explicit plugin policy. |
| gst-libav / libav DLLs | Staged runtime contains `gstlibav.dll`, `avcodec-61.dll`, `avformat-61.dll`, `avutil-59.dll` and `avfilter-10.dll`. `avdec_aac` was discoverable. | Remove from live plugin distribution and block discovery from system paths. Audit transitive DLL imports for every allowed plugin. Rank demotion alone does not remove dependency. |
| Symphonia | `ner-audio` range and full-file readers, with codec and origin qualification | Replace live reads with GStreamer after exact sample/stream tests. Keep offline use where required. |
| FFmpeg subprocess | `decode_audio_range_selected` uses FFmpeg for AAC priming and fallback; native media import/extraction and proxy paths also call it | Replace interactive decode and background media operations with qualified GStreamer jobs. Do not silently fall back in live mode. |
| FFmpeg / ffprobe utilities | Probe, thumbnails, extraction, proxy and other source tooling | Classify each caller. Move live/background user-facing jobs to bounded GStreamer adapters. Keep export and developer fixture generation separate. |
| CPAL and vendored WASAPI backend | `AudioSession` owns the device stream and callback | Preserve during qualification. Replace only output attachment with GStreamer WASAPI sink after clock, device and latency parity. Remove live dependency only when rollback is retired. |
| Browser media APIs | Source monitor upload, media extraction fallback, audition and rotoscope paths | Audit per caller. Remove native-mode processing fallbacks after native parity. UI drawing and interaction can remain. Browser-only development paths must be explicitly separated. |
| Vendor SDKs | Specialized formats in `media_providers/vendor_formats.rs` | Inventory separately. Determine whether required for supported live formats and decide explicit capability policy. Do not claim universal GStreamer coverage. |
| Offline FFmpeg | Streaming video decode, encoding, mux and export probes | Preserve unchanged. Export binaries may remain installed while live runtime has no access to libav plugins. |

The [line inventory](dependency-inventory.tsv) records lexical matches and a preliminary routing category. A match in a test, comment, shared module or manifest does not establish a live call. Follow the call chain before removing anything. Shared audio code serves both preview and export, so replacing it globally would violate the export restriction.

## Packaging boundary

The [release script](../../../packaging/scripts/build-release.ps1) stages a broad GStreamer runtime. The [runtime setup](../../../apps/desktop/src-tauri/src/gstreamer_runtime.rs) sets `GST_PLUGIN_PATH` and scanner path, but the inspected `apply_env` does not set an exclusive system plugin path. A staged libav plugin and ambient system discovery both require attention. The [Tauri bundle configuration](../../../apps/desktop/src-tauri/tauri.conf.json) includes plugin DLL globs.

## Frontend and job boundaries

* [Native audio transport](../../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts) sends session commands over IPC. Keep it as a control and telemetry adapter.
* [Media extraction](../../../apps/editor-ui/src/features/editor/utils/media-extraction.ts) and the [upload store](../../../apps/editor-ui/src/store/upload-store.ts) include browser decoding fallbacks. Replace desktop fallbacks with qualified native jobs and explicit errors.
* [Source monitor canvas](../../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx) receives separate frame data for browser presentation. Decide whether the live policy also requires a native source monitor surface.
* [Audio Lab](../../../apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabPanel.tsx) contains browser audition and analyser code. Qualify native audition and meter output before removing desktop processing.
* [Media commands](../../../apps/desktop/src-tauri/src/commands/media.rs), [proxy implementation](../../../apps/desktop/src-tauri/src/proxy.rs) and [caption commands](../../../apps/desktop/src-tauri/src/commands/captions.rs) include FFmpeg or ffprobe operations. Separate these user-facing jobs from the frozen export runtime.
* [Preview render service](../../../apps/desktop/src-tauri/src/preview_render/service.rs) resolves FFmpeg and ffprobe during construction and passes them to the service. The desktop [startup path](../../../apps/desktop/src-tauri/src/app.rs) constructs this service when a cache root exists. Migrate its bake operations independently of the program video provider.
* [Channel waveform analysis](../../../rust/export/crates/audio/src/analysis/channel_waveform.rs) includes an explicit FFmpeg-only decode attempt for a qualified case and Auto fallback. [Waveform storage](../../../apps/desktop/src-tauri/src/commands/waveform_store.rs) calls this analysis. Replace the live analysis decoder while preserving channel mapping and sample alignment.
* [Audio Lab](../../../apps/desktop/src-tauri/src/commands/audio_lab.rs) calls the shared range decoder with Auto policy. [Clipping commands](../../../apps/desktop/src-tauri/src/commands/clipping.rs) also resolve FFmpeg. Treat these as separate job migrations and qualify their outputs.

Create a minimal live runtime with an explicit plugin allowlist, private registry and controlled system search paths. Audit physical DLL dependencies as well as registered factories. Export FFmpeg must be located through a separate export adapter and must not be available to live plugin discovery. Verify a clean installed build with no developer GStreamer on PATH.
