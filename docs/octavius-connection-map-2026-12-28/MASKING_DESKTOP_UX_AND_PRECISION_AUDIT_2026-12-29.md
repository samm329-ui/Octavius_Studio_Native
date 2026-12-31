# Masking desktop UX and precision audit

## Scope and evidence

The desktop debug executable was opened at `D:\octavius-tauri-target\debug\octavius-tauri-shell.exe`. In an unsaved test project, oval and rectangle masks were created, dimensions and mask properties were edited, pen drawing was attempted, AI object selection was prompted, and forward tracking was initiated. No application source was changed during the test.

Observations below describe the tested session. Source inspection identifies likely contributing code paths, but the debug executable's exact source revision was not independently established. The test did not qualify export parity, pixel-exact geometry, or tracking accuracy.

## Results

| Feature | Evidence and status |
|---|---|
| Oval | Created and displayed with the expected approximate shape and position. |
| Rectangle | Created and displayed with the expected approximate boundary. The oval was disabled to distinguish the shapes. |
| Dimensions | Changing the oval width from 1152 to 960 visibly narrowed it. |
| Feather | Setting 40 visibly softened the oval boundary. The actual falloff profile was not measured. |
| Expansion | Setting +30 visibly enlarged the oval. The exact source-pixel offset was not measured. |
| Opacity | Set to 50 on the rectangle. The value changed and the appearance appeared faded, but exact alpha was not measured. |
| Pen | Inspector activation and drawing did not produce a usable custom mask in the attempt. Selecting the separate toolbox Pen hid the native monitor image during drawing. |
| AI object selection | One prompt returned a result displaying approximately 88% confidence. A subsequent refinement reported `Selection frame decode failed: GStreamer stream read timed out`. No confirmed AI mask was compared with the preview. |
| Tracking | Forward tracking was initiated. No clear completion or resulting keyframe progression was established visually. Tracking accuracy remains unverified. |
| Handle editing | Direct handle dragging was not conclusively verified. |

## Geometry estimate

The tested video was 1920×1080. The Program Monitor image occupied approximately 568×320 screen pixels. With a centered oval at (960, 540), width 1152 and height 648, the expected screen bounds were approximately x=497–837 and y=187–379. The visible outline appeared consistent with those bounds. At width 960, the expected width was approximately 284 screen pixels, and the observed width was approximately 284.

These are visual estimates with roughly 1–2 screen pixels of uncertainty, equivalent to approximately 3–7 source pixels. They cannot establish pixel-exact accuracy. Rectangle boundaries appeared consistent with the same initial bounds. Feather and expansion were assessed visually only.

## Findings and code evidence

### Pen activation and monitor ownership

The [mask editor](../../apps/editor-ui/src/features/editor/control-item/common/mask-editor.tsx#L132) enters drawing mode for a custom mask:

```tsx
if (type === "custom" && onEnterDrawingMode) {
  onEnterDrawingMode();
  return;
}
```

The [preview drawing overlay](../../apps/editor-ui/src/features/editor/player/preview-drawing-overlay.tsx#L55) checks the active toolbox tool separately:

```tsx
const isPen = activeTool === "pen";
const isRect = activeTool === "rectangle";
```

The [scene](../../apps/editor-ui/src/features/editor/scene/scene.tsx#L106) includes drawing mode and non-selection tools in monitor ownership, and [passes](../../apps/editor-ui/src/features/editor/scene/scene.tsx#L181) `presenting={!editorOwnsMonitor}` to the native surface. This is consistent with the image disappearing while drawing. The inspected drawing path records point coordinates and commits on pointer release. A complete click-and-drag Bézier workflow was not demonstrated.

Recommended work: unify activation, keep the native image visible during editing, and support point placement, tangent handles, close-path snapping, cancellation, undo and coordinate conversion across zoom and DPI.

### AI refinement and frame decoding

The [selection overlay](../../apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx#L77) requests segmentation on prompt updates. The [native command](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L124) obtains a frame at the source time and propagates decoding errors:

```rust
provider.get_frame(source_ms)
    .map_err(|e| format!("Selection frame decode failed: {e}"))?
```

The observed timeout identifies frame decoding as the failing stage. Its underlying GStreamer cause was not established. Consider reusing the decoded frame for refinements on the same frame identity, retaining the last successful matte, and exposing a retry.

### AI confirmation fidelity

The [confirmation handler](../../apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx#L180) converts contour points to rounded canvas coordinates and can substitute a bounding rectangle when a contour is absent.

```tsx
points = segResult.contourPoints.map((pt, i) => ({
  id: `pt_${nanoid().slice(0, 6)}_${i}`,
  x: Math.round(pt[0] * cw),
  y: Math.round(pt[1] * ch),
}));
```

The same handler initializes `matteSetId: undefined` and uses fixed center and size values. This creates a risk that the confirmed mask differs from the segmentation preview. Actual fidelity loss was not measured. Preserve the segmentation matte alongside editable geometry and verify confirmation and export against the preview.

### Tracking confidence

The [tracking helper](../../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts#L130) averages inlier counts, and [assigns that average](../../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts#L203) to `confidence`. The [controls](../../apps/editor-ui/src/features/editor/control-item/common/mask-track-controls.tsx#L132) multiply it by 100 for display. Native [tracking code](../../apps/desktop/src-tauri/src/mask_tracking.rs#L70) defines `inliers` as a count. An average of 12 would display as 1200% on this path. This is a source-level calculation defect, not an observed value from the session.

Define a normalized score with a documented meaning. Add visible progress, range selection, cancellation, loss reporting and correction/resumption. Verify these controls against actual tracker completion.

### AI backend identity

The [native engine](../../rust/export/crates/mask-intel/src/inference.rs#L100) can report `onnx:sam2.1-tiny-video` or `analytical:prompt-v1` according to the loaded engine. The inspector's static model label does not establish which backend handled the tested request. Display the actual backend and available capabilities, including temporal propagation.

## Qualification still needed

1. Use a 1920×1080 reference image with known geometry. Compare rendered alpha at the 50% boundary with the expected contour, recording maximum and mean error in source pixels. Repeat at multiple zoom and DPI settings.
2. Measure feather falloff, positive and negative expansion, opacity and inversion against known values. Compare preview and export on identical frames.
3. Exercise pen point placement, tangent editing, closing, cancellation and undo while verifying the image remains visible.
4. Compare AI preview and confirmed matte against reference boundaries. Exercise positive and negative prompts, repeated refinement and decode retry.
5. Track known translation, rotation and scale sequences. Measure drift per frame and test occlusion, cuts, stop and resume.

## Conclusion

Basic oval and rectangle editing worked visually in the tested session. Pen interaction and AI refinement showed problems. Tracking completion, precise mask boundaries and export parity remain unqualified. The source-level confidence calculation and AI confirmation behavior warrant targeted regression tests.
