# Waveform sample qualification

**Confirmed for the tested fixtures** Native per-channel waveform analysis matched independently generated PCM bucket extrema and RMS at the displayed precision. The [harness](verify-native-waveform.rs) generates stereo PCM with opposing channels, impulses and full-scale endpoints. It requests source frames 1,234 through 10,006 inclusive and checks every channel and bucket, including the short final bucket.

| Source rate | Frames | Bucket width | Buckets | Maximum extrema error | Maximum RMS error |
| --- | --- | --- | --- | --- | --- |
| 44.1 kHz | 8,773 | 44 frames | 200 | 0.000000000 | 0.000000000 |
| 48 kHz | 8,773 | 48 frames | 183 | 0.000000000 | 0.000000000 |

The harness also checks immediate cancellation. Exit status was 0. Bucket width is rounded to an integer number of source frames, so the 44.1 kHz result has slightly more than 1,000 buckets per second.

A second fixture at each rate spans the decoder’s 32-second request boundary. Starting at 125 ms, the harness checked 1,411,291 frames at 44.1 kHz and 1,536,091 frames at 48 kHz. Each produced 321 buckets. The maximum extrema or RMS error against the generated PCM was 0.000000000 at displayed precision, including the final partial bucket.

The first comparison used the conventional signed 16-bit scale of 32,768 and exposed a small normalization difference. The in-process S16 conversion in `rust/export/crates/audio/src/lib.rs:3116-3126` divides by 32,767. The resulting negative full-scale sample is −1.000030518, and the maximum difference from the 32,768 reference was 0.000030518. The table uses the implemented scale. Decide and document the cross-decoder normalization contract before changing it.

The linked native debug library has the provenance limitation described in [audio split evidence](AUDIO_SPLIT_BOUNDARY.md). This check does not establish compressed seek equivalence, waveform cache invalidation or timeline drawing alignment.
