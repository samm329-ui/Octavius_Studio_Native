# 4K export loses source detail at the decoder boundary

**Defective for the tested identity-transform fixture.** A 3840×2160 source
exported to 3840×2160 used the default 1920×1080 decoder output. The exported
file had the requested dimensions and timestamps, yet lost detail. An explicit
full-size decode restored most of the measured fidelity on the same input.

## Matched evidence

The current-source development runtime ran five frames at 30 fps, H.264/AAC
MP4, RGBA8 fast, with an identity video transform and a separate stereo tone.
Both source files were byte-identical across the default and override runs.
Video SHA-256 was `587F5868D9FF6206A0EEB51214A564247268A38706CB45DF3C9FA5582E4B3276`.
Audio SHA-256 was `03FBC6F43B38C4C22F71D0CB1EAD22948D1D396DF8E3C6B0CD7046C9E0827433`.
The default process had no `OCTAVIUS_PREVIEW_MAX_EDGE` override. The
comparison set it to 3840 in a fresh process.

| Boundary | Default | Explicit full size |
| --- | --- | --- |
| Source | 3840×2160, frame 0 | Same source and frame |
| Native decoder capture | 1920×1080 RGBA8, PTS 0 ms, 8,294,400 bytes | 3840×2160 RGBA8, PTS 0 ms, 33,177,600 bytes |
| Full native capture vs independent source RGB | Default enlarged bilinearly to 4K, 31.323 dB | Full capture MSE 0 |
| Encoded export decoded vs source RGB, frame 0 | 30.894 dB | 50.031 dB |
| Five-frame YUV PSNR, output converted from full to limited range | 35.388 dB | 48.323 dB |
| Final file | 5 frames, zero timestamp mismatches, non-silent stereo AAC | Same checks passed |

The [decoder probe](verify-export-decoder-geometry.rs) calls the same streaming
provider used by the export provider map. The [RGB comparison](verify-export-decoder-geometry.py)
uses independently decoded source and export frames. Its RGB measurements
are distinct from FFmpeg's range-normalized YUV PSNR. The direct capture
isolates the decoder's geometry. The controlled export override provides
downstream corroboration. A byte capture inside the actual export renderer
and encoder input remains unavailable.

## Source ownership

`runtime/src/provider_map.rs::build_provider_map` opens providers and enables
sequential fetch. It does not establish export decode geometry.
`decoder/src/streaming/provider.rs` initializes the provider from
`preview_decode_config()`. The default in `decoder/src/types.rs` limits
the longest edge to 1920. `streaming/process.rs::spawn_stream` computes
the fitted dimensions and passes a scale filter to FFmpeg when smaller than
the source. The GPU media path requests the provider frame, then renders it
to the output geometry. The export validation path sets its own provider
geometry, which does not change the render provider.

The first demonstrated loss of spatial resolution is decoder output.
No GPU shader or encoder rewrite is justified by this evidence. A global
preview override is useful for diagnosis and affects other consumers.

## Correction specification

Give export-owned providers an explicit decode policy when the provider map
is constructed. Preserve source detail needed by the requested transform,
crop and output geometry. Define the policy for rotated, zoomed, layered
and high-bit-depth sources. Keep preview's adaptive policy independent.
Account for the larger frames in admission and buffering. Verify the
actual decoded dimensions at the export boundary and compare matched
decoded output against independent references. Cover 1080p and 4K,
fractional rates, crop and zoom, mixed resolutions, and concurrent export
and preview before accepting the change.

## Resource observations

The [bounded profile runner](run-bounded-export-profile.py) ran single
five-frame jobs under sampled process-tree and host-pressure guards.

| Workload | Pipeline wall | Whole runner wall | Sampled tree peak | GPU frames | Readback bytes |
| --- | --- | --- | --- | --- | --- |
| 1080p default | 4,986.6 ms | 12.016 s | 328.7 MiB | 5 | 41,472,000 |
| 4K default | 3,928.0 ms | 8.578 s | 613.8 MiB | 5 | 165,888,000 |
| 4K full decode | 9,692.1 ms | 18.047 s | 696.4 MiB | 5 | 165,888,000 |

The runner wall includes fixture generation. The inner process samples
its own working set separately. The external sampler includes descendants
and can double-count shared pages. These single cold runs have different
startup costs and host pressure. They establish neither a speed ranking
nor a stable latency distribution. GPU residency and adapter identity
were unobserved. Long and multilayer 4K workloads remain unqualified.
