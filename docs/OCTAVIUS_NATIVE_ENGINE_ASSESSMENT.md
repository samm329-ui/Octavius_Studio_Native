# Octavius Native Engine — Mercury-Equivalent Core Assessment

**Date:** 2026-12-25  
**Repository:** `D:\Octavius_Studio_Native`  
**Branch:** `production-readiness`  
**Current HEAD inspected:** `b48757c94` (plus uncommitted working-tree changes)  
**Primary inputs:** `docs/master-system-reconstruction-2026-12-24/MASTER_SYSTEM_DIAGRAM.html`, embedded `system-model.json`, `graft/`, current source, and existing performance/OAMR audit reports.

> This is a static assessment of source, architecture model, and existing reports. It is not a fresh runtime benchmark.

---

## 1. Short Answer

**No:** there is no single component in the repository packaged and named like Adobe Mercury.

**Yes:** there is a genuine Mercury-equivalent architecture underneath — the native Rust playback, preview, evaluation, rendering, caching, resource-governance, audio, and export stack. It has real architectural leverage, but it is not yet unified enough or benchmark-proven enough to claim Mercury-level parity.

**Working name / positioning:** **Octavius Native Engine** — a Rust-native, GPU-accelerated, memory-aware playback, rendering, and export core.

---

## 2. What the Master Diagram Shows

The generated `MASTER_SYSTEM_DIAGRAM.html` model (audit HEAD `580b2983c`, 2026-12-24) contains:

- **44 regions**
- **590 nodes**
- **564 edges**
- **570 confirmed**, 6 gated, 5 partial, 5 declared-unused, 4 dead nodes

There is no single “engine” box. The engine analogue is spread across these regions:

| Region group | Regions |
|---|---|
| Preview and delivery | `sh-preview`, `sh-delivery`, `sh-preview-cache` |
| Engine playback and audio | `pb-engine`, `pb-audio` |
| Decode and media providers | `me-decode`, `me-providers` |
| Evaluation and rendering | `ev-core`, `rg-graph`, `rd-cpu`, `gpu-exec` |
| Export runtime | `ex-runtime`, `ex-audio`, `ex-encode`, `ex-preflight` |
| Resource governance and caches | `rs-oamr`, `rs-caches` |

This is why the engine is easy to miss: architecturally it exists across many regions, but visually and narratively it has not been grouped as one named core.

---

## 3. Actual Architecture

```mermaid
flowchart TB
    UI["React / Tauri UI<br/>WebGPU canvas or opt-in native surface"]

    subgraph PREVIEW["Native Preview Runtime (Tauri shell)"]
        CLK["PlaybackClock<br/>8 ms tick"] --> SCHED["FrameScheduler<br/>newest-wins + latency lead"]
        SCHED --> SNAP["SnapshotCache<br/>stale-while-revalidate"]
        SNAP --> FAST["FastPath<br/>single-video plan"]
        SNAP --> RP["RenderPipeline<br/>GPU first, CPU fallback"]
        RP --> RING["PreviewRing<br/>4-8 slots"]
        RING --> DEL["Delivery worker<br/>deadline drop/hold + backpressure"]
        GOV["Quality governor<br/>1.0 -> 0.75 -> 0.55 -> 0.4"] -.-> RP
        PCACHE["Persistent preview cache<br/>bake/reader workers"] -.-> RING
        DECPRE["GStreamer preview decoder"] --> RP
        FC["FrameCache<br/>60 frames / 128 MiB default"] --> RP
    end

    subgraph RENDER["Shared Render Core (rust/export)"]
        EVAL["ner-evaluation<br/>SceneIR + interval index + keyframes/effects/text"]
        RG["ner-render-graph<br/>typed DAG, 14 node kinds"]
        GPU["ner-gpu / wgpu<br/>WGSL, FP16 path, texture pool, batched encoder"]
        CPU["ner-renderer / TimelineRenderer<br/>CPU mirror and fallback"]
        EVAL --> RG
        RG --> GPU
        RG --> CPU
    end

    subgraph RESOURCE["Resource Core"]
        OAMR["OAMR pressure authority<br/>Normal / Elevated / Critical<br/>14 tracked subsystems"]
        OAMR -.-> FC
        OAMR -.-> PCACHE
        OAMR -.-> GPU
    end

    subgraph EXPORT["Export Runtime"]
        PRE["Preflight"] --> DECEXP["FFmpeg streaming decode"]
        DECEXP --> EVAL
        GPU --> MUX["FFmpeg mux / encode"]
        CPU --> MUX
        MUX --> VAL["Validation"] --> PROMOTE["Atomic promote"]
    end

    UI <--> DEL
    UI -.->|commands / revisions| PREVIEW
```

---

## 4. Existing Mercury-Like Capabilities

| Pillar | What exists | Evidence |
|---|---|---|
| **GPU-first rendering with CPU fallback** | `ner-gpu` executes a typed render graph through `wgpu` with inline WGSL, FP16 linear path, pooled textures, and single-command-encoder batching. `ner-renderer` provides the CPU compositor/fallback. | `rust/export/crates/gpu/src/executor/core.rs`, `passes.rs`; `rust/export/crates/renderer/src/pipeline.rs` |
| **Playback scheduling** | `PlaybackClock` ticks at 8 ms; newest-wins `FrameScheduler`; 4–8 slot `PreviewRing`; measured latency lead capped at 4 frames; deadline-based drop/hold delivery; 500 ms preroll. | `apps/desktop/src-tauri/src/playback_clock.rs`; `preview_pipeline/`; `preview_loop/` |
| **Adaptive quality** | Frame-rate governor steps preview raster scale through `1.0 → 0.75 → 0.55 → 0.4` to protect frame rate instead of dropping frames. | `apps/desktop/src-tauri/src/preview_loop/governor.rs` |
| **Compiled fast path** | `octavius-playback::fast_path` compiles a single-video fast plan and dissolves after 30 misses. | `rust/engine/crates/octavius-playback/src/fast_path.rs` |
| **Layered caching** | RAM `FrameCache`; GPU texture pool; GPU last-good media; temporal frame cache; decoded audio cache; persistent content-addressed preview artifact cache with bake/reader workers and a 10 GiB default store. | `rs-caches` model region; `octavius-preview-cache`; `preview_render/` |
| **Memory-aware execution (OAMR)** | OS headroom sampling every 500 ms; Normal/Elevated/Critical pressure tiers with hysteresis; 14 tracked memory subsystems; admission control; registered reclaimers plus owner-side eviction; pressure-scaled budgets; machine memory/CPU profile. | `rust/export/crates/protocol/src/resource_pressure.rs`; `apps/desktop/src-tauri/src/resource_governor.rs` |
| **Audio engine** | `AudioSession` with lock-free SPSC `PcmRing`, 128-frame blocks, parameter mailbox, shared `cpal` WASAPI output, A/V drift correction, 31 DSP plugins, and a separate export mixer/DSP chain. | `rust/engine/crates/octavius-playback/src/audio_session.rs`; `rust/export/crates/audio/` |
| **Shared render semantics** | Preview and export both use the `ner-evaluation` → render graph → `ner-gpu` / `ner-renderer` core. Export adds preflight, validation, and atomic promotion. | `rust/export/crates/runtime/src/pipeline.rs`; `rust/export/crates/evaluation/` |
| **Authoritative native core** | Rust owns project state, playhead, persistence, history, and rendering inputs; React is an optimistic UI mirror and program-monitor canvas. | `octavius-app`, `octavius-playback`, Tauri `AppState` |

---

## 5. What Prevents a “Mercury Equivalent” Claim Today

| Gap | Current reality |
|---|---|
| **Decode path is not unified** | Preview uses GStreamer (`media_providers/slots.rs`); export uses FFmpeg streaming providers (`asset_store.rs`). Hardware decode is not the default and there is no zero-copy GPU decode path. |
| **Default preview still crosses the GPU/WebView boundary** | Live preview exits the native renderer through readback and WebView transport, then uploads into WebGPU/WebGL. A direct native Win32/wgpu swapchain exists, but is opt-in through `OCTAVIUS_NATIVE_PREVIEW_SURFACE=1`. |
| **Export is not pipelined and pays cold GPU init** | `run_export_job` constructs a new `RenderPipeline::with_backend_profile` per job and runs a sequential frame loop. Preview has a shared warm GPU device; export does not yet reuse it. |
| **Encoding is external** | Real encoding/muxing runs through an FFmpeg child process. `VideoEncoderBackend` has zero implementations. |
| **GPU coverage is partial** | Only a subset of effects and transitions have GPU implementations. Example: 23 GPU-capable effects in the editor list; 48 GPU-supported transition kinds versus 121 CPU-implemented transition kinds. |
| **Audio is split** | Live playback uses `AudioSession`; export uses `AudioMixer`/racks. Export pre-pass and long-form audio qualification remain active workstreams. |
| **Performance evidence is incomplete/stale** | The 2026-12-23 release baseline measured 720p multilayer export at ~40.5 ms/frame (~24.7 fps) on the GTX 1650 test laptop, dominated by CPU↔GPU transfers. Pooling/batching and the 4K validation fix landed afterward, but fresh release benchmarks were blocked by low free RAM. |
| **Long-form qualification missing** | Four-hour playback/export is still unqualified. The 2,640-clip fixture exposes per-edit snapshot fallback costs and decoder scaling limits at high concurrent stream counts. |

### On the 2026-12-23 baseline specifically

- The baseline predates the current GPU pooling/batching and 4K validation changes.
- The 4K validation failure was fixed on 2026-12-24 (`414793148`) by decoding validation frames at exact export resolution, with 1440p/4K unit coverage.
- OAMR Phase 0/1 correctness work fixed resource safety and subprocess issues, but the Phase 0/1 reports explicitly state release benchmark qualification was **blocked** by free physical RAM below 3.0 GiB.
- Therefore the measured 24.7 fps figure should be treated as **historical baseline**, not the current engine's final performance number.

### On the native presentation A/B

The 2026-11-21 native-surface experiment (debug build, 320×240 fixture, Intel UHD integrated GPU) showed:

- Frame total p50: 52.9 ms → 31.3 ms (−41%)
- Achieved FPS p50: 5.61 → 7.77 (+38%)
- Readback: 6.4 ms p50 → 0
- ORPV IPC bytes: ~7 MB → 0
- Cost: +74 MB working set, higher decoder underrun pressure
- Limitation: overlays intentionally withheld while native surface is active

This proves the transport direction is real, but it is not a release-scale or discrete-GPU result, and the flag remains off by default.

---

## 6. Positioning as a Core Feature

**Yes**, depict it as a core feature — as an architecture/product pillar, not as a vague performance claim.

### Recommended framing

> **Octavius Native Engine** — a Rust-native, GPU-accelerated, memory-aware playback, rendering, and export core that keeps editing responsive, degrades deliberately under pressure, and keeps preview and export on the same rendering contract.

### Strongest differentiators

1. **Deadline-aware playback** — latency lead, newest-wins scheduling, deadline drop/hold, and adaptive raster scale.
2. **OAMR resource governance** — predictable behavior on 8–16 GB machines and long projects; this is more distinctive than “GPU acceleration” alone.
3. **GPU render graph with deterministic CPU fallback** — `wgpu` instead of a single vendor API, with explicit fallback behavior.
4. **Shared preview/export evaluation and rendering contracts** — fail-closed preflight and validation, not just a playback shortcut.

### Claims to avoid until proven

- “Mercury-class performance”
- “Zero-copy preview” (the default path is not zero-copy; the native surface still does a GPU→GPU blit)
- “Hardware-decoded playback”
- “Full GPU acceleration of all effects”
- “4K/4-hour ready” without fresh release measurements

---

## 7. Proof Checklist Before Making It a Headline Feature

1. **Default-on zero-readback presentation** — graduate the native surface or equivalent, with overlays and guide composition working.
2. **Unify or justify decode** — remove the preview/export decode split or document it with measured trade-offs; add zero-copy GPU decode where it pays.
3. **Pipeline export and share the warm GPU device** — eliminate per-job cold init and overlap decode/render/mux.
4. **Fresh release-benchmark scorecard** on target hardware:
   - 1080p60 and 4K60 multitrack, long-GOP media
   - scrub/seek p95 latency
   - export fps
   - peak memory vs OAMR ceiling
   - cache hit rate
   - 4-hour stability
   - CPU-only fallback behavior
5. **Expand GPU effect/transition coverage** or make CPU fallback cost visible per-effect.
6. **Qualify audio long-form behavior** across seek, split, effects, and export.

---

## 8. Diagram Improvement

The master diagram currently shows the engine as many separate regions. A useful next step is one overlay grouping:

`sh-preview` + `sh-delivery` + `sh-preview-cache` + `pb-engine` + `pb-audio` + `me-decode` + `me-providers` + `ev-core` + `rg-graph` + `rd-cpu` + `gpu-exec` + `ex-runtime` + `ex-encode` + `rs-oamr` + `rs-caches`

...into a single **Octavius Native Engine** frame, with status badges:

- **Active by default** — e.g. evaluation, GPU/CPU renderer, OAMR, scheduling, audio session
- **Opt-in / not yet default** — native preview surface, hardware decode
- **Partial / CPU-mostly** — GPU effect/transition coverage
- **Needs qualification** — 4K, 4-hour, release performance, long-form audio

---

## 9. Bottom Line

Octavius already has the substance of a native performance engine, not merely a collection of optimizations. Its strongest original idea is a **memory-aware, deadline-driven native rendering runtime** — especially OAMR plus adaptive preview scheduling. Its weakness is that the capabilities are not yet unified into one visible, measured, named system.

Treat **Octavius Native Engine** as an existing architecture that must be hardened, measured, and packaged — not as something that still needs to be invented, and not yet as a proven Mercury competitor.
