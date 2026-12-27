# Implementation log

## SAVE-001 — initial lifecycle publication guard

IN_PROGRESS. Recorded the pre-existing tree and local backup. Modified state/core.rs, commands/project.rs, commands/vcs.rs and commands/dispatch.rs in the desktop shell. Added a lifecycle gate for replacement and VCS publication, ordered file saves and fenced queued writes and completion by native epoch and revision. Added focused unit tests. The desktop compile-only check passed with the documented browser verification bypass. Runtime and broader lifecycle interleavings remain open. See TEST_EVIDENCE.md.

## SAVE-001 — recovery and dialog ownership

IN_PROGRESS. Invalidate outstanding dialog tokens on replacement, reject dialogs that outlive their originating epoch, detach prior recovery sessions without deleting their files, and clear the inherited save path on hydrate. Serialize recovery snapshot publication with lifecycle changes. Added a same-ID hydrate token test. The first three Save unit tests passed before the final recovery changes and passed again afterward. The replacement test is running.

## BATCH-001 / F1 — receipt boundary

IMPLEMENTED. Integrated the request-bound batch receipt lookup, native router callback handling, owned facade and local staged batch support from the reviewed proposal. Added a Rust receipt identity test and six TypeScript router cases. No Auto Cut or linked-trim callers are migrated yet. TypeScript type checking and the six router tests passed. Native receipt test is pending.

## BATCH-001 / B6 — browser import rollback

TARGETED_TESTS_PASS. Corrected nested rollback in the browser acquisition path and moved hashing outside the Store lock with a fence. Added a nested rollback regression. Desktop library test passed. Full clipping and asynchronous acquisition qualification remain open.

## TIME-001 — partial speed integration

TARGETED_TESTS_PASS. Corrected partial nonlinear speed integration in Rust and TypeScript using the full authored segment as the interpolation domain. Independent reference values and focused tests passed. Full decoder and output parity remain open.

## TIME-002 — reverse overwrite

TARGETED_TESTS_PASS. Both overwrite planners now construct ordered source windows using the static timeRemap and playbackRate contract. Partial overwrites of animated speed are rejected until curve rebasing is implemented. Added reverse double-speed and rejection coverage. Five native overwrite tests and thirteen TypeScript tests passed. TypeScript checking passed.

## EXPORT-001 — PCM depth

TARGETED_TESTS_PASS. Carry explicit PCM depth through canonical configuration and muxer encoder selection, rejecting unsupported depths. The muxer argument test passed for 16, 24 and 32 bits. Actual decoded sample parity remains unverified.

## EXPORT-002 — sequence staging

TARGETED_TESTS_PASS. Runtime sequence rendering now uses an attempt-owned temporary directory. Validate the count before publishing with no-clobber hard links. Existing files are preserved on collision. A filesystem failure during publication can leave newly created frames and is reported with the count. The focused publication test passed. Atomic whole-sequence publication remains open.

## FRAME-001 — export decode geometry

TARGETED_TESTS_PASS. Set export-owned providers to the source dimensions before the lazy decode starts. A 2048×64 FFV1 fixture decoded at source geometry through the production provider map. The preview configuration remains independent. Full 4K output and memory admission remain unverified.

## FRAME-002 — high-depth preview

TARGETED_TESTS_PASS. The fast preview route now uses the nonblocking canonical peek for declared high-depth frames and explicitly converts to SDR RGBA8. A typed RGBA16 fixture passed. Device presentation and performance remain unverified.

## FRAME-003 — high-depth stills

TARGETED_TESTS_PASS. Retain 16-bit integer and 32-bit float samples for canonical still decoding, including alpha and extended float values. The compatibility view remains SDR. The PNG16 file and float sample tests passed. Untagged integer stills assume sRGB and float stills assume linear Rec.709. Source chromaticity metadata remains open.

## AUDIO-001 — stereo balance

TARGETED_TESTS_PASS. Use the shared continuous linear stereo balance in both the live mixer and export. Center retains unity, with opposite-channel attenuation toward either endpoint. The focused center-crossing test passed.

## EXPORT-003 — codec controls

TARGETED_TESTS_PASS. Custom size fields remain reachable from presets. Changing codec clears profile and level. Native H.264 and HEVC validation rejects unsupported profile and level values before encoding. TypeScript checking and the HEVC validation test passed.

## EXPORT-002 — direct sequence API

TARGETED_TESTS_PASS. The muxer now owns a staging directory for every sequence stream, including direct callers. Failure and cancellation remove only staging. Exact numbered filename matching replaces prefix matching. The legacy job no longer removes published paths on count mismatch. The muxer failure test, runtime publication test and real three-frame export test passed.

## SOURCE-001 — Source Monitor ownership

IMPLEMENTED. Prepare audio without mutating the active session. Publish only the latest open under the project lifecycle gate. Session-bound transport and close commands cannot dispose or control a newer session. Project replacement invalidates source opens and sessions. Paused status reads the stored audio cursor when the device clock is unavailable. The ownership unit test passed. Desktop compilation passed with the browser verification bypass. Mounted polling and physical playback remain unverified.

## LAB-001 and MEDIA-001 — project-owned assets

LAB-001 prepares the WAV and asset metadata without registering project state. The UI captures the source, settings and epoch, validates the clip and asset before submitting one fenced asset-and-repoint transaction, and resets the baked trim. Existing effects remain live. Re-cleaning can map a known root-source offset. Audio Lab ownership tests and TypeScript checking passed. Real WAV publication and mounted IPC remain unverified.

MEDIA-001 initially bound ordinary file-import registration to the captured epoch. Subsequent changes are recorded below.

## AUTO-001 and TRANS-001 — timeline gestures

AUTO-001 maps native speech windows and peaks into the clip's display-local coordinates, including static speed and reverse. Animated speed is rejected. The cut uses the canonical scoped ripple operation and a fenced native submission. Overlapping unrelated clips and out-of-scope linked clips are rejected. TRANS-001 previews resize locally and submits one transition update on release. Escape, blur and unmount cancel the draft. Focused ownership and static contract tests passed. Mounted gesture and native ripple output remain unverified.

## SOURCE-EDIT-001 — source monitor edit transactions

TARGETED_TESTS_PASS. Source insert and overwrite now plan against an owned snapshot and submit one fenced batch. The intermediate overwrite plan uses the pure reducer. The focused source monitor, dispatch authority, Auto Cut and timeline contract tests passed 21/21. TypeScript checking passed. Mounted native projection and reopen remain unverified.

## OAMR-001 — cache admission

TARGETED_TESTS_PASS. Temporal frame, decoded audio and matte cache insertions now hold an existing shared work reservation through accounting publication. Audio reserves before cloning. Shared matte insertion rechecks growth under its lock and rejects increased demand. Shared reservation admission rechecks the accounted snapshot after claiming its counter. The deterministic overlapping-reservation test passed and the four affected crates compiled. Resource estimates, GPU residency and mixed workload pressure remain unverified.

## SAVE-002 — VCS replacement fence

IMPLEMENTED. Capture the Store fence before VCS work and check it under the Store lock before writing or replacing. A failed write leaves the live Store intact. Recovery becomes an unsaved project and retains the candidate without overwriting the active file. The history operation may already have advanced when replacement is rejected. Added a deterministic replacement failure test. Desktop compile and test evidence are recorded separately.

## BATCH-002 — track and timeline ownership

TARGETED_TESTS_PASS. Track add, delete and output toggles collect one fenced batch without opening the native global batch. Track renumbering works on copies. Timeline drag, trim, transition and curve projection commits now compare the original revision with a cheap native fence before submission. The native fence is passed to the batch. Focused contract tests and TypeScript checking passed. Mounted gestures remain unverified.

## MEDIA-001 — relink

IMPLEMENTED. Native preparation stages replacement media without registering it and checks the originating epoch. The UI plans row, asset and clip changes as one fenced batch. Asset IDs select clips; ambiguous legacy path-only references reject the plan. Probe metadata follows the replacement. Six TypeScript tests pass, including retry, distinct assets sharing a path, stale preparation and unknown outcomes. Desktop compile and TypeScript checks pass with the browser compile-only bypass. Mounted IPC and decoded playback remain unverified.

## MEDIA-001 — adoption and extraction follow-up

Boot adoption now uses the same fenced relink path, reconciling before the next row. Ordinary import captures the project storage location before waiting for the media slot. Audio extraction attaches provenance to the prepared asset before epoch-bound registration. The native row/asset/clip undo test and 27 focused UI tests passed. Desktop compilation passed with browser verification bypassed and TypeScript checking passed. Real extraction and desktop relink remain unverified.

## FRAME-004 and FRAME-005 — live and canonical frame identity

The live memo rejects late or synthetic frames and separates exact request keys. A canonical stream retains one last response under shared resource admission, returns it for an identical request, and reopens on backward requests or when retention was denied. It rejects a source whose stat changed since probe. A real 10-bit FFV1 fixture compares repeated and backward requests with a fresh decode. Same-size, same-mtime replacement and general VFR frame selection remain unverified.

## TIME-003 and AUDIO-002 — split ownership

Native and UI split planners now synthesize boundary keys for linear and held segments, preserve authored IDs, rebase the right side, and set each clip's keyframe ID projection. Supported linear/held speed ramps are integrated to find the source boundary and retain enough keys for the evaluator's multi-key semantics. Unsupported subdivisions and cuts inside fades reject before any linked clip is changed. Outer fades remain on the outer pieces. Focused native and UI tests passed. Nonlinear curve subdivision, cuts inside fades and overwrite/trim animation preservation remain open.

## Overwrite boundary follow-up

- Overwrite boundary ownership and fade handling corrected in the native and UI planners. Unsupported cuts fail before mutation. Native core 356/356 and focused UI 14/14 passed.

## Qualification follow-up

- Agent task guard now refuses remove_silence and trim_clip before opening the legacy task batch. The handoff requires task ownership qualification first. The focused guard test passed 1/1.

## Export promotion follow-up

- EXPORT-004 replaces the two-rename backup swap in runtime/validate.rs with a single sibling rename. The fixed backup name could overwrite unrelated data.

## Source format and alpha follow-up

- FORMAT-001 preserves original ffprobe stream fields in the existing versioned probe extension. ALPHA-001 preserves straight alpha for in-process 8-bit images at the canonical boundary without retaining a second image buffer.

## Video alpha qualification

- ALPHA-001 now propagates known source alpha layouts through one-shot, streaming and GStreamer canonical conversion. FFmpeg header parsing recognizes alpha pixel formats.

## RENDER-001 paired dissolve

The evaluator now stamps cross-dissolves as paired transitions. CPU composition mixes straight-alpha inputs in premultiplied linear light and composites the result over the existing canvas. GPU RGBA8 and FP16 shaders use the same interpolation. Missing CPU pair identities fail explicitly. Added monitor and GPU regression fixtures and an independently decoded export verifier. Critical-pressure cache tests now reflect reservation rejection, and eviction publishes its accounting.

## FORMAT-002 RGB identity

The FFmpeg format parser omitted bgr0, and the gbr identity tag was rejected as an unsupported YUV matrix. The decoder now records an identity conversion only for recognized full-range RGB layouts from FFmpeg. Other unsupported tags still fail closed.

## AUDIO-004 audio track enablement

The shared audio mixer now treats hidden audio tracks as disabled in its live preparation, streaming export and offline render paths. Video visibility continues to affect the picture independently of embedded sound.

## AUDIO-005 and EFFECT-001

AAC Auto decoding now selects the FFmpeg path and trims ranged output at exact sample offsets after decoding from the origin. Explicit Symphonia-only diagnostics remain available. UI effect catalog lookup accepts native blur and saturation aliases without rewriting authored instances.

## MASK-001/002 and TIME-005

Selection resolves source time with the scene evaluator, returns decoded PTS and backend identity, and rejects invalid pixels. Overlay requests are invalidated on owner, frame, clear, removal and Escape changes. Temporal tracking without a loaded neural backend now fails explicitly. Failed or stale tracking cannot publish a staged set. Speed edits combine details and display in a single clip command.

## MASK-003

Shared selection and tracking source-time resolution. Reject failed or stale publication, allocate a new matte set per run, and guard UI application against changed clip ownership. Reject bidirectional neural tracking until both directions can be combined correctly.
