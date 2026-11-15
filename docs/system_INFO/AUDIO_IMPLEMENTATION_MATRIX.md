# Audio Effect Implementation Matrix

Generated 2026-11-13 by scripts/generate-audio-matrix.ts — do not edit by hand; rerun the script.

Sources:
- TS registry: `apps/editor-ui/src/features/editor/data/audio-effects` (46 defs)
- Native rack: `rust/export/crates/audio/src/rack/builder.rs` (`is_supported_kind` = 44, `is_live_safe_kind` = 36)
- Card graphs: `apps/editor-ui/src/features/editor/panels/components/effect-visualization.ts`

| Effect | kind | Category | Impl | Status | Phase | Chainable | Native rack | Live (128f) | Card graph |
|---|---|---|---|---|---|---|---|---|---|
| Amplify / Gain | `amplify-gain` | volume | native-webaudio | production | 1 | yes | yes | yes | yes |
| Normalize (Peak) | `normalize` | volume | native-webaudio | production | 1 | yes | yes | yes | yes |
| Loudness Normalize (LUFS) | `loudness-normalize` | volume | wasm | production | 7 | yes | yes | yes | yes |
| Channel Volume [Rust] | `channel-volume` | volume | native-rust | production | 8 | yes | yes | yes | — |
| Bass & Treble | `bass-treble` | eq | native-webaudio | production | 2 | yes | yes | yes | yes |
| Parametric EQ | `parametric-eq` | eq | native-webaudio | production | 2 | yes | yes | yes | yes |
| Graphic EQ (31 Band) [Rust] | `graphic-eq` | eq | native-webaudio | production | 5 | yes | yes | yes | yes |
| Scientific Filter [Rust] | `scientific-filter` | eq | native-rust | production | 6 | yes | yes | yes | yes |
| Filter (HPF/LPF/BPF/Notch) [Rust] | `standalone-filter` | eq | native-rust | production | 6 | yes | yes | yes | yes |
| FFT Filter [Rust] | `fft-filter` | eq | native-rust | production | 6 | yes | yes | yes | yes |
| Simple 3-Band EQ [Rust] | `simple-eq` | eq | native-rust | production | 8 | yes | yes | yes | — |
| Notch Filter (6-Band) [Rust] | `notch-filter` | eq | native-rust | production | 8 | yes | yes | yes | — |
| Compressor | `compressor` | dynamics | native-webaudio | production | 3 | yes | yes | yes | yes |
| Tube Compressor [Rust] | `tube-compressor` | dynamics | native-webaudio | production | 5 | yes | yes | yes | yes |
| Limiter | `limiter` | dynamics | worklet | production | 3 | yes | yes | yes | yes |
| Noise Gate | `noise-gate` | dynamics | worklet | production | 3 | yes | yes | yes | yes |
| Expander | `expander` | dynamics | worklet | production | 3 | yes | yes | yes | yes |
| De-esser | `de-esser` | dynamics | worklet | production | 4 | yes | yes | yes | yes |
| Multiband Compressor [Rust] | `multiband-compressor` | dynamics | native-rust | production | 6 | yes | yes | yes | yes |
| Dynamics Rack [Rust] | `dynamics-rack` | dynamics | native-rust | production | 8 | yes | yes | yes | — |
| De-hum | `de-hum` | cleanup | native-webaudio | production | 4 | yes | yes | yes | yes |
| Noise Reduction (Spectral) | `noise-reduction` | cleanup | worklet | production | 4 | yes | yes | whole-buffer | yes |
| Speech Focus — Voice EQ | `speech-focus` | cleanup | native-webaudio | production | 4 | yes | yes | yes | yes |
| De-Click [Rust] | `de-click` | cleanup | native-rust | production | 6 | yes | yes | whole-buffer | yes |
| DeReverb [Rust] | `dereverb` | cleanup | native-rust | production | 6 | yes | yes | yes | yes |
| Vocal Enhancer [Rust] | `vocal-enhancer` | cleanup | native-rust | production | 8 | yes | yes | yes | — |
| Stereo Tools | `stereo-tools` | spatial | native-webaudio | production | 5 | yes | yes | yes | yes |
| Channel Mixer [Rust] | `channel-mixer` | spatial | native-webaudio | production | 5 | yes | yes | yes | yes |
| Ambisonics Panner [Rust] | `ambisonics-panner` | spatial | native-rust | production | 8 | yes | yes | yes | — |
| Binauralizer [Rust] | `binauralizer` | spatial | native-rust | production | 8 | yes | yes | whole-buffer | — |
| Reverb | `reverb` | creative | native-webaudio | production | 5 | yes | yes | yes | yes |
| Delay / Echo | `delay` | creative | native-webaudio | production | 5 | yes | yes | yes | yes |
| Multitap Delay [Rust] | `multitap-delay` | creative | native-webaudio | production | 5 | yes | yes | whole-buffer | yes |
| Analog Delay [Rust] | `analog-delay` | creative | native-webaudio | production | 5 | yes | yes | whole-buffer | yes |
| Chorus [Rust] | `chorus` | creative | native-webaudio | production | 5 | yes | yes | yes | yes |
| Flanger [Rust] | `flanger` | creative | native-webaudio | production | 5 | yes | yes | yes | yes |
| Phaser [Rust] | `phaser` | creative | native-webaudio | production | 5 | yes | yes | yes | yes |
| Distortion / Saturation | `audio-saturation` | creative | native-webaudio | production | 5 | yes | yes | yes | yes |
| Pitch Shift | `pitch-shift` | time-pitch | worklet | production | 6 | yes | yes | whole-buffer | yes |
| Time Stretch | `time-stretch` | time-pitch | wasm | production | 6 | NO | MISSING | whole-buffer | yes |
| LUFS Meter | `loudness-meter` | analysis | analysis | analysis | 7 | NO | MISSING | whole-buffer | yes |
| Spectrum / Spectrogram | `spectrum-analyzer` | analysis | analysis | analysis | 7 | NO | MISSING | whole-buffer | yes |
| Distortion [Rust] | `distortion` | creative | native-rust | production | 8 | yes | yes | yes | — |
| GuitarSuite [Rust] | `guitar-suite` | creative | native-rust | production | 8 | yes | yes | yes | — |
| Mastering [Rust] | `mastering` | creative | native-rust | production | 8 | yes | yes | whole-buffer | — |
| Surround Reverb [Rust] | `surround-reverb` | creative | native-rust | production | 8 | yes | yes | whole-buffer | — |

## Findings

- Production-chainable TS defs missing from the native rack: **none**
- Native-supported kinds with no TS def: **gate-expander**
- Analysis tools (`loudness-meter`, `spectrum-analyzer`) and `time-stretch` are intentionally not chain-inserts (analysis panels / clip transform) — excluded from the rack by design.
- Per-stage signal-level verification lives in `rust/export/crates/audio/tests/rack_pipeline_test.rs`; determinism/export verification in the preflight export-capability parity tests.
