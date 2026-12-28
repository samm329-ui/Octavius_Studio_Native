# Timeline architecture

## System view

~~~text
Pointer / keyboard / panel
        |
        v
React Timeline → local geometry, selection, snap and gesture draft
        |
        v
TypeScript command planner → dispatch facade / projection transaction
        |                              |
        | optimistic local state       v
        |                     ordered native content router
        |                              |
        |                           Tauri IPC
        |                              |
        |                              v
        |                    Rust canonical store + history
        |                              |
        |                 receipt / revision / changed slices
        |                              |
        +← authoritative reconciliation + project-change event
                                       |
                       preview refresh / audio-plan invalidation

Timeline seek / play → native transport → playback tick → playhead display
                               |
                         native audio session
~~~

The arrows describe logical flow. A local UI update does not always cross IPC. Native receipts, project-change events and transport ticks are separate channels.

## Implementation layers

React owns pointer gestures, selection presentation, track layout and temporary clip projections. The Timeline computes geometry and produces editor commands. The dispatch facade routes content to the native content driver, through Tauri to the Rust reducer. Native authority owns committed project state and history. Receipts and project-change events drive reconciliation. Projection transactions prevent stale reads from replacing active drafts.

The native transport owns program time. The audio driver owns the installed audio session; the Source Monitor has its own source session. Preview consumes committed project revisions and renders through the native surface. Export reads project state through its own rendering path. Visual presentation and audible output require separate verification.

Relevant entry points are [Timeline](../../apps/editor-ui/src/features/editor/timeline/timeline.tsx), [dispatch](../../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts), [projection](../../apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts), and [Rust editing](../../rust/engine/crates/octavius-core/src/timeline_ops.rs).

The [integration reference](TIMELINE_INTEGRATION_REFERENCE.md) maps the 16 adjacent surfaces. The [IPC contracts](TIMELINE_IPC_CONTRACTS.md) distinguish project commands, playback, audio, preview and export. The [operation paths](TIMELINE_OPERATION_PATHS.md) trace individual gestures.

React and TypeScript implement the UI, local calculations and optimistic projections. Tauri carries desktop commands and events. Rust owns canonical project mutations and native processing. Media decoding, rendering and audio processing sit behind native subsystem boundaries. The Timeline does not directly call a decoder or renderer framework for each clip gesture.
