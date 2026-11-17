# cycle-17 — N9 Color workspace / Lumetri / Scopes closure

Status: **N9 COMPLETE**

Authority:
- frozen behavioral source: `D:\Octavius_Studio_Native\video-editor`
- native app: `D:\Octavius_Studio_Native\video-editor-native`
- native runtime: `D:\Octavius_Studio_Native\native-export-runtime`
- converter: `D:\Octavius_Studio_Native\typescript-to-rust\ttr.cmd`

## 1. Source inventories (measured, not remembered)

| Surface | Source | Measured |
|---|---|---|
| Lumetri modules | `engine/lumetri-types.ts` | 7 modules |
| Input LUT options | `engine/lumetri-types.ts` | 12 `INPUT_LUT_OPTIONS` |
| Creative look options | `engine/lumetri-types.ts` | 11 `CREATIVE_LOOK_OPTIONS` |
| Color space options | `engine/lumetri-types.ts` | 5 `COLOR_SPACE_OPTIONS` |
| Numeric clamps | `engine/lumetri-types.ts` | 38 clamp entries |
| Grading bridge paths | `panels/color-workspace/grading-bridge.ts` | flat↔nested PATH_MAP + auto-apply |
| Scope capture width | `panels/video-scopes/compute-scopes.ts` | `CAPTURE_WIDTH=320` |
| Waveform | `compute-scopes.ts` | `320×256` Uint16 |
| RGB parade | `compute-scopes.ts` | 3× waveform planes |
| Histogram | `compute-scopes.ts` | `4×256` Uint32 |
| Vectorscope | `compute-scopes.ts` | 8192 Float32, `U=0.492(B-Y)`, `V=0.877(R-Y)` |

Generator (source-exact, re-runnable):
- `tools/migration/extract-lumetri-inventory.cjs` → `docs/native/LUMETRI_INVENTORY.json` → generated `rust/engine/crates/octavius-core/src/lumetri_registry.rs`

Parity tests assert native registry == source JSON for module count/order,
LUT/look/space option counts, and all 38 clamp min/max/default entries. The
generator transcribes the frozen file verbatim (same approach as the N8 data
modules, which fail the strict TTR dialect on `ExportNamedDeclaration`).

## 2. Native implementation (one behavior, one authority)

- `rust/engine/crates/octavius-core/src/lumetri.rs` — `defaults()`, `translate_path`
  (grading-bridge PATH_MAP port), `deep_get`, `set_nested_patch`, `flatten`,
  `clamp_params` (all 38 clamps enforced on every write), `module_reset_patch`,
  RGB/hue curve point get/patch, `RGB_CURVE_CHANNELS=4`,
  `HUE_CURVE_CHANNELS=5`, `LumetriControl` numeric/bool control lists with
  `label_for_path`. 8 unit tests.
- `rust/engine/crates/octavius-core/src/scopes.rs` — `CAPTURE_WIDTH=320`, `ScopeData`
  (`320×256` waveform, parade, `4×256` histogram, 8192-float vectorscope),
  `compute_scopes` captures `320×180` and grades in Rec.709 with the source
  `U/V` coefficients. 6 unit tests.
- `rust/engine/crates/octavius-playback/src/color_chain.rs` — 9 pixel tests on a
  4-quadrant color chart proving each control family changes rendered bytes:
  exposure, contrast, temperature, saturation, highlights/shadows/whites/
  blacks (each distinct), creative (vibrance/faded/sharpen/tints), color
  wheels, vignette, RGB master + hueVsSat curves, HSL key, and scope
  peak/histogram/vectorscope totals. No RGB-curves→brightness simplification:
  curves evaluate through the runtime Lumetri path.
- `rust/engine/crates/octavius-app/src/color_ops.rs` — `selected_clip_id`, `effect_for`,
  `ensure_effect` (`apply_effect lumetri-color` with source defaults),
  `update_path` (`translate_path` + `apply_deep_set` + full `clamp_params`),
  `update_curve`, `reset_all`/`reset_module`. 3 tests.
- `rust/engine/crates/octavius-playback/src/scene.rs` — `render_monitor` extended plus
  `render_monitor_with_providers(&HashMap<String,Arc<dyn FrameProvider>>)`
  so N12 media frames flow through the same graded monitor path.
- `ui/main.slint` — `ColorControlEntry`/`ColorCurvePointEntry`, color target
  properties, `color-rgb/hue-channels`, `scope-*` totals, 10 color callbacks,
  tabbar `Color` button, `right-tab=="color"` panel (RGB/Hue channel buttons,
  add/remove/set point, bool toggles, numeric sliders, scope totals).
- `apps/desktop/src/lib.rs` — `TextUi` extended with
  `rgb_curve_channel`/`hue_curve_channel`/`curve_mode`, `apply_color_panel`
  (numeric/bool controls + curve points + `set_color_*` + `compute_scopes` at
  playhead), `bind_color` (10 callbacks, every control dispatches then
  `push_monitor`), `refresh` order text→effects→transitions→color.
- `apps/desktop/Cargo.toml` — dev-dependency `octavius-playback` (path) so
  integration tests drive the real evaluation bridge.
- `apps/desktop/tests/color_panel.rs` — headless `TestingBackend` proof:
  `ColorMatte #d07070` clip `0–1000ms` on `v1`, select `matte`,
  `bind_timeline/player/effects/transitions/text/color`, `refresh` +
  `apply_*` + `push_monitor`; asserts `right_tab=="color"`,
  `color_target_id=="matte"`, `!has_color_effect` pre-apply,
  `color_controls>=30`, `color_bool_controls>=10`, `scope_waveform_peak>0`,
  `scope_red_total>0`; `color_number basicCorrection.light.exposure 2.0` →
  effect present and monitor checksum changes; saturation `0.0` desaturates;
  RGB curve add/set `(64,192)`/remove round-trips; `color_reset` restores
  exposure `0.0`. Initial failure (missing selection dispatch) was fixed by
  dispatching `set_selection(vec!["matte"])` — recorded, not hidden.

## 3. Verification (this cycle, `-j 2`)

- `cargo check -p octavius-desktop -j 2` — green (runtime warnings only).
- `cargo test -p octavius-core -j 2 --lib` — `100 passed; 0 failed`.
- `cargo test -p octavius-app -j 2 --lib` — `103 passed; 0 failed`.
- `cargo test -p octavius-playback -j 2 --lib` — `41 passed; 0 failed`.
- `cargo test -p octavius-desktop -j 2 --test color_panel` — `1 passed`.
- `cargo test -p octavius-desktop -j 2 --test text_panel` — `1 passed` (no N8 regression).
- `cargo fmt -p octavius-core -p octavius-app -p octavius-playback -p octavius-desktop` — clean.
- `Cargo.lock` delta is legitimate: `ner-snapshot` path dep recorded for `octavius-core`.

## 4. Explicit boundaries (not hidden)

- Lumetri `inputLut`/`look`/`colorSpace` option lists are state-only: the
  runtime ships no LUT/look assets and no LUT-application pass, so selecting
  them stores the choice without fake grading. Real LUT evaluation is an
  N13-adjacent runtime gap, recorded here.
- `SET_SCENE_MOVEABLE_REF` stays `BLOCKED_BY_NATIVE_BOUNDARY` → N11.
- Media `FrameProvider` map stays empty until N12; waveform/peaks for media
  await N10/N12; audio `cpal` sink is N10.
- Pre-existing unrelated failure unchanged:
  `render::navbar_rail_and_media_icons_rasterize` (`145≠900`).

## 5. Cross-node links

- N9→N6: `ensure_effect` reuses the N6 `apply_effect` gate (disabled kinds
  still apply/render).
- N9→N11: curve points and graded params are keyframe-addressable through
  the N8 `canonical_keyframe_tracks` foundation; keyframe UI is N11.
- N9→N13: `render_monitor_with_providers` is the same graded path export
  will consume; scope totals give export a preview-parity oracle.
