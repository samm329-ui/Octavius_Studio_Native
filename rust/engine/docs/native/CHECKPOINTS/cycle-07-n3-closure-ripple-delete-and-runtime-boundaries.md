# Migration Checkpoint

## Chunk

N3 closure — `RIPPLE_DELETE` command contract and runtime-ref boundary audit

## Source Files

- `video-editor/src/features/editor/engine/engine-core.ts`
- `video-editor/src/features/editor/engine/commands.ts`
- `video-editor/src/features/editor/engine/ripple-delete/index.ts`
- `video-editor/src/features/editor/engine/ripple-delete/intervals.ts`
- `video-editor/src/features/editor/engine/ripple-delete/scope.ts`
- `video-editor/src/features/editor/engine/ripple-delete/plan.ts`
- `video-editor/src/features/editor/engine/ripple-delete/apply.ts`
- `video-editor/src/features/editor/engine/ripple-delete/relationships.ts`
- `video-editor/src/features/editor/engine/ripple-delete/transitions.ts`
- `video-editor/src/features/editor/engine/ripple-delete/ui-state.ts`
- `video-editor/src/features/editor/engine/transition-overlap.ts`
- `video-editor/src/features/editor/engine/trim-logic.ts`
- `video-editor/src/features/editor/engine/selectors.ts`
- `video-editor/src/features/editor/engine/engine-hooks.ts`
- `video-editor/src/features/editor/engine/preview-cache-middleware.ts`
- `video-editor/src/features/editor/engine/clip-time.ts`
- `video-editor/src/features/editor/player/player.tsx`
- `video-editor/src/features/editor/hooks/use-timeline-events.ts`
- `video-editor/src/features/editor/hooks/use-keyframe-playback.ts`
- `video-editor/src/features/editor/store/use-store.ts`
- `video-editor/src/features/editor/scene/interactions.tsx`
- `video-editor/src/features/editor/player/composition.tsx`
- `video-editor/src/features/editor/timeline/timeline.tsx`
- `video-editor/src/features/editor/hooks/useRippleDelete.ts`
- `video-editor/src/features/editor/ai/tools/clip-ops-tools.ts`
- `video-editor/tests/ripple-delete.test.ts`

## Native Files

- `rust/engine/crates/octavius-core/src/commands.rs`
- `rust/engine/crates/octavius-core/src/reducer.rs`
- `rust/engine/crates/octavius-core/src/ripple_delete.rs`
- `rust/engine/crates/octavius-core/src/lib.rs`
- `docs/native/COMMAND_INVENTORY.json`
- `docs/native/COMMAND_PARITY_MATRIX.md`
- `docs/native/RUNTIME_REF_BOUNDARIES.md`
- `docs/native/MIGRATION_AUDIT.md`
- `docs/native/CONVERSION_GRAPH.md`
- `docs/native/IMPORT_TREE.md`
- `tools/migration/extract-command-inventory.cjs`
- `tools/migration/generate-command-matrix.cjs`

## TTR Results

Converted:

- No `ripple-delete` module was emitted directly from the actual source without
  dialect adaptation.

Failed:

- Actual `src/features/editor/engine/ripple-delete/intervals.ts` failed TTR
  validation on `TSAsExpression`.
- The remaining real ripple modules are larger and depend on `Project`, `Clip`,
  `Transition`, `Map`/`Set` semantics, browser-style object iteration and JSON
  keyframe objects, all outside the currently supported TTR dialect.
- An adapted intervals candidate still failed TTR on the exported type
  declarations.

Adapted:

- The interval/retention math was reimplemented from the source contract in
  Rust.
- Scope, plan, relink, transition and UI-state behavior were manually ported
  after actual TTR compatibility failed.
- TS behavior was used as authority for all decisions; no behavior was inferred
  from the command name.

## Functionality

### RIPPLE_DELETE

Implemented:

- TS wire contract:
  `RIPPLE_DELETE { regions, scope, preserveLinkedSync }`.
- Factory `ripple_delete(regions, scope, preserveLinkedSync)`.
- Canonical all-unlocked and selected-track scopes.
- Locked-track protection and linked-companion protected-track warnings.
- Linked-sync implicit track inclusion, except locked companions.
- Frame-snap interval normalization.
- Interval sorting, adjacent merge, reversal normalization.
- Fully deleted, single-segment trimmed and multi-segment split clips.
- Downstream cumulative displacement.
- Playback-rate-compensated source trim mapping.
- Linked A/V split relinking:
  - uniform linked split groups share a new group per segment;
  - mismatched split counts unlink;
  - unlinked originals remain unlinked.
- Track `clipIds` rebuild from effective/affected tracks.
- Keyframe partitioning and clip-local offset remapping for trimmed and split
  clips.
- Transition deletion and shrink-to-fit handling using the TS transition
  interval/handle model.
- Marker time/end-time ripple.
- Playhead behavior:
  - downstream displacement;
  - inside-deletion move to post-ripple region start;
  - content/sequence clamp after apply.
- Selection behavior:
  - deleted clips removed;
  - split originals replaced by split pieces;
  - surviving selected clips retained.
- Empty-gap ripple without intersecting clip content.
- Stale-plan guard and validation errors.
- No-op history rule:
  reducer returns false when no semantic change exists.
- History:
  command is undoable and restores the pre-mutation project snapshot.
- `EDIT_MUTATION_COMMANDS` classification now exists as
  `is_edit_mutation_command`.

Not marked complete:

- No UI dispatch wiring for ripple commands.
- Preview-cache middleware invalidation is not wired natively; it will be part
  of N5/store integration.

### Runtime refs

`SET_PLAYER_REF` and `SET_SCENE_MOVEABLE_REF` were not converted to serializable
Rust commands. Their behavior, lifetime, consumers, browser dependency, minimum
native interface and owning subsystem are documented in
`docs/native/RUNTIME_REF_BOUNDARIES.md`.

Status for both: `BLOCKED_BY_NATIVE_BOUNDARY`.

## Tests

New focused ripple parity tests:

- interval normalization, boundary non-overlap and displacement
- single-track delete/shift
- partial overlap and split
- playback-rate trim compensation
- multiple-region cumulative displacement
- selected-track exclusion
- all-unlocked multi-track
- locked-track protection
- linked A/V split/relink
- linked sync pulled into selected tracks
- locked linked partner protection
- empty gap ripple
- later overlapping clip trimmed rather than shifted by full duration
- playhead after and inside deletion
- marker time/end-time ripple
- selection retention/split behavior
- transition removal on deleted region
- keyframe segment partitioning
- undo/redo
- command wire payload shape
- confirmation policy

Tests executed:

- `cargo test -p octavius-core`
- `cargo test --workspace`

Results:

- `octavius-core`: `47 passed; 0 failed`
- workspace: still fails `navbar_rail_and_media_icons_rasterize`
  (`left: 145`, `right: 900`).

Baseline failure:

- Desktop snapshot-height failure is not attributed to N3 because:
  - N3 tests are pure `octavius-core` command/state tests,
  - the failing test exercises the Slint shell rasterizer,
  - it predates this checkpoint as the previously recorded desktop failure,
  - native files used by N3 do not participate in shell geometry.
- The native repo is untracked relative to the parent Git repository, so a
  clean pre-change workspace test could not be run from this checkout.
- The failure remains explicit; unrelated desktop rendering code was not
  modified or suppressed.

## Wiring

Native modules connected:

- `octavius_core::ripple_delete`
- `EditorCommand::RippleDelete`
- `reduce(EditorCommand::RippleDelete)`
- `is_edit_mutation_command(EditorCommand::RippleDelete)`

UI actions connected:

- None yet.
- No timeline context menu/keyboard ripple handler has been added to native
  desktop UI.
- No native player/scene runtime handles were injected through fake commands.

## Parity Audit

Passed:

- Actual AST command inventory now verifies:
  - 85 TS union commands
  - 85 TS reducer cases
  - 98 exported factories
  - 98 factory command emissions
  - 83 Rust variants/reducer handlers
- Every TS command has a status:
  - COMPLETE: `RIPPLE_DELETE`
  - BLOCKED_BY_NATIVE_BOUNDARY:
    `SET_PLAYER_REF`, `SET_SCENE_MOVEABLE_REF`
  - DIVERGENT: `UNDO`, `REDO` (120-step native history vs TS 10)
  - PARTIAL: 80 commands
- Additional factory entries are fully explained:
  - LOAD_PROJECT 0
  - SET_LAYOUT 8
  - UPDATE_CLIP 4
  - UPDATE_EFFECT 5
  - all other factory-bearing commands 1
  - total 98
- RIPPLE_DELETE behavior passes the focused test suite above.

Still open:

- Per-command payload and reducer source audit for 80 PARTIAL commands.
- Native action dispatch/history wiring.
- Preview cache and playback mutation side effects.
- Native runtime handle boundary for player refs.
- Native scene interaction controller boundary.
- History depth divergence.
- Desktop snapshot-height baseline failure.

## Completion

N3: **INCOMPLETE**

`RIPPLE_DELETE`: **COMPLETE as a command/reducer contract, not UI-wired**

Runtime reference commands: **BLOCKED_BY_NATIVE_BOUNDARY**
