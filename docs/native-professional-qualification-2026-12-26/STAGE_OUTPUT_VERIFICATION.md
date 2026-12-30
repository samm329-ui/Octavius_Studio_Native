# Mandatory stage-by-stage output verification

The [streaming delivery trace](DEPTH_DELIVERY_FINDING.md) separates working
precision, reconstructed encoder input, encoded samples and range metadata.
The [matched edit probe](EDIT_FORMAT_PARITY.md) checks equal spatial inputs
through the same operations, including a mixed-depth dissolve.

The [cross-dissolve investigation](CPU_DISSOLVE_COMPOSITION.md) compares native CPU composition, an isolated GPU shader and decoded export. The export intermediate boundaries remain unobserved.

## Engineering rule

Never diagnose a subsystem from its final appearance alone. Trace the same input through successive boundaries, establish where output is correct, identify the first demonstrated incorrect boundary and correct the demonstrated cause. If a boundary cannot be observed, record the gap and leave the root cause unverified. This rule applies to every finding and to proposed changes in [the remediation sequence](SEQUENCE.md).

## Required evidence

1. Record the input identity, parameters, expected result and independent reference.
2. Capture the producer output before transport or conversion.
3. Capture the intermediate representation and compare it with the producer.
4. Capture the consumer result and compare it with the expected operation.
5. Capture composition or presentation, including scaling, blending and synchronization.
6. Verify the final displayed, played or exported output on the applicable sink.

At each boundary record the input and output identities, project and request generation, timestamp or frame/sample position, dimensions, pixel or sample format, color space and range, transformations, backend, copy/readback bytes, errors, dropped work and timing. Record the expected result, tolerance, observed difference and evidence location. Mark inapplicable fields explicitly. Hash exact representations where appropriate. Compare decoded values with a declared tolerance when a conversion or lossy encoding changes bytes.

The [stage register](stage-register.json) records these fields for the first traced fixtures. Run `python docs/native-professional-qualification-2026-12-26/validate-stage-register.py` from the repository root to check record structure. The validator checks record consistency. It does not verify captures or certify a pipeline. Extend the register for each investigation and keep unknown fields visible.

Register output identities are logical capture labels. Use the linked evidence for actual hashes and fixture parameters. An unknown identity marks a missing capture and breaks the observed chain.

Match source, timeline time, crop, scale, device pixel ratio, color transform, alpha convention, sample rate, channel layout and clock origin before comparing. Record intentional differences. An unmatched comparison cannot identify a faulty stage. A passing producer check cannot certify a downstream consumer.

## Pipeline coverage

The sequences below define the boundaries to capture in order. Existing evidence is linked where available. Missing captures remain unverified.

| Pipeline | Boundary sequence | Current evidence |
| --- | --- | --- |
| Text and captions | Text and font identity → shaped glyphs and native bitmap → RGBA transfer and texture upload → composition and canvas geometry → displayed pixels and decoded export | [TXT-060](../text-subtitle-workstream/TXT-060_PROGRAM_MONITOR_QUALITY.md) isolates the old backing-store downscale. The native frame was crisp. Offline scaling reproduced 32.38 dB PSNR and 65.66% edge-energy loss. Post-fix screen capture and fresh export comparison remain unverified. Preserve protected text work. |
| Video and Program Monitor | Source stream and target time → decoded frame and source PTS → frame stream and generation → GPU upload or native surface → scaled presentation → displayed frame | [Preview wire](PREVIEW_WIRE_BOUNDARIES.md) checks the current native header writer and canvas parser offline. [Render contracts](RENDER_AND_COLOR_CONTRACTS.md) identify routes. [Time grids](TIME_GRID_EVIDENCE.md) cover utility arithmetic. Live presented-frame timing and matched pixel captures remain unverified. |
| Source Monitor | Asset and session generation → decoded frame and PCM → transport and installed session → seek/play clock → monitor and device output | [Session ownership](SOURCE_MONITOR_OWNERSHIP.md) and [paused clock](SOURCE_RANGE_CLOCK_FINDING.md) reproduce stale-close and status divergence through mock IPC. Device and visible-frame captures remain unverified. |
| Audio | Source stream and sample position → decoded PCM → resampling and automation → mix and ring → device clock and loopback | [PCM split](AUDIO_SPLIT_BOUNDARY.md) matches unfaded samples. [Copied fades](AUDIO_FADE_SPLIT.md) diverge at clip-local fade application. [AAC priming](AUDIO_DECODER_PRIMING.md) diverges at decoded PCM. Physical device output remains unverified. |
| Effects, color and transitions | Frozen clip and parameters → evaluated values → shader or CPU inputs → composited pixels → presentation and decoded export | [Render contracts](RENDER_AND_COLOR_CONTRACTS.md) establish routing only. Capture identical time, color interpretation and precision on each path. |
| Timeline edits | Gesture and project generation → command and receipt → native mutation and revision → evaluation → UI projection and persistence | [Batch ownership](NATIVE_BATCH_REPRO.md), [keyframe reconciliation](KEYFRAME_RECONCILIATION_FINDING.md) and [source replay](SOURCE_EDIT_FINDING.md) isolate mutation or reconciliation boundaries. Desktop receipts and reopen remain unverified. |
| Retiming and splits | Authored keys and trim → integrated source time → child trim and key partitions → evaluation → preview and export | [Time remap](TIME_REMAP_FINDING.md), [keyed split](KEYED_SPLIT_FINDING.md) and [animated split](ANIMATED_SPLIT_FINDING.md) demonstrate incorrect intermediate results. |
| Waveforms | Source PCM → channel bucket extrema and energy → source-grid cache and IPC → display-time mapping → painted columns | [Sample evidence](WAVEFORM_SAMPLE_EVIDENCE.md) checks PCM-to-buckets. [Retime mapping](WAVEFORM_RETIME_MAPPING.md) demonstrates uniform placement under a speed ramp. Actual canvas presentation and cache invalidation remain unverified. |
| Masks and tracking | Input frame and model version → inference matte → versioned stored matte → compositor lookup and blending → displayed and exported edges | [Selection time](MASK_SELECTION_TIME_FINDING.md) captures distinct decoded frames for timeline and source coordinates. [Fallback tracking](MASK_FALLBACK_FINDING.md) tests temporal behavior. Neural quality and final presentation remain unverified. |
| Export | Frozen snapshot and requested rate/window → evaluated frame → render pixels → encoder input → muxed file → decoded output | [Export exploration](EXPORT_PIPELINE_EXPLORATION.md) checks decoded timestamps, audio and marked-window placement using debug artifacts. Intermediate pixel captures and release-build parity remain unverified. |
| Ingestion and project media | File identity → probe and stream selection → asset registration → thumbnail or decode → saved project and relink | [Workflow traces](WORKFLOW_TRACES.md) identify import ownership. Capture identity before and after replacement, cancellation and reopen. |
| Persistence and history | Project generation and revision → serialized bytes → file write → completion ownership → reopen and undo/redo | [Save ownership](SAVE_SWITCH_OWNERSHIP.md) identifies the stale completion boundary in source. Disposable-file runtime verification remains open. |
| IPC and panels | User action → local draft → serialized command → native receipt → reconciled projection → evaluated and reopened value | [IPC review](IPC_AND_RECONCILIATION.md) and [control traces](PANEL_CONTROL_TRACES.md) cover representative paths. Every enabled control still needs a receipt and presentation check. |
| OAMR and diagnostics | Work request → admission/reservation → allocation and execution → cancellation/release → observed process and GPU resources | [Admission review](RESOURCE_ADMISSION_CALLERS.md) demonstrates unreserved concurrent admission. Measure actual resource peaks and diagnostic overhead separately. |
| Desktop and release | Shell launch → WebView and native readiness → window/presenter binding → interaction → installed artifacts and clean-machine startup | [Performance evidence](PERFORMANCE_EVIDENCE.md) records the current desktop qualification boundary. Packaged and physical-device checks remain open. |

## Applying the rule to TXT-060

The native text frame was observed crisp at 1280×720. The historical offline reproduction reduced it to a 640×360 backing store and enlarged it to 1280×720. The first demonstrated loss was the backing-store reduction. The source trace identifies untransformed layout dimensions and blit geometry in the monitor path. The historical report did not capture a post-fix UI screen or fresh export. Its focused tests support geometry behavior, with final presentation still unverified. No typography rewrite is justified by that evidence.

The new [read-only boundary comparison](verify-text-boundaries.py) checks the existing captures. The producer and stored native-texture reference have zero pixel MSE. The stored backing matches the expected Lanczos reduction exactly. The stored presentation matches the expected bilinear enlargement exactly. The final 1280×720 image has MSE 37.5885373 and PSNR 32.3802493 dB against the producer. The texture reference and presentation are offline artifacts. These checks do not measure a live GPU upload, browser compositor or monitor.

## Required finding record

For every correction proposal include the last verified good boundary, first verified bad boundary, matched fixture, expected and observed values, source owner, backend and evidence links. Separate confirmed observations from hypotheses. When the first bad boundary is unknown, request the missing capture in the qualification specification and withhold a root-cause verdict. Retest downstream output after any eventual correction.

## Boundary findings register

| Finding | Last established good boundary | First demonstrated divergence | Unobserved downstream |
| --- | --- | --- | --- |
| [Footage precision](FOOTAGE_PRECISION_QUALIFICATION.md) | Generated RGB16 PNG and isolated FP16 working ramp | Image open reduces the PNG to RGBA8. The SDR compatibility conversion quantizes and clips FP16 values. | Complete high-precision delivery, physical display and camera RAW |
| [4K export detail](HIGH_RESOLUTION_EXPORT_FINDING.md) | Matched 3840×2160 source | Default streaming decoder returns 1920×1080; explicit full decode restores detail in the export | Actual in-pipeline pixel captures and display |
| TXT-060 | Native 1280×720 frame, observed crisp in the historical evidence | Offline reproduction of 640×360 backing followed by CSS enlargement, 32.38 dB PSNR | Post-fix live presentation and matching fresh export |
| [Nonlinear speed](TIME_REMAP_FINDING.md) | Authored keys and independent integral reference | Integrator returns 250 ms at the midpoint where the reference is approximately 85.625 ms | Full preview and export frame selection for the same fixture |
| [Keyed split](KEYED_SPLIT_FINDING.md) | Original speed track and integrated source boundary reference | Reducer creates incorrect child trim windows | Presented and exported frames |
| [Animated split](ANIMATED_SPLIT_FINDING.md) | Original opacity samples 0.25 and 0.75 | Reducer partition plus sampler yields 0 and 1 | Composited pixels |
| [Audio fade split](AUDIO_FADE_SPLIT.md) | Unfaded PCM split matches the whole output | Copied fades are applied to each child window, producing a boundary difference up to 0.73244423 | Device playback; actual reducer-to-mixer integration |
| [Waveform retime](WAVEFORM_RETIME_MAPPING.md) | Source impulse at 250 ms and linear-ramp source-time reference | Uniform source-to-column mapping places it at 250 ms instead of 500 ms | Mounted canvas and physical playback |
| [Reverse overwrite](REVERSE_OVERWRITE_FINDING.md) | Original reversed source window | Planner produces incorrect survivor trim ranges | Presented frames and persisted reopen |
| [Batch ownership](NATIVE_BATCH_REPRO.md) | Independent gesture checkpoints before overlap | Out-of-order legacy cancellation/end restores the wrong ownership state | Every live caller and displayed projection |
| [Keyframe rejection](KEYFRAME_RECONCILIATION_FINDING.md) | Optimistic local track and controlled native outcomes | Guarded rollback can retain an earlier rejected key | Real IPC ordering and reopened state |
| [Source replay](SOURCE_EDIT_FINDING.md) | Queued source edit and project switch | Local completion can treat an unsent command as successful | Native receipt and displayed result under real IPC |
| [Source session](SOURCE_MONITOR_OWNERSHIP.md) | Session identity at open | Stale asynchronous install or close can misassign audio ownership | Device output and live presentation |
| [Save completion](SAVE_SWITCH_OWNERSHIP.md) | Snapshot taken for the original project | Completion can update the replacement project's live path | Disposable-file runtime reproduction |
| [Export queue](EXPORT_QUEUE_OWNERSHIP.md) | Locally queued settings | Entry is removed before native acceptance | Desktop retry and persisted queue behavior |
| [Resource admission](RESOURCE_ADMISSION_CALLERS.md) | Per-request advisory checks | Concurrent admissions can exceed the shared budget without reservations | Measured process and GPU peak under mixed work |
| [Export exploration](EXPORT_PIPELINE_EXPLORATION.md) | Frozen synthetic input and rational rate | No timestamp divergence in tested outputs; marked-window pixels match the expected source interval more closely | Intermediate render/encoder pixels, physical display and release-build parity |

Source interleavings and constructed child snapshots have the evidence limits stated in their individual reports. A source-level first divergence does not establish that every deployed workflow reaches it. No row certifies unobserved downstream stages.

## Capture locations and comparison controls

| Owner | Capture points | Comparison control |
| --- | --- | --- |
| Native render and preview | `preview_loop/render.rs` at evaluation/readback completion, `frame_stream.rs::send_rgba_inner` before channel send, `webgpu-preview-canvas.tsx` at parse/upload/draw | Join context, generation, revision, sequence, frame index and timestamp. Compare the same RGBA bytes before scaling. Record backing and transformed CSS dimensions, DPR and output color interpretation separately. |
| GPU | `gpu/src/executor/core.rs::execute_to_texture`, `readback_output_rgba8`, `readback_output_working` | Record working texture format, backend, readback size and conversion. Compare equivalent precision and alpha conventions. GPU execution and presentation are separate observations. |
| Audio | `audio_session.rs::prepare_audio_window`, `render_clip`, `mix_block_clip`, `cpal_impl::write_samples` | Join source frame, output sample index, channel layout, rate and device clock epoch. Capture prepared and mixed PCM outside the real-time callback. Measure physical loopback separately. |
| Mask intelligence | `commands/mask_intel.rs::octavius_mask_segment_frame`, `octavius_mask_track_sequence`, versioned matte provider and compositor | Match source frame, model, matte revision and transform. Compare matte values before blending, then compare composited edges. Record cancellation and supersession. |
| Export | `runtime/src/pipeline.rs` at frame evaluation, canonical frame conversion and mux write, `runtime/src/validate.rs::validate_export_output` | Match frozen snapshot, rational rate, range, format and color tags. Capture pixels before encoding and decode the final file with a separate probe. Apply declared lossy tolerances. |
| OAMR | `resource_governor.rs::run` and `reclaim`, `resource_pressure.rs` admission and reservation owners | Match request and reservation IDs, estimated and observed bytes, release events and process-tree/GPU peaks. Separate rejected work from completed work. |

These locations identify where to collect evidence. The source inspection does not establish that every required capture is currently emitted. Keep heavy capture and copying off real-time callbacks and measure instrumentation overhead.

The [isolated transition panel test](PANEL_RUNTIME_EVIDENCE.md) captures
mounted input, command, native evaluation and reopened state. Its test
adapter bypasses production IPC. Evaluated opacity and rendered DOM evidence
do not establish composed pixels or physical presentation.

The [held canonical frame trace](HELD_CANONICAL_FRAME_FINDING.md) compares
identical source requests against a fresh provider. It demonstrates a
different returned frame before the later timeout.

The [live memo trace](LIVE_FRAME_MEMO_IDENTITY.md) compares requested and
returned PTS with independently decoded pixels. The [fast preview
trace](FAST_PREVIEW_FRAME_AGE.md) records the actual PTS before publication.
The [matched composition probe](PREVIEW_COMPOSITION_PARITY.md) separately
compares CPU and GPU output with blocking acquisition.

The [live memo trace](LIVE_FRAME_MEMO_IDENTITY.md) compares requested and
returned PTS and independently decoded pixels. The [matched preview
composition probe](PREVIEW_COMPOSITION_PARITY.md) compares CPU and GPU output
for the same four frames with blocking acquisition.
# Timeline drag evidence

The [drag transition trace](TIMELINE_DRAG_TRANSITION_FINDING.md) records the
first observed stale pairing in the local preview, its native commit and
reopened scene evaluation. The physical image remains unverified.

