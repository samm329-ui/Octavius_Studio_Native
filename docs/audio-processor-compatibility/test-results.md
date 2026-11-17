# Gate 4 - Test Results

**Date:** 2026-11-15 - Windows 11 dev box - rustc via `rust/export` and the vendored `crates/` workspace

## 1. Adapter crate (`octavius-plugins`) - NEW tests, all passing

Command: `cargo test -p octavius-plugins` (crates workspace, debug profile)

```
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; finished in 0.05s
```

Fixtures: 48 kHz, sine / impulse / silence, 128-frame blocks, stereo.

**Whole-registry contract (all 44 kinds):** initializes; 512 frames of finite output; no fault on a plain sine; static parameter blob save/restore round-trip equality.

**Priority 1 (10 user-mandated kinds + gate-expander):**

- `amplify-gain` - +6 dB within 1%; unlinked L/R when `channelLink=0`.
- `normalize` - measured -12 dBFS to target -1 peak within 2%.
- `loudness-normalize` - measured -24 LUFS to -14 LUFS within 2% steady state (brickwall warm-up excluded from the measurement window).
- `bass-treble` - transparent at flat; +12 dB bass boosts the 60 Hz band by >= 1.5x after the construction-time rebuild.
- `parametric-eq` - transparent at flat (1 kHz, HPF-default topology); band-2 enabled at +12 dB boosts >= 1.5x.
- `graphic-eq` - transparent at flat; band 18 (1000 Hz ISO third-octave) +12 dB boosts >= 1.5x.
- `compressor` - threshold -40 dBFS, ratio 8: steady-state peak < 0.08 against 0.8 input.
- `limiter` - ceiling -6 dBFS respected within 1e-3 after 5 ms lookahead.
- `noise-gate` - quiet sine stays silent; loud sine opens the gate.
- `expander` - quiet sine attenuated >= 6 dB with 1 ms release.
- `gate-expander` - dispatch and init round-trip.
- `de-esser` - 8 kHz sibilant attenuated by >= 30% at threshold -20 dBFS, reduction -12.

**Bitwise parity, adapter against the direct stage (strongest available evidence):**

- 256-frame amplify-gain capture - every sample `to_bits()` equal.
- 512-frame automated gain ramp (`ParamAutomation` lane, 0 to +12 dB over 10.67 ms) - every sample `to_bits()` equal.
- `save_state` -> fresh instance -> `load_state` -> 512-frame compressor capture - every sample equal.

**Contract hygiene:** NaN clamps to the parameter default; +-inf clamps to the registry max; `Choice` params store labels and report indices (`band2Type`); `save_state` JSON carries only known ids; unknown kinds are refused (`info_for_kind` and `new()` return `None`); `supported_kinds()` contains exactly 44 unique ids; `is_instrument == false` and `audiosuite == true` on every row.

## 2. Vendored workspace re-check after adding the crate

`cargo check --workspace` - exit 0 (all pre-existing crates unaffected; only the new member compiles).

## 3. ner-audio - baseline re-verified

`cargo check --release -p ner-audio` and `cargo test --release -p ner-audio --test effect_benchmark` - **exit 0**, 1 test passed.

### Effect benchmark table (default params, 48 kHz, stereo, best-of-5 render)

```
kind                     | lat(smp) | finite |  ms/2s |  xRT
amplify-gain             |     0    |  yes   |   0.61 | 3267.1
normalize                |     0    |  yes   |   0.99 | 2017.3
loudness-normalize       |   240    |  yes   |  55.18 |  36.2
bass-treble              |     0    |  yes   |   5.59 |  357.9
parametric-eq            |     0    |  yes   |   4.38 |  456.4
graphic-eq               |     0    |  yes   |  86.91 |   23.0
compressor               |     0    |  yes   |  11.06 |  180.8
limiter                  |     0    |  yes   |   6.48 |  308.7
noise-gate               |     0    |  yes   |   4.57 |  437.4
expander                 |     0    |  yes   |   4.80 |  416.9
gate-expander            |     0    |  yes   |   2.93 |  682.4
de-esser                 |     0    |  yes   |   4.13 |  484.3
de-hum                   |     0    |  yes   |   7.80 |  256.5
noise-reduction          |     0    |  yes   |  65.60 |   30.5
pitch-shift              |     0    |  yes   | 210.37 |    9.5
de-click                 |     0    |  yes   |  29.26 |   68.3
delay                    |     0    |  yes   |  24.37 |   82.1
chorus                   |     0    |  yes   | 178.76 |   11.2
flanger                  |     0    |  yes   | 269.10 |    7.4
phaser                   |     0    |  yes   | 109.31 |   18.3
multitap-delay           |     0    |  yes   |  62.98 |   31.8
analog-delay             |     0    |  yes   |  18.75 |  106.7
tube-compressor          |     0    |  yes   |  25.46 |   78.6
channel-mixer            |     0    |  yes   |   1.19 | 1680.4
reverb                   |     0    |  yes   | 1331.60 |   1.5
stereo-tools             |     0    |  yes   |   0.59 | 3361.9
speech-focus             |     0    |  yes   |  18.75 |  106.7
audio-saturation         |     0    |  yes   |   7.78 |  257.1
multiband-compressor     |     0    |  yes   |  46.81 |   42.7
scientific-filter        |     1    |  yes   |   4.48 |  446.4
standalone-filter        |     0    |  yes   |   1.80 | 1109.4
dereverb                 |  1024    |  yes   | 106.66 |   18.8
fft-filter               |  1024    |  yes   |  89.14 |   22.4
channel-volume           |     0    |  yes   |   0.24 | 8429.3
notch-filter             |     0    |  yes   |   0.99 | 2022.2
simple-eq                |     0    |  yes   |   5.78 |  345.9
distortion               |     0    |  yes   |   8.97 |  223.0
dynamics-rack            |     0    |  yes   |   8.89 |  225.1
vocal-enhancer           |     0    |  yes   |  12.80 |  156.2
binauralizer             |     0    |  yes   |   6.97 |  286.8
ambisonics-panner        |     0    |  yes   |   0.52 | 3820.9
guitar-suite             |     0    |  yes   |  26.51 |   75.5
mastering                |     0    |  yes   |   4.16 |  480.3
surround-reverb          |     0    |  yes   | 1586.88 |   1.3
```

Interpretation: every kind is comfortably realtime on this machine at default params **except** `reverb` (1.5x), `surround-reverb` (1.3x), `flanger` (7.4x), `pitch-shift` (9.5x), `chorus` (11.2x), `dereverb` (18.8x). Whole-buffer reverbs must not run as live inserts this way; live playback (Gate 3) routes through `build_rack_live`, which already selects the `ReverbLive` streaming variant.

## 4. What the evidence does and does not prove

- Bitwise: adapter output == direct `build_rack_live` stage output on the same buffer with the same automation, at 48 kHz. Proven for amplify-gain, an automated gain lane, and a saved/restored compressor.
- Not proven: native preview parity for any kind (the TS preview is never run under this harness).
- Not proven here: realtime vs offline parity inside live strips - Gate 3's device-loop verification.
- Where bitwise does not apply: limiter ceiling (+/- 1e-3), expander/gate envelope windows, normalization gain (+/- 2%), LUFS target (+/- 2%). All asserted; all passing.

## 5. Not run (out of scope, by owner's instruction)

- `cargo test --workspace` for the whole vendored set - not required for this Gate.
- Web Audio preview untouched; no UI, export or video code changed.
- The 2 pre-existing `octavius-playback` failures remain the baseline; no engine code was modified.
- Gates 3, 5, 6 have not started.
