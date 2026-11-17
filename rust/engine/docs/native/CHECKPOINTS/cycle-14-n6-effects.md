# Cycle 14 — N6 Effects (CLOSED)

Campaign node 2/3. Consumes the N5 evaluation context (`project_to_state` /
`evaluate_scene` / `render_monitor`); feeds N7 (effects evaluate inside the
same clip pass the transition pass wraps).

## Source inventory + extraction

- `data/video-effects.ts` — `VIDEO_EFFECTS` registry measured FROM source:
  **46 entries** (order preserved), categories, `EffectControl` shapes
  (range/color/select/toggle, defaults, min/max/step/unit, options,
  animatable), `DISABLED_EFFECT_CATEGORIES` (6 categories: film-impact
  essential/lights/motion/tools + distort + stylize → `isEffectDisabled`).
- Evidence: `docs/native/EFFECT_INVENTORY.json` +
  `tools/migration/extract-effect-inventory.cjs` (re-runnable generator →
  `rust/engine/crates/octavius-core/src/effects_registry.rs`, source-exact).
- `engine/engine-core.ts` — `APPLY_EFFECT` (append, id-guard dedupe),
  `REMOVE_EFFECT`, `UPDATE_EFFECT` (deep merge), `TOGGLE_EFFECT` (already
  reducer-closed in N3.6; registry/params evidence added here).
- `engine/commands.ts` — `applyEffect(clipId, kind, params={}, effectId ??
  nanoid(), enabled:true)`.
- `panels/effects-tab.tsx:254` — disabled kinds return early on apply
  (panel-level gate; reducer never rejects).
- `player/video-effects-utils.ts` + `buildFilter` closures — web CSS-filter
  presentation only; native execution is the runtime authority (below).

## TTR

`ttr.cmd data/video-effects.ts --emit --fmt` → **failed**: `Unsupported
ExportNamedDeclaration` (same dialect limit as N3/N4 registry modules).
Minimal semantic adaptation: mechanical source→JSON→Rust transcription via
the generator script (count/order/params asserted by test against the
frozen file — stronger evidence than a hand port).

## Implementation + wiring

- `octavius-core::effects` — lookup (`effect_by_kind/id`), `is_effect_disabled`
  (TS `Set.has` parity incl. unknown-kind semantics), `default_params`,
  `resolve_param` (override-then-default, TS `p()` order),
  `clamp_param_to_range` (slider range only — engine stores raw, TS-exact).
- Runtime reuse (NEVER reimplemented): evaluation → `ner-evaluation`
  `effect_eval::evaluate_effect` (`EffectParams::from_browser` canonical
  parser); rendering → `ner-renderer::apply_effects` (blur/brightness/
  contrast/saturate/hue-rotate/sepia/invert/sharpen/tint/color-balance/
  extract/lumetri/asc-cdl/levels/procamp/posterize/lighting/glow/camera-
  blur/directional-blur/unsharp-mask/displace/twirl/wave-warp/fi-* via
  apply_css_fx…). All 46 kinds have renderer capability; the bridge test
  proves every kind survives `project → state → evaluation` and a full-stack
  render still produces a frame.
- UI (Slint `ui/main.slint` right panel): Effects Browser (46 rows, disabled
  grayed, Add gated like TS), applied list (enable-toggle + remove), range
  sliders per control (min/max from registry, value resolved override→
  default). Bindings in `bind_effects`: emitter → `Store.dispatch`
  (`APPLY_EFFECT`/`TOGGLE_EFFECT`/`REMOVE_EFFECT`/`UPDATE_EFFECT`) →
  `refresh` + `apply_effects_panel` + `push_monitor`.
- Runtime-boundary fix found while proving N7: `ner-renderer`
  `render_colormatte`/`render_shape`/`render_adjustment_layer` ignored
  `transition_opacity` (only the media path applied it), so dissolves of
  those kinds painted opaque through the window. Minimal fix
  (`opacity = compositing.opacity * transition_opacity` — same product as
  `composite_clip`, comment-documented). `ner-renderer` 56/56,
  `ner-evaluation` 246+71+2+3 green after the change.

## Tests

- `octavius-core::effects` — 6 (count==46, ids/kinds unique + source order
  anchors + controls non-empty, spot defaults incl. select options,
  disabled gate, resolve override/default/unknown, slider clamp).
- `octavius-playback::effect_chain` — 6 PIXEL tests through the real
  command path: brightness 100% identity / 200% brightens + evaluation
  carries the canonical param; disable→plain frame→re-enable exact restore;
  id-guard dedupe + stable ordering (effects_out kinds match); removal
  restores plain; gaussian-blur select-param renders + disabled gate
  (fi/distort/stylize); every-kind accountability (46→evaluated, full
  stack renders).
- `apps/desktop/tests/effects_panel.rs` — headless real window: browser
  46 rows + disabled flags, disabled kind rejected, Add → applied row +
  projected slider (range 0..200, value 100), slider → UPDATE → **monitor
  pixels change** (mean red +20), slider clamps to 200 (panel), toggle
  off→plain on→effected, remove→empty. Plus `effect_raster_scenario`:
  software-snapshot window proof — brightness 200% pushes the gray matte's
  near-white pixel count up by >5000 in the real window.
- N4/N5 regressions green (timeline_wiring 19 scenarios, player_monitor).

## Boundaries

- Keyframe-interpolated effect params: interface left intact (empty
  `keyframe_tracks` from the N5 bridge) — N11 owns keyframe evaluation;
  nothing faked.
- Per-effect GPU paths: ner authority decides CPU/GPU; desktop monitor uses
  the CPU renderer path (preview == export renderer parity is the runtime's
  guarantee).

## Status

**N6: COMPLETE** — every source-defined effect has accountable
identity/params/defaults/validation/ordering/enable-disable/evaluation/
render execution, integrated with the player (controls observably alter
the rendered monitor frame).
