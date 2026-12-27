# Immediate delete after razor split uses local clip IDs

**Defective in the controlled interaction.** The [mounted toolbar run](toolbar-razor-native.log) presses C to activate Razor, C again to split clip `a` at 1,000 ms, then Delete immediately. The native split commits and its saved/reopened clips have UUIDs. The optimistic TypeScript split creates different IDs. Delete sends those local IDs, so the native receipt is `noOp`. Reconciliation then restores the native clips in the UI. The requested deletion does not persist.

The test mounts the production toolbar and provider, routes through the production dispatch facade to registered Tauri MockRuntime commands, and saves/reopens the native project. It controls the timing of the second action. It does not measure the window in the packaged desktop application. Physical presentation is unverified.

## First incorrect boundary

`engine/commands/part_02.ts::splitClip` does not supply `temporaryIds`. The TypeScript split reducer generates IDs with `nanoid`, and the native split reducer independently generates UUIDs. The native fenced dispatcher can return split ID mappings when temporary IDs are supplied. The ordinary facade records the receipt but does not apply an ID mapping to this split. A subsequent command built from the optimistic selection can therefore refer to IDs absent from the native store. The no-op receipt and subsequent resynchronization are downstream consequences.

## Correction specification

Use a single explicit identity contract for split results. Reuse the existing temporary-ID and receipt facilities where appropriate, and reconcile the local clips, selection, linked groups and queued commands before subsequent edits use them. Qualify linked splits as well as single clips. Avoid silently treating a rejected follow-up edit as successful.

Test immediate delete, move, trim and undo after a split, delayed receipts, failed splits and project switches. Compare IDs and windows in the local projection, native store, evaluated result and reopened project. Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --toolbar` from the repository root.

## Native contract check

The [mapped split IPC test](split-identity-native-ipc.log) supplies temporary IDs
through registered Tauri MockRuntime dispatch. It verifies both authoritative
IDs, identical mappings on transaction replay, deletion using the authoritative
right ID, and persistence after reopening. This demonstrates the existing native
contract can support the proposed correction for this single-clip case. The
production toolbar has not been changed or validated with that correction.
Run the isolated test with `--fenced --low-memory --split-identity`.
