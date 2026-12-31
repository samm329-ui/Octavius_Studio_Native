# Octavius Studio — Masking and rotoscoping implementation plan

## Scope and evidence

Baseline inspected on `production-readiness`, `d1a551a10`. Existing unrelated working-tree changes and untracked files were preserved. This plan reconciles the supplied repository investigation, specification, final verdict, and eight visual references with the current checkout. Source inspection establishes behavior at the cited boundaries. Historical desktop findings remain historical until reproduced on a matching executable.

The target is a dependable manual and AI-assisted masking workflow. Competitive quality requires measured footage-based qualification. No claim of superiority to commercial products is established.

## Reference workflows

| Reference | Intended Octavius behavior |
|---|---|
| Image 1, ellipse selection | Visible image, selected outline, bounding box, resize and numeric controls |
| Image 2, Bézier handles | Click anchors, drag tangents, close path, edit individual handles |
| Image 3, smart mask | Positive/negative selection, edge controls, overlay and alpha views |
| Image 4, tracked shape | Motion-following geometry, progress and correction at a chosen frame |
| Image 5, temporal segmentation | Stable object identity and per-frame mattes through motion and occlusion |
| Image 6, roto and alpha | Inspect the soft matte separately from the composite, refine edges |
| Image 7, compositing | Multiple owned masks, ordered operations and inspectable outputs |
| Image 8, animation | Mask properties and path keys visible and editable through existing animation contracts |

Images are UX references. Their internal algorithms and performance are not established by screenshots.

## Current source evidence

Paths below are relative to the repository root.

### Interaction and presentation

`apps/editor-ui/src/features/editor/control-item/common/mask-editor.tsx:130`

```tsx
if (type === "custom" && onEnterDrawingMode) {
  onEnterDrawingMode();
  return;
}
```

`apps/editor-ui/src/features/editor/panels/mask-drawing-context.tsx:62` sets drawing mode and target. `apps/editor-ui/src/features/editor/player/preview-drawing-overlay.tsx:55` independently requires the engine's active tool.

```tsx
const isPen = activeTool === "pen";
const isRect = activeTool === "rectangle";
const isActive = isPen || isRect;
```

`apps/editor-ui/src/features/editor/scene/scene.tsx:106` includes drawing, object selection and non-select tools in `editorOwnsMonitor`; line 181 passes `presenting={!editorOwnsMonitor}`. This can suppress native video during editing. The native swapchain remains the sole presentation path. Do not revive ORPV or WebView pixel fallback.

### Pointer and geometry

`preview-drawing-overlay.tsx:89` maps the SVG bounding rectangle to canvas dimensions. It does not itself invert clip transforms. Determine whether its parent already accounts for each transform before changing the mapping.

```tsx
const x = ((e.clientX - rect.left) / rect.width) * canvasSize.width;
const y = ((e.clientY - rect.top) / rect.height) * canvasSize.height;
```

At lines 131–136 the rectangle uses the changing draft origin as its anchor. A drag from 100 to 80 to 60 can yield width 20 instead of 40. At lines 138–139 Pen collects pointer samples. At lines 174–178 it filters samples by a two-unit threshold. At lines 253–256 cancellation shares the pointer-up handler, which commits at line 230.

`apps/editor-ui/src/features/editor/engine/engine-core/types/part_01.ts:523` already declares optional tangent handles. `rust/export/crates/mask-intel/src/geometry.rs:48` declares a Bézier path. The inspected Pen creation path writes plain points. A representation alone does not establish direct handle editing.

### Rendering and animation

`apps/editor-ui/src/features/editor/render/export/mask-canonicalize.ts:149` normalizes points and handles, flattens a compatibility polygon and emits `bezierPath` and path keyframes at lines 183–226. Do not remove this conversion before checking its consumers and golden compatibility.

`rust/export/crates/evaluation/src/clip_eval/masks.rs:179` parses the optional Bézier path. `clip_eval/mask_anim.rs:164` evaluates path keyframes and interpolates paths. `types/mask.rs` contains evaluated geometry, opacity, feather, expansion, combination and optional matte input. `rust/export/crates/gpu/src/executor/composite.rs:33` resolves matte bindings. Shared code provides a basis for parity. Matched output still needs measurement.

### AI and mattes

`apps/desktop/src-tauri/src/commands/mask_intel.rs:124` resolves source time and calls `provider.get_frame(source_ms)`. A historical timeout occurred at that boundary. Its underlying cause remains unknown. The response at line 189 includes decoded PTS, dimensions and `matte_r8`.

`apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx:180` rounds contour coordinates. The new mask at line 220 sets `matteSetId: undefined`. The transient PNG display at line 125 does not establish durable alpha storage. The Rust matte parser at `rust/export/crates/evaluation/src/clip_eval/masks.rs:275` requires a nonempty set ID. Trace the confirm path through persistence and reload before claiming the soft matte survives.

The VOS path in `mask_intel.rs:524` stages mattes and at line 610 appends frames. Publication is guarded by cancellation and project revision checks. The inspector's `mask-track-controls.tsx:99` handles the returned matte set. This is evidence of infrastructure, with accuracy and lifecycle still unqualified.

### Tracking and history

`apps/desktop/src-tauri/src/mask_tracking.rs:402` computes a bounded heuristic from inliers. `apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts:130` averages raw inlier counts, then line 203 uses that as confidence. The inspector multiplies it by 100. Use a documented bounded score or label the count as a count. Neither score is a calibrated probability.

`apps/editor-ui/src/features/editor/control-item/common/mask-tracking-keyframes.ts:42` writes affine properties as linear clip-local keys with `source: "tracking"`. Lines 46–64 preserve manual keys before sorting and deduplicating. Verify collisions and command history. `rust/export/crates/evaluation/src/clip_eval/mask_anim.rs:105` samples the affine tracks. The path animation parser expects serialized `bezierPath` or `path`; the export canonicalizer converts the editor's points into that representation. Verify the native project/preview route separately.

## Target contracts

1. Persist stable mask and owner IDs, coordinate binding, geometry, appearance, animation, matte reference and revisions. Retain compatibility with existing project data. Introduce schema changes only with migration and round-trip tests.
2. Keep tool selection and in-progress gestures transient. Inspector and toolbar enter the same interaction session. Capture original geometry, pointer ID, owner and revision. Cancel rolls back. A completed gesture produces one undoable command.
3. Keep native video presentation active while editing. Render editor guides separately from program pixels, scopes, sampling and export. Validate native input routing and window composition on Windows before retiring existing paths.
4. Define explicit source, clip, effect and composition spaces. Invert the actual display and clip transforms for pointer input. Handle singular transforms explicitly. Keep floating-point geometry and screen-space hit tolerances.
5. Evaluate geometry at the correct time. Preserve source PTS and clock domains for mattes. Define behavior for trim, split, reverse, retiming, VFR and missing frames.
6. Preserve fractional alpha for AI results. Contours are editable aids. Commit durable matte versions atomically. Retain the last valid result on failure. Never silently substitute a full-frame mask for a missing matte.
7. Track geometry and AI segmentation independently. Preserve manual corrections and provenance. Stop or mark loss, expose affected intervals and allow a corrected seed to resume.

## Architecture and ownership

```mermaid
flowchart TD
  UI[Inspector and toolbar] --> Session[Transient interaction session]
  Pointer[Native monitor input] --> Session
  Session --> Command[Validated edit command]
  Command --> Project[Persistent project and history]
  Project --> Eval[Rust timed mask evaluation]
  Track[Motion tracking] --> Command
  AI[Segmentation and VOS] --> Store[Versioned matte store]
  Store --> Command
  Eval --> Raster[Mask coverage and compositing]
  Store --> Raster
  Raster --> Preview[Native swapchain]
  Raster --> Export[Export]
  Session --> Overlay[Native-compatible editor overlay]
  Overlay --> Preview
```

React owns controls and input acquisition where supported. Rust owns authoritative evaluation, tracking, matte processing and final rendering. Existing project commands remain the persistence and history boundary. Avoid duplicating a geometry engine in React or sending every pointer movement through a blocking IPC call.

## Implementation milestones

### M0 — Baseline and contracts

- Record git status, HEAD, build identity and existing edits. Preserve other work.
- Inventory actual preview and export consumers of canonical masks. Trace project save/reopen and undo commands.
- Establish fixtures with known geometry, alpha, PTS, transforms and expected coverage. Record current failures without changing unrelated subsystems.
- Gate completion on source links, reproducible tests and identified ownership for each boundary.

### M1 — Interaction foundations

- Unify inspector and toolbar activation with target clip/effect identity. Reject stale targets.
- Separate pointer-up from cancellation. Store the fixed pointer-down anchor for rectangles.
- Test drags in all directions, pointer capture loss, escape, target changes and repeated gestures.
- Design the native overlay/input bridge incrementally. Qualify visible video during editing, AI selection, fullscreen and resize. Preserve native-only presentation.

### M2 — Coordinate contract and direct editing

- Map monitor input through the displayed image bounds and inverse transforms. Specify ownership of zoom, pan, DPI, pixel aspect ratio and proxy scaling.
- Implement anchor placement, tangent dragging, closure, direct selection and numeric editing using stable point IDs.
- Support smooth, corner and broken tangents. Hit-test handles in screen units. Preserve geometry when zoom changes.
- Test round trips, transformed clips, 1080p and 4K, letterboxing and nonuniform scale. Reject singular inverses.

### M3 — Animation and history

- Connect direct edits to existing mask path keys. Define compatible topology and stepped behavior for incompatible paths.
- Preserve manual keys when applying tracking. Define deterministic same-time collision policy.
- Commit one history entry per gesture or completed tracking batch. Verify undo, redo, save/reopen and cancelled operations.
- Test clip-local versus source time under trim, split, speed changes and reverse.

### M4 — Initial AI matte and refinement

- Trace segmentation output to durable asset storage. Bind dimensions, alpha format, version, source identity and timestamp.
- Preserve the previous valid matte when refinement fails. Define explicit missing-asset errors.
- Add alpha, overlay, black and checkerboard inspection modes. Keep visual overlays outside program output.
- Verify positive/negative prompts and stale response rejection. Reopen and export a soft-edge fixture.

### M5 — Motion and temporal tracking

- Separate affine geometry tracking from neural object propagation. Preserve diagnostics and source-frame provenance.
- Correct confidence semantics. Report loss and reacquisition honestly. Bound decode and inference work.
- Support correction at a reference frame and resumed propagation while preserving valid prior intervals.
- Stage results and promote atomically only for the current project and mask revision. Cancel without publishing partial results.
- Measure known-motion errors, temporal stability, occlusion recovery and forward/backward behavior.

### M6 — Matte correction and compositing

- Add non-destructive foreground/background corrections and edge refinement with frame identity and history.
- Keep alpha refinement distinct from optional color decontamination.
- Verify ordered mask combinations, inversion, feather, expansion and opacity against reference coverage.
- Bound retained matte storage and GPU textures. Exercise resource failure and cleanup.

### M7 — Qualification

- Compare identical evaluated frames in native preview and export with alpha-aware metrics and visual inspection. State tolerances and color/alpha formats.
- Test real desktop pointer routing, native video continuity, selection, undo and project reload.
- Use synthetic ground truth and difficult footage with hair, motion blur, occlusion and multiple objects. Record per-frame overlap, boundary error and temporal jitter.
- Record resource peaks, latency, cancellation and failure outcomes. Compilation and unit tests alone do not close the release gate.

## Verification matrix

| Contract | Evidence required | Status |
|---|---|---|
| Gesture ownership | Inspector and toolbar produce identical sessions | Source mismatch identified |
| Pointer lifecycle | Cancel creates no mask, reverse drags preserve anchor | Source defect identified |
| Native presentation | Visible video and usable handles on physical desktop | Historical failure, current qualification pending |
| Coordinates | Source-to-screen round trip under transforms | Unverified |
| Path animation | Stable topology and deterministic interpolation | Rust evaluator exists, integration unverified |
| AI alpha | Same soft matte after confirm, reload and export | Initial persistence concern |
| Tracking | Known-motion and temporal ground truth | Unverified |
| History | Undo/redo restores exact state and asset references | Unverified |
| Render parity | Matched-frame alpha and image differences | Unverified |

## Existing test entry points

Inspect `apps/editor-ui/tests/native-keyframe-mask-contract.test.ts`, `mask-path-anim-provenance.test.ts`, `matte-timestamp-golden.test.ts`, `matte-preview-staging.test.ts` and `native-matte-staging-contract.test.ts`. Rust coverage includes `rust/export/tests/tests/e2e_keyframe_mask_export_test.rs` and `rust/export/crates/mask-intel/tests/vos_temporal_acceptance.rs`. Their presence does not establish a passing result for this checkout.

## Boundaries and risks

Preserve the native swapchain and existing project compatibility. Avoid protected caption, text, subtitle, transcription, animation and timeline implementation changes. Use targeted serial tests and builds. Do not use browser automation. Track model availability and hardware separately from application defects. A runtime failure needs the last correct and first incorrect boundary before a fix is selected.

## Release decision

Keep masking qualification open until manual editing, AI matte persistence, tracking correction, history, time mapping, native presentation and export parity pass together. Report unverified physical behavior explicitly.

## Implementation progress

The first isolated correction stores the original pointer-down anchor and pointer ID for rectangle drafts. Pointer cancellation and lost capture discard the draft. Changing the tool or target clears the gesture. See `player/preview-drawing-overlay.tsx` and `player/mask-drag-geometry.ts`.

`node --import tsx --test tests/mask-drag-geometry.test.ts` passed two geometry tests. Pointer event integration and physical desktop behavior remain unverified. The remaining milestones are open. No native presentation ownership, AI, rendering or project schema changes have been made in this pass.
