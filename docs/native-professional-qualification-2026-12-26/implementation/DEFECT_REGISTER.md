# Defect register

Statuses describe the evidence for the correction, not release qualification.

| ID | Original evidence and invariant | Owner and correction | Status |
| --- | --- | --- | --- |
| SAVE-001 | ../SAVE_SWITCH_OWNERSHIP.md — late saves must not repoint a replacement project | Desktop lifecycle gate, epoch-bound save publication and capabilities | IN_PROGRESS |
| BATCH-001 | ../EDIT_BATCH_OWNERSHIP_FINAL_SPEC.md — independent edits cannot close another transaction | Native Store and bridge. Fenced receipts and owned submission integrated. Remaining callers need migration | IN_PROGRESS |
| B6 | ../EDIT_BATCH_OWNERSHIP_HANDOFF.md — nested import failure must restore the outer checkpoint | Browser acquisition and native nested rollback | TARGETED_TESTS_PASS |
| TIME-001 | ../TIME_REMAP_FINDING.md — partial speed integration must retain the authored segment domain | Rust and TypeScript evaluation | TARGETED_TESTS_PASS |
| TIME-002 | ../REVERSE_OVERWRITE_FINDING.md — overwrite must retain ordered source windows | Native and UI timeline planners. Animated partial overwrite fails closed | TARGETED_TESTS_PASS |
| FRAME-001 | ../HIGH_RESOLUTION_EXPORT_FINDING.md — export must decode at source geometry | Export provider map uses source dimensions | TARGETED_TESTS_PASS |
| FRAME-002 | ../FOOTAGE_PRECISION_QUALIFICATION.md — high-depth preview must convert canonical samples | Playback fast path selects canonical frame and converts explicitly | TARGETED_TESTS_PASS |
| FRAME-003 | ../FOOTAGE_PRECISION_QUALIFICATION.md — still decode must preserve source precision | Canonical integer and float still samples | TARGETED_TESTS_PASS |
| AUDIO-001 | ../FINAL_ARCHITECTURAL_VERDICT.md — pan must be continuous at center | Shared live and export stereo balance | TARGETED_TESTS_PASS |
| EXPORT-001 | ../FINAL_ARCHITECTURAL_VERDICT.md — PCM depth must reach the encoder | Canonical configuration and muxer arguments | TARGETED_TESTS_PASS |
| EXPORT-002 | ../FINAL_ARCHITECTURAL_VERDICT.md — cancellation must preserve existing destination files | Runtime and muxer stage sequences privately. Whole-artifact atomic promotion remains open | TARGETED_TESTS_PASS |
| EXPORT-003 | ../FINAL_ARCHITECTURAL_VERDICT.md — codec options must match selected codec | Export panel and native profile/level validation | TARGETED_TESTS_PASS |
| SOURCE-001 | ../SOURCE_RANGE_CLOCK_FINDING.md and ../SOURCE_MONITOR_OWNERSHIP.md — paused position and current session must survive polling and stale operations | Desktop source monitor reserves opens, binds publication to project epoch and session, and reads the paused cursor | IMPLEMENTED |
| LAB-001 | ../AUDIO_LAB_REPOINT_FINDING.md — a bake belongs to the original clip, range, settings and project | Native prepares an unregistered asset; UI submits the asset and repoint in one fenced batch, resets source trim and retains effects | TARGETED_TESTS_PASS |
| MEDIA-001 | ../MEDIA_RELINK_RECOVERY.md — late import must not register into a replacement project | Import storage and registration bind the captured project. Relink and boot adoption use a fenced batch. Extraction publishes provenance before registration | IN_PROGRESS |
| AUTO-001 | ../FINAL_ARCHITECTURAL_VERDICT.md — silence analysis and cuts must share the same source window and project | Map native windows to clip-local time; submit a scoped canonical ripple under a fence | TARGETED_TESTS_PASS |
| TRANS-001 | ../TIMELINE_DRAG_TRANSITION_FINDING.md — resize owns one gesture and history entry | Local draft and one fenced transition update, with Escape and unmount cancellation | IMPLEMENTED |

Additional findings and release gates remain open. See BLOCKERS.md and IMPLEMENTATION_MASTER.md.

| SOURCE-EDIT-001 | ../SOURCE_EDIT_FINDING.md — overwrite planning must preserve identity and history | Source Monitor source-edit.ts uses owned fenced submission | TARGETED_TESTS_PASS |
| OAMR-001 | ../RESOURCE_ADMISSION_CALLERS.md — concurrent cache growth cannot claim the same headroom | Existing shared reservations cover cache insertions and accounting handoff | TARGETED_TESTS_PASS |
| SAVE-002 | ../SAVE_SWITCH_OWNERSHIP.md — VCS replacement must preserve intervening edits | Store-fenced VCS write and replacement; recovery retained as unsaved | TARGETED_TESTS_PASS |
| BATCH-002 | ../TIMELINE_DRAG_TRANSITION_FINDING.md — a gesture must retain its original revision | Track gestures use owned batches; projection commits carry a matching native fence | TARGETED_TESTS_PASS |
| FRAME-004 | ../LIVE_FRAME_MEMO_IDENTITY.md — a late live frame must not poison an exact request | GStreamer memo admits only timestamp-matched non-synthetic frames and keys by exact request | TARGETED_TESTS_PASS |
| FRAME-005 | ../HELD_CANONICAL_FRAME_FINDING.md — repeated high-depth requests must retain pixel identity | Dedicated canonical stream retains the last response with accounting, re-seeks on backward requests, rejects changed source stat | TARGETED_TESTS_PASS |
| TIME-003 | ../KEYED_SPLIT_FINDING.md and ../ANIMATED_SPLIT_FINDING.md — split must preserve sampled animation and source time | Native and UI split linear/held tracks with boundary keys and integrate supported speed ramps; unsupported interior curves reject before mutation | TARGETED_TESTS_PASS |
| AUDIO-002 | ../AUDIO_FADE_SPLIT.md — split must not introduce inner fades | Native and UI retain outer fades, clear inner fades, and refuse cuts inside existing fades | TARGETED_TESTS_PASS |
| TIME-004 | ../KEYED_SPLIT_FINDING.md — overwrite must preserve sampled animation at surviving boundaries | Native and UI partition linear/held tracks with deterministic boundary identities. Animated-speed overwrite and unsupported curves fail closed | TARGETED_TESTS_PASS |
| AUDIO-003 | ../AUDIO_FADE_SPLIT.md — overwrite must preserve outer fades | Native and UI clear inner fades and reject cuts inside an envelope before mutation | TARGETED_TESTS_PASS |

## EXPORT-004

The container promotion used a fixed backup name, which could collide with an unrelated file, and temporarily removed the destination. The runtime now uses a same-directory rename and retains the temporary file on failure. TARGETED_TESTS_PASS.

## FORMAT-001 and ALPHA-001

- FORMAT-001 — ../IMPORT_FORMAT_METADATA.md. New imports retain per-stream source codec, layout, depth, alpha, colour and timing in the existing probe extension. OUTPUT_VERIFIED for the three generated import/JSON-reopen fixtures. Legacy assets and proxy selection remain IN_PROGRESS.
- ALPHA-001 — ../ALPHA_COMPOSITION_FINDING.md. In-process PNG8 alpha is labelled straight at canonical conversion. TARGETED_TESTS_PASS for decoded and working samples. Video, fallback and delivery remain IN_PROGRESS.

ALPHA-001 — OUTPUT_VERIFIED for the PNG8 over opaque-blue GPU export fixture in RGBA8 and FP16. General video alpha and transparent delivery remain IN_PROGRESS.

ALPHA-001 — OUTPUT_VERIFIED for PNG8 and QTRLE GPU fixtures in both profiles, including transparent ProRes delivery. Unknown layouts, premultiplied sources, CPU composition and other codecs remain IN_PROGRESS.

## RENDER-001

- ../CPU_DISSOLVE_COMPOSITION.md — two source-over layers attenuated the outgoing image twice. Evaluation now emits one paired transition for cross-dissolve and fade. CPU and GPU use alpha-weighted linear-light interpolation. OUTPUT_VERIFIED for the matched synthetic monitor and decoded GPU export fixtures in RGBA8 and FP16. Other transition families and sustained exports remain IN_PROGRESS.

## FORMAT-002

- ../CPU_DISSOLVE_COMPOSITION.md — RGB FFV1 was rejected at the decoder colour boundary. The FFmpeg provider now records RGB identity for recognized full-range layouts. OUTPUT_VERIFIED for bgr0 and gbrp16le FFV1 fixtures in both render profiles. Other layouts and backends remain IN_PROGRESS.

## AUDIO-004

- ../TRACK_HEADER_CONTROLS.md — the audio header disables output through the hidden flag, while the mixer ignored it. The shared track-state check now applies this flag to audio tracks. OUTPUT_VERIFIED for the live prepared session and independently decoded AAC export fixture. Physical device output remains IN_PROGRESS.

## AUDIO-005 and EFFECT-001

- AUDIO-005 — OUTPUT_VERIFIED for two AAC stream rates and matched full/ranged samples. Origin decoding may be expensive for long sources.
- EFFECT-001 — TARGETED_TESTS_PASS for UI hydration and insertion of quick-adjustment aliases. Native save/reopen and rendered pixel equivalence remain IN_PROGRESS.

## MASK-001/002 and TIME-005

- MASK-001 — TARGETED_TESTS_PASS at the native IPC decode boundary for a moved, trimmed clip. TARGETED_TESTS_PASS for stale overlay responses. Reverse, animated speed and final displayed masks remain unqualified.
- MASK-002 — TARGETED_TESTS_PASS for explicit rejection of temporal propagation without a neural backend. Loaded-model tracking quality remains IN_PROGRESS.
- TIME-005 — TARGETED_TESTS_PASS for atomic speed and display updates and local undo/redo. Mounted native rejection and reopened output remain IN_PROGRESS.

## MASK-003

TARGETED_TESTS_PASS for scene source-time mapping in the IPC harness, including reverse at 200% speed and invalid input. Native tracking publication is fenced against project revision changes. Loaded-model end-to-end tracking and bidirectional output remain unqualified.
