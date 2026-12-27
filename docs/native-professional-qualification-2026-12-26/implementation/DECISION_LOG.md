# Decision log

## D-001 — Lifecycle publication

Use the existing Store epoch and revision as the ownership fence. Serialize file saves and lifecycle/VCS publication with a desktop gate. Ordinary content mutations still use the Store lock. Reject a queued write if its fence is stale. Mark recovery clean only when the saved revision is still current. A plain file save must not advance the VCS saved revision. This design can delay replacement while file I/O finishes. Measure responsiveness and qualify lock ordering before acceptance.

## D-002 — Scope

Preserve the native Store, existing reducer, fenced receipts and projection architecture. Defer unproven preview, generated-ID and task semantics until their documented gates are resolved.

## D-003 — Partial overwrite of animated speed

Reject partial overwrite until the speed curve can be integrated and rebased without altering its samples. Full deletion remains permitted. This guard is temporary and does not qualify animated editing.

## D-004 — Sequence publication safety

Stage sequence frames in a private directory on the destination filesystem. Publish with no-clobber hard links after count validation. Existing files are never removed by runtime sequence cleanup. A failure during publication reports the number of newly published frames. Whole-directory atomic publication requires a defined destination-directory contract.

## D-005 — Stereo balance and still color assumptions

Use linear stereo balance with unity at center for both live and static mixing. Float stills are interpreted as linear Rec.709 and integer stills as sRGB pending explicit source chromaticity handling. These assumptions require color qualification.

## Overwrite boundary follow-up

- Overwrite cuts inside an existing fade or unsupported curve are rejected before mutation. Retain outer fades and deterministic boundary IDs for supported cuts. Animated-speed overwrite remains gated pending source-curve rebasing.

## Qualification follow-up

- The existing task envelope holds an identity-free batch across awaits. Following the handoff, gate AI remove_silence and trim_clip until task read-after-write, abort, undo and user-interleaving semantics are resolved. Timeline controls remain available.

## Export promotion follow-up

- EXPORT-004 uses the existing same-directory temporary output as the atomic publication unit. A failed rename leaves the destination and temporary artifact intact. Sequence publication remains per-file.

## Source format and alpha follow-up

- FORMAT-001 retains unknown fields as null and records original stream layout, timing, colour tags and side data separately from decoded/proxy formats. ALPHA-001 uses the in-process image decoder’s straight-alpha semantics only for alpha-bearing 8-bit images.

## Video alpha qualification

- Known alpha-bearing video layouts use straight alpha at the RGBA transport boundary. Unknown layouts retain the legacy opaque fallback. Premultiplied source association remains unqualified.

## RENDER-001

Cross-dissolve interpolates premultiplied linear colour and alpha, then returns straight-alpha colour for the existing compositor. Additive dissolve retains its separate contract. Critical resource pressure rejects new reservations, so cache eviction tests exercise existing retained bytes under the reduced budget.

## FORMAT-002

Preserve the original gbr tag and record an identity conversion for qualified RGB input. Require a recognized RGB layout, full range and the FFmpeg backend. Unknown layouts, limited range and mismatched metadata retain the rejection path.

## AUDIO-004

Audio track hidden is the existing header's audio-output switch. Video track hidden controls picture visibility and does not mute embedded audio. Mute and solo retain their existing precedence.

## AUDIO-005 and EFFECT-001

AAC range requests use the same priming origin as full decoding. Effect aliases are resolved for catalog lookup only, preserving instance identity, parameters and keyframe references.

## MASK-001/002 and TIME-005

The scene evaluator owns source-time mapping. Unsupported temporal tracking fails explicitly rather than publishing a held matte. Speed and display changes use the existing UPDATE_CLIP contract and batch facade.

## MASK-003

A tracking run owns a new immutable matte set. Scalar source hints remain accepted for compatibility, while neural tracking derives source times from the captured project. Bidirectional neural tracking fails explicitly until a combined result can be produced.
