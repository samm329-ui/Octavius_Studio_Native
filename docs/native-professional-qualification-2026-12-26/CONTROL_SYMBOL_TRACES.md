# Control symbol traces

The [symbol trace](control-symbol-traces.jsonl) revisits all 1,482 indexed JSX
event attributes against the current files. Run the following from the repository
root with the editor's installed TypeScript dependency.

```powershell
node --expose-gc --max-old-space-size=768 docs/native-professional-qualification-2026-12-26/trace-control-symbols.cjs
```

The script uses the TypeScript checker for local declarations, follows named
imports and direct object returns, and resolves simple Zustand selectors and
`getState()` members. It records call locations and paths, command factories,
native command literals and source locations. For identified project commands
it joins the Rust variant to its match arm in `reducer/reduce.rs`. The
[run log](control-symbol-run.log) records the counts.

The [prop trace](control-symbol-prop-traces.jsonl) expands 67 child callback
origins through their identified JSX callers. It includes custom callback
attributes outside the DOM-event inventory and follows further indexed prop
forwarding for up to three levels. Eleven caller paths reached a project
factory or native command. Component identity and forwarding remain candidates
until the actual rendered component and callback are established.

The [keyboard trace](control-symbol-keyboard-traces.jsonl) covers 32 literal
listener/registration sites and nine `useShortcut` calls. All 41 handler
expressions were located. It records source guards for focus, key and modifier
conditions where recognizable. The global listener in `hooks/use-shortcuts.ts`
looks up a dynamic registry and runs with capture enabled. The hook's wrapper
also checks text targets and prevents defaults for selected combinations.
Conflicting listeners, runtime mounting, rebindings and focus ordering require
separate execution evidence.

127 attributes reached a command factory in the bounded trace. The 26 distinct
project commands found have a Rust reducer arm. 45 attributes reached a native
command literal. 1,461 traces contain at least one unresolved call and 70 hit
the traversal limit. These counts overlap. Unresolved calls include ordinary
browser methods, external functions and dynamic application state. A trace can
contain both a resolved command and unresolved calls.

For example, `transition-panel.tsx:203` reaches `updateParam`, the local
dispatch wrapper and `updateTransition` in `engine/commands/part_03.ts:112`.
The command is `UPDATE_TRANSITION`, with the native arm at
`rust/engine/crates/octavius-core/src/reducer/reduce.rs:410`. The hook and
dispatcher path is also recorded. The mutation, evaluated pixels, displayed
frame and reopened project require the separate checks in
[workflow traces](WORKFLOW_TRACES.md).

This is source-level candidate reachability. It follows conditional callbacks
and may include calls that are not executed for a given event. It does not
resolve arbitrary dynamic imports, dependency injection, every selector,
component prop forwarding or keyboard focus arbitration. JSX attributes can
also belong to hidden or disabled controls. The trace stops at depth 7 or
80 calls. The [panel checklist](PANEL_QUALIFICATION.md) remains open for
enabled-control and runtime qualification.
