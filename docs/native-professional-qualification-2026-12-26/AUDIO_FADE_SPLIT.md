# Authored audio fades across a split

**Defective for a continuity-preserving split, with a policy decision required.** The native split reducer copies the original clip details to both children in `rust/engine/crates/octavius-core/src/reducer/clips.rs:490-510`. The streaming mixer reads the fade durations from those details and applies them relative to each child’s effective window in `rust/export/crates/audio/src/lib.rs:1524-1537,1684-1692`. The fade gain calculation is in `rack/automation_helpers.rs:370-400`.

The [audio split harness](verify-native-audio-split.rs) compares an unsplit one-second stereo PCM clip with two adjacent 500 ms pieces carrying the same 100 ms entrance and exit fades. The harness constructs the child snapshots directly, matching the reducer’s copied details. It uses the native streaming mixer and measures the maximum absolute sample difference within 1,024 stereo frames of the cut.

| Source rate | Boundary peak difference |
| --- | --- |
| 44.1 kHz | 0.68831974 |
| 48 kHz | 0.73244423 |

The corresponding unfaded split matched the whole fixture sample for sample at the displayed precision. The copied fades introduce an exit fade before the cut and an entrance fade after it. The harness asserts a difference greater than 0.01 and exited successfully. The native debug artifact lacks source-build attestation, as described in [the boundary measurement](AUDIO_SPLIT_BOUNDARY.md).

For a split intended to preserve sound, retain the original outer fades and clear the new inner fades. If the product intentionally adds anti-click fades at cuts, specify their duration and behavior separately. Test cuts inside existing fades as well as outside them, including repeated splits and undo. Preserving a cut inside a fade requires retaining the original envelope coordinates or an equivalent segment representation.
