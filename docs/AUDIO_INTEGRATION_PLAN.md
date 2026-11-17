# Octavius Studio — End-to-end Audio Integration: Programme Execution Plan

**Date:** 2026-11-15 · **Owner model:** Octavius project = sole source of truth · **Baselines preserved:** Gate 1 (vendor + recording exclusion), Gate 2 (canonical session ownership/zero-copy view), Gate 4 (canonical `transit_dsp::Plugin` adapter, 44 native kinds, bitwise-tested) · **Nothing committed.**

## Architecture as actually found (not as assumed)

| Layer | State | Notes |
| --- | --- | --- |
| Live playback authority TODAY | **Legacy `octavius-playback`** | realtime engine with `ner-audio` inserts (`build_rack_live`), streaming limiter, automation via param mailbox, feeds actual device output. The `octavius_audio_session_*` Tauri command surface drives it |
| React Audio Workspace → native | **Fully wired to that session** | `native-audio-transport.ts` (transport, taps/peaks/RMS/GR/correlation/spectrum, effect curves, clip previews). No fake meters or placeholder controls — client surfaces typed errors |
| Export render authority | `ner-audio` whole-buffer rack inside the native export runtime | `AudioMixer` → `snapshot → frames/PCM → FFmpeg mux` (`ner-muxer`), artifacts include peak/LUFS/true-peak |
| Vendored Transit role in realtime | **Not in the live path yet** | its realtime graph cannot host ner-audio stages (built-in `REGISTRY` is crate-private); it can host only its own devices / hosted CLAP/VST3. This is the single architectural finding that shapes Phase B |
| Vendored Transit role today | offline bounce-only | `octavius_transit_bounce_check` (Gate 3 scaffold): plays nothing, useful for parity probes |
| Gate-4 adapter | Ready to run **both** in realtime (streaming variants) and offline | bitwise parity against direct stages proven |
| Automation representation | Project-owned keyframe tracks (`effect.{id}.{param}`), 128-frame block delivery in export; live = mailbox slew in engine | delivery alignment, not representation, is Gate 5's job |
| Routing / buses / sidechains | Absent from native model (D-G2-3); Transit has them, not attached to Octavius buses | requires a Gate-5 design decision; not fabricated |
| Stems | Absent | separate Phase D work item; no estimate claimed |

## Phase plan, and what is done where

### Phase A — audit (DONE in this document)
Dependency map:
`Project → persistence_ops (file)` → `AudioSessionView (Gate 2 view)` → { `ner-audio rack` (export + legacy live inserts), `Gate-4 adapter` (canonical params + DSP identity), `octavius-audio-transit` (offline Transit bounce), legacy `octavius-playback` (live dsp + device), `WASAPI/ASIO backends` (vendored, device boundary), `ner-muxer → FFmpeg` (export mux), `Tauri command boundary` (gateways UI/Agent X).`

### Phase B — live engine integration (choice defended)
- The live path converges on **one architecture without a second DSP**: `AudioSessionView` drives the same insert chain builder (ner-audio) used offline. This is what the legacy engine already does; Phase B builds the session construction **once, from Gate 2's view**, and re-anchors the WASAPI/ASIO device boundary through the vendored backends to prove the path end-to-end headlessly (silence render).
- Vendored Transit becomes the device/transport boundary for a **replacement path** (`rust/engine/crates/octavius-audio-live`), behind a feature flag path — it must do playback (clips, fades, gain, mute/solo, master) but **cannot host inserts** (registry is crate-private in vendored code; workaround would be vendored-patch of transit-dsp to add Octavius devices — explicitly NOT done now: it would pollute the pinned upstream and add a permanent patch without payoff while the legacy path still owns effects live).
- Concrete deliverables B: `rust/engine/crates/octavius-audio-live` crate + Tauri commands (`octavius_transit_live_*`), silent-buffer live probe, device listing, and the gate evidence that output works headless on this machine. `octavius-playback` remains the default live engine until explicit approval.

**Honest boundary (for Gate 3 equivalent):** no inserts in the new live path this milestone; no record arm; nothing activated by default.

### Phase C — complete audio processing
- Delivery: Gate-5-lite. Engrave the automation-delivery contract (doc) already measured: effect lanes evaluated at 128-frame blocks in both export and live (same code).
- Fix the one real DSP defect found during Gate 4: `standalone-filter` mode switches inert in native export (choice read as number; string never numerically promoted). Fix in ner-audio + regression tests (export semantics change is *exactly* matching the TS preview contract — documented, minimal).
- Effect order rule verified by tests: clip FX → range FX → track FX → master (enforced by existing order; asserted, not re-architected).
- Sidechain/buses/sends: not supported by the native model; Transit ones exist; **this milestone does not claim them**. Genuine gap, documented, requires Gate-5 design that changes the project model.

### Phase D — export/render integration
- Verify current offline round trip on this machine: build a fixture with audio, run through the real pipeline, assert real output (LUFS, true peak, duration, file size). Preflight/export e2e suite + ffprobe-based checks (ffprobe present at `C:\ffmpeg\ffmpeg-8.1.2-essentials_build\bin`; `ffmpeg` on PATH).
- mux A/V: `ner-muxer` unchanged (authoritative); master mix only (no stems yet — explicit gap, no estimate).
- Offline↔live parity harness run: ner-audio direct vs the Gate-4 adapter (bitwise) + Transit-bounce dry-chain comparison within tolerance — the parity evidence Gate 3/Gate 8 will require.
- LUFS/true-peak measurements as produced by the pipeline today; no invented normalizations beyond what the rack already does.

### Phase E — React Audio Workspace
- Audit of wiring inventory vs native transport. Current truth: every audio-workspace control bound to `octavius_audio_session_*` and hooks exists and is typed. The correctness bar is that every control touches the session (not visible-only UI). Where UI is scaffold (device picker pane?), wire to `octavius_transit_live_devices` (the new command) or bind to `octavius_audio_session_stats`.
- No new visual design, no new theme.

### Phase F — Agent X integration
- Inspect the actual command surface for an agent/tool boundary; the audio verbs to expose are exactly the existing session commands (inspect stats, param writes, range effects, automation). No new DSP or model changes. If no agent tool boundary exists in-repo, the honest deliverable is the tool-surface enumeration + instructions to register them via the normal command path (no ad-hoc backend created).

### Phase G — cutover and production verification
- Gate order: target-machine device verification (WASAPI exclusive/shared), plugin scanning, A/V sync measurement, crash-recovery save/reopen test, device-switch hot swap — all need `pnpm tauri:dev` on the target; not available to run here (only compile + listing probe + empty-buffer playback).
- Cutover remains forbidden until parity passes; legacy remains default.
- When the target machine evidence exists, the report collects every observation before cutting over.

## Execution rules honoured
- No recording surfaces (13 Gate-1 commands stay refused; no record UI in the new path).
- No video engine/video filter/timeline changes.
- No mocks in shippable paths; unsupported surfaces are typed errors on both sides.
- Nothing committed by this agent.
- Target-machine acceptance is the only accepted evidence for live audio.
