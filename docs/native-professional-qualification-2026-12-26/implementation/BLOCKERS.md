# Blockers and limitations

Earlier entries below preserve the audit history. See [QUALIFICATION_STATUS.md](QUALIFICATION_STATUS.md) for current evidence, including the installed NSIS and real WebView IPC checks. The current remaining gates are listed at the end.

- SAVE-001 requires focused tests and controlled save/load/VCS interleavings, including concurrent content edits, same-ID replacement and competing save-as operations. Confirm no lock inversions or loss of edits on VCS replacement.
- Desktop compilation used the documented browser verification bypass because the pinned Chromium runtime is absent. Browser and release qualification require the pinned runtime.
- BATCH-001 depends on lifecycle correlation, native receipt and task ownership gates in ../EDIT_BATCH_OWNERSHIP_HANDOFF.md.
- Physical audio, GPU device loss, installer and hardware qualification require the relevant runtime environments.

## Additional open boundaries

- SAVE-002: VCS replacement now checks the Store fence before writing and replacing. History may already have advanced on rejection. The focused VCS replacement test passed. Desktop integration and agent snapshot hydration still require revision-bound verification.
- BATCH-001: F1 receipt handling and B6 rollback have targeted coverage. Independent caller migration, task-level ownership and real IPC remain open.
- TIME-001 and TIME-002: Source-time tests cover partial integration and static reverse overwrite. Animated curve splitting and rebasing, decoded frame identity, undo and reopen remain open.

## Export and media qualification

- EXPORT-001: Independently decode PCM output and compare non-quantized samples for each requested depth.
- EXPORT-002: Atomic publication of the entire sequence and typed desktop artifact identity remain open. Hard-link publication requires filesystem support and may leave newly created frames on a mid-publication failure.
- FRAME-001: Source geometry increases per-provider memory use. Admission, concurrent workloads and full decoded 4K output remain unverified. Precision, colour and alpha paths remain open.

## Qualification limits

- FRAME-002: High-depth fast preview has a synthetic canonical-frame test. Actual GPU display, decoder teardown and sustained performance remain unverified.
- FRAME-003: In-process 16-bit and float still samples survive canonical decoding. Embedded color profiles, EXR fallback and HDR delivery remain open.
- AUDIO-001: Center continuity has a shared-function test. Physical device and live automation parity remain unverified.
- EXPORT-002: Both runtime and direct muxer sequence streams stage privately. Publication remains per-file and requires hard-link support. A mid-publication failure can leave newly created files.
- EXPORT-003: Native H.264/HEVC checks use explicit profile/level vocabularies. Actual encoder support and other codecs require qualification.

- MEDIA-001: Relink and boot adoption use a prepared asset and fenced batch. Audio extraction registers provenance under the captured epoch. Real desktop relink, extraction, source overwrite and decoded output remain unverified.
- BATCH-002: Gesture fence matching relies on the Store revision remaining monotonic across project replacement. Mounted gesture and keyboard interleavings remain unverified.

## Remaining ownership and frame gates

- The agent task envelope still opens an identity-free batch across awaits. The owned snapshot rejects an open batch, so AI Auto Cut cannot currently complete within that envelope. The handoff requires a task-wide read-after-write, abort and undo contract with interleaved user edits before B2/B3 cutover. Other legacy AI and live-preview callers remain unmigrated.
- FRAME-004/005 cover the late-memo and repeated high-depth request reproductions. General VFR selection, same-stat source replacement, color/alpha composition and full FP16 transition export remain unverified.
- Source Monitor overwrite planning has focused tests. Actual mounted overwrite and reopened output remain unverified.

## Split limitations

- TIME-003 supports linear and held scalar subdivision. Nonlinear interior curves, interpolated nonnumeric values and single-key speed tracks are rejected. Overwrite now preserves supported linear/held tracks and outer fades. Animated-speed overwrite and full nonlinear subdivision remain open.
- AUDIO-002 retains outer fades when the cut is outside the fade regions. A cut inside an envelope is rejected until original envelope coordinates can be represented. Actual PCM comparison and reopen are still required.

## Qualification follow-up

- The AI remove_silence and trim_clip tool envelopes now refuse execution before opening a legacy batch. Re-enable only after task-level ownership and history semantics pass the handoff gates. The editor UI Auto Cut path has separate focused evidence.

## Source format and alpha follow-up

- FORMAT-001 covers new imports and JSON reopen. Existing projects need a safe re-probe path, and proxy selection and relink metadata need qualification. ALPHA-001 covers in-process 8-bit stills; QTRLE/video alpha, fallback decoders, premultiplied sources and independently decoded delivery remain open.

## PNG alpha output qualification

- ALPHA-001 PNG8 opaque-background GPU export now passes the five-band reference comparison in both profiles. Transparent delivery, video alpha, premultiplied inputs and fallback decoders remain unverified.

## Video alpha qualification

- ALPHA-001 output verified for PNG8 and QTRLE five-band fixtures on GPU, both profiles, including transparent ProRes delivery. Other video formats, premultiplied alpha, fallback decoders and CPU composition remain unqualified.

## Paired dissolve limits

RENDER-001 is output-verified for the synthetic single-frame GPU export and focused CPU/GPU fixtures. Other transition families, translucent lower-layer combinations, full-length export and monitor hardware presentation remain unqualified. The earlier general CPU dissolve warning is resolved for the tested cases only.

## RGB identity limits

FORMAT-002 qualifies full-range FFmpeg RGB FFV1 bgr0 and gbrp16le. Other RGB codecs, limited-range RGB, GStreamer identity conversion and tagged HDR remain unqualified.

## Audio track enablement

AUDIO-004 passes live preparation and decoded export fixtures. Physical output, device-clock alignment and combined track-control interactions remain unqualified.

## AAC and adjustment limits

AUDIO-005 decodes from the beginning for accurate AAC seeks. Long-source latency and timeout behavior need qualification. EFFECT-001 has focused UI evidence; mounted native save/reopen, undo/redo and rendered-pixel comparison remain unverified. Desktop compile verification skipped browser verification and does not establish packaged launch.

## Mask and speed limits

MASK-001/002 have focused source-time and stale-response evidence. A loaded neural checkpoint, temporal quality, matte publication interleavings and actual display remain unqualified. TIME-005 has local atomic-update and undo evidence. Native rejection, multi-selection collisions, animated speed and save/reopen need qualification.

## MASK-003

Neural tracking requires a loaded model. Bidirectional neural tracking is explicitly rejected. The new per-run set identity prevents reuse of immutable prior pixels. Loaded-model tracking, cancellation during publication, and orphan cleanup after a UI owner change remain unqualified.

## Current remaining gates

1. **P0 — Agent task ownership (BATCH-001).** The task envelope still spans awaits using an identity-free native batch. Validate task-local read-after-write, abort, undo, generated IDs and interleaved edits before enabling gated tools. Migrate the remaining live-preview and legacy callers before retiring endpoints.
2. **P1 — Media correctness.** Extend the passing VFR, nonlinear, high-depth and transition fixtures to representative camera originals, long mixed-rate reopen tests and full-length pixel comparisons. Verify actual display presentation.
3. **P1 — Delivery and resources.** Qualify crash recovery and additional encoders and filesystems. Measure sustained concurrent desktop playback, export and loaded inference against agreed memory budgets. Exercise physical GPU loss and cancellation at every matte publication boundary.
4. **Release environment.** The installed unsigned debug NSIS smoke and real WebView IPC passed. Signed release, clean-machine and physical speaker and monitor verification remain open. Bidirectional neural tracking remains unsupported.
