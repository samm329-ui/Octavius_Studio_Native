# 19 — Stage 0 audio-output capture result

**Measurement:** 2026-12-25, debug build, headless session consumer.
**Harness:** `audio_session::tests::stage0_audio_output_capture_27m` in
`rust/engine/crates/octavius-playback/src/audio_session.rs`.
**Command:**

```powershell
cargo test -j 1 --lib stage0_audio_output_capture_27m -- --ignored --nocapture
```

## Fixture

- 27 minutes, 8 kHz mono WAV, silence except at the start of each minute.
- Each minute begins with a 250 ms tone at `200 + 20 * minute` Hz, so the
  pitch identifies the source position (200 Hz at 0:00, 480 Hz at 14:00,
  720 Hz at 26:00).
- The rest of each minute is exact silence.

## Captured result

The test pulls PCM from the `AudioSession` output consumer (the same buffer
the cpal/WASAPI callback drains). It is **not** a WASAPI loopback capture.

| Position | Seek to window-ready | Ring lead | Measured marker | Expected | Gap peak |
|---|---:|---:|---:|---:|---:|
| 0:00 | 0.9 ms | 0.0 ms | 200.0 Hz | 200 Hz | < 0.001 |
| 14:00 | 117.5 ms | 43.3 ms | 478.1 Hz | 480 Hz | < 0.001 |
| 26:00 | 100.6 ms | 43.3 ms | 717.2 Hz | 720 Hz | < 0.001 |

Session preparation in this run:

- `AudioSession::create`: **62.6 ms**
- 5-second windows planned: **324**
- Windows ready at install: **1**
- Retained window PCM: **3,840,000 bytes**

A prior run of the same harness measured 79.7 ms and 85.9 ms to window-ready
for the far seeks, with `AudioSession::create` at 44.2 ms. The qualitative
result is unchanged; absolute debug timings vary.

The per-window readiness gate was ready well before the 30-second fail-safe
timeout. After a far seek the ring needed about 43 ms to refill; the marker
itself was correct and the half-minute gap was silent, so no stale audio
leaked across the seek. The test now reports the ring lead separately from
the window-ready time rather than treating it as a wrong marker.

## Pre-change baseline

A detached worktree at commit `b48757c94` (the current HEAD before the
uncommitted remediation changes) was measured with the same 27-minute fixture.
HEAD has no window readiness gate, so the baseline harness does what the old
driver did: seek, arm immediately, render 200 ms. The harness was placed only
in the temporary worktree; the pre-change source itself was not altered.

```powershell
git worktree add --detach D:\Octavius_Studio_Native_baseline b48757c94
# temporary baseline harness added there, then:
cargo test -j 1 --lib stage0_prechange_audio_capture_27m -- --ignored --nocapture
```

| Position | Seek + arm + render | Marker level | Measured pitch | Expected |
|---|---:|---:|---:|---:|
| 0:00 | 8.0 ms | 0.801 | 197.7 Hz | 200 Hz |
| 14:00 | 9.5 ms | 0.000 | — | 480 Hz |
| 26:00 | 9.4 ms | 0.000 | — | 720 Hz |

`AudioSession::create` took 71.9 ms and installed the same 324 windows with
one ready (3,840,000 bytes retained). The important behavior difference is
that the pre-change call returned stale-silent output in under 10 ms after a
far seek, while the remediated path holds arming until the window is ready
(100.6–117.5 ms in the latest run) and then produces the correct marker. The
baseline therefore reproduces the reported far-seek silence; the current gate
prevents it.

## Separate real-device WASAPI loopback result

A separate ignored test, `stage0_wasapi_loopback_captures_the_real_device_output`
in
`rust/engine/crates/octavius-playback/tests/wasapi_loopback_test.rs`, now
provides the physical-endpoint measurement that the 27-minute test above does
not provide. It opens the default Windows output endpoint as a cpal input
stream (the vendored cpal WASAPI backend enables loopback for an output
endpoint), plays a 48 kHz stereo 3-second 440 Hz tone through
`AudioSession`/cpal, and measures the captured loopback signal.

```powershell
cargo test -j 1 -p octavius-playback --features audio-device \
  --test wasapi_loopback_test -- --ignored --nocapture
```

Result (2026-12-25, debug build):

```text
STAGE0_WASAPI loopback rate=48000 channels=2 captured_frames=79680 peak=0.549 hz=440.0 expected=440.0
```

The actual output endpoint carried the expected 440 Hz signal at audible
level. This verifies the cpal/WASAPI output path itself. It does **not**
replace the 27-minute session-output result, and it does not verify the GUI
editing session, the 27-minute media's codec path, or a loopback capture taken
simultaneously with live edits.

## Limits of the 27-minute result

- The 27-minute table is still a session-consumer (test-sink) measurement, not
  a WASAPI loopback taken during that test. The separate 3-second real-device
  probe above establishes that the output path is live on this host.
- Delete-while-playing, effect-add, split-waveform and repeated-cut baselines
  are not covered by these two 27-minute runs. Focused replacement-plan tests
  now cover the structural cases; the real UI session remains outstanding.
- Underrun and stale-plan counters are not asserted in this 27-minute harness.
- The baseline harness is intentionally different from the post-change
  harness (no readiness wait, because HEAD has no gate); compare the reported
  behavior, not the render-call durations alone.

The remaining Stage 0 work is the real UI editing session on real media,
including its delete/effect/split/repeated-cut observations. The device path
and deterministic 27-minute consumer capture are no longer the open gaps.
