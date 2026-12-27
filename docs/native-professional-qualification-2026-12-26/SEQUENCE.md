# Implementation and qualification sequence

Include [Source Monitor shortcut ownership](SOURCE_SHORTCUT_OWNERSHIP.md) in
the surface input arbitration gate.

Include [streaming delivery precision and range](DEPTH_DELIVERY_FINDING.md)
in the render-to-encoder contract. Preserve the requested range in the
canonical configuration and verify sample values with decoded metadata.

Include the [drag transition finding](TIMELINE_DRAG_TRANSITION_FINDING.md)
in edit ownership qualification. Revalidate transition pairs within the
existing edit transaction and verify scene output and history before release.

Include the [marker release finding](TIMELINE_MARKER_DRAG_FINDING.md) in
gesture ownership tests. Flush the final pointer position and verify one
undoable native edit per gesture.

The [export destination safety findings](EXPORT_DESTINATION_SAFETY.md) require
typed artifact identity and attempt-owned sequence cleanup. Gate desktop save
and reopen for each selected container after the native export contract is
qualified.

Include [alpha semantics](ALPHA_COMPOSITION_FINDING.md) in the canonical
frame contract and verify them through both working profiles and delivery.

This is a proposed specification. No application changes are included. Work within the existing owners and preserve the current working tree, particularly caption and text changes. Each step has a separate acceptance gate. Retain the prior route until equivalence is established.

Every gate must follow [stage-by-stage output verification](STAGE_OUTPUT_VERIFICATION.md). Record the last correct and first incorrect boundary before assigning a root cause or proposing a subsystem rewrite.

For mask selection, resolve timeline coordinates through the evaluated
source-time mapping and verify the decoded frame identity before inference.
The [selection time probe](MASK_SELECTION_TIME_FINDING.md) demonstrates a
trimmed-clip mismatch. Gate asynchronous results against their originating
clip, project, frame and prompt generation.

## 0. Establish a reproducible baseline

Owner: release qualification and diagnostics. Record HEAD, dirty file hashes, build features, driver, device, OS, media hashes, project and profile. Capture the actual selected decoder, render backend, precision, fallback reason, audio device and clock. Use existing MDS and profiling facilities. Reuse successful tests whose inputs and code remain unchanged.

Run a disposable fixture set covering fractional rates, VFR, nonzero stream starts, 44.1/48 kHz, stereo-only impulses, alpha, limited/full range, long GOP, missing files and overlapping instances. Keep an independent reference for time and expected samples. Record failures and unavailable devices without converting them to passes.

## 1. Close edit ownership

Owner: Store and dispatch facade. Enumerate callers of begin/end/cancel batch in Rust, shell and TypeScript. Identify truly nested calls and independently overlapping gestures. Route independent gestures through existing fenced batch receipts with transaction and project generation identity. Reject or serialize conflicting ownership at the boundary. Preserve undo semantics and do not create a second authoritative store.

Acceptance: interleave two controls, cancel each in both orders, fail one native dispatch, switch projects during commit, then undo and redo. Native project, UI projection and persisted reopen must agree. Include linked clips, keyframes and mixed batches. Roll back the caller migration if receipt semantics cannot represent a case.

Include Source Monitor session ownership in this gate. Fence asynchronous video and audio installation and stale close requests against the same session generation. See [Source Monitor ownership](SOURCE_MONITOR_OWNERSHIP.md).

Preserve the paused source position independently of device clock availability. The [range clock reproduction](SOURCE_RANGE_CLOCK_FINDING.md) shows status polling resetting a successful step to zero. Verify repeated steps, marks and inserted windows before accepting the session contract.

Correct the history shortcut's clip identity check before migrating overwrite to fenced transactions. The [equal-count batch reproduction](EQUAL_COUNT_BATCH_FINDING.md) fails during local batch finalization when one clip replaces another. Verify replacement, undo, redo and native reconciliation together.

Unify split identities across optimistic and native state. The [toolbar reproduction](TOOLBAR_SPLIT_ID_FINDING.md) shows an immediate delete using local IDs and receiving a native no-op. Verify follow-up edits while receipts are delayed.

Make inspector position edits atomic across their stored representations or retire the legacy field after tracing its consumers. The [inspector failure injection](INSPECTOR_TRANSFORM_EVIDENCE.md) leaves a partial commit after reconciliation.

Gate media-bin preview readiness on the native commit result. The [Project panel failure injection](PROJECT_PANEL_ADD_FINDING.md) emits readiness for a clip absent from the native project.

Fence save completion against project replacement before updating the live path or recovery state. The [save ownership review](SAVE_SWITCH_OWNERSHIP.md) describes the data-loss interleaving and disposable-file test.

Include media relinking in the ownership gate. The [relink reproduction](MEDIA_RELINK_RECOVERY.md) shows a rejected retry can leave clips on the old path, and path matching can change a different asset's clip. Fence the row, asset and clip updates together.

Use ordered source windows for overwrite survivors and the authoritative source-time mapping for retimed clips. See the executed [reverse overwrite counterexample](REVERSE_OVERWRITE_FINDING.md).

Preserve the integrated source boundary and speed curve on both split pieces. See the [native keyed split reproduction](KEYED_SPLIT_FINDING.md).

Preserve all animated property curves across edits as well. The [native opacity split reproduction](ANIMATED_SPLIT_FINDING.md) shows interior samples changing from 0.25/0.75 to 0/1.

Specify fade ownership for split children. The [audio fade measurement](AUDIO_FADE_SPLIT.md) shows a large boundary difference with copied fades. Test splits inside an existing fade, repeated splits and undo before accepting the correction.

## 2. Qualify temporal and rendering contracts

Correct the [Audio Lab source repoint](AUDIO_LAB_REPOINT_FINDING.md) as an
atomic asset and source-coordinate update. Verify trimmed and zero-start clips,
reapplication, undo, reopen, playback and export.
Bind pending bakes to their originating project epoch and source window.
Verify the [project-switch race](AUDIO_LAB_REPOINT_FINDING.md#project-switch-during-a-bake)
before allowing a late result to mutate any project.

Qualify the [VFR import flag](VFR_IMPORT_FINDING.md) against actual frame
timestamps. Preserve timing provenance and test downstream seek and export
with matching variable-interval fixtures.
The [VFR export trace](VFR_EXPORT_FINDING.md) places the first demonstrated
identity error at the streaming producer in both rendering profiles.

Define a continuous stereo pan law for the live and static mixer paths.
The [pan test](AUDIO_PAN_LAW.md) measures a roughly 3 dB channel drop just
off center. Verify crossings and automation against export before release.

Preserve source stream format metadata at import. The
[import trace](IMPORT_FORMAT_METADATA.md) shows that the stored probe drops
pixel layout, profile and color matrix. Keep source, decoded and proxy formats
distinct. Verify metadata and source identity after reopen and relink before
using the record to choose a working format.

Correct the [adjustment reload contract](ADJUSTMENT_RELOAD_FINDING.md).
Resolve supported effect aliases consistently before UI quarantine and verify
native enablement through reopen and a subsequent unrelated edit.
Give the [speed and duration edit](INSPECTOR_GEOMETRY_TIME.md) a single
native transaction and test rejection and reopened source-time mapping.

Prioritize the [high-depth preview finding](HIGH_DEPTH_LIVE_PREVIEW.md).
Include the [cold-seek and frame-identity findings](HIGH_DEPTH_EDIT_PARITY.md).
Qualify seeks with and without audio streams. Check the selected canonical
PTS against the requested source interval before composing an exact still.
Require typed frame admission, explicit unsupported results and matched
RGBA8/FP16 output checks. Qualify decoder selection and teardown on the
affected host before changing hardware policy.

Include [mask fallback tracking](MASK_FALLBACK_FINDING.md). Report the
actual backend and reject or explicitly label held mattes when temporal
inference is unavailable. Test a moving subject, cancellation and the
persisted matte sequence with and without checkpoints.

Include the [export settings findings](EXPORT_CONTROL_FINDING.md) in the
delivery contract. Validate codec/profile/level and PCM depth against the
selected container and encoder. Test the emitted arguments and decoded
samples with 16-, 24- and 32-bit requests, including unsupported cases.

Include [cross-dissolve composition](CPU_DISSOLVE_COMPOSITION.md) in the paired-render contract gate. The evaluated weights match the requested time, while CPU layers and the reconstructed GPU export graph attenuate the outgoing image twice. Preserve the pairing through graph construction. Compare the paired result against linear-light reference pixels before migrating any backend.

Qualify repeated source-time requests in the canonical decoder before
accepting high-bit-depth transition exports. The
[held-frame trace](HELD_CANONICAL_FRAME_FINDING.md) shows a changed response
and then a timeout for identical requests. Test held, seeked and sequential
frames against fresh-provider references with bounded cache ownership.

First correct the export provider's inherited preview resolution cap. The
[4K export finding](HIGH_RESOLUTION_EXPORT_FINDING.md) isolates the decoder
geometry and measures a matched full-resolution override. Establish explicit
export decode geometry and memory admission before qualifying 4K output.

In the same gate, qualify codec profiles, pixel layouts, color and alpha
through the existing decode, render and export owners. The
[footage precision report](FOOTAGE_PRECISION_QUALIFICATION.md) identifies
still-image precision loss, RGB source classification failure and the RGBA8
delivery boundary. Establish explicit supported combinations and reject
unsupported requests. Add independent decoded-output checks for each
qualified combination, including mixed-format timelines.
The same report reproduces a ProRes RAW request producing ProRes 4444.
Reject unsupported output profiles and validate codec identity before
promoting the destination.
The output profile sweep also found ProRes 422 and HQ profile mismatches.
Correct the mapping and qualify DNxHD rate and bitrate selection with
independent ffprobe checks.

Include the [export control finding](EXPORT_CONTROL_FINDING.md) in the
configuration gate. Make custom dimensions reachable and validate
codec-dependent profile, level, pixel format and bit depth as a combination.
Check encoder arguments and decoded output after switching codecs.

Owner: timebase, evaluation and renderer. Trace rational rate from project through export, bake and mux. Define half-open ranges and rounding at each conversion. Treat numeric revision as an immutable snapshot identity. Compare indexed and full evaluation after move, trim, split, retime, transition, routing and undo. Use conservative rebuild whenever dependencies are uncertain.

Acceptance: frame 24,000 at 24000/1001 lands at 1001 seconds, and output timestamps match the selected rate. Compare preview and decoded export for identical frozen input, including effects, transforms, masks, text, alpha and color metadata. Specify tolerances by format and precision. Preserve protected text work and report failures to its owner. Check queued jobs after live edits and project switches.

Correct partial-segment speed integration against an independent integral and test split invariance. See [time-remap finding](TIME_REMAP_FINDING.md). Extend release fixture validation to packet timestamps and output color metadata as described in [export validation](EXPORT_VALIDATION_GAPS.md).

Correct the [vectorscope sampling omission](SCOPE_SAMPLING_FINDING.md) with bounded full-frame coverage. Verify colored bands and periodic patterns before using the scope as a color reference.

## 3. Qualify physical playback

Owner: audio session and transport. Measure actual output loopback against presented video, including device latency and clock epochs. Exercise cold seek, continuous play, pause/resume, rapid seek, edits during play, device change and simultaneous waveform analysis. Distinguish preparation wait from callback underrun and presentation delay. Capture worker diagnostics outside the callback.

Trace the [AAC priming discrepancy](AUDIO_DECODER_PRIMING.md) through packet
metadata, decoding and range filtering before changing source offsets. Qualify
the full and seeked paths against the same independent reference.

Acceptance: record drift and underruns over sustained playback on supported devices, with explicit product latency and drift budgets agreed before pass/fail. Compare PCM split boundaries without excluding the boundary region. Test AAC fallback against continuous decode. Preserve readiness gating until an alternative passes the same tests.

Reuse the [unfaded PCM boundary measurement](AUDIO_SPLIT_BOUNDARY.md) and [waveform sample qualification](WAVEFORM_SAMPLE_EVIDENCE.md) while their inputs and artifacts remain unchanged. Extend coverage to compressed seeks, waveform cache identity and timeline drawing.

After the time mapping contract is corrected, use it to position waveform buckets for speed ramps. See [waveform retime mapping](WAVEFORM_RETIME_MAPPING.md).

## 4. Coordinate resource admission

Owner: OAMR policy and each allocation owner. Inventory request_memory_admission and existing reservation callers. Use the existing atomic reservation mechanisms where work can overlap, release on all exits, and account for estimated versus observed use. Reserve protected resources ahead of time. Move global reclamation off protected paths. Keep independent owner-local bounds and separate process-tree and GPU measurements.

Acceptance: concurrent admission cannot oversubscribe the reservation budget; pressure transitions do not block the callback; cancellation releases reservations. Test interactive playback with export, waveform, masks and browser work on the same machine. Retain explicitly justified essential exceptions with telemetry and bounded scope.

## 5. Reduce measured work

First correct the [live frame memo identity](LIVE_FRAME_MEMO_IDENTITY.md)
boundary. Keep late live fallback distinct from exact-request cache entries,
and verify blocking reads after delayed live requests with loop retention.
Qualify the [fast preview freshness contract](FAST_PREVIEW_FRAME_AGE.md)
alongside the cache correction.

Owner: preview, evaluation and media providers. Capture comparable cold/warm traces before changing anything. Rank by p95 input-to-present and deadline misses. Investigate decoder duplication, readback/upload, IPC, history refresh and project clone cost. Where measurements justify it, coalesce history refresh, reuse compatible source data, and extend dependency-aware invalidation. Keep independent cursors for conflicting source times and retain CPU paths needed for correct output.

Acceptance: same fixture, hardware, quality and settings before and after. Report stage timings, bytes, queue depth, p50/p95/p99 and process-tree memory. Compare pixels and state against the reference path. Retain a switch to the prior route until parity and pressure tests pass.

## 6. Complete desktop and release qualification

Owner: desktop QA and packaging. Exercise each enabled panel control from interaction through native mutation, preview and persistence. Check disabled controls, keyboard focus, IME, DPI, window resize, restart and project switching. Run device loss and recovery, missing media, storage exhaustion, canceled export and failed mux tests on disposable files. Validate installer contents and clean-machine startup.

Acceptance: record pass, fail or unverified for every supported workflow and hardware profile. Validate output at 1080p and 4K, fractional rates and representative codecs. Verify final output is promoted only after success and prior files survive failures. Gate release on explicit evidence, not on test-file presence.

## Retain, correct and retire

Include failed queue submission and retry in release qualification. Preserve queued settings until the native job is accepted and define the project identity policy. See [export queue ownership](EXPORT_QUEUE_OWNERSHIP.md).

- Retain Rust project ownership, native source sessions, shared evaluation, wgpu and explicit CPU compositor routes, independent cursor slots and bounded audio rings.
- Correct independently owned transactions and unreserved resource admission. Qualify parity, timing and physical output before optimizing.
- Consolidate only demonstrated redundant work. Preserve compatibility adapters until call sites and output parity are known.
- Retire gated VCS, alternate export, browser and diagnostic paths only after an actual caller and packaging inventory. VCS_ENABLED is false in the current shell. The historical Zstd/gzip codec concern must be rechecked before any VCS activation.

The [track audio probe](TRACK_HEADER_CONTROLS.md#audio-output-controls)
demonstrates that Disable track audio changes hidden state without
silencing the offline mix. Include the control-to-PCM contract in the
audio and timeline correction gates.

The [history reconciliation probe](TRACK_HEADER_CONTROLS.md#ui-history-reconciliation)
demonstrates local state divergence after an injected post-undo reread
failure. Gate recovery on a fresh project read and current project identity.
