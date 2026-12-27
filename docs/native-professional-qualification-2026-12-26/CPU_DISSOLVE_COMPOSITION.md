# Cross-dissolve composition

**Defective** The current-source CPU monitor route darkens the outgoing contribution for two opaque synthetic clips. The [probe](verify-transition-roundtrip.rs) supplies solid red and blue frames at 64×36, evaluates at 1,875 ms, and renders through `render_monitor_with_providers`. The [log](transition-pixel-roundtrip.log) records center pixels before and after a duration edit. Reopened pixels match the edited pixels exactly.

| Duration | Progress | Linear-light dissolve reference RGBA | CPU monitor RGBA |
| --- | --- | --- | --- |
| 1,000 ms | 0.375 | 207, 0, 165, 255 | 168, 0, 165, 255 |
| 500 ms | 0.25 | 225, 0, 137, 255 | 198, 0, 137, 255 |

The reference is the linear-light interpolation specified by the renderer's `mix_linear` contract. The evaluator supplies outgoing opacity `1-p` and incoming opacity `p`. The CPU monitor renders the two as ordinary source-over layers. With red below blue on opaque black, the red contribution becomes `(1-p)²` and blue remains `p`. Encoding those linear values to sRGB predicts the observed red values within rounding. The first demonstrated mismatch is composition of the evaluated layers. The source paths are `rust/export/crates/evaluation/src/transition_eval.rs`, `renderer/src/timeline/core.rs` and `renderer/src/timeline/composite/media.rs`.

At progress 0.25, two identical white inputs produced [233, 233, 233, 255] in the CPU monitor. The linear reference remains white. This isolates the darkening without relying on a difference between the source colors.

The [isolated GPU shader comparison](transition-gpu-comparison.log) returned the reference values at both progress positions, within the two-code-value tolerance. Run the PowerShell runner with `-Gpu` to reproduce it. The GPU probe uploads the same synthetic inputs directly and reads back the transition output.

The [decoded export check](dissolve-export.log) also found excess attenuation. It encoded 96 frames from tagged BT.709 YUV444 FFV1 sources and decoded frame 45 at 24 fps, corresponding to 1,875 ms. The decoded source center values were [255, 1, 0] and [1, 0, 255]. The linear-light reference was [225, 1, 137], the layered reference [198, 1, 137], and the decoded H.264 result [196, 0, 135]. The maximum channel differences were 29 and 2 respectively. Run `run-dissolve-export.ps1` to reproduce the comparison.

The [single-frame export trace](dissolve-single-backend.log) records one GPU frame in the actual export. A separately reconstructed evaluation and render with the same state and source files produced opacities 0.75/0.25, no transition kind, a graph with two normal composite layers, and pre-encoder pixels [198, 1, 137, 255]. The first demonstrated contract divergence is the evaluation-to-graph representation of a paired dissolve as two independent opacity layers. The reconstruction matches the decoded export within codec tolerance. The graph was reconstructed alongside the job, so the job's exact intermediate pixels were not intercepted. Run with `-Single` for the trace.

The source explains the routing. `evaluation/src/transition_eval.rs:689–749` stamps opacity for BETWEEN dissolves. `render-graph/src/builder.rs:96–119` uses effective opacity and only enters the paired transition path when `transition_kind` is set. The isolated GPU kernel therefore does not qualify the graph chosen for this fixture.

The [FP16 quality run](dissolve-fp16-single.log) produced the same reconstructed delivery pixels and decoded H.264 values as the RGBA8 run. It used one GPU frame and the same two-layer graph. The `-Single -Quality` options reproduce this result. The export delivery still converts to RGBA8.

The same runner with `-Rgb` reproduces a separate [RGB FFV1 rejection](dissolve-rgb-source-rejection.log). The native export rejects the source matrix tag `gbr` at frame zero. The color matrix parser in `color/src/lib.rs` recognizes YUV matrices, and `decoder/src/frame.rs` rejects unsupported tags before rendering. Qualify RGB identity interpretation using the actual pixel layout and range, then retain fail-closed handling for genuinely unsupported metadata. This does not establish that every RGB codec is rejected.

The proposed correction is to give the pair a single transition composition contract, including premultiplied alpha and interaction with lower layers. Compare opaque, translucent and identical inputs at matched progress on CPU, GPU, preview and export before changing the routing. No application code was changed.
