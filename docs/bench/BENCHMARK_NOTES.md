# Benchmark notes — audio engine (2026-11-09/10, debug build, Defender active)

**Hard rule: entries below say what was measured, on what, how, and what was
NOT measured. No performance claim is made without hardware + tool + build
context. Defender exclusion could not be added in this environment
(permission denied); all numbers are Defender-active unless marked otherwise.**

Environment (all rows unless noted): Windows 11, Rust stable, `x86_64-pc-windows-msvc`,
MSVC 14.51.36231, 8 GB RAM (memory pressure during runs), debug profile
(unoptimized DSP), `--test-threads=1|2`. No release profile has been recorded.
Defender: ACTIVE (exclusion not permitted).

## Measured

| Item | Value | Conditions / caveats |
|---|---|---|
| 18.22 s fixture mix CPU | ≈ 2.6 s | debug DSP, ref fixture |
| "play issued" after intent (legacy sink) | 8328 ms first, 710 ms later | N27 OPEN; native path replaced by AudioSession |
| VCS bench: load p50 @ 50/500/5000 clips | 22.5 / 38.1 / 285.4 ms | see `PHASE_5_BENCHMARK_RECORD.md`; not re-verified here |
| VCS bench: save @ 50/500/5000 clips | 60.3 / 114.0 / 918.7 ms | see same |
| acceptance_1 Create→Audible (debug) | cold P50 = 49.28 ms; warm P50 = 0.013 ms | prints in accept_suite.log; not re-run on post-cursor-fix binary yet |
| acceptance_2 continuous drag (debug) | 4 commands → ~0.1 ms audible latency, 0 re-renders | printed 2026-11-09 pre-fix binary |
| acceptance_3 / 4 | pass (no clicks; 0 underruns under 8 video threads) | printed same binary |
| acceptance_5 decoded cache | hits 0.328 ms, 2 entries | printed same binary |
| batch_2b 60 s streaming (48 kHz stereo, PEQ+Comp+Reverb) | live(peq+comp) drain 2.54 s (ring=16); fallback(reverb) drain 22.10 s | Defender-active; debug DSP; JSON written to `docs/bench/streaming_benchmark.json` |
| batch_2b worker block live(peq+comp) ring=16 | p50 = 22.2 µs; p95 = 32.5 µs; p99 = 50.9 µs (gate < 1000 µs PASS); 0 underruns | mean 21.9 µs |
| batch_2b worker block fallback(reverb) ring=16 | p50 = 23.8 µs; p95 = 6479.0 µs; p99 = 8524.3 µs; 0 underruns | mean 895.0 µs |
| live vs fallback max abs diff (10 s) | 0.000e0 | bit-exact parity smoke |
| `benchmark_parameter_update_durations` (mailbox path, n=5) | 5s p50=31.6 / p95=95.3 µs; 30s p50=15.0 / p95=16.4 µs; 60s p50=14.8 / p95=38.4 µs | O(1) in clip length verified across repeated warmup runs |

### Dissected and verified: `benchmark_parameter_update_durations` is O(1) in clip length

Measured (n=5 per duration, warm):
- 5s: p50 = 31.6 µs, p95 = 95.3 µs
- 30s: p50 = 15.0 µs, p95 = 16.4 µs
- 60s: p50 = 14.8 µs, p95 = 38.4 µs
Code trace confirms every operation is O(1) in clip length (HashMap lookups, constant-size string formatting, slot insert with capacity guard). No scaling term with seconds of media.

### Per-effect DSP cost summary (10 s silence @ 48 kHz, 128-frame quantum, 3750 blocks, debug):
Archived in `docs/bench/streaming_benchmark.json`.
- Gain/routing (`amplify-gain`, `stereo-tools`, `channel-mixer`): 0.2–0.3 µs / block
- Filters & EQ (`standalone-filter`, `scientific-filter`, `parametric-eq`, `bass-treble`): 1.0–1.9 µs / block
- Dynamics (`noise-gate`, `expander`, `gate-expander`, `de-esser`, `audio-saturation`, `compressor`, `limiter`): 1.1–3.6 µs / block
- Heavy/Multi-band (`graphic-eq` 31-band: ~43 µs; `loudness-normalize`: ~23 µs; `speech-focus`: ~13 µs; `multiband-compressor`: ~24 µs)
- Modulation & time (`phaser`: ~67 µs; `chorus`: ~104 µs; `flanger`: ~112 µs; `delay`: ~564 µs; `reverb` FIR convolution in unoptimized debug: ~15 ms)

## 2026-11-13 — desktop RELEASE build status (honest, verified)

**The release desktop shell compiles** (`cargo check --release` exit 0, ~7 min,
`apps/desktop/src-tauri`), and the **web app builds clean** (`pnpm --dir
apps/editor-ui build` — TypeScript pass, 14 routes generated).
**The distributable release binary cannot be produced as configured**, for two
independent reasons:

1. `apps/desktop/src-tauri/tauri.conf.json` sets `frontendDist` to
   `../../editor-ui/out`, but no such directory exists: the web app is a Next.js
   **server** app (route handlers under `/api/*`: transcribe, caption backend,
   media-search, render, pexels…). `next build` emits `.next/` (server), not a
   static `out/`. Adding `output: 'export'` would silently delete or break those
   API routes — that is an architecture project, not a flag.
2. The Tauri CLI fails `cargo metadata` from the pnpm subprocess even though
   cargo works fine in a plain shell (rustup/cargo are on PATH).

**Consequence**: there is no working release desktop binary to go from today;
the project is verified in the dev shell (Next dev server + `tauri dev`, which
is exactly what you run). Listening-testing the audio fixes therefore happens in
the dev shell; heavy-effect realtime limits in that shell are inherent to debug
DSP (~10–18× slower than release — measured: reverb 0.2× RT dev vs ~2.6–4× RT
release); `[profile.dev.package.{ner-audio,octavius-playback}] opt-level = 3`
was added in `rust/engine/Cargo.toml` as the in-dev mitigation. None of this is
caused by, or fixed by, the audio working tree.

**To finish the release build path you must pick an architecture** (none is
started; each is real work):
A. ship the shell pointing at a **local Next production server** (build to a
   Node-runnable artifact; release shell spawns/embeds it — zero API changes,
   requires Node on the user's machine);
B. **static-export the UI** and eliminate/port every `/api/*` route (large;
   ~19 routes, several call external services — not a sweeping flag flip);
C. defer release, keep dev as the verification runtime (current status quo).


| Item | Value | Note |
|---|---|---|
| Ring default capacity | 16 blocks = 2048 frames (env `OCTAVIUS_RING_BLOCKS`, clamped 4–64) | design limit, not test limit |
| fallback adopt seam width | 64 frames (`crossfade_stereo`) | design constant; enforced by ratio at every adopt |
| Stage E swap crossfade | 512 frames (`SWAP_CROSSFADE_FRAMES`) | design constant |
| Borrowed: VCS bench environment | Defender active (exclusion denied) | same machine class |

## 2026-11-13 — native effects benchmark (`docs/bench/AUDIO_EFFECTS_BENCHMARK.md`)

New harness `ner-audio/tests/effect_benchmark.rs` (run command in the doc)
measures every whitelisted effect on impulse/sine/silence/noise probes plus
throughput; release profile, Defender active, 8-core Windows. It found and
fixed four defects (see doc for details): binauralizer silence (NaN sentinel),
FFT filter + dereverb −54 dB (STFT OLA missing COLA normalization), reverb
unit clip (IR never energy-normalized), scientific-filter always Butterworth
lowpass (word selects dropped by the automation map). A unity-pitch regression
suite for pitch-shift lives in `ner-audio/tests/pitch_shift_unity.rs`.

Follow-up anomaly audit (2026-11-13, same day): every flagged row root-caused —
vocal-enhancer +1.18 dBFS (EQ boost voicing; gentle GR-only compressor cannot
react to an impulse — donor-identical design, not a defect); pitch-shift impulse
"≈0" was a dB-vs-amplitude misread (−4.14e-6 dB ≈ unity); scientific/standalone
filters −26.03/−24.50 dB = exact scipy-verified Butterworth impulse-response
peaks; normalize +5 dBFS = documented −6 dBFS fallback without injected
measurement; noise-reduction −2.51 dB = spectral subtraction depth at defaults.
Archived table and JSON in `AUDIO_EFFECTS_BENCHMARK.md` /
`audio_effects_benchmark.json`. Debug-profile numbers from a plain
`cargo test` overwrite the JSON archive; refresh with `--release` before
quoting. 20 Hz pull-based tap confirmed as the accepted outcome by the owner
(2026-11-13). Listen-through of the sonic fixes pending owner approval before
commit; live graph check delegated to the owner (run the desktop build).

## NOT measured

- Release profile, opt-level≥1 DSP timings, SIMD/GPU racks.
- A/V drift between worker cursor and wall clock (never measured).
- cpal output path on a real device (PortAudio-style loopback); underruns
  under real device callback load.
- p99 block duration and underrun rate under production mix (batch fixtures
  are synthetic).
- Numbers apply to THIS debug environment only; do not cite without it.
