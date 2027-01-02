# Ownership and data flow

## Current architecture

```mermaid
flowchart TD
  UI[React controls and timeline] --> F[Dispatch facade]
  F -->|content commands| B[Tauri fenced dispatch]
  B --> R[Rust reducer and history]
  R --> P[Project projection and revision events]
  P --> UI
  UI -->|transport and viewport requests| T[Rust transport and preview worker]
  R --> S[Project snapshot]
  S --> T
  T --> E[Rust scene evaluation]
  E --> D[GStreamer preview decode]
  E --> G[Render pipeline and GPU surface]
  T --> A[Native audio session and device clock]
  G --> W[Native program window]
  S --> X[Export job]
  X --> E
  X --> M[Export decode, audio and mux adapters]
```

This diagram shows ownership and major calls. It omits task queues, caches and event channels. The source monitor and inspection overlays have separate delivery paths described below.

## Editing and time

| Area | Source evidence | Finding and action |
| --- | --- | --- |
| Committed edits | [dispatch facade](../../../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts), [native content driver](../../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts), [Tauri dispatch](../../../apps/desktop/src-tauri/src/commands/dispatch.rs), [fenced dispatch](../../../rust/engine/crates/octavius-app/src/dispatch_fenced.rs), [reducer](../../../rust/engine/crates/octavius-core/src/reducer/reduce.rs) | Native shell routes content commands through the Rust store. Receipts and projections reconcile the frontend. Keep this path authoritative. Verify every command's native validation and revision behavior. |
| Gesture preview | [engine store](../../../apps/editor-ui/src/features/editor/engine/engine-core/store.ts), [trim handler](../../../apps/editor-ui/src/features/editor/timeline/timeline-trim-handler.ts) | The store's preview path still computes transient moves, trims, transitions and track edits. Trim handling converts pointer movement into source-time changes. Keep pointer geometry local, move semantic constraints and source mapping into Rust, and return bounded preview results. Ensure commit uses the same rules. |
| Presentation | [presentation reducer](../../../apps/editor-ui/src/features/editor/engine/engine-core/presentation.ts) | Local selection and panel state belong in the UI. Playhead, rate and mark handling also appear here. Establish which transport values are merely displayed and which can affect playback or export. Rust should validate the latter. |
| Source-time and curves | [clip source time](../../../apps/editor-ui/src/features/editor/engine/clip-source-time.ts), [UI source time](../../../apps/editor-ui/src/features/editor/engine/keyframe-engine/source-time.ts), [UI keyframe engine](../../../apps/editor-ui/src/features/editor/engine/keyframe-engine/part_02.ts), [Rust time conversion](../../../rust/engine/crates/octavius-core/src/time_convert.rs), [export source evaluation](../../../rust/export/crates/evaluation/src/clip_eval/source_time.rs), [keyframe evaluation](../../../rust/export/crates/evaluation/src/keyframe_eval.rs) | Reverse and speed mapping exist on both sides. UI consumers include timeline operations and mask timing. Compare reverse endpoints, speed integration and frame rounding against native results. Use one native evaluator for semantic answers. Graph drawing and handle interaction can remain local. |
| Snapping | [UI snap engine](../../../apps/editor-ui/src/features/editor/engine/subsystems/snap-engine.ts), [drag session](../../../apps/editor-ui/src/features/editor/timeline/timeline-drag-session.ts), [native snap commands](../../../apps/desktop/src-tauri/src/commands/snap.rs) | Drag code uses UI snapping. Native gesture commands exist, but the inspected UI search found no direct calls to those command names. Verify indirect callers before migration. Rust should resolve canonical targets; UI can retain pixel tolerance and visual guides. |
| Silence cutting | [native analysis adapter](../../../apps/editor-ui/src/features/editor/engine/silence-native.ts), [detection](../../../apps/editor-ui/src/features/editor/engine/silence-detection.ts), [rethreshold](../../../apps/editor-ui/src/features/editor/engine/silence-rethreshold.ts), [apply](../../../apps/editor-ui/src/features/editor/engine/silence-apply.ts), [native types](../../../rust/engine/crates/octavius-core/src/silence_types.rs) | Native audio analysis feeds frontend speech-island segmentation and display-time mapping. Move thresholding, grouping and timing to Rust. Keep slider feedback local and coalesce requests. Use the native edit transaction for cuts. |

## Program monitor and export

| Path | Evidence and consequences |
| --- | --- |
| Native program preview | [native surface](../../../apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx) positions a native surface. [render worker](../../../apps/desktop/src-tauri/src/preview_loop/render.rs) schedules rendering, [preview pipeline](../../../apps/desktop/src-tauri/src/preview_pipeline/render.rs) evaluates and renders, and [delivery](../../../apps/desktop/src-tauri/src/preview_loop/delivery.rs) presents the native texture. Check GPU availability and failure paths on the actual device. |
| Preview inspection | [interactive still](../../../apps/editor-ui/src/features/editor/scene/interactive-preview-frame.tsx) requests `octavius_render_frame` with a 100 ms minimum start interval, one pending request and dirty tracking. It sets a PNG Base64 image in React. This is a conditional overlay path, not the normal program playback transport. Measure its cost while handles are active and avoid competing with playback. |
| Source monitor | [SourceMonitor](../../../apps/editor-ui/src/features/editor/panels/source-monitor/SourceMonitor.tsx) and [WebGPU canvas](../../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx) use a separate frame path with browser GPU upload. For strict native media ownership, assess native presentation or a bounded binary delivery path. Preserve source seek and transport behavior. |
| Scopes | [scope computation](../../../apps/editor-ui/src/features/editor/panels/video-scopes/compute-scopes.ts) has a native `octavius_compute_scopes` path and separate frame capture/DOM fallback. Retain scope drawing in UI. Trace the active caller and ensure native mode uses the native result without copying full frames. |
| Audio | [audio session](../../../rust/engine/crates/octavius-playback/src/audio_session.rs), [playback clock](../../../apps/desktop/src-tauri/src/playback_clock.rs), [transport](../../../apps/desktop/src-tauri/src/state/transport.rs) and [audio commands](../../../apps/desktop/src-tauri/src/commands/audio.rs) implement native session, device and clock coordination. Measure preparation, underruns, clock drift and seek handoff independently. [Audio Lab](../../../apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabPanel.tsx) also contains browser audition/analyser code. That is a separate path to qualify. |
| Export | [export commands](../../../apps/desktop/src-tauri/src/commands/export.rs) freeze a job snapshot and invoke [runtime pipeline](../../../rust/export/crates/runtime/src/pipeline.rs). Evaluation, rendering, audio windows and muxing occur in Rust-managed components. Verify the same timeline sample and render settings in preview and export. See [backend inventory](media-backends.md). |

## Other media work in the frontend

* [Media extraction](../../../apps/editor-ui/src/features/editor/utils/media-extraction.ts) uses browser media elements, canvas and AudioContext. [Upload store](../../../apps/editor-ui/src/store/upload-store.ts) can fall back to browser extraction after native extraction fails or a native path is unavailable. For the desktop contract, implement native import/extraction and surface a typed failure when unavailable.
* [Rotoscope panel](../../../apps/editor-ui/src/features/editor/panels/rotoscope/rotoscope-panel.tsx) creates a frame provider while open, runs MediaPipe segmentation for a frame, and starts a browser worker for ranges. [Frame capture](../../../apps/editor-ui/src/features/editor/rotoscope/browser/frame-capture.ts) uses video frame capture. This is active panel code. Native [mask tracking](../../../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts) is a distinct capability and does not prove native segmentation parity. Define a native segmentation job with progress, cancellation and revision persistence before removing the browser path.
* [Native media client](../../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts) and [media commands](../../../apps/desktop/src-tauri/src/commands/media.rs) provide a starting boundary for extraction. Audit each fallback and test failures before deleting it.

## Proposed boundary

Rust owns project mutation, validation, time conversion, effect evaluation, render and audio scheduling, import processing, segmentation jobs and persistence. React owns controls, focus, selection presentation, pointer capture and drawing of controls. Transient interaction state may be local. Any value that changes committed content or media evaluation must be resolved by Rust.

For high-rate gestures, start a native session with a revision and immutable inputs, send coalesced intent with a sequence number, return bounded geometry or evaluated values, then commit or cancel once. Reject stale revisions and discard late responses. Keep lightweight pointer feedback responsive while a request is outstanding. This is a proposed contract and requires implementation and testing.
