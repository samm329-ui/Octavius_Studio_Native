# Migration Report -- Gate 2 (Canonical Project and Audio-Session Ownership)

**Date:** 2026-11-15 . **Scope:** persisted projects and the audio-session representation . **Conclusion: no migration of any user project is required or performed by this Gate.**

## Why nothing migrates

Gate 2 defines the ownership contract around the *existing* document model. The document already carries every piece of the audio session; the Gate changes **how the code treats it**, not its shape:

- **Project format**: unchanged (`Project` struct, bare TS-shaped JSON file format, `version: 1`). Octavius is the source of truth before and after.
- **Clips/tracks/effects**: unchanged. No rename, no re-order, no field introduction, no backfill.
- **Automation**: unchanged references (`project.keyframes`, `effect.{id}.{param}`).
- **Processor parameters**: unchanged Param IDs/ranges/defaults; the Gate-4 adapter gained measurement-only `__` injection but no persisted format changes.
- **Envelope**: the legacy `{schemaVersion}` envelope still loads (Case 2 path in `octavius_format::decode`); the versioned envelope remains supported with `TooNew` rejection (Case 1).

## What migration machinery exists and is used (and what is deliberately not)

- **Present contracts of the future** _specified but not applied_: `decode` Case 1 has a `MIGRATIONS` table keyed by `ver` -> each version step. Gate 2 does not extend it: there is no new schema version to migrate *to*.
- **Zero projects rewritten** -- the report stays on this side of "never silently overwrite or discard existing project data".
- **Rollback**: unchanged native VCS/recovery snapshots (`octavius_vcs_trigger_recovery_snapshot`) persist pre-change project state; loading keeps working from any on-disk project saved by any build honoring the Case 1/2/3 rules.

## Instructions this Gate enforces vs. features that remain out of scope

| Aspect | Owner | Status after Gate 2 |
| --- | --- | --- |
| Project file format | unchanged | no migration, verified by fingerprint tests |
| Migration code | `MIGRATIONS` chain in `octavius-format` | untouched, empty relative to this change |
| Backup mechanism | VCS recovery snapshot | untouched |
| Rollback | load old projects | verified with the in-repo fixture; legacy-envelope acceptance asserted |
| New schema version | none | would require its own explicitly approved Gate-8-scale change |

## Risks recorded, not fixed (require owning decisions before users hit them)

1. **Unknown top-level keys are dropped on re-save by older builds** (D-G2-5 / persistence-contract.md, "What does NOT have a guaranteed round trip"). The fix is a project-wide `flatten` audit -- a deliberate design step, not a drive-by here.
2. **Unknown enum literals** (e.g. `Track.type`) fail loads loudly rather than degrading. The fix (fallback arms) is a semantic migration; not performed.
3. **`duration_ms == 10_000` default of freshly-created sequences** is a pre-existing property of `create_empty_project`; new sequences default to 10 s -- untouched by this Gate, flagged for the Gate 7 UI work.

## Acceptance for migration safety

- No user project is read, rewritten, or normalized by these changes (the tests only write and read fresh temp fixtures).
- No in-place upgrade step exists in the Gate-2 code path; `load_*` functions are pure decoders.
- The existing test `rust/engine/crates/octavius-app/src/persistence_ops.rs::round_trip_preserves_audio_effects_with_full_parameters_and_bypass` passes unchanged (run for this Gate, see `test-results.md`).
