# Timebase Contract -- Octavius / Transit Audio Path

**Date:** 2026-11-15 . **Scope:** read positions for every audio artifact . **Companion code:** `rust/engine/crates/octavius-audio-session/src/timebase.rs` . **Unit tests:** same file, plus `tests/gate2.rs::frame_sample_conversions_are_exact_at_48k`

## The units, in one paragraph

**Persisted milliseconds (f64)**: `display.from`, `display.to`, `trim.from`, `trim.to`, `duration_ms`, keyframe `time`, range effects `startMs`/`endMs`, `source_duration`. **Persisted frames**: none. Frames appear only at the export/snapshot boundary (`fps` f64, `start_frame`/`end_frame`/`total_frames` integers). **Persisted samples**: none. **Persisted seconds**: none.

All conversions are **stateless** (pure functions of the value) -- no accumulation, no cursors, therefore no cumulative rounding drift. Per-value error is bounded by 0.5 sample (ms->sample) plus one frame (ms->frame->sample chains).

## Normative conversions (single source of truth)

```
ms_to_samples(ms, sr)   = f64::round_half_away_from_zero(clamp_non_negative(ms) * sr / 1000.0)
samples_to_ms(n, sr)    = f64(n) * 1000.0 / sr
frame_to_ms(f, fps)     = f64(f) * 1000.0 / fps
ms_to_frame(ms, fps)    = floor(f64(ms) * fps / 1000.0)       (frame that contains the instant; frame 0 = [0, 1/fps))
frame_to_samples(f)     = ms_to_samples(frame_to_ms(f, fps), sr)
```

- `round_half_away_from_zero` is exactly `f64::round` at these scales (whole milliseconds at 48 kHz map to exact integers: 1500 ms = 72_000 samples).
- **Negative positions clamp to zero**, they never wrap.
- fps is an f64 (23.9760002400... stored as `24000.0/1001.0` for NTSC).
  Verified: frame 1001 at 24000/1001 fps -> 41_750.0416... ms -> 2_004_002 samples; round-trip within 1 frame across 2 M frames (~ 23 h).
  Correspondingly, 24 h projects carry **zero drift** -- every conversion re-derives, never increments.
- Fades: linear-ramp convention -- fade-in covers [0, fadeIn_samples), fade-out covers [len - fadeOut_samples, len); over-length fades **clamp to the clip**, never exceed it.

## Where the numbers are actually used today

| Consumer | Today uses | Contract alignment |
| --- | --- | --- |
| Export audio clip spawn | `(display.from / 1000.0 * sr) as usize` (**truncation toward zero**, `rust/export/crates/audio/src/lib.rs:788`) | **Not silently changed.** It's the incumbent DSP behavior; changing would alter rendered audio. **Gate 5 harmonizes these call sites to the rounding contract with its own measurements** (D-G2-2) |
| Export trim | `(trim.from / 1000.0) as usize`-style rational (same treatment for trim window) | Gate 5 harmonization |
| Crack-on/poll tap path | same conversion pattern | Gate 5 harmonization |
| Export fades | `fadeInMs`/`fadeOutMs` ms reads, linear ramp | Consistent with `timebase.fade_bounds` internals |
| Range effects | `startMs`/`endMs` read as f64 ms | consistent |
| Automation reads (per 128-frame block) | clip-local ms from sample index: `t_ms = origin_samples / sr * 1000.0` | consistent -- only the ms->sample edge rounding differs and stepwise block reads dominate (no audible effect) |

## Boundary behaviors the integration inherits (documented, not fixed here)

1. **`as usize` truncation** in export sample offsets -- by less than one sample at 48 kHz; inaudible at render speeds, but *not* the same rule as the contract; Gate 5 must re-derive through `ms_to_samples` with before/after render evidence.
2. **fps = 24000/1001** is an IEEE approximation of the irrational NTSC rate; every NTSC frame border is within one sample of exact. Snap-code in Gate 5 must use the same rounding as the snapshot boundary.
3. **Snapshot frame differencing** -- `start_frame`/`end_frame` integers derive from a duration, not from per-frame conversion; Gate 5/6 owns any change to how exports decide those.
4. **`display.from/to` can be non-integer ms** (e.g. 33.333 ms clip positions from one-frame video cuts); the f64 storage is lossless to ~15 significant digits -- the ms->sample boundary handles them deterministically per the rounding rule above, asserted in tests.

## What is explicitly NOT in this contract

- Sample-rate conversions in audio decode/resample (owned by symphonia/rubato in the audio crate -- unchanged).
- Faux ticks or rational time representation inside the UI (TS layer; not part of this Gate).
- Any assertion about video frame delivery (the Playback engine and `ner_export` are untouched).
