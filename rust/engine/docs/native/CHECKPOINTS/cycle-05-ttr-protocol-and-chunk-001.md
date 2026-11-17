# Migration Checkpoint

## Chunk

Chunk 001 — silence type contracts

## Source Files

- `video-editor/src/features/editor/engine/silence-types.ts`

## Native Files

- `rust/engine/crates/octavius-core/src/silence_types.rs` (new)
- `rust/engine/crates/octavius-core/src/lib.rs` (module registration)
- `docs/native/MIGRATION_GRAPH_RAW.json` (new; AST dependency graph)
- `docs/native/MIGRATION_GRAPH_SUMMARY.md` (new; generated dependency summary)
- `docs/native/MIGRATION_MANIFEST.csv` (new; machine-readable checklist)
- `docs/native/TTR_COMPATIBILITY_ENGINE.json` (new; actual TTR scan)
- `docs/native/TTR_COMPATIBILITY_SELF_CONTAINED.json` (new; actual TTR scan)
- `docs/native/IMPORT_TREE.md` (updated with AST graph and chunk evidence)
- `docs/native/CONVERSION_GRAPH.md` (updated with first strict TTR checkpoint)

## TTR Results

Converted:

- `src/features/editor/engine/silence-types.ts`

Failed:

- 66 of 67 files in the transitive `src/features/editor/engine/**` closure.
- 150 of 155 self-contained TS files fail TTR lowering without dialect
  adaptation.

Adapted:

- TTR harness adaptation: virtual crate entry and root resolution so the tool
  can be driven against the frozen repository without adding files to it.
- TTR Windows path adaptation: module resolver normalizes `\` to `/` before
  POSIX module resolution.
- TTR module-name adaptation: non-Rust module path characters such as `-` and
  `.` are normalized to `_`.
- TTR prelude adaptation: root-level anonymous union enums are included in the
  generated crate prelude.
- Manual source-to-Rust adaptation: generated `silence-types` Rust was adapted
  to native serde naming conventions and string union values while preserving
  the TS field names, optional-field JSON behavior, numeric fields, and enum
  string values.

## Functionality

Implemented:

- Typed silence contracts: `SpeechIsland`, `GapRegion`, `ModeConfig`,
  `SilenceAnalysisResult`, `PreviewRegion`, `CutPlan`,
  `AutoCutSilenceInput`, `FadeConfig`, `TrimPosition`, `AnalysisMode`.

Not implemented:

- Silence detection algorithm in `silence-detection.ts`.
- Re-threshold algorithm in `silence-rethreshold.ts`.
- Apply/cut command behavior in `silence-apply.ts`.
- Native UI state and panel wiring.

Blocked:

- The remaining TTR-incompatible files are not converted yet. Each must be
  processed as a dependency-safe chunk with either TTR lowering or a documented
  minimal dialect adaptation.

## Tests

Tests added:

- `silence_types::tests::silence_result_json_uses_web_field_names_and_string_unions`
- `silence_types::tests::optional_speech_cache_roundtrips_and_is_omitted_like_json_stringify`

Tests executed:

- `cargo test -p octavius-core silence_types::tests`
- `cargo test -p octavius-core`

Results:

- Silence contract tests: `2 passed; 0 failed`.
- Full `octavius-core` test suite: `18 passed; 0 failed`.

## Wiring

Native modules connected:

- `rust/engine/crates/octavius-core/src/silence_types.rs` is registered as
  `octavius_core::silence_types`.

UI actions connected:

- None yet.

## Parity Audit

Passed:

- TS field names serialize as camelCase JSON.
- TS union string values serialize exactly: `natural_pause`, `transitional`,
  `dead_air`, `speech`, `keep`, `remove`, `aggressive`, `balanced`,
  `conservative`.
- Optional `energyDb` and `windowTimeMs` fields are omitted when absent and
  round-trip when present.

Failed:

- None for the converted data-contract surface.

Divergences:

- TTR emitted invalid Rust for module path names containing `-` or `.`; this
  was fixed in the converter harness.
- TTR emitted root-level anonymous union enums without crate prelude imports;
  this was fixed in the converter harness.

## Known Issues

- The strict TTR pipeline is now operational, but the installed converter does
  not directly accept most production TypeScript in the web editor. The next
  migration chunks must begin with a compatibility report and a minimal
  adaptation plan for each failing file group.
- N3 command parity is not complete. Actual source AST scan shows 85 TS
  reducer command strings versus 40 native command variants. The missing command
  families must be migrated in dependency-safe chunks, not by adding a second
  engine.

## Completion

INCOMPLETE
