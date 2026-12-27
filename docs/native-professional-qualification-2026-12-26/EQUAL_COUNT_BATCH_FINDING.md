# Replacing a clip can fail while closing a local batch

**Defective.** The [mounted overwrite run](source-mounted-range.log) first inserts a 0–400 ms audio clip, then overwrites the same interval. The local projection contains the replacement ID. Native state and the reopened project retain the original ID. The browser reports `TypeError: Cannot read properties of undefined (reading 'appliedEffects')` from `EngineStore.endBatch`. No second native batch begins, and the Source Monitor error field remains clear.

The [independent store reproduction](verify-equal-count-batch.ts) and [log](equal-count-batch.log) reproduce the exception for both add-first and delete-first replacement. Adding without replacing is a passing control. Run `node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-equal-count-batch.ts` from `apps/editor-ui`.

## First incorrect boundary

`engine/engine-core/store.ts::endBatch` checks that the clip counts match, then finds a changed ID by scanning the after-state. It reads the corresponding before and after clips without checking that both exist. A replacement preserves the count while changing the ID set. The before clip for the new ID is undefined. The batch throws before history completion. In `panels/source-monitor/source-edit.ts`, the call to `endBatch` is in the local batch's `finally`, before the native replay's error handling. The native overwrite never starts in this run.

## Correction specification

Restrict the effect-parameter shortcut to a single existing clip whose identity is present in both snapshots. Use the full snapshot history path for changes to the clip ID set. Ensure a failed local batch finalization cannot leave an uncommitted projection appearing successful. Reuse the existing transaction reconciliation owner for native rejection and project switches.

Test replacement in both command orders, same-ID edits, additions, deletions, linked clips, undo and redo. For mounted overwrite, compare local, native, evaluated and reopened IDs and windows, then test native failure and recovery. The loopback run does not establish actual WebView2 delivery or physical playback.
