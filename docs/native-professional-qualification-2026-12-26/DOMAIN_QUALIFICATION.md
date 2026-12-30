# Domain qualification register

This register joins the six audit passes to the 17 requested domains.
Paths refer to the repository root unless linked to another report here.
Source confirmation establishes ownership and routing. Runtime qualification
requires the matched boundary evidence described in
[Stage output verification](STAGE_OUTPUT_VERIFICATION.md).

| Domain | Owner and evidence | Verdict and remaining acceptance |
| --- | --- | --- |
| Application shell | `apps/desktop/src-tauri`, Tauri configuration, state and command modules. [Build evidence](CURRENT_SOURCE_BUILD.md) | Development shell builds. Packaged startup, window lifecycle, WebView presentation and shutdown remain unverified. |
| IPC and bridge | `commands/dispatch.rs`, `native-content-driver.ts`, `native-projection-commit.ts`. [IPC review](IPC_AND_RECONCILIATION.md) | Partial. Fenced receipts exist. Exercise cancellation, rejected commands, late responses and project replacement. |
| Project state | `octavius-app/src/dispatch.rs`, `dispatch_fenced.rs`, `commands/project.rs`. [Batch](NATIVE_BATCH_REPRO.md), [save](SAVE_SWITCH_OWNERSHIP.md) | Defective under overlapping batch and save/switch interleavings. Verify native revision, undo and reopen together. |
| Media ingestion | `commands/media.rs`, `octavius-media`, `decoder/src/formats.rs`. [Footage](FOOTAGE_PRECISION_QUALIFICATION.md), [relink recovery](MEDIA_RELINK_RECOVERY.md) | Defective for tested relink retry and shared-path identity cases. RGB16 source identification fails in the tested path. Verify streams and camera formats. |
| Source Monitor | `commands/source_monitor.rs`, `panels/source-monitor/`. [Session ownership](SOURCE_MONITOR_OWNERSHIP.md), [source edit](SOURCE_EDIT_FINDING.md), [paused clock](SOURCE_RANGE_CLOCK_FINDING.md), [overwrite](EQUAL_COUNT_BATCH_FINDING.md) | Defective under stale session and project-switch interleavings, paused audio-only stepping and equal-count clip replacement. Marks and insert match in the controlled run. [Native device callbacks](AUDIO_DEVICE_CLOCK_EVIDENCE.md) were tested separately; Source Monitor physical output remains unverified. |
| Timeline | `octavius-core/src/reducer/`, `timeline/` UI, `evaluation/src/`. [Reverse overwrite](REVERSE_OVERWRITE_FINDING.md), [keyed split](KEYED_SPLIT_FINDING.md), [toolbar IDs](TOOLBAR_SPLIT_ID_FINDING.md) | Defective for tested reverse and retimed edits and immediate delete after razor split. Preserve source windows, linked state, IDs and undo. |
| Program Monitor | `preview_pipeline/`, `preview_loop/`, `frame_stream.rs`, `webgpu-preview-canvas.tsx`. [Wire boundaries](PREVIEW_WIRE_BOUNDARIES.md), [composition](PREVIEW_COMPOSITION_PARITY.md), [live memo](LIVE_FRAME_MEMO_IDENTITY.md) | Partial. Four matched CPU/GPU frames agree. A controlled live memo case returns stale pixels for a blocking request. Verify displayed frame age, sizing, color and synchronization on actual presentation. |
| GPU | `gpu/src/executor/`, `renderer/src/pipeline.rs`. [Render contracts](RENDER_AND_COLOR_CONTRACTS.md) | Partial. Backend choice and readback are distinct. Verify device loss, resource lifetime, copy cost and route under mixed effects. |
| Effects and transitions | `render-graph/src/`, `renderer/src/`, `protocol/src/effect_backends.rs`. [Render contracts](RENDER_AND_COLOR_CONTRACTS.md) | Partial. CPU-only routes and FP16 rejection are explicit. Compare effect order, parameter and backend output on matched frames. |
| Text and graphics | `evaluation/src/text_renderer/`, renderer text routes and protected caption work. [TXT-060](STAGE_OUTPUT_VERIFICATION.md) | Partial. Historical producer and presentation evidence isolates a scaling loss. Preserve caption work and verify live output and export. |
| Keyframes | `curves/src/sampler.rs`, `evaluation/src/keyframe_eval.rs`, UI projection. [Animated split](ANIMATED_SPLIT_FINDING.md), [rejection](KEYFRAME_RECONCILIATION_FINDING.md) | Defective for tested split and rollback cases. Check samples, native receipts, undo and reopened curves. |
| Masks and rotoscoping | `commands/mask_intel.rs`, `state/preview_matte.rs`, versioned matte providers. [Fallback tracking](MASK_FALLBACK_FINDING.md), [selection timing and asynchronous ownership](MASK_SELECTION_TIME_FINDING.md) | Defective for moving subjects without neural checkpoints. A trimmed clip decodes the wrong source time, and the mounted selection overlay can dispatch a stale response to another clip. Verify loaded-model tracking and preview/export matte parity. |
| Audio | `octavius-playback/src/audio_session.rs`, `state/transport.rs`, `ner-audio`. [Fade split](AUDIO_FADE_SPLIT.md), [AAC priming](AUDIO_DECODER_PRIMING.md), [silent device clock](AUDIO_DEVICE_CLOCK_EVIDENCE.md), [Audio Lab Apply](AUDIO_LAB_REPOINT_FINDING.md) | Defective for copied split fades, the tested decoder-origin discrepancy and trimmed Audio Lab repoint. Real WASAPI callbacks ran on a ten-second silent fixture. Physical latency, sustained A/V drift and loopback remain unverified. |
| Waveforms | `channel_waveform.rs`, `waveform_store.rs`, `waveform-envelope.ts`. [Sample evidence](WAVEFORM_SAMPLE_EVIDENCE.md), [retime](WAVEFORM_RETIME_MAPPING.md) | Defective for the tested speed-ramp placement. PCM bucket statistics passed the tested fixture. Check cache identity and displayed buckets. |
| Export | `commands/export.rs`, `runtime/src/pipeline.rs`, `muxer/src/`. [4K](HIGH_RESOLUTION_EXPORT_FINDING.md), [precision](FOOTAGE_PRECISION_QUALIFICATION.md), [settings](EXPORT_CONTROL_FINDING.md) | Defective for tested default 4K decode geometry, profile carry-over and PCM depth. FP16 delivery converts to RGBA8. Check output fidelity, timestamps, audio, cancellation and destination safety. |
| Project and media panels | `panels/`, `bridge/`, `export-workspace/`. [Control register](PANEL_QUALIFICATION.md), [add readiness](PROJECT_PANEL_ADD_FINDING.md) | Defective under the injected add failure. A preview-ready event names a missing native clip. Complete remaining controls through receipt, preview and persistence. |
| OAMR | `protocol/src/resource_pressure.rs`, `resource_governor.rs`. [Admission callers](RESOURCE_ADMISSION_CALLERS.md) | Defective for concurrent unreserved admission. Measure actual process-tree and GPU peaks under mixed work. |
| Diagnostics | `MDS` shell commands and UI clients, profiling guards. [Diagnostic review](DIAGNOSTIC_LEFTOVERS.md) | Partial. Confirm bounded retention, overhead and truthful backend reporting. Qualify release packaging and privacy. |

The remediation order and acceptance gates are in [Sequence](SEQUENCE.md).
The [export destination probe](EXPORT_DESTINATION_SAFETY.md) identifies
container lookup and sequence cleanup failures. The
[alpha probe](ALPHA_COMPOSITION_FINDING.md) distinguishes PNG and ProRes
4444 behavior through the two working profiles.
The [main report](README.md) includes the industry comparison and architectural
verdict. No application implementation changes are part of this audit.

The [track audio probe](TRACK_HEADER_CONTROLS.md#audio-output-controls)
also demonstrates a disabled-track control mismatch at the offline PCM
boundary.

The [session tap](TRACK_HEADER_CONTROLS.md#live-session-preparation)
also retains the hidden audio track during native session preparation.
# Timeline drag follow-up

The [marker drag trace](TIMELINE_MARKER_DRAG_FINDING.md) reproduces a lost
final pointer update before the scheduled animation frame.

The [mounted drag trace](TIMELINE_DRAG_TRANSITION_FINDING.md) demonstrates
that moving a clip retains an invalid between-transition pairing. Scene
membership, persisted clips and undo/redo were checked. Pixel presentation
remains unverified.

