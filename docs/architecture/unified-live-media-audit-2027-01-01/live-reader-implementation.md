# Live audio reader implementation

The opt-in GStreamer source reader in `ner-decoder` feeds the existing native AudioSession through a live-only adapter. Native DSP, the bounded PCM ring, CPAL device output, clock ownership and offline export remain unchanged.

## Development opt-in

Set `OCTAVIUS_LIVE_AUDIO_READER=gstreamer` before launching the process. The setting is read once. The legacy reader remains the default. The experimental path bypasses whole-clip reuse to avoid mixing backends.

The reader uses bounded appsink buffering, source timestamps, cancellation checks and a plugin-family allowlist. It has no internal FFmpeg or Symphonia fallback. ADTS is parsed into raw AAC before decoding. For multiple streams, container stream discovery maps the requested audio ordinal to a stream ID. Selection fails if the required identity cannot be established. The current implementation can also decode unselected streams during discovery/selection, so multistream resource usage requires further profiling.

Channel masks are checked against the layouts representable by the current count-based native downmixer. Unsupported layouts fail explicitly. Mono and stereo may omit a mask. Multichannel side/back layout coverage still needs broader real-media testing.

The allowlist controls autoplugging. It does not prove that a packaged plugin has no dynamically loaded or transitive libav dependencies. Package-level isolation remains unverified.

## Qualification

Run the `gstreamer_audio::tests` suite in `ner-decoder` with the GStreamer runtime available. The ignored fixture tests use FFmpeg to generate media and reference PCM. Set `OCTAVIUS_TEST_FFMPEG` to its executable path and include ignored tests. See [second qualification](second-qualification.md) for current results and open gates. The [extended qualification](extended-reader-qualification.md) preserves the earlier baseline.

Physical GStreamer output and shared-clock integration remain separate migration stages.
