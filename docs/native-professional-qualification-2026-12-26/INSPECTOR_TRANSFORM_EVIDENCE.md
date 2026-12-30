# Position X inspector interaction

The [adjustment reload finding](ADJUSTMENT_RELOAD_FINDING.md) extends this
mounted test to brightness, contrast, saturation and blur.

The [mounted inspector run](inspector-position-native.log) edits Position X to
120 and uses the row's reset button. The production numeric field and motion
section emit a legacy `details.left` update and a transform `x` update. Both
native fenced commands apply. The local transform, native transform,
evaluation at 1,000 ms and saved/reopened transform agree at 120 and then 0.

The run then injects a transport failure before the transform update reaches
native code. The legacy `details.left` update has already committed. After
reconciliation, the local, native and reopened clips retain `left=120` and
`transform.x=0`. Native evaluation returns 0. The first incorrect boundary is
the second command's transport. The partial state survives reconciliation.

Treat the position edit as one owned mutation, or retire the legacy field
after establishing all its consumers. Test rejection between updates, undo,
multiple selection and subsequent edits. The run uses a selected synthetic
clip and a Tauri MockRuntime loopback. Slider drags, keyframed transforms and
actual rendered pixels remain unverified.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --effects` from the repository root.
