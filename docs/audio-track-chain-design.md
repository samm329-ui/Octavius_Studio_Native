# Audio Track-Chain Design — Ownership, Signal Flow, Automation

Status: accepted for implementation (milestone: Audio Console redesign, Phases 1–5).
Scope: track-scope processing chain, solo, master volume. Clip FX and range FX are
unchanged in semantics; this document defines how the three scopes compose.

## 1. Signal flow (authoritative order)

```
source → decode → resample → trim → effective rate → deinterleave
  → clip FX rack          (clip scope, inline, per clip)
  → range FX              (clip-windowed scope, splice inside the clip window)
  → clip volume / pan / fades   (clip instance scope)
  → per-TRACK accumulation (new in this milestone; one stereo accumulator per track)
  → track FX chain        (track scope, NEW: persistent stateful rack, block-rate)
  → track mono fold       (track format == "mono")
  → per-track ALC delay   (t_max − own chain latency; uniform across tracks)
  → master bus            (additive sum of track outputs)
  → master volume         (session atomic, persisted as project.masterVolume)
  → output ring           (playback) / final interleave (export)
```

Order is fixed. A track chain always sees the post-clip, post-range mix of its
own track; the master bus always sees the post-chain sum. No scope may sample
another's pre-stage.

## 2. Ownership model

| Scope | Owner of the attachment | Stored on | One undo per | Processing |
|---|---|---|---|---|
| Clip FX | the clip instance | `clip.appliedEffects` | drag/gesture (batch) | per clip, before accumulation |
| Range FX | the clip instance | `clip.details.rangeEffects` | drag/gesture (batch) | windowed splice in clip rack |
| Track FX | the track | `track.appliedEffects` (TS) / `Track.applied_effects` (native) | gesture (batch, `SET_TRACK_EFFECTS`) | per track, post-accumulation |
| Master volume | the project | `project.masterVolume` | gesture batch | post-mix, both paths |

Rules (enforced by tests where practical):

1. Two clips from one source share nothing at instance level (existing rule, kept).
2. Two tracks never share a track chain (each track owns its `appliedEffects`).
3. No layer ever synthesizes a parameter or processor on behalf of another: the
   Core Console edits the SAME `AppliedEffect` objects the rack renders.
4. Track FX never appear in `clip.details`; clip FX never appear in `track.appliedEffects`.
5. Removing a track FX instance removes its automation lanes (`effect.{id}.*`)
   from the owner bag `track:{trackId}`.

## 3. Parameter identity

A parameter is identified by the tuple `(owner, effectId, paramKey)`:

- `owner` = clip id, or `track:{trackId}` for the track chain (pseudo-owner; the
  keyframe bag is keyed by owner string, clip ids never start with `track:`).
- `effectId` = the `AppliedEffect.id` (nanoid/uuid), stable across the session.
- `paramKey` = the registry control key (e.g. `thresholdDb`, `b12`, `band1Freq`).

Canonical property path (unchanged from clip FX): `effect.{effectId}.{paramKey}`.
The keyframe bag entry `keyframesByClip[owner][property]` is reused for both
scopes — one keyframe engine, two owner kinds. No `keyframesByTrack` schema is
introduced; a track-scoped lane is simply owned by `track:{trackId}`.

## 4. Automation ownership & time domain

| Scope | Owner key | Local time domain | duration for lanes |
|---|---|---|---|
| Clip FX | clip id | clip-local ms (`playhead − clip.display.from`, clamp ≥ 0) | clip local duration |
| Range FX | clip id (same bag) | clip-local ms (window only gates when the splice engages) | clip local duration |
| Track FX | `track:{trackId}` | project timeline ms (`ui.playheadTime`, clamp ≥ 0) | sequence duration |

The rack automation collector (`EffectAutomation::collect`) takes the owner id as
an opaque string; the track chain passes `track:{trackId}` and reads the same bag.
Clip-local scheduling code paths (`getClipLocalTimeMs` et al.) must be generalized
to an `owner` helper before any UI binds to track lanes.

Write semantics in the Audio Workspace: Read + direct keyframe editing only
(Write/Touch/Latch remain disabled — not implemented, not faked).
Dragging a rotary on an animated track param must auto-keyframe at the playhead,
matching the Edit-workspace applied-effect-row pattern.

## 5. Solo semantics (native, both paths)

Audible(track) = `!track.muted && (!anyTrackSoloed || track.solo)`
where `anyTrackSoloed = tracks.audio.iter().any(|t| t.solo)`.

- Solo is per audio track only; stored on the track (`solo: bool`, serde default false).
- Mute always wins over solo (a soloed but muted track is silent).
- Solo changes are structural: they flow `UPDATE_TRACK { solo }` → native reducer →
  `project-changed { tracks }` → next play re-creates the session (same contract as
  mute). Export reads `ExportTrack.solo` from the same snapshot.
- Timeline headers and mixer strips expose the solo button; both dispatch the same command.

## 6. Master volume parity

The Rust session already owns a session-global master gain atomic (0..1, clamp 4×),
applied post-mix at the output. This milestone:

- persists it on the project as `masterVolume` (default 1.0; `#[serde(default = "1.0")]`);
- carries it in the export snapshot (`ExportSnapshot.master_volume`, serde default 1.0);
- applies it at the end of export interleave (multiply);
- sets the session atomic from the project at session create;
- adds IPC `octavius_audio_session_set_master_volume(volume)` for live fader moves;
- TS: master fader in the mixer writes both (debounced) — audible live AND in export parity.

## 7. Latency & real-time safety

- Live track chain built with `build_rack_live` (same eligibility rules as clips:
  range effects excluded — tracks have none; `is_live_safe_kind` applies).
- Clip ALC (unchanged): clips anchor to the slowest clip chain; delays are
  applied per clip so all direct paths align.
- Track ALC is a SEPARATE budget: tracks anchor to the slowest TRACK chain,
  never to clip latency. An earlier draft anchored tracks to the global
  `l_max` over clips **and** tracks — a dry track was pushed `l_max` frames
  later than export for no alignment benefit and broke the frame-0 contract.
  The residual live-vs-export gap for a streaming track chain's own lookahead
  (e.g. 5 ms limiter) remains — the same accepted tradeoff as live reverb
  tails; offline/export self-compensates, live shifts. Documented, deliberate.
- Export stays ALC-free (existing design: offline stages self-compensate).
- Worker block loop may allocate small scratch buffers (existing pattern); the
  cpal callback remains atomic-only. Per-track buffers are pre-sized at plan adoption.
- Fault in a track rack → that track drops to silence for the block
  (never corrupts the bus); counted and logged; UI banner uses the existing session-fault path.


## 8. Backward compatibility

- Projects without `solo` / `applied_effects` / `masterVolume` / track `effects`
  open unchanged (`#[serde(default)]` everywhere + TS optional fields with defaults).
- Export snapshot keeps `SNAPSHOT_VERSION = 2` (additive, defaulted fields only).
- Existing clip FX / range FX / keyframe tests must stay green.

## 9. Verification plan (targeted only)

Native: track chain render (EQ changes output; chain order), solo filter
(rendered + session create), master volume (export multiply + session), snapshot
round-trip with missing fields, reducer `SET_TRACK_EFFECTS` + `UPDATE_TRACK solo`.
TS: `tsc --noEmit`, range-effects/workspace-wiring tests, new track-chain tests
(snapshot convert, updated-track dispatch, keyframe owner). Export parity vs live
for a track chain is asserted sample-exact via the existing parity test harness.
No full suites unless explicitly requested.

## 10. Explicitly out of scope / deferred

Buses, sends, VCA, routing matrix, master processing chain, write/touch/latch
automation, region-scoped offline loudness, true vectorscope, track input trim as
a distinct slot kind (input metering is shown; trim is an `amplify-gain` track slot).
