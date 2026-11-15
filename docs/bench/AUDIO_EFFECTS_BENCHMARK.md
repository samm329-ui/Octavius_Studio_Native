# Audio Effects Benchmark — native rack (2026-11-13)

**What this is:** the reproducible measurement harness for every effect the
native audio rack implements (`ner-audio`, whole-buffer render path). It is
the tool the graphs and docs quote; without it everything is guesswork.

**Hard rules (inherited from BENCHMARK_NOTES.md):** entries say what was
measured, on what, how, and what was NOT measured. No performance claim is
made without build/hardware context. Defender was ACTIVE during every run —
never quote these numbers as clean.

## How to run

```
cargo test --manifest-path rust/export/Cargo.toml -p ner-audio \
    --test effect_benchmark -- --nocapture
```

The run prints the table below and rewrites `docs/bench/audio_effects_benchmark.json`
(hardware, profile and Defender status are in the JSON). An ordinary
`cargo test` also runs it — in that case the archive holds the DEBUG numbers;
re-run with `--release` to refresh the archive for quoting.

A second harness guards the unity-pitch contract of `pitch-shift`:
`cargo test --manifest-path rust/export/Cargo.toml -p ner-audio \
    --test pitch_shift_unity`

## Method

| Probe | Signal | What it reports |
|---|---|---|
| `impulse` | 1.0 at sample 0, 1.0 s | peak (dBFS), measured latency (first nonzero sample index) vs the rack's declared `latency_samples` |
| `sine` | 440 Hz, amplitude 0.5, 2.0 s | steady-state output RMS and peak (dBFS) |
| `silence` | 1.0 s of zeros | max abs output (stability floor) |
| `noise` | deterministic LCG white noise (amp 0.3), 2.0 s | all-finite check + output RMS |
| `throughput` | the sine fixture, 3 runs | mean wall time per render; ×RT = audio duration / wall time |

Sample rate 48 kHz, stereo, **default parameters**, whole-buffer render
(**not** the 128-frame streaming path), one single-effect rack per effect.
`__measured*` params are absent, so measurement-driven effects run on their
documented fallbacks (`normalize`: measured peak −6 dBFS assumed;
`loudness-normalize`: −18 LUFS assumed).

**Reading the impulse column:** values are dBFS (≥ 0 is clipping). A value of
`-0.00 dB` is approximately unity gain; do not confuse small dB values with
linear amplitudes.

## Environment (this archive)

Windows 11, `x86_64-pc-windows-msvc`, 8-core x86_64, Rust stable,
**release profile** (opt-level 3), Defender active.

## Measured results (release, 2026-11-13, this machine)

```
kind                     | imp pk | sin rms | lat | ms/2s  | ×RT
amplify-gain             |   0.00 |   -9.03 |   0 |   0.13 | 15416×
normalize                |   5.00 |   -4.03 |   0 |   0.12 | 16375×  ※
loudness-normalize       |  -1.00 |   -5.04 | 240 |  19.25 |  104×
bass-treble              |   0.00 |   -9.03 |   0 |   1.89 | 1060×
parametric-eq            |  -0.06 |   -9.04 |   0 |   1.31 | 1523×
graphic-eq               |   0.00 |   -9.03 |   0 |  33.46 |   60×
compressor               |   0.00 |  -17.01 |   0 |   5.24 |  381×
limiter                  |  -1.42 |   -9.03 |   0 |   1.23 | 1630×
noise-gate               | -47.62 |   -9.05 |   0 |   1.02 | 1967×
expander                 |   0.00 |   -9.03 |   0 |   0.93 | 2158×
gate-expander            |   0.00 |   -9.03 |   0 |   0.96 | 2081×
de-esser                 |  -0.11 |   -9.03 |   0 |   1.55 | 1294×
de-hum                   |  -0.01 |   -9.42 |   0 |   1.81 | 1102×
noise-reduction          |  -2.51 |  -13.62 |   0 |  26.81 |   75×
pitch-shift              |  -0.00 |   -9.03 |   0 |  81.00 |   25×  ✓
de-click                 |   0.00 |   -9.03 |   0 |   8.69 |  230×
delay                    |   0.00 |   -7.63 |   0 |   5.77 |  358×
chorus                   |  -4.44 |  -10.61 |   0 |  78.26 |   26×
flanger                  |  -6.02 |  -11.89 |   0 |  67.14 |   30×
phaser                   |  -1.68 |  -12.90 |   0 |  27.17 |   74×
multitap-delay           |  -6.02 |   -9.03 |   0 |  10.39 |  192×
analog-delay             |   0.00 |   -5.45 |   0 |   5.33 |  376×
tube-compressor          |  -0.68 |  -17.25 |   0 |   8.32 |  240×
channel-mixer            |   0.00 |   -9.03 |   0 |   0.23 | 8649×
reverb                   |   0.02 |   -8.35 |   0 |  493.4 |   4.1×  ✓
stereo-tools             |  -3.01 |  -12.04 |   0 |   0.18 | 10935×
speech-focus             |  -1.25 |  -17.45 |   0 |   7.30 |  274×
audio-saturation         |  -1.48 |   -3.13 |   0 |   4.18 |  478×
multiband-compressor     |  -3.47 |  -15.90 |   0 |  21.01 |   95×
scientific-filter        | -26.03 |   -9.04 |   1 |   1.44 | 1392×  ※
standalone-filter        | -24.51 |   -9.19 |   0 |   0.69 | 2899×  ※
dereverb                 |   0.00 |  -10.38 |1024 |  49.69 |   40×
fft-filter               |   0.00 |   -9.08 |1024 |  44.88 |   45×
channel-volume           |   0.00 |   -9.03 |   0 |   0.14 | 14437×
notch-filter             |   0.00 |   -9.03 |   0 |   0.38 | 4785×
simple-eq                |   0.00 |   -9.03 |   0 |   1.59 | 1259×
distortion               |  -0.01 |   -1.92 |   0 |   4.22 |  453×
dynamics-rack            |  -0.02 |  -15.18 |   0 |   4.61 |  422×
vocal-enhancer           |   1.18 |  -15.21 |   0 |   6.87 |  291×  ✓
binauralizer             |  -7.51 |   -9.64 |   0 |   1.83 | 1094×  ✓
ambisonics-panner        |   0.00 |   -9.03 |   0 |   0.15 | 13444×
guitar-suite             | -15.41 |  -12.17 |   0 |  13.52 |  148×
mastering                |   0.00 |   -9.03 |   0 |   2.29 |  872×
surround-reverb          |  -1.94 |   -7.87 |   0 |  785.8 |   2.5×  ✓
```

✓ = investigated and root-caused below. ※ = expected/known-good (see below).
All 45 kinds render and stay finite.

## Investigated findings (all verified, none are open defects)

1. **`vocal-enhancer` impulse peak +1.18 dBFS — expected voicing, not a gain bug.**
   The FilmCraft-adopted algorithm (byte-identical) boosts presence (+3 dB @
   3 kHz) and air (+1.5 dB shelf @ 10 kHz) and de-muds (−3 dB @ 250 Hz). The
   EQ cascade's impulse response peaks at 1.15 (+1.22 dB, computed from the
   exact RBJ sections); measured 1.18 after the −3 dB section. The gentle 2:1
   voice compressor (5 ms attack, gain-reduction-only — never makeup boost)
   cannot react within a sub-millisecond impulse's first samples, so it trims
   nothing there; it correctly compresses sustained program (sine RMS −15.2 dB).
   Female voicing peaks higher (+1.69 dB); Music voicing has no boosts (0.90,
   −0.89 dB). A hook for a true-peak safety limiter was considered and
   rejected: it would change the adopted donor design. If full-scale-impulse
   headroom is desired, that is a design decision for the owner — raise it.
2. **`pitch-shift` impulse stays at sample 0, unity gain, latency 0 — not
   "swallowed".** The `-0.00` in the table is ≈ unity (−4.14e-6 dB), and the
   regression suite (`tests/pitch_shift_unity.rs`) locks in bit-unity
   passthrough at 0 semitones for impulse and sine alike. The earlier
   "impulse ≈ 0" reading conflated dB with amplitude.
3. **`scientific-filter` / `standalone-filter` impulse peaks −26.03 / −24.51 dB
   — exactly the textbook Butterworth impulse-response peaks**, verified with
   scipy: 4th-order 1 kHz lowpass → −26.03 dB; 2nd-order 1 kHz
   (Q=0.7071) → −24.50 dB. In-band/DC magnitude is 0.00 dB in both cases.
4. **`normalize` shows +5.00 dBFS impulse peak** — documented fallback: with no
   `__measuredPeakDb` injected, measured peak is assumed −6 dBFS and the effect
   boosts to its −1 dBFS target (+5 dB). In the session the real measurement is
   injected, so this never happens for actual clips.
5. **`scientific-filter` / `fft-filter` / `dereverb` latency 1/1024/1024
   samples** — algorithmic (STFT window) latency, declared by the stages;
   unrelated to gain. A/V compensation is reported via `latency_info()`.

## Defects this harness found and fixed (2026-11-13, re-measured clean)

1. **Binauralizer rendered digital silence** — `last_angle`/`last_head_size`
   were `NaN`; `NaN` comparisons are always false, so `redesign()` never ran
   and the shadow filters stayed at gain 0. Fix: `Option<f32>` sentinels.
   Before: impulse peak `-inf`. After: `-7.51 dBFS`, ×1094 RT.
2. **FFT Filter and Dereverb were silent by n/2 (−54.2 dB)** — sqrt-Hann STFT
   with `dsp::fft` inverse already normalizing plus an erroneous extra
   `scale = 1/n` on overlap-add. Fix: overlap-add gain `1 / Σw²` computed from
   the actual window (2.0 for sqrt-Hann at hop = n/4). Before: `-54.19` dBFS
   (both). After: `-0.00` dBFS.
3. **Convolution reverb hard-clipped at default settings** — generated IR was
   never energy-normalized (the FilmCraft donor normalizes per channel);
   convolution reboosted the mix ~10 dB. Fix: unit-energy normalization of the
   IR in both whole-buffer (`time_effects::build_ir`) and streaming
   (`reverb_live::build_ir`) paths. Before: sine RMS `+10.46 dB`, impulse peak
   `+1.26` dBFS. After: sine RMS `-8.35` dB, peak `+0.02` dBFS.
4. **Scientific Filter always ran Butterworth lowpass** — word-valued selects
   (`mode:"highpass"`, `family:"bessel"`) never entered the numeric automation
   map and the stage cast `static_value as i32` → `0`. Fix: select strings
   read from the build-time raw params (`with_config`); regression test
   `word_string_selects_are_honored`.

## Not measured / honest limits

- **Streaming (128-frame) path throughput** — only whole-buffer render is timed.
- No listening evaluation was performed anywhere (pending owner listen-through).
- **20 Hz pull-based tap: ACCEPTED by the owner (2026-11-13).** The graphs/meters
  update at max 20 Hz (`TAP_INTERVAL_MS = 50`, one rAF loop, pull over IPC).
  Raising it or rebuilding a native push channel is a deliberate future
  decision, not a pending defect.
- Numbers apply to THIS environment only; Defender active; not for citation
  without it. No claim is made about the export render path's pitch-shift
  behavior under nonzero semitones beyond the default configuration.
