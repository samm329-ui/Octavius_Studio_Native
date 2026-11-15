# Keyframe Preset Curves & Graph Modes — Full Audit and Implementation Plan

**Author:** Deep line-by-line audit of the keyframe/curve codebase (TS + Rust + snapshot path + store).
**Scope:** The 36-preset easing rail, the Velocity/Acceleration/Value/All graph modes, the preset param
system, and everything those depend on (evaluator duplication, endpoint correctness, params plumbing).
**Status:** ✅ Implemented across Phases 0–7 on branch `feat/prebuilt-preset-curve-cleanup` (uncommitted).
**Date:** 2026-11-13.

> **2026-11-13 — implementation notes (deviation record).** Decisions taken as written: D0 (a) checked/generated
> TS twin `easing.generated.ts` (parity-gated, not AST-generated — the generator would be brittle; the fixture is
> the real lock); D1 (a) real damped harmonic oscillator spring (mass meaningful; exported output for existing
> `spring` segments changes intentionally); D2 (a) analytic derivatives (polynomial/sine/expo/circ/back/ease/bezier
> families) + tiny-h central differences elsewhere (`h = 1e-7`), per-millisecond axis scaling; D3 (a) audio preset
> lanes resolve through the same authority (freq-Hz exponential ramps unchanged — documented Web Audio contract);
> D4 (b) dead bounce sliders removed. Fixture location: `rust/export/tests/fixtures/easing-golden.json` and
> `source-time-easing-golden.json` (repo shared-fixture convention) instead of a new top-level `specs/`.
> TS `interpolation: "ease"` remains a linear fallback (InterpolationType cannot express it); Rust treats
> `ease` as ease-in-out — pre-existing, documented, unreachable through the UI. Solver-y not clamped for
> legitimate handle overshoot. `circInOut` is finite-numeric only at the t=0.5 vertical tangent (by design).
> Bounce is param-free (frozen curve). Known flaky, unrelated: `diff-based-undo.test.ts` 10 ms perf cap
> (~11 ms under full-suite load; 0.74 ms in isolation; undo code untouched).

> Read this before touching anything. Every claim below was verified against the source,
> not against documentation. Where the docs disagree with the code, the code wins.

---

## 0. How to read this document

| Symbol | Meaning |
|---|---|
| ✅ | Correct / works as intended |
| ⚠️ | Works but is an approximation, or is divergent between the implementations |
| ❌ | Broken, dead, or silently wrong |
| 🔧 | Fix required (see Phase, §9) |

Each finding carries the reason (why it exists) and the planned fix with the reason for that fix.
"Byte-parity" means outputs identical to 1e-6 or better between TS and Rust at identical inputs.

---

## 1. TL;DR — the verdict in one table

| # | Question | Answer |
|---|---|---|
| 1 | Do the 36 presets run on the same math in every path? | **No. Five evaluators exist; the production one (`ner_curves`) is never parity-tested.** |
| 2 | Do the param sliders (Overshoot, Elastic frequency/damping, Spring stiffness/damping) change any animation? | **No.** They write `presetRef.params`, but the TS playback path ignores them entirely (`_params` unused), and the param-honoring evaluator is used only for rail thumbnails. |
| 3 | Do the spring presets behave like a spring? | **No.** They are an elastic-envelope approximation with an ad-hoc stiffness/damping mapping, in all four evaluators. |
| 4 | Is there a real Velocity / Acceleration engine? | **No.** Both are finite differences (H = 1/480) in TS, computed only for graph drawing, never validated, never exported. |
| 5 | Does the native preview/export render the authored curve? | **Mostly yes for Transform/Opacity/Crops/Effects/Masks affines. No for timeRemap (speed) curves — authored handles and presets are dropped; preset → linear. No for mask *path* keyframes — interpolation ignored. No for audio automation — presets degrade to linear.** |
| 6 | Is "one easing authority, parity locked, fails CI on drift" true? | **No.** The parity lock compares a function to itself; the shipped table is never compared against anything. |
| 7 | Why is it laggy? | 96-sample SVG path + per-render central differences + 4 derivative calls per point + full-track re-stitching on every playhead tick — all on the main thread, no caching. Also the sampling code is re-entered per panel per render. |
| 8 | Is anything actually unsound about using it? | Yes — endpoint exactness is not guaranteed by the production table; spring semantics are fictional; param sliders are decoration; speed-curves silently linearize. |
| 9 | Single most important fix? | **Make one easing authority (Rust core), generate/verify the TS copy, delete the four duplicates, add a shared golden fixture for all 39 presets × edge params consumed by both languages.** |
| 10 | Breaking-behavior decision needed from the owner | Implement a real damped-harmonic spring (changes exported output for all spring-keyed segments) vs. keep the approximation and document it honestly. See §11 open decisions. |

---

## 2. File-by-file map of everything that exists today

### 2.1 TypeScript — the files the user touches

| File | Lines | Role (as it actually works) |
|---|---|---|
| `apps/editor-ui/src/features/editor/engine/keyframe-engine/part_01.ts` | 497 | **The engine.** Types, bezier solver, `evaluatePresetProgress`, `segmentProgress`, `sampleKeyValue`, mutations. Also contains the **incoming-handle fallback bug** (uses `k0.handles?.in` for k1). |
| `apps/editor-ui/src/features/editor/engine/keyframe-engine/part_02.ts` | 374 | Preset update/clear, copy/paste, snapping, **speed-curve integration** (`computeSourceTimeAtFrame`, `integrateUpTo`, LUT build/invert). |
| `apps/editor-ui/src/features/editor/engine/keyframe-engine/index.ts` | 51 | Re-export barrel. |
| `apps/editor-ui/src/features/editor/curves/easing-catalog.ts` | 172 | The **36-preset display + param contract** (`EASING_PRESETS`). Ships BOUNCE_PARAMS + SPRING_PARAMS that **no evaluator reads**. |
| `apps/editor-ui/src/features/editor/curves/curve-evaluator.ts` | 307 | Claims to be "the ONLY place easing math lives in TypeScript" (line 4–5). Reality: only called by rail thumbnails. Params honored. |
| `apps/editor-ui/src/features/editor/curves/curve-math.ts` | 102 | Bezier copy/paste string helpers + **`velocityAt`/`accelerationAt` (central differences)** + thumbnail sampler. |
| `apps/editor-ui/src/features/editor/curves/use-curve-staging.ts` | 264 | Staged vs committed curve editing; previews by dispatching into the **live engine store** inside a batch. |
| `apps/editor-ui/src/features/editor/curves/graph/curve-graph.tsx` | 568 | The SVG graph. `SAMPLES = 96` (line 48). Value/Velocity/Acceleration/All modes. Same incoming-handle fallback bug (line 289). |
| `apps/editor-ui/src/features/editor/curves/graph/track-view.tsx` | 91 | Multi-point stitched sampling across the whole track (`sampleStitchedTrack`, 40/24 samples per segment). |
| `apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx` | 458 | Curve tab host: mode segmented, preset rail, params, Each Pair, timeRemap non-monotonic guard (lines 160–168). Same incoming-handle fallback bug (line 128) — the bezier readout can lie. |
| `apps/editor-ui/src/features/editor/curves/graph/preset-rail.tsx` | 181 | 36 cards, thumbnails via `evaluatePreset(preset as never, undefined, u)` (lines 28, 21). Categories: `elastic` swallows `spring`; `power`/`basic` overlap. |
| `apps/editor-ui/src/features/editor/curves/graph/param-strip.tsx` | 101 | Sliders for each param def. **Spring `mass` slider is decorative; Bounce `decay`/`count` sliders are decorative.** |
| `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts` | 853 | Hot playback read path (`getKeyframesDirect`, `sampleValueDirect`, `_version` counter), hydration, native mirroring. |

### 2.2 Rust — the files that decide what renders

| File | Lines | Role (as it actually works) |
|---|---|---|
| `rust/export/crates/curves/src/curves.rs` | ~180 | `solve_cubic_bezier` (8 Newton iterations + bisection fallback), `compute_auto_bezier_handles` (Catmull-Rom), `InterpolationMode` enum, `Ticks` timebase. Declares itself "single source of truth". |
| `rust/export/crates/curves/src/easing.rs` | 253 | **`ner_curves::easing::evaluate_preset` — the table that ships.** Endpoint guards absent; clamped only. All formulas. Spring → elastic-envelope mapping (lines 162–168). Bounce ignores catalog params (function takes none). |
| `rust/export/crates/curves/src/sampler.rs` | 150 | **`ner_curves::segment_progress` + `sample_track` — the production sampler.** **Linear scan (O(n)), not binary search** (lines 53–80). |
| `rust/export/crates/curves/src/lib.rs` | ~20 | "Single source of truth" header. |
| `rust/export/crates/evaluation/src/easing_catalog.rs` | 724 | Self-described "ONLY place easing math lives in Rust". **Executed only by tests** (`segment_progress_snapshot` delegates to ner_curves for production). Endpoint-exact guards at lines 56–62. |
| `rust/export/crates/evaluation/src/keyframe_eval.rs` | 810 | `sample_track` (delegates to ner_curves, lines 21–36); legacy tuple API `interpolate_keyframes` (preset → linear, line 78); **`compute_source_time_at_frame`** — **tuple-based speed integration: drops `out_handle`/`in_handle`/`preset_id`/`preset_params`** (lines 118–144, "preset" → `t` at line 194). |
| `rust/export/crates/evaluation/src/clip_eval/transform.rs` | ~170 | `get_keyframe_value` → `keyframe_eval::sample_track`. Transform sampling. Stale comments. |
| `rust/export/crates/evaluation/src/clip_eval/compositing.rs` | ~118 | Opacity sampling. Same path. |
| `rust/export/crates/evaluation/src/clip_eval/source_time.rs` | 117 | **Where speed curves enter preview/export** — builds `(time, value, interpolation)` tuples and calls `compute_source_time_at_frame` (lines 49–63). **Drops authored handles and presets.** |
| `rust/export/crates/evaluation/src/clip_eval/masks.rs` + `mask_anim.rs` | — | Mask affines sampled (OK); **mask *path* vertices interpolated linearly, `.interpolation` ignored** (`apply_path_keyframes`, mask_anim.rs lines 164–193). |
| `rust/export/crates/audio/src/automation.rs` | — | Keyframed audio lanes. **preset → linear (lines ~130–136), freq params get exponential Hz ramps regardless of easing (lines ~115–117)**; plus a **fourth, dead full-copy easing table** (`evaluate_preset_local`, `#[allow(dead_code)]`, lines ~160–380). |
| `rust/export/crates/snapshot/src/project_state.rs` | — | `KeyframeTrack`/`Keyframe` DTO. **Per-segment semantics correct: `outgoing_interpolation` is resolved into `.interpolation` at lines 329–332.** `out_handle`/`in_handle`/`preset_id`/`preset_params` marked `#[allow(dead_code)]` (lines 158–173) — present but semantically inert for timeRemap. |
| `rust/engine/crates/octavius-core/src/keyframes.rs` | 1109 | Canonical model + mutations. **`sample_number` (468) and `source_time_at_frame` (488) — the *faithful* speed integrator that DOES honor handles/presets — are called only by this crate's own unit tests.** Drops `preset_params` (`preset_params: None`, lines 482/587/596). |
| `rust/engine/crates/octavius-core/Cargo.toml` | — | `ner-evaluation` is **dev-only** (lines 16–23) — the state boundary cannot even see the pixel evaluator. |
| `rust/export/crates/curves/tests/*` + `easing_catalog` tests | — | Tests that pin "both tables agree" are **vacuous for the shipped table**: they compare `evaluate_preset` (easing_catalog) to itself, never to `ner_curves::easing::evaluate_preset`. |

### 2.3 The TS→Rust boundary (snapshots)

| File | Behavior |
|---|---|
| `render/export/snapshot-canonicalize.ts` | `canonicalizeClipKeyframes` writes `interpolation: k.interpolation` (line 110, **legacy** field) **and** `outgoingInterpolation` separately (line 114), handles + `presetRef` → `presetId`/`presetParams` (lines 115–118). |
| `rust/export/crates/snapshot/src/project_state.rs` | At import, **resolves `outgoing_interpolation ?? interpolation` into `Keyframe.interpolation`** (lines 329–332). So the structured per-segment easing survives — **but only if the consumer uses the structured path.** |
| `source_time.rs` | Consumer that **does not** use the structured path. Tuples. Everything eased is dropped. |

**Read the asymmetry carefully:** Transform/Opacity/Crops/Effects honor authored bezier and presets.
Speed (`timeRemap`) honors none of them. That is why "easing works on opacity but not on playback rate" —
and why no test failed, because the committed test fixtures all carry `keyframes_by_clip: {}` (verified in
`rust/export/tests/parity-fixtures/*.json` — zero keyframe coverage).

---

## 3. The preset-by-preset truth table

Three live evaluators are compared per preset:

- **TS-eng** = `keyframe-engine/part_01.ts::evaluatePresetProgress` (used by playback, scrub, timeRemap integration, panels)
- **TS-eval** = `curves/curve-evaluator.ts::evaluatePreset` (used ONLY by rail thumbnails)
- **Rust-prod** = `ner_curves::easing::evaluate_preset` (production) and **Rust-ref** = `ner_evaluation::easing_catalog::evaluate_preset` (test-only)

Formula identical means: bit-comparable output for the same input in `u ∈ [0,1]` (float equality won't hold
in all cases but the formulas are character-identical; flags are for *semantic* divergence).

| # | id | TS engine | TS eval | Rust-prod | Rust-ref | Verdict |
|---|---|---|---|---|---|---|
| 1 | `linear` | `t` (183) | `t` (151) | `u` (11) | `t` (65) | ✅ identical |
| 2 | `quadIn` | `t²` (187) | `t²` (73) | aliases `easeInQuad` (20) | `t.powi(2)` (68) | ✅ |
| 3 | `quadOut` | `1-(1-t)²` (188) | (75) | (21) | (69) | ✅ |
| 4 | `quadInOut` | `2t²` / `1-(…)²/2` (189) | `polyInOut(t,2)` (161) | (22–27) | (70–75) | ✅ |
| 5 | `cubicIn` | `t³` (190) | | aliases `easeInCubic` (31) | (77) | ✅ |
| 6 | `cubicOut` | (191) | | (32) | (78) | ✅ |
| 7 | `cubicInOut` | (192) | (162) | (33–38) | (79–84) | ✅ |
| 8 | `quartIn` | `t⁴` (193) | | aliases `easeInQuart` (42) | (86) | ✅ |
| 9 | `quartOut` | (194) | | (43) | (87) | ✅ |
| 10 | `quartInOut` | (195) | | (44–49) | (88–93) | ✅ |
| 11 | `quintIn` | `t⁵` (196) | | aliases `easeInQuint` (53) | (95) | ✅ |
| 12 | `quintOut` | (197) | | (54) | (96) | ✅ |
| 13 | `quintInOut` | (198) | | (55–60) | (97–102) | ✅ |
| 14 | `sineIn` | `1-cos` (201) | (84) | aliases `easeInSine` (64) | (106) | ✅ |
| 15 | `sineOut` | `sin` (202) | (87) | (65) | (107) | ✅ |
| 16 | `sineInOut` | `-(cos-1)/2` (203) | (90) | (66) | (108) | ✅ |
| 17 | `expoIn` | `t==0?0:2^(10t-10)` (206) | (94) | aliases `easeInExpo` (69) | `if t==0` (111) | ✅ |
| 18 | `expoOut` | (207) | (98) | (76) | (118) | ✅ |
| 19 | `expoInOut` | (208) | (102) | (83) | (125) | ✅ |
| 20 | `circOut` | `sqrt(1-(t-1)²)` (215) | (113) | (97) — uses `.max(0.0)`; TS/`Rust-ref` don't | (139) — no `.max(0.0)`; same value for t∈[0,1] | ⚠️ (ulp-level only) |
| 21 | `circIn` | **missing → falls to default = linear** | `1-sqrt(1-t²)` (109) | aliases `easeInCirc` (96) | (138) | ⚠️ catalog doesn't expose it; engine silently linear |
| 22 | `circInOut` | **missing → linear** | (117) | (98–103) | (140–145) | ⚠️ same |
| 23 | `ease` | `cubicBezier(0.25,0.1,0.25,1)` (219) | EASE_BEZIER base (124) | (13) — identical bezier | (149) — identical | ⚠️ endpoint ulp risk (no endpoint guard in Rust-prod / bezier solver path) |
| 24 | `easeIn` | `cubicBezier(0.42,0,1,1)` (220) | (189) | aliases `ease-in` (14) | (150) | ⚠️ same |
| 25 | `easeOut` | `0/0/0.58/1` (221) | | aliases `ease-out` (15) | (151) | ⚠️ same |
| 26 | `easeInOut` | `0.42/0/0.58/1` (222) | | aliases `ease-in-out` (16) | (152) | ⚠️ same |
| 27 | `snappy` | `cubicBezier(0.22,1,0.36,1)` (223) | (197) | (17) | (153) | ⚠️ same; y1=1.0 — very flat top near 1 |
| 28 | `backIn` | `t²((s+1)t-s)`, s=1.70158 **fixed** (226) | `amount` param honored (202–208) | `resolve_param(params,"amount",1.70158)` (107–111) | same (159) | ❌ TS-eng ignores params |
| 29 | `backOut` | `(tt=t-1) tt²((s+1)tt+s)+1` (227) | honored | honored (112–116) | honored (160) | ❌ TS-eng ignores params |
| 30 | `backInOut` | (228) | honored | honored (117–125) | honored (161) | ❌ TS-eng ignores params |
| 31 | `overshoot` | `backOut(t, 1.2)` **fixed 1.2** (229) | `amount` param honored, default 1.2 (209–212) | honored, default 1.2 (126–130) | honored (162) | ❌ TS-eng ignores params |
| 32 | `elastic` | `elasticOut(t,1,2.5,2)` alias (230) | EASE out + params honored (213–221) | **falls to same as elasticOut** (144) | same (163) | ❌ TS-eng ignores params; alias alias |
| 33 | `elasticOut` | `elasticOut(t,1,2.5,2)` (231) | honored | honored (144–149) | honored (163–168) | ❌ TS-eng ignores params |
| 34 | `elasticIn` | `elasticIn(t,1,2.5,2)` (232) | honored | honored (150–155) | (169) | ❌ TS-eng ignores params |
| 35 | `elasticInOut` | **missing → linear** | honored (220) | aliases `easeInOutElastic` (156) | (175) | ⚠️ never pickable in UI (not in catalog) |
| 36 | `bounceIn` | `1-bounceOut(1-t)` (233) | honored (224) | aliases `easeInBounce` (134) | (181) | ⚠️ catalog param `decay`/`count` ignored everywhere |
| 37 | `bounceOut` | branch cascade (234) | (225) | (133) | (182) | ⚠️ same |
| 38 | `bounceInOut` | (235) | (226) | (135–141) | (183) | ⚠️ same |
| 39 | `spring` | `elasticOut(t,1,170/70→2.43,12/6→2)` **params ignored** (236) | mapped elastic, params honored then ignored mass (228–235) | mapped elastic, params honored, `mass` ignored (162–168) | same (184–191) | ❌ Not a spring. `mass` unused in all four. |

**Alias surface (not pickable but reachable):** Rust accepts `easeInQuad`…`easeInOutCirc`, `ease-in/out/in-out`,
`easeInOut*`, `elastic*` both spellings; TS `EASE_PRESETS` accepts `ease-in/out/in-out/linear`. TS-eng's default
(`switch` fall-through) and both Rust-prod's `_ => u` map unknown ids **silently to linear**. No validator warns.

**May-exceed-1 flags:** `elastic*`, `backIn/Out/InOut`, `overshoot`, `spring` may go out of [0,1]; catalog says so.
Good. `isMonotonic: false` for those, correct, used for the timeRemap guard. But **wrong**: `backIn` is also
non-monotonic yet `isMonotonic` is correctly false — OK — but the guard only blocks in the UI; the evaluators
don't know or care, and nothing stops a non-monotonic preset reaching timeRemap via a hand-authored snapshot.

### 3.1 The spring problem, stated plainly

A spring overshoots then settles because of its physics (stiffness, damping, mass). The implementation in **all four
evaluators** is:

```
freq  = clamp(stiffness / 70, 0.5, 8)
damp  = clamp(damping   / 6,  0.2, 6)
return elasticOut(t, 1, freq, damp)
```

`elasticOut` is not a harmonic oscillator at all — it is a GSAP-flavored formula:
`a·2^(-10t)·sin((t-s)·2π/p) + 1` multiplied by `exp(-d·1.2·t)`, then **blended toward linear with `(1-decay)·t`**
(part_01.ts lines 250–256). Consequences:

1. Output at t=1 is 1 only because of the explicit guard, not because of the math.
2. `mass` (advertised in the UI, default 1) is read by nobody.
3. Two springs with the same stiffness/damping but different mass are indistinguishable — the UI lies.
4. The curve never overshoots by more than `a·2^(-10t)` allows near t=0 and settles on a linear pull —
   it looks vaguely springy, but it is **not** a damped harmonic oscillator and will not match any reference
   spring curve the user may expect (e.g. Remotion `spring()`, which is a real integrator).
5. It is not adaptive to clip duration; progress-domain easing can't know total duration. A real spring
   should either be duration-aware (impossible in this segment grammar without design change) or be
   implemented as an underdamped harmonic with parameters expressed in segments, or documented as the
   "elastic approximation".

**Decision required (open decision D1, §11):** implement a real underdamped damped harmonic oscillator
(`x(t) = 1 - e^{-ζωₙt}·(cos(ω_d t) + (ζ/√(1-ζ²))sin(ω_d t))`) — deterministic, endpoint-exact by construction,
mass-aware, and honest — **or** keep the mapping and rename/document it as "Elastic Settle (approx)" in the UI.

### 3.2 The dead parameters

| Catalog param def | UI slider | Read by | Effect |
|---|---|---|---|
| `BACK_AMOUNT.amount` | "Overshoot" | TS-eval, Rust tables (both) | Real (when params are honored — see §4) |
| `OVERSHOOT_AMOUNT.amount` | "Amount" | same | Real |
| `ELASTIC_PARAMS.amplitude` | "Amplitude" | TS engine: **ignored**; TS-eval + Rust: honored |
| `ELASTIC_PARAMS.frequency` | "Frequency" | same as above |
| `ELASTIC_PARAMS.damping` | "Damping" | same as above |
| `BOUNCE_PARAMS.decay` | "Decay" | **nobody** | Dead — remove or implement |
| `BOUNCE_PARAMS.count` | "Bounces" | **nobody** | Dead — remove or implement |
| `SPRING_PARAMS.stiffness` | "Stiffness" | TS-eval + Rust tables (mapping) | Approx — see §3.1 |
| `SPRING_PARAMS.damping` | "Damping" | same | Approx |
| `SPRING_PARAMS.mass` | "Mass" | **nobody** | Dead — remove or implement (D1) |

---

## 4. Why params do nothing — the plumbing failure (this is the sharpest defect)

Trace of what happens when the user drags the "Frequency" slider in the param strip:

1. `param-strip.tsx` → `onParamChange("frequency", v)`.
2. `curve-tab.tsx::handleParamChange` (lines 169–178) → builds `next = {...current, frequency: v}` →
   `staging.stagePresetParams(next)`.
3. `use-curve-staging.ts::stagePresetParams` (lines 169–184) → `applyPreset(base, left.id, {id, params: next})`
   → writes `presetRef.params` into the staged track, dispatches `SET_KEYFRAME_TRACK` into the live engine.
4. **The actual animation** runs in one of two places:
   - **TS playback / scrub / panel values:** `sampleKeyframeTrack` → `segmentProgress` → `evaluatePresetProgress`
     → **line 174 `_params: Record<string, number> | undefined` — the parameter is named with a leading
     underscore and never read.** Output: identical to `params = undefined`. **The slider changes nothing.**
   - **Native preview / export:** `sample_track` (ner_curves) → `segment_progress` → `evaluate_preset` reads
     `a.preset_params` (sampler.rs lines 35–38). **Only the Rust path honors the params.** And even that only
     if the snapshot actually carried them (it does — protocol `ExportKeyframeTrack` → `ner_snapshot::Keyframe.preset_params`).
5. The **rail thumbnails** (`preset-rail.tsx` line 28) call `evaluatePreset(preset as never, undefined, u)` —
   param overrides explicitly `undefined`; thumbnails always show defaults.
6. Result: user sets Frequency=6; the graph line doesn't move, the scrubbed playhead doesn't move, the apply
   result doesn't move; **only the exported file and the native monitor would show the difference — and only
   for non-default params.** The UI therefore teaches the user that the slider is broken, which is correct.

Also note the **whole `sampleKeyValue` path in TS ignores `_params` even for `backIn`**, i.e. all five physics
families (back, overshoot, elastic, bounce, spring) render with library defaults in the TS engine no matter
what the slider says. The bounce `decay`/`count` sliders don't even reach that code path because nothing
reads them anywhere.

---

## 5. The Velocity / Acceleration / Value / All modes — what they actually are

### 5.1 What the graph draws

| Mode | Computed as | Where |
|---|---|---|
| Value | `segmentProgress` at `SAMPLES=96` points | `curve-graph.tsx` line 56–65, 114–117 |
| Velocity | `velocityAt(sampler, u)` = central difference, `H = 1/480` | `curve-graph.tsx` lines 119–125; `curve-math.ts` lines 46–51 |
| Acceleration | `accelerationAt(sampler, u)` = second central difference (4 calls to `f` per point) | `curve-graph.tsx` line 123; `curve-math.ts` lines 53–58 |
| All | whole-track stitch via `sampleStitchedTrack(track, sorted, 40)` | `curve-graph.tsx` line 248–250; `track-view.tsx` |

### 5.2 The honest name for these modes

- **There is no velocity anywhere in the data model.** No keyframe stores velocity; no export emits it;
  `timeRemap` speed is a *separate* keyframed property (x100 percent), not derived from the curve graph.
- The "Velocity" mode draws **the slope of the progress curve scaled by nothing** — it answers "how fast does
  the eased progress move per normalized unit u", not "how fast does the property move per millisecond".
  A 100 ms segment and a 5000 ms segment with the same shape produce identical graphs. The label is a lie of
  units; the shape is real.
- **Acceleration** is a second difference of the same approximation. Noise amplification with `H = 1/480` at
  96 plot points means the yellow line is mostly discretization artifact near endpoints and inflections —
  visually plausible, mathematically hollow.
- **Endpoint behavior:** at `u=0` and `u=1`, `Math.max(0, u-H)`/`Math.min(1, u+H)` clamp the stencil, so the
  first/last velocity samples are one-sided differences masquerading as central ones.
- **NaN handling:** non-finite → 0. Masks blowups but silently flattens the line.
- Neither mode is used by any editor, by the native engine, by export, or by the preview. Drawing them costs
  ~192–768 extra `segmentProgress` calls per frame of graph redraw, on top of the 96 samples for the curve itself.

### 5.3 What would make them real (Phase 4, §9)

For each preset family define the **analytic derivative** `d(progress)/du`:

- Polynomials: trivial power rule.
- Sine / expo / circ / back / elastic / bounce / spring: closed form by differentiating the same formula.
- Bézier easings: differentiate the cubic-bezier solve: `dy/dx = (dy/dt) / (dx/dt)` at the solved `t`.
  This is exact and cheap (dx/dt and dy/dt are already computed but currently discarded).
- Acceleration: differentiate again. Catmull-Rom-style segments are C¹; bounce/elastic are C⁰ at segment joints
  in `u` but smooth within — acceleration needs a piecewise definition, disclosed as such in the UI caption.

Velocity scaled to **ms** (not normalized u) additionally needs the segment's real duration — available at draw
time, so the axis can carry honest units.

Alternatively (owner decision D2): delete the two modes and ship Value + All only.

### 5.4 "Position"

There is no special "position curve". `positionX/Y` (and `scale`, `rotation`, `anchor*`) are ordinary numeric
tracks evaluated by the same code. The Position curves the user sees are `y = v0 + (v1−v0)·segmentProgress(u)` —
flat in slope only for linear easing. Nothing about position was audited separately because nothing about it is
separate. If the user experiences "position preview not working", the cause is §7.4 (native span vs TS span
divergence) or §4 (params ignored), not position itself.

---

## 6. Preview vs native vs export — the three-way split, precisely

| Path | Evaluator used | Authored bezier handles | Presets | Preset params | Verdict |
|---|---|---|---|---|---|
| **TS playback** (playhead, panels, scrub, mask DOM overlay) | `sampleKeyValue` → `evaluatePresetProgress` (TS-eng) | ✅ honored (segmentProgress bezier case, 286–290, incl. handle fallback bug) | ✅ | ❌ **ignored entirely** | Wrong vs export whenever params ≠ default |
| **Native preview + export render** (pixels) | `ner_curves::sample_track` via `get_keyframe_value` | ✅ honored | ✅ | ✅ honored | Correct (post `outgoing_interpolation` resolution, project_state.rs:329–332) |
| **Speed/timeRemap (native)** | `keyframe_eval::compute_source_time_at_frame` from `source_time.rs` | ❌ default `[0.42,0]/[0.58,1]` | ❌ **→ linear** | ❌ dropped | Silently wrong every time; the more faithful `octavius-core::keyframes::source_time_at_frame` honors both and is **never called** |
| **Speed/timeRemap (TS)** | `integrateUpTo` in part_02.ts | ✅ honored | ✅ honored (params still ignored) | ❌ | TS and native **disagree** with each other |
| **Decoded media seek** (preview) | same `source_time.rs` path | same | same | same | Wrong in the same way |
| **Mask path keyframes** | `apply_path_keyframes` linear lerp | ❌ ignored | ❌ | ❌ | No easing support at all |
| **Audio keyframed lanes** | `ParamAutomation::interp_segment` | partial (outHandle only; inHandle ignored) | ❌ → linear | n/a | Intentional, documented internally, invisible to user |
| **Snapshot export to `.octavius` project** | `project_state.rs` conversion | ✅ resolved | ✅ kept in DTO | ✅ kept (marked `#[allow(dead_code)]`) | Data preserved, math ignorant downstream |

**The single-line summary of §6:** *The authored curve renders correctly only on numeric property tracks
evaluated through the native structured path. Everything with its own bespoke integrator (speed, masks, audio)
is linearized or handle-dropped, and the TS UI preview is wrong for non-default params.*

---

## 7. Architecture defects (numbered, with reason and fix)

Each defect states why it exists, because several are deliberate-but-rotting compromises rather than accidents.

### 7.1 Five easing evaluators, one rule forbidding five evaluators (§1.15)
- **Where:** part_01.ts (TS-eng), curve-evaluator.ts (TS-eval), `ner_curves::easing` (Rust-prod),
  `easing_catalog.rs` (Rust-ref), `automation.rs::evaluate_preset_local` (dead Rust).
- **Why it exists:** curve editor landed as a parallel TS implementation "for previews"; the Rust engine was
  required to mirror it; then the mirror grew a second table ("easing_catalog is ONLY place") while the
  production path kept ner_curves. Each layer was locally reasonable; the composition violates §1.15.
- **Fix:** one implementation in Rust (`ner_curves`, hardened), one generated TS twin (or Rust→WASM/napi call
  if acceptable; otherwise a build-generated/checked TS mirror with the same code shape and a parity test),
  delete TS-eval, demote Rust-ref to a test fixture or delete, delete the dead audio table (route audio
  through the same function or document the exception). §9 Phase 1.

### 7.2 Endpoint exactness not guaranteed in the production table
- **Where:** `ner_curves::easing::evaluate_preset` clamps `u` but has no `t<=0→0, t>=1→1` guards (unlike TS-eng
  and Rust-ref). Bézier easings (`ease`, `easeIn/Out/InOut`, `snappy`) end at `y≈1` but not guaranteed `==1`;
  `bounceInOut(1)` and elastic variants land within 1 ulp of 1 by luck of the formula.
- **Why:** the Rust table was ported formula-faithfully from TS without carrying over the endpoint guards,
  which were added to TS later.
- **Fix:** add endpoint guards + make `solve_cubic_bezier` return exactly 0/1 at 0/1 (clamp solved y). §9 Phase 1.

### 7.3 The "parity lock" is vacuous
- **Where:** `octavius-core::keyframes` tests (`core_mirror_matches_pixel_authority_across_full_grid`,
  keyframes.rs:950) — compares a shim that *calls* `easing_catalog::evaluate_preset` to the same function.
  Cargo.toml claims "any change to one table alone now fails CI" (lines 17–22).
- **Why:** written to satisfy the audit gate, never checked for whether the *shipped* table participates.
- **Fix:** shared golden fixture (JSON: preset × u ∈ {0, 1/64 …, 1} × params grid) loaded by both TS (vitest)
  and Rust (`include_str!`); assert ≤ 1e-6 agreement against **`ner_curves`**. Delete or repoint the vacuous test.
  §9 Phase 1 + Phase 6.

### 7.4 TS-eng params dropped; Rust path gets them; UI previews lie
- See §4. Fix: single authority + params plumb threaded everywhere + remove `_params` underscore. §9 Phase 1–2.

### 7.5 timeRemap drops authored curves (native)
- **Where:** `source_time.rs` lines 49–63 (tuple construction) + `keyframe_eval.rs` lines 118–144/188–200.
- **Why:** speed math was implemented early against the tuple API before structured presets existed; the
  faithful integrator in octavius-core (keyframes.rs:488–533) was written later, used only by unit tests, and
  the native path was never switched.
- **Fix:** build `Vec<CurveKeyframe>` in `source_time.rs` and call a new structured integrator
  `compute_source_time_at_frame_structured` (or reuse `ner_curves`-based integration with handles/presets
  honored); delete the tuple variant's role in production. Note the existing test
  `shared_golden_fixture_matches_the_native_evaluator` only covers speed parity — extend the same fixture
  harness with handle/preset combos. §9 Phase 3.

### 7.6 Mask path keyframes ignore interpolation
- **Where:** `mask_anim.rs::apply_path_keyframes` (lines 164–193).
- **Why:** path keyframes are a separate beast (vertex correspondence); easing was never specced for them.
- **Fix:** at minimum reproduce the same `segment_progress` semantics per path segment; document scope. §9 Phase 3.

### 7.7 Speed/timeRemap TS↔Rust divergence (in addition to 7.5)
- TS `integrateUpTo` honors preset params? **No** — it calls `evaluatePresetProgress`, which ignores params.
  Rust honors preset *id* mapping? No — maps preset → linear. So the two disagree in both directions.
- Fix: after Phase 1/3 both call the same structured integrator; params honored on both sides. §9 Phase 3.

### 7.8 Incoming-handle fallback bug (three copies)
- **Where:** part_01.ts:288 (`const inH = k1.inHandle ?? k0.handles?.in ?? [0.58, 1]`), curve-graph.tsx:289,
  curve-tab.tsx:128. Correct is `k1.handles?.in` (legacy handles live on the owning keyframe, k1).
- **Why:** copy-paste at three sites; none reviewed against the data model.
- **Fix:** one helper `resolveIncomingHandle(k0, k1)`; delete inline fallbacks; regression test asserting
  legacy `handles` on k1 actually drive the segment end. §9 Phase 1.

### 7.9 Linear scan sampling (Rust) vs binary search (TS)
- **Where:** `ner_curves::sampler::sample_track` iterates all segments (lines 65–77) — O(n) per frame per track.
  With 1000-keyframe tracks and dozens of tracks, this is the export/preview hot path.
- **Fix:** binary search mirroring `sampleKeyframeTrack`. §9 Phase 5.

### 7.10 The store is a singleton with fire-and-forget native sync
- **Where:** use-keyframe-store.ts — `_version` counter, module-level map, `_ours` WeakSet, mirror via
  `nativeContentRouter.keyframeAdd/...` without awaiting, `hydrateFromProject` on every engine change.
- **Why:** pragmatic bridge while native VCS was Phase 5 WIP; not redesigned since.
- **Fix (minimal):** keep the architecture; make mirrors observable (log + dev assertion if local/native diverge
  after idle), but do not rewrite in this project (out of scope). Note it as accepted debt. §9 Phase 6.

### 7.11 Catalog drift
- Catalog lacks `elasticInOut`, `circIn`, `circInOut` (evaluatable, not pickable); `elasticInOut` renders in
  neither direction correctly in the rail. `spring` flies under `elastic` category; `snappy` has no category.
  Bounce params are dead (see §3.2). `isKnownPresetId` in both languages accepts ids the catalog doesn't ship.
- Fix: single source list (generated or manually locked), every id in catalog ⇔ dispatchable in exactly one
  evaluator, remove dead params or implement them. §9 Phase 2.

### 7.12 `solver` asymmetry — TS has no bisection fallback
- **Where:** part_01.ts `cubicBezier` (lines 121–153, Newton only) and curve-evaluator.ts copy (40–68).
  Rust curves crate has bisection fallback (curves.rs ~60-iter). TS breaks early on `|d2| < 1e-12` leaving
  inaccurate t; y inherits the error (usually ≤ 1e-3, occasionally visible).
- **Fix:** port the same two-tier solver into TS (or eliminate TS solver via Phase 1 decision). §9 Phase 1.

### 7.13 velocity/acceleration math is decoration
- See §5.2. Fix: analytic derivatives or delete modes (D2).
- Also `velocityAt/accelerationAt` called per render of ~96 points: acceleration = 4 `segmentProgress` calls
  per point; `segmentProgress` may invoke 8 Newton iterations ⇒ ~768 solver calls per graph redraw per pair.
  With the All-mode stitch it's worse. Fix: sampling cache keyed on `track version + viewMode + pairIndex`. §9 Phase 5.

### 7.14 "Warnings that never block" + no unknown-preset validation
- `easing_catalog::is_known_preset_id` is exported and unused by production validators. Unknown ids → silent
  linear (by design, forward-compat). The doc claimed it was wired; it is not.
- Fix: snapshot validator warns on unknown preset ids (non-fatal, visible in reports); do not make it fatal
  (forward-compat is legitimate). §9 Phase 6.

### 7.15 Docs lie (claims vs reality)
| Document / claim | Reality (verified) |
|---|---|
| "easing_catalog.rs is the ONLY place easing math lives in Rust" (easing_catalog.rs:3, audit docs) | `ner_curves::easing` is the production table; easing_catalog is test-only. |
| "core_mirror_matches_pixel_authority_across_full_grid … any change to one table alone now fails CI" (Cargo.toml:17–22) | Compares easing_catalog to itself; shipped table never compared. |
| "Phase 5 locked formulas with golden curves, TS↔Rust parity" (curve audit, easing-catalog.ts comments) | No shared fixture exists; parity-fixtures carry empty `keyframes_by_clip`. |
| "Phase 1: non-physics families implemented; physics finalized Phase 5" (part_01.ts:165–167) — stale | Physics is implemented (as formulas), but **params are unwired in TS-eng** (§4). |
| "preset→linear (Phase 1 fallback)" — keyframe_eval.rs comments | Presets still linear in the speed path, today. |
| `keyframe_chain.rs:96` — "clip-level opacity/transform keyframe interpolation is scheduled for N11+UI follow-up" | Stale — native DOES sample them (projection.rs → clip_eval). |
| `scene.rs` — "bridge passes an empty map" | Stale — projection forwards tracks (projection.rs:463–479). |
| "ease" interpolation string semantics | TS: falls to **linear**; Rust-prod: ease-in-out bezier; easing_catalog: 0.25,0.1,0.25,1. Three answers. (Low reachability, must still converge.) |
| KEYFRAME_CURVE_EDITOR_AUDIT_AND_PLAN.md §1.20 "all phases LANDED" | The parity claims in that document are not supported by the code (§7.3). |

---

## 8. Why it feels laggy — the render-cost ledger

Per graph redraw (every playhead store update while previewing, every param slider move):

| Cost item | Where | Count per redraw |
|---|---|---|
| 96 × `segmentProgress` for the curve path | curve-graph.tsx:116 | 96 |
| Velocity mode: 96 × `velocityAt` = 192 `f()` calls | `:123` | 192 |
| Acceleration mode: 96 × `accelerationAt` = 384 `f()` calls (each `velocityAt` is 2 × `f`) | `:123` | 384 |
| `viewSamples.map` re-creates the 96-point array each render | `:124` | 96 allocs |
| All-mode stitch: 40 samples × (segments−1) | `trackView.sampleStitchedTrack` | 40×N |
| Multi-point context path: same stitch over 24 samples | `curve-graph.tsx:241` | 24×N |
| Panels also re-sample via `getValue` per render per control | keyframe-panel / effect-keyframe-control | 1–30 per panel |
| SVG grid (18 lines) + labels re-render every frame | presentational | constant |

H = 1/480 with a solver inside does not help. The fix is not "fewer samples" but **fewer evaluations**:
a per-track sampling cache keyed on `(track reference or version, viewMode, pairIndex)`. Since keyframe tracks
are immutable value objects (engine state), reference identity is a perfect cache key — no hashing needed.

The native side is also O(n) per track (§7.9) but its constant factor is tiny and it is not re-rendered at UI
rate; still fix it while we're here (cheap, safe).

Additionally: `use-curve-staging.ts` fires **one native dispatch per handle-drag pointermove** (fire-and-forget
`setKeyframeTrack` with the full track JSON). Drag a handle across a 5-frame span and you can emit hundreds of
full-track serializations. Coalesce into the open native batch (it already opens one) as one track-write per
frame OR route handle drags through the native per-key `KeyframeUpdate` granularity. (§9 Phase 5.)

---

## 9. The plan — phases, files, reasons

**Ground rule for every phase:** measurements before changes (Phase 0), no behavior change without a parity
fixture, docs updated only when code lands (never claim, then implement).

### Phase 0 — Freeze and measure (0.5 day)
- Add a **temporary dev harness** that renders each of the 36 presets across u ∈ [0,1] (step 1/256) at
  default and 2 non-default param sets, from both TS and Rust, and dumps JSON. No production change.
- **Why:** every later phase needs a before/after diff. Without this, "it works now" is unverifiable.

### Phase 1 — One easing authority, hardened (the big one)
1. **Harden `ner_curves::easing::evaluate_preset`** (`rust/export/crates/curves/src/easing.rs`):
   - Add `t <= 0 → 0`, `t >= 1 → 1` guards. **Why:** endpoint-exact output is a contract every consumer
     (including naïve clip-end sampling) assumes; guards are the cheapest possible guarantee.
   - Accept the full param set explicitly; keep aliases; document `hold|step → 0.0` semantics.
   - Make spring either real (D1) or renamed honestly.
2. **Delete** `ner_evaluation::easing_catalog::evaluate_preset` as a production-reachable path.
   Keep `easing_catalog.rs` ONLY as (a) test-only golden generator, or (b) delete it and point tests at
   `ner_curves`. Remove `segment_progress_snapshot` delegation text; update ARCHITECTURE docs' "ONLY place"
   claim. **Why:** two tables invite exactly the drift this project already suffered.
3. **Delete the dead audio table** (`evaluate_preset_local` in automation.rs); keep its behavior contract
   (preset→linear, freq exponential) **as an explicitly documented, tested exception** or route through the
   authority per owner decision D3.
4. **Fix `ner_curves::sampler::sample_track`** → binary search. **Why:** hot path; behavior identical.
5. **Unify** the three "ease" spellings to one meaning (pick the 0.25/0.1/0.25/1 base or the ease-in-out;
   match TS `segmentProgress`'s treatment — propose: `ease` as interpolation string keeps `0.42,0,0.58,1`
   for continuity with Rust; update the one divergent implementation).
6. **TS side:** delete `evaluatePresetProgress`'s private formula copy; make `segmentProgress` call the Rust
   twin (or a build-generated TS mirror, see D0). Remove `_params` underscore. Fix incoming-handle fallback
   via one helper. Port the bisection-fallback solver (or route through generated twin). Fix cubic-bezier
   endpoint ulp by clamping solved y to [0,1].
   - **If a generated TS twin is chosen (recommended):** `scripts/generate-easing.ts` emits `easing.generated.ts`
     from the Rust source formulas (same expressions, same param names), output committed, CI asserts
     `git diff --exit-code`. **Why generated rather than hand-mirrored:** hand mirroring is how we got here.
7. **Fix the parity harness** (§7.3): new `specs/fixtures/easing-golden.json` with all 39 ids ×
   {default, alt params} × 33 sample points; consumed by vitest + cargo test. Delete
   `core_mirror_matches_pixel_authority_across_full_grid`; replace with the real lock.

### Phase 2 — Catalog truth (0.5–1 day)
- `easing-catalog.ts`: remove BOUNCE_PARAMS sliders (or wire them — see D4); remove SPRING `mass` or implement
  (D1); add `circIn`, `circInOut`, `elasticInOut` as pickable (they're evaluatable; hiding them is incoherent);
  recategorize `spring` out of `elastic`; add a `snappy` category; keep 36 → new count reflected in
  `preset-rail.tsx` hardcoded "36 / 36" string (make it dynamic).
- Wire `easing_catalog::is_known_preset_id` (Rust-ref version or successor) into the snapshot validator as a
  **warning**. **Why:** observability without breaking forward-compat (§7.14).
- Fix category overlap (`power`/`basic`) or document it.

### Phase 3 — Honor authored curves everywhere
- `source_time.rs`: build structured `CurveKeyframe`s; call new `compute_source_time_at_frame_structured`
  (handle/preset/params honoring). Delete the tuple API's production role.
- Port TS `integrateUpTo` to consume structured segments via the same Phase-1 evaluator (params honored).
- `mask_anim.rs::apply_path_keyframes`: apply `segment_progress` easing in `u` (vertex-wise) instead of linear.
- Update `keyframe_eval.rs` header comment; the legacy tuple API annotated superseded or removed with its tests.
- **Extend `matte-timestamp-golden.json`** with handle/preset cases so this can't silently regress.

### Phase 4 — Make Velocity / Acceleration honest (owner decision D2 required first)
- Option A (recommended): implement analytic derivatives in the Phase-1 core
  (`d_preset(u, params) -> f64` and `d2_preset`), expose `velocityAt(f')` taking the **real** d/du, and scale
  the axis to ms via segment duration. Acceleration becomes the second derivative, piecewise smooth,
  disclosed in the caption.
- Option B: delete the Velocity/Acceleration modes (Value + All only). Honest, cheap, user-visible loss.
- Either way: fix `curve-graph.tsx` viewSamples to use `useMemo` with the corrected sampler and the same cache.

### Phase 5 — Performance
- Sampling cache: `WeakMap<KeyframeTrack (object identity), Float64Array per viewMode>` — engine tracks are
  immutable so identity is stable; invalidate on Apply/Revert automatically via new object identity.
  Apply to `sampleStitchedTrack`, graph `samples`, panels' `getValue` hot paths where feasible.
- `sample_track` binary search (already §9 Phase 1.4).
- `use-curve-staging.ts`: coalesce `stageHandle` pointermove bursts into one native track-write per animation
  frame (rAF-throttle `syncToEngine`), keeping the local store immediate. **Why rAF throttle:** a handle drag
  emits 60–120 full-track serializations; the user-perceived preview is already satisfied with per-frame writes.
- Thumbnail precompute (rail): already at module load; keep.

### Phase 6 — Honesty, docs, VCS hygiene
- Replace vacuous parity test; fix `Cargo.toml` claim; correct the stale comments (`keyframe_chain.rs`,
  `scene.rs`, `keyframe_eval.rs` header, part_01 §1.15 comment).
- Snapshot validator: unknown preset id → warning with id and clip context.
- `project_state.rs`: remove `#[allow(dead_code)]` on handle/preset fields **after** Phase 3 proves they're live.
- VCS: the KeyframeAdapter's `FullySupported`/Opaque duplication and missing conflict-resolution scope are
  **out of scope for this plan** (tracked separately); do not touch here — noted so nobody thinks they were fixed.
- Update `docs/system_INFO/KEYFRAME_CURVE_EDITOR_AUDIT_AND_PLAN.md` and
  `docs/system_INFO/Issues/keyframe_system_implementation.md` with a "2026-11-13 addendum: code corrected" block
  once Phases 1–3 land — **after** they land, not before.

### Phase 7 — Verification gates
- `npx tsc --noEmit` comparable-to-baseline error count; `npm test` (vitest) must stay ≥ current pass count
  plus new parity tests; `cargo test --manifest-path rust/engine/Cargo.toml -p octavius-core` and
  `cargo test --manifest-path rust/export/Cargo.toml` (exact workspace path to be pinned at implementation time)
  must include the new golden fixture assertions and the timeRemap structured tests.
- Fresh-process reopen check with a project whose keyframes use **every** preset with **non-default params** —
  proves the round trip.
- Manual smoke: apply each physics preset with non-default params; scrub; confirm graph line moves; confirm
  export matches preview (frame-diff of two exported stills with params default vs alt).

---

## 10. File-by-file fix register (the index)

| File | Line(s) | Fix | Reason | Phase |
|---|---|---|---|---|
| `part_01.ts` | 174 | Remove `_params` underscore; honor params | §4 plumbing failure | 1 |
| `part_01.ts` | 121–153 | Add bisection fallback / defer to generated twin | §7.12 | 1 |
| `part_01.ts` | 288 | `k1.handles?.in` correct helper | §7.8 | 1 |
| `part_01.ts` | 156–161 | Keep EASE_PRESETS but source from authority | §1 duplication | 1 |
| `part_01.ts` | 385–472 | (no functional change — animation path already uses segmentProgress) | — | — |
| `part_02.ts` | 164–193 | Structured integrator call after Phase 3 | §7.7 | 3 |
| `part_02.ts` | 246–248 | Params now flow (depends on 1) | §4 | 1+3 |
| `curve-evaluator.ts` | all | **Delete** (thumbnails use authority) | §1 | 1 |
| `curve-tab.tsx` | 124–130 | Use shared handle resolver | §7.8 | 1 |
| `curve-tab.tsx` | 160–168 | Keep timeRemap guard; add tooltip reason | UX clarity | 2 |
| `curve-graph.tsx` | 288–289 | Shared handle resolver | §7.8 | 1 |
| `curve-graph.tsx` | 48, 119–125 | Cache + honest Velocity/Acceleration (D2) | §5, §7.13 | 4–5 |
| `preset-rail.tsx` | 28, 162 | Authority evaluator; dynamic count; recategorize spring | §7.11 | 2 |
| `param-strip.tsx` | all | Params now effective (no code change) | §4 | 2 |
| `track-view.tsx` | 33–65 | Cache keyed on track identity | §8 | 5 |
| `use-curve-staging.ts` | 116–128, 138 | rAF-throttle native track writes | §8 | 5 |
| `easing-catalog.ts` | 95–98, 100–104 | Remove/implement dead params; add missing ids; recategorize | §7.11 | 2 |
| `curves/easing.rs` | 8–172 | Endpoint guards; D1 spring; document aliases | §7.2 | 1 |
| `curves/sampler.rs` | 25–45, 53–80 | Binary search; endpoint clamp helper | §7.2, §7.9 | 1 |
| `evaluation/easing_catalog.rs` | 55–194, 316–340 | Delete or demote to test-only; fix docs claim | §1, §7.3 | 1 |
| `evaluation/keyframe_eval.rs` | 118–144, 188–200 | Structured speed integration; retire tuple path | §7.5/7.7 | 3 |
| `clip_eval/source_time.rs` | 49–63 | Build CurveKeyframes, structured call | §7.5 | 3 |
| `mask_anim.rs` | 164–193 | Ease path-keyframe vertex interpolation | §7.6 | 3 |
| `audio/automation.rs` | ~130–136, ~160–380 | Document exception OR route through authority (D3); delete dead table | §1 | 1 |
| `project_state.rs` | 158–173 | Drop `#[allow(dead_code)]` post-Phase-3 | §6 | 3 |
| `snapshot-canonicalize.ts` | 110 | Resolve `outgoing_interpolation` into `interpolation` at emit time (defensive; Rust resolves too) | defense-in-depth | 3 |
| docs | various | Addendum **after** phases land | honesty | 6 |

---

## 11. Open decisions for the owner (blocking)

| # | Decision | Options | Recommendation |
|---|---|---|---|
| D0 | How does TS get the easing code? | (a) Generated TS twin from Rust formulas (checked into repo; CI diff-gate) (b) Keep hand-mirrored TS (verifiable via shared fixture only) (c) napi/WASM call into Rust from TS (heaviest; best single-source) | **(a)** — cheapest true single-source without new runtime deps |
| D1 | Spring semantics | (a) Real underdamped damped harmonic oscillator (`1 - e^{-ζωₙt}(cos ω_d t + (ζ/√(1−ζ²)) sin ω_d t)`), mass meaningful, endpoint-exact (b) Keep mapping; rename label to "Elastic Settle ≈"; remove mass slider | **(a)** — one rational formula, mass finally real; changes exported output for all spring segments (call it out in release notes) |
| D2 | Velocity/Acceleration modes | (a) Analytic derivatives, ms units (b) Delete modes | **(a)** if you need the graphs; **(b)** if you don't. No middle ground. |
| D3 | Audio automation exceptions | (a) Route presets through authority too (end of linear downgrade) (b) Keep + document (freq Hz exponential, preset→linear) | **(a)** for consistency; **(b)** if Web Audio parity is the hard requirement — must be a written exception, not a comment |
| D4 | Bounce `decay`/`count` params | (a) Implement (parametric bounce is doable: `n1`/`d1` scaled) (b) Remove sliders | **(b)** — parametric bounce is not a standard curve; shipping it would be inventing a third system |

---

## 12. What this plan deliberately does not do

- No VCS KeyframeAdapter changes (capability/scope/schema duplication) — separately tracked, out of scope.
- No `use-keyframe-store` architectural rewrite — accepted debt; only rAF throttling of native mirror writes.
- No motion-presets (Remotion) work — separate subsystem, export-blocked, needs its own decision.
- No UI redesign of the curve tab beyond the correctness of what's drawn.
- No migration of persisted projects — easing id strings are stable; output changes only where formulas get
  fixed (spring, endpoint guards). A migration is not needed; behavior notes go in the release changelog.

---

## 13. Suggested execution order

**Phase 0 → Phase 1 → Phase 2 → Phase 3 → Phase 4 (D2 decision) → Phase 5 → Phase 6 → Phase 7.**
Each phase ends with the parity fixture green and a one-page acceptance report — never before.

---

*Appendix A — verification artifacts to produce:* `specs/fixtures/easing-golden.json`, regenerated TS twin
`apps/editor-ui/src/features/editor/curves/easing.generated.ts`, deleted `curve-evaluator.ts`,
`docs/system_INFO/KEYFRAME_EASE_AUTHORITY_ADDENDUM_2026-11-XX.md` post-landing report.
