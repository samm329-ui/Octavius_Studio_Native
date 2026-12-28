# Desktop audio and waveform follow-up

## Changes

- Native audio session installation now checks the live transport even when an idle prewarm initiated creation. Previously, a prewarm started after Play could install a paused, non-buffering session. The clock only resumes sessions marked buffering. The next structural edit could trigger a replacement session and mask this race.
- The audio driver fences pending creation by project lifetime and audio revision, retries superseded creation, and retries transient Play failures a bounded number of times. A seek following the native transport no longer cancels the pending Play.
- Waveform requests now cover the visible timeline and overscan. Tiles use a source-time grid and a zoom-derived resolution, and whole-source precomputation no longer starts on every clip mount. Tile requests yield between chunks during playback. Browser PCM aggregation yields periodically to the event loop and stops when cancelled.

## Evidence and limits

The session-install race and eager whole-source analysis are present in the source. The earlier report contains headless measurements and explicitly excludes physical desktop qualification. These findings explain plausible mechanisms for the reported behavior, but do not establish which occurred in the user's running build. The precise cause of the 2–4 second freeze and the repetitive segment remains unconfirmed. The running executable, its embedded renderer, actual output samples and on-screen waveform were not inspected in this follow-up.

No desktop launch, build, or tests were performed for this follow-up. The existing project media and caption/text files were left untouched. The changed source must be included in a new desktop build before it can affect the application.

## Integrated follow-up, 2026-12-28

Branch production-readiness, HEAD eae75f6bd6b4ce48b8ba08a729d9d04bffd2da81. Existing changes were preserved.

A candidate saved project in Downloads, xyztest.octavius, references the screenshot video and a separate extracted 48 kHz stereo PCM WAV. It is an edited snapshot and has not been established as the exact pre-cut reproduction. It contains four audio clips on one audio track and four video clips. The first audio clip starts at timeline 0.040 s, reads WAV source 18.240 s, and has 100% clip volume. Its first one-second window measured -16.71 dBFS RMS. The first audio clip ends at 16.123 s and the next starts at 30.200 s. This candidate does not demonstrate multiple simultaneous audio tracks.

The buffering notice reads the native session buffering flag. state/transport.rs parks an unready session and requests the current destination. playback_clock.rs holds the video playhead for up to 3,000 ms before allowing it to advance. An older forced-hold regression showed stale preparation priority, with a 3,007 ms failure and 122 ms recovery after a seek. The current source retargets preparation while held and adopts the live transport when installing a session. The original spontaneous silence has not been captured at the device, so its specific cause remains unproven.

The previous timeline waveform renderer drew a synthetic sine shape from absolute peaks. Current audio-waveform.tsx draws measured signed extrema and leaves missing tiles empty. Native desktop waveform tiles use the selected stream in the cache key. Optional spectrogram analysis still uses WebAudio and TypeScript FFT. This is separate from the native playback session.

Current source changes also preserve selected audio stream ordinals in playback and export, skip ineligible clips during preparation, use bounded AAC seek preroll, and keep native playback enabled when web preview URLs exist. Preview changes retain the last valid frame and coalesce same-position drag requests. Text and actual presentation remain unqualified.

Focused UI tests, selected-stream and multitrack Rust tests, TypeScript checking and desktop Rust checking passed. The new playback-session regression was compile-checked only; its full test build was stopped. No integrated loopback or display capture was performed for the candidate project. No conclusion has been reached about the first incorrect device boundary or the cause of video frame loss.

### Baseline dirty-file hashes before this documentation update

```
D2483600B1815D19F33692FDEE7237DB3EE6820323B0E8AA3E473B9EFA9F1A43  apps/desktop/src-tauri/src/commands/audio.rs
8F391F6334D18908DB7281DA4EE87CC89F601C733D1CB7BDB60B52900364DF63  apps/desktop/src-tauri/src/commands/waveform_store.rs
F5421A83F74D7D3A92FAB4623D7F2470C853ECA335740D647B8835FD341C3574  apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts
803F1BD85B50B839B800C6649C217B03A8500A8B5D5A744FFF2B9B12C23B3D97  apps/editor-ui/src/features/editor/drag/pointer-media-drag.ts
56C82FA90CCB21EEB64B7E9418D1B447EB259E159EDA76A292EAD9B4B82BCE55  apps/editor-ui/src/features/editor/panels/source-monitor/source-edit.ts
295AE9083E423301847965084CB4B3CAE28A31EFF70461B8DA4F047793142599  apps/editor-ui/src/features/editor/player/effect-drag.ts
5169BE91E60CF00085725250564EF451FC6D6BE67AD8FCFECD78AD9D52B3498A  apps/editor-ui/src/features/editor/player/native-audio-driver.ts
896FCE1077041C90FF99894A8522D34FFB67B671D5E8B2C50995379750F5A924  apps/editor-ui/src/features/editor/player/native-preview-scrub.ts
2CC86B66D9765063B14C7CAE910969F7575861F7DFB0B6B9F4F0EA25E071A72B  apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx
CA3AD428D27C551EEEEE231D8129BCBAEE1A816E720C97E1E6B7398F41175D38  apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx
C56E8C39E2BDD3B56FB98E5D4FA104ACA642EB286737231E2AEB8661431D1828  apps/editor-ui/tests/native-audio-authority-contract.test.ts
3FB292D72F6D9A53329584C1E181BC75DF1CD0E2F87B90B81B7AB4C142A04C02  apps/editor-ui/tests/native-audio-stale-play.test.ts
D8AC520BAC5CCD5D5029D416B8707235FFBBC2122EA7EBFB37D944E5A8EAA8CA  apps/editor-ui/tests/native-audio-structure-invalidation.test.ts
05812E5D152647124D4393C078030ED5F54FCDC3963DD20AAE8177700ABA2B27  apps/editor-ui/tests/native-audio-waveform-peaks-contract.test.ts
3CF4F4355486CED1FD7CDBB73CF9E44EEDCBFBA6B17CCD9A19DDAE292AA0DB78  apps/editor-ui/tests/native-execution-proof.test.ts
ADD662844D90E8DC9E66C2FCCF25EACAA010EB7BD0657F07320066BC32EE35C3  apps/editor-ui/tests/native-preview-drag-regression.test.ts
D403ECC86C5C3D769E0A35F953191B55E6E9743673AB841A03A998043106A84F  rust/engine/crates/octavius-playback/src/audio_session.rs
026F1733409A6655EAAA38ADAB41880D45C0969D715D8FE59654814ACB087AFF  rust/export/crates/audio/src/analysis/channel_waveform.rs
ECD62343EAEDFE00F9506FF20EFEF72D611CBA89FD9188A77E11DD8A3104EAF6  rust/export/crates/audio/src/lib.rs
F838DD8C53521877384BDFC2EA67FACB13019434008FDD1DF72A0BB341789DE6  rust/export/crates/decoder/src/audio_provider.rs
```
