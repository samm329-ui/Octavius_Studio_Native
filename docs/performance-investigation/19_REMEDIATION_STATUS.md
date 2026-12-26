# Audio/Preview Remediation Status

Source of truth: `19_AUDIO_ARCHITECTURE_FORENSIC_AUDIT.md`.

This file records the current state of the Stage 0–4 remediation. It is not
a claim that the runtime/device baseline exists or that every exit gate is
met.

Latest verification pass:

- Editor TypeScript check (`pnpm typecheck`, equivalent to `tsc --noEmit`) passed
  after the waveform first-paint point was added.
- Frontend audio tests: 5 passed (structural invalidation and split-invariant
  waveform scale).
- `ner-audio`: 147 passed.
- `octavius-playback`: 299 passed, 2 ignored, 0 failed, run with
  `--test-threads=1`. The default parallel run hit a host allocation failure
  (8.3 MB) and reported one test failed; that test passed when rerun alone,
  and the complete serial run passed. This is recorded as a host memory
  limitation, not as a passing parallel run.
- Final-gate focused tests (added), debug build:
  - `audio_session_structural_delete_test`: 5 passed, 0 failed. Covers
    replacement-plan silence after a whole-clip delete, silence through a
    middle-clip deleted gap, split continuity across the active playhead,
    trim shortening, and effect add/remove/enable/disable replacement.
  - `audio_plan_classifier_separates_structure_from_continuous_updates`:
    1 passed, 0 failed. Now includes `RemoveEffect`, `ToggleEffect`,
    `SetTrackEffects`, `TrimClip` and `TrimClipEdge`.
  - Real-device WASAPI loopback probe: 1 passed, 0 failed, 48 kHz stereo
    default endpoint, captured 440.0 Hz at peak 0.549 (expected 440.0 Hz).
- A real UI first-playback/edit session has **not** yet been executed. The
  dedicated runbook is `19_RUNTIME_VERIFICATION_WORKFLOW.md`; the UI first-paint
  point is now instrumented but has no recorded measurement yet.

## Stage 0 — safety, instrumentation, baseline

Implemented:

- Diagnosis/safety constraints remain in the audit; no protected transition,
  FFT filter, or transition-evaluation source was edited.
- Existing MDS telemetry (`mdsRecordPoint`, `pb-audio`) was extended with
  `buffering`, plan-generation/playhead readiness, window lifecycle, and
  whole-clip fallback accounting.
- A session-output capture harness exists as the ignored test
  `audio_session::tests::stage0_audio_output_capture_27m`. It synthesizes a
  27-minute marker WAV, seeks to 0:00, 14:00, and 26:00, waits for the
  session readiness gate, arms the transport, renders through the real
  session consumer, and measures onset delay and pitch.
- `19_STAGE0_AUDIO_CAPTURE.md` records the measured results: all three
  markers were decoded with the expected pitch within 2.8 Hz; ring priming
  was 0 ms at 0:00 and about 43 ms at 0:14 and 0:26; no capture had a silent
  gap. See that file for the precise setup and its limitations.

- A pre-change baseline was captured from a detached worktree at HEAD
  `b48757c94` with the same fixture. It reproduces the far-seek failure:
  after arming immediately, seeks to 14:00 and 26:00 returned 200 ms of
  silence (marker level 0.000) in about 9.5 ms. The remediated path waits for
  readiness (79.7–117.5 ms across runs) and then produces the expected marker. See
  `19_STAGE0_AUDIO_CAPTURE.md` for the comparison and its harness caveats.

Gaps that must not be hidden:

- The 27-minute capture is a session-consumer test sink (allowed by the audit),
  not a real WASAPI loopback kept simultaneously with that test. A separate
  real-device loopback probe now verifies the cpal/WASAPI output path for a
  controlled 3-second tone; physical routing is no longer wholly unverified,
  but the 27-minute real-editing session still has no simultaneous device
  capture.
- No 27-minute delete, effect, split, or repeated-cut baseline exists. Focused
  replacement-plan regression tests cover the structural invariants, but a
  real-media UI baseline is still outstanding.
- Codec-specific branch timing was not captured for the 27-minute fixture.

## Stage 1 — structural plan correctness

Implemented:

- Structural `audio_revision` is tracked separately from content `revision`.
- The Rust command reducer classifies continuous vs structural mutations:
  `UpdateEffect` is continuous; `ApplyEffect`, `RemoveEffect`,
  `ToggleEffect`, and `SetTrackEffects` are structural; `UpdateClip` is
  continuous only for volume/pan-only details; unknown commands default to
  structural.
- `ProjectChanged` carries both revisions. The frontend coalesces structural
  rebuilds, pauses stale sessions immediately, and retries when a newer plan
  supersedes the one in flight.

Verification:

- Rust tests cover audio-revision advancement for continuous and structural
  commands.
- `apps/editor-ui/tests/native-audio-structure-invalidation.test.ts` covers
  frontend structural invalidation.
- The editor typecheck passes (`pnpm exec tsc --noEmit`).

## Stage 2 — buffering and readiness

Implemented:

- A session does not arm while an overlapping window lacks PCM.
  `AudioSession::audio_ready_at_ms` gates arming; missing PCM is not emitted
  as silent normal playback.
- `SharedIo.buffer_hold` is exposed through the session stats as `buffering`.

Verification:

- `audio_session::tests::phase_a2_long_clip_windows_bounded_and_reconstruct`
  passes. It includes an unprepared far-window readiness check and a
  sample-accurate reconstruction check against the whole-clip render.

## Stage 3 — waveform architecture

Implemented:

- The native viewport uses fixed source tiles requested progressively, so the
  first visible paint does not wait for the entire asset.
- After those visible tiles settle, a trimmed clip with hidden source issues
  one idle `octavius_audio_waveform_prepare` request for the whole asset. Rust
  builds one fine envelope, caches it under the existing byte budget, and
  viewport requests consume it (or fall back to a bounded window decode if it
  is not ready). The precompute refuses assets that cannot fit at fine
  resolution rather than decoding data that would be immediately evicted.
- Amplitude scale is absolute and split-invariant: clip splits reuse the
  same source-keyed tiles without per-window normalization.
- The precompute uses the existing asset identity + size + mtime cache key,
  so an overwritten asset cannot reuse a stale whole envelope. It shares the
  one physical cache and its budget; no second timeline or waveform source
  was introduced.

Verification:

- `apps/editor-ui/tests/waveform-scale-invariance.test.ts` covers split
  invariance.
- `apps/desktop` test `whole_asset_envelope_slices_exactly_for_viewports`
  checks that a whole envelope produces the exact source range, bucket count,
  and amplitude for two different viewport windows, and refuses out-of-range
  windows.
- The editor typecheck passes.

Cold measurement (supplementary):

- `ner-audio` ignored test `stage3_cold_waveform_timing_27m` uses the same
  27-minute marker fixture as the Stage 0 harness and measures native
  decode + envelope work in a debug build: first 10 s window 9.9 ms, whole
  asset 874.8 ms (88x; 418,112 buckets, 6,689,792 retained bytes). This is
  the gap the progressive first paint avoids; it is not a webview paint
  measurement and the fixture is 8 kHz mono, so it is not a substitute for
  testing real media on the target machine.

Remaining gap:

- A real UI first-paint timestamp (import to first painted waveform pixel)
  for a cold 27-minute asset has not been captured; the supplementary number
  above covers only the native decode and envelope stage. The new
  `ui-timeline / waveform_first_paint` MDS point records once per clip after
  the first painted samples, but it has not yet run in the controlled UI
  session.

## Stage 4 — decoder fallback and memory accounting

Implemented:

- The FFmpeg fallback now decodes input-seeked, bounded ranges with an exact
  end trim rather than repeatedly decoding the whole file.
- The decoded-audio cache has a 128 MiB budget.
- `StreamStats` and `NativeAudioPrepStats` now report whole-clip fallback
  slots separately from the window budget:
  - `whole_clip_total`
  - `whole_clip_short`
  - `whole_clip_playback_rate`
  - `whole_clip_keyframe_automation`
  - `whole_clip_range_effects`
  - `whole_clip_estimated_bytes`

  The UI logs these with the existing `pb-audio` MDS point.
- Full-session drawn mutating methods still route through the authoritative
  OAMR/session path; this change did not introduce a second mixer or clock.

Verification:

- `ner-audio` test `ffmpeg_range_fallback_is_seeked_and_matches_the_full_decode_slice`
  passes.
- `ner-audio` test `wma_range_fallback_decodes_the_requested_window` passes;
  the WMA file uses the FFmpeg fallback because Symphonia does not decode it.
- `ner-audio` test `ac3_range_fallback_is_seeked_and_audible` passes; this is
  the AC-3 codec named by the audit and it uses the same FFmpeg range path.
- `octavius-playback` tests
  `master_true_peak_limiter_preview_and_export_parity` and
  `keyframed_filter_and_multiband_automation_parity_with_export` pass after
  the remediation, confirming the live/export DSP seam remains sample-exact
  for those paths.
- `octavius-playback` test `stage4_whole_clip_fallback_accounting` passes.
- `octavius-playback` test
  `phase_a2_long_clip_windows_bounded_and_reconstruct` passes.

Remaining gaps:

- Whole-clip fallback memory is accounted for and estimated but is not
  admitted through a separate hard budget. The window budget does not apply
  to those slots.
- The fallback tests use WAV, WMA, and AC-3; AC-3 has its own regression.
- Synthetic preview/export parity tests pass, but parity was not re-measured
  on long real media after these changes.

## Stage 5 — decision gate

Not started. No evidence has yet been gathered that justifies a GStreamer
PCM decoder adapter. No GStreamer audio mixing, effects, clock, or GES work
was added.

## Remaining verification work

- Capture pre-change baselines for import, repeated cuts, delete, and effect
  changes on real codecs. The 27-minute far-seek baseline is done.
- The separate real-device WASAPI loopback probe is done for a controlled
  tone. A simultaneous 27-minute loopback during the real UI session remains
  uncollected; use the separate probe and the listening session in
  `19_RUNTIME_VERIFICATION_WORKFLOW.md`.
- Capture a real UI first-paint timestamp for a cold 27-minute waveform; the
  native decode/envelope portion is measured and the UI point is now
  instrumented.
- Run the single controlled UI session (import, playback, both seek
  directions, delete during playback, gap, split/trim, clip/track effect
  changes, preview, normal close) and analyze its MDS trace.
- Re-run live/export parity on representative media.
