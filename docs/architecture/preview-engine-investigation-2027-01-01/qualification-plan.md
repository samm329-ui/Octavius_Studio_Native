# Implementation and qualification

## 1. Establish a reproducible baseline

Capture a clean revision, build type, OS, GPU/driver, audio device, installed media plugins and fixture hashes. Record cold and warm runs separately. Use the same project and preview dimensions for comparisons. Capture process CPU time, working set and GPU memory for the application and WebView processes, along with per-stage latency. CPU time across cores is not wall-clock latency.

Instrument request, decode, evaluation, GPU submission, presentation and audio readiness with a shared generation ID and monotonic timestamps. Record p50/p95/p99 latency, missed frames, queue depth, dropped stale work, audio underruns and A/V offset. Separate startup, steady playback, scrubbing and simultaneous export. Existing source diagnostics in the [render worker](../../../apps/desktop/src-tauri/src/preview_loop/render.rs), [decoder](../../../rust/export/crates/decoder/src/gstreamer_provider.rs) and [audio session](../../../rust/engine/crates/octavius-playback/src/audio_session.rs) are starting points. Confirm instrumentation overhead with diagnostics disabled.

## 2. Stabilize the playback path

* Keep latest-request-wins scrubbing with bounded queues and cancellation. Verify stale decode and render work cannot present after a seek or project change.
* Keep the audio device clock authoritative while ready. Prepare audio ahead of playback and test seek handoff, rate changes and underruns. Avoid blocking the device callback on decoding or UI work.
* Confirm native surface presentation and hardware decode on the target device. Inspect CPU readbacks, uploads and CPU-render fallbacks before changing architecture.
* Derive preview resolution from the actual physical viewport and quality policy. Check DPI, zoom, resize and export independence. Measure visual quality and bandwidth.
* Schedule overlay inspection renders separately from playback. The current conditional PNG path can start every 100 ms; measure its impact and consider a bounded native texture or less frequent inspection if needed.
* Keep heavy background jobs bounded and lower priority than playback. Exercise playback with import, analysis and export running.

## 3. Complete native semantic ownership

1. Consolidate source-time, reverse, speed-curve and keyframe evaluation with native test fixtures. Replace frontend semantic calculations after parity is established.
2. Add or reuse native gesture sessions for trim, move, snapping and transitions. Keep pointer capture and visual guides local. Coalesce requests, carry revision and sequence IDs, and discard stale responses.
3. Move silence thresholding, grouping and source/display mapping to Rust. Reuse native analysis windows and apply cuts as one validated transaction.
4. Complete native media import, extraction, thumbnail and proxy contracts. Remove desktop browser decoding fallbacks only when supported formats and failure messages are covered.
5. Implement native segmentation and matte revision jobs for the active rotoscope panel. Validate frame identity, brush revisions, cancellation and preview/export parity. Retain UI brush interaction.
6. Replace browser audition processing and source-monitor media delivery where the desktop contract requires native ownership. Verify audio routing and device selection independently of program playback.

## 4. Reduce codec dependencies deliberately

Follow the [backend decision gates](media-backends.md). Begin with probe and extraction where fixture coverage is straightforward. Qualify export decoding and encoding separately. Do not remove FFmpeg from packaging while a supported export, caption or proxy path uses it.

## 5. Acceptance matrix

The thresholds below are proposed starting targets. Establish hardware-specific budgets from baseline results before making them release gates.

| Test | Procedure | Evidence |
| --- | --- | --- |
| T01 Playback | Play 1080p30 and 1080p60, then 4K and multi-track effects for 60 seconds | Frame interval distribution, drop rate, A/V offset and CPU/GPU/RAM |
| T02 Scrubbing | Repeat rapid alternating seeks and reverse drags | Time to first correct frame, stale presentations, peak queue size |
| T03 Audio | Seek during playback, pause/resume, change rate and device | Underrun count, p95 ready latency, drift and audible discontinuities |
| T04 Time mapping | Test trims, reversed clips, variable speed and boundary frames | Native golden results for source timestamps and committed edits |
| T05 Editing | Drag, snap, trim and cancel while another revision arrives | Same preview/commit rules, stale response rejection, one undo per gesture |
| T06 Silence | Analyze and rethreshold clips with gaps, reverse and speed changes | Exact cut intervals, undo/redo and no browser media processing |
| T07 Render parity | Compare preview and export at identical timestamps with effects, masks, text and transitions | Frame identity and color differences within documented format tolerances |
| T08 Media | Import long-GOP, VFR, rotated, 10-bit and audio-only fixtures | Metadata, seek accuracy, codec selection and actionable unsupported errors |
| T09 Rotoscope | Segment a frame and range, edit a matte, cancel, reopen and export | Revision integrity, bounded memory and matching rendered matte |
| T10 Concurrency | Play while importing, analyzing and exporting | Playback latency and underruns against baseline, cancellation cleanup |
| T11 Endurance | Repeat play/seek and open/close media for 30 minutes | Stable memory after warmup, bounded workers and no leaked device handles |
| T12 Packaging | Run on a clean supported machine with each packaged backend | Plugin discovery, codec availability, export validation and license inventory |

For a 60 fps target the frame interval is about 16.7 ms. This is a scheduling budget, not proof that the present implementation achieves it. Define acceptable drop rate, A/V drift, seek latency and memory ceilings from measured results and product requirements.

## Release evidence

For each change, attach fixture IDs, build revision, traces, before/after metrics and failure cases. Run native unit tests, frontend contract tests and desktop integration tests. Exercise failure paths with unavailable GPU, missing codec, cancelled jobs and stale project revisions. Mark a capability complete only after its real desktop path passes.
