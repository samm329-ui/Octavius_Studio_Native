# Checkpoint cycle-09 — N3.6 core implementation and test closure

## TTR policy applied

TTR remains the first conversion attempt for applicable TypeScript source.
Direct TTR checks during this batch failed loudly, so manual minimal
adaptations were used with tests as the parity gate:

- `engine-core.ts --check`: `Unsupported module '.../media/types.ts' is outside the entry's directory (imports may not escape the crate root) (the dialect does not implement this yet)`
- `transition-overlap.ts --check`: `Unsupported ExportNamedDeclaration (the dialect does not implement this yet)`

No React/TSX presentation code was translated. Behavior behind commands was
ported; JSX/browser objects were not.

## Source files examined

- `video-editor/src/features/editor/engine/engine-core.ts` (helpers, reducer cases, store dispatch, `createEmptyProject`)
- `video-editor/src/features/editor/engine/commands.ts` (factories, clamp/normalization rules)
- `video-editor/src/features/editor/engine/transition-overlap.ts` (handle/clamp helpers)

## Rust files changed

- `video-editor-native/rust/engine/crates/octavius-core/src/reducer.rs`
- `video-editor-native/rust/engine/crates/octavius-core/src/commands.rs`
- `video-editor-native/rust/engine/crates/octavius-core/src/model.rs` (empty-project sequence duration `0.0` -> `10_000.0` to match TS `createEmptyProject`)
- `video-editor-native/rust/engine/crates/octavius-core/src/selectors.rs` (tests now create the required track)

## Commands completed (implementation + command-level tests)

All 39 cycle-08 `IMPLEMENTATION_INCOMPLETE` commands:

- `ADD_CLIP`, `ADD_FOLDER`, `ADD_MARKER`, `ADD_MEDIA_ASSET`, `ADD_TRACK`,
  `ADD_UPLOAD`, `APPLY_EFFECT`, `APPLY_TRANSITION`, `CLEAR_ALL`, `CLONE_CLIP`,
  `CLONE_CLIP_TO_NEW_LANE`, `INSERT_TRACK_ABOVE`, `INSERT_TRACK_BELOW`,
  `LINK_CLIPS`, `MERGE_CLIPS`, `MOVE_CLIP`, `MOVE_FILE_TO_FOLDER`,
  `MOVE_MARKER`, `REMOVE_FOLDER`, `REMOVE_KEYFRAME_TRACK`, `REMOVE_MARKER`,
  `REMOVE_TRACK`, `REMOVE_TRANSITION`, `RENAME_FOLDER`, `SET_CANVAS`,
  `SET_CLIP_LABEL`, `SET_FONTS`, `SET_FPS`, `SET_GLOBAL_GRADING`, `SET_LAYOUT`,
  `SET_MARK_IN`, `SET_MARK_OUT`, `SET_PLAYHEAD`, `SET_SCROLL`, `SET_ZOOM`,
  `SPLIT_CLIP`, `TRIM_CLIP`, `UPDATE_CLIP`, `UPDATE_MARKER`

All 26 cycle-08 `TEST_INCOMPLETE` commands now have observable command-level
evidence, including the comprehensive `simple_state_commands_have_observable_parity_evidence`
and `remaining_n36_gaps_have_direct_parity_evidence` tests.

Key behavioral corrections:

- `MOVE_CLIP` moves only the named clip, validates target track group, allows
  negative starts, and no longer shifts linked siblings or refreshes duration.
  The old `link_group_moves_by_same_delta` test was replaced with the TS-exact
  `move_clip_moves_only_the_named_clip_and_validates_track_group`.
- `SPLIT_CLIP` splits whole link groups with left/right group ids, linear trim,
  `(1)`/`(2)` names, keyframe partition/shift, track append order, and selection.
- `CLONE_CLIP` / `CLONE_CLIP_TO_NEW_LANE` create type-numbered lanes with
  `(copy)` clips, cloned keyframes, and clone selection.
- `MERGE_CLIPS` implements TS adjacency/type/effect guards and compound-clip
  construction.
- `APPLY_TRANSITION` uses the TS parameter payload with same-track,
  duplicate-pair, overlap, placement, handle, clamp, id, and telemetry rules.
- `APPLY_EFFECT` duplicates are no-ops; effect commands no longer maintain
  `effect_ids`.
- `REMOVE_TRANSITION` clears outgoing `details.transition`.
- `ADD_CLIP`/`ADD_TRACK`/`REMOVE_TRACK`/`CLEAR_ALL`/`SET_CANVAS` and all
  project/UI clamp/guard semantics match TS, including `clampPlayheadToContent`,
  zoom lower bound without upper bound, negative scroll preservation, mark
  clamps, empty-label clearing, null-preserving layout, and explicit-null
  grading preservation.
- `UPDATE_CLIP` / `TRIM_CLIP` no longer refresh sequence duration.
- Native command factories now cover the TS factory surface, including
  `set_fps` clamping, `applyEffect(kind, params, effectId?)`, full
  `applyTransition` options, 8 `SET_LAYOUT` emitters, transform/details
  convenience builders, upload/folder/media/font/marker/keyframe/playback
  factories.

## Commands remaining

```text
COMPLETE: 1 (RIPPLE_DELETE, command-contract level)
PARTIAL: 80
  WIRING_INCOMPLETE: 79 (behavior + tests exist; no native dispatch yet)
  DEPENDENCY_NOT_MIGRATED: 1 (LOAD_PROJECT)
DIVERGENT: 2 (UNDO, REDO — intentional native history architecture)
BLOCKED_BY_NATIVE_BOUNDARY: 2 (SET_PLAYER_REF, SET_SCENE_MOVEABLE_REF)
```

## Tests

- `cargo check -p octavius-core --all-targets`: pass.
- `cargo test -p octavius-core`: `55 passed; 0 failed`.
- Interim failures during the batch were source-derived test corrections, not
  regressions: orphan-clip setups, linked-move expectations, split/delete id
  expectations, and the empty-project duration default.
- `cargo test --workspace` was not rerun in this batch; the known unrelated
  desktop render failure (`navbar_rail_and_media_icons_rasterize`, `145` vs
  `900`) remains recorded and untouched.

## Wiring status

No native action/UI layer dispatches `EditorCommand` yet (`apps/` has no
`EditorCommand` consumer). Wiring is the remaining N3 work and belongs to the
N3.5 action-dispatch bridge, not to panel redesign. No UI was polished or
restructured in this batch.
