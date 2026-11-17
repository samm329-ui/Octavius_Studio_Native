# Migration Checkpoint

## Chunk

N3 second-level PARTIAL audit and behavioral dependency mapping

## Source Files

- `video-editor/src/features/editor/engine/engine-core.ts`
- `video-editor/src/features/editor/engine/commands.ts`
- `video-editor/src/features/editor/engine/ripple-delete/*`
- `video-editor/src/features/editor/engine/transition-overlap.ts`
- `video-editor/src/features/editor/engine/trim-logic.ts`
- `video-editor/src/features/editor/engine/selectors.ts`
- `video-editor/src/features/editor/engine/engine-hooks.ts`
- `video-editor/src/features/editor/engine/preview-cache-middleware.ts`
- `video-editor/src/features/editor/engine/clip-time.ts`
- `video-editor/src/features/editor/player/player.tsx`
- `video-editor/src/features/editor/hooks/use-timeline-events.ts`
- `video-editor/src/features/editor/hooks/use-keyframe-playback.ts`
- `video-editor/src/features/editor/hooks/useRippleDelete.ts`
- `video-editor/src/features/editor/store/use-store.ts`
- `video-editor/src/features/editor/scene/interactions.tsx`
- `video-editor/src/features/editor/player/composition.tsx`
- `video-editor/src/features/editor/timeline/timeline.tsx`
- `video-editor/src/features/editor/ai/tools/clip-ops-tools.ts`
- all TS commands whose factory/reducer behavior was audited

## Native Files

- `rust/engine/crates/octavius-core/src/commands.rs`
- `rust/engine/crates/octavius-core/src/reducer.rs`
- `rust/engine/crates/octavius-core/src/ripple_delete.rs`
- `rust/engine/crates/octavius-core/src/history.rs`
- `rust/engine/crates/octavius-core/src/model.rs`
- `apps/desktop/src/main.rs`
- `apps/desktop/src/lib.rs`
- `apps/desktop/tests/render.rs`
- `docs/native/COMMAND_INVENTORY.json`
- `docs/native/COMMAND_PARITY_MATRIX.md`
- `docs/native/PARTIAL_COMMAND_AUDIT.json`
- `docs/native/N3_PARTIAL_DEPENDENCY_MAP.md`
- `docs/native/RUNTIME_REF_BOUNDARIES.md`
- `docs/native/MIGRATION_AUDIT.md`
- `docs/native/CONVERSION_GRAPH.md`

## TTR Results

- No new TS file was successfully lowered directly in this checkpoint.
- The second-level audit was AST/source-based rather than assuming TTR output
  represented behavior.
- The actual ripple-delete TTR probe continues to fail on the frozen source
  dialect (`TSAsExpression`).

## Functionality

Audited all 80 PARTIAL commands.

Classification counts:

- `IMPLEMENTATION_INCOMPLETE`: 39
- `TEST_INCOMPLETE`: 26
- `WIRING_INCOMPLETE`: 14
- `DEPENDENCY_NOT_MIGRATED`: 1

The audit explicitly distinguishes:

1. missing or incorrect reducer behavior
2. missing observable command tests
3. correct reducer behavior but no native dispatch
4. future subsystem dependencies

Major actual behavior gaps discovered:

- `MOVE_CLIP`: Rust moves linked siblings; TS moves only the named clip and
  validates target-track group compatibility.
- `SPLIT_CLIP`: Rust does not split linked groups, assign split group ids,
  rename halves, partition keyframes or update selection as TS does.
- `CLONE_CLIP` / `CLONE_CLIP_TO_NEW_LANE`: Rust does not create the required new
  lane, track numbering/ordering or clone keyframes.
- `MERGE_CLIPS`: Rust reducer is a placeholder; TS merge behavior is local and
  can be ported.
- `LINK_CLIPS`: TS `< 2` no-op guard absent.
- `APPLY_EFFECT`: TS duplicate apply is a no-op; Rust overwrites.
- `APPLY_TRANSITION`: Rust stores a supplied transition; TS validates,
  deduplicates, rejects overlap and clamps duration.
- `CLEAR_ALL`: Rust only removes clips; TS resets broader project state.
- `SET_PLAYHEAD`: TS clamps to sequence/content; Rust only floors at zero.
- `SET_ZOOM`: TS lower-bounds only; Rust introduces a different upper bound.
- `SET_SCROLL`: TS preserves negative values; Rust clamps them.
- `SET_FPS`: TS factory clamps 1..120; Rust has no factory normalization.
- `UPDATE_CLIP`, `TRIM_CLIP`, `ADD_CLIP`: Rust has extra sequence-duration
  refresh not present in the TS reducer.
- Several commands lack native factory functions despite TS factories being part
  of the 98-command surface.

History divergence:

- Native command dispatch remains no-op, matching TS reducer.
- Native desktop calls History directly, matching TS UI behavior.
- Native depth is intentionally 120 vs TS 10.
- Native redo restores snapshots; TS redo replays commands and can regenerate
  nondeterministic IDs.
- Classification: intentional native architecture divergence, not a missing
  handler.

Runtime reference boundaries:

- `SET_PLAYER_REF`: requires native playback/media-clock controller.
- `SET_SCENE_MOVEABLE_REF`: requires native scene selection/Moveable controller.
- Both remain explicitly blocked; no serializable fake was introduced.

## Tests

Test-quality result:

- `cargo test -p octavius-core`: 47 passed.
- The test count is meaningful for ripple/edge-trim/state families but does not
  yet cover 85 command families.
- Several existing tests encode non-TS behavior, notably linked clip movement.
- Some tests assert broad families while individual command mutations remain
  unobserved.

No arbitrary tests were added solely to increase the count in this checkpoint.

Desktop render baseline:

- `navbar_rail_and_media_icons_rasterize` still fails with `left = 145`,
  `right = 900`.
- Confirmed unrelated to the command contract/reducer work: it tests Slint
  shell snapshot geometry, while native currently dispatches no `EditorCommand`.
- No unrelated rendering code was modified.

## Wiring

- No UI panel wiring was started.
- No native command dispatch loop was added.
- No runtime player or Moveable controller handle was introduced.

## Parity Audit

All 85 TS commands now have an explicit disposition:

- 1 COMPLETE at command-contract level.
- 80 PARTIAL, each second-level classified in `PARTIAL_COMMAND_AUDIT.json`.
- 2 DIVERGENT (`UNDO`, `REDO`).
- 2 BLOCKED_BY_NATIVE_BOUNDARY.

No command was silently dropped.

N3 remains **INCOMPLETE** because the dependency map identifies concrete core
implementation gaps that should be closed before moving to later engine
subsystems or UI panels.

## Completion

INCOMPLETE
