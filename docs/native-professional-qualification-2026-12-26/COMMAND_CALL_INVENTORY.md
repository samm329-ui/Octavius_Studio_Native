# Direct command call inventory

The [source scan](inventory-command-calls.cjs) links direct imported factory calls and literal command arguments to the Rust variant and reducer arm where found. The [call sites](command-call-sites.jsonl) contain 576 candidates across 84 command names. The [coverage map](command-call-coverage.json) includes all 122 entries in the earlier syntactic command index, with 38 having no direct call found by this scan.

The scan covers editor UI source outside tests and command factory definitions. It resolves imported names by convention and does not prove lexical binding, dispatch, visibility or runtime execution. Re-export chains, indirect callbacks, dynamic commands and other import paths may be missed. Counts describe this scan, not a complete control qualification.

The reducer is one possible owner. `COPY_SELECTION`, `PASTE_AT_PLAYHEAD`, `CUT_SELECTION` and the effect clipboard commands are consumed by `octavius-app/src/dispatch.rs:295–307`. Undo and redo use the store history methods at `dispatch.rs:669–685`; the reducer explicitly declines those commands. `SET_SCENE_MOVEABLE_REF` appears in a TypeScript factory without a matching native variant in this index. The scene calls the local store setter at `scene/interactions.tsx:260`; the dispatch facade identifies the command as UI-only. Preserve the gesture controller ownership when reviewing the factory.

Use the [panel register](PANEL_QUALIFICATION.md) and [symbol traces](CONTROL_SYMBOL_TRACES.md) to follow individual interactions. Verify the receipt, native state, evaluated result and persisted value for each enabled control.
