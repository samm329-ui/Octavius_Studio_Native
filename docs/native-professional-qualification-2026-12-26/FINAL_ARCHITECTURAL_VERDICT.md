# Final architectural verdict

**Retain the native-first architecture. Professional release qualification is
not established.** Rust owns project state and evaluation, Tauri and the frontend
own interaction and presentation, and the existing native media, wgpu, FFmpeg
and GStreamer integrations provide useful execution paths. The evidence points
to gaps in ownership, timing, frame contracts and delivery. A framework
replacement or wholesale rewrite has no demonstrated benefit.

The smallest corrective program is to strengthen the existing owners in the
order below. The [architecture report](README.md) contains the ownership map,
workflow comparisons and detailed findings. The [dependency graph](DEPENDENCY_GRAPH.md),
[runtime map](RUNTIME_OWNERSHIP.md) and [workflow traces](WORKFLOW_TRACES.md)
provide the source routes. The [implementation sequence](SEQUENCE.md) supplies
additional acceptance details.

## Evidence and scope

This verdict applies to the recorded working-tree baseline on
`production-readiness` at `a6db34f0fbff74739cf98d7d9320f0baf9b4978e`.
The audit reuses applicable historical and current-source evidence. Source
inspection, isolated native tests, mock Tauri IPC, headless interaction and
independent file decoding carry different confidence levels. The [requirement
review](REQUIREMENT_REVIEW.md) records those limits. No application fixes were
made. The [baseline hashes](modified-file-hashes.json) identify the pre-existing
modified files, including protected text work.

The public workflow comparison with Premiere Pro, Resolve/Fairlight and CapCut
is a capability comparison. It does not establish competitor internals or
relative performance. See the [comparison and references](README.md#5-workflow-and-panel-qualification)
and [reference review](INDUSTRY_REFERENCE_CHECK.md).

## Ranked remediation specification

### 1. P0 — Protect project and edit ownership

**Owner** — Rust Store, persistence commands and the existing fenced bridge.
Independent legacy batches can close out of order. A late save can install an
old project path after a switch. Audio Lab can apply a pending bake to a
matching clip ID in another project. [Batch](NATIVE_BATCH_REPRO.md),
[save](SAVE_SWITCH_OWNERSHIP.md), [Audio Lab](AUDIO_LAB_REPOINT_FINDING.md).

Use the existing fenced receipts for independently owned gestures. Bind
commands, asynchronous results and save completion to project generation and
revision. Keep genuinely nested batches nested. Commit asset, clip and source
window changes together, and publish readiness or success only after a valid
receipt. Retain the previous path and project on rejection.

**Gate** — Interleave edits, project switch, save and bake completion using
disposable files. Check native state, UI reconciliation, undo/redo and reopened
files. Exercise [relink](MEDIA_RELINK_RECOVERY.md), [media add](PROJECT_PANEL_ADD_FINDING.md)
and [source overwrite](EQUAL_COUNT_BATCH_FINDING.md) failures. Resolve this
before migrating more callers.

### 2. P0 — Establish source time and frame identity

**Owner** — Shared time evaluation, native reducers and decoder providers.
[Keyed splits](KEYED_SPLIT_FINDING.md), [animated splits](ANIMATED_SPLIT_FINDING.md),
[speed integration](TIME_REMAP_FINDING.md), [VFR export](VFR_EXPORT_FINDING.md)
and [held frames](HELD_CANONICAL_FRAME_FINDING.md) demonstrate distinct failures.
The [preview memo](LIVE_FRAME_MEMO_IDENTITY.md) can associate a late frame with
the wrong request.

Use one source-time mapping with explicit rational timebases and endpoint
rules. Integrate partial speed segments over their actual interval. Partition
all animated properties and fades at a split. Validate transition links after
moving clips. Give exact requests a verified source interval and retain
actual PTS in cache identity. Keep live fallback explicitly marked.

**Gate** — Compare independent source-frame and PCM references before and
after split, trim, move, reverse, retime, reopen and undo. Include cold and
backward seeks, VFR, repeated held frames and [drag transitions](TIMELINE_DRAG_TRANSITION_FINDING.md).
Qualify live frame age separately from exact stills.

### 3. P0 — Enforce the footage and render contract

**Owner** — Media import, decoder, color and renderer. The [4K finding](HIGH_RESOLUTION_EXPORT_FINDING.md)
shows preview geometry reaching export. [Precision evidence](FOOTAGE_PRECISION_QUALIFICATION.md)
shows still-image loss and high-depth preview failures. [Tagged RGB AVC](CODEC_EDIT_DELIVERY.md)
is rejected by both tested profiles. [Alpha](ALPHA_COMPOSITION_FINDING.md) and
[dissolve](CPU_DISSOLVE_COMPOSITION.md) tests expose further composition issues.

Preserve probed codec, layout, bit depth, alpha, color tags and stream timing
in the asset contract. Resolve RGB identity explicitly against the pixel
layout. Preserve source precision and alpha through canonical decode. Use
explicit export geometry and distinguish preview proxies from source media.
Correct the demonstrated dissolve attenuation at graph composition. Define
FP16 tolerances and use a higher-precision path where required.

**Gate** — Run matched RGB8, RGB16, FP16/float, YCbCr, alpha and supported HDR
fixtures through decode, working texture, composition and independently decoded
delivery. Include mixed timelines and the [composed codec controls](CODEC_EDIT_DELIVERY.md).
Compare equivalent frames in a declared color space. Unsupported combinations
must fail explicitly before destructive conversion.

### 4. P1 — Align audio and visible transport

**Owner** — Audio decoder, mixer, source session and preview scheduler.
[AAC priming](AUDIO_DECODER_PRIMING.md), [fade split](AUDIO_FADE_SPLIT.md),
[pan continuity](AUDIO_PAN_LAW.md), [paused source clock](SOURCE_RANGE_CLOCK_FINDING.md)
and [track controls](TRACK_HEADER_CONTROLS.md) have separate evidence.

Unify sample origins across decoder routes, preserve fade ownership across
cuts, choose a continuous pan law and apply track enablement to the actual
mix. Fence source audio/video installation and preserve paused source time.
Keep separate sink clocks observable.

**Gate** — Compare decoded and mixed PCM at fixed sample positions, including
44.1/48 kHz, seek, split, mute, pan and automation. Measure device loopback
and presented-frame timing under sustained load before approving A/V sync.

### 5. P1 — Make delivery truthful and safe

**Owner** — Export configuration, runtime, muxer and desktop job management.
[Streaming delivery](DEPTH_DELIVERY_FINDING.md) converts FP16 to RGBA8 and
loses the selected range. [Export settings](EXPORT_CONTROL_FINDING.md) and
[profile sweep](FOOTAGE_PRECISION_QUALIFICATION.md) show profile or PCM depth
mismatches. [Destination safety](EXPORT_DESTINATION_SAFETY.md) and
[queue ownership](EXPORT_QUEUE_OWNERSHIP.md) expose failure-path risks.

Validate codec, profile, pixel format, depth, range and matrix as one
configuration. Carry the requested values through the encoder and verify
output tags and samples. Retain queued jobs until acceptance. Use attempt-owned
temporary outputs and promote only successful artifacts with their actual
container identity.

**Gate** — Decode and inspect files independently for format, timestamps,
color, alpha and PCM. Test failed and canceled exports against existing
destinations and sequences. Preserve prior files and retryable jobs.

### 6. P1 — Bound resources and optimize measured work

**Owner** — OAMR governor and allocation owners. [Admission analysis](RESOURCE_ADMISSION_CALLERS.md)
demonstrates unreserved concurrent admission. [Overlap measurements](RESOURCE_OVERLAP_MEASUREMENTS.md)
and [performance evidence](PERFORMANCE_EVIDENCE.md) describe tested host
conditions and remaining limits.

Extend existing reservations to overlapping owners and release them on all
exits. Keep global reclamation off protected paths. Measure actual copies,
readbacks, decoder duplication and queue depth before consolidating work.
Retain justified CPU fallbacks and independent cursors for conflicting times.

**Gate** — Measure p50/p95/p99 latency, missed deadlines, process-tree memory,
GPU residency and cancellation with playback, export, waveform and masks
overlapping. Compare identical inputs and quality settings before and after.

## Mandatory stage-by-stage verification

For every correction, follow [the verification rule](STAGE_OUTPUT_VERIFICATION.md).
Capture the input and expected result, producer output, transport, consumer,
composition or presentation, and final output. Match source identity, time,
geometry, color or sample interpretation and backend. Record transformations,
copies, timing, errors and tolerance. Identify the last correct and first
incorrect boundary before assigning a cause. Mark missing captures unverified.
The [stage register](stage-register.json) holds fixture-specific evidence.
TXT-060 remains the reference example of downstream degradation. Preserve the
existing caption and text work.

## High-risk controls and remaining coverage

The existing [control register](CONTROL_EVIDENCE_REGISTER.md) contains 2,164
JSX attributes, including conditional callbacks and component plumbing.
Only 38 have test-adapter interaction evidence. These counts do not measure
distinct visible controls. [Control qualification gaps](CONTROL_QUALIFICATION_GAPS.jsonl)
lists each indexed attribute, its evidence and remaining boundaries.
[Keyboard and handlerless inventories](PANEL_QUALIFICATION.md) cover additional
routes. The applied-effects interaction run was stopped before execution.

| High-risk path | Existing evidence | Outstanding gate |
| --- | --- | --- |
| Save, relink, project switch, Audio Lab Apply | [Save](SAVE_SWITCH_OWNERSHIP.md), [relink](MEDIA_RELINK_RECOVERY.md), [Apply](AUDIO_LAB_REPOINT_FINDING.md) | Real desktop completion and reopen under switch or rejection |
| Split, trim, speed, keyframes, transitions | [Toolbar](TOOLBAR_SPLIT_ID_FINDING.md), [inspector](INSPECTOR_GEOMETRY_TIME.md), [keyframes](KEYFRAME_PANEL_EVIDENCE.md), [drag](TIMELINE_DRAG_TRANSITION_FINDING.md) | Remaining controls, keyboard focus, cancellation and actual displayed frame |
| Source Monitor insert, overwrite and marks | [Source edit](SOURCE_EDIT_FINDING.md), [overwrite](EQUAL_COUNT_BATCH_FINDING.md), [clock](SOURCE_RANGE_CLOCK_FINDING.md) | Physical preview and device output through switching |
| Export settings, queue, destination | [Settings](EXPORT_CONTROL_FINDING.md), [queue](EXPORT_QUEUE_OWNERSHIP.md), [destination](EXPORT_DESTINATION_SAFETY.md) | Packaged job submission, cancellation and artifact promotion |
| Effects, masks and scopes | [Adjustment reload](ADJUSTMENT_RELOAD_FINDING.md), [mask timing](MASK_SELECTION_TIME_FINDING.md), [scope](SCOPE_PANEL_PRESENTATION.md) | Applied-effects reorder, bypass and reset, neural tracking, physical scope presentation |
| Timeline track audio and history | [Track controls](TRACK_HEADER_CONTROLS.md) | Device output and recovery after actual desktop IPC failure |

Other panel controls, dynamic menus, shortcuts, disabled states, layout and
accessibility remain explicitly unverified wherever the register lacks evidence.
Production WebView presentation, physical audio loopback, hardware decoder
selection and packaged clean-machine startup remain release gates. Prioritize
these gates by risk before expanding low-value variations.

## Retain, correct and retire

Retain native project authority, shared evaluation, wgpu, the working decoder
and encoder integrations, bounded audio rings and independent conflicting
cursors. Correct the contracts above incrementally. Consolidate duplicate work
only after measuring it. Retire gated VCS, alternate export and legacy routes
only after tracing actual callers and packaging. Keep a verified fallback until
the replacement passes equivalent stage checks.
