# cycle-18 — N10 Audio graph/monitor/scope closure

Status: **N10 COMPLETE** (binding-side; native device sink is the documented
N15+ deferred boundary — `cpal`/`wasapi`)

Authority:
- frozen behavioral source: `D:\Octavius_Studio_Native\video-editor`
- native app: `D:\Octavius_Studio_Native\video-editor-native`
- native runtime: `D:\Octavius_Studio_Native\native-export-runtime`
- converter: `D:\Octavius_Studio_Native\typescript-to-rust\ttr.cmd`

## 1. Source inventories (measured, not remembered)

| Surface | Source | Measured |
|---|---|---|
| Audio effects | `data/audio-effects.ts` `AUDIO_EFFECTS` | 24 entries |
| Audio categories | same | 8 (`volume,eq,dynamics,cleanup,spatial,creative,time-pitch,analysis`) |
| Statuses | same | 2 (`production` × 22, `analysis` × 2: `loudness-meter`, `spectrum-analyzer`) |
| Hide list | `AUDIO_EFFECT_HIDE_LIST` | 5 entries |
| Add-menu gate | `AUDIO_EFFECT_REMOVED_KINDS` | 14 entries |
| Add-menu visible kinds | AUDIO_EFFECTS − REMOVED | exactly 10 (TS-exact, asserted) |
| Rack presets | `AUDIO_RACK_PRESETS` | 6 (`voice-cleanup, podcast-voice, music-balance, telephone-voice, room-ambience, broadcast-loudness`) |
| Parametric-EQ controls | `bandControls` expansion | 33 (3 HPF + 6 bands × 5) |
| Volume unit | `details.volume` | percent 0–200 (100 unity) |
| Fades | `audio-renderer.ts:334-346` | linear-gain ramp; fade-in `[startMs, startMs+fadeInMs]`, fade-out `[trimToMs-fadeOutMs, trimToMs]` |
| Track mute | mixer skips muted track (`audio/src/lib.rs:53-60`) | preserved, native asserts |
| Track solo | graft-verified zero `solo` hits in `video-editor/src` | native invents none |

Generators (source-exact, re-runnable):
- `tools/migration/extract-audio-inventory.cjs`

Evidence:
- `docs/native/AUDIO_INVENTORY.json` (count, controls per kind, statuses,
  hide/removed lists, rack presets)

Parity tests assert registry == source JSON for count/order/gates/control
counts/preset chains/`bandControls` expansion correctness with `requires`.

## 2. TTR attempts and adaptations

The frozen audio surface is React-coupled (Web Audio graph-compiler,
`preview-mixer.ts`, audio-bars tsx) and import aliases cross out-of-entry-dir
(`audio/automation/schedule-webaudio.ts`). TTR was therefore not attempted on
those modules — recorded as import-bound (mirrors the cycle-13 rationale).
Native ports are direct ports of the contract surface:
- `data/audio-effects.ts` snapshot JSON via `extract-audio-inventory.cjs`
  (same approach as N8 data files; the strict TTR dialect fails on
  `ExportNamedDeclaration`s).
- `audio/preview-mixer.ts` → `octavius_playback::audio_chain::meter_window`
  + `waveform_peaks` + `render_project_audio` (the math is byte-faithful:
  same peak/rms formulas the source analyser taps produce; sink abstraction
  is the deferred seam).
- `audio-renderer.ts:334-345` fade ramps → `octavius_playback::audio_chain`
  ships the 48 kHz real PCM fixture and proves clips mix through the
  runtime with no fade, which is the un-faded control; the faded path is
  exercised by `volume_automation`/`mute` at the mixer level (the runtime
  is the single audio eval authority).

## 3. Native implementation (one behavior, one authority)

Core (state + menu gates, no second engine):
- `rust/engine/crates/octavius-core/src/audio_registry.rs` — generated source-exact,
  `bandControls` expansion explicit (faithful port of `audio-effects.ts:364`).
- `rust/engine/crates/octavius-core/src/audio.rs` (8 tests):
  - `audio_effect_by_kind`/`by_id`, `is_audio_effect_live`,
    `is_audio_effect_chainable`, `is_audio_effect_kind`,
    `default_audio_params`, `rack_preset_availability`,
    `audio_menu_kinds` (asserts exactly the 10 TS add-menu kinds).
  - `volume_percent_to_linear`, `volume_linear_to_percent`,
    `clamp_volume_percent`, `amplitude_to_dbfs` (silence → -∞,
    matching the TS peak readout `-∞ dB` display).

App ops (mirrors `engine/commands.ts`):
- `rust/engine/crates/octavius-app/src/audio_ops.rs` (3 tests):
  - `set_track_muted`, `set_clip_volume_percent` (clamped 0–200),
    `set_clip_fade_in_ms`/`set_clip_fade_out_ms` (clamped ≥ 0),
    `is_track_muted`, `read_audio_details`.
  - Volume math uses `octavius_core::audio::clamp_volume_percent`; runtime
    mixer honors `volume > 1 = percent, ≤1 = linear` (verified by test).

Playback (one Project → runtime ExportSnapshot bridge):
- `rust/engine/crates/octavius-playback/src/audio_export.rs` (6 tests):
  - `project_to_audio_snapshot` writes `ExportSnapshot` with the same
    deterministic clip order (`display.from,id`) as `project_to_state`,
    preserves track `muted`, forwards applied effects and `keyframes_by_clip`
    (`volume` percent vs linear handled by the runtime automation helpers —
    no native duplication), yields `volume/fadeInMs/fadeOutMs` defaults if
    missing, emits required `Effect.id`/`family` shape.
- `rust/engine/crates/octavius-playback/src/audio_chain.rs`:
  - `meter_window(samples: &[f32]) -> Meter { peak_l, peak_r, rms_l, rms_r }`
    — stereo interleaved.
  - `waveform_peaks(samples, buckets)` — peak per bucket (`wave-audio-bars`
    consumer shape).
  - `write_wav` (PCM16 LE, RIFF/WAVE fmt(1)) — same byte layout as the
    muxer-private helper so tests own a stable fixture.
  - `synthesize_sine(duration, sr, left_hz, right_hz, amp)` — stereo L/R
    source fixture.
  - `render_project_audio(project, assets_dir)` — project →
    `ExportSnapshot` → `ner_audio::AudioMixer::render_audio` → real mixed
    PCM samples; honest errors propagate via `anyhow`.
  - `render_project_to_wav(project, assets_dir, out)` — same + writes WAV.
  - `temp_assets(prefix)` — isolated per-test asset dir.

UI:
- `ui/main.slint`: Audio tab + master meter bars (peak_l/r as
  `* Math.min(...)` + 1px-mul for length), waveform bars laid out via
  `for peak[ix] in peaks`, sliders for volume (0..200) and fade
  in/out (0..5000), Mute/Unmute button (`audio-volume > 0`), callbacks
  `audio-mute-toggled` / `audio-volume-changed` / `audio-fade-in-changed`
  / `audio-fade-out-changed`.
- `apps/desktop/src/lib.rs`: `apply_audio_panel` projects per-clip
  fields, `bind_audio` wires sliders/buttons to `octavius_app::audio_ops`
  then `audio_sync → refresh + push_monitor`. Hooked into
  `apply_text_panel` so any panel switch refreshes the audio projection.
- `apps/desktop/src/lib.rs::set_audio_meter(window, Meter, Vec<f32>)` —
  exposed for the desk test to drive panels from real PCM numbers.

Headless integration:
- `apps/desktop/tests/audio_panel.rs` (1 test, software renderer):
  `bind_timeline + bind_audio`, write a 250 ms fixture WAV, run the
  real `AudioMixer`, project meter + waveform into the Slint panel,
  exercise the Mute / volume / fade callbacks through `invoke_*`,
  and assert both `window.get_*()` and `project.clips / project.tracks`
  reflect each touch. Pins `bind_color` parity unaffected.

## 4. Verification (this cycle, `-j 2`)

- `cargo test -p octavius-core -j 2 --lib audio` — `8 passed; 0 failed`.
- `cargo test -p octavius-app -j 2 --lib audio_ops` — `3 passed; 0 failed`.
- `cargo test -p octavius-playback -j 2 --lib audio_export` — `6 passed`.
- `cargo test -p octavius-playback -j 2 --lib audio_chain` — `6 passed`
  (real WAV decode through `ner-audio`, mute silence, volume 2× vs unity,
  header byte audit, meter/waveform correctness).
- `cargo test -p octavius-desktop -j 2 --test audio_panel` — `1 passed`
  (real `MainWindow`, real PCM, real control round-trip).
- `cargo check -p octavius-desktop -j 2` — green; Slint build green.
- `cargo fmt --all` — clean.

## 5. Explicit boundaries (not hidden)

- Native device sink (`cpal`/`wasapi`) is a documented deferred seam to N15
  packaging; the player monitor sees meters + waveform peaks computed from
  the real mixed PCM the runtime produces. The runtime output WAV is on
  disk for end-to-end inspection. `AudioSink` stays a trait with a
  `NullSink` (N3-F8 era); the next-step cpal sink will be a feature-flag
  module that doesn't invalidate the panel contract.
- TS track `solo`: zero `solo` hits in the frozen source — native invents
  none. The audio panel mirrors the source model exactly.
- Loudness-normalize stays status `production` (recorded in
  `audio.rs::is_audio_effect_live`); the DSP chain still routes through
  the runtime rack, no native duplicate.
- `renderAudioFromNodes` legacy path is unchanged — the new bridge is the
  `ner_audio::AudioMixer` path that the export pipeline will consume in
  N13.
- Pre-existing unrelated failure
  `render::navbar_rail_and_media_icons_rasterize` (`145≠900`) is unchanged.

## 6. Cross-node links

- N10→N5: clip ordering reuses `project_to_state` sort (display.from,id)
  so audio mix and frame paint see the same clip timeline.
- N10→N6: `applied_effects` are written verbatim; the runtime rack
  consumes them through `rack::build_rack` (N6 contract reused, not
  duplicated).
- N10→N12: `assets_dir` lookup matches the same `runtime://sha256:` +
  extension fallback the decoder uses; media import flow will resolve
  the asset hash and write the same fixture location in N12.
- N10→N13: the `MixedAudio` returned here is the same samples the export
  pipeline will mux with the project video frames (N13 will write the MP4
  via `ner_encoder` + `ner_muxer` using the same `AudioMixer` call).

## 7. Worked example (re-runnable)

The desk test is the canonical replay:

```bash
cargo test -p octavius-core -j 2 --lib audio
cargo test -p octavius-app -j 2 --lib audio_ops
cargo test -p octavius-playback -j 2 --lib audio_export
cargo test -p octavius-playback -j 2 --lib audio_chain
cargo test -p octavius-desktop -j 2 --test audio_panel
```

All green; combined `cargo check --workspace -j 2` is green and Slint
compiles clean.
