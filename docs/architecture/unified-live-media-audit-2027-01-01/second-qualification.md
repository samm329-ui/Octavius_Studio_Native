# Second live audio reader qualification

## Decision

Keep the legacy reader as the production default. Continue qualifying the opt-in GStreamer source reader. Keep CPAL output, native DSP, shared-clock ownership and offline FFmpeg export unchanged. The results do not establish a desktop playback improvement.

## Compatibility

- ADTS AAC now passes the generated 32 kHz fixture at four ranges using the approved decoder path. Generated 44.1 kHz mono and 48 kHz stereo M4A also passed four ranges each. See [parity results](evidence/generated-aac-parity-v2.jsonl).
- Multistream discovery maps the audio ordinal to a GStreamer stream ID. Generated two-track AAC/MP4 and FLAC/Matroska tests compare distinct tracks against the reference and exercise default, explicit and invalid ordinals. Discovery and decoding can still initialize unselected streams.
- Channel masks are validated against the native downmixer's supported layouts. The 5.1 back-channel ordering was checked against reference PCM. Side-channel masks have unit coverage, with broader real-media coverage still needed.
- Ten focused decoder tests passed, including active cancellation, concurrent seeks and denied-parser handling. The [test log](evidence/decoder-focused-tests.log) contains a GStreamer graph-loop warning. Three further suite runs passed, one with the warning. Five isolated multistream runs passed, one with the warning. Its cause remains unconfirmed. The fixture suite is generated and cannot establish compatibility with all production encoders.
- The comparison tool checks format, sample count, zero-offset RMS, peak error and per-channel RMS. It reports boundary lag within a ±8-frame search. Default lossy limits are 0.003 RMS and 0.05 peak. The optional lossless limits are 0.00004 for both. These are qualification thresholds, and should be reviewed against production material.

## Session reliability

The [headless stress example](../../../rust/engine/crates/octavius-playback/examples/live_window_stress.rs) exercises native session preparation with a 60-second stereo WAV, distant seeks, repeated seeks and volume edits. It does not open a physical audio device. Diagnostic events record publication, rejection and adoption.

| Run | Completed seeks | Median readiness | P95 readiness | Maximum |
| --- | ---: | ---: | ---: | ---: |
| [One clip, repeat](evidence/window-stress-1-repeat.jsonl) | 100 | 16.2 ms | 520.2 ms | 658.1 ms |
| [Four clips, repeat](evidence/window-stress-4-repeat.jsonl) | 100 | 16.5 ms | 541.3 ms | 651.0 ms |

The harness deliberately replaces some requests after 2 ms and waits for the final target. Its readiness timer starts before that replacement and edit. The P95 includes those operations. The repeat traces have zero observed adopted-generation mismatches. The [one-clip initial run](evidence/window-stress-1-diagnostics.log) aborted after 42 seeks with a 1,056,000-byte allocation failure. System virtual memory was low during the concurrent build. This is consistent with memory pressure, but the precise cause is unproven. The [four-clip initial run](evidence/window-stress-4.jsonl) completed. Preserve the failure as an open reliability concern.

Window budget enforcement protects current, next, anchor and handoff windows, and can exceed its nominal budget when all retained windows are protected. The four-clip repeat reached 103,680,000 retained bytes against a 100,663,296-byte target. This counter excludes decoder allocations and other process memory. See the [one-clip trace](evidence/window-stress-1-repeat-diagnostics.log) and [four-clip trace](evidence/window-stress-4-repeat-diagnostics.log).

The release headless session runs below use the same WAV and 100-seek workload for both readers. Each row is one run. Private memory is the peak sampled process-tree total, including fixture creation and diagnostics. The harness intentionally replaces some seeks after 2 ms, so P95 includes the 500 ms target offset and is not a pure decode latency measure.

| Clips | Reader | Median ready ms | P95 ready ms | Peak private MiB |
| ---: | --- | ---: | ---: | ---: |
| 1 | [Legacy](evidence/window-release-legacy-1.jsonl) | 10.9 | 533.9 | 30.6 |
| 1 | [GStreamer](evidence/window-release-gstreamer-1.jsonl) | 15.9 | 543.4 | 39.4 |
| 4 | [Legacy](evidence/window-release-legacy-4.jsonl) | 15.8 | 538.1 | 114.2 |
| 4 | [GStreamer](evidence/window-release-gstreamer-4.jsonl) | 15.9 | 540.2 | 106.0 |

All four runs completed without readiness timeouts or observed adoption-generation mismatches. See the corresponding `-tree.jsonl` and `-diagnostics.log` files for samples and ownership events. These tests exercise native session preparation without the desktop renderer or audio device. Four clips share a source and the session may serialize preparation. They do not establish simultaneous decoder throughput or real playback quality.

## Performance and memory

The [release comparisons](evidence/reader-release-tree.jsonl) use three fresh processes per backend and range on one 663-second mono AAC file. CPU includes child processes through a Windows Job Object. Memory is the median peak sampled process-tree private memory at 20 ms intervals. Wall time covers the decode call.

| Range | Reader | Wall ms | CPU ms | Private MiB |
| --- | --- | ---: | ---: | ---: |
| 1 s | Legacy | 1076 | 1969 | 28.0 |
| 1 s | GStreamer | 940 | 1641 | 134.0 |
| 120 s | Legacy | 2337 | 2750 | 52.7 |
| 120 s | GStreamer | 1190 | 2438 | 133.8 |
| Full 663 s | Legacy | 7987 | 4531 | 252.3 |
| Full 663 s | GStreamer | 2187 | 4438 | 235.2 |

All three release comparisons passed waveform parity. The [lossless WAV comparison](evidence/reader-release-lossless.jsonl) passed with RMS error 0.0000027 and peak error 0.0000038. The [release stage profile](evidence/reader-release-stage-profile.jsonl) measured 62 ms initialization and 866 ms first preroll, followed by approximately 5 ms prerolls in the same process. These warm calls do not represent a fresh process.

GStreamer reduced isolated decode wall time on this file, with substantially higher private memory for short requests. Summed RSS can double-count shared pages, and polling can miss short-lived processes. The [earlier development-build samples](evidence/reader-tree-memory.jsonl) overlapped compilation and remain historical evidence. These isolated calls do not establish real playback latency or a general CPU improvement. Release multi-clip and full application comparisons remain qualification gates.

## Runtime and remaining work

The [SDK import audit](evidence/gstreamer-audio-pe-imports.json) inspected 43 reachable DLLs for 16 installed plugin families with no forbidden or unresolved imports. A loaded-module snapshot covers one AAC path. Neither proves isolation of the packaged application or all dynamic codec paths.

1. Expand real AAC and multichannel corpus coverage, including side-channel layouts and malformed sources.
2. Investigate allocation failure under constrained memory and repeat seek/edit stress under controlled pressure. Verify cache reuse and long-duration reconstruction with realistic projects.
3. Investigate the intermittent GStreamer graph warning. Repeat release multi-clip comparisons across representative compressed sources and simultaneous decoding.
4. Audit packaged DLLs and loaded modules across codecs. Verify decoder and device availability on target machines.
5. Measure desktop playback with the same project for both readers, including preparation latency, cache behavior, underruns, output latency and A/V drift. Keep the legacy default until these gates pass.

## Reproduction

```powershell
$env:OCTAVIUS_TEST_FFMPEG = (Get-Command ffmpeg).Source
cargo test --offline --locked --manifest-path rust/export/Cargo.toml -p ner-decoder --lib gstreamer_audio::tests -- --include-ignored --nocapture
cargo build --release --offline --locked --manifest-path rust/export/Cargo.toml -p ner-audio --example live_reader_qualify
cargo build --offline --locked --manifest-path rust/engine/Cargo.toml -p octavius-playback --example live_window_stress
$env:OCTAVIUS_LIVE_AUDIO_READER = 'gstreamer'
$env:OCTAVIUS_AUDIO_DIAGNOSTICS = '1'
# Run the built live_window_stress executable with arguments 100 1 or 100 4.
```

Use `tools/run_live_audio_qualification.py --help` for isolated comparisons, `tools/run_live_window_stress.py --help` for sampled headless session comparisons and `tools/measure_process_tree.py --help` for desktop process-tree sampling. `tools/qualify_desktop_playback.mjs` can observe an isolated desktop session through its CDP endpoint. Its optional `--control` starts and pauses playback and restores the playhead. Desktop execution of this helper remains unverified.
