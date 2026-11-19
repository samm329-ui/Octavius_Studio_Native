# 4K Headless Preview A/B — Phase 1/2 (2026-11-18)

Isolated, opt-in harness: `apps/desktop/src-tauri/src/tests/ab_4k_preview.rs`
(`#[ignore]`; not part of the normal suite). Both sides ran the **same binary
source for the harness**, same media, edge, frame count, run count and release
profile. Conditions: original 3840×2160 media
(`project-d90e4ec2b408425281075/assets/d8f05b2076e5b29c.mp4`), `OCTAVIUS_AB_EDGE=960`
(decode clamp), 40 frames × 5 runs = 200 samples per side, 30 fps timeline,
480×270 delivered frame. Raw outputs: `ab4k-head2.out` and `ab4k-current2.out`.

Baseline side: detached worktree at committed **HEAD `10eaf8c60`**.
Current side: the working tree containing Phase 1/2 changes.

## Measured results (p50 / p95, microseconds)

| Stage | HEAD p50 | HEAD p95 | Current p50 | Current p95 |
|---|---:|---:|---:|---:|
| Render total | 8,596 | 28,227 | 5,183 | 1,647,244* |
| — decode (media) | 833 | 7,531 | 495 | 1,641,888* |
| — composite | 4,868 | 14,162 | 3,012 | 5,667 |
| **Live peek (memo path)** | **986** | **2,548** | **535** | **1,068** |
| Tap copy (`tap`) | 61 | 223 | 55 | 184 |
| **Tap snapshot (readback)** | **140** | **324** | **0** | **0** |
| ORPV message copy | 169 | 620 | 125 | 253 |
| Delivery total | 674 | 2,214 | 344 | 625 |

\* Current's p95 is dominated by a few ~1.6–1.9 s decode episodes (ffmpeg
spawn/restart), not by steady-state frames. Those episodes are a harness
artifact — see Limitations.

Frames delivered: 200/200 on both sides; coalesced drops 0; max ring ready 0.
Copied bytes through the ORPV sink: 98.9 MiB on both sides (identical payload).

## What this actually demonstrates

1. **Phase 2 change 2 (live-hit memo clone removal) is measured**: the live peek
   path drops from 986 µs to 535 µs p50 (−46%) and 2,548 → 1,068 µs p95 (−58%).
   This is the exact call site (`StreamingVideoProvider::try_peek_frame`) where
   the full-frame memo clone was removed.
2. **Phase 2 change 3 (Arc tap snapshot) is measured**: analysis readback
   snapshot goes from 140 µs p50 to ~0 µs — the deep RGBA copy is gone.
3. The remaining p50 differences (render, decode, composite, ORPV copy) are
   **not attributable solely to my changes**: HEAD lacks pre-existing
   uncommitted decoder improvements already in the working tree (probe cache in
   `decoder/ffmpeg.rs`, per-tick decode-edge clamp in `preview_loop/render.rs`,
   HW-accel opt-in in `streaming/process.rs`). The comparison is "committed
   baseline vs full working tree", not "my patch only".
4. **Phase 1's startup changes are not exercised by this harness** (it does not
   call `app.rs::run`). They remain evidenced only by the release captures in
   `PREVIEW_PHASE1_STARTUP_OPTIMIZATION_REPORT.md`.

## Explicitly UNMEASURED (not estimated)

- WebView2 paint, frontend GPU upload, end-to-end first-present time.
- CPU/GPU utilisation; allocation count; total copy volume outside the
  instrumented ORPV sink.
- `PreviewTiming.readback_us` reads 0 on both sides in this path — the GPU→CPU
  readback cost is not separately attributed by this harness (likely folded
  into composite/render). No readback claim is made from these numbers.
- Effect/mask/transition/transform/blend parity (no visual comparison was run).

## Limitations / validity warnings

- The harness issues an explicit `try_get_frame_for("", t)` peek **and** the
  renderer independently requests frames from the same provider. Production's
  live worker does not double-request in this way. In the current tree, where
  the memo no longer absorbs the duplicate request, this produced a few
  multi-second ffmpeg spawn/restart episodes, inflating p95/mean and total wall
  time (current 45.4 s vs HEAD 6.1 s). That wall-clock difference is therefore a
  harness artifact and **must not** be read as a throughput regression.
- Because of the above, only the two directly instrumented call sites (peek,
  tap snapshot) support a causal claim. The A/B does not yet establish the
  end-to-end frame-budget verdict.
- Single machine, single media, single capture per side; repeated frames within
  a run give the p50/p95 above, but run-to-run variance is not characterised.

## Harness invocation (reproducible)

```
OCTAVIUS_AB_MEDIA=<3840x2160.mp4> OCTAVIUS_AB_EDGE=960 \
OCTAVIUS_AB_FRAMES=40 OCTAVIUS_AB_RUNS=5 \
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --release --lib \
  ab_4k_live_path -- --ignored --nocapture
```

## Conclusion

The headless A/B verifies the two structural Phase 2 copy reductions at their
exact call sites and marks everything it cannot see as unmeasured. It does **not**
replace the GUI 4K A/B in the acceptance gates for startup-to-first-present,
frontend latency, utilisation and visual parity. The architecture remains
unchanged; no shared-texture work was introduced.
