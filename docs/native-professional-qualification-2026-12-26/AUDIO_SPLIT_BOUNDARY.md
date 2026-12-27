# Audio split boundary measurement

**Confirmed for the tested fixture** `verify-native-audio-split.rs` generated new one-second stereo PCM files in a unique temporary directory. The channels contain distinct tones and impulses at the midpoint. The native streaming mixer rendered each whole file and two adjacent pieces split at 500 or 503 ms, using a 48 kHz stereo output. The comparison includes every sample at the boundary.

| Source rate | Split | Whole and split samples | Peak difference | RMS difference | Boundary peak difference |
| --- | --- | --- | --- | --- | --- |
| 44.1 kHz | 500 ms | 96,000 each | 0.00000000 | 0.00000000 | 0.00000000 |
| 44.1 kHz | 503 ms | 96,000 each | 0.00000000 | 0.00000000 | 0.00000000 |
| 48 kHz | 500 ms | 96,000 each | 0.00000000 | 0.00000000 | 0.00000000 |
| 48 kHz | 503 ms | 96,000 each | 0.00000000 | 0.00000000 | 0.00000000 |

The output signal peaks were 0.68831974 and 0.73244423 respectively. The harness asserts non-silence, equal sample counts and no reported clip failures. The differences are shown to eight decimal places. Exit status was 0.

The existing `libner_audio-9b9c65880422171c.rlib` had SHA-256 `36302986A51FA2ADB94E19223E0C039860A4B0D4BBA276429340436CEE129D70`. The current `rust/export/crates/audio/src/lib.rs` hash was `E345D18DFD988E50F7C408AC3C7508ADDB10DC1E703B5CBE5D38965F2A058FBE`. The debug artifact lacks source-build attestation. The harness linked the GStreamer SDK libraries and ran with its DLL directory on PATH.

**Partial** This closes the excluded-boundary comparison for these simple PCM fixtures. It does not certify compressed audio, effects, authored fades, variable speed, physical output or the current packaged build. The prior candidate AAC comparison in the [audio investigation](../implementation/audio-playback-waveform-investigation-2026-12-26/REPORT.md) had a different scope. Extend the independent fixture to those cases before changing audio timing policy.
