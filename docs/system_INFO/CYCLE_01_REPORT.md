# CYCLE 01 REPORT — Effects registry direct conversion (root report)

## What was done
Transcribed the complete TS video-effects registry (`video-editor/src/features/editor/data/video-effects.ts`,
`VIDEO_EFFECTS` L1687-1697) into the native UI registry (`rust/engine/crates/octavius-app/src/inspectors.rs`):
46/46 entries with TS-exact kind/name/category/controls/defaults/min/max/animatable/select-options,
plus TS-exact `gpu_capable` flags (`GPU_CAPABLE_EFFECTS`) and `disabled` flags
(`DISABLED_EFFECT_CATEGORIES`: distort, stylize, all film-impact — grayed out, old projects still render).

## Cycle stats
- NODES DISCOVERED: 6 (E-01/E-02/E-03, T-01, A-01, F-01)
- NODES IMPLEMENTED: 1 (E-01)
- NODES VERIFIED: 0 (E-01 is BEHAVIOR_CHECK; visual parity rides with E-02)
- TESTS ADDED: 4 (`registry_exhaustion_video_effects`, `gpu_flags_match_ts_gpu_capable_list`,
  `disabled_categories_match_ts_product_decision`, `key_controls_transcribed_with_ts_defaults`)
- TESTS PASSED: all — lib 10/10, inspectors 4/4, gui_workflow 3/3, timeline 1/1, export 20/20
- TESTS FAILED: 0 (one transient failure root-caused and fixed, see below)
- VISUAL CHECKS: 0 (pending E-02)
- BEHAVIOR CHECKS: 1 (registry/disable/lookup semantics match TS)
- REGRESSIONS: 0 (`cargo check` on `apps/desktop` green)
- NEW DEPENDENCIES: 0 (no new crates; `options` field added to `EffectControl`)
- MISSING COUNT: transitions/audio/caption registries (queued T-01/A-01/F-01)
- STUB COUNT: 0 added, 0 removed
- UNWIRED COUNT: 1 (E-02 browser wiring)
- NEXT GRAPH NODE: T-01 (transition registry) — or E-02 browser wiring if UI priority dictates

## Bugs found and fixed (with evidence, not guesses)
1. `blurriness` vs `bluriness`: byte dump proved the value is ASCII `bluriness` (9 bytes, single r)
   while the old test literal used double-r. TS line 350 and `ner-evaluation/src/types.rs:608` both
   use single-r. Fixed registry + test to TS-exact spelling. Other crates' tests use param keys
   opaquely (engine is key-agnostic) — left untouched.
2. Removed invented `crop` effect (no `kind: "crop"` in TS; crop = `crop-modal/`, node N11).
3. Fixed `tint` keys to `mapBlack/mapWhite/tintAmount` and restored missing
   `repeatEdgePixels` on `gaussian-blur` (was 2 controls, TS has 3).

## Files changed
- `rust/engine/crates/octavius-app/src/inspectors.rs` (rewritten registry + tests)
- `rust/engine/crates/octavius-app/tests/inspectors.rs` (TS-exact key spelling)
- `docs/native/CONVERSION_GRAPH.md` (created), `docs/native/CHECKPOINTS/cycle-01.md` (created)

## Checkpoint
`docs/native/CHECKPOINTS/cycle-01.md` — E-01 BEHAVIOR_CHECK, visual pending E-02.
