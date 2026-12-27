# Audio playback and waveform investigation

## Scope

The local candidate is the 1,630.754-second, 415,651,198-byte H.264/AAC file in Downloads. Its size and duration match the description. The identity of the user's source and affected project has not been confirmed. Tests read this candidate and a newly created temporary PCM extraction. No physical audio device or interactive desktop session was exercised.

## Playback finding

The session-health notice displays the native buffering flag. The desktop clock calls `follow_audio_session_readiness` with the video position. An unready overlapping clip window parks the session and sets the flag. The clock holds video for up to 3,000 ms, then can advance video. The existing preparation worker selects pending windows near its effective priority. A paused session previously retained its old priority when the clock requested a different destination.

The controlled baseline rendered 4,800 frames, then moved the requested destination to 60 seconds. After 3,007 ms the destination remained unready, priority was frame zero, and no windows had failed. An explicit seek moved priority to frame 2,880,000 and readiness followed in 122 ms. The queue held 4,096 frames and the simulated underrun count was zero. The failed assertion and recovery are in `cached-held.log`.

This establishes a stale-priority failure in the hold path. It does not establish that the user's prolonged initial playback followed this transition. The controlled continuous test did not reproduce spontaneous buffering. No evidence identifies a Windows device fault.

The transport now requests the live destination from the existing worker while held. This updates priority without rebuilding the render plan every tick. After retargeting, the same forced destination became ready in 122 ms. The opt-in `OCTAVIUS_AUDIO_DIAGNOSTICS` flag logs worker session identity, generation, clip, window, source range, output frame counts, errors and elapsed time. Logging stays outside the device callback. `diagnostics-held.log` contains a captured run.

## Waveform findings

The split reducer preserves source identity and partitions trim through `sourceTimeForDisplay`. The native service analyzes source ranges into per-channel extrema and energy buckets. The old timeline reduced those buckets to absolute peaks and drew a synthetic sine cycle per display sample. That rendering itself produced a repetitive shape regardless of the source signal.

The candidate MP4 also contains a timestamp discontinuity. Its first AAC packet starts at frame zero and spans 2,788 frames while its decoded output contains 1,024 frames. The next packet begins at frame 2,788. Concatenating the decoded packets removed 1,764 frames of source time. At 44.1 kHz this is 40 ms. The original whole-versus-seek comparison found a best lag of -1,764 frames in both decoders, with zero-lag correlation near 0.057. The original split analysis differed in 3,360 channel buckets above 0.0001.

The shared decoder now preserves timestamp gaps and trims overlaps. FFmpeg uses the same timestamp filter for range decoding, sequential decoding and new desktop extractions. Both backends then achieved zero-lag correlation of 1.0 on the tested range. The in-process AAC split comparison still differed in 51 channel buckets, concentrated between 18.22 and 20.48 seconds, with maximum peak difference 0.0317 and maximum RMS difference 0.000147. Symphonia's AAC implementation uses stateful pseudorandom perceptual noise substitution. This is consistent with seek-dependent differences, though the exact bitstream feature was not independently confirmed.

FFmpeg produced identical continuous and seeked PCM for the candidate. AAC waveform analysis therefore uses the existing FFmpeg range backend when available. Other formats retain the in-process-first path. An unavailable FFmpeg backend falls back with a warning. The final direct-MP4 comparison matched all 3,000 stereo buckets exactly. `diagnose.log` records the residual before the AAC policy change and `qualification.log` records the final comparison.

Desktop extraction writes 48 kHz stereo PCM WAV. Existing WAV assets have no packet timestamps and remain untouched. A newly extracted WAV also matched its own split and unsplit buckets exactly. The original MP4 discrepancy cannot be attributed to an already-extracted WAV without the affected project.

The timeline now draws measured signed extrema and leaves pending tiles empty. Stereo lanes appear separately when there is sufficient height. The browser fallback computes extrema from PCM. Completed native envelopes remain owned by the native cache, which validates source identity, size and modification time. The UI only coalesces in-flight requests. Waveform analysis and disk-cache versions were advanced to avoid reusing old results.

## Files and ownership

| Area | Files and symbols |
| --- | --- |
| Warning and clock | `apps/editor-ui/src/features/editor/panels/session-health-notice.tsx`, `apps/desktop/src-tauri/src/playback_clock.rs` |
| Transport hold | `apps/desktop/src-tauri/src/state/transport.rs`, `arm_audio_session_if_ready`, `follow_audio_session_readiness` |
| Session and worker | `rust/engine/crates/octavius-playback/src/audio_session.rs`, `effective_priority_frame`, `enqueue_prep_candidates`, `prep_window_job`, `request_preparation_at_ms`, `prepare_audio_window` |
| Timestamp contract | `rust/export/crates/decoder/src/audio_provider.rs`, `append_timed_audio_packet`, `audio_timestamp_tolerance`, `AUDIO_TIMESTAMP_FILTER` |
| Mixer and export | `rust/export/crates/audio/src/lib.rs`, `decode_audio_range_symphonia`, `decode_audio_range_ffmpeg_selected`, `SourceReader` |
| Analysis and cache | `rust/export/crates/audio/src/analysis/channel_waveform.rs`, `aac_waveform_stream`, `decode_range_to_channel_waveform`, `rust/export/crates/audio/src/analysis/mod.rs`, `apps/desktop/src-tauri/src/commands/waveform_store.rs` |
| Extraction | `apps/desktop/src-tauri/src/commands/media.rs`, `octavius_extract_audio` |
| Presentation | `apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx`, `waveform-envelope.ts`, `sampleWaveformEnvelopes`, `pcmWaveformTile` |

## Qualification

- Eight opt-in Rust probes passed in `qualification.log`. They cover source-range alignment, waveform comparison, extracted WAV, forced hold recovery, continuous transport, concurrent waveform analysis, split export and seek/pause.
- The 16-second simulated output produced 1,480 audible blocks, crossed multiple preparation windows and recorded zero holds and underrun frames. Audio reached 15.872 s and the simulated video clock reached 15.862 s. These are headless observations.
- Concurrent analysis completed ten windows while simulated playback produced 98 audible blocks with zero underruns. Installation took 135 ms in that run. AAC waveform analysis uses FFmpeg subprocesses, so direct compressed-source analysis costs more than the original in-process path.
- Split streaming export matched the unsplit output outside the excluded 4,096-sample boundary region. Both produced 2,880,000 samples. The boundary region was not qualified by this comparison.
- Existing rapid-seek, pause/seek/resume, video plan, video clock and small raster export tests passed. See the corresponding direct test logs. These tests used the compiled Rust test executable.
- The packet gap/overlap unit test passed when compiled from its source against the built decoder library. The first direct link attempt failed because the GStreamer library path was missing. The corrected invocation and output are in `packet-harness-2.json` and `packet-harness-2.log`.
- Seven frontend waveform tests passed. The standalone waveform-envelope TypeScript check passed. Full application typechecking was stopped under memory pressure.
- A separate Cargo unit-test build was stopped to reduce contention with an independently running text-quality build. The successful integration probes and direct tests above used the compiled playback executable. The Tauri shell was not built.

## Remaining verification

The physical Windows callback, actual video presentation latency, application restart, and the user's project and source still need an interactive run. The headless callback timing fields do not measure device timing. The original forced hold and the real user's initial buffering may have different triggers. Capture the opt-in worker diagnostics with the affected project to determine the first stage that stops progressing.

The initial continuous probe requested 4,800 frames from a 4,096-frame ring and artificially caused underruns. `fixed-single.log` retains that failed run. The corrected probe uses 512-frame callbacks with a priming wait. Earlier interrupted builds and the intermediate failed waveform comparison are also retained.

Existing caption and text files were never edited by this work. The 16 pre-existing modified files retained their hashes. Four protected files differed from the initial snapshot at the final check and were left untouched. See `preservation-check.txt`. No existing project media was rewritten.