# Control evidence register

The [Source Monitor shortcut test](SOURCE_SHORTCUT_OWNERSHIP.md) covers the
focused root handler with modified and unmodified I events.

The [mounted timeline run](TIMELINE_DRAG_TRANSITION_FINDING.md) exercises
zoom, snapping, clip drag, trim, ruler seek and history. The
[marker run](TIMELINE_MARKER_DRAG_FINDING.md) exercises creation, drag,
label, notes, color, cancel, delete and undo. These tests use synthetic
events and mock Tauri IPC. The inventory counts below predate these runs.

The [register](control-evidence-register.jsonl) joins the original JSX
inventory and supplemental callbacks to source traces. Each line records
the source location, handler, candidate command and reducer, trace location,
known prop-caller evidence and remaining unverified boundaries. The
[summary](control-evidence-summary.json) reports the counts.

The original 1,482 attributes used a restricted event-name pattern and
covered the editor feature directory. The [supplement](control-additional-handlers.jsonl)
scans the full editor UI source tree for other JSX `on*` attributes,
including `onSelect`, `onValueCommit`, `onOpenChange`, custom callbacks and
handlers outside that directory. It adds 682 attributes. This is an
attribute inventory, so callbacks can represent component plumbing or
conditional UI rather than independently visible controls.

The [supplemental traces](control-additional-symbol-traces.jsonl) use the
same bounded symbol traversal as the original traces. Across both sets,
189 attributes have project-command candidates, 2,133 have unresolved
calls and 101 hit a traversal limit. These categories overlap. A candidate
can be reached only under a branch that was not exercised. The 682
supplemental attributes are included in the [supplemental route index](control-additional-reachability.jsonl).
Across the full inventory, 1,411 have a JSX route candidate, 686 have a
broader module route and 67 have no indexed route. All routes establish
source reachability only.

Four transition interactions have [test-adapter evidence](PANEL_RUNTIME_EVIDENCE.md)
through native evaluation and reopen. The [combined Tauri mock run](TAURI_IPC_EVIDENCE.md)
also exercises the registered fenced IPC commands for those interactions.
Four [keyframe interactions](KEYFRAME_PANEL_EVIDENCE.md) exercise add,
numeric value editing, interpolation selection and deletion through registered
mock IPC.
The [mounted export run](EXPORT_CONTROL_FINDING.md) covers seven control
handlers through an isolated configuration controller and native validation
or mux argument resolution. It does not submit a desktop export job.
The [Source Monitor Insert control](SOURCE_EDIT_FINDING.md) is tested
through the mounted panel, including a controlled project-switch barrier.
The [range marks](SOURCE_RANGE_CLOCK_FINDING.md) reach native persistence.
The [overwrite control](EQUAL_COUNT_BATCH_FINDING.md) fails before native replay.
The [toolbar keyboard test](TOOLBAR_SPLIT_ID_FINDING.md) reproduces a split ID mismatch.
The [inspector run](INSPECTOR_TRANSFORM_EVIDENCE.md) covers Position X entry
and reset through native evaluation and reopen.
The [adjustment reload run](ADJUSTMENT_RELOAD_FINDING.md) covers four
adjustments and demonstrates a UI hydration and subsequent native edit defect.
The [geometry and time run](INSPECTOR_GEOMETRY_TIME.md) covers opacity,
four crop edges, speed and interpolation, including a rejected trim command.
Duration refers to the numeric input,
and easing refers to the dropdown item. The separate slider, other
transition controls, production desktop IPC and physical display remain
unverified. The register does not certify the remaining attributes.

The [keyboard traces](control-symbol-keyboard-traces.jsonl) and
[handlerless elements](control-no-direct-handler.jsonl) are separate.
Menus constructed from data, delegated events, runtime shortcuts and
conditional visibility still need interaction-level coverage. UI-only
controls need presentation evidence even when no project mutation is
expected.

From the repository root, regenerate the supplemental inventory and traces
against the existing source indices with

```powershell
node docs/native-professional-qualification-2026-12-26/inventory-additional-handlers.cjs
node --expose-gc --max-old-space-size=768 docs/native-professional-qualification-2026-12-26/trace-control-symbols.cjs --additional
node --max-old-space-size=768 docs/native-professional-qualification-2026-12-26/map-mounted-panel-candidates.cjs --additional
python docs/native-professional-qualification-2026-12-26/build-control-evidence-register.py
```

The register links to existing trace rows by one-based line number.
Regenerate the original indices and traces first if source changes
invalidate them. A source match is a review lead. Capture the actual
interaction, receipt, evaluated result, presentation and reopened value
before marking an enabled editing path qualified.

The [track header control run](TRACK_HEADER_CONTROLS.md) covers eight
mounted toggles through native state and reopen. Audio sample output and
locked-edit enforcement remain separate checks.

[Native lock enforcement](TRACK_HEADER_CONTROLS.md#locked-edit-enforcement)
also rejects five tested edits and permits movement after unlock.
