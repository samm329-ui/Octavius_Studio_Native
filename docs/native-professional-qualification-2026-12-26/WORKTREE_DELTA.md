# Follow-up source review

The current working tree includes additional modifications in commands/preview.rs, preview_pipeline/render.rs and preview_pipeline/settings.rs beyond the earlier recorded modified-file set. The earlier 46 recorded file hashes still match. This is a separate change in the audit baseline and must be included in subsequent performance qualification.

## Interactive raster scale

Direct diff review of apps/desktop/src-tauri/src/preview_loop/render.rs:504-532 shows removal of PreviewQuality::for_transport and calculation of base scale from the requested display dimensions, clamped between DRAG_MIN_RASTER_SCALE and 1.0. The governor multiplier is applied afterward. The worker publishes the resulting scale to preview_raster_scale_milli. commands/preview.rs:948-954 derives the current cache key from that published scale. The settings.rs diff removes the fixed transport helper.

**Confirmed** The scale now depends on display need and governor state. For a 1920-wide canvas and a 1440-wide requested frame with matching aspect ratio, the base is 0.75 before governor reduction. The old playing branch also selected 0.75 in this example. The old nonplaying branch could select 1.0, depending on the transport state reaching it. Do not infer a performance gain from the refactoring alone.

**Partial** Verify actual transport branches, DPI and zoom sizing, cache keys across governor steps, and full-resolution paused inspection. Compare selected raster dimensions and presented pixels under the same workload. The changed settings invalidate prior blanket statements about fixed half-resolution playback. No new runtime timing was collected.

The new frontend geometry test was executed from apps/editor-ui with node --import tsx --test tests/preview-canvas-backing.test.ts. All five tests passed. It covers transformed backing size, DPR, maximum edge, zero dimensions and blit viewport math. It does not exercise a real WebView, GPU, native raster or presentation latency.

## Interaction inventory

Run audit-controls.cjs and then trace-controls.cjs from the repository root. The resulting control-source-index.json contains 1,482 JSX event attributes and control-local-traces.json records bounded syntactic call candidates. Offsets distinguish multiple handlers on one line. This includes hidden, disabled and conditional controls. Imported components, object-literal menu callbacks, keyboard shortcuts registered outside JSX, and dynamic calls require additional tracing. The index is an aid to qualification and has no passing runtime verdict.

The IPC inventory and reconciliation review are recorded in IPC_AND_RECONCILIATION.md. The current source inventory is broader than the panel checklist and remains incomplete for end-to-end behavioral verification.
