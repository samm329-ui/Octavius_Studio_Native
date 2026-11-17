# Octavius / Transit DSP Compatibility Matrix -- 44 native effect kinds

**Date:** 2026-11-15 . **Scope:** every effect kind in `is_supported_kind()` (`rust/export/crates/audio/src/rack/builder.rs`, pinned count: **44**, including `gate-expander`) . **Companion machine-readable file:** [`compatibility-matrix.json`](./compatibility-matrix.json) . **Decision log:** [`migration-decisions.md`](./migration-decisions.md)

How to read this matrix
-----------------------

Every row was verified against the **actual source**, not against effect names:

- **Native implementation** -- `rust/export/crates/audio/src/rack/*.rs`, the same DSP the export mixer runs today (`build_rack_live` for inserts and `build_rack` for offline; whole-buffer and 128-frame block paths share stages).
- **TS preview implementation** -- `apps/editor-ui/src/features/editor/data/audio-effects/categories/*.ts` -- `AUDIO_EFFECTS` registry (46 defs; 3 excluded from inserts -- see below), `implementation:` field, `status`, per-control automations (`animatable` flags, `automationTargets` used by preview runners) and `getAnimatableAutomationParams`.
- **Transit implementation** -- vendored `rust/engine/vendor/transit/crates/transit-dsp/src/plugins/*` -- built-ins only (`eq_1band`, `eq_7band`, `filter`, `compressor`, `expander_gate`, `room_reverb`, `plate_reverb`, `saturator`, `texture`, `time_stretcher`, `cross_modulator`, `gain`, `trim`, `invert`, `dc_offset_removal`, `signal_generator`, `dither`, `tuner`). **Instruments are deliberately excluded from this table**; none is chain-insertable in Octavius.

The registry bookkeeping ("44"):

> 46 TS defs (`AUDIO_EFFECTS`) **= 43 chain-insertable kinds + 3 non-chain** (`time-stretch` clipTransform, `loudness-meter` and `spectrum-analyzer` analysis-only). **43 + `gate-expander` (native alias, no TS def) = 44** -- the exact `is_supported_kind()` set. Nothing else is a native chain DSP.

Classes:

| Class | Meaning | Action taken |
| --- | --- | --- |
| A | Octavius DSP is sufficient/stronger | Preserved, wrapped behind the canonical contract, regression-locked |
| B | Transit has a compatible implementation | **Unused in this Gate -- none adopted.** No Transit built-in replaced an existing processor. |
| C | Both provide differing capabilities | Preserved Octavius; differences documented (D-decisions) |
| D | Capability neither side has / unproven | Marked honestly; nothing invented (pitch-shift live parity; time-stretch stays WASM clip-transform) |

Summary
-------

| Class | Count |
| --- | --- |
| A | 44 (all 44 native kinds) |
| C | 1 (`standalone-filter`) |
| B | 0 adopted |
| D | 2 (`pitch-shift`, `time-stretch`) |

Channel formats: **all 44 kinds process stereo today**; `ambisonics-panner` / `surround-reverb` are stereo decorrelation/matrix effects, not multichannel rendering. True multichannel I/O is blocked on host channel-layout support (Gate 5+).

48 kHz only: the native rack constant-sample-rate design (RBJ/FFT constants are computed for sr everywhere except several `Biquad::new(..., 48000.0)` seeds which re-derive coefficients per block -- verified per stage below). The adapter constructs stages through the same builder; the same 48 kHz envelope applies. **Non-48 kHz sessions are unverified for native DSP** (Gate 5 must own this before claiming sample-rate correctness).

Matrix
------

| ID | Class | Priority | Stage (native) | Latency (samples) | Existing tests (first two) |
| --- | --- | --- | --- | --- | --- |
| `amplify-gain` | A | 1 | Gain | 0 | rack_pipeline_test, rack_shelf_stability_test... |
| `normalize` | A | 1 | Normalize | 0 | rack_pipeline_test, rack_shelf_stability_test... |
| `loudness-normalize` | A | 1 | LoudnessNormalize | 240 | processor adapter tests |
| `bass-treble` | A | 1 | EqCascade (shelf pair) | 0 | rack_pipeline_test |
| `parametric-eq` | A | 1 | EqCascade (7 bands + HPF) | 0 | rack_block_parity_test, rack_shelf_stability_test... |
| `graphic-eq` | A | 1 | GraphicEq | 0 | rack_pipeline_test, rack_shelf_stability_test... |
| `compressor` | A | 1 | Compressor | 0 | rack_pipeline_test, rack_shelf_stability_test... |
| `limiter` | A | 1 | Limiter (streaming for live) | 240 | rack_pipeline_test, rack_shelf_stability_test... |
| `noise-gate` | A | 1 | GateExpander (Gate) | 0 | effect_benchmark, processor adapter tests |
| `expander` | A | 1 | GateExpander (Expander) | 0 | effect_benchmark, processor adapter tests |
| `gate-expander` | A | 1 | GateExpander | 0 | effect_benchmark, processor adapter tests |
| `de-esser` | A | 1 | DeEsser | 0 | rack_shelf_stability_test, rack_block_parity_test... |
| `multiband-compressor` | A | 2 | MultibandCompressor | 0 | effect_benchmark, processor adapter tests |
| `tube-compressor` | A | 2 | TubeCompressor | 0 | effect_benchmark, processor adapter tests |
| `de-hum` | A | 2 | DeHum | 0 | effect_benchmark, rack_shelf_stability_test |
| `noise-reduction` | A | 2 | NoiseReduction | 0 | effect_benchmark |
| `speech-focus` | A | 2 | SpeechFocus | 0 | effect_benchmark |
| `scientific-filter` | A | 2 | ScientificFilter | 1 | effect_benchmark, rack_shelf_stability_test |
| `standalone-filter` | C | 2 | StandaloneFilter | 0 | effect_benchmark |
| `notch-filter` | A | 2 | NotchFilter (adopted) | 0 | adopted_effects_test, effect_benchmark |
| `stereo-tools` | A | 2 | StereoTools | 0 | adopted_effects_test, effect_benchmark |
| `channel-mixer` | A | 2 | ChannelMixer | 0 | effect_benchmark |
| `reverb` | A | 2 | Reverb / ReverbLive | 0 | rack_pipeline_test, rack_latency_test... |
| `delay` | A | 2 | Delay | 0 | effect_benchmark |
| `audio-saturation` | A | 2 | Saturation | 0 | effect_benchmark |
| `de-click` | A | 2 | DeClick | 504 | effect_benchmark |
| `dereverb` | A | 2 | DeReverb | 1024 | effect_benchmark |
| `chorus` | A | 3 | Chorus | 0 | effect_benchmark, rack_shelf_stability_test |
| `flanger` | A | 3 | Flanger | 0 | effect_benchmark |
| `phaser` | A | 3 | Phaser | 0 | effect_benchmark |
| `multitap-delay` | A | 3 | MultitapDelay | 0 | effect_benchmark |
| `analog-delay` | A | 3 | AnalogDelay | 0 | effect_benchmark |
| `pitch-shift` | D | 3 | PitchShift | 0 | pitch_shift_unity, effect_benchmark |
| `time-stretch` | D | 3 | (not in the 44; WASM clip transform) | 0 | n/a native |
| `fft-filter` | A | 3 | FftFilter | 1024 | effect_benchmark |
| `simple-eq` | A | 3 | SimpleEq (adopted) | 0 | adopted_effects_test |
| `distortion` | A | 3 | Distortion (adopted) | 0 | adopted_effects_test |
| `dynamics-rack` | A | 3 | DynamicsRack (adopted) | 0 | adopted_effects_test |
| `vocal-enhancer` | A | 3 | VocalEnhancer (adopted) | 0 | adopted_effects_test |
| `binauralizer` | A | 3 | Binauralizer (adopted) | 0 | adopted_effects_test |
| `ambisonics-panner` | A | 3 | AmbisonicsPanner (adopted) | 0 | adopted_effects_test |
| `guitar-suite` | A | 3 | GuitarSuite (adopted) | 0 | adopted_effects_test, rack_shelf_stability_test |
| `mastering` | A | 3 | Mastering (adopted) | 0 | adopted_effects_test, rack_shelf_stability_test |
| `surround-reverb` | A | 3 | SurroundReverb (adopted) | 0 | adopted_effects_test |
| `channel-volume` | A | 3 | ChannelVolume (adopted) | 0 | adopted_effects_test |
| `loudness-meter` | A | 3 | (analysis; not chain effect) | 0 | analysis_pipeline_test |
| `spectrum-analyzer` | A | 3 | (analysis; not chain effect) | 0 | analysis_pipeline_test |

Priority definition (as approved): P1 = Channel Console essentials . P2 = professional processing . P3 = creative/specialist. Audit organized this way for batching; nothing in P3 is removed or disabled by this Gate.

What the numbers in the latency column mean:

- **0** -- direct-path transparent (no lookahead, no STFT fill).
- **240** -- streaming limiter lookahead (5 ms attack lookahead; live/streaming variant always constructed by the canonical adapter).
- **504** -- de-click lookahead (`maxClickMs` + 264 fixed predictor window at 48 kHz).
- **1024** -- STFT window (FFT filter, dereverb). **512-frame overlap-add compensation is reported as half the algorithmic window.**

Processing order (unchanged, same in adapter as in export): **clip FX -> range FX -> track FX -> master FX**. Whole-buffer limiter self-compensates (0); streaming limiter shifts the detector direct path (latency = lookahead, reported); reverb is tail-reporting, compensation 0.

Per-kind audit notes (parameter IDs, ranges, automation, Test references):
see [`compatibility-matrix.json`](./compatibility-matrix.json) -- full per-effect records (240-ish params total across the 44, ranges and units generated verbatim from the TS defs -- `params_generated.rs`).

Honest limits of this matrix
-----------------------------

1. **Native == 48 kHz.** All latencies and STFT constants above assume 48 kHz. Other rates are unverified for the wrapped stages (Gate 5 owns evaluation).
2. **Automation coverage** -- native stages read lane values per 128-frame block at clip-local time (`EffectAutomation`). `effect.{id}.{param}` -- the Gate-5 delivery path. Preview `automationTargets`/`Web Audio AudioParams` are untested for parity -- they never run in export.
3. **P3 kinds were not re-benchmarked** beyond the existing `effect_benchmark` sweep; `pitch-shift`'s "musical parity" claim is limited to unity-pitch correctness (see D-10).
4. **Multichannel** -- every kind is stereo internally; surround/ambisonics claims are marketing and were never "multichannel" here.
5. **State serialization** covers static parameters only; automation persists in the document (by design).
