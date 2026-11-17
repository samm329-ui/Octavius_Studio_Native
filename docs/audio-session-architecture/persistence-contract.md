# Persistence Contract -- Canonical Audio Session (Gate 2)

**Date:** 2026-11-15 . **Scope:** saving/loading Octavius projects with audio-session content . **Companion tests:** `rust/engine/crates/octavius-audio-session/tests/gate2.rs` + `rust/engine/crates/octavius-app/src/persistence_ops.rs` tests

## The file format (unchanged)

| Path | Writer | Reader acceptance |
| --- | --- | --- |
| **Bare TS-shaped project** (current) | `octavius-format/encode_project_file` -> atomic write (fsync via `atomic_write`) | all three decode cases |
| Envelope `{format, schema_version, generator, project}` (previously used) | _not written anymore_ | `decode` Case 1 (with migration gates -- TooNew/TooOld/MIGRATIONS) |
| Legacy envelope `{schemaVersion, project}` (older native builds) | _legacy accepted, never written_ | `decode` Case 2 (TooNew enforced) |
| `load_project_from_value` (in-memory boot hydrate) | n/a | same acceptance as file path |

The persisted document is **never rewritten** by Gate 2 (no mass migration, no normalization pass, no reordering). Save does not alter content.

## Atomicity & crash safety

`save_project_to_file` -> `save_project_atomic` -> `atomic_write`: writes to a temp sibling and renames. Readers never see a half-written project. The native VCS recovery snapshot (`octavius_vcs_trigger_recovery_snapshot`, pre-existing) is the recovery mechanism -- unchanged.

## Round-trip guarantees (verified, not asserted)

Observed across a battery of synthetic but representative fixtures (see `test-results.md`):

1. **Bare project -> file -> load**: tracks, clips, effects (order, ids, kinds, params, bypass flags), automation keyframes referenced from clips, markers, assets registry, transitions, pairing links -- all survive.
2. **Two-generation stability**: second save/load is fingerprint-identical to the first (no serialization drift).
3. **Legacy envelope -> file -> load**: identical audio fingerprint for content.
4. **Content equality** for the hand-built fixture is demonstrated via `audio_fingerprint` and `video_fingerprint` (FNV-1a over canonical JSON of each subset).

## What does NOT have a guaranteed round trip (documented honestly, by design)

1. **Unknown top-level keys** -- the `Project` model has no `flatten` catch-all for unknown fields (serde default drops them). A project written by a newer Octavius build with new top-level keys will load in older builds, and re-saving in the older build will **silently omit those keys**. Forward compatibility today is provided only at the **envelope** level (Case 1 TooNew). Migration plan: a one-time, explicitly-scoped model change (not this Gate) must add `#[serde(flatten)] extra: Map<String,Value>` style catch-alls before this class of risk is user-visible -- tracked as D-G2-5.
2. **Envelope `schema_version` > CURRENT** -- loudly rejected, project untouched. The current build requires `schema_version <= CURRENT_SCHEMA_VERSION` and `>= OLDEST_SUPPORTED_SCHEMA`.
3. **Malformed effect params** -- `params` that is not a JSON object loads fine (serde default for `AppliedEffect.params` is `serde_json::Value` passthrough) but the adapter/chain resolution reports `InvalidChain`.
4. **Unknown enum literals** -- e.g. unknown `track_type` strings fail the `Track` deserialize loudly (the field has no #[serde(other)] fallback). This fails the *load*, not spot-silently; it is the incumbent behavior; changing it would be a semantic migration, not a Gate 2 fix.
5. **Automation lanes** are keyframe registry values (sub-document); round trip equality holds (tested explicitly, `automation_lane_references_survive_roundtrip`). GUI-side lane **content migration** is still future work -- old projects keep theirs.

## Crash-window behavior

During a save, a crash can leave a half-written file visible to a reader **only if the rename never completed** (it always either happened or it didn't -- atomicity holds). A reader that loads too-new content (newer build wrote it) gets `TooNew` -- no data loss, no silent default. A reader that gets corrupt JSON gets `FormatError::Corrupt` -- error message names the problem, the loaded project is **never** half-applied (in-memory decode either succeeds completely or fails before any `replace_project`).

## Backup & recovery

Unchanged: native VCS recovery snapshot mechanism (`octavius_vcs_current_state` / `octavius_vcs_save_version` / `octavius_vcs_trigger_recovery_snapshot` -- pre-existing, out of scope). Gate 2 does not add backup tooling.

## What writers will produce after Gate 2

Byte-shape unchanged for the same project state. No new envelope keys are written by the native shell. The `docs/audio-session-architecture/` docs are documentation; they are not embedded into the project schema.
