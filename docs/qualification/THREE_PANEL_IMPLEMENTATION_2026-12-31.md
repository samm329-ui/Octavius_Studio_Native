# Three-panel implementation and qualification

## Delivery status

**Partially implemented.** The existing React panels and Rust editor engine remain in place. Native operations are connected for the changes below. Full product acceptance remains open until desktop interaction, output parity and compatibility are demonstrated.

## Implementation

| Capability | Status | Evidence and limits |
|---|---|---|
| Effect reorder | Implemented and verified at reducer level | Move by instance ID and destination ID. The native operation avoids replacing a stale stack. Desktop concurrent editing remains unverified. |
| Animated effect edits | Partially implemented | Parameter and keyframe updates are staged together. Generic controls and several specialized panels use the operation. Other specialized controls and gesture isolation need qualification. |
| Quick adjustments | Partially implemented | Native owned effect instances supply values and synchronize legacy display fields. Historical conflict cases and preview/export require further verification. |
| Subtitle import | Implemented and verified at planner level | SRT/VTT parsing feeds native placement planning and a fenced batch. Cue metadata is retained. Progress, cancellation and large real projects need desktop qualification. |
| Caption grouping | Partially implemented | Native font measurement feeds the existing regroup reducer with a revision fence. Per-word font overrides and full rendering parity remain unverified. |
| Structural text editing | Partially implemented | Native edits remap indexed word metadata or reject unsafe edits. React retains local composition and drafts. Complex script shaping and ambiguous edits need broader qualification. |
| History | Implemented and verified at store level | Bounded clip patches include keyframe changes for animated effects. A store test exercises undo and redo. Cross-panel gesture cancellation remains unverified. |
| Persistence and rendering | Blocked for product qualification | Existing native persistence and render infrastructure is reused. No new save/reopen or pixel/audio parity claim is made. |

## Changed responsibilities

Paths below are relative to the repository. The working tree already contained unrelated changes.

* `rust/engine/crates/octavius-core/src/commands.rs` and `command_registry.rs` define and register the new operations.
* `rust/engine/crates/octavius-core/src/reducer/effects.rs` handles adjustment ownership and atomic animated updates. `reducer/reduce.rs`, `reducer/locks.rs` and `reducer/mod.rs` connect operations to the existing reducer and lock checks.
* `rust/engine/crates/octavius-core/src/effects.rs` validates known video and audio control types and ranges while retaining unknown historical parameters.
* `rust/engine/crates/octavius-core/src/reducer/text_edit.rs` handles structural text edits and indexed word data.
* `rust/engine/crates/octavius-core/src/caption_file_plan.rs` plans file imports using the existing caption range planner.
* `rust/engine/crates/octavius-core/src/reducer/keyframes.rs` checks authored keyframe values. `history.rs` and `rust/engine/crates/octavius-app/src/dispatch.rs` preserve and combine bounded clip and keyframe history patches. `changed_slices.rs` identifies affected projections.
* `apps/desktop/src-tauri/src/commands/dispatch.rs` and `src/app.rs` expose the native import and measurement plans through Tauri.
* `apps/editor-ui/src/features/editor/bridge/native-caption-file-client.ts` and `hooks/use-caption-import.ts` connect file import to the native planner and fenced dispatch.
* `apps/editor-ui/src/features/editor/control-item/common/caption-words.tsx` requests native measurement for grouping.
* `apps/editor-ui/src/features/editor/panels/components/text-section.tsx` keeps text drafts and IME composition local and sends committed edits to Rust. The effect control components and specialized effect panels route selected parameter changes through the atomic operation.
* The specialized components include `asccdl-panel.tsx`, `camera-blur-panel.tsx`, `color-balance-panel.tsx`, `directional-blur-panel.tsx`, `effect-keyframe-control.tsx`, `extract-panel.tsx`, `gaussian-blur-panel.tsx`, `reduce-flicker-panel.tsx`, `tint-panel.tsx` and `unsharp-mask-panel.tsx`. The effect-control integration also changes `applied-effect-row.tsx`, `effect-controls-inner.tsx`, `sections/applied-effects-section.tsx` and `sections/time-opacity-section.tsx`.
* `apps/editor-ui/src/features/editor/engine/engine-core/commands.ts` carries the matching wire types. `rust/engine/crates/octavius-app/examples/editor_bridge_probe.rs` provides a test-only transport for the production store and catalog inspection.
* `apps/editor-ui/src/features/editor/bridge/native-caption-file-client.ts` is covered by `tests/caption-import-command.test.ts` and `tests/caption-import-acceptance.test.ts`. `tools/export-effect-coverage.py` exports the catalog matrices from the probe.

## Native operations

| Operation | Purpose |
|---|---|
| `MOVE_EFFECT` | Move one stable effect instance before another, or to the end. |
| `UPDATE_EFFECT_AT` | Validate and apply a parameter patch and associated keyframes together. |
| `SET_ADJUSTMENT` | Update a quick adjustment through its owned native effect instance. |
| `SET_CLIP_TEXT` | Replace text while preserving safe word references and rejecting unsafe remaps. |
| `octavius_caption_file_plan` | Plan native clips and track placement against a project fence. |
| `octavius_caption_measure_plan` | Measure caption words using the cached native font store and return a fenced regroup command. |

The implementation reuses the existing project model, reducer, revision fences, transaction receipts, edit scopes, history, caption regrouping, preview font store and render infrastructure. The measurement path currently depends on a matching preview snapshot and reports a retryable error while it is stale.

## Cleanup

The updated text input no longer performs committed structural remapping in the panel, and line grouping uses native measurement instead of a browser canvas. Compatibility paths and local interaction helpers remain until output parity and all callers are qualified. No general deletion of frontend animation helpers was performed.

## Tests

* The final Rust library run passed 728 tests across `octavius-core` and `octavius-app`, with 2 ignored and zero failures.
* TypeScript typecheck passed.
* The targeted frontend run passed all 49 tests with the production Rust store probe configured and no skips. A prior probe run caught an outdated expectation for newly preserved cue metadata. The test now checks the cue identifier and absent settings explicitly.
* The Windows desktop shell built successfully in the development profile with one Cargo job, including the final audio validation changes. The app was launched against the Next.js development server on port 3001 before the last validation changes.
* The final full frontend run with the native store probe completed with 3,914 passed, 145 failed and zero skipped out of 4,059. Failures span native-preview contracts, legacy local-store expectations, AI and timeline tests, and source-shape assertions. These failures are not all proven pre-existing. The earlier run had 3,889 passed, 133 failed and 13 skipped without the probe.
* The [failure inventory](THREE_PANEL_REGRESSION_FAILURES_2026-12-31.md) records individual test names and first error messages. Root-cause classification remains open.

## Effect catalog coverage

The [video effect matrix](THREE_PANEL_VIDEO_EFFECT_COVERAGE.csv) exports all 120 native video definitions and their parameter types, defaults, units, ranges, options and declared animation support. It also records declared evaluation domains and CPU renderer membership. Membership is a dispatch candidate and does not establish that a parameter is rendered correctly. The [audio effect matrix](THREE_PANEL_AUDIO_EFFECT_COVERAGE.csv) exports 29 audio definitions and declared DSP routing. Preset and preview/export qualification remain unverified for every row.

Regenerate with `cargo build --offline -j 1 --manifest-path rust/engine/Cargo.toml -p octavius-app --example editor_bridge_probe`, then run `python tools/export-effect-coverage.py <path-to-editor_bridge_probe.exe>`.

## Remaining acceptance work

* Verify all six Effect Controls sections, nested parameters, audio processing, presets, and complete effect renderer coverage.
* Complete operation-scoped gesture cancellation and qualify competing edits, stale replies, timeouts and project switches in the desktop app.
* Verify font resolution, per-word typography, complex scripts, caption transitions and speaker provenance through save and reopen.
* Compare actual native preview and export frames and audio using identical inputs and documented tolerances.
* Resolve or classify each regression failure before acceptance. Collect comparable performance measurements before claiming improvements.

## Desktop campaign

The Windows shell was launched and its editor interface was observed with the Effect Controls, Text and Subtitle tabs. The initial development server hit the 1.5 GB V8 heap limit and was restarted with a temporary 2.25 GB limit. The loaded project displayed a black program monitor. Logs reported an unavailable preview snapshot and media paths outside the active project’s assets directory. The desktop interaction tool then reported `user input was detected in this window` on both attempts to open the project menu, including after refreshing the window state. Further UI input was stopped to avoid interfering with the user. No scenario below was completed. Source and store tests do not satisfy these gates.

The desktop was closed and the development server started for this check was stopped. The interactive launch preceded the final validation-only changes.

| ID | Scenario | Status |
|---|---|---|
| E01 | Multiple effects and rendered output | Not run |
| E02 | Concurrent reorder and parameter editing | Not run |
| E03 | Rapid animated gesture and one undo | Not run |
| E04 | Cancel gesture without rolling back other edits | Not run |
| E05 | Motion and opacity preview/export | Not run |
| E06 | Crop and adjustment units and rendering | Not run |
| E07 | Audio parameter playback/export | Not run |
| E08 | SRT and VTT import | Not run |
| E09 | Regroup with keyframes and transitions | Not run |
| E10 | Edit caption words | Not run |
| E11 | Replace text with word styles | Not run |
| E12 | Multilingual shaping | Not run |
| E13 | Project font selection and reopen | Not run |
| E14 | Save and reopen | Not run |
| E15 | Cross-panel undo/redo | Not run |
| E16 | Switch projects during pending work | Not run |
| E17 | Cancel import and generation | Not run |
| E18 | Compare preview and export | Not run |

## Measurement and compatibility

No comparable before/after performance capture or new pixel/audio comparison was completed. Existing project migration and persistence tests run as part of the Rust library suites, but representative project save/reopen and font resolution remain unqualified in the desktop app. No performance improvement or visual parity is asserted.
