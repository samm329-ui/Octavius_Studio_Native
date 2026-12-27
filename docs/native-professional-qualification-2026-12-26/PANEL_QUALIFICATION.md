# Panel qualification checklist

The [direct command call inventory](COMMAND_CALL_INVENTORY.md) adds source locations and native reducer links for 84 command names. It does not establish which controls execute those calls.

The [panel reachability graph](PANEL_REACHABILITY.md) separates JSX paths,
broader module paths and controls without a path from the selected routes.

The [export control finding](EXPORT_CONTROL_FINDING.md) reproduces custom
resolution and codec-profile selection behavior in the mounted video panel.

The [control evidence register](CONTROL_EVIDENCE_REGISTER.md) adds 682
supplemental JSX callbacks, including dropdown selection and commit events,
to the original 1,482 attributes. It links source traces and identifies
the interactions observed under the test adapters.

The shell layout is directly visible in layout/editor-areas.tsx and layout/sidebar-panels.tsx under apps/editor-ui/src/features/editor. panel-visibility-context.tsx lists projectPanel, effectControls, preview, sourceMonitor, keyframePanel, timeline, videoScopes, rotoscopePanel, audioLab and aiChat. The first six default to visible. This register covers the visible panel families and their qualification routes. Individual controls have not all been executed. All rows remain partial or unverified until the stated interaction evidence is captured.

| Surface | Interaction and native path to verify | Acceptance evidence |
| --- | --- | --- |
| Project media | project-panel.tsx -> import/probe commands/media.rs -> Store asset -> project save/load | Import audio/video/still, cancel import, reopen missing file, relink and inspect identity and thumbnail. |
| Source Monitor | source-monitor/SourceMonitor.tsx -> source-monitor-actions.ts and source-monitor-store.ts -> commands/source_monitor.rs; source-edit.ts for placement | Open two assets, seek/step, mark in/out, patch tracks, insert/overwrite and drag. Compare clip source range and undo. |
| Program Monitor | scene/native-preview-surface.tsx and player/webgpu-preview-canvas.tsx -> preview_loop/render.rs and frame_stream.rs | Scrub rapidly, pause, resize, change project and compare presented generation with current request. Check native surface stacking and readback fallback. |
| Timeline and toolbar | timeline/ and editing-toolbar -> bridge dispatch facade -> Store reducers and history | Split, trim, ripple, slip, roll, linked move, paste, cancel and undo/redo. Verify source mapping and single history entry. |
| Effect Controls | panels/effect-controls-panel.tsx and effect-controls/ -> command facade -> reducer -> evaluation and renderer | Change and reorder effects, disable, reset and undo. Compare native values and exported pixels. |
| Text / subtitles | text-properties-panel.tsx, subtitle-panel.tsx and subtitle-edit-panel.tsx -> dispatch -> evaluation -> text painter | Check selection, font face, box, timing and save/reopen. Preserve protected text changes. Verify missing font and per-word overrides. |
| Transition and keyframe views | transition-panel.tsx, keyframe-editor-strip.tsx and keyframe-panel.tsx -> fenced commands -> evaluation | Drag, cancel and undo keys; test interpolation, clip handles and linked transition boundaries. |
| Color and scopes | color-workspace/ and video-scopes-panel/ -> evaluated pixels and color operations | Verify scope source matches displayed frame, range and color space. Toggle panel while playing and measure work. |
| Audio and Audio Lab | audio-workspace/, audio-lab/ and audio-scope.tsx -> native audio session and analysis | Check device output, routing, meters, live gain and offline export. Verify waveform per channel at multiple zoom levels. |
| Rotoscope and masks | rotoscope/ and panels/rotoscope/ -> commands/mask_intel.rs -> versioned matte -> compositor | Supersede and cancel tracking; inspect temporal stability and compare preview/export matte revisions. |
| Presets / transitions | preset-gallery-panel.tsx, animation-gallery-panel/ and adopted-transition-panel.tsx -> editing commands | Apply, undo and reopen. Check parameter identity and backend support for each enabled preset. |
| Export / settings | export-workspace/, native-export/ and settings/ -> commands/export.rs and runtime pipeline | Verify requested codec, rational rate, range, cancel, existing output preservation and restart. Check device and quality settings. |
| AI chat and auxiliary browser | ai/ and browser host in desktop -> separate process and explicit jobs | Check panel visibility, job cancellation, tab restoration and process-tree resource use. |
| Diagnostics | session-health-notice.tsx, MDS client and shell MDS commands | Verify truthful status, bounded events and no sensitive paths in exported diagnostics. Compare tracing on/off overhead. |

The path in each row is a qualification route, with representative files as entry points. A row does not certify every control. Before release, enumerate control handlers in each mounted panel and record the exact command, receipt, resulting native revision, preview result and reopened value. Record disabled or gated controls separately. UI-only operations such as panel sizing need presentation checks without project mutation.

The [transition panel runtime test](PANEL_RUNTIME_EVIDENCE.md) covers four
mounted controls with a test provider and the real native Store, evaluation
and save/reopen. Its fenced variant includes the production TypeScript
facade and router, with an injected transport to the native Store.
Production Tauri IPC and the display surface remain unverified.

[Keyframe panel evidence](KEYFRAME_PANEL_EVIDENCE.md) adds mounted key
creation, value and interpolation edits, deletion and two-key sampling
through isolated Tauri mock IPC. The [mounted export run](EXPORT_CONTROL_FINDING.md)
checks configuration through the native validator and muxer.
The [inspector transform run](INSPECTOR_TRANSFORM_EVIDENCE.md) verifies
Position X entry and reset. The [toolbar test](TOOLBAR_SPLIT_ID_FINDING.md)
reproduces a split identity mismatch on immediate Delete.

The [vectorscope sampling finding](SCOPE_SAMPLING_FINDING.md) reproduces a computation-stage omission on a wide frame.

## Interaction inventory

The generated `control-source-index.json` records 1,482 JSX event attributes and `control-local-traces.json` records bounded local call candidates. `keyboard-registration-index.json` adds 32 literal keyboard registration sites, generated by `audit-keyboard.cjs`. These include conditional surfaces and do not establish which controls are visible or enabled in a particular session. Imported handlers, component internals, menu action objects, dynamic registrations and focus arbitration still require tracing. Use the source locations as a worklist for the desktop interaction matrix.

Run `trace-control-imports.cjs` from the repository root for the additional
`control-import-traces.jsonl` inventory. It follows direct local imports
and bounds traversal at depth 3 and 40 calls. Of 1,482 attributes, 157 are
unresolved and 335 are truncated. The scan records 304 bridge candidates
and 350 cross-file call candidates. These are syntactic candidates.
Component props, re-exports, object methods and dynamic dispatch still need
manual tracing. A control passes only when its actual receipt, native
mutation and output are verified.

`trace-component-props.cjs` maps 124 direct prop handlers, with direct JSX
callers found for 67. The [prop map](control-component-props.jsonl) links
Source Monitor Insert and Overwrite to the store actions selected in
`SourceMonitor.tsx:103-104,338-339`. Those actions call
`executeSourceEdit` in `source-monitor-store.ts:420-435`.
The [source edit finding](SOURCE_EDIT_FINDING.md) follows the dispatch and
project-switch failure boundary. Native receipt and reopened state remain
unverified for interactions beyond the targeted [source insertion](SOURCE_EDIT_FINDING.md),
[range marks](SOURCE_RANGE_CLOCK_FINDING.md) and [overwrite reproduction](EQUAL_COUNT_BATCH_FINDING.md).

`inventory-handlerless-controls.cjs` identifies 29 interactive-looking
elements without a direct JSX event attribute. The [inventory](control-no-direct-handler.jsonl)
includes native links, disabled controls and possible parent-triggered
components. For example, the Source Monitor Fit button is a selected
label with no direct handler, and the adjacent 1/2 button is disabled.
Review parent triggers and form behavior before classifying each candidate.

Run `join-control-contracts.py` after the import trace and command inventory.
The [control-to-command candidates](control-command-candidates.jsonl) cover all
1,482 indexed event attributes. 147 have a lexical match to a command factory
and 372 have a bridge-related call candidate. The
[reverse index](command-control-candidates.json) groups matches by wire command.
These matches can include unrelated functions with the same name. Missing
matches can reflect unresolved props, dynamic dispatch or the traversal limit.
Use the source locations to verify ownership and then capture the native receipt,
evaluated output and reopened state for each enabled interaction.

The [symbol-aware control traces](CONTROL_SYMBOL_TRACES.md) resolve local declarations, simple store selectors and Rust reducer arms. Dynamic paths and mounted behavior remain open.

The [direct prop caller traces](control-prop-caller-traces.jsonl) extend the
component map through 149 caller expressions. `trace-prop-callers.cjs` located
all 149 in the current source. Four have lexical command-factory matches and
52 have dispatch or invoke candidates. Some traces remain unresolved or hit
the traversal limit. Run the script from the repository root after generating
the component and command indices. Component aliases, nested prop forwarding
and runtime callback selection still require review.
