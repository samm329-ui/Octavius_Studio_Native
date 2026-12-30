# Octavius Studio native engineering qualification

**Decision** — [Final architectural verdict and ranked remediation specification](FINAL_ARCHITECTURAL_VERDICT.md).
The [control qualification gaps](CONTROL_QUALIFICATION_GAPS.jsonl) list remaining
unverified boundaries for each indexed attribute.

The [matched edit probe](EDIT_FORMAT_PARITY.md) compares the same edits on
equivalent 8-, 10-, 12- and 16-bit video, including mixed-depth dissolves and
decoded ProRes delivery.

The [Source Monitor shortcut trace](SOURCE_SHORTCUT_OWNERSHIP.md) demonstrates
modified I being consumed as a source mark.

The [high-depth delivery trace](DEPTH_DELIVERY_FINDING.md) verifies the
streaming RGBA8 conversion and a lost range setting with independently decoded
ProRes, HEVC and DNxHR fixtures.

The [marker drag trace](TIMELINE_MARKER_DRAG_FINDING.md) reproduces a lost
final pointer update before the animation-frame callback.

The [timeline drag trace](TIMELINE_DRAG_TRANSITION_FINDING.md) follows a
snapped move through native commit, scene evaluation, reopen and history.
It demonstrates a retained transition pairing after the clip moves.

The [export destination safety probe](EXPORT_DESTINATION_SAFETY.md) covers
container cancellation, save-path identity and sequence cleanup.
The [alpha composition probe](ALPHA_COMPOSITION_FINDING.md) identifies an
incorrect opaque descriptor in the FP16 path for transparent PNG footage.
The [industry reference check](INDUSTRY_REFERENCE_CHECK.md) records the
observable vendor contracts used for comparison.

## Verdict

The native-first architecture is suitable in principle for a professional nonlinear editor. Retain Rust ownership of project and media state, the Tauri interaction shell, wgpu rendering, and the existing decoder and encoder integrations. The current checkout does not establish professional production qualification. In particular, independent legacy edit ownership, whole-system resource guarantees, physical playback synchronization, and end-to-end image and audio parity remain open. The highest-value work is to close these contracts incrementally before tuning individual kernels.

This is a source-led audit of the live working tree. It combines direct inspection of representative paths with prior qualification records. It is not an exhaustive line-by-line review or a fresh desktop benchmark. The confidence labels below deliberately separate source facts, demonstrated failures, historical results and recommendations. No application code, caption work or existing evidence was changed for this audit.

## Baseline and method

The [import metadata trace](IMPORT_FORMAT_METADATA.md) demonstrates loss of
source layout, profile and color tags in the stored probe. The
[footage qualification](FOOTAGE_PRECISION_QUALIFICATION.md) covers codec and
precision behavior at decoding, rendering and export boundaries.
[Inspector audio evidence](INSPECTOR_AUDIO_VOLUME.md) verifies the tested
volume change at the mixed PCM ring.
[Stereo pan continuity](AUDIO_PAN_LAW.md) records a gain discontinuity at
center in the live and seeked mixer paths.
[VFR export](VFR_EXPORT_FINDING.md) compares producer and decoded export
identities. [VFR import](VFR_IMPORT_FINDING.md) identifies variable frame intervals
that the stored flag misses when nominal and average rates agree.

**Mandatory engineering principle** [Stage-by-stage output verification](STAGE_OUTPUT_VERIFICATION.md) governs every finding and correction proposal. Compare equivalent inputs at successive boundaries and identify the first demonstrated divergence. TXT-060 is the reference case.

- Branch production-readiness, HEAD a6db34f0fbff74739cf98d7d9320f0baf9b4978e. The checkout contains modified and untracked implementation, tests, media, build outputs and reports. The audit uses the working tree, including the current audio, preview, waveform and text changes. Preserve these files.
- The adjacent master reconstruction, especially 11_CURRENT_ARCHITECTURE_2026-12-26.md and its data directory, provides an inventory and leads. Its 45 regions, 610 nodes, 669 edges and 296 registered commands are reported counts, not independent behavioral coverage. The literal IPC usage audit can miss dynamic commands.
- The [native dependency graph](DEPENDENCY_GRAPH.md) independently inventories 34 reachable local Cargo packages and 119 local declarations from the shell using offline Cargo metadata. It includes optional and development edges and does not prove runtime execution.
- The [runtime ownership map](RUNTIME_OWNERSHIP.md) traces source-level startup, worker ownership and shutdown routes. Its inventory records call sites, with live process counts still unverified.
- The architecture reassessment and OAMR qualification reports supply historical measurements and hypotheses. Their results belong to their stated revisions and hardware. The six passes below cover ownership, flows, mathematics, resources, product comparison and remediation.
- Evidence labels: **Confirmed** means directly supported by source or an identified prior run. **Defective** means a concrete contract violation has evidence. **Partial** means only a portion has been established. **Unverified** means no sufficient evidence was collected. **Recommendation** denotes proposed work.
- Paths below are relative to the repository root. Symbols are included to locate the evidence in the current tree. Targeted current-source builds and offline probes are recorded in [Current-source build evidence](CURRENT_SOURCE_BUILD.md). The development desktop shell built successfully. Interactive and packaged-release qualification remain open. Earlier successful checks were reused where their inputs and artifacts remained applicable.

**Mandatory footage qualification** — [Footage, codecs and precision](FOOTAGE_PRECISION_QUALIFICATION.md)
extends the stage-by-stage rule to codec profiles, pixel layouts, color,
alpha and output precision. The audit reproduces 16-bit still loss and
the RGBA8 export boundary. A codec smoke pass does not qualify its full workflow.
A full linear RGBA16 ramp converted to FP16 retained 7,169 of 65,536 distinct
values. The report specifies editing parity gates for supported representations
and mixed-format timelines.

The [high-depth edit and reopen probe](HIGH_DEPTH_EDIT_PARITY.md) found cold
seek failures and frame-identity differences after split, move and JSON reopen.
The [adjustment reload finding](ADJUSTMENT_RELOAD_FINDING.md) demonstrates
effect enablement loss during UI hydration and a subsequent native edit.

Tagged PQ and HLG fixtures expose different working-unit conventions that require caller-level qualification. The [AAC trace](AUDIO_DECODER_PRIMING.md) records a separate sample-origin discrepancy across decoder routes.

The [requirement review](REQUIREMENT_REVIEW.md) records evidence and remaining gaps for the requested passes and invariants.

The [control evidence register](CONTROL_EVIDENCE_REGISTER.md) separates
source candidates from the tested interactions. [Keyframe evidence](KEYFRAME_PANEL_EVIDENCE.md)
includes native and UI curve sampling through isolated mock IPC. The
[Tauri IPC evidence](TAURI_IPC_EVIDENCE.md) adds registered mock-runtime
dispatch, receipt replay, event publication and persistence checks.
The
[export settings finding](EXPORT_CONTROL_FINDING.md) demonstrates codec
profile carry-over and loss of requested PCM depth at the encoder boundary.
The [mask fallback finding](MASK_FALLBACK_FINDING.md) isolates unchanged
matte propagation reported as Tracking when neural checkpoints are absent.

The [command inventory](COMMAND_CALL_INVENTORY.md) maps direct UI factory calls to native owners. The [overlap measurements](RESOURCE_OVERLAP_MEASUREMENTS.md) record process-tree samples for concurrent native exports.

The [transition round trip](TRANSITION_ROUNDTRIP.md) checks a native duration edit, matched-time evaluation and project reopen against current-source debug libraries.
Its [pixel comparison](CPU_DISSOLVE_COMPOSITION.md) demonstrates excess attenuation in CPU composition and the reconstructed GPU export graph, with decoded export checks for both profiles.
The [held canonical frame finding](HELD_CANONICAL_FRAME_FINDING.md) shows a
separate FP16 export failure for 10-bit footage, including a same-codec
control and a mixed-codec reproduction.
The [isolated panel interaction test](PANEL_RUNTIME_EVIDENCE.md) mounts the real transition editor and verifies duration, alignment, reverse and easing through a test bridge to the native Store. Production IPC and physical presentation remain open.
The [panel reachability graph](PANEL_REACHABILITY.md) separates source
paths from controls whose visibility remains unproven.
The [Source Monitor ownership test](SOURCE_MONITOR_OWNERSHIP.md) reproduces
stale audio disposal and a delayed UI response with registered mock IPC.
The [source insertion test](SOURCE_EDIT_FINDING.md) confirms a normal
audio insert through native state and reopen and reproduces an unsent insert
during a project-switch barrier. The [paused source clock finding](SOURCE_RANGE_CLOCK_FINDING.md)
traces the first incorrect status after a successful audio-only frame step.
The [equal-count batch finding](EQUAL_COUNT_BATCH_FINDING.md) reproduces a local
history failure during source overwrite before native replay starts.
The [toolbar split identity finding](TOOLBAR_SPLIT_ID_FINDING.md) shows an
immediate delete addressing optimistic IDs and receiving a native no-op.
The [inspector transform run](INSPECTOR_TRANSFORM_EVIDENCE.md) verifies
Position X entry and reset through native evaluation and reopen. An injected
failure leaves the legacy position field and transform inconsistent.
The [Project panel add test](PROJECT_PANEL_ADD_FINDING.md) shows a failed
native batch still emitting preview readiness for a missing clip.
The [native relink test](MEDIA_RELINK_RECOVERY.md) reproduces a failed retry
and a cross-asset path change through registered mock IPC.
The [save-switch test](SAVE_SWITCH_OWNERSHIP.md) reproduces a stale path
overwriting a disposable project file. The [queue test](EXPORT_QUEUE_OWNERSHIP.md)
reproduces lost entries after rejected and null submissions.
The [silent device run](AUDIO_DEVICE_CLOCK_EVIDENCE.md) measures actual WASAPI
callbacks and paused seeking on the host. Physical loopback remains unverified.
The [export control finding](EXPORT_CONTROL_FINDING.md) traces custom size
selection and codec-profile carry-over through the mounted panel and muxer.

The [domain qualification register](DOMAIN_QUALIFICATION.md) lists the
evidence and outstanding acceptance checks for all 17 requested domains.

## 1. Architecture and ownership

The original caption editor evolved through browser editing and native export into a desktop product. Native desktop operation is the qualification target. Browser-only routes remain relevant when they are reachable from the desktop or share code, and are not a reason to preserve a second authority.

    Tauri / WebView2 shell
      React editor: interaction, drafts, presentation
        dispatch facade -> native commands / receipts
      Rust Store: project, revision, history
        -> immutable preview snapshot -> evaluation -> render graph
          -> wgpu or declared CPU compositor -> frame stream -> canvas
        -> audio plan -> preparation worker -> bounded PCM ring -> device
        -> submitted export snapshot -> evaluation / providers -> encoder -> mux
        -> persistence -> project file and referenced media
      Source Monitor -> independent native source session / clock
      Resource policy + diagnostics -> owner-local caches and workers

These arrows describe dependencies and responsibility. They do not imply a single process for all work or zero-copy transfers. Tauri also bundles FFmpeg and GStreamer runtimes and a browser runtime. The separate Chromium/CDP host has its own process costs and must be included in process-tree measurements.

| Owner | Source evidence | Contract |
| --- | --- | --- |
| Shell | apps/desktop/src-tauri/tauri.conf.json, commands/, state/ | Desktop lifecycle, command boundary, worker lifetime and presentation delivery |
| Project | rust/engine/crates/octavius-app/src/dispatch.rs and dispatch_fenced.rs | Authoritative project, revision, undo/redo and transaction receipts |
| UI projection | apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts and native-projection-commit.ts | Temporary drafts, generation checks and receipt reconciliation |
| Evaluation | rust/export/crates/evaluation/src/lib.rs, interval_index.rs, dependency_view.rs, clip_cache.rs | Derived time-specific state, bounded reuse and reference evaluation |
| Preview | apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs, preview_loop/render.rs, frame_stream.rs | Snapshot construction, cancellable render work and bounded delivery |
| Media and rendering | apps/desktop/src-tauri/src/media_providers/cache.rs; rust/export/crates/renderer/src/pipeline.rs; gpu/src/executor/core.rs | Independent decoder cursors, backend selection and composition |
| Audio | rust/engine/crates/octavius-playback/src/audio_session.rs; apps/desktop/src-tauri/src/state/transport.rs | Prepared PCM, device clock, transport readiness |
| Export | apps/desktop/src-tauri/src/commands/export.rs; rust/export/crates/runtime/src/pipeline.rs | Frozen job inputs, streaming execution, cancellation and output promotion |
| Resources | rust/export/crates/protocol/src/resource_pressure.rs; apps/desktop/src-tauri/src/resource_governor.rs | Shared pressure signals and reservations alongside owner-local bounds |

The dependency direction is sound when UI projections remain disposable and derived caches never become project authority. Multiple independent cursors are necessary for simultaneous different source positions. Multiple render or audio contexts are justified by different deadlines and output requirements. They require a shared semantic contract and comparative tests.

## 2. End-to-end flows

### Import and source review

The media commands in apps/desktop/src-tauri/src/commands/media.rs expose probing and import. Probe metadata is associated with a project asset; managed and referenced storage modes affect materialization on load. The source monitor UI in panels/source-monitor/SourceMonitor.tsx binds a source canvas and uses its own session ID. commands/source_monitor.rs opens a native session with a generation; source-monitor-actions.ts routes persisted review metadata and markers through the dispatch facade. Insert/overwrite and drag actions derive the selected source range before editing the sequence. Verify the resulting native clip source range and track patching after commit and reopen.

**Confirmed** The current main Source Monitor is native-session based. The historical HTMLMediaElement finding no longer describes that path. Other video elements remain in extraction, crop, thumbnail and rotoscope paths. Their presence alone does not establish active playback duplication. **Partial** Source playback audio, seek precision, independent clock and offline relink still require desktop evidence.

### Editing and state

Interaction -> UI draft -> dispatch facade -> native fenced command or batch -> reducer -> revision and receipt -> UI reconciliation -> preview invalidation and history refresh -> save. dispatch_fenced.rs has revision fences, transaction status and rollback boundaries. native-projection-commit.ts submits the exact command batch with a transaction ID and records the receipt. native-revision-mirror.ts consumes project-changed events and refreshes history on advancing revisions.

**Defective** The legacy begin_batch API has one batch_depth and one batch_before in dispatch.rs:54-63, 472-484, 621-653. Nested checkpoints protect stack nesting. They cannot identify independently overlapping owners. If A begins, B begins, B edits, A cancels before B ends, stack cancellation can restore the wrong checkpoint or capture another gesture. Fenced batches reduce exposure where used. Establish remaining callers before changing or retiring the legacy API. The analogous TS store has historically shared this design; current caller coverage remains to be verified.

**Partial** Receipt fencing and project-switch generation exist. A rejected or late result must restore or reconcile the exact affected projection, including after project switch. The revision event drives two history reads through native-history-state.ts, so gesture-level IPC amplification is a candidate for measurement.

### Program preview

Transport request -> scheduler -> snapshot cache -> evaluation at timeline time -> source provider lookup -> render graph -> GPU textures or CPU compositor -> readback or supported native presentation -> frame stream -> UI upload/presentation -> acknowledgement. Preview snapshots cache project-to-state conversion and fonts; revision stamping and publish checks guard against stale builds. The render worker supports cancellation. ORPV v2 carries identity plus RGBA8 payload, and frame_stream.rs documents soft 64 MiB and hard 256 MiB accounting thresholds with limited forgiveness of stale acknowledgements.

**Confirmed** GPU execution to textures exists in gpu/src/executor/core.rs:205 and readback is separately requested. The usual CPU-pixel delivery route can incur GPU readback and browser upload. Native surface paths need independent stacking, resizing and device-loss checks. **Partial** The actual route selected on each device and the cost of each copy require trace evidence. The latest working-tree changes to preview blitting and canvas backing are part of the audit baseline.

### Audio and waveform

Project audio structure -> session preparation -> render worker -> PCM ring -> device callback -> device clock -> transport readiness gate -> program clock. audio_session.rs owns a bounded SPSC ring and callback-side device resampling. state/transport.rs:64-81 retargets preparation while held. Live parameter updates use audio-param-sync.ts; structural revision changes require plan replacement. Waveform analysis is a separate source-relative path through the decoder and channel_waveform.rs, persisted in waveform_store.rs and displayed using waveform-envelope.ts.

**Confirmed** The existing headless investigation reproduced stale preparation priority during a forced hold, and recorded recovery after retargeting. It did not reproduce the reported spontaneous initial buffering. The candidate AAC source had a 1,764-frame packet timestamp gap at 44.1 kHz, or 40 ms. audio_provider.rs:20 reconciles gaps and overlaps; the FFmpeg timestamp filter is shared. The recorded final AAC comparison matched 3,000 stereo buckets on that candidate. The affected project identity and physical audio output remain unconfirmed. Waveform drawing now uses signed extrema and leaves pending tiles empty.

### Export and persistence

Export submission freezes the project at commands/export.rs:1077 and resolves marks and rate from the submitted state at 1240-1273. The rational pair is authoritative while a rounded legacy integer remains. runtime/src/pipeline.rs streams evaluated frames, tracks cancellation and finishes the muxer before final promotion. provider_map.rs allocates independent cursor slots for overlapping source use. Check all consumers of the integer field before declaring fractional-rate parity.

Project save in commands/project.rs:169 captures a project and revision, writes via persistence_ops and marks that revision clean. It also serializes again to obtain length at line 182. Load validates before materializing and swapping state. Verify interrupted writes, missing media, relinking, schema migration and save-during-edit using disposable projects. The full-project IPC hydration path at line 464 is suitable for lifecycle operations and should be measured if used in hot paths.

## 3. Mathematical and algorithmic contracts

| Contract | Evidence and assessment | Qualification |
| --- | --- | --- |
| Frame rate | octavius-core/src/timebase.rs:7-29 validates positive rational values and canonicalizes. Export carries numerator/denominator. Historical unconditional 24 fps rounding is superseded on the inspected path. | Partial. Compare all export adapters, bake and legacy integer consumers at 24000/1001 and 30000/1001. At frame 24,000, 24 vs 24000/1001 differs by one second. |
| Time domains | core/src/time.rs uses ticks and frame conversion, while evaluation accepts millisecond times. keyframe_eval.rs:23-41 samples sorted keys and handles span; compute_source_time_at_frame_structured handles source mapping. | Partial. Test half-open intervals, negative offsets, trim, reverse, freeze, speed ramps and long durations against a rational reference. Define rounding at boundaries explicitly. |
| Keyframes | core/src/keyframes.rs:37-60 normalizes key times and legacy interpolation; evaluation keyframe_eval.rs:69-150 uses typed or legacy interpolation and shared easing. | Partial. Test left-key interpolation, duplicate times, easing extrema and exact undo/redo of keyframe movement. Source-time speed integration must agree with split and slip edits. |
| Coordinates | Graph and renderer consume evaluated transforms; UI has separate canvas backing and presentation sizing. | Unverified end-to-end. Use asymmetric corner markers at non-square pixel ratios, rotated crops and nested transforms. Check inverse hit testing and alpha edges at multiple DPI scales. |
| Color | color/src/transform.rs separates transfer, gamut, range and tone mapping. GPU and CPU routes can differ by profile. | Partial. Compare tagged limited/full range, 8/10-bit, HDR/SDR, alpha premultiplication and chroma subsampling; verify metadata in the encoded file. |
| Audio | Decoder packet reconciliation preserves source time and rejects gaps above 60 s. DeviceResampler and DeviceClock live in playback; export audio is a distinct sink. | Partial. Compare sample counts and impulse positions at 44.1/48 kHz across seek, split, resample and device changes. Offline simulation cannot establish physical latency. |
| Waveform | channel_waveform.rs:6-35 stores signed channel extrema; UI aggregates overlap in waveform-envelope.ts. Versioned persistent chunks use source identity and a 512 MiB budget. | Partial. Test impulses on bucket boundaries, stereo cancellation, silence, RMS weighting, reopen, source replacement and backend fallback. |
| Cache validity | evaluation/src/lib.rs:168-244 requires a revision to name one immutable timeline state; same-revision structural checks are debug-only. clip_cache.rs records inputs for bounded reuse. | Partial. Compare indexed and cached evaluation with the full reference after randomized topology, routing, adjustment and undo changes. Never reuse an identity for different content. |

For fractional rate, use t(n) = n × denominator / numerator seconds. For constant-speed clips, source time is source-in plus speed times elapsed clip time. For variable speed, integrate the speed curve in the defined time domain and preserve the mapping across splits. Audio sample positions should derive from absolute time or a remainder accumulator so repeated rounding does not drift. For half-open ranges [in, out), a split must cover the original interval exactly once.

## 4. Resource and execution forensics

**Defective** request_memory_admission in protocol/src/resource_pressure.rs:990-1032 returns admitted from a current total without reserving the request. Two simultaneous callers can each pass and collectively exceed the ceiling. Essential work can still be admitted after reclamation. try_reserve_background and try_reserve_foreground at 898-930 already provide reservation mechanisms. The defect is incomplete coverage of admission callers, not absence of a reservation primitive. Synchronous global reclamation on an unprotected caller can also block that caller. The governor attempts to keep reclamation off critical paths.

**Confirmed** renderer/src/pipeline.rs:301-395 routes CPU-only features and unsupported combinations explicitly. protocol/src/effect_backends.rs documents effects whose GPU implementation would produce identity or different output. These are legitimate quality-preserving fallbacks. GPU initialization failure and device loss also justify a fallback or an explicit failure when a requested precision profile cannot be supported. Investigate unexpected routes, rather than forcing every frame onto the GPU.

| Evidence | Interpretation |
| --- | --- |
| Historical OAMR production qualification, 2026-12-23, Windows 4C/8T, 7.84 GiB RAM, GTX 1650 4 GB | 720p multilayer export reported 40.47 ms/frame, about 24.7 fps. Historical upload 7.98 ms and readback 5.71 ms at 720p. These are not current preview measurements. |
| Same historical report | More than eight concurrent software FFmpeg streams hit a CPU cliff. A 16-stream normal ceiling was too high for that host. Retest adaptive limits against codec and hardware. |
| Audio investigation, 2026-12-26 | Forced hold recovered in 122 ms after retargeting; simulated 16 s output reported zero underruns. Ten concurrent analysis windows also reported zero simulated underruns. No physical device measurement. |
| Payload size calculation, not a benchmark | One 1920×1080 RGBA8 frame is 8,294,400 bytes. At 30 fps one full-frame transfer is 248.8 MB/s. At 3840×2160 it is 995.3 MB/s. Additional copies, row alignment and higher precision increase traffic. |

Measure decode opens and seeks by source and cursor, GPU submit versus completion, readback wait, upload, IPC bytes, presentation age, queue wait, callback underruns, process-tree private bytes and GPU residency. Separate cold start from warm playback and report p50/p95/p99 with workload and hardware. A tracked allocation ceiling is not a hard bound on total process memory or VRAM. Do not infer GPU speed from CPU submission time.

## 5. Workflow and panel qualification

The comparison is based on observable vendor documentation. No claim is made about proprietary internal implementations. The status is a source assessment of Octavius and requires interactive qualification where indicated.

| Workflow | Octavius assessment | Professional reference and gap |
| --- | --- | --- |
| Media bin / import / relink | Partial. Native probe, import, asset identity and project persistence exist. Thumbnail and relink behavior need offline/changed-file tests. | Premiere media management. Verify missing media and stable identity across reopen. |
| Source / Program monitors | Partial. Native source session and distinct program transport exist. Test marks, frame stepping, insert/overwrite, audio-only and seek latency. | Premiere source/program editing. Require source-to-sequence range agreement. |
| Timeline and shortcuts | Partial. Reducers and command semantics cover edits; linked, ripple, roll and multi-track operations need transaction ownership tests. | Premiere precision and CapCut quick interaction. Require one gesture per undo and deterministic cancellation. |
| Effects / transitions | Partial. Registries and backend routing exist; CPU-only transitions and effects are explicit. | Premiere accelerated effects. Compare preview/export for order, handles and unsupported combinations. |
| Keyframes / curves | Partial. Shared easing and typed sampling exist. Check final native value, time domain, interpolation and undo after drag. | Resolve and Premiere keyframe controls. Require sampled curve parity. |
| Color / scopes | Defective for the [vectorscope sampling fixture](SCOPE_SAMPLING_FINDING.md). Transfer and gamut machinery exists. Monitoring and end-to-end tagged output remain unqualified. | Resolve grading and calibrated monitoring. Require explicit working/output spaces and scopes matching output. |
| Audio mixer / monitoring | Partial. Native session, device clock and export mixer exist. Physical sync, device selection and routing under load remain unqualified. | Fairlight routing and monitoring, Premiere device, clock and latency settings. Require loopback and bus parity. |
| Waveforms | Partial. Per-channel signed extrema and bounded persistent storage exist. Fallback seek parity remains open. | Accurate channel display at all zooms. Test against decoded samples. |
| Text / captions / graphics | Partial. Existing font-face resolution, native rendering and legacy painter selection are documented in the current architecture update. Preserve protected work. Weight-only word overrides and missing fonts remain parity risks. | CapCut fast caption styling and Premiere graphics. Verify font identity and preview/export without modifying caption work. |
| Masks / rotoscoping | Partial. commands/mask_intel.rs has per-request cancellation ownership and supersession checks. Temporal quality, offline model availability and matte version parity need fixture evidence. | Resolve compositing and tracking. Require stable matte edges across frames and export. |
| Export / queue | Partial. Frozen submissions, rational rate and cancellation exist. Full resolution/profile parity, audio boundaries and failure recovery need current qualification. | Premiere delivery formats and Resolve finishing. Require decoded output checks and atomic destination handling. |
| Panels / settings / diagnostics | Partial. Project, source, timeline, text, effects, color, audio, masks and queue have dedicated paths. Diagnostics include MDS and pressure sampling. Panel visibility and every control's native receipt are not exhaustively traced. | CapCut discoverability and fast repeat actions. Verify each visible control's enabled state, commit, undo and persistence. |

Official references

- [Adobe audio hardware preferences](https://helpx.adobe.com/uk/premiere/desktop/get-started/preferences-and-settings/audio-hardware-preferences.html)
- [Adobe GPU acceleration](https://helpx.adobe.com/premiere/desktop/get-started/technical-requirements/enable-mercury-playback-engine-gpu-accelerated-renderer.html)
- [Adobe hardware decoding and encoding](https://helpx.adobe.com/premiere/desktop/troubleshooting/playback-issues/optimize-playback-performance-for-h264-h265-media.html)
- [Blackmagic Fairlight](https://www.blackmagicdesign.com/products/davinciresolve/fairlight)
- [CapCut Desktop workflows](https://www.capcut.com/tools/desktop-ai-power)

## 6. Ranked findings and decisions

| Priority | Finding | Evidence / decision |
| --- | --- | --- |
| P0 | 4K export source detail | Defective on a matched identity-transform fixture. The export provider inherits the 1920-edge preview cap. Explicit full decode improved decoded RGB PSNR from 30.89 to 50.03 dB. See [4K export finding](HIGH_RESOLUTION_EXPORT_FINDING.md). |
| P0 | Footage precision and delivery | 16-bit stills lose precision at open. The FP16 export stream converts to RGBA8. RGB video format identification also fails for the tested FFV1 fixture. See [footage qualification](FOOTAGE_PRECISION_QUALIFICATION.md). |
| P0 | High-depth preview | H.264 High 10 triggers 30 fast-path holds and a black RGBA8 generic output in the controlled probe. A 16-bit FFV1 fixture crashes the GStreamer decoder path. See [high-depth preview](HIGH_DEPTH_LIVE_PREVIEW.md). |
| P0 | Held high-bit-depth frames | Repeated source-time requests advance the canonical stream and then time out. Same-format 10-bit and mixed-codec FP16 exports fail at frame 45. See [held-frame finding](HELD_CANONICAL_FRAME_FINDING.md). |
| P1 | ProRes RAW output identity | The generated RAW profile encoded ordinary ProRes 4444 with the pinned FFmpeg build. Reject the choice until a genuine encoder is qualified. See [footage qualification](FOOTAGE_PRECISION_QUALIFICATION.md). |
| P1 | Codec profile identity | The output sweep produced ProRes Proxy for 422 and Standard for 422 HQ. DNxHD failed with the generated arguments on the tested geometry and rate. See [output profile sweep](FOOTAGE_PRECISION_QUALIFICATION.md). |
| P1 | Export settings fidelity | H.265 retains an incompatible H.264 profile. A 24-bit PCM request produces 16-bit output in the isolated encoder test. See [export settings](EXPORT_CONTROL_FINDING.md). |
| P1 | Eight-bit alpha in FP16 | The canonical descriptor marks the tested RGBA PNG and QTRLE video opaque. Both GPU reconstruction and decoded export lose transparency. See [alpha composition](ALPHA_COMPOSITION_FINDING.md). |
| P1 | Export artifact and sequence ownership | The desktop save lookup derives an MP4 path for explicit non-MP4 jobs. Canceling a caller-supplied sequence removed pre-existing matching files. See [destination safety](EXPORT_DESTINATION_SAFETY.md). |
| P1 | Mask tracking fallback | Without neural checkpoints the native fallback returns the prior matte with Tracking status for a moving subject. See [mask evidence](MASK_FALLBACK_FINDING.md). |
| P1 | Media relink recovery | A rejected asset or clip update can leave a retry unable to repair clips on the old path. Shared-path matching can update a different asset. See [reproduction](MEDIA_RELINK_RECOVERY.md). |
| P1 | Media-bin add readiness | An injected native batch failure still emits preview-ready for a missing clip. See [Project panel add](PROJECT_PANEL_ADD_FINDING.md). |
| P1 | Audio Lab repoint and receipt | Apply retains the old source trim after baking the trimmed range. An injected dispatch failure also leaves the button showing success. See [Audio Lab evidence](AUDIO_LAB_REPOINT_FINDING.md). |
| P1 | Scope presentation and source | Paused layout changes clear scope canvases. The DOM fallback can select an unrelated video. See [scope panel evidence](SCOPE_PANEL_PRESENTATION.md). |
| P0 | Audio Lab project ownership | A pending Apply can repoint a matching clip ID in an incoming project after the switch completes. See [controlled switch evidence](AUDIO_LAB_REPOINT_FINDING.md#project-switch-during-a-bake). |
| P0 | Independent legacy batch ownership | Defective in the stack-based API under overlapping independent callers. [Native reproduction](NATIVE_BATCH_REPRO.md) confirms the out-of-order close result. Route independent gestures through fenced transactions. Preserve genuine nesting. |
| P0 | Physical playback and output qualification | Unverified. Current headless results cannot establish device clock drift, audible continuity or presented-frame timing. Measure before changing clocks. |
| P0 | Save completion after project switch | Defective in a controlled native save interleaving. A late save installs the old path after Store replacement, and a subsequent save overwrites the old file. See [save ownership](SAVE_SWITCH_OWNERSHIP.md). |
| P1 | Admission race and critical-path reclaim | Defective for unreserved concurrent requests. Extend existing reservations to identified owners; keep global reclamation on the governor and preallocate protected buffers. |
| P1 | Preview/export parity | Partial. Share evaluation semantics and frozen inputs; compare decoded pixels and PCM under backend and profile changes. Retain independent sinks and cursor slots. |
| P1 | Live frame memo identity | Defective in a controlled GStreamer reproduction. A late live frame is cached for a distant requested timestamp and returned to a blocking reader. See [live frame memo](LIVE_FRAME_MEMO_IDENTITY.md). |
| P1 | Fast preview frame age | The controlled fast-path probe returns Presented for a frame hundreds of milliseconds behind the requested source time. See [frame-age trace](FAST_PREVIEW_FRAME_AGE.md). |
| P1 | Broad invalidation and snapshot cost | Partial. Revision-based rebuilds and snapshot fallback are present. Measure cost by command family before introducing dependency ranges; preserve full rebuild on unknown edits. |
| P1 | Copy and decoder pressure | Confirmed possible paths, unmeasured current impact. Trace transfer bytes, decoder duplication and route reasons. Reuse only compatible immutable results. |
| P1 | Audio fallback parity | Defective for the tested AAC sample origin and seek range. [Native trace](AUDIO_DECODER_PRIMING.md) separates demux metadata, decode and command-sequence evidence. Qualify offsets before changing timing policy. |
| P1 | Nonlinear time-remap integration | Defective. Partial segments sample the full easing interval. The numerical reproduction gives 250 ms versus 85.625 ms at the midpoint of a 1 s ease-in-out speed ramp. See [time-remap finding](TIME_REMAP_FINDING.md). |
| P1 | Keyframe rejection ordering | Defective under a source-level interleaving. Guarded rollback can leave an earlier failed key in the local track after a later edit succeeds. See [keyframe reconciliation](KEYFRAME_RECONCILIATION_FINDING.md). |
| P1 | Split identity and immediate edits | A mounted Razor split followed by Delete sends local IDs and receives a native no-op. See [toolbar split identity](TOOLBAR_SPLIT_ID_FINDING.md). |
| P1 | Position edit partial commit | A failed transform dispatch leaves the legacy left field at 120 and the evaluated transform at 0. See [inspector transform](INSPECTOR_TRANSFORM_EVIDENCE.md). |
| P1 | Local replacement batch finalization | Equal-count clip replacement throws before native replay. See [equal-count batch](EQUAL_COUNT_BATCH_FINDING.md). |
| P1 | Paused audio-only source clock | Status returns zero after a successful step, so the next relative step starts at zero again. See [source range clock](SOURCE_RANGE_CLOCK_FINDING.md). |
| P1 | Source edit replay during project switch | Defective under a source-level interleaving. An unsent native command can be treated as successful. See [source edit finding](SOURCE_EDIT_FINDING.md). |
| P1 | Source Monitor audio ownership | Defective under stale close and overlapping open interleavings. Video and audio can refer to different sessions. See [session ownership](SOURCE_MONITOR_OWNERSHIP.md). |
| P1 | Reverse overwrite source windows | Defective in the executed TypeScript planner. The generated head and tail have incorrect source trims. See [reverse overwrite](REVERSE_OVERWRITE_FINDING.md). |
| P1 | Keyed speed split | Defective in the executed native reducer. A linear ramp split uses the static rate and loses boundary interpolation. See [keyed split](KEYED_SPLIT_FINDING.md). |
| P1 | Animated property split | Defective in the native reducer and sampler reproduction. An opacity ramp becomes two constant pieces. See [animated split](ANIMATED_SPLIT_FINDING.md). |
| P1 | Authored audio fades on split | Defective for continuity-preserving cuts. Copied fades produce a measurable boundary dip in the native mixer. See [fade split](AUDIO_FADE_SPLIT.md). |
| P1 | Audio Lab apply ownership | Source-level risk: post-bake settings can differ from submitted settings, and the panel ignores a null dispatch result. See [additional panel traces](ADDITIONAL_PANEL_BOUNDARIES.md). |
| P1 | Waveform placement under speed ramps | Defective in the source mapping and sampler reproduction. A source impulse appears at 250 ms instead of 500 ms on the tested ramp. See [waveform retime](WAVEFORM_RETIME_MAPPING.md). |
| P2 | Export queue retry | Defective in the mounted hook test. Starting removes the local entry before acceptance, and rejected or null replies do not restore it. See [queue ownership](EXPORT_QUEUE_OWNERSHIP.md). |
| P2 | Diagnostic leftovers | Confirmed unconditional media-path and URL logging in import and placement. See [diagnostic review](DIAGNOSTIC_LEFTOVERS.md). Runtime overhead remains unmeasured. |
| P2 | Legacy and gated capabilities | Confirmed VCS_ENABLED=false in state/core.rs:44. Do not activate VCS or delete alternate export and browser paths until caller and product-role inventory is complete. |
| P2 | Diagnostic overhead and packaging | Partial. MDS exists, but runtime overhead and full installer qualification remain open. Earlier NSIS/MSI findings are historical and need a current release run. |

The historical export snapshot mismatch is addressed by submitted snapshot capture on the inspected path. The rational-rate issue is addressed there by the explicit pair, with legacy integer compatibility still requiring caller review. Historical Source Monitor conclusions are superseded by native sessions. Conditional UI reconciliation remains a risk until failure injection covers all active controls.

### Additional caller and fallback checks

- The legacy batch API remains exposed by apps/desktop/src-tauri/src/commands/dispatch.rs:493-528. The fenced implementation also uses begin/end/cancel internally at dispatch_fenced.rs:206-213. The latter executes within a single store operation, which differs from a batch spanning separate IPC calls. Other native callers include timeline_ops/drop.rs and commands/clipping_import.rs. Inspect lock scope and actual UI callers before assigning the same risk to every use.
- rust/export/crates/decoder/src/decoder_policy.rs:10-29 and 187-214 explicitly demotes H.264 hardware after an unclean run using a persistent marker. Software selection in that case is intentional. Record the marker reason and actual decoder factory. An old marker or operator override can explain continued software use even on capable hardware. Validate a safe recovery path before changing the policy.
- The gated VCS codec concern is directly visible in rust/engine/crates/octavius-vcs/src/objects.rs:29 and repository/reader.rs:195, where Gzip and Zstd share an arm. This is a latent compatibility risk while the shell gate is off. Verify actual encoded formats and migration requirements before activation.
- GPU-only execution cannot be inferred from adapter selection. renderer/src/pipeline.rs:301-395 checks frame features, while gpu/src/executor/core.rs:705-734 exposes distinct readback paths. Record backend and reason per frame, including the requested precision. Do not silently route a high-precision request through a lower-precision compositor.

See [Implementation and qualification sequence](SEQUENCE.md) for owners, acceptance criteria and rollback boundaries. The [panel qualification checklist](PANEL_QUALIFICATION.md) records the remaining interaction-level coverage. The adjacent worktree status, diff summary and modified-file hashes identify the inspected baseline.

The follow-up [working-tree review](WORKTREE_DELTA.md) records changed preview source and the new geometry test result. [IPC and reconciliation evidence](IPC_AND_RECONCILIATION.md) and the generated control indices expand static coverage. The indices do not establish runtime behavior for every control.

The [performance evidence review](PERFORMANCE_EVIDENCE.md) incorporates the later EO07 and EO10 controlled export measurements and their limitations. The [time-remap finding](TIME_REMAP_FINDING.md) provides a numerical counterexample and correction specification.

The [export validation review](EXPORT_VALIDATION_GAPS.md) distinguishes the corrected duration guard from the remaining timestamp, color and sample verification gaps. The [keyframe reconciliation](KEYFRAME_RECONCILIATION_FINDING.md), [source edit replay](SOURCE_EDIT_FINDING.md) and [diagnostic review](DIAGNOSTIC_LEFTOVERS.md) record additional source and harness evidence.

The [resource admission caller review](RESOURCE_ADMISSION_CALLERS.md) identifies which owners use reservations, advisory admission or local bounds. Its concurrency example demonstrates the source-level race without claiming a measured process-memory breach.

The [render and color contracts](RENDER_AND_COLOR_CONTRACTS.md) distinguish GPU execution, CPU routing, decode policy, color assumptions and matte provider identity from unverified output parity.

The [reproduction guide](RUN_EVIDENCE.md) summarizes the executable checks and their limits. The initial native harnesses used pre-existing debug artifacts without source-build attestation. Subsequent current-source builds independently reproduced batch ownership, reverse overwrite, keyed and animated splits, and time remapping. See [current-source build evidence](CURRENT_SOURCE_BUILD.md).

The [selected workflow traces](WORKFLOW_TRACES.md) connect concrete interactions to their bridge and native owners. Full mounted-control and physical-device qualification remains open.

The [media relink recovery reproduction](MEDIA_RELINK_RECOVERY.md) isolates partial dispatch and retry failures, plus a shared-path identity mismatch.

The [native time-grid evidence](TIME_GRID_EVIDENCE.md) records 150,045 utility checks against integer arithmetic. It does not establish end-to-end decoder, audio or mux alignment.

The [audio split boundary measurement](AUDIO_SPLIT_BOUNDARY.md) compares all samples, including the cut, for synthetic 44.1 and 48 kHz PCM through the native streaming mixer.

The [authored fade split measurement](AUDIO_FADE_SPLIT.md) shows the boundary difference when both children inherit the original fades.

The [waveform sample qualification](WAVEFORM_SAMPLE_EVIDENCE.md) checks source-frame bucket statistics against synthetic stereo PCM and records the decoder normalization difference.

The [waveform retime finding](WAVEFORM_RETIME_MAPPING.md) documents a source-to-display placement mismatch for a linear speed ramp.

The [native export exploration](EXPORT_PIPELINE_EXPLORATION.md) records two disposable debug-artifact exports and independent timestamp and decoded-output checks. Its linker and provenance limitations prevent release qualification.

The [mandatory stage verification method](STAGE_OUTPUT_VERIFICATION.md) and [current-source build evidence](CURRENT_SOURCE_BUILD.md) establish the new boundary review standard and reproduce the time-remap defect from current source.



## Mask selection source timing

[The selection probe](MASK_SELECTION_TIME_FINDING.md) traces a moved, trimmed clip through native IPC. The overlay supplies timeline time where the decoder expects source time.

[Extended footage delivery](EXTENDED_FOOTAGE_DELIVERY.md) compares RGB8 AVC, YCbCr8 AVC, VP9, AV1 and ProRes 422 source frames. The [composed codec probe](CODEC_EDIT_DELIVERY.md) compares six compressed formats with lossless controls and records the RGB AVC rejection.

The [footage editing coverage ledger](FOOTAGE_EDIT_COVERAGE.md) separates
decode evidence from editing and delivery qualification for each tested
representation.
