# Migration Decisions -- Gate 4

**Date:** 2026-11-15 . scope: the 44 native kinds (`is_supported_kind`) + the three non-chain TS defs . **Decision principle (owner's instruction, binding):** do not replace a working processor with a Transit built-in of the same name.

## D-1 -- Priority 1 (Channel Console core): **adopt none**
`amplify-gain`, `normalize`, `loudness-normalize`, `bass-treble`, `parametric-eq`, `graphic-eq`, `compressor`, `limiter`, `noise-gate`, `expander`, `gate-expander`, `de-esser` -- **all Class A**: Octavius DSP preserved. Transit candidates (`Compressor/Limiter`, `Expander/Gate`, `Gain`, `EQ1/EQ7`) were inspected:

- `Compressor/Limiter` -- brickwall-oriented, different detector/knee semantics from the preview-frozen Octavius math (`A-8` contract math: feed-forward log-domain). Conflict exists; owner instruction forbids the swap. Retained.
- `Expander/Gate` -- similar intent, but Octavius open/close hysteresis + hold timer are preset- and preview-frozen. Retained.
- `Gain` -- overall gain only; Octavius has linked/unlinked channel gains. Retained.
- `EQ1`/`EQ7` -- peaking-band parametrics without the shelf-cascade topology nor the HPF default the presets assume; `graphic-eq` has no 31-band Transit counterpart. Retained.

## D-2 -- Bass & Treble: shelf gain is construction-static (upstream behavior, documented)
`bass-treble` EqCascade bands `gain_is_db_param: false` -> the shelf **gain** is frozen at stage construction; `bassFreq`/`trebleFreq` re-derive per block. Transit semantics differ anyway. The adapter treats `bassGain`/`trebleGain` as **structural** (stage rebuilt on write). This is an upstream trait of the DSP, not an adapter bug; changing it would alter export audio (out of scope, needs its own QC).

## D-3 -- `standalone-filter` choice-read conflict -- **resolved in the adapter, not in DSP**
The native path compares `mode` as a **number** (`auto.params.get("mode").static_value as u8`);
the TS preview stores `mode` as a **string** ("lowpass"). Numeric promotion inside
`EffectAutomation::collect` cannot turn "lowpass" into an index, so **in legacy export, a UI-written mode switch is silently inert** (always falls through to lowpass). The adapter closes the gap by storing choices as indices for the automation-facing path while keeping the string in the canonical store for `ps()` arms -- mode now works in wrapped instances. The legacy export path still has the latent bug (out of scope; tracked as Gate-5 semantic debt).

## D-4 -- De-hum topology frozen at construction (upstream quirk)
`DeHum` reads `baseFreq`/`harmonics`/`notchQ` per block but never rebuilds its notch chain --
runtime writes are inert upstream. The adapter rebuilds on those writes instead; the export
path's inertness is undocumented-but-real and predates this Gate. Not changed here (would alter
export output). Live UI gets working controls via the rebuild semantics.

## D-5 -- Reverb stays; Transit room/plate reverbs are NOT adopted in this Gate
Both reverbs produce different percepts (Octavius: preset- and preview-tied FDN recipes, roomSize-parameterized; Transit: its own room and plate). Adopting Transit's would be a product sound decision, not an engineering one. Octavius stays; an A/B listening pass is a separate milestone (requires user ears -- flagged, not scheduled).

## D-6 -- Sidechain: none promised
No wrapped stage has a sidechain. `has_key_input() == false` everywhere in the adapter; Gate 5 must not wire an unverified key bus into a compressor yet. Manually keyed sidechain (as Rack semantics emulated in Transit strips for hosted plugins) is likewise not in this Gate.

## D-7 -- Adapter constructs through `build_rack_live` (single construction path)
No DSP duplicated. Structural parameters discovered by reading every stage constructor in `rack/`; the list (`ALWAYS_REBUILD_KINDS`, `STRUCTURAL_PARAMS`) is deliberate, minimal, and documented in the contract doc. Consulted from `STRUCTURAL_PARAMS` -- A/V Gates 5+ must review this list when they enable lane-driven automation during a live drag (topology rebuilds mid-drag cause filter-history resets -- by design of the current ner-audio stages).

## D-8 -- Registry flags without DSP consumers stay documented, not invented
`expander.kneeDb`, `de-click.thresholdDb`, `de-hum.reductionDb` (wired), `normalize.normalizeChannelsTogether` (wired) -- registry ids with zero native consumers are **documented as inert** in the matrix/JSON and hit no special-casing. No DSP invented to "make them do something" (that would be fabricated behavior).

## D-9 -- `gate-expander` native alias: kept, marked for cutover retirement
Native-only alias (no TS def). Kept -- presets and renders may reference it. Dedupe with `noise-gate`/`expander` belongs to Gate 8 cutover and requires migration tooling, not hand-edits.

## D-10 -- Priority 3 honesty: pitch-time family
- `pitch-shift`: native is a time-domain subsystem; unity-pitch regression locked. **No live or offline parity against the WASM/worklet preview exists**; musical material, preserveFormants path and quality path are unverified for native. Kept as-is; Gate 5 must not silently route through it for live audio without measurement.
- `time-stretch`: WASM clip transform, not an insert, not in the 44. **Gate 4 does nothing with it.** Transit's TimeStretcher is an insert-class device with different file-eligibility semantics; no action this Gate.

## D-11 -- What Transit *did* get used for
- The canonical `Plugin` contract, `PluginInfo`/`ParamInfo` type family, normalized travel, `format()` units -- adopted via `transit-dsp`.
- Transit's strip/bypass/PDC/automation delivery remains the **destination host** for Gate 5 inserts (no re-implementation planned there).

## D-12 -- Serialization stability
No new parameter ids, no renamed kinds, no changed ranges/defaults, no changed units. The adapter's state blob is opaque, static-only, and drops `__`-ids; document-owned lanes keep clip-persisted `effect.{id}.{param}` keyframes unchanged -- presets and old projects survive this Gate bit-identically.

## D-13 -- What was *not* adopted from Transit, and why (audit trail)
Transit built-ins inspected and declined: `eq_1band`, `eq_7band`, `filter`, `compressor`, `expander_gate`, `room_reverb`, `plate_reverb`, `saturator`, `texture`, `time_stretcher`, `cross_modulator`, `gain`, `trim`, `invert`, `dc_offset_removal`, `signal_generator`, `dither`, `tuner` -- none replace a Gate-4-priority Octavius processor; adopting any of them means co-shipping a second set of identities for the same UI knobs, violating the "one parameter state" contract. If a Gate 6+ review wants Transit `saturator` or `room_reverb` for a fresh effect surface (e.g. a new "Tape" card), that is a product decision, tracked there, not done silently here.
