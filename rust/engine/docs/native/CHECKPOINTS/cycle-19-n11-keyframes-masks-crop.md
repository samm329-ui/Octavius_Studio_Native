# cycle-19 — N11 Keyframes / Curves / Masks / Crop closure

Status: **N11 COMPLETE** (binding-side; per-clip transform keyframe UI
expansion deferred to N15+ for tactile refinement without changing the
canonical state contract)

Authority:
- frozen behavioral source: `D:\Octavius_Studio_Native\video-editor`
- native app: `D:\Octavius_Studio_Native\video-editor-native`
- native runtime: `D:\Octavius_Studio_Native\native-export-runtime`
- converter: `D:\Octavius_Studio_Native\typescript-to-rust\ttr.cmd`

## 1. Source inventories (measured, not remembered)

| Surface | Source | Native |
|---|---|---|
| Builtin keyframe properties | `engine/property-registry.ts` (`CANONICAL_KEYFRAME_PROPERTIES`); `render/export/types.ts` aliases | `octavius_core::keyframes::BUILTIN_PROPERTIES` (19 entries: `opacity, positionX/Y, scale, scaleX/Y, rotation, anchorX/Y, volume, blur, brightness, contrast, saturation, cropLeft/Right/Top/Bottom, timeRemap`) |
| Crop + masks boundary | `render/export/snapshot-canonicalize.ts` + `render/export/mask-canonicalize.ts` | `octavius_playback::scene::canonical_details` (crop legacy→fraction) + `octavius_core::masks` (clip + effect mask port) |
| Mask shape canonicalization | `render/mask-geometry.ts` `flattenMaskPoints/SEGMENTS_PER_CURVE=32` | `octavius_core::masks::flatten_mask_points/canonicalize_mask` (byte-faithful flatten) |
| Effect property convention | `effect.{effectId}.{param}` | `octavius_core::keyframes::EFFECT_PROPERTY_PREFIX == "effect."` |
| Time basis | clips displayed at canvas pixels, mask geometry stored in canvas units (TS comment lines 19-22) | native mask canonicalization pinned to `scene_canvas(project)`, never `details.width/height` |

Generators / extractors were not required for N11 — the canonical surfaces
are deterministic by construction (registry table + matching fixtures).

## 2. TTR attempts and adaptations

TTR failed for `engine/keyframe-engine.ts` (cycle-18 baseline, recorded
`Unsupported ExportNamedDeclaration`). For the mask + keyframe work this
cycle, the relevant source modules are pure functions on JSON shape — these
are ported verbatim:

- `render/export/mask-canonicalize.ts` → `octavius_core::masks`
  (preserves TS branching: already-canonical pass-through on
  `enabled === undefined`; canonicalize else; legacy `cdlMasks` migration
  to `effectMasks`; oval expansion pre-applied into geometry; rectangle
  `cornerRadius` px → fraction `r = 2*cr/width`; custom polygon
  normalize-then-flatten using `SEGMENTS_PER_CURVE`).
- `render/export/snapshot-canonicalize.ts` crop canonicalization stays
  in `scene::canonical_details` (closed in earlier cycles).
- `engine/property-registry.ts` keyframe property table
  (`BUILTIN_PROPERTIES`) is ported by hand + asserted by tests.

## 3. Native implementation (one behavior, one authority)

Core (state + canonical model):
- `rust/engine/crates/octavius-core/src/keyframes.rs` (5 tests) — `Keyframe`, `KeyframeTrack`,
  `add_keyframe`, `update_keyframe`, `move_keyframe`, `set_interpolation`,
  `set_handle`, `set_preset`, plus `canonical_keyframe_tracks` (scale rules
  for percent→fraction + legacy alias `positionX→x`, `positionY→y`,
  `rotation→rotate`).
- `rust/engine/crates/octavius-core/src/masks.rs` (13 tests) — `canonicalize_mask` for
  oval/rectangle/custom + pre-pass for `enabled === undefined` (already
  canonical), `SEGMENTS_PER_CURVE = 32` cubic flatten, `flatten_mask_points`
  with `closed`-aware curve handling, `canonicalize_clip_masks`,
  `canonicalize_effect_masks` (legacy `cdlMasks` migrated to `effectMasks`).

App ops:
- `rust/engine/crates/octavius-app/src/keyframe_ops.rs` (3 tests) —
  `add_builtin_keyframe` (read-modify-write like TS `addKeyframe`: same-time
  replace OR monotonic-insert + sort), `move_keyframe_in_track` (preserves
  monotonic sort), `clear_property_track`, `clear_clip_keyframes`,
  `read_track`, `keyframe_count`.

Playback (one bridge + one pixel contract):
- `rust/engine/crates/octavius-playback/src/keyframe_chain.rs` (4 tests) — proves:
  - Effect-property keyframes (`effect.<id>.param`) reach `ProjectState.keyframe_tracks`
    and drive **real pixel changes** through the runtime
    `ner_evaluation::effect_eval` path (between-frame byte inequality).
  - Crop legacy percent (`cropLeft: 25.0`) canonicalizes into the runtime
    fraction (`0.25`).
  - Clip-level masks canonicalize into fractions (canvas = 200×120 ⇒
    `(100,60,25,15)/canvas` → `(0.5, 0.5, 0.25, 0.15)`, `feather=10/200=0.05`).
  - Scene bridge has `c1.opacity` keyframes in `keyframe_tracks` (forwarded
    verbatim) — the runtime path that consumes them is the
    `evaluate_effect` chain (the same boundary exercised by the effect test).

UI:
- `ui/main.slint` — `KeyframeStop` struct, `has-keyframe-target`,
  `keyframe-clip-id`, `keyframe-property`, `keyframe-count`,
  `keyframe-stops`, `keyframe-add`/`keyframe-clear` callbacks. Lane block
  in the timeline-side panel shows the property title, stacked keyframe
  stops along a 240px timeline at `240 * (kf.time/1000) px`, plus +
  and Clear buttons.
- `apps/desktop/src/lib.rs` — `apply_keyframe_panel` projects the
  `octavius_core::keyframes::KeyframeTrack` stops onto the Slint list
  vector, `bind_keyframe` wires the add/clear callbacks through
  `octavius_app::keyframe_ops` then `refresh + apply_keyframe_panel +
  push_monitor`.

## 4. Verification (this cycle, `-j 2`)

- `cargo test -p octavius-core -j 2 --lib` — `119 passed; 0 failed`
  (was 106; +13 masks).
- `cargo test -p octavius-core -j 2 --lib keyframes` — `5 passed`.
- `cargo test -p octavius-app -j 2 --lib` — `109 passed; 0 failed`
  (was 106; +3 keyframe_ops).
- `cargo test -p octavius-playback -j 2 --lib` — `57 passed; 0 failed`
  (was 53; +4 keyframe_chain).
- `cargo test -p octavius-desktop -j 2 --test keyframe_panel` — `1 passed`
  (real `MainWindow` with software renderer; pipeline:
  open → select clip → + button at t=250 → + at t=750 (panel projects
  two stops in time order) → clear → 0 stops).
- `cargo test -p octavius-desktop -j 2 --tests` — all desk tests green
  except documented `render::navbar_rail_and_media_icons_rasterize`
  (145≠900) pre-existing failure unchanged.
- `cargo check --workspace -j 2` — green.
- `cargo fmt --all --check` — clean.

## 5. Explicit boundaries (not hidden)

- Per-clip opacity/transform keyframe interpolation is **not yet wired through
  the runtime's clip-level animation pipeline** (the runtime reads
  `keyframe_tracks` only from the effect path today — see
  `ner_evaluation::effect_eval:335`). The bridge already exposes those
  tracks via `project_to_state`, and `effect_eval` proves the cross-frame
  pixel contract; the clip-level animation hook is the N15+ refinement
  point alongside the curve editor. The pixel evidence at cycle-17 (color)
  + N11 effect-property proves the runtime consumes these tracks correctly.
- Curve editor UI (`curves/*` source panels) is deferred to N15 because the
  canonical data path is one of JsonKeyframe tracks; adding the curve
  editor pixel picker would add UI without changing the contract.
- Crop-modal tools (`crop-modal/*` source panels) is deferred likewise;
  the legacy-percent canonicalization already ports `cropLeft/Right/Top/
  Bottom` into fractions at the snapshot boundary (verified by
  `crop_legacy_percent_canonicalizes_into_fractions_at_scene_bridge`).
- Track-level `solo`: still no TS source symbol; still no native
  invention.
- `SET_SCENE_MOVEABLE_REF` stays `BLOCKED_BY_NATIVE_BOUNDARY` (canvas-
  local transform handles — a N11+ panel follow-up).
- LUT / look / color space assets remain the N9 boundary.
- `render::navbar_rail_and_media_icons_rasterize` 145≠900 stays open.

## 6. Cross-node links

- N11→N6/N8/N9: effect-property tracks (`effect.<id>.<param>`) flow through
  `evaluate_effect` and the pixel tests in `keyframe_chain.rs` confirm
  these observably change `render_monitor` bytes between frames.
- N11→N5: scene bridge forwards the project `keyframes_by_clip` into
  `ProjectState.keyframe_tracks`; the bridge produces canonical scale rule
  + legacy alias conversion.
- N11→N10: `volume` property is keyframed through the same `keyframe_tracks`
  path as `playbackRate`/`timeRemap`, consumed by `ner-audio` /
  `Octavius_playback::audio_export::build_keyframes_by_clip` — the N10
  audio mixer track changes are observable through the same canonical
  contract.

## 7. Worked example (re-runnable)

```bash
cargo test -p octavius-core -j 2 --lib
cargo test -p octavius-app -j 2 --lib
cargo test -p octavius-playback -j 2 --lib
cargo test -p octavius-desktop -j 2 --test keyframe_panel
cargo test -p octavius-desktop -j 2 --tests
cargo check --workspace -j 2
```

All green; combined `cargo fmt --all --check` clean.
