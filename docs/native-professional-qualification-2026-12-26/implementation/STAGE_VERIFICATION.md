# Stage verification

## SAVE-001

Expected stages are the captured native project and fence, serialized file write, completion publication, active path and recovery state, and subsequent save and reopen. Compare the same epoch and revision at each boundary. Existing ../SAVE_SWITCH_OWNERSHIP.md reproduces the original wrong-path sequence with disposable files. New unit tests exercise stale publication and revision-sensitive recovery state. Full controlled file-write/replacement interleavings and desktop reopen remain unverified.

## BATCH-001 and B6

Request identity, native receipt identity and local projection have focused unit coverage. Browser nested rollback restores the outer checkpoint in a native unit test. Actual desktop IPC, browser failure injection and reopened project equivalence remain unverified.

## TIME-001 and TIME-002

Compare integrated source time against independently calculated easing values at the same clip-local timestamp. Compare ordered source windows for reverse double-speed overwrite in both planners. Focused tests pass. Decoded frame identity, animated speed rebasing, presentation and persisted reopen remain unverified.

## EXPORT-001, EXPORT-002 and FRAME-001

PCM configuration to encoder arguments is verified. Sequence staging and no-clobber publication have a focused filesystem test. Export provider configuration and decoded 2048×64 frame dimensions agree. Independent decoded delivery samples, full 4K composed output and sequence crash recovery remain unverified.

## FRAME-002 and FRAME-003

The fast preview test compares typed RGBA16 with SDR presentation bytes. The PNG16 fixture is decoded and compared to original integer samples. The float fixture verifies negative, above-white and alpha values at the canonical boundary. Physical display, source chromaticity and full export remain unverified.

## AUDIO-001 and EXPORT-003

The shared pan helper has deterministic endpoint and center tests. Codec validation checks the canonical configuration through emitted encoder arguments. Device playback, live automation, mounted controls and independent encoded profile checks remain unverified.

## SOURCE-EDIT-001, OAMR-001 and SAVE-002

Source edit planning and fenced submission pass static and focused TypeScript checks. Native IPC, displayed results and reopened edits remain unverified. The OAMR reproduction verifies concurrent permit decisions and release against a fixed accounting snapshot. Cache accounting handoff is implemented, with mixed physical workload measurements still outstanding. VCS replacement is fenced before file publication and Store replacement. History can advance before a rejected replacement, which is reported explicitly. Recovery retains its source and starts unsaved.

## SAVE-002, BATCH-002 and MEDIA-001

The VCS test verifies stale input rejection before the write callback and preservation after a failed write. The projection test checks revision matching, and track gesture contracts check the owned submission route. Relink tests compare row, asset and clip identities after rejection, retry and duplicate paths using injected native outcomes. Native receipt and undo evidence is recorded in TEST_EVIDENCE.md when available. Actual desktop relink, decoded output and reopen remain unverified.

## FRAME-004 and FRAME-005

A deliberately late GStreamer frame cannot enter the exact-request memo. Distinct request times do not alias. The 10-bit FFV1 fixture compares canonical frame bytes and timestamps on repeated requests, checks a forward frame differs, and compares a backward seek with a fresh provider. Source stat changes reject reuse. The canonical output is checked at the decoder boundary. GPU composition, physical presentation, VFR selection and full transition export remain unverified.

## MEDIA-001 follow-up

Boot adoption uses the fenced row/asset/clip path. Extraction provenance is serialized with the prepared asset before registration. The native undo test checks the relink boundary. Physical playback, real extraction and desktop reopen remain unverified.

## TIME-003 and AUDIO-002

The reducer preplans all linked pieces, integrates supported speed curves, and carries boundary values and IDs into both pieces. Focused tests compare sampled opacity and source-time integrals and verify rejection without mutation. The fade fixture checks outer ownership and refusal inside a fade. The actual audio samples, desktop display, nonlinear curves and trim/overwrite pathways remain unverified.

## Overwrite boundary follow-up

- Overwrite stage verification — original opacity samples at equivalent clip-local positions were compared against retained head and rebased tail. Native tests also verify unchanged project state on a fade-cut rejection. Physical audio and general nonlinear curves remain unverified.

## Export promotion follow-up

- EXPORT-004 verifies the publication boundary with disposable files. Missing input preserves the old destination and an unrelated backup. Successful rename replaces the destination and leaves the backup untouched. Independent decoded media and crash durability remain separate gates.

## Source format and alpha follow-up

- FORMAT-001 follows actual ffprobe output through native import, Store serialization and project JSON reopen for RGB8, RGB16 and tagged YUV10. ALPHA-001 follows a real PNG8 through image decode, canonical alpha and premultiplied working samples. GPU composition, exported pixels and premultiplied or video alpha remain unverified.

## PNG alpha output qualification

- ALPHA-001 now has GPU and independently decoded output evidence for PNG8 over opaque blue. The probe records source alpha, canonical mode, working alpha, pre-encoder RGB and decoded RGB at five matching bands. This covers the tested fixture only.

## Video alpha qualification

- ALPHA-001 QTRLE and PNG now pass matched GPU composition and independently decoded H.264 output over opaque blue, plus transparent ProRes delivery in both profiles. Source, canonical, working and pre-encoder bands were recorded. Maximum decoded alpha deviation in the tested delivery was 2 code values.

## RENDER-001

At 1875 ms, the original 500 ms transition evaluates to progress 0.25. The graph contains two media chains, one Transition and one Composite at opacity 1. GPU pre-encoder RGB is [225, 1, 137], and decoded H.264 is [223, 0, 136]. Both profiles used the GPU. The separate 1000 ms monitor fixture at progress 0.375 matches the reference [207, 0, 165, 255]. Transparent-input GPU and CPU outputs match the straight-alpha reference. Evidence covers these synthetic inputs and matching timestamps.

## FORMAT-002

Full-range FFV1 bgr0 and gbrp16le are probed as RGB identity. The RGB16 fixture checks exact canonical sample values with non-8-bit components before rendering. Both profiles produce one GPU frame and independently decoded H.264 output within 3 code values of the matched reference.

## AUDIO-004

The audio-track hidden flag reaches the same shared preparation path used by live audio and export. The live session contains zero audible clips for the disabled track. Independently decoded AAC retains the full one-second duration and is silent for disabled and muted tracks.

## AUDIO-005 and EFFECT-001

For AAC, compare full decode and ranged decode at identical sample positions and stream ordinals against independent FFmpeg references. Both rates match with zero error. For effects, the loaded UI stack retains authored IDs, kinds, enabled flags and parameters for supported aliases, while unknown kinds remain quarantined. Pixel equivalence and physical device output remain unverified.

## MASK-001/002 and TIME-005

At matching timeline positions the native evaluator resolved the trimmed source to 1750 and 2750 ms; the decoder returned the preceding 25 fps PTS at 1720 and 2720 ms. Missing sources and out-of-clip times fail. The mounted overlay drops stale responses and accepts the current contour. Speed and display are carried in one UPDATE_CLIP and local undo/redo restores both. Neural inference and physical display remain unverified.

## MASK-003

The registered selection IPC returned the expected mapped source times and the decoder PTS for the tested 25 fps fixture. The same mapping returned 3999.5, 3500 and 3000 ms for clip-local 0, 250 and 500 ms at reverse 200%. This checks mapping, not loaded-model inference or displayed matte quality.
## Current qualification evidence

See [QUALIFICATION_STATUS.md](QUALIFICATION_STATUS.md) and [the saved logs](qualification-evidence/). The loaded-model IPC test compares the decoded source frame identity and native mask pixels. The export checks decode all 150 frames and the audio stream from each delivered file. The WASAPI test compares the generated source signal with the default endpoint loopback. Physical presentation and acoustic output remain unmeasured.
