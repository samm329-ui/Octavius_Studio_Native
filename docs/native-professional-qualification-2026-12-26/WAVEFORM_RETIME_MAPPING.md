# Waveform placement for variable-speed clips

**Defective for display-time placement when a speed ramp is supported.** The timeline component computes visible source bounds by linearly interpolating the trim window with display fractions in `timeline/items/audio-waveform.tsx:153-165`. It passes those bounds to `sampleWaveformEnvelopes` at approximately line 270. That sampler distributes source buckets uniformly over the display columns. It receives no speed curve.

Consider a clip with 1,000 ms display duration and a 0–1,000 ms source window. A linear speed ramp from 0% to 200% has source position s(t) = t² / 1000 in milliseconds. A source impulse at 250 ms therefore belongs at display time 500 ms. The native structured speed integrator returned 250 ms at display time 500 ms in the extended [native harness](verify-native-time-remap.rs).

The [TypeScript harness](verify-waveform-retime.mjs) executes the actual envelope sampler using the component’s full-clip trim bounds and a synthetic impulse. It places the peak in column 250 of 1,000. Both harnesses exited successfully while asserting the observed behavior. The mounted component and physical playback remain unverified.

Use the authoritative display-to-source mapping for each display column’s interval, including reverse and hold behavior. Aggregate the corresponding source buckets and preserve missing-data markers. Reuse source tiles across edits. Include variable-speed, reverse, zoom and split invariance fixtures. Define whether the waveform represents source amplitude or processed output before extending it to gain and effects.
