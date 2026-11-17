# Migration Checkpoint

## Chunk

N3.1 — command contract and state/reducer behavior subchunk

## Source Files

- `video-editor/src/features/editor/engine/engine-core.ts`
- `video-editor/src/features/editor/engine/commands.ts`
- `video-editor/src/features/editor/engine/trim-logic.ts`
- `video-editor/src/features/editor/engine/transition-overlap.ts`
- `video-editor/src/features/editor/engine/tests/trim-logic.test.ts`

## Native Files

- `rust/engine/crates/octavius-core/src/commands.rs`
- `rust/engine/crates/octavius-core/src/reducer.rs`
- `docs/native/COMMAND_INVENTORY.json`
- `docs/native/COMMAND_PARITY_MATRIX.md`
- `docs/native/MIGRATION_AUDIT.md`

## TTR Results

Converted:

- No N3.1 command file was directly lowered by TTR without dialect failure.

Failed:

- `commands.ts` — TTR rejects top-level/import shape and unsupported `unknown`
  command payloads.
- `engine-core.ts` — TTR rejects top-level runtime store statements and
  unsupported TypeScript unions/types.
- `trim-logic.ts` — TTR rejects `export const`, tuple returns, and unsupported
  union forms.

Adapted:

- Command inventory and payload shapes were extracted directly from the actual
  TypeScript AST.
- The TS command contract was mechanically represented in Rust with exact
  `type` strings and payload field names.
- TS source behavior was manually adapted to Rust only where TTR could not
  lower the construct; reducer behavior was ported from the TS source text.

## Functionality

Implemented in this subchunk:

- Web command contract now has `82` of `85` TS reducer commands represented in
  native Rust command variants and reducer handlers.
- Fixed previously existing divergences:
  - `DELETE_CLIP` now uses TS payload `clipIds: string[]`.
  - `DELETE_CLIP` expands to the whole linked group and removes linked
    keyframe tracks.
  - `UPDATE_TRACK` now uses TS typed optional fields.
  - `UPDATE_CLIP` now uses TS optional payload fields:
    `details`, `transform`, `display`, `trim`, `name`, `appliedEffects`.
  - `UPDATE_EFFECT` now deep merges effect params like TS.
  - `SET_SCROLL` now uses TS payload names `scrollX`/`scrollY`.
  - history exclusion now follows TS dispatch rules:
    only `SET_EXPORT_STATE`, `SET_SELECTION`, `SET_PLAYHEAD`, `UNDO`, `REDO`.
- Migrated state commands:
  - markers, uploads, folders, media assets, modal visibility, fonts
  - background, timeline visibility, playback rate, marks
  - crop target/area/src/element/state and clear crop
  - export state with TS undefined/null presence semantics
  - folder state
  - rotoscope panel/position/clip flags/text-behind
  - audio graph panel/position
  - global grading deep merge
  - keyframe track/remove/clear
  - segment cache apply/invalidate
  - guide overlay merge
  - transition update patch
  - unmerge clip behavior
- Migrated edge-trim behavior:
  - soft/hard recovery bounds
  - minimum clip length
  - left/right anchor semantics
  - linked AV sync
  - downstream ripple across all tracks
  - transition shrink-to-fit behavior
  - regression cases converted from `trim-logic.test.ts`

Not implemented:

- `RIPPLE_DELETE`
- `SET_PLAYER_REF`
- `SET_SCENE_MOVEABLE_REF`
- complete factory surface for every migrated command
- native UI dispatch wiring for command actions

Blocked:

- `SET_PLAYER_REF` and `SET_SCENE_MOVEABLE_REF` require the native playback and
  scene runtime object boundary (`octavius-playback`/Slint/wgpu refs), not a
  serializable project mutation. These must not be faked with JSON `unknown`.
- `RIPPLE_DELETE` depends on the ripple planner modules:
  `engine/ripple-delete/*`. Porting these requires preserving plan validation,
  ripple moves, linked sync, transition/marker updates and UI plan feedback.
  It is the next N3 subchunk target.

## Tests

Tests added:

- command wire tag tests for several new commands
- `delete_clip_payload_matches_ts_clip_ids_array`
- `delete_clip_command_expands_to_whole_link_group`
- `command_state_updates_match_ts_fields_and_defaults`
- `upload_folder_media_and_font_state_preserve_order_and_relink_rules`
- `optional_export_and_crop_state_fields_follow_ts_undefined_semantics`
- `keyframe_segment_cache_and_guides_mutate_state_like_ts`
- `update_effect_params_deep_merge_like_ts`
- `update_transition_shallow_patch_preserves_untouched_transition_fields`
- `unmerge_clip_restores_children_order_and_selection`
- `trim_edge_soft_recovery_clamps_to_insertion_bounds`
- `trim_edge_full_recovery_reaches_master_source`
- `trim_edge_left_ripple_moves_head_and_keeps_downstream_anchored`
- `trim_edge_right_ripple_shifts_all_downstream_clips_across_tracks`
- `trim_edge_syncs_linked_audio_to_same_source_delta`
- `trim_edge_shrinks_touching_transition_but_never_grows_it`
- `trim_edge_left_reveal_never_produces_negative_display`

Tests executed:

- `cargo test -p octavius-core`
- `cargo check --workspace --all-targets`
- `cargo test --workspace`

Results:

- `octavius-core`: `34 passed; 0 failed`
- `octavius-app`: `42 passed; 0 failed`
- desktop UI tests:
  - color picker: `3 passed`
  - icons: `5 passed`
  - kit: `20 passed`
  - render: `1 passed; 1 failed`

Known failing unrelated test:

- `navbar_rail_and_media_icons_rasterize` failed with snapshot height `145`
  instead of expected `900`. This test does not use the command registry and
  the native repo is currently untracked in git, so it could not be compared
  against a clean pre-change commit. It must remain an explicit failure and be
  investigated before declaring the native application integrated.

## Wiring

Native modules connected:

- `octavius_core::commands::EditorCommand` now carries the migrated command
  contract.
- `octavius_core::reducer::reduce` now handles the migrated commands.

UI actions connected:

- None yet. The native shell currently has no dispatch call for these command
  families. Wiring must come only after command behavior parity for the
  subsystem is verified.

## Parity Audit

Passed:

- 82/85 TS reducer command families are represented and handled in Rust.
- Payload field names and wire tags for commands tested serialize with TS
  naming.
- State mutation behavior for the N3.1 command families is covered by tests.
- Edge trim behavior is covered by tests derived from the web source.

Failed:

- Workspace render test failure described above.
- `RIPPLE_DELETE`, `SET_PLAYER_REF`, `SET_SCENE_MOVEABLE_REF` are not implemented.

Divergences:

- Native history retains the pre-existing approved `120`-step depth while TS
  has `10`; the current command exclusion rule was corrected to the TS
  dispatch rule, but the depth remains an explicit prior plan divergence.
- Several pre-existing Rust helper behaviors remain in place for clip
  operations not covered by this N3 subchunk (notably move/split insertion and
  sequence refresh behavior), and must be audited in a later exact reducer pass.
- TTR did not directly convert N3.1 sources; this subchunk therefore used
  AST-derived contract extraction plus manual minimal behavior porting.

## Known Issues

- The command registry is not complete: `RIPPLE_DELETE` and runtime ref
  commands remain open.
- No UI command wiring exists yet; a Rust command that compiles and has a
  reducer handler is still only a behavioral module, not a complete product
  feature.
- The pre-existing desktop render contract test currently fails in this
  environment with a `145x1600` snapshot height instead of `900x1600`.

## Completion

INCOMPLETE

