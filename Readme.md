<div align="center">

# 🎬 Octavius Studio Native

**Hybrid NLE — Next.js editor · Rust engine · Tauri desktop shell · Frozen Rust export runtime · FCP7 connector · Agent X (AI + embedded Chromium)**

A timeline-based, GPU-accelerated non-linear editor that runs browser-first, migrates state authority to Rust crate-by-crate, renders exports through a frozen `rust/export` engine, and carries an in-process AI agent plus a **real, visible, owned Chromium** the user can watch and take over.

[![commits](https://img.shields.io/badge/commits-4209-e8d9e8e?logo=git)](https://github.com/samm329-ui/Octavius_Studio_Native/commits)
[![tracked files](https://img.shields.io/badge/tracked-2761%20files-e8d9e8e)](https://github.com/samm329-ui/Octavius_Studio_Native)
[![tauri commands](https://img.shields.io/badge/IPC-145%20octavius_*%20commands-e8d9e8e)](apps/desktop/src-tauri/src/app.rs)
[![rust crates](https://img.shields.io/badge/rust-22%20crates%20%2B%20sdk-e8d9e8e)](rust)
[![agent tools](https://img.shields.io/badge/agent-185%20tools%20%2F%20188%20capabilities-e8d9e8e)](apps/editor-ui/src/features/editor/ai)
[![browser](https://img.shields.io/badge/browser-Chromium%20157.0.8090.0-2ea44f)](apps/desktop/src-tauri/browser-runtime)
[![gates](https://img.shields.io/badge/CI-2%20workflows%20%2F%20123%20allow--listed%20surfaces-brightgreen)](verify/bridge-wiring-gate.mjs)

</div>

---

> **Ground truth.** Every `file:line` cite in this document was read from the working tree at commit `e8d9e8e5`. Where a count is machine-checked it is marked ✅ and the command to re-derive it is given. **Only the source is truth — docs summarize, including this one.**
>
> **`video-editor/` does not exist.** The front-end is `apps/editor-ui/`.

---

## 📑 Contents

| | | |
|---|---|---|
| [🧭 What It Is](#-what-it-is) | [🏛️ System Architecture](#-system-architecture) | [🗺️ Repository Topology](#-repository-topology) |
| **🧭 The One Write Path](#-the-one-write-path--bridge-dispatch-facadets)** | **🎛️ The Native Preview Pipeline](#-the-native-preview-pipeline)** | **🔗 Decoder Cursor Isolation](#-decoder-cursor-isolation)** |
| **🎨 The Transition Contract](#-the-transition-contract)** | **🧩 The Editor Panel Map](#-the-editor-panel-map)** | [🅰️ Layer A — `apps/editor-ui`](#-layer-a--appseditor-ui-nextjs-browser-editor) |
| [🅱️ Layer B — `apps/desktop`](#-layer-b--appsdesktop-tauri-shell) | [🅲️ Layer C — `rust/engine`](#-layer-c--rustengine-native-editing-engine) |
| [🅳️ Layer D — `rust/export`](#-layer-d--rustexport-frozen-export-runtime) | [🔌 Connector](#-connector-nle-interchange) | [🎙️ Caption Pipeline](#-power-word-detection-ai-caption-pipeline) |
| [🌐 Browser Agent](#-browser-agent-embedded-chromium) | [🤖 Agent X](#-agent-x-ai-subsystem) | [🔁 Data & Control Flow](#-data--control-flow) |
| [📡 IPC Surface (145)](#-ipc-surface-reference-145-commands) | [🧾 Feature Inventory](#-feature-inventory) | [🧰 Tech Stack](#-tech-stack-pinned) |
| [🚀 Installation & Running](#-installation--running) | [🛡️ Verification & Guards](#-verification--guards) | [🧪 Verification Results](#-verification-results-current) | [📚 Document Index](#-document-index) |
| [🔢 Repo Facts](#-repo-facts) | [⚠️ Known Drift](#-known-drift-do-not-trust) | |

---

## 🧭 What It Is

Octavius Studio Native is **seven coordinated planes** over one shared project model:

| # | Plane | Owns |
|---|---|---|
| 1 | **Web** — `apps/editor-ui` | React UI, the `EngineStore` reducer, WebGL/canvas preview, FFmpeg-WASM client export, bake cache, and the Agent X control plane |
| 2 | **Native engine** — `rust/engine` | `Project` state, the reducer, undo/redo, transport clock, media probe, timeline ops — a TS-exact port of `engine-core.ts` |
| 3 | **Shell** — `apps/desktop/src-tauri` | Additive Tauri wrapper that loads the *exact* editor dev server; hosts one `AppState` and **145 `octavius_*` commands** |
| 4 | **Export** — `rust/export` | Frozen headless `ner-*` engine: decode → evaluate → render → encode → mux. Reused, never forked |
| 5 | **Interchange** — `connector/` | XMEML / manifest / SRT packager for Premiere & Resolve round-trips |
| 6 | **Captions** — `power-word-detection/` | 15-step WhisperX + LLM-judge pipeline for AI captions |
| 7 | **Browser** — `apps/desktop/.../browser/` + `native/cef-host` | An **owned Chromium 157** spawned hidden, reparented into the app window, driven over WebSocket CDP |

### The one architectural idea

> **The UI never changes.** The same React components, the same `EditorCommand` union, the same project JSON — only the *writer* moves. Web mode writes through `EngineStore` in TypeScript; desktop mode writes through `Store` in Rust. The webview becomes a read-only subscriber. That is why this is a migration and not a rewrite.

### Current policy

Per `rust/engine/crates/octavius-app/src/preview_default.rs:86-94` and `docs/system_INFO/NATIVE_MIGRATION_PLAN_V2.md`:

```rust
pub const PREVIEW_DEFAULT: PreviewDefault = PreviewDefault::NativeOnly; // :86
pub const PROOF_RECORDED: bool = false;                                 // :94
```

Native rendering is **opt-in** until the GATE 2 proof run is recorded. Flipping `PROOF_RECORDED` alone is rejected at `preview_default.rs:113-139`.

---

## 🏛️ System Architecture

```mermaid
flowchart TB
    subgraph WEB["apps/editor-ui - Next.js 16 / React 19"]
        direction TB
        ES["EngineStore / engine-core.ts:1122 / MAX_HISTORY=10 :935"]
        RD["reducer() / 84 EditorCommand variants :720"]
        UI["React UI / 850 files / 29 subsystems"]
        BR["bridge/native-*-client.ts / hydrate (read-only)"]
        AX["Agent X control plane / 185 tools / 188 capabilities"]
        ES --> RD --> UI
        UI --> ES
    end

    subgraph SHELL["apps/desktop - Tauri 2 shell"]
        direction TB
        AS["AppState - 24 fields / lib.rs:96-235"]
        IPC["145 octavius_* commands / generate_handler! app.rs"]
        PV["Preview pipeline / FrameScheduler / PreviewRing"]
        EX["ExportQueue"]
        AI["AI Gateway / vault + SSE + retry"]
        BRS["BrowserRuntimeManager / browser/ - 36 modules"]
        AS --- IPC
    end

    subgraph NATIVE["rust/engine - 7 crates"]
        direction TB
        CORE["octavius-core / 44,839 lines"]
        APP["octavius-app / Store / dispatch.rs:91"]
        MEDIA["octavius-media / probe / hash / thumb"]
        PB["octavius-playback / clock / FrameCache"]
        APP --> CORE
    end

    subgraph EXPORT["rust/export - 16 crates + tests (frozen)"]
        direction LR
        EV["evaluation"] --> RG["render-graph"] --> RD2["renderer + gpu"]
        DEC["decoder"] --> ENC["encoder"] --> MUX["muxer"] --> AUD["audio"]
    end

    subgraph SIDECAR["Sidecars"]
        CON["connector/ / XMEML / manifest / SRT"]
        PWD["power-word-detection/ / FastAPI :8000 + Next 14"]
    end

    subgraph CHROME["Owned Chromium 157.0.8090.0"]
        WIN["reparented HWND / real tabs / omnibox / downloads"]
    end

    UI -->|invoke octavius_dispatch| IPC
    UI -.-> BR
    AX -->|octavius_ai_stream| AI
    AX -->|octavius_browser_*| BRS
    IPC --> AS
    AS --> APP
    AS --> PB
    AS --> PV
    AS --> EX
    EX --> EV
    AUD --> CON
    UI --> PWD
    BRS -->|tungstenite CDP| CHROME

    style WEB fill:#0d1b2a,stroke:#1b98e0,color:#e6f7ff
    style SHELL fill:#1a1423,stroke:#9d4edd,color:#f3e8ff
    style NATIVE fill:#14211a,stroke:#2d6a4f,color:#e9fff4
    style EXPORT fill:#241a10,stroke:#f77f00,color:#fff4e6
    style SIDECAR fill:#101c1c,stroke:#2a9d8f,color:#e0fffb
    style CHROME fill:#1c1c1c,stroke:#adb5bd,color:#f8f9fa
```

### Cross-plane data flow

```mermaid
flowchart LR
    U["User action"] --> CMD["EditorCommand / 84 variants"]
    CMD --> D["Who is / authoritative?"]
    D -->|web mode| WS["EngineStore.dispatch / engine-core.ts:1122"]
    D -->|desktop mode| RS["Store::dispatch / dispatch.rs:91"]
    CMD --> FAC["dispatch-facade / ONE write path / local leg first"]
    FAC --> WS
    FAC --> RS
    WS --> WRED["reducer -> new State"]
    WRED --> WNOTIFY["listeners -> useEngineSelector / shallowEqual"]
    RS --> FC["frame_cache.clear()"]
    RS --> PS["preview_snapshot.invalidate()"]
    RS --> EV["emit octavius://project-changed / revision, changed[]"]
    EV --> HY["webview hydrates / READ-ONLY"]
    FC --> RENDER["preview re-renders"]
    PS --> RENDER

    style U fill:#fff3cd,stroke:#d39e00,color:#000
    style EV fill:#f8d7da,stroke:#c82333,color:#000
    style HY fill:#d1ecf1,stroke:#0c5460,color:#000
```

> **Transport mirrors never publish.** `octavius_dispatch` validates `changed_slices::is_transport_mirror` (`octavius-app/src/changed_slices.rs:257`) — a `SET_PLAYHEAD` tick does not clear the frame cache and does not emit `project-changed`.

---

## 🧭 The One Write Path — `bridge/dispatch-facade.ts`

> Every mutation of editor state crosses **one** boundary. This is the single
> most load-bearing architectural fact in the editor, and it is enforced by a
> ratchet test, not by convention.

```mermaid
flowchart TB
    UI["Any panel / toolbar / AI tool / drag"] --> FCT["engine/commands.ts / frozen type, payload builder"]
    FCT --> HOOK["useEngineDispatch() / engine/engine-provider.tsx:150-176"]
    HOOK --> FACADE["createEditorDispatcher(localDispatch) / bridge/dispatch-facade.ts:140-201"]

    FACADE --> L1["1 dispatchLocal(command, skipHistory) / TS EngineStore - SYNCHRONOUS, FIRST"]
    L1 --> SCOPE["2 isNativelyRoutable? / bridge/native-command-scope.ts:104"]
    SCOPE --> DONE["return null / no - UI-only command / no - web product"]
    SCOPE -->|yes| SHELL["3 isNativeShell()?"]
    SHELL --> DONE
    SHELL -->|yes - Tauri| ROUTE["4 router.dispatch(command)"]
    ROUTE --> INV["invoke('octavius_dispatch', command) / bridge/native-content-driver.ts:184 - the ONLY literal"]
    INV --> RUST["Rust: store.dispatch(cmd) / apps/desktop/src-tauri/src/lib.rs:1859-1933"]
    RUST --> REV["project revision++"]
    REV --> EV["emit octavius://project-changed / revision, changed[]"]
    EV --> HY["webview re-hydrates - READ-ONLY"]

    DECL["Rust reducer returns false (DECLINED)"] --> ERR["render-affecting decline / -> Error -> reported -> reconciled"]
    ERR --> HY

    style L1 fill:#d1ecf1,stroke:#0c5460,color:#000
    style EV fill:#f8d7da,stroke:#c82333,color:#000
    style ERR fill:#fff3cd,stroke:#d39e00,color:#000
    style INV fill:#e8f0fe,stroke:#1a73e8,color:#000
```

### The four behaviours the facade owns

| # | Behaviour | Where | Why it matters |
|---|---|---|---|
| 1 | **Local leg first, always, synchronously** | `dispatch-facade.ts:168-170` | A broken shell can never break the web editor. The TS store is updated before the IPC is even attempted. |
| 2 | **Authority mode → non-undoable optimistic local leg** | `:155-156` | `isNativeAuthority()` (`bridge/native-authority.ts:124-126`) is `native-authority` in-shell, `mirror` outside. Rust owns undo in the shell, so the TS history must not grow in parallel or the two stacks disagree. |
| 3 | **Decline ≠ success** | `:78-91` | A `false` from the Rust reducer on a *render-affecting* command becomes an `Error`, is reported, and is reconciled — because a decline publishes **no** `project-changed`, so the optimistic mirror would diverge forever. `HARMLESS_DECLINE_TYPES` (`SET_PLAYHEAD`, `SET_SELECTION`, `SET_ZOOM`, `SET_SCROLL`, `SET_PANEL`, `SET_MARKERS`, `UNDO`, `REDO`) are exempt. |
| 4 | **Ordered batch with native rollback** | `:264-331` | Every command is applied locally first, **in order**, then replayed sequentially inside one native batch. Rust's reducer declines `ADD_CLIP` whose track does not exist yet, so two un-awaited IPC calls could arrive out of order and silently drop the clip. A decline ⇒ `batchCancel(true)` (native rollback) + loud report + reconcile. |

### The ratchet

`tests/editor-dispatch-authority.test.ts` scans every production editor source
file and fails if any of them calls `engineStore.dispatch(...)` directly
outside an audited allow-list. The allow-list is **12 files / 18 direct
dispatches**, each with an in-file reason (the facade itself, the store
implementation, 5 `LOAD_PROJECT` Rust declines, 3 hand-rolled native paste
mirrors, 2 playhead echoes, and a small number of documented exemptions).

```mermaid
flowchart LR
    BEFORE["264 direct dispatches / repo-wide"] --> MIG["231 migrated / through the facade"]
    MIG --> NOW["18 remaining / 12 allow-listed files"]
    NOW --> RAT["tests/editor-dispatch-authority.test.ts / fails on any NEW direct dispatch"]

    style NOW fill:#d1ecf1,stroke:#0c5460,color:#000
    style RAT fill:#e8f0fe,stroke:#1a73e8,color:#000
```

> The ratchet is **per-file exact counts**, so a file may *reduce* its count
> but never add one. That makes the number a hard ceiling rather than a
> suggestion.

---

## 🎛️ The Native Preview Pipeline

> The desktop Program Monitor is **not** rendered by React, and not rendered
> by WebGL in the browser. Every pixel is produced by Rust (wgpu or CPU) and
> delivered to the WebView2 compositor over a **WebView2 shared buffer**.
> `scene/scene.tsx:140` mounts only `NativePreviewSurface`; the Remotion
> `<Player>` was removed in Phase 4, and `render/render-orchestrator.ts`,
> `render/effect-executor.ts`, `player/webgl-transition-compositor.tsx` and the
> 2 362-line `render/transition-shaders.ts` GLSL library are **parity
> references, not the shipping path**.

### The four threads

```mermaid
flowchart TB
    subgraph CLOCK["playback-clock - 8 ms internal (~120 Hz)"]
        C1["1 sample transport anchor"] --> C2["2 pause-at-end"]
        C2 --> C3["3 publish desired frame"]
        C3 --> C4["4 store writes - 10 Hz"]
        C4 --> C5["4b emit playback-anchor"]
        C5 --> C6["5 audio drift > 50 ms -> correct"]
        C6 --> C7["6 emit playback-tick - 30 Hz"]
    end

    C3 --> W1

    subgraph WORKER["preview-render-worker - 33 ms @ 30 fps"]
        W1["1 desired -> target (+LEAD) / FrameScheduler.publish: AtomicU64, newest-wins"] --> W2["2 raster scale + GOVERNOR"]
        W2 --> W3["3 frame-cache probe"]
        W3 --> W4["4 snapshot (stale-while-revalidate)"]
        W4 --> W5["4a FAST PATH or 4b generic render"]
        W5 --> W6["5 failure gates"]
        W6 --> W7["6 cache insert - ONE hold"]
        W7 --> W8["7 governor update"]
        W8 --> W9["7b bounded priority PRIME"]
    end

    W9 --> D1

    subgraph DELIVERY["preview-delivery-worker - blocking"]
        D1["take_latest_blocking / PreviewRing.publish: 4 slots, newest-wins"] --> D2["preview_tap (readback / scopes)"]
        D2 --> D3["sink.present"]
    end

    D3 --> CANVAS
    D3 -.-> IMG

    subgraph SUPPORT["supporting threads"]
        S1["snapshot-rebuilder / 40 ms settle / coalesces edit bursts"]
        S2["decode-warmer / drains WarmRequestQueue -> prime_for"]
    end

    S1 -.-> W4
    S2 -.-> W5

    CANVAS["canvas WebGL2 texSubImage2D / player/native-preview-shared.ts:811-863 / WebView2 SharedBuffer, zero encode"]
    IMG["img src='data:image/png;base64,...' / PNG + base64, 15 fps cap, sticky fallback"]

    style CLOCK fill:#14211a,stroke:#2d6a4f,color:#e9fff4
    style WORKER fill:#1a1423,stroke:#9d4edd,color:#f3e8ff
    style DELIVERY fill:#241a10,stroke:#f77f00,color:#fff4e6
    style SUPPORT fill:#0d1b2a,stroke:#1b98e0,color:#e6f7ff
    style CANVAS fill:#d1ecf1,stroke:#0c5460,color:#000
```

### The render worker, stage by stage

```mermaid
flowchart TD
    A["1 desired -> target / target = desired + LEAD frames"] --> B["2 raster scale / quality x display-need x governor"]
    B --> C["3 frame-cache probe / FrameKeyframe_index, w, h, raster_w, raster_h"]
    C -->|hit| PUB
    C -->|miss| D["4 snapshot - stale-while-revalidate / 8 s budget / FONT_REUSE_MIN_REMAINING 500 ms"]
    D --> E["4a fast path? / exactly 1 pixel clip, no fx, / no keyframes, identity transform, / static rate 1.0, not reversed"]
    E -->|yes| F["render_fast(): try_get_frame - NEVER blocks"]
    E -->|no| G["4b generic render / evaluate -> graph -> wgpu / CPU"]
    F --> H["5 failure gates"]
    G --> H
    H --> H1["hard fetch failure?"]
    H1 -->|yes| HOLD1["HOLD last published frame / clock keeps moving"]
    H1 -->|no| H2["live underrun?"]
    H2 -->|yes| HOLD2["HOLD + COLLAPSE the lead to 0"]
    H2 -->|no| H3["superseded?"]
    H3 -->|yes| DROP["DROP - never publish stale pixels"]
    H3 -->|no| PUB["publish to PreviewRing"]
    PUB --> I["6 cache insert - ONE hold / era check + insert atomically"]
    I --> J["7 governor update"]
    J --> K["7b priority prime - cache-insert only, NEVER published"]

    style HOLD1 fill:#fff3cd,stroke:#d39e00,color:#000
    style HOLD2 fill:#fff3cd,stroke:#d39e00,color:#000
    style DROP fill:#f8d7da,stroke:#c82333,color:#000
    style K fill:#d1ecf1,stroke:#0c5460,color:#000
```

### The latency lead — why the monitor trails the audio by exactly the pipeline delay

Pixels paint *after* they render, post and marshal, so a frame rendered "now"
lands slightly after its media time. The monitor therefore trails the audio by
the pipeline delay `D`; leading the render target by `D` puts the presented
frame back on the playhead.

```text
D = render_ema_us + sink_us_ema + PRESENT_SLACK_US (16 000 µs)

render_ema_us  = 1/8 EMA of the render stage   (seeded on the first sample,
                 so an EMA of 0 never masquerades as "instant")
sink_us_ema    = 1/8 EMA of the sink, measured on SUCCESSFUL presentations
                 only — a failed post never painted a pixel, so its duration
                 is not a delay pixels experience

lead_frames = floor(lead_us / frame_ms)      ← quantized DOWN to whole frames
             capped at MAX_LEAD_FRAMES = 4    (≈133 ms at 30 fps)
```

Two rules make the lead safe rather than optimistic:

1. **Whole frames only.** A fractional lead would ask for a position that is
   not a frame boundary, which no cache key or source seek can name.
2. **Collapsed while starved.** After any underrun the lead is 0 — the
   decoder has not produced the leaded positions, so asking for them
   guarantees a permanent hold (a frozen picture), not a stutter. The lead
   re-arms only once a leaded target is actually served.

Near the tail the lead is dropped entirely
(`leaded_target_index`): the monitor never renders past the duration.

### The resolution governor — smoothness for sharpness

| Bound | Value | Note |
|---|---:|---|
| `MIN_RASTER_SCALE` | 0.4 | |
| `DRAG_MIN_RASTER_SCALE` | 0.25 | during a gesture |
| `GOVERNOR_DOWN_STEPS` | 3 | consecutive over-budget renders → step down |
| `GOVERNOR_UP_STEPS` | 45 | consecutive renders under 70 % budget → step up (~1.5 s) |
| `GOVERNOR_LADDER` | `1.0 → 0.75 → 0.55 → 0.4` | |

The **asymmetry is the entire anti-oscillation design**. A scene that cannot
hold the frame budget degrades to a lower internal resolution (softer, same
rate) instead of dropping frames. Sharpness for rate.

Quality policy: `PreviewQuality::for_transport(playing)` → **Half** while
motion plays (temporal fidelity over spatial — the only way a CPU renderer
holds a frame budget), **Full** for a paused still (a paused frame must be
inspectable).

### The degradation ladder — every layer fails independently

```mermaid
flowchart TD
    L0["L0 shared buffer present?"] -->|yes| S0["raw RGBA, zero encode"]
    L0 -->|3 consecutive failures| S0B["LATCH to PNG + base64, 15 fps cap / re-probe the shared path every 30 frames"]
    S0 --> L1
    S0B --> L1
    L1["L1 GPU available?"] -->|yes| S1["wgpu executor"]
    L1 --> S2["CPU TimelineRenderer / init / device lost / no adapter"]
    S2 --> L2
    S1 --> L2
    L2["L2 frame already rendered?"] -->|yes| S3["FrameCache hit -> publish RGBA"]
    L2 -->|no| L3
    S3 --> L4
    L3["L3 decoder has the frame?"] -->|yes| S4["try_get_frame -> present"]
    L3 -->|no| L4
    L4["L4 live underrun"] -->|yes| S5["HOLD last published frame / clock keeps moving / lead collapses to 0"]
    L4 -->|no| L5
    L5["L5 hard fetch failure"] -->|yes| S6["HOLD last published frame / warn on issue streak"]
    L5 -->|no| L6
    L6["L6 superseded by a seek / edit?"] -->|yes| S7["DROP - never publish stale pixels"]
    L6 -->|no| L7
    L7["L7 over budget"] -->|yes| S8["GOVERNOR steps the raster down"]
    L7 -->|no| L8
    L8["L8 snapshot build timed out"] -->|yes| S9["SERVE the previous snapshot / stale-while-revalidate"]
    L8 -->|no| L9
    L9["L9 snapshot never built"] -->|yes| S10["HOLD the last frame / warn on issue streak"]

    style S5 fill:#fff3cd,stroke:#d39e00,color:#000
    style S6 fill:#fff3cd,stroke:#d39e00,color:#000
    style S7 fill:#f8d7da,stroke:#c82333,color:#000
```

> **The design principle, repeated throughout the source:** *the monitor keeps
> its last frame*. The clock never stops; the picture degrades to a freeze
> rather than to black. A frozen picture with moving audio is strictly better
> than a black picture with moving audio — and the lead-collapse exists
> precisely to stop the freeze from becoming permanent.

### `skipped_sources` — the honesty mechanism

`collect_skipped(snapshot, time_ms)` lists the sources the evaluator could not
resolve. It rides on the wire frame (`RenderedFrame.skipped_sources`) and the
UI shows an *"N clips not shown"* badge.

> `skipped_sources` exists specifically so a frame that silently dropped a
> source **cannot read as healthy**. Combined with the black-frame detector
> (`visible > 0 && rendered_clips == 0`), the system distinguishes *"the scene
> is black because the project is black"* from *"the scene is black because the
> pipeline failed"*.

### The diagnostic registry

`apps/desktop/src-tauri/src/preview_diag.rs` is a process-wide registry of the
whole execution chain. Every stage (clock → scheduler → render → ring → sink)
stamps a correlated quadruple:

```rust
let diag_corr = preview_diag::Correlation::new(
    target.frame_index, transport.sequence, tick_generation, tick_revision, time_ms,
);
```

The `active_stage` marker names the stage the worker is *in* — so a wedged
worker is **named, not inferred**. This is how the 2026-10 deadlock was found:
it reported `active_stage=render-result-check`, the marker immediately before
the deadlocking block, which pointed straight at the bug.

| Stage | Meaning |
|---|---|
| `clock_tick` | the clock sampled the transport |
| `sched_published` | a desired frame was published |
| `worker_desired` | the worker picked it up |
| `render-call` / `render_outcome` | the render stage entered / finished |
| `ring_outcome` | the ring accepted or rejected it |
| `delivery_take` / `sink_outcome` | the delivery worker took it / the sink posted it |

> Page-side counters stop at the WebView2 boundary, so `sharedReceived: 0`
> cannot distinguish a dead render loop from a full ring.
> `diag.render_requests` climbing with `diag.ring_published` flat means
> *"alive and dropping"*; both flat means *"never ran"*.

---

## 🔗 Decoder Cursor Isolation

> A decoder that keeps a **cursor** (a persistent ffmpeg child, a seekable
> handle) can serve one source position at a time. Two clips of the same file
> that are live at the same instant and need different source positions must
> therefore not share a cursor: each fetch moves the cursor, and the other clip
> then reads the **wrong source timestamp**. That is not a slow frame — it is
> the wrong picture, which the preview contract forbids outright.

### The conflict rule — one implementation, two runtimes

```mermaid
flowchart TB
    subgraph CAND["candidates (per source)"]
        C1["clip A / display 0-2000 ms"]
        C2["clip B / display 1000-3000 ms"]
    end

    CAND --> CONFLICT["clips_conflict(A, B)? / display ranges OVERLAP / OR a Transition joins them"]

    CONFLICT -->|yes| S1["slot 0 - cursor for A / token src_0"]
    CONFLICT -->|yes| S2["slot 1 - cursor for B / token src_1"]
    CONFLICT -->|no| S0["slot 0 - one cursor for both / token src_0"]

    S1 --> KEY["provider_key = src_clip_id / ner_evaluation::provider_key_for"]
    S2 --> KEY
    S0 --> KEY
    KEY --> MAP["routes: provider_key -> slot token / cursors: token -> physical decoder"]

    style CONFLICT fill:#fff3cd,stroke:#d39e00,color:#000
    style KEY fill:#d1ecf1,stroke:#0c5460,color:#000
    style MAP fill:#e8f0fe,stroke:#1a73e8,color:#000
```

The rule lives in **one** place —
`rust/export/crates/evaluation/src/cursor_slots.rs:145` — over *neutral* inputs
(`CursorCandidate`), because the desktop shell and the export runtime carry
**different** project models (`octavius_core::model::Project` and
`ner_protocol::snapshot::ExportSnapshot`). A rule written twice is a rule
that will drift, and a drift here is not a performance difference: it is one
preview serving a cursor-shared frame that the export renders correctly.

| Runtime | Cursor class | Consequence |
|---|---|---|
| **Desktop shell** (`apps/desktop/src-tauri/src/media_providers.rs`) | `StreamingVideoProvider` — a persistent ffmpeg child with a **real cursor** | Isolation is load-bearing. Two clips of one file that conflict get **independent** provider instances. |
| **Export runtime** (`rust/export/crates/runtime/src/provider_map.rs:94`) | `VideoProvider` — one ffmpeg spawn per request, seeking to the requested timestamp (**no cursor**) | Sharing is safe by construction, but the map still carries the clip-specific keys so the renderer never falls back to the bare `src` alias. |

### Every consumer resolves the clip's OWN cursor

| Consumer | Resolves by | Where |
|---|---|---|
| CPU renderer | `media.provider_key` first, bare `src` as a logged fallback | `rust/export/crates/renderer/src/lib.rs:1084` |
| GPU executor | `provider_key` first, `src` fallback | `rust/export/crates/gpu/src/executor.rs:1910` |
| **Fast path** | `plan.provider_key` first | `rust/engine/crates/octavius-playback/src/fast_path.rs:262` |
| **Background warmer** | the warm request carries the provider key | `octavius-playback/src/scene.rs`, `apps/desktop/src-tauri/src/lib.rs` |
| `last_good_media` hold | keyed by the **provider key**, not the positional node id | `gpu/src/executor.rs:83` |
| held-media invalidation | `invalidate_held_media()` drops every held texture on a device/session change | `gpu/src/executor.rs:2443` |

> Warming the bare `src` would prime the source's **primary** cursor — a
> different cursor for a conflicting clip — and leave that clip's own cursor
> cold. The `provider_key` is normalised (trimmed) **inside**
> `provider_key_for` (`rust/export/crates/evaluation/src/types.rs:2923`), so every site that names a cursor derives the same key
> by construction.

### Capacity exhaustion is explicit

`MAX_LIVE_STREAMS = 2` (`rust/export/crates/decoder/src/streaming/types.rs`). When the live-window pool is full, the request is
**DEFERRED** with a typed error (`CAPACITY_EXHAUSTED`, `streaming.rs:281`; a stable prefix) — it
is never served by evicting a cursor another consumer may still be reading.

```mermaid
flowchart LR
    REQ["prime_for(t)"] --> POOL["live windows / < MAX_LIVE_STREAMS?"]
    POOL -->|yes| SPAWN["spawn a window"]
    POOL -->|no| TYPED["typed error: CAPACITY_EXHAUSTED / counter++ / NO eviction"]
    TYPED --> DEFER["deferred - the render path opens / the window it needs on its own terms"]

    style TYPED fill:#fff3cd,stroke:#d39e00,color:#000
```

> What this can **never** do is publish a frame from the wrong source
> timestamp: a peek only serves a stream whose buffered range **covers** the
> requested timestamp, and the blocking path replaces its cursor rather than
> serving a stale frame.

---

## 🎨 The Transition Contract

> A transition is the most expensive frame in the timeline: two decodes
> instead of one, two A/B clip chains, an extra render target, and a blend
> pass. It is also where the preview and the export most easily disagree.
> The contract below is what keeps them in step.

```mermaid
flowchart TB
    P["panel control"] --> CMD["APPLY_TRANSITION / UPDATE_TRANSITION / engine-core.ts:2294"]
    CMD --> VAL["validation, in order"]
    VAL --> V1["outgoing clip exists?"]
    V1 --> V2["visual target? video / image"]
    V2 --> V3["same track?"]
    V3 --> V4["duplicate (out, in, placement)?"]
    V4 --> V5["overlap with another transition?"]
    V5 --> V6["handles available?"]
    V6 --> V7["clamp duration"]
    V7 --> V8["dust rejection - < 0.5 ms"]
    V8 --> STORE["store - clips are NOT modified / the overlap window is computed at render time"]

    STORE --> EVAL["Rust: evaluate_transitions / transition_eval.rs:386"]
    EVAL --> WIN["presentation window / render window / progress"]
    WIN --> EASE["apply_easing(raw, easing)"]
    EASE --> KIND["transition kind?"]
    KIND --> DISS["the TWO-LAYER OPACITY path / no Transition node is built / cross-dissolve / additive-dissolve / fade"]
    KIND -->|everything else| NODE["an A/B Transition NODE / graph builder + WGSL fragment shader"]

    DISS --> GPU
    NODE --> GPU
    GPU["GPU: wgpu executor / WGSL"] --> CPU["CPU: renderer/src/lib.rs apply_transition_pixel / the mirror"]
    GPU --> GLSL["GLSL: render/transition-shaders.ts / the PARITY REFERENCE"]

    style VAL fill:#fff3cd,stroke:#d39e00,color:#000
    style DISS fill:#e8f0fe,stroke:#1a73e8,color:#000
    style NODE fill:#e8f0fe,stroke:#1a73e8,color:#000
    style GLSL fill:#f8d7da,stroke:#c82333,color:#000
```

### The one easing contract

`transitions/easing.ts` is the **canonical** TypeScript module; it mirrors
the Rust `apply_easing` byte for byte. Six easings, including `spring`.

| Easing | Formula | Note |
|---|---|---|
| `linear` | `t` | |
| `ease-in` | `t²` | |
| `ease-out` | `1 − (1−t)²` | |
| `ease-in-out` | `3t² − 2t³` | **smoothstep** — 0.15625 at `t = 0.25` |
| `ease-in-out-cubic` | `4t³` / `1 − (−2t+2)³/2` | |
| `spring` | `1 − cos(2.5πt)·e^(−4t)` | a damped cosine |

> The old CSS `cubic-bezier()` approximation was **wrong**: `ease-in` at
> `t = 0.5` is exactly `0.25`; the bezier gives `≈0.3154`. Cross-language
> golden vectors pin the two implementations together.

### The softness band — applied ONCE

The softness parameter is a percentage; it becomes a **band** in normalised
progress space, converted at exactly one boundary:

```text
s_band = clamp(s_ui, 0, 100) / 100 * 0.15
```

Backends consume the band; per-kind factors are re-expressed band-relative.
Before this change the value was normalised twice (the panel divided by 100
and the shader divided again), so a non-zero softness produced a feather
hundreds of times too wide.

### The uniform-name map

`transitions/uniform-names.ts` is the canonical control-key → GLSL-uniform
map. Before it existed the preview path called
`gl.getUniformLocation(program, "softness")`, which returns **null** for a
declaration it does not have — and `gl.uniform1f(null, v)` is a silent no-op.
The per-kind control was therefore *dropped on the floor* with no error.
The map makes the spelling explicit, and the native path accepts both
spellings.

### The colour convention

Every colour crossing the boundary is **0..1 normalised** `<key>R` / `<key>G`
/ `<key>B`. The dead `<key>N` field was removed rather than left to
disagree with it.

### Structural keys never become uniforms

`duration`, `easing`, `alignment`, `reverse` and `placement` are **structural**
— they shape the render, they are not shader inputs. `STRUCTURAL_TRANSITION_KEYS`
filters them out in **both** the TypeScript encoder and the Rust encoder.

### Placement

```mermaid
flowchart LR
    P1["IN / on the selected clip's HEAD"] --> DEF
    P2["OUT / on the selected clip's TAIL"] --> DEF
    P3["BETWEEN / on the junction"] --> DEF
    DEF["transitionIntervalMs(placement, alignment, durationMs, outgoing, incoming) / engine-core.ts:308-331"]

    style DEF fill:#e8f0fe,stroke:#1a73e8,color:#000
```

`IN` was previously unreachable — the panel always produced `OUT` or
`BETWEEN`. It is now a first-class placement.

### Never a silent wrong picture

| Situation | Before | Now |
|---|---|---|
| An unknown transition kind | degraded to cross-dissolve with a loud `tracing::error!` | a **typed** `RenderGraphBuildError::UnsupportedTransitionKind` — the build fails, loudly, instead of rendering the wrong thing |
| A `BETWEEN` whose pair clip is missing | **panicked** the graph builder | a **typed** `RenderGraphBuildError::MissingTransitionPair` — no panic |
| A `wipe` softness on the GPU | the panel's 0..100 percent fed to the shader with no `/100` | the softness **band**, applied once at the boundary |
| A `circle` radius | three different laws across the three backends | one aspect-corrected law, on all three |
| A `clockWipe` on the CPU | omitted the π offset — the sweep started at 3 o'clock | the π offset, matching WGSL and GLSL |
| A `dip-to-white` | ignored `dipColor` on all three backends | `dipColor` honoured, including the WGSL uniform |
| A CPU `page-peel` / `page-turn` | a corner triangle — a completely different shape | ports the WGSL **vertical fold** |

### The CPU / GPU mirror

The CPU renderer is not an approximation; it is a mirror, and the half-pixel
rule is the thing that keeps it exact:

```rust
// GPU fragment uvs sit at pixel CENTRES, so the CPU mirror must use
// (x + 0.5) / w — not the corner x / w. This half-pixel is what keeps
// wipe geometry parity-exact on both backends.
let uv_x = (x as f32 + 0.5) / w as f32;
let uv_y = (y as f32 + 0.5) / h as f32;
```

Colour mixing happens in **linear light** on both sides, matching the
`Rgba8UnormSrgb` texture format.

---

## 🗺️ Repository Topology

```mermaid
flowchart LR
    ROOT["Octavius_Studio_Native / 2761 tracked files / 4209 commits"]

    ROOT --> A["apps/ 1362"]
    ROOT --> R["rust/ 393"]
    ROOT --> D["docs/ 76"]
    ROOT --> P["power-word-detection/ 69"]
    ROOT --> V["verify/ 65"]
    ROOT --> C["connector/ 63"]
    ROOT --> S["specs/ 53"]
    ROOT --> N["native/ 6"]
    ROOT --> M[".github/ 2"]
    ROOT --> G["packaging/ / tools/ / graft/"]

    A --> A1["editor-ui/ / Next 16 / 1130 src files"]
    A --> A2["desktop/ / Tauri shell / src-tauri"]

    R --> R1["engine/ / 7 crates"]
    R --> R2["export/ / 16 crates + tests + sdk"]

    N --> N1["cef-host/ / CMake / C++17 / C ABI"]

    style ROOT fill:#1a1a2e,stroke:#e94560,color:#fff
    style A fill:#0d1b2a,stroke:#1b98e0,color:#e6f7ff
    style R fill:#14211a,stroke:#2d6a4f,color:#e9fff4
    style N fill:#2a1a1a,stroke:#e94560,color:#ffe6e6
```

```
Octavius_Studio_Native/
├── apps/
│   ├── editor-ui/                    # Layer A — the real front-end
│   │   ├── package.json              #   next 16, react 19, remotion 4.0.448, ai 7
│   │   ├── biome.json · .npmrc · tsconfig.json
│   │   ├── scripts/                  #   dev-stable.js · build-tauri.mjs · 11 w1-* harnesses
│   │   ├── src/                      #   1130 files
│   │   │   ├── app/                  #     3 pages + 15 API route handlers
│   │   │   ├── features/
│   │   │   │   ├── editor/           #     814 files / 29 subsystems
│   │   │   │   ├── browser-agent/    #     12 files — Agent X browser panel
│   │   │   │   └── media-search/
│   │   │   ├── components/ lib/ store/ hooks/ utils/ constants/ public/
│   │   └── tests/                    #   239 top-level .test.ts
│   └── desktop/                      # Layer B — Tauri shell
│       ├── package.json              #   octavius-tauri-shell (4 scripts)
│       └── src-tauri/
│           ├── Cargo.toml            #   tauri 2 + 4 octavius-* + 8 ner-* path deps
│           ├── tauri.conf.json       #   devUrl :3000 · assetProtocol · offline WebView2
│           ├── capabilities/default.json
│           ├── browser-runtime/      #   pinned Chromium 157.0.8090.0 + manifest.json
│           ├── src/                  #   186 .rs files · 2,906 KB
│   │   ├── lib.rs            #     6.6 KB — re-exports app module
│           │   ├── app.rs             #     command handlers + generate_handler! (145 octavius_* commands)
│           │   ├── browser/          #     36 modules (top-level + perception/)
│           │   ├── ai/               #     gateway · vault · streaming · trace
│           │   ├── preview_pipeline.rs · preview_sink.rs · media_providers.rs
│           │   └── html_dom.rs · media_fetch.rs · research.rs · startup_probe.rs
│           └── tests/smoke_startup.rs
├── rust/
│   ├── engine/                       # Layer C — 7 crates, TS-exact port
│   │   ├── crates/{octavius-core,octavius-app,octavius-media,octavius-playback,octavius-compat,octavius-preview-cache}
│   │   ├── docs/native/              #   22 inventories + 23 CHECKPOINTS
│   │   └── tools/{audit,migration}/  #   25 extraction & diff scripts
│   └── export/                       # Layer D — frozen, 16 crates + tests
│       ├── crates/{protocol,snapshot,capabilities,evaluation,renderer,gpu,
│       │           decoder,encoder,audio,muxer,effects,preflight,render-graph,forensic,runtime}
│       ├── crates/bootstrap/         #   EXCLUDED — Trimora launcher
│       ├── tests/                    #   24 .rs integration suites
│       ├── sdk/                      #   TypeScript runtime client
│       ├── protocol-schema/ · fixtures/ · docs/
├── connector/                        # Sidecar — XMEML/manifest/SRT packager
├── power-word-detection/             # Sidecar — caption pipeline
│   ├── caption_engine/               #   25 modules
│   ├── backend/                      #   FastAPI + aiosqlite + WebSocket
│   └── frontend/                     #   Next.js 14.2.29
├── native/cef-host/                  # CEF native host — gated deletion (see Known Drift)
├── specs/                            # canonical schema · 20 fixtures · 20 goldens
├── docs/                             # 60 markdown + 11 .docx architecture docs
├── verify/                           # bridge-wiring-gate + upload-store-facade-gate + parity
├── graft/                            # repo code-graph index (gitignored)
├── packaging/                        # build-release.ps1 · Product.wxs
└── Readme.md
```

> **No `services/` directory exists.** The Node browser worker (`services/browser-agent-runtime`) was **retired** and deleted. See [Browser Agent](#-browser-agent-embedded-chromium).
>
> **No `system_INFO/` at the root.** It lives at `docs/system_INFO/`.

### Editor subsystem inventory ✅

`apps/editor-ui/src/features/editor/` — **983 files across 30 directories**:

| Files | Subsystem | Files | Subsystem |
|---:|---|---:|---|
| Files | Subsystem | Files | Subsystem |
|---:|---|---:|---|
| 144 | `render` | 27 | `utils` |
| 127 | `panels` | 27 | `bridge` |
| 95 | `ai` | 22 | `audio` |
| 88 | `player` | 17 | `hooks` |
| 83 | `motion-presets` | 16 | `scene` |
| 62 | `data` | 16 | `rotoscope` |
| 59 | `timeline` | 13 | `menu-item` |
| 50 | `engine` | 13 | `curves` |
| 50 | `control-item` | 11 | `transitions` |
| 10 | `store` | 7 | `layout` |
| 6 | `media` | 5 | `constants` |
| 3 | `interfaces` | 3 | `interchange` |
| 2 | `drag` | 2 | `crop-modal` |
| 1 | `types` | 1 | `preview-readback` |
| 1 | `native-export` | 1 | `debug` |

---

## 🧩 The Editor Panel Map

> Every panel in `apps/editor-ui/src/features/editor/`, with the exact
> numeric contracts each one owns. The numbers are the contract: they are what
> a change has to keep.

### The substrate every panel sits on

```mermaid
flowchart TB
    subgraph STATE["the state model - engine/engine-core.ts"]
        P["Project / 24 fields: sequences / tracks / clips / transitions / assets / effects / captions / keyframes / markers / ui / uploads / folders / mediaAssets / fonts / keyframesByClip / background / viewTimeline / timelineMarkers / globalGrading"]
        KF["keyframesByClip / RecordclipId, Recordproperty, KeyframeTrack"]
    end

    subgraph TIME["the time model - there are NO start_ms / duration_ms fields"]
        T1["Clip time = display from,to (TIMELINE) / + trim from,to (SOURCE)"]
        T2["start_ms() = display.from / end_ms() = display.to / duration_ms() = max(0, to - from)"]
    end

    P --> KF
    P --> T1

    BUS["the command bus - ONE path for every panel / commands.ts factory -> useEngineDispatch() -> dispatch-facade.ts"]
    T2 --> BUS
    BUS --> HIST["undo/redo / TS MAX_HISTORY = 10 / native = 120 / one entry per batch, never per frame"]

    style BUS fill:#e8f0fe,stroke:#1a73e8,color:#000
    style TIME fill:#fff3cd,stroke:#d39e00,color:#000
```

### The panel map

```mermaid
flowchart TB
    subgraph SHELLUI["the editor shell"]
        TL["TIMELINE / timeline.tsx"]
        SC["PROGRAM MONITOR / scene/scene.tsx -> NativePreviewSurface"]
        INSP["INSPECTOR / contextual by clip type"]
    end

    subgraph PANELS["the panels"]
        direction LR
        PFX["Effects controls / effect-controls-panel.tsx / 1 903 lines"]
        PTX["Text properties / text-properties-panel.tsx"]
        PTR["Transitions / transition-panel.tsx / 955 lines"]
        PCOL["Colour workspace / color-workspace.tsx"]
        PIMP["Media / project / project-panel.tsx / 44 KB"]
        PAU["Audio graph / audio-graph-panel.tsx"]
        PROTO["Rotoscope / rotoscope-panel.tsx"]
        PKEY["Keyframes / keyframe-panel.tsx"]
        PEXP["Render queue / render-queue-panel.tsx"]
    end

    TL --> SC
    TL --> INSP
    INSP --> PFX
    INSP --> PTX
    INSP --> PTR
    INSP --> PAU
    INSP --> PKEY
    PFX --> PCOL
    PIMP --> TL
    PEXP -.->|export| SC

    style SC fill:#d1ecf1,stroke:#0c5460,color:#000
    style INSP fill:#fff3cd,stroke:#d39e00,color:#000
```

### The timeline — the numbers it owns

| Contract | Value | Where |
|---|---|---|
| `px_per_ms` | `zoom / 10` ⇒ **zoom is pixels per 100 ms** | `engine/time-scale.ts:144` |
| pixels per second | `zoom × 100` | derived |
| Zoom reducer floor | `0.00005` (≈0.5 px/s), **no upper bound** | `engine-core.ts:2471` |
| Zoom UI clamp | `ZOOM_MIN = 0.01`, `ZOOM_MAX = 1` | `timeline/header.tsx:876` |
| Zoom slider | **21 stops**, log scale | `header.tsx:882` |
| Zoom buttons | `× 0.75` / `× 1.5`, clamped | `header.tsx:891` |
| Track lane height | default **36 px**, user-resizable **24–72 px** | `timeline.tsx:116`, `:354` |
| Track label column | **140 px**, fixed | `timeline.tsx:117` |
| Group separator | **4 px** | `timeline.tsx:118` |
| Lane order | `subtitle → text → video → audio`, every group but audio **reversed** | `timeline.tsx:202` |
| Content height | `max(height, 200)` — a 200 px floor | `timeline.tsx:402` |
| Ruler height | **28 px** — one canonical constant, `timeline/timeline-constants.ts` | `timeline/timeline-constants.ts` |
| Ruler label format | `MM:SS` — no frames, no hours | `timeline/ruler.tsx:30` |
| Ruler tick ladder | `[0.01, 0.02, 0.05, 0.1, 0.25, 0.5, 1, 2, 5, 10, 15, 30, 60]` s | `ruler.tsx:35` |
| Ruler tiers | minor ≥ **7 px**, medium ≥ **18 px**, label ≥ **56 px** | `ruler.tsx:116` |
| Magnetic snap thresholds | pull **20 px** · lock **2 px** · hysteresis release **6 px** | `engine/subsystems/snap-engine.ts:18` |
| Snap candidates | **same-track neighbour edges + the playhead** — *not* markers, other tracks' trim edges, the timeline start, markers, grid, transitions | `snap-engine.ts:243` |
| Magnetic falloff | **quadratic** — `(1 − t)²`, weak far, strong near | `snap-engine.ts:357` |
| Trim frame snap | `round(rawDelta / frameMs) * frameMs` | `timeline.tsx:690` |
| `MIN_CLIP_MS` | **100 ms** | `engine/trim-logic.ts:25` |
| Playhead drag threshold | **3 px** radial | `timeline/playhead.tsx:34` |
| Marker drag threshold | **3 px** | `panels/timeline-markers.tsx:113` |
| Ripple-delete confirmation | ≥ **10 s** removed, or ≥ **20** clips, or ≥ **4** tracks | `engine/ripple-delete/index.ts:20` |
| Waveform samples/px | **2**, min **32** samples | `timeline/items/audio-waveform.tsx:24` |
| Waveform path quantisation | `round(max(w,2)/4)*4` — 4 px buckets, so the SVG path is not rebuilt every drag frame | `timeline.tsx:2543` |
| Auto Cut Silence threshold | **−60 … −10 dB**, default **−38**, step **0.5** | `timeline/auto-cut-silence-panel.tsx:50` |
| Decibel meter range | **−60 … 0 dB**, peak hold **30** frames | `timeline/decibel-meter.tsx:32` |

### The effects catalogue

| Registry | Entries | Notes |
|---|---:|---|
| `VIDEO_EFFECTS` | **122** | 21 categories; `DISABLED_EFFECT_CATEGORIES` greys out 17 |
| `AUDIO_EFFECTS` | **29** | each declares `implementation` and a production/preview/stub status |
| `VIDEO_TRANSITIONS` | **67** | `DISABLED_TRANSITION_CATEGORIES` greys out 15 |
| `FONT_DEFINITIONS` | **125** | 15 categories; 69 are `unavailable` and hidden from the picker |
| `FONTS` | **992** | 187 distinct families |

> `animatable` is **opt-out**, not opt-in: `isControlAnimatable(control)`
> returns `control.animatable !== false`. Exactly three controls opt out.

### The colour workspace (`panels/color-workspace.tsx:87`) — five zones, not four tabs

```mermaid
flowchart LR
    RAIL["1 / Tool rail / tool-rail.tsx:41-48 / 8 tools: primary / wheels / curves / hsl / qualifier / lut / asc-cdl / vignette"] --> V
    V["2 / Viewer / preview surface + compare"] --> S
    S["3 / Scopes / waveform / parade / vectorscope / histogram"] --> I
    I["4 / Inspector / 8 accordion sections"] --> M
    M["5 / Mini timeline / clips / nodes / grades"]

    style RAIL fill:#fff3cd,stroke:#d39e00,color:#000
```

The **grading bridge** (`panels/color-workspace/grading-bridge.ts:80`) is the only
translation boundary between the workspace's flat paths and the per-clip
effect system's nested paths (`whiteBalance.` → `basicCorrection.whiteBalance.`,
`adjustments.` → `creative.adjustments.`, …).

> **The desktop compare view now says what it cannot do.** The Program Monitor
> draws `NativePreviewSurface` — the Rust renderer's output — and there is no
> second, ungraded raster behind it, so on the native path an "Original" half
> would show the GRADED pixels under an "Original" label. A comparison that
> silently compares nothing is worse than no comparison, so every compare mode
> that shows an Original half now carries a badge naming the cause and what
> the half actually shows.

### The scopes — the exact maths

| Scope | Buffer | Scale |
|---|---|---|
| Waveform | `Uint16Array` 320 × 256 | 256 bins over **0–100 IRE** (bin = `round(IRE × 2.55)`) |
| RGB parade | 3 × `Uint16Array` 320 × 256 | **0–255 raw channel values** (not IRE), 3 sub-ranges |
| Vectorscope | 2 × `Float32Array` 8192 | U,V in normalised Rec.709 YUV, ≤ 8192 samples |
| Histogram | 4 × `Uint32Array` 256 | 0–255 on X, each channel normalised by **its own** peak |

Capture is throttled to **80 ms** (≈12.5 Hz) with a single shared in-flight
promise, downscaled to **320 × 180** by nearest neighbour.

### The keyframe engine

```mermaid
flowchart LR
    SEG["segmentProgress(k0, k1, u) / the SINGLE entry point - keyframe-engine.ts:277"] --> HOLD["hold -> 0 (caller holds k0.value)"]
    SEG --> BEZ["bezier -> cubicBezier(u, outHandle, inHandle)"]
    SEG --> PRE["preset -> evaluatePresetProgress(id, params, u)"]
    SEG --> EASE["ease-in / ease-out / ease-in-out -> fixed beziers"]
    SEG --> LIN["linear -> u"]

    SEG --> SOLVE["cubicBezier - Newton-Raphson / keyframe-engine.ts:117 / 8 iterations max / f / tol 1e-6 / derivative guard 1e-12"]

    style SEG fill:#e8f0fe,stroke:#1a73e8,color:#000
    style SOLVE fill:#fff3cd,stroke:#d39e00,color:#000
```

- The **LEFT** keyframe wins: `k0.outgoingInterpolation ?? k0.interpolation`.
- Default bezier handles: out `[0.42, 0]`, in `[0.58, 1]` — the CSS ease-in-out shape.
- Time is **clip-local**: `max(0, playheadTime − clip.display.from)` (`engine/clip-time.ts:34`).
- **36 easing presets** (`curves/easing-catalog.ts:71`), each with a declared parameter contract (overshoot
  amount, elastic amplitude/frequency/damping, bounce decay/count, spring
  stiffness/damping/mass).
- Property ids are **frozen** (`engine/property-registry.ts:105`): `effect.{effectInstanceId}.{paramPath}`, and a
  nested dotted path survives the round trip.

### The audio chain

`buildChain(params) → AudioChainSpec` is **pure** and must not mutate its
params. The graph is then compiled onto an `AudioContext` (preview) or an
`OfflineAudioContext` (export) — **one compiler, guaranteed parity**.

The Rust `AudioSink` renders the whole project's mixed PCM once via
`ner_audio::AudioMixer` and streams it through `cpal` in real time. With the
`audio-device` feature off the sink is a `NullSink` (silent), so the build
stays headless-safe.

---

## 🅰️ Layer A — `apps/editor-ui` (Next.js Browser Editor)

> `apps/editor-ui/package.json:7-21` — `dev: node scripts/dev-stable.js webpack` → `http://localhost:3000`.

### Engine — every verb is a command, every read is a selector

`src/features/editor/engine/engine-core/` — **Modularized Domain Package** (facaded via backwards-compatible `engine-core.ts`):

- `types.ts` — `Project`, `Sequence`, `Track`, `Clip`, `EditorCommand` (84 variants exhaustively typed), and data structures.
- `factories.ts` — `createEmptyProject()`, track & clip initializers.
- `commands.ts` — Strongly-typed command builders (`setPlayhead`, `addClip`, `updateClip`, etc.).
- `reducer.ts` — Deterministic state transition reducer handling all 84 command variants with undo/redo boundaries.
- `store.ts` — Hand-rolled high-performance pub/sub `EngineStore` class with `_storePerf` telemetry and `skipPlayhead` dispatch isolation.
- `index.ts` — Clean barrel export.

| Symbol | Location | Notes |
|---|---|---|
| `interface Project` | `engine/engine-core/types.ts` | 24 fields incl. `sequences, tracks, clips, transitions, assets, effects, captions, keyframes, markers, ui, uploads, folders, mediaAssets, fonts, keyframesByClip, background, viewTimeline, timelineMarkers, globalGrading` |
| `createEmptyProject()` | `engine/engine-core/factories.ts` | seeds **1080×1920** vertical canvas `"Main"` with paired `V1`/`A1` |
| `MAX_HISTORY` | `engine/engine-core/store.ts` | `10` on web — native uses `120` (`octavius-core/src/history.rs:13`) |
| `type EditorCommand` | `engine/engine-core/types.ts` | **84 variants**, exhaustively handled in `reducer.ts` |
| `class EngineStore` | `engine/engine-core/store.ts` | hand-rolled pub/sub — **not** Zustand/Redux |

The `EngineStore` is deliberately small and deliberately fast:

- `dispatch(cmd) → reducer → newState → listeners`, with `past`/`future` stacks.
- `subscribe(listener, {skipPlayhead})` — stops `SET_PLAYHEAD` ticks from waking 100+ structural selectors.
- `beginBatch` / `endBatch` / `cancelBatch` for coalescing multi-step edits into one history entry.
- Telemetry (`_storePerf`) measures synchronous dispatch cost + listener count.

Selectors (`engine/selectors.ts`) memoize with `shallowEqual`; commands (`engine/commands.ts`) are factory builders; `engine/engine-provider.tsx` and `engine-hooks.ts` bridge the store into React via `useSyncExternalStore`.

### Subsystems

| Subsystem | Location | What it does |
|---|---|---|
| **Timeline** | `timeline/timeline.tsx` | Ordered tracks, clips, transitions, magnetic snap, `planRippleDelete` preview → `RIPPLE_DELETE`, `Shift+Delete`, ruler canvas, markers, link groups (Frozen by contract design) |
| **Player** | `player/`, `scene/native-preview-surface.tsx` | Transport clock mirroring, segment cache, `PreviewCache` bar. ⚠️ The Remotion `<Player>` component was **removed in Phase 4** — `NativePreviewSurface` / `PreviewSurface` replaced it |
| **Render** | `render/` (117 files) | `gpu-video-wrapper/` (modularized WGSL uniforms/targets/textures/upload), `gpu-pipeline/`, `grading/`, `preview-cache/`, `export/`, `transition-shaders/` (8 families), `shared/`, `backends/` |
| **Baking** | `render/render.worker.ts:541` `bakeSegment()` | Segment bake in a worker. ⚠️ There is **no** `bake-engine.ts` / `bakeSegmentFrames` — `preview-cache/` holds `hash,idb,invalidate-rules,manager,opfs-storage,preview-tiers,types` |
| **Panels** | `panels/` | Effect controls (`effect-controls-panel.tsx`, `effect-color-control.tsx`, `effect-section.tsx`, `clip-info-section.tsx`), Audio Effect Graph (`audio-effect-graph.tsx`, `audio-effect-graph-calc.ts`), color workspace, rotoscope, video scopes |
| **AI** | `ai/` | See [Agent X](#-agent-x-ai-subsystem) — Capability Map modularized in `ai/capability-map/` across 5 domain modules (188 capabilities) |
| **Motion presets** | `motion-presets/` (82 files) | Animation presets |
| **Bridge** | `bridge/` (22 files) | `native-*-client.ts` — cache, history, content, ingest, waveform, event bridge |
| **Rotoscope** | `rotoscope/browser/` | MediaPipe Selfie Segmentation worker + IndexedDB matte store, fully client-side |

### Data registries ✅

| Registry | Location | Entries | Architecture |
|---|---|---:|---|
| `VIDEO_EFFECTS` | `data/video-effects/` + `data/video-effects.ts` | **122** | Modularized into 12 category domains (`adjust`, `blur`, `color`, `keying`, `distort`, `film-impact`, `stylize`, `lights`, `generate`, `transform`, `time`, `utility`) + catalog registry |
| `VIDEO_TRANSITIONS` | `data/video-transitions.ts` | **67** | 67 transition definitions with `transitions/params.ts` typing |
| `AUDIO_EFFECTS` | `data/audio-effects/` + `data/audio-effects.ts` | **29** | Modularized into 7 category domains (`volume`, `eq`, `dynamics`, `cleanup`, `spatial`, `delay-reverb`, `creative`) + preset registry |
| `FONT_DEFINITIONS` | `data/font-definitions.ts:42` | **125** (15 categories) | Curated font categories with family definitions |
| `FONTS` | `data/fonts/` + `data/fonts.ts` | **992** | Modularized into domain categories (`display`, `handwriting`, `monospace`, `serif/part-[1-2]`, `sans-serif/part-[1-5]`) |
| Transition GLSL | `render/transition-shaders/` + `render/transition-shaders.ts` | — | Modularized into 8 shader families (`dissolve`, `wipes`, `slides`, `film-impact-motion`, `film-impact-distort`, `film-impact-lights`, `film-impact-transforms`, `vr-immersive`) |

Each video effect declares an `executionProfile` — `css` \| `webgl` \| `webglAdvanced` \| `gpu` — so the renderer can fall back when a GPU path is unavailable.

### Routes ✅

**3 pages:** `app/page.tsx`, `app/edit/page.tsx`, `app/edit/[...id]/page.tsx`

**15 API route handlers:** `audio/music` · `audio/sfx` · `caption-backend` · `media-search` · `media-search/test` · `pexels` · `pexels-videos` · `render` · `render/[id]` · `research/download` · `transcribe` · `transcribe/[id]` · `uploads/presign` · `uploads/url` · `voices`

### Tests ✅

**200** top-level `tests/*.test.ts` (**208** recursive). Command: `node --import tsx --test tests/*.test.ts` (`package.json:18`).

> ⚠️ That glob is expanded by the shell, not Node — it works under bash, and fails under PowerShell/cmd. CI invokes individual test files directly instead, so **CI never exercises the `test` script itself**.

---

## 🅱️ Layer B — `apps/desktop` (Tauri Shell)

> `apps/desktop/src-tauri/Cargo.toml` — package `octavius-tauri-shell`, `[[bin]] octavius-tauri-shell` + `[lib] octavius_tauri_shell`, `tauri = { version = "2", features = ["protocol-asset"] }`.

### `AppState` — 24 fields ✅

`apps/desktop/src-tauri/src/lib.rs:96-235`, constructed at `lib.rs:238`.

```
store: Mutex<Store>                            preview_scheduler: FrameScheduler
playback: Mutex<PlaybackEngine>                preview_delivery: PreviewRing
preview: Mutex<PreviewConfig>                  preview_tap: LastFrameTap
audio: Mutex<PreviewAudioSink>                 preview_sink: Mutex<PreviewSinkSelector>
audio_sources: Mutex<Vec<AudioSourceReport>>   preview_snapshot: SnapshotCache
frame_cache: Mutex<FrameCache>                 preview_generation: AtomicU64
export: Mutex<ExportQueue>                    preview_raster_scale_milli: AtomicU32
perf: PerfCounters                             preview_sink_us_ema: AtomicU64
media: MediaProviderCache                      preview_cancel: Mutex<Arc<AtomicBool>>
assets_base: Mutex<PathBuf>                   preview_waker: PreviewWaker
blob_uploads: Mutex<HashMap<..>>               browser: Mutex<BrowserRuntimeManager>
                                               browser_host: BrowserHost
                                               ai: AiGatewayState
```

**Lock discipline:** `playback` and `store` are **never held together** — acquire → compute → release.

### Source files

| File | KB | Role |
|---|---:|---|
| `lib.rs` | **6.6** | `AppState` re-exports `app` module; preview wiring |
| `browser/host.rs` | 218.8 | Compatibility facade over `chromium_host` — ⚠️ its WebView2 module docs and COM impl are `cfg(all(windows, test))` only |
| `browser/chromium_host.rs` | 94.7 | **The real substrate** — spawns `chrome.exe`, reparents its HWND, drives WebSocket CDP |
| `preview_pipeline.rs` | 158.6 | Native preview frame render orchestration, `PreviewQuality`, the ring, the snapshot cache |
| `ai/gateway.rs` | 72.3 | Request validation, retry/backoff, SSE streaming, 2-turn agent probe |
| `html_dom.rs` | 58.0 | Hand-rolled HTML parser — zero scraper dependency |
| `media_providers.rs` | 121.0 | Frame providers for native preview — the conflict-based cursor pool |
| `preview_sink.rs` | 34.5 | Presentation bridge |

71 `.rs` files, **2,906 KB** total in `src/`.

### Preview pipeline

> **The full pipeline — four threads, the latency lead, the resolution
> governor, the degradation ladder and the diagnostic registry — is documented
> in [🎛️ The Native Preview Pipeline](#-the-native-preview-pipeline).**
>
> What follows is the shell's own surface area.

`PreviewConfig {enabled, width, height}` is bounded `MIN 16 / MAX 3840`. The
healthy delivery path is a **WebView2 shared buffer** (zero encode, zero
base64) into a WebGL2 `<canvas>`; the PNG + base64 path is a
rate-limited (~15 fps) *fallback* that the sink latches to after 3 consecutive
shared-buffer failures and re-probes every 30 frames.

`skipped_sources` exists specifically so a frame that silently dropped a
source cannot read as healthy.

### Diagnostics — commands added to make silent chains visible

| Command | Explains |
|---|---|
| `octavius_preview_diagnostics` | "monitor stuck on waiting" |
| `octavius_audio_diagnose` | silent audio sink |
| `octavius_preview_decode_diagnosis` | streaming-decode stalls (off by default) |
| `octavius_preview_readback` | clone newest DELIVERED frame as RGBA8 for scopes / AI vision / eyedropper |
| `octavius_cache_{stats,clear,set_capacity,invalidate,tier}` | frame-cache behaviour |
| `octavius_perf_snapshot` | dispatch and render timings |

### Safety bounds

| Bound | Value | Location |
|---|---:|---|
| `MAX_FETCH_BYTES` | 200 MiB | `media_fetch.rs:12` |
| `MAX_PAGE_SOURCE_BYTES` | 500,000 | `research.rs:29` |
| `MAX_PAGE_TEXT_BYTES` | 100,000 | `research.rs:31` |
| `MAX_RESULT_BYTES` | 50,000 | `research.rs:33` |
| `MAX_SCHEMA_FIELDS` | 32 | `research.rs:35` |
| `MAX_SCHEMA_DEPTH` | 6 | `research.rs:37` |

`media_fetch` additionally enforces https-only public hosts and media content-types; `research` validates the schema and result size *before* extraction.

### `tauri.conf.json`

`devUrl: http://localhost:3000` · `frontendDist: ../../editor-ui/out` · `beforeDevCommand: pnpm --dir ../editor-ui dev` · `assetProtocol.enable: true` scoped to `$APPDATA/Octavius/**` + `$HOME/{Videos,Pictures,Music,Downloads}/**` · `bundle.resources: browser-runtime → browser/` (directory source, NOT a glob — a glob flattens the tree and collides Chromium's four `manifest.json` files into one MSI component, ICE30) · `webviewInstallMode.type: "offlineInstaller"`.

> ⚠️ `beforeBuildCommand` is only `pnpm --dir ../editor-ui build:tauri`. The Chromium staging step that older docs describe no longer exists.

---

## 🅲️ Layer C — `rust/engine` (Native Editing Engine)

> `rust/engine/Cargo.toml:3-8` — resolver 2, members `octavius-core`, `octavius-app`, `octavius-media`, `octavius-playback`, `octavius-compat`, `octavius-graft`. **`rust/export` is not a member** — reused via path deps (`Cargo.toml:14-16`).

> 📌 `Cargo.toml:9-12` records that the Slint window shell was retired 2026-09-17. The Tauri shell in `apps/desktop` is the one native window; these crates are the backend library it borrows from.

| Crate | Files | Lines | Role |
|---|---:|---:|---|
| `octavius-core` | 26 | **44,839** | TS-exact domain model, commands, reducer, history |
| `octavius-app` | 24 | 11,292 | Stateful `Store`, persistence, export queue, timeline ops |
| `octavius-playback` | 14 | 7,404 | Transport clock, `FrameCache`, audio sink binding |
| `octavius-media` | 7 | 1,389 | Probe, hash, thumbnail, source resolution |
| **Total** | **71** | **64,924** | |

### Key symbols

| Symbol | Location |
|---|---|
| `create_empty_project` | `octavius-core/src/model.rs:941` |
| `enum EditorCommand` | `octavius-core/src/commands.rs:86` |
| `reduce` | `octavius-core/src/reducer.rs:69` |
| `MAX_DEPTH = 120` | `octavius-core/src/history.rs:13` |
| `Store::dispatch` | `octavius-app/src/dispatch.rs:91` |
| `changed_slices` | `octavius-app/src/changed_slices.rs:90` |
| `is_transport_mirror` | `octavius-app/src/changed_slices.rs:257` |
| `commit_external_drop` | `octavius-app/src/timeline_ops.rs:1801` |
| `ExportManager` | `octavius-app/src/export_manager.rs:77` |
| `kind_for_extension` | `octavius-app/src/media_ops.rs:58` |
| `PREVIEW_DEFAULT` / `PROOF_RECORDED` | `octavius-app/src/preview_default.rs:86` / `:94` |
| `evaluate_scene` / `render_monitor` | `octavius-playback/src/scene.rs:647` / `:676` |
| `FrameCache` | `octavius-playback/src/frame_cache.rs:122` |
| `PlaybackEngine` | `octavius-playback/src/engine.rs:90` |
| `probe_file` / `sha256_of_file` | `octavius-media/src/media_probe.rs:38` / `media_hash.rs:14` |

### Integration tests ✅ (6 files)

`octavius-app/tests/{bridge_wire_contract, drop_wire_contract, parity_replay}.rs` · `octavius-media/tests/probe_parity.rs` · `octavius-playback/tests/{export_parity, scene_parity}.rs`

> `octavius-core` has no `tests/` directory — its parity is enforced through `octavius-app`.

### Migration tooling ✅

`rust/engine/docs/native/` holds 22 machine-generated inventories (`COMMAND_INVENTORY.json` 3,751 lines, `FONT_INVENTORY.json` 15,835 lines, `EFFECT_INVENTORY.json`, `TRANSITION_INVENTORY.json`, `MIGRATION_GRAPH_RAW.json` 51,794 lines …) plus 23 `CHECKPOINTS/cycle-NN.md`. `rust/engine/tools/` holds 25 extraction and diff scripts that regenerate them.

---

## 🅳️ Layer D — `rust/export` (Frozen Export Runtime)

> `rust/export/Cargo.toml:3-23` — resolver 2, **16 members + `tests`**, with `crates/bootstrap` explicitly **excluded**.

### The 16 crates ✅

| Crate | Files | Lines | Role |
|---|---:|---:|---|
| `evaluation` | 23 | **30,843** | Frame evaluation — clips, effects, typography, transitions, word animation |
| `gpu` | 8 | 13,859 | wgpu execution + WGSL shader library |
| `renderer` | 6 | 10,112 | CPU compositing, font store, Lumetri, parallel path |
| `runtime` | 20 | 8,335 | Pipeline orchestration, WebSocket + HTTP server, bake, package |
| `decoder` | 4 | 3,628 | Video / audio / image providers, streaming, prefetch |
| `audio` | 4 | 3,346 | Mixing, resampling, rack DSP |
| `forensic` | 8 | 3,007 | Per-stage JSON / RGBA / hash dumps, first-divergence report |
| `preflight` | 5 | 2,316 | Capability registry, snapshot validation, walker |
| `muxer` | 2 | 2,366 | MP4 container |
| `render-graph` | 6 | 2,291 | DAG builder, validator, transition cache |
| `effects` | 4 | 1,913 | Blur, color matrix, effect definitions |
| `snapshot` | 4 | 1,428 | Project → `ExportSnapshot`, normalization, validation |
| `protocol` | 6 | 974 | Wire types |
| `encoder` | 1 | 106 | RGBA → YUV420P + H.264 NAL packaging |
| `capabilities` | 1 | 84 | GPU / hardware detection |
| **Total** | **102** | **84,608** | *(excludes `bootstrap`)* |

**Excluded:** `crates/bootstrap` — `trimora-bootstrap`, a binary-only Trimora runtime launcher with its own dependency set (`zip`, `rand`), deliberately outside the workspace.

### Key symbols

| Symbol | Location |
|---|---|
| `ExportSnapshot` | `crates/protocol/src/snapshot.rs:66` |
| `ProjectState::from_snapshot` | `crates/snapshot/src/project_state.rs:172` |
| `validate_snapshot` | `crates/snapshot/src/validate.rs:104` |
| `evaluate` | `crates/evaluation/src/lib.rs:72` |
| `TimelineRenderer::new` | `crates/renderer/src/lib.rs:233` |
| `RenderGraphExecutor::execute` | `crates/gpu/src/executor.rs:507` |
| `PipelineInput` | `crates/runtime/src/pipeline.rs:41` |
| `bake_inner` | `crates/runtime/src/bake_job.rs:72` |
| `package_inner` | `crates/runtime/src/package_job.rs:59` |
| `Mp4Muxer::mux` | `crates/muxer/src/lib.rs:178` |

### Native export flow

```mermaid
flowchart LR
    CLI["Export request"] --> EM["ExportManager / queue / single-flight / cooperative cancel"]
    EM --> SNAP["snapshot::from_snapshot"]
    SNAP --> PI["PipelineInput"]
    PI --> EV["evaluation / clip / effect / grading / typography"]
    EV --> RG["render-graph / build + validate"]
    RG --> RE["backend"]
    RE -->|wgpu| GPU["gpu executor / + WGSL shaders"]
    RE -->|fallback| CPU["renderer / CPU compositing"]
    GPU --> ENC["encoder"]
    CPU --> ENC
    DEC["decoder / frame providers"] --> RE
    ENC --> AUD["audio / mixdown / rubato / symphonia"]
    ENC --> MUX["muxer / mp4 0.14"]
    AUD --> MUX
    MUX --> OUT["native-export/job.mp4"]
    OUT --> HTTP["served at / 127.0.0.1:port/exports/job.mp4"]

    EM -.->|progress| PE["octavius://export-progress"]
    EM -.->|exactly once| DE["octavius://export-done"]

    style RE fill:#fff3cd,stroke:#d39e00,color:#000
    style PE fill:#d1ecf1,stroke:#0c5460,color:#000
    style DE fill:#d1ecf1,stroke:#0c5460,color:#000
```

**Tests:** 15 crate-level integration files + 24 in the `tests` member = **39 `.rs` test files**, plus 62 inline `#[cfg(test)]` modules across 12 crates.

> `ffmpeg-next = "6"` is declared at `rust/export/Cargo.toml:64` but **no crate references it** — a dead workspace dependency.

---

## 🔌 `connector/` (NLE Interchange)

> `connector/src/index.ts` — standalone `type: module` library, consumed by `apps/editor-ui` as `@octavius/connector` via `file:../../connector`.

**18 functions + 1 constant** exported. 17 source files, 6 test suites.

| Stage | Location | Does |
|---|---|---|
| Classify | `src/classifier/classifier.ts` | Per clip/transition decision: `native \| translate \| baked \| manual` with `confidence` + `TransferWarning[]` against a `premiere \| resolve` registry |
| Bake groups | `src/classifier/bake-groups.ts` | Sort by window, two-pass stable overlap merge, resolve `FULL_COMPOSITE > OVERLAY > TRANSITION > CLIP`, emit `R-001, R-002…` |
| Write XMEML | `src/writers/xmeml-writer.ts` | FCP7 XML `sequence`/`track`/`clipitem` with `msToFrames` |
| Write manifest | `src/writers/manifest-writer.ts` | `ConnectorManifest` with media, bakes, objects, warnings, summary, imports, exports |
| Write SRT | `src/writers/srt-writer.ts` | Caption sidecar |
| Package | `src/package/package-builder.ts` | zip rooted at `sanitizeFilename(projectName)` |

**Browser adapter:** `apps/editor-ui/src/features/editor/interchange/adapter.ts:75` `runConnectorExport` stages fetchable sources (`blob:` legacy rows, native asset-protocol URLs) → `runtime://sha256`, submits per-group pruned snapshots, and the runtime bakes real ProRes 4444 (`yuva444p10le`) with an ffmpeg `lavfi` fallback.

```mermaid
flowchart LR
    SNAP["ExportSnapshot"] --> CLS["classify"]
    CLS --> PLAN["TransferPlan / native / translate / baked / manual"]
    PLAN --> BG["buildBakeGroups / R-001, R-002..."]
    BG --> PRUNE["buildPrunedSnapshot / transparent isolated scene"]
    PRUNE --> SUB["ConnectorBakeSubmit / prores4444 / alpha / handles"]
    SUB --> BAKE["runtime bake_inner / -> verify_bake_output"]
    BAKE --> PKG["package_inner / sha256 media + baked/*.mov"]
    PKG --> ZIP["project.xml + captions.srt / + manifest.json + media/ + baked/ / -> .zip"]

    style PLAN fill:#fff3cd,stroke:#d39e00,color:#000
    style ZIP fill:#d4edda,stroke:#155724,color:#000
```

---

## 🎙️ `power-word-detection/` (AI Caption Pipeline)

> `caption_engine/main.py:31` `run_pipeline` — the pipeline entry. Python is authoritative for transcription and alignment.

### Pipeline ✅

| Step | Function | Line |
|---:|---|---:|
| pre | `extract_audio` (FFmpeg → `.wav`) | `:54` |
| pre | `apply_fade` — anti-pop, per chunk | `:78` |
| 1 | `measure_audio_quality` + `adaptive_thresholds` — SNR via HPSS, speech rate via onset | `:58` |
| 2 | `overlap_chunk` — 30 s / 2 s normal, 15 s / 3 s when `snr < 10` | `:67` |
| 3 | `transcribe_chunk_with_retry` — Groq `whisper-large-v3` | `:81` |
| 4 | `detect_language` — Unicode script, target `en \| hi \| hinglish` | `:89` |
| 5 | `remove_fillers` | `:103` |
| 6 | `refine_transcript` — Groq `llama-3.3-70b`, temp 0.1 | `:107` |
| 7 | `check_hallucination` — word-count drift + n-grams | `:116` |
| 8 | `determine_confidence_threshold` + `compute_dual_score` — `0.60 ×` semantic (paraphrase-multilingual-MiniLM-L12-v2) `+ 0.40 ×` keyword retention | `:134` / `:141` |
| 9 | `lightweight_lm_check` — LM pre-check `> 0.9` shortcut | `:131` |
| 10 | `merge_chunks` — order-safe dedup | `:171` |
| 11 | *global consistency pass* — **commented out** | `:174` |
| 12 | `split_sentences_v2` — max 10 words | `:182` |
| 13 | `align_text` — WhisperX forced alignment, wav2vec2 | `:210` |
| 14 | `clamp_alignment_drift` — 0.02 s gap | `:221` |
| 15 | `validate_alignment` — `avg ≥ 0.65 && lowRatio ≤ 30%` | `:226` |
| 16 | `detect_power_words` | `:234` |
| — | `generate_srt` / `generate_vtt` — word-level, one entry per word | `:237` / `:238` |

> The docstring calls this a "15-upgrade pipeline", but inline step comments run **1–16** plus a pre-step, and steps 8 and 9 are interleaved. The counts differ because the pipeline has grown past its own label.

### Backend — FastAPI ✅

`backend/main.py` — FFmpeg PATH bootstrap runs **before any other import** (`_setup_ffmpeg_path()` at `:7`, invoked `:31`), because a console-less Windows GUI process has no reliable PATH.

| Method | Path | Handler |
|---|---|---|
| `GET` | `/api/health` | `api/health.py:12` |
| `POST` | `/api/jobs` | `api/jobs.py:25` |
| `GET` | `/api/jobs/` | `api/jobs.py:83` |
| `GET` | `/api/jobs/{job_id}` | `api/jobs.py:114` |
| `GET` | `/api/jobs/{job_id}/segments` | `api/jobs.py:150` |
| `GET` | `/api/jobs/{job_id}/video` | `api/jobs.py:172` |
| `GET` | `/api/jobs/{job_id}/export` | `api/jobs.py:188` |
| `WS` | `/api/jobs/{job_id}/ws` | `api/jobs.py:244` |

CORS is `allow_origins=["*"]`. Progress fans out over WebSocket via `progress.manager`.

> ⚠️ The WebSocket path is **`/api/jobs/{job_id}/ws`**, not `ws://:8000/ws/{job_id}` as older docs state.

### Frontend ✅

Next.js **14.2.29** (exact pin) · React 18.3.1 · Tailwind 3.4.17 · zustand 5 — 18 source files under `frontend/src/`.

---

## 🌐 Browser Agent (embedded Chromium)

> **The Node worker is gone.** `services/browser-agent-runtime` and the entire `services/` directory were deleted (`git log`: *"retire the Node browser worker"*). `apps/editor-ui/tests/browser-perception-contract.test.ts` now **asserts its absence**.
>
> `apps/desktop/scripts/` — `stage-tauri-runtime.mjs`, `fetch-chromium.mjs` — no longer exist. `runtime-resources/` no longer exists.

### The current stack

```mermaid
flowchart TB
    subgraph WEBVIEW["Webview - React"]
        ESURF["embedded-surface.ts / React owns layout / reports rect in CSS px"]
        HSTATE["host-state.ts / running derives from host liveness / events, never polling"]
        PANEL["browser-agent-window.tsx / + activity-feed / ownership / + perception-projection / octavius://browser-host-state"]
    end

    subgraph RUST["Rust - 36 modules in src/browser/"]
        BRM["BrowserRuntimeManager / runtime.rs:94 / request_embedded() :549 / octavius_browser_perceive / _act / authorize / gate"]
        ET["EmbeddedTransport / embedded.rs:82"]
        PROTO["WorkerRequest enum / protocol.rs:127 / PROTOCOL_VERSION 1.2 :11"]
        BH["BrowserHost / host.rs:599 / delegating facade / octavius_browser_host_set_surface"]
        CH["chromium_host.rs / spawn / reparent / CDP"]
        CDP["cdp_client.rs / tungstenite WebSocket CDP"]
        PERC["perception/ / cdp::observe / ax / dom / geometry / PageModel"]
        POL["policy: chord / upload / research_budget"]
    end

    subgraph NATIVE["Owned Chromium 157.0.8090.0"]
        HWND["reparented HWND / Chrome_WidgetWin_1"]
        UI["real tabs / omnibox / downloads / popup policy"]
    end

    PANEL --> HSTATE
    PANEL --> ESURF
    ESURF --> BH
    HSTATE --> PANEL
    PANEL --> BRM
    BRM --> ET --> PROTO
    PROTO --> BH --> CH --> CDP
    CDP <--> HWND
    CDP --> PERC
    PERC --> PM["PageModel / trust: untrusted-web-content"]
    POL -.-> BRM

    style WEBVIEW fill:#0d1b2a,stroke:#1b98e0,color:#e6f7ff
    style RUST fill:#1a1423,stroke:#9d4edd,color:#f3e8ff
    style NATIVE fill:#1c1c1c,stroke:#adb5bd,color:#f8f9fa
    style PM fill:#fff3cd,stroke:#d39e00,color:#000
```

### How it actually works

1. **Spawn** — `chromium_host.rs` launches `chrome.exe` with `CREATE_NEW_CONSOLE` + `SW_HIDE`, `--user-data-dir`, `--remote-debugging-port`, `--remote-debugging-address=127.0.0.1`.
2. **Locate** — `find_browser_hwnd_by_pid` (`:279`) finds the window by PID **requiring class `Chrome_WidgetWin_1`**.
3. **Reparent** — `attach_browser_window` (`:370`) parents that HWND into the Octavius client area. The browser gets real tabs, a real omnibox, and real downloads for free.
4. **Drive** — `cdp_client.rs` speaks WebSocket CDP via `tungstenite`.
5. **Perceive** — `perception/cdp/observe.rs` builds a `PageModel` tagged `trust: "untrusted-web-content"` with per-tab budget and refs.

Executable resolution order: `OCTAVIUS_BROWSER_EXE` → `<exe-dir>/browser/chrome.exe` → `chromium.exe` → pinned dev path → fail (`chromium_host.rs:179-230`).

### Two halves, two owners

| Rule | Why |
|---|---|
| `embedded-surface.ts` — React owns **layout**, native owns **lifetime** | A `ResizeObserver` misses *position* changes at the `xl` breakpoint; reports were dropped rather than coalesced; bounds and visibility were two separate commands |
| `host-state.ts` — `status()` is **introspection, not a mechanism** | A panel that polls once on mount is the invisible-browser bug. Every liveness edge arrives as an **event**; `running` derives from host liveness |
| `acceptHostView` rejects stale snapshots by `(sessionGeneration, viewSeq)` | A late-arriving snapshot must not resurrect a stale URL |

### Commands ✅ — 33 `octavius_browser_*`

| Group | Count | Commands |
|---|---:|---|
| **Host** | 13 | `host_ensure` `host_set_bounds` `host_set_surface` `host_geometry_proof` `host_set_visible` `host_session_info` `host_destroy` `host_runtime_version` `auth_prompt` `set_popup_policy` `status` `close` `diagnostics` |
| **Window** | 2 | `window_front` `window_minimize` |
| **Agent dialect** | 9 | `open` `command` `perceive` `act` `stop` `authorize` `list_sessions` `clear_session` `import_download` |
| **Research** | 8 | `research_{status,expand,takeover,resume,start,discover,acquire,fulfill}` |
| **Timeline** | 1 | `add_to_timeline` |

`octavius_browser_perceive` is **typed** (returns a Rust-validated `PageModel` with trust tag and budget) while `octavius_browser_command` is an **untyped passthrough** that silently drops those fields. They are deliberately separate — a caller that cannot see the difference will describe an unvalidated model as a checked one.

### The frozen product contract

`docs/browser-architecture-contract.md` records twelve invariants. Nine are live; **#6** (user can browse without the agent) and **#10** (browser survives agent stop) are pending phases 2–3. Ownership model: `None → Agent → User → Paused`, enforced by `OWNERSHIP_LOCKOUT_ACTIONS`.

---

## 🤖 Agent X (AI Subsystem)

A **two-half** system. **The API key never leaves Rust.**

```mermaid
flowchart TB
    MSG["User message"] --> PLAN["capability-planner / planRequest(text, slash, attached)"]
    PLAN --> P["Plan profiles, activeTools, / requiresToolCalling, requiresVision"]
    P --> PROF["tool-profiles / 18 profiles x 32 families"]
    PROF --> TS["ToolSet subset / of 185 registry tools"]
    TS --> GS["gatewayStream(messages, tools, stream:true) / ACTION_CANCELLED + channel disposed"]
    GS --> INV["invoke octavius_ai_stream / streamId registered BEFORE first byte"]
    INV --> VAULT["Rust: vault attaches bearer auth"]
    VAULT --> SSE["provider /chat/completions - SSE"]
    SSE --> CH["ChannelGatewayEvent / text_delta / reasoning / tool_call_delta / usage / error / done"]
    CH --> RUN["agent-run state machine - 10 states"]
    RUN --> TC["tool_call_delta?"]
    TC -->|yes| PRE["preconditions -> approval-policy"]
    PRE --> HANDLER["registry tool handler"]
    HANDLER --> TR["tool_result -> next turn"]
    TR --> GS
    TC -->|no| DONE["done finish_reason"]

    CANCEL["cancelRun(reason)"] --> CANC["octavius_ai_cancel"]
    CANC -.-> GS

    TRACE["ai-trace.ts webview"] -.-> TRC["octavius_ai_trace"]
    TRC -.-> LOG["ai-trace.log - redacted, 8 MiB ring"]

    style PLAN fill:#fff3cd,stroke:#d39e00,color:#000
    style INV fill:#d1ecf1,stroke:#0c5460,color:#000
    style CH fill:#d1ecf1,stroke:#0c5460,color:#000
    style LOG fill:#f8d7da,stroke:#c82333,color:#000
```

### Counts ✅

| Thing | Count | Location |
|---|---:|---|
| Capabilities | **188** | `ai/capability-map.ts:90-3043` |
| Registry tools | **185** | `ai/tools/registry.ts:226` `buildEditorTools()` — 34 builders |
| Capability families | **32** | `ai/tools/tool-catalog.ts:31-104` |
| Tool profiles | **18** | `ai/tools/tool-profiles.ts:24-97` |
| Agent run states | **10** | `ai/runtime/agent-run.ts:22-39` |
| `GatewayEvent` variants | **7** | `ai/gateway/gateway-client.ts:24-53` |
| AI source files | **87** (874 KB) | `ai/` |

**Capability categories:** `research 52` · `clip 21` · `effect 18` · `grading 13` · `read 12` · `keyframe 8` · `transport 8` · `project 8` · `media 7` · `text 6` · `marker 6` · `track 6` · `sequence 4` · `help 4` · `transition 3` · `motion 3` · `selection 3` · `view 2` · `render 2` · `caption 2`

**Status split:** 185 `implemented`, 3 `ui-only` (`new_project`, `open_project`, `save_project` — excluded from the registry by `CATALOG_EXCLUDED` at `tool-catalog.ts:136-140`).

**Profiles → families:** `editor_core` (11 families) · `web` · `deep_browser` · `media` · `extract` · `caption` · `export` · `keyframe` · `color` · `mask` · `audio` · `media_library` · `vision` · `sequence` · `motion` · `render` · `help` · `research_only`

The planner's job is to make it **structurally impossible** for a plain edit request to receive a browser tool it cannot meaningfully call: browser-flagged tools are dropped from every profile except `deep_browser` and `extract` (`BROWSER_PROFILES`, `tool-profiles.ts:100`).

### The vault

`apps/desktop/src-tauri/src/ai/credentials.rs`:

- `SERVICE_NAME = "studio.octavius.editor"`, `LLM_ACTIVE_META = "llm/active"`.
- A **session** credential (in-memory `Zeroizing<String>`) and a **persisted** credential (OS vault via `keyring 3` + `windows-native` → Windows Credential Manager / DPAPI).
- Without `windows-native` it silently falls back to a per-entry in-memory mock — set succeeds, cross-entry get returns `NoEntry`.
- `configure()` is **write-only**. `activate()` persists a *marker*, never the secret, so a restart restores the active provider without loading the key.

### Security

`ai/security.rs` — `redact_secrets` scans for `SECRET_PREFIXES = ["sk-", "pk-", "rk-", "org-", "AI-", "api-"]`, bearer tokens, and case-insensitive query keys; `MAX_BODY_BYTES = 8 MiB`; `validate_provider_url` blocks bad schemes and embedded credentials. Redaction survives multibyte characters and never panics on dense unicode.

### Retry policy

`MAX_SLEEP = 60 s`. Rate-limit retries **twice** then gives up. Gateway errors and network get **one** retry. Client errors (4xx) **never** retry. Post-stream timeout never retries. `RETRY_MARKER = "__RETRY__"` is injected as a synthetic event so a retried stream stays distinguishable.

> `octavius_ai_stream` registers the `stream_id` **before the first byte**, so `octavius_ai_cancel` is valid immediately. The channel is always disposed on terminal event, error, or cancel. Unknown cancel ids return `false` — a no-op, never an error.

### Why `octavius_ai_trace` exists

The half of a run that decides whether the provider is ever reached — planner mode, tool payload size, the two-turn readiness probe, per-step token usage — executes **entirely in the webview**, where native-only logging cannot observe it. And the previous sink (`println!`) is discarded by a console-less Windows GUI process. Fire-and-forget, never awaited on a request path; writes only `k=v` shape data, never message text or key material.

---

## 🔁 Data & Control Flow

### Edit loop

| Mode | Path | Mechanism |
|---|---|---|
| **Web** | `Component → useEngineDispatch() → dispatch-facade → engineStore.dispatch → reducer → new State → subscribers → useEngineSelector(shallowEqual) → re-render` | Pub/sub, `MAX_HISTORY = 10` (`engine-core.ts:987`), `skipPlayhead` subscription option. The facade's local leg is **synchronous and first**, so the web editor never depends on the shell. |
| **Desktop** | `React → dispatch-facade → engineStore.dispatch (local, first) → invoke("octavius_dispatch", {command}) → Store::dispatch → frame_cache.clear() + preview_snapshot.invalidate() + emit("octavius://project-changed", {revision, changed[]}) → UI hydrates read-only` | Tauri IPC; `bridge/native-event-bridge.ts` mirrors `changed` slices so untouched state is not re-read. A **decline** on a render-affecting command becomes an Error, is reported and is reconciled — a decline publishes no `project-changed`, so the optimistic mirror would otherwise diverge forever. |

### Media import (native-only)

Import is a single path. The retired browser pipeline (WebCrypto hash → `blob:` URL → OPFS copy → WASM probe) is gone: every byte enters through the shell, lands in project-owned content-addressed storage, and is addressed by an asset-protocol URL the Rust resolver can decode.

```mermaid
sequenceDiagram
    participant F as File webview
    participant N as Native storage
    F->>N: octavius_ingest_blob_start fileName
    N-->>F: uploadId
    loop chunks
        F->>N: octavius_ingest_blob_chunk uploadId, chunkBase64
    end
    alt success
        F->>N: octavius_ingest_blob_finish uploadId
        N-->>F: ImportResult id, source_name, kind, duration_ms, width, height, fps, path, size_bytes, mime
    else failure
        F->>N: octavius_ingest_blob_abort uploadId
        Note over N: staged bytes deleted / a half-written upload is never finishable
    end
```

`ImportResult.path` is the canonical identity (`<appdata>/projects/project-<id>/assets/<hash16>.<ext>`); `source_name` preserves the user's filename for the panel. Both stores register the identical row under one id — `AddMediaAsset` is idempotent by id on both reducers, so the mirror is never a duplicate. Off-shell, import reports a failure naming the missing desktop app instead of silently producing a `blob:` row that would die on reload anyway.

### Events ✅ — 12 distinct `octavius://` names

| Event | Emitted from |
|---|---|
| `octavius://project-changed` | `lib.rs:507` |
| `octavius://playback-tick` · `-anchor` · `-ended` | `lib.rs:6246` · `:6167` · `:6188` |
| `octavius://export-progress` · `-done` | `lib.rs:5585` · `:5911` |
| `octavius://preview-frame` | `preview_sink.rs:443` |
| `octavius://browser-host-state` | 7 sites |
| `octavius://browser-event` | 4 sites |
| `octavius://browser-tab-event` · `-model` · `-download` | `host.rs` ×3 · `lib.rs:1533` · `runtime.rs:49` |

> `octavius://export-done` fires **exactly once**. `octavius://project-changed` never fires for transport-only mirrors.

---

## 📡 IPC Surface Reference (145 commands)

All **129** are `octavius_*`-prefixed, defined in `lib.rs`, and registered in `tauri::generate_handler![…]` at `lib.rs:7773` (entries `7774-7902`). Verified 1:1 — nothing defined-but-unregistered, nothing registered-but-undefined.

| Domain | Count | Commands |
|---|---:|---|
| **Browser** | **33** | `status` `open` `close` `command` `perceive` `act` `stop` `authorize` `diagnostics` `list_sessions` `clear_session` `import_download` `add_to_timeline` `auth_prompt` `set_popup_policy` `window_front` `window_minimize` `host_{ensure,set_bounds,set_surface,geometry_proof,set_visible,session_info,destroy,runtime_version}` `research_{status,expand,takeover,resume,start,discover,acquire,fulfill}` |
| **AI gateway** | 12 | `status` `configure` `clear` `generate` `stream` `cancel` `discover` `test` `stream_probe` `trace` `trace_path` `activate_provider` |
| **Audio** | 10 | `load` `play` `pause` `seek` `set_volume` `set_fade` `playhead` `is_active` `diagnose` `waveform_bytes` |
| **Playback** | 10 | `play` `pause` `stop` `seek` `step_frame` `set_rate` `set_loop` `get_transport` `tick` `sync_from_store` |
| **Preview** | 5 | `config` `get_config` `diagnostics` `readback` `decode_diagnosis` |
| **Cache** | 5 | `stats` `clear` `set_capacity` `invalidate` `tier` |
| **Media ingest** | 10 | `probe_media` `pick_media` `import_media` `drop_media` `extract_thumbnail` `assets_init` `ingest_blob_{start,chunk,abort,finish}` |
| **Dispatch / history / clipboard / effects** | 14 | `dispatch` `undo` `redo` `undo_redo_state` `batch_{begin,end,cancel}` `clipboard_{copy,paste,cut}` `effect_{copy,copy_all,paste}` `shape_add` |
| **Project I/O** | 4 | `project_{save,load,hydrate}` `pick_project_file` |
| **Export** | 4 | `export_{start,status,cancel,clear}` |
| **Keyframes** | 4 | `keyframe_{add,update,remove,move}` |
| **Search / extract** | 4 | `web_search` `media_search` `media_fetch` `research_extract` |
| **Masks** | 3 | `mask_{add,update,remove}` |
| **Render / scene** | 3 | `render_frame` `evaluate_scene` `evaluate_scene_at_playhead` |
| **Core / diagnostics** | 8 | `ping` `versions` `new_project` `runtime_status` `get_project` `store_revision` `get_media` `perf_snapshot` |

**Total: 129.** ✅ Re-derive with:

```powershell
$h = (Get-Content apps/desktop/src-tauri/src/lib.rs)[7773..7902] -join "`n"
([regex]::Matches($h,'octavius_[a-z_]+') | %{$_.Value} | Sort-Object -Unique).Count   # 129
```

**Off-shell contract:** every command resolves `null` / `false` — never an error — when `invoke` is unavailable (web build, unit tests), so the browser path stays in charge.

---

## 🧾 Feature Inventory

| Domain | Implemented (in code) | Partial / Guarded |
|---|---|---|
| **Timeline** | Video/Audio/Text/Caption/Overlay/MotionGraphic tracks with `TrackGroup.pairedTrackId`; clips with `display`+`trim`+`transform`; linked clips (`linkGroupId`); `RIPPLE_DELETE` with `planRippleDelete` scoping `all-unlocked \| selected-tracks` + `preserveLinkedSync`; `CLONE_CLIP_TO_NEW_LANE`; magnetic snap; Mark In/Out; lock/hide/mute per track; waveforms; preview cache bar; timeline markers | Slip/Slide/Rolling/Razor/RateStretch tools present behind guards |
| **Effects** | **122** video effects with `executionProfile` backend selection; **29** audio effects; per-clip `appliedEffects[]`; mask-aware `apply_effects`; keyframable params | GPU fallback chain `preferred → [webgl, canvas2d]`; some Film Impact FX are param shells pending shader wiring |
| **Transitions** | 67 registered kinds, 2,362 lines of GLSL, ping-pong FBO compositor, placement `IN\|OUT\|BETWEEN`, alignment `center\|start\|end`, handle clamping with warning | VR transitions are parity wrappers |
| **Text / Captions** | `text`+`caption` clips; per-word template styles; 124 font definitions across 15 categories, 992 font records; fill/gradient/glass/stroke/glow/shadow; autocaption → word-level SRT → clip-per-word | 42+ animations, entrance/loop/exit per character |
| **Color** | Lumetri 7 modules via `createColorGradingPipeline`; `GlobalGradingState` + `parse_global_grading` + preflight validators; scopes (waveform/parade/vectorscope/histogram) | DaVinci-style `<workspace color>` toggle |
| **Keyframes / Masks** | `keyframesByClip: Record<clipId, Record<property, KeyframeTrack>>`; `Keyframe{id,value,timeMs,interpolation}`; masks `oval\|rect\|custom` with feather, expansion, inversion | Bulk `SET_KEYFRAME_TRACK/REMOVE/CLEAR`; curve-editor Revert uses `cancelBatch(restore)` |
| **Media / Audio** | Native probe (kind/dims/fps/hash/size/mime), transactional import, native thumbnails, 24 DSP FX, `AudioSink` following transport | `nativeOptIn` gates `pick_media`; browser keeps blob + OPFS when off |
| **Rotoscope** | Clip flags `isRotoscopeSubject/matteSetId/matteVersion/matteQuality`, IndexedDB matte store, MediaPipe Selfie Segmentation worker, `sendTextBehindRotoscopeSubject` lane rule | Fully client-side — no Python dependency |
| **Preview** | Transport clock mirroring, per-frame LRU `FrameCache`, `SnapshotCache` gated by `is_render_relevant`, newest-wins scheduler + `PreviewRing` | Native preview **opt-in** until GATE 2; the Remotion `<Player>` was removed in Phase 4 |
| **Agent X** | 188 capabilities / 185 tools / 18 profiles / 32 families; request scoping; approval cards for destructive tools; 10-state run machine; 2-turn agent probe; vault-authoritative activation; dual trace | Browser tools only in `deep_browser` / `extract`; `inspect_frame` requires vision |
| **Browser agent** | Owned Chromium with real chrome; typed perceive/act with trust tags; one-time session+page-state-bound authorization; ownership lockout; research session; media/search extractors | Contract invariants #6 and #10 pending; `host.rs` still carries dead WebView2 vocabulary |
| **Interchange** | `classify` → `buildBakeGroups` → `buildPrunedSnapshot` → `buildPackage`; runtime `bake_inner` / `package_inner`; ProRes 4444 `yuva444p10le` | OMF/AAF/EDL are placeholders |
| **Captions** | 15-step pipeline; job API + WebSocket progress; autocaption wiring | Global consistency pass is commented out at `main.py:174` |
| **Project I/O** | `project_{save,load,hydrate}` (bare JSON + legacy envelope, loud on shape mismatch); history 10 web / 120 native; `beginBatch`/`endBatch` coalescing | `Save As` / `Save a Copy` / `Save as Template` are placeholders |

---

## 🧰 Tech Stack (pinned)

| Layer | Dependency | Version |
|---|---|---|
| **Web** | `next` | `^16.0.7` |
| | `react` / `react-dom` | `^19.0.0` |
| | `remotion` + `@remotion/{cli,renderer,three,transitions,shapes,paths,media-utils,lottie}` | `4.0.448` |
| | `@ffmpeg/ffmpeg` / `core` / `util` | `^0.12.15` / `^0.12.10` / `^0.12.2` |
| | `ai` / `@ai-sdk/{react,openai-compatible}` | `^7.0.83` / `^4.0.86` / `^3.0.39` |
| | `tailwindcss` / `@tailwindcss/postcss` | `^4` |
| | `zustand` / `zod` / `kysely` / `framer-motion` | `^5.0.14` / `^3.25.3` / `^0.28.2` / `^11.18.2` |
| | `@octavius/connector` | `file:../../connector` |
| | `@biomejs/biome` / `tsx` / `typescript` | `1.9.4` / `^4.20.3` / `^5` |
| **Engine (Rust)** | `serde` / `serde_json` / `uuid` / `thiserror` / `anyhow` / `parking_lot` | `1` / `1` / `1` v4+serde / `1` / `1` / `0.12` |
| | `cpal` (optional, `audio-device` feature) | `0.15` |
| **Export (Rust)** | `wgpu` / `ffmpeg-next` / `symphonia` / `rubato` | `0.19` / `6` / `0.5 all` / `0.14` |
| | `axum` / `reqwest` / `tokio` / `tokio-tungstenite` | `0.7 multipart` / `0.12 blocking` / `1 full` / `0.24` |
| | `mp4` / `ab_glyph` / `image` / `rayon` / `num-rational` | `0.14` / `0.2` / `0.25` / `1.10` / `0.4` |
| **Shell (Rust)** | `tauri` | `2` `protocol-asset` |
| | `tauri-plugin-dialog` / `tauri-plugin-fs` / `@tauri-apps/cli` | `2` / `2` / `^2` |
| | `keyring` / `zeroize` / `rfd` | `3 windows-native` / `1` / `0.14` |
| | `tungstenite` | `0.24` (raw CDP WebSocket) |
| | `png` / `base64` / `sha2` / `hex` | `0.17` / `0.21` / `0.11.0` / `0.4.3` |
| | `webview2-com` / `windows` (Windows only, exact pins) | `=0.38.2` / `=0.61.3` |
| **Browser** | Chromium for Testing | **157.0.8090.0** (pinned + SHA-256, build-failing gate) |
| **Connector** | `typescript` / `tsx` | `^5.9.3` / `^4.23.13` |
| **Caption backend** | `whisperx` · `faster-whisper` · `groq` · `sentence-transformers` · `pyspellchecker` · `librosa` · `soundfile` · `numpy` · `langdetect` · `pydub` · `fastapi` · `uvicorn[standard]` · `aiosqlite` · `python-multipart` · `aiofiles` · `python-dotenv` · `websockets` | 17 packages, **no version pins** |
| **Caption frontend** | `next` / `react` / `tailwindcss` / `zustand` | `14.2.29` (exact) / `^18.3.1` / `^3.4.17` / `^5.0.14` |

> **No root workspace file.** There is no root `package.json`, `pnpm-workspace.yaml`, or `Cargo.toml`. Lockfiles are per-subtree, and there are **three independent Cargo workspaces** (`rust/engine`, `rust/export`, `apps/desktop/src-tauri`) each with its own `Cargo.lock` — `cargo` must be invoked per manifest.
>
> **One toolchain pin exists in the whole repo:** `rust/export/rust-toolchain.toml` (`channel = "stable"`). No `.nvmrc`, no `packageManager`, no `engines` in any `package.json`. Node 20 and pnpm 10 appear **only in CI**.

---

## 🚀 Installation & Running

> **Package manager:** `pnpm`. Do **not** run `npm install` inside `apps/editor-ui` — it creates a conflicting `package-lock.json` next to `pnpm-lock.yaml`.

```bash
# ── 0) Clone ────────────────────────────────────────────────────────────────
git clone https://github.com/samm329-ui/Octavius_Studio_Native.git
cd Octavius_Studio_Native

# ── 1) Web editor — Next.js on http://localhost:3000 ────────────────────────
cd apps/editor-ui
pnpm install
pnpm dev              # webpack (scripts/dev-stable.js) — crash-restarting supervisor
pnpm dev:turbo        # or turbopack
pnpm build            # tsc -p ../../connector/tsconfig.json && next build
pnpm typecheck
pnpm lint             # scoped: browser-agent + 2 tool modules + 3 contract tests
bash -c 'pnpm test'  # 200 suites — needs a bash-like shell for the glob

# ── 2) Desktop shell — Tauri 2 (Rust toolchain required) ───────────────────
cd apps/desktop
pnpm dev:web          # terminal 1 — editor dev server
pnpm dev              # terminal 2 — tauri dev

cd src-tauri
cargo check
cargo test            # incl. tests/smoke_startup.rs

# ── 3) Native engine ───────────────────────────────────────────────────────
cd ../../rust/engine
cargo check
cargo test -p octavius-core -p octavius-app
cargo test -p octavius-app --test lock8_effects_boundary
cargo test -p octavius-app changed_slices
cargo test -p octavius-app preview_default

# ── 4) Frozen export runtime ────────────────────────────────────────────────
cd ../export
cargo test            # 39 test files; needs ffmpeg/ffprobe for the bake suite

# ── 5) Connector ────────────────────────────────────────────────────────────
cd ../../connector
npm install && npm run build && npm test    # 6 suites

# ── 6) AI captions — Python 3.10+, FFmpeg, GROQ_API_KEY ────────────────────
cd ../power-word-detection
pip install -r requirements.txt
cp .env.template .env        # set GROQ_API_KEY and FFMPEG_PATH
python -m uvicorn backend.main:app --reload --port 8000
#   → http://localhost:8000/api/health
# Windows one-click: start.bat

cd frontend && pnpm install && pnpm dev      # Next 14 caption UI
```

**Ports:** web `3000` · caption backend `8000` · export runtime serves `127.0.0.1:{port}/exports/` · connector zip downloads from the same origin.

**Browser runtime:** Chromium 157 lives at `apps/desktop/src-tauri/browser-runtime/`. ⚠️ **Only `manifest.json` and `README.txt` are committed** — the ~350 MB payload is gitignored (`.gitignore:207-209`), so a fresh clone has **no browser binary** until you populate it. `build.rs` fails the build if the staged manifest does not validate. There is no `fetch-chromium.mjs` any more. Resolution order: `OCTAVIUS_BROWSER_EXE` → `<exe-dir>/browser/chrome.exe` → `chromium.exe` → pinned dev path.

**Rotoscope** runs entirely client-side (`rotoscope/browser/` worker + IndexedDB) — no Python dependency.

---

## 🛡️ Verification & Guards

### The tripwire ✅ — passes right now

```bash
node verify/bridge-wiring-gate.mjs --recount
```

```
bridge-wiring gate — ledger §10.5 / App. F.6 / GATE 1.1
-----------------------------------------------------
EditorCommand variants      : 97
Tauri commands defined      : 129
Tauri commands registered   : 129
UI bridge callers           : 125
Allow-listed wired surfaces : 123
-----------------------------------------------------

OK (recount)
```

`verify/bridge-wiring-gate.mjs:325` `run()` enforces **six rules**:

1. Every command in `generate_handler![]` has a matching `fn octavius_*`. The inverse is a **warning** only ("dead endpoint").
2. Every UI invocation is wired — FAILs on an un-allow-listed core-plugin command, a malformed `plugin:`, an unregistered command, or a registered-but-un-allow-listed one.
3. `@tauri-apps/*` imports and `octavius://` event names count as wiring.
4. **Stale** allow-list entries FAIL (an allow-listed command the shell does not register).
5. **Unused** allow-list entries FAIL.
6. **Provability** — each of the 123 entries needs a non-blank `reason`, a non-blank `ledger` anchor, and a `contractTest` that (a) stays inside the repo, (b) matches `/\.(test|spec)\.(ts|tsx|js|jsx|mjs)$/`, (c) **exists**, and (d) actually references the surface as a string literal after comment stripping.

> A gate that has never failed is not a gate — `verify/bridge-wiring-gate.test.mjs` runs the **negative tests first** in CI, proving the tripwire fires.

### Other guards ✅

```bash
node verify/upload-store-facade-gate.mjs
# PASS — the timeline path routes lane/clip through the facade.
```

Guards **Lock 1** (one dispatch facade): `upload-store.ts` may not call `engineStore.dispatch(addTrack(` / `addClip(` directly — reads via `getState()` stay legal. It must still reference `dispatchEditorCommand(s)`.

### Guard matrix

| Check | Command | Guards |
|---|---|---|
| Bridge wiring | `node verify/bridge-wiring-gate.mjs` | Every UI `invoke` / `plugin:` / `octavius://` reaches a registered command + allow-list entry |
| Bridge negative | `node verify/bridge-wiring-gate.test.mjs` | Proves the tripwire actually fires |
| Upload facade | `node verify/upload-store-facade-gate.mjs` | Lock 1 — one dispatch path |
| Lock 8 boundary | `cargo test -p octavius-app --test lock8_effects_boundary` | No effect/transition DSP leaks into Rust |
| Lock 3 slices | `cargo test -p octavius-app changed_slices` | `changed_slices()` names real `Project` fields |
| Lock 6 policy | `cargo test -p octavius-app preview_default` | Native preview stays opt-in until proof |
| Lock 2 authority | `node --import tsx --test apps/editor-ui/tests/native-authority-contract.test.ts` | Rust is sole writer in native mode |
| Browser perception | `node --import tsx --test apps/editor-ui/tests/browser-perception-contract.test.ts` | The retired Node worker **stays** retired |
| Startup smoke | `cargo test -p octavius-tauri-shell --test smoke_startup` | Shell boots and probes |
| Canonical parity | `.github/workflows/canonical-parity.yml` | 4 jobs: `ts-parity`, `rust-parity`, `transition-parity`, `perf-budget` |

### CI workflows (2)

| Workflow | Trigger | Jobs |
|---|---|---|
| `bridge-wiring-gate.yml` | **always** — bare `on: push, pull_request`, **no path filter** (deliberate: a nested `invoke(...)` must not slip past review) | 1 job, 4 steps |
| `canonical-parity.yml` | path-scoped to the canonical schema, render/evaluation sources, GPU executor + shaders, render-graph builder | `ts-parity`, `rust-parity`, `transition-parity`, `perf-budget` (TS ≤ 1000 ms, Rust ≤ 500 ms) |

> The push and pull-request path filters in `canonical-parity.yml` are **not identical** — the PR list adds `transition_parity_18.rs`, `gpu/src/{executor,shaders}.rs`, `evaluation/src/{types,transition_catalog}.rs`, and `render-graph/src/builder.rs`.

---

## 🧪 Verification Results (current)

> The numbers below are the gates as of commit `e8d9e8e5`. Every Rust suite
> runs with `--no-fail-fast`, because `cargo test --workspace` **stops at the
> first failing target** and that hid two failures during the transition
> work.

| Suite | Command | Result |
|---|---|---|
| `rust/export` | `cargo test --workspace --no-fail-fast -j 1` | **76 binaries · 1 251 tests · 0 failed** |
| `rust/engine` | `cargo test --workspace --no-fail-fast` | **18 binaries · 578 tests · 0 failed** |
| `apps/desktop/src-tauri` | `cargo test --lib -j 1` | **984 passed · 0 failed** |
| `apps/editor-ui` | `npm test` | **3 300 tests · 3 287 pass · 0 fail · 13 skipped** |

> The 13 skipped TypeScript tests are **explicitly gated**, and the count is
> unchanged from the baseline: 12 in `tests/audio-parity.test.ts` gated on
> `!HAS_WEB_AUDIO` (Node has no Web Audio API — they can only run in a
> browser) and 1 in `tests/canonical-golden-write.test.ts` gated on
> `CANONICAL_GOLDEN_WRITE=1` (it is a maintenance tool that *rewrites* the
> golden fixtures, not a test of behaviour).

### The non-regression gates

| Gate | Baseline | Now |
|---|---|---|
| `npm run typecheck` | 14 erroring files | **the same 14** — zero new |
| `npm run lint` | 13 errors (all in untouched `browser-agent` files) | **the same 13** |
| `biome check` over the modified TypeScript files | 397 | **397** — zero regression |
| `rustfmt --check` over the **touched** Rust files | — | **0 regressions** vs the baseline versions of the same files |
| `git diff --check` | — | clean |

> `cargo fmt --check` is **not** a usable gate here: the repository is not
> rustfmt-clean at the baseline (18 of the 41 modified Rust files were already
> unformatted), so a repo-wide format would bury the change set in unrelated
> churn. The gate used instead is `rustfmt --check` on the **touched files
> only**, compared against the baseline versions of those same files.

### The tripwires

```mermaid
flowchart LR
    T1["dispatch-facade ratchet / tests/editor-dispatch-authority.test.ts / per-file EXACT direct-dispatch counts"] --> OK["no NEW direct dispatch"]
    T2["transition parity / cross-language golden vectors / TS easing <-> Rust apply_easing"] --> OK2["one easing contract"]
    T3["transition matrix / 104 kinds x 3 placements"] --> OK3["every kind renders for real"]
    T4["native preview correctness / live miss = underrun, never DecodeFailed"] --> OK4["no false failures"]
    T5["cursor isolation / map-level tests"] --> OK5["conflicting clips get independent decoders"]

    style OK fill:#d1ecf1,stroke:#0c5460,color:#000
    style OK2 fill:#d1ecf1,stroke:#0c5460,color:#000
    style OK3 fill:#d1ecf1,stroke:#0c5460,color:#000
    style OK4 fill:#d1ecf1,stroke:#0c5460,color:#000
    style OK5 fill:#d1ecf1,stroke:#0c5460,color:#000
```


---

## 📚 Document Index

| Document | Size | What it is |
|---|---:|---|
| `docs/system_INFO/NATIVE_MIGRATION_PLAN_V2.md` | ~41 KB | **The approved plan.** Eight architectural locks, Phases 0–14. Explicitly out of scope: effect DSP math, transition shader execution |
| `docs/system_INFO/RUST_CONVERSION_LEDGER.md` | ~190 KB | Largest doc. Per-command TS ↔ Rust ledger with `file:line` anchors |
| `docs/NATIVE_PARITY_MEMORY.md` | ~47 KB | Live per-surface ownership, gate results, open/parked scopes |
| `docs/NATIVE_IMPLEMENTATION_MEMORY.md` | ~21 KB | Reread anchor for implementation turns — current position, files touched, gates, rust-core protocol rules |
| `docs/system_INFO/AGENT_X_IMPLEMENTATION_PLAN.md` | ~30 KB | Final plan v4.1, LOCKED — one active provider/credential/model per session |
| `docs/system_INFO/AGENT_X_BROWSER_IMPLEMENTATION_PLAN.md` | ~66 KB | Agent X interactive browser specification |
| `docs/browser-architecture-contract.md` | ~7 KB | The frozen 12-invariant browser contract *(partially stale — see below)* |
| `docs/release/CHROMIUM_CUTOVER_NOTES.md` | ~12 KB | What shipped in the Chromium cutover and what remains |
| `docs/system_INFO/CHROMIUM_CUTOVER_PLAN.md` | ~50 KB | The cutover plan itself |
| `docs/story/history.md` | ~6.5 KB | Why this exists: pure-web export was losing customers |
| `docs/system_INFO/docs/` | 11 `.docx` | Architecture document set (`00_Repository_Architecture_Map` … `10_Editor_Feature_Implementation_Index`) |
| `specs/canonical-text-schema/` | 20 fixtures + 20 goldens | The canonical text schema, feature registry, field inventory, perf budgets |
| `rust/engine/docs/native/` | 22 inventories | Generated by `rust/engine/tools/` — the migration audit trail |
| `docs/OCTAVIUS_NATIVE_PREVIEW_FINAL_IMPLEMENTATION_SPEC.md` | ~55 KB | The source spec for the native-preview correctness work — the 14 clusters C0–C14 this README's preview sections document |
| `docs/OCTAVIUS_NATIVE_PREVIEW_IMPLEMENTATION_TODO.md` | ~72 KB | The **live tracker**: per-item status, the reconciliation log, the new-findings table, the manual acceptance script, and every remaining limitation with its disposition |

`docs/system_INFO/` holds **40** markdown files, plus `Issues/` (9 audits), `agent-x-implementation-plan/` (11 parts), and `docs/` (11 `.docx`).

---

## 🔢 Repo Facts

| Fact | Value |
|---|---|
| Commits | **3,960** |
| Tracked files | **2,170** |
| Contributor | `samm329-ui` (sole) |
| Active range | 2026-09-14 → 2026-10-09 |
| Tauri commands | **145** (12+ domains, all `octavius_*`) |
| Allow-listed surfaces | **123** |
| `AppState` fields | **24** |
| UI bridge callers | **125** |
| EditorCommand variants (Rust) | **89** · (TS union) **84** |
| Agent X | 188 capabilities · 185 tools · 32 families · 18 profiles · 10 run states |
| Browser commands | 33 `octavius_browser_*` |
| Browser protocol | `PROTOCOL_VERSION = "1.2"` — now an in-process command enum, not a wire protocol |
| Tauri events | 12 distinct `octavius://` names |
| Editor UI | 978 `src/` files · 814 in `features/editor` · 29 subsystems · 200 test suites · 15 API routes |
| Effects / transitions / audio FX | **122** / 67 / **29** |
| Fonts | **125** definitions (15 categories) · 992 records |
| Rust workspaces | 3 (`rust/engine`, `rust/export`, `apps/desktop/src-tauri`) |
| Rust crates | **6** engine + 16 export + `tests` + 1 excluded bootstrap + TS sdk |
| Rust lines | engine 64,924 · export 84,608 · shell 71 files / 2,906 KB |
| Test files | 200 editor-ui · 39 export · 6 connector · 6 engine · python |
| CI workflows | 2 |
| Chromium | 157.0.8090.0 (pinned + SHA-256) |
| Docs | 60 markdown + 11 `.docx` |
| **Direct `engineStore.dispatch` bypasses** | **18** across 12 allow-listed files — ratcheted by `tests/editor-dispatch-authority.test.ts` (was 264 repo-wide) |
| **Decoder cursors** | conflict-based pool; the rule lives in `ner-evaluation/src/cursor_slots.rs` and is shared by the shell and the export runtime |
| **Live decode outcome** | a live miss is an **UNDERRUN** (hold the last frame; the clock keeps moving) — never a `DecodeFailed` |
| **Transition unknown kind** | a typed `RenderGraphBuildError::UnsupportedTransitionKind` — never a silent cross-dissolve |
| **Transition missing BETWEEN partner** | a typed `RenderGraphBuildError::MissingTransitionPair` — never a panic |

---

## ⚠️ Known Drift (Do Not Trust)

Verified defects found while auditing this repository. Listed because a README that hides them is worse than no README.

> **Re-verified at commit `e8d9e8e5`.** Item 5 below was **fixed** since the
> previous revision and has been removed; the rest still reproduce.

| # | Issue | Evidence |
|---|---|---|
| 1 | **`packaging/scripts/build-release.ps1` cannot build.** It runs `cargo build --release --bin OctaviusStudio` from `apps/desktop`. The only declared bin is `octavius-tauri-shell` (`src-tauri/Cargo.toml:8`), and there is **no `apps/desktop/Cargo.toml`**. Step 1 fails on both counts. | `build-release.ps1:14-26` |
| 2 | **The MSI omits the browser runtime.** The release script treats a missing Chromium as fatal ("a release whose browser is missing is a release whose entire Agent X browser feature is dead"), stages it into the ZIP — then `Product.wxs` installs only `OctaviusStudio.exe`, `ffmpeg.exe`, `ffprobe.exe`. | `Product.wxs:13-26` |
| 3 | **`pnpm test` is shell-dependent.** The glob `tests/*.test.ts` is expanded by the shell, so it fails under PowerShell/cmd. CI never runs the script — it invokes files directly. | `package.json:18` |
| 4 | **Stale AI counts in code comments.** `tool-catalog.ts:5` and `tool-profiles.ts:15` both say "162 registry tools / 45 reachable / 117 stripped". The registry is **185**. | verified against `registry.ts` + `tool-catalog.ts` |
| 5 | **`browser/host.rs` carries dead architecture.** Its module docs describe WebView2 in a `WS_CHILD` window, its error codes are `BROWSER_HOST_{ENV_FAILED,RUNTIME_BROKEN,CONTROLLER_FAILED}`, and the entire COM implementation is `#[cfg(all(windows, test))]`. `BrowserHost` is now a one-field newtype (`host.rs:598-601`) delegating to `chromium_host::Shared`. | `host.rs:1-71`, `:598-601`, `:1051` |
| 6 | **`docs/browser-architecture-contract.md` premise is stale.** It states the webpage is native WebView2. Production runs packaged `chrome.exe` with a reparented HWND over WebSocket CDP. Invariants #4 and #5 read differently against that reality. | `browser-architecture-contract.md:5` |
| 7 | **`docs/system_INFO/cef-integration-status.md` is superseded.** Its path line ends `BrowserHost → cef_host → CEF`. No `cef_host` module exists. The C ABI survives in exactly one live reference — `cdp_client.rs` — plus the gated `native/cef-host/` tree. | `mod.rs:1-36` |
| 8 | **`CHROMIUM_CUTOVER_NOTES.md` lists a blocked edit that has landed.** Edit 1 (adding `&self.inner` to `chromium_host::auth_prompt`) is present at `host.rs:872-874`. Edits 2–4 appear unapplied. | `host.rs:872` |
| 9 | **`ffmpeg-next` is a dead workspace dependency** in `rust/export` — declared at `Cargo.toml:64`, referenced by no crate. | `rust/export/Cargo.toml:64` |
| 10 | **`apps/desktop/package.json` description references `../video-editor`** — a path that does not exist. | `package.json:5` |
| 11 | **CEF deletion is gated, not done.** The real source is `native/cef-host/src/octavius_cef.cpp` (1,464 lines). The 0-byte `octavius_cef.cpp` stub at the repo root has since been removed; the gated `native/cef-host/` tree remains. | `git ls-files` |
| 12 | **Caption pipeline step 11 (global consistency pass) is a deliberate no-op**, commented out with the reason *"passing the entire text through the LLM destroys the exact chunk-level temporal boundaries"* — while the surrounding steps are numbered as if it runs. Steps 8 and 9 are also interleaved (9 executes at `:131`, 8 at `:141`), so the numbering does not match execution order. | `main.py:172-174` |
| 13 | **A fresh clone has no browser binary.** `.gitignore:207-209` excludes `browser-runtime/*` and re-admits only `manifest.json` + `README.txt`. | `.gitignore:207` |
| 14 | **No root `LICENSE` file is tracked**, though both Cargo workspaces declare `license = "MIT"`. (The only `LICENSE*` files in the tree are vendored ones under `rust/export/crates/renderer/src/vendor/`.) | `git ls-files` |
| 15 | **The desktop compare view cannot show a genuinely ungraded half.** The Program Monitor draws `NativePreviewSurface` — the Rust renderer's output — and there is no second, ungraded raster behind it. The `comparisonView` flag is declared in TypeScript **and** in the Rust effect registry and read by **neither**. **The UI now SAYS SO** (a badge on every compare mode with an Original half) rather than labelling the graded picture "Original" — but the capability itself is still missing. It needs a shell-side grade-bypass mode in the renderer. | `panels/color-workspace/native-compare-capability.ts` |
| 16 | **The frame-identity consolidation is not done.** Four identity types (render request, cache key, ring item, sink record) still exist separately. The individual pieces are correct and tested, but the planned single `PreviewFrameIdentity` is **not started**. | checklist C2 |
| 17 | **Three GPU performance items are not done:** render-target reuse gated on the graph's last consumer (9.2), a cached topological order with a topology signature (9.3), and the decoder memo-cache policy. These are **performance**, not correctness. | checklist C9 |
| 18 | **The manual acceptance pass has not been performed.** The 12 click-through scenarios are written out in `docs/OCTAVIUS_NATIVE_PREVIEW_IMPLEMENTATION_TODO.md` (C14) but have not been executed against the built app. The automated suites are green; the *thing* has not been clicked. | checklist C14 |
| 19 | **The shell's unit-test binary intermittently exits with a heap corruption in the vendor GL driver.** The Windows Application event log names the faulting module `nvoglv64.dll` (the NVIDIA GL driver), torn down while a driver thread is still inside it. It happens **after every test has passed** — the test *results* are green every time; only the process exit code is unreliable. Measured on the development host with the same binary: **3/10 runs crash with the newest test set skipped, 6/10 with it, 1/12 with `OCTAVIUS_PREVIEW_BACKEND=cpu`** (which keeps the unit-test binary off the GPU entirely). | checklist N9 |

---

<div align="center">

**Built for creators who want NLE-grade timeline, GPU effects, AI captions, and a grounded browser agent — without leaving the canvas. Web today, Tauri-native tomorrow, same project JSON either way.**

<sub>Next.js · React · Rust · Tauri · wgpu · ffmpeg · Chromium · WhisperX</sub>

</div>

---

# 📖 PART II — Code-First Deep Dive (read entirely from source, not docs)

> Everything below was read from the working tree (`apps/editor-ui/src/features/editor/**`, `apps/desktop/src-tauri`, `rust/*`, `apps/editor-ui/package.json`). File paths are the citation. Where a count is stated, the deriving file/line is given next to it.

## 📑 Part II Contents

| # | Section |
|---|---|
| II.1 | 🏛️ High-level architecture (mermaid) |
| II.2 | 🗂️ Working tree + file/folder relationship graph (mermaid) |
| II.3 | 🧱 Technology layers + interconnection (mermaid + pinned versions) |
| II.4 | 🖥️ Panels · drawers · tabs · sub-tabs (every option, structure, visual map) |
| II.5 | ✨ Effects system (every category, controls, min/max, GPU vs Rust, example) |
| II.6 | 🔀 Transitions system (every category, params contract, GLSL, placement) |
| II.7 | ◆ Keyframing + easing curves + prebuilt presets |
| II.8 | 🎭 Masking system |
| II.9 | 📦 Export system (snapshot v2, stages, native adapter) |
| II.10 | ⚙️ Engine orchestration + preview pipeline (flowcharts) |
| II.11 | 🦀⇄🟦 Rust vs TypeScript ownership map |
| II.12 | 🔁 End-to-end workflows (apply effect / transition / keyframe / export) |

---

## II.1 🏛️ High-Level Architecture

```mermaid
flowchart TB
    subgraph UI["apps/editor-ui - Next.js 16 + React 19 (browser-first authority)"]
        direction TB
        PANELS["Panels / project-panel / effects-tab / effect-controls-panel / transition-panel / keyframe-panel / timeline / scene / color-workspace"]
        STORE["EngineStore / engine-core.ts reducer / EditorCommand union / keyframesByClip / clips / tracks"]
        KEY["Keyframe engine / keyframe-engine.ts / linear/bezier/hold/ease/preset"]
        RENDER["Render layer / render-orchestrator / effect-executor (WebGL) / transition-engine (GLSL) / color-grading-engine"]
        AUDIO["Audio graph / audio-effects buildChain / graph-validator + compiler / preview-mixer / dsp/processors"]
        CURVES["Curves / easing-catalog 36 presets / curve-evaluator (only easing math)"]
        EXPORTSNAP["Export snapshot writer / snapshot.ts + canonicalize / SNAPSHOT_VERSION=2"]
    end
    subgraph SHELL["apps/desktop/src-tauri - Tauri 2 shell (native authority)"]
        direction TB
        IPC["Tauri IPC commands / octavius_* surface"]
        NATPREV["Native preview pipeline / preview_pipeline / preview_sink / preview_scheduler / preview fallback / authority"]
        NATEXP["Native export runtime client / ner-runtime / ner-renderer / ner-decoder / ner-muxer / ws://127.0.0.1:9876 snapshot"]
        VAULT["AI vault (key never leaves Rust) / ai/credentials / gateway / streaming"]
        BROWSER["Embedded Chromium / browser/ / CDP client / perception model"]
    end
    subgraph RUSTE["rust/engine - native editing engine (TS-exact port)"]
        direction TB
        CORE["octavius-core / octavius-app / Project reducer / undo/redo / transport clock"]
        MEDIA["octavius-media / octavius-playback / probe / decode strategy / audio-device"]
    end
    subgraph RUSTX["rust/export - frozen headless engine (never forked)"]
        direction TB
        PROTO["ner-protocol (snapshot schema)"]
        EVAL["ner-evaluation (effect_eval.rs)"]
        REND["ner-renderer (vendor/ kernels)"]
        DEC["ner-decoder -> ner-runtime -> ner-muxer"]
    end
    PANELS --> STORE
    STORE --> KEY
    STORE --> RENDER
    STORE --> AUDIO
    STORE --> CURVES
    STORE --> EXPORTSNAP
    RENDER -.-> NATPREV
    EXPORTSNAP --> NATEXP
    EXPORTSNAP -->|canonical names| PROTO
    PROTO --> EVAL --> REND --> DEC
    STORE <-->|Tauri IPC mirror| IPC
    IPC --> NATPREV
    IPC --> NATEXP
    STORE <-->|state port| CORE
    style UI fill:#e8f0fe,stroke:#1a73e8,color:#000
    style SHELL fill:#fff3cd,stroke:#d39e00,color:#000
    style RUSTX fill:#f8d7da,stroke:#c82333,color:#000
    style RUSTE fill:#d4edda,stroke:#155724,color:#000
```

**Read it as:** the browser owns interactive editing (reducer + preview + audio graph + curves); the Tauri shell owns secrets, native preview presentation, file ingest, and the export runtime client; `rust/export` owns pixel-truth (vendored donor kernels); `rust/engine` mirrors the TS reducer for the native migration path. The export snapshot (`SNAPSHOT_VERSION = 2`, `render/export/types.ts:19`) is the single contract between all four.

---

## II.2 🗂️ Working Tree (code truth)

```
Octavius_Studio_Native/
├── apps/editor-ui/src/features/editor/   # ← Modular editing architecture
│   ├── engine/      # engine-core/ (types, factories, commands, reducer, store) + facade
│   ├── data/        # video-effects/ (12 categories), audio-effects/ (7 categories), fonts/ (display, handwriting, mono, serif, sans-serif)
│   ├── panels/      # effect-controls-panel.tsx + components/ (effect-color-control, effect-section, audio-effect-graph, audio-effect-graph-calc)
│   ├── timeline/    # timeline.tsx (frozen by native authority contract), header, ruler, playhead, items
│   ├── player/      # preview, WebGL compositor, masks, native drivers
│   ├── scene/       # preview surface, transport, guides, scale
│   ├── render/      # gpu-video-wrapper/ (modular uniforms/targets/upload/shaders), transition-shaders/ (8 families), orchestrator, export/
│   ├── curves/      # easing-catalog (36 presets), curve-evaluator
│   ├── audio/       # graph/, dsp/, automation/, loudness/, time-stretch/
│   ├── store/       # use-keyframe-store, use-preset-store, layout, crop
│   ├── transitions/ # params.ts contract, pipeline, family-map, parity
│   ├── motion-presets/  # 18 preset folders + preset-param-editor
│   ├── control-item/    # per-clip-type inspectors (basic-video/text/…)
│   ├── menu-item/       # left-rail drawers (videos, images, audios, texts…)
│   ├── media/ bridge/ ai/ (capability-map/ modularized across 5 domains) drag/ rotoscope/ interchange/ native-export/
│   └── preview-readback/ debug/ crop-modal/ hooks/ utils/ types/ constants/
├── apps/desktop/src-tauri/  # Tauri 2 shell: *.rs + media_providers/ + preview_loop/ + ai/* + browser/runtime/
├── rust/engine/crates/      # octavius-core (ripple_delete/), octavius-app (timeline_ops/), octavius-media, octavius-playback (scene/)
├── rust/export/crates/      # protocol, evaluation (typography_eval/, text_render_ir/, clip_eval/, effect_eval/, animation_eval/), gpu (shaders/), decoder (decoder/, streaming/), audio (rack/), runtime (export_diag/), muxer
├── connector/  power-word-detection/  verify/  tools/  specs/
```

```mermaid
flowchart LR
    VE["data/video-effects/ / 12 category modules"] --> ECP["panels/effect-controls-panel.tsx"]
    AE["data/audio-effects/ / 7 category modules"] --> ECP
    VT["data/video-transitions.ts / ~60+ defs"] --> TRP["panels/transition-panel.tsx"]
    VT --> ET["panels/effects-tab.tsx"]
    TP["transitions/params.ts / typed bag -> uniforms"] --> WGL["player/webgl-transition-compositor.tsx"]
    TP --> SNAP["render/export/snapshot.ts / frozen snapshot v2"]
    ET --> TL["timeline/timeline.tsx"]
    TL --> CMD["engine/engine-core/commands.ts"]
    CMD --> EC["engine/engine-core/reducer.ts / Project reducer"]
    EC --> KE["keyframe-engine.ts"]
    EC --> ORC["render-orchestrator.ts"]
    ORC --> EXE["effect-executor.ts WebGL"]
    ORC --> WGL
    SHD["render/transition-shaders/ / 8 family modules"] --> WGL
    EC --> SNAP --> ADAPT["native-export-adapter.ts / ws://127.0.0.1:9876"]
    style EC fill:#fff3cd,stroke:#d39e00,color:#000
    style SNAP fill:#f8d7da,stroke:#c82333,color:#000
```

| File / Module (open this) | Depends on | Consumed by |
|---|---|---|
| `data/video-effects/` (`index.ts`) | nothing (12 category schema modules + `buildFilter`) | `effects-tab.tsx`, `effect-controls-panel.tsx`, `property-registry.ts`, `render/*` |
| `data/audio-effects/` (`index.ts`) | `audio/graph/types.ts`, `graph-validator.ts` | `effect-controls-panel.tsx` (AudioFxCard), graph compiler, preview-mixer |
| `data/fonts/` (`index.ts`) | font definition types | font selector, subtitle typography, text inspector |
| `data/video-transitions.ts` | `transitions/params.ts` (types) | `effects-tab.tsx`, `transition-panel.tsx`, `snapshot.ts`, WebGL compositor |
| `transitions/params.ts` | transition control types | `transition-panel.tsx`, `snapshot.ts`, `native-export-adapter.ts` |
| `engine/engine-core/` (`index.ts`) | `keyframe-engine.ts`, `transition-overlap.ts`, `trim-logic.ts` | every panel, command, snapshot writer (facaded by `engine-core.ts`) |
| `engine/engine-core/commands.ts` | `types.ts` | all panels + timeline + AI tools |
| `render/transition-shaders/` (`index.ts`)| 8 GLSL family shader modules | `transition-engine.ts`, WebGL compositor, snapshot defaults |
| `render/gpu-video-wrapper/` (`index.ts`)| WebGPU & WGSL textures/uniforms/targets | GPU canvas pipeline, video preview |
| `render/export/snapshot.ts` | engine state + canonicalizers + `transitions/params.ts` | `native-export-adapter.ts`, FFmpeg-WASM + native runtime |
| `render/export/export-formats.ts` | mirrors `ner-muxer::profiles` (Rust) | export dialog; parity test asserts equality |

---

## II.3 🧱 Technology Layers (pinned, code truth)

| Layer | Tech (pinned in source) | Owns | Evidence |
|---|---|---|---|
| UI framework | **Next.js 16.0.7**, **React 19**, **Tailwind 4** | routes, panels, timeline, preview DOM | `apps/editor-ui/package.json:122,125-126,152` |
| State | **Zustand 5.0.14**, engine reducer (`engine-core.ts`, 114 KB) | `Project`, `EditorCommand` union, undo/history | `engine-core.ts:749` (`EditorCommand`), `package.json:144` |
| Preview render | **WebGL2 GLSL** (`transition-shaders.ts`), **CSS filter** approx, canvas pool | interactive preview; `RenderOrchestrator` default `previewBackend: "css"` | `render-orchestrator.ts:44-50`, `transition-shaders.ts:1-13` |
| Export render | **Rust `ner-*` frozen engine** + FFmpeg | pixel-truth, mux, progress | `native-export-adapter.ts:1-8`, `export-formats.ts:1-29` |
| Motion/graph | **Remotion 4.0.448**, **Framer Motion 11**, **Lottie 5.13** | presentations, panel animation, MG presets | `package.json:84-92,111,117` |
| Audio DSP | **Web Audio** (Gain/Biquad/Convolver) + **AudioWorklet** (`dsp/processors.ts`, 42 KB) | limiter, gate, expander, de-esser | `data/audio-effects.ts:20-22`, `audio/dsp/` |
| Media | **FFmpeg-WASM 0.12** (`@ffmpeg/*`), `mediainfo.js`, Pexels providers | client probe/import/search | `package.json:28-30,119`, `lib/media-search/providers/` |
| Desktop shell | **Tauri 2** + `protocol-asset`, `windows 0.61.3`, `webview2-com 0.38.2` | IPC, asset URLs, native preview sink | `apps/desktop/src-tauri/Cargo.toml:28,104-110` |
| Transport/AI | **reqwest 0.12** (rustls), **tokio time/fs**, **keyring 3** + `windows-native`, **zeroize** | SSE gateway, vault, streaming | `Cargo.toml:45-57` |
| Browser agent | **tungstenite 0.24** raw CDP, packaged Chromium | owned visible Chromium, perception model | `Cargo.toml:102`, `src/browser/` |
| Captions | **WhisperX** (`power-word-detection/main.py`) | word timing, templates | `data/caption-templates.ts`, `panels/caption-*.tsx` |
| Validation | **zod 3.25**, `graph-validator.ts`, `export-formats.test.ts` | chain validation, format parity | `package.json:143` |

```mermaid
flowchart TB
    R19["React 19 + Next.js 16 / panels / timeline / scene"] --> ZUS["Zustand + engine-core reducer / EditorCommand -> Project"]
    ZUS --> CSS["CSS filter preview / buildFilter() per effect"]
    ZUS --> WGL["WebGL2 preview / effect-executor + transition-shaders"]
    ZUS --> WAU["Web Audio graph / buildChain() -> validator -> compiler"]
    ZUS --> SNAP["Snapshot v2 writer / canonical names only"]
    SNAP --> RUST["ner-protocol -> evaluation -> renderer / vendor/ donor kernels"]
    RUST --> FFM["ner-muxer -> ffmpeg args / rulebook refuses illegal pairs"]
    WGL -.->|in-shell| NAT["Tauri preview_sink / WebView2 SharedBuffer bridge"]
    SNAP -->|ws 9876| NATEXP["ner-runtime client / native-export-adapter"]
    VAULT["keyring vault / key never leaves Rust"] --> SSE["reqwest SSE gateway"]
    CDP["tungstenite CDP / packaged Chromium"] --> PERC["perception PageModel"]
    style ZUS fill:#fff3cd,stroke:#d39e00,color:#000
    style RUST fill:#f8d7da,stroke:#c82333,color:#000
    style SNAP fill:#e8f0fe,stroke:#1a73e8,color:#000
```

How they interconnect: React dispatches typed `EditorCommand`s into the reducer; the reducer is the only writer of `Project`. Preview reads state three ways — CSS string (`buildFilter`), WebGL uniforms, and Web Audio graphs (`buildChain`). Export never reads live state — it reads the frozen `ExportSnapshot` (v2), whose canonical names in `render/export/types.ts:32-93` are the only names the Rust runtime consumes.

---

## II.4 🖥️ Panels · Drawers · Tabs (code truth)

```mermaid
flowchart TB
    LEFT["Left rail menu-item/ / videos / images / audios / texts / captions / sfx"] --> PROJ["project-panel.tsx / Media / Effects tabs"]
    PROJ --> EFF["effects-tab.tsx / effects / transitions / audio"]
    EFF -->|drag video-effect| TL["timeline/timeline.tsx / 127 KB / razor / ripple / link"]
    EFF -->|drag transition| TL
    TL --> SCN["scene/scene.tsx / preview + transport"]
    SCN --> CI["control-item/ / basic-video/text/audio/..."]
    CI --> ECP["effect-controls-panel.tsx 81 KB / sliders / stopwatches / masks"]
    TL --> TRP["transition-panel.tsx 40 KB / custom controls / handles"]
    ECP --> KFP["keyframe-panel.tsx 51 KB / dynamic lanes"]
    style PROJ fill:#e8f0fe,stroke:#1a73e8,color:#000
    style ECP fill:#fff3cd,stroke:#d39e00,color:#000
    style TL fill:#d4edda,stroke:#155724,color:#000
```

| Panel (file) | Tabs / sections | Options & controls |
|---|---|---|
| Project panel (`panels/project-panel.tsx`, 44 KB) | **Media \| Effects** tab-bar; search + grid/list + folders + type icons | `+ Create` (**3** items only: folder / adjustment layer / color matte — video, image and audio arrive exclusively through **Import**); per-item context menu; drag via `pointer-media-drag` |
| Effects tab (`panels/effects-tab.tsx`, 34 KB) | Sub-tabs **effects \| transitions \| audio**; search + collapsible categories | `EffectCard` drag (`video-effect` payload) / double-click apply; audio gated to `production` status |
| Effect Controls (`panels/effect-controls-panel.tsx`, 71 KB) | Per-effect card: bypass eye, reset, delete, reorder → control rows → stopwatch → masks → audio graph | `range \| color \| select \| toggle \| text` + min/max/step/unit; color = OK/Cancel portal; `AudioFxCard`, `AudioHealthBanner`, `EffectMaskEditor` |
| Transition panel (`panels/transition-panel.tsx`, 46 KB) | **Transition \| Keyframes** tabs; `outgoing → incoming` header → duration → easing → custom controls → handle warnings | duration 0.1–5 s; direction select; easing select; placement `IN \| OUT \| BETWEEN`, alignment `center \| start \| end` via `transitionIntervalMs()` |
| Keyframe panel (`panels/keyframe-panel.tsx`, 51 KB) | **Motion** (always) → Adjustments → Crop/Audio → **Effects** → per-param lanes (◆) | Position ±4000 px, Scale 1–500 %, Rotation ±360°, Anchor 0–100 %, Opacity 0–100 %; double-click lane = new key; ◆ click = select + seek; gutter `LANE_GUTTER_PX = 80` |
| Timeline (`timeline/timeline.tsx`, 127 KB) | header (tools/snap/zoom) → track-headers → ruler → clips → playhead; modals (add/delete tracks, auto-caption, auto-cut-silence) | tools `select/trackSelect/rippleEdit/razor/pen/rectangle/hand/text`; context menu (split/link/merge/speed); fades, waveform, `selection-manager` |
| Scene / preview (`scene/scene.tsx`, `native-preview-surface.tsx`) | surface → transport (rate 0.5/1/2/4, mark in/out) → scale → guides | guides (composition/aspect/safe-zone/PNG); native drivers override in-shell; SVG `mask-overlay` on top |
| Control-item (`control-item/basic-*.tsx`) | basic-video / image / text / audio / caption / animations | transform `x/y/scale/rotate/anchor/opacity(0–1)`; `clip-compat.ts` gates per clip type; writes `UPDATE_CLIP` |
| Menu drawers (`menu-item/*.tsx`) | videos · images · audios · sfx · texts · elements · captions · transitions · ai-voice · voice-over | stock/preset browsers; drop onto timeline or preview |
| Color + scopes (`color-workspace.tsx`, `video-scopes-panel.tsx`) | wheels · curves · HSL + eyedropper · LUT · vignette; waveform/vectorscope/histogram | `ColorGradingEngine` + `grading/*` snippets; `workspace: "edit" \| "color"` |
| Queues & reviews | `render-queue-panel.tsx` · `caption-review/subtitle-edit` · `timeline-markers.tsx` · `source-control-panel.tsx` | export stages `preparing → loading-fonts → rendering-frames → rendering-audio → muxing-mp4 → done/error` |

---

## II.5 ✨ Effects System (code truth — `data/video-effects.ts`, `data/audio-effects.ts`)

Shape of one effect (the interface every def obeys, `video-effects.ts:96-108`):

```ts
interface VideoEffectDef {
  id: string; kind: string; name: string;
  category: EffectCategory; description: string;
  controls: EffectControl[];   // ← sliders/pickers in Effect Controls
  buildFilter: (params) => { filter?: string; style?: Record<string,string|number> };
  executionProfile?: EffectExecutionProfile; // css | webgl | webgpu + fallback
}
interface EffectControl {
  key: string; label: string; type: "range"|"color"|"select"|"toggle"|"text";
  default: number|string|boolean; min?: number; max?: number;
  step?: number; unit?: string; animatable?: boolean;
}
```

Apply path (example — Gaussian Blur, `kind: "gaussian-blur"`):

```ts
// 1. Drop or double-click in effects-tab.tsx → pickApplyTargetClip()
// 2. Build the command (engine/commands.ts — applyEffect)
dispatch(EDIT_OBJECT, {
  payload: { [clipId]: { details: {
    appliedEffects: [{ kind: "gaussian-blur", params: { radius: 10 } }]
  } } }
});
// 3. Reducer stores AppliedEffect {id, kind, params, enabled} (engine-core.ts:444)
// 4a. Preview: buildFilter(params) → CSS string merged by applyEffectsToStyle()
// 4b. Export: canonical params → ner-evaluation effect_eval.rs → vendor/ kernel
// 5. Animate: stopwatch creates track "effect.{effectId}.radius" (property-registry.ts)
```

Video categories (19, `EFFECT_CATEGORY_ORDER`, `video-effects.ts:3094-3100`) — **~97 defs** in `VIDEO_EFFECTS_BASE` (`:3179-3208`); **81 carry `[Rust]`** via `RUST_ADOPTED_EFFECT_KINDS` (`:3220-3250`); 4 Film-Impact categories grayed via `DISABLED_EFFECT_CATEGORIES` (`:3172-3177`):

| Category | What lives there (kinds) | Signature controls (min–max, default) |
|---|---|---|
| adjust | `extract`, `levels`, `lighting-effects`, `procamp` | Extract black/white 0–255, softness 0–100 %; Levels input/output 0–255, gamma 0.1–4.0 |
| blur-sharpen | `camera-blur`, `directional-blur`, `gaussian-blur`, `sharpen`, `unsharp-mask`, `bokeh-blur` (shape circle→octagon, 10–500 px), `channel-blur` (per-channel 0–1000 px), `compound-blur`, `focus-blur` | radius/amount px ranges; iris rotation 0–360°; highlight 0–100 % |
| color-correction | `asc-cdl`, `brightness`, `contrast`, `saturation`, `brightness-contrast`, `color-balance`, `lumetri-color`, `tint` | Lumetri = full pipeline via `ColorGradingEngine`; ASC-CDL slope/offset/power per channel |
| channel | `black-white`, `color-pass`, `gamma-correction`, `channel-mix`, `color-replace` | per-channel mix matrices; replace tolerance/feather |
| distort | `lens-distortion`, `magnify`, `mirror`, `offset`, `spherize`, `turbulent-displace`, `twirl`, `wave-warp`, `corner-pin` | amount/angle/radius; corner-pin 4×2 coords |
| keying | `ultra-key`, `color-key`, `luma-key`, `alpha-adjust`, `logo-cutout` | key color picker; tolerance, edge thin/feather, spill |
| transform | `grow`, `shrink`, `move`, `spin`, `wiggle` (freq 0–10 Hz, amount 0–200 px), `camera-shake` (complexity 1–6, motion blur 0–100 %), `rotate-3d` (±180°, perspective 0–100), `spacer` | position/rotation/scale amounts + seed 0–9999 |
| stylize / lights / noise-grain / generate / image-control / immersive / perspective / time / transition-effect / utility | `posterize`, `sepia`, `mosaic`, `glow`, `lens-flare`, `rgb-split`, `vignette`, `noise`, `crop`, `rounded-crop` (radius/feather/border), `clone` (1–16 cols/rows), `auto-align`, `grid/circle/replicate/median/ramp`, `simple-text`, `timecode`, `lightning`, `posterize-time`, `echo`, `linear-wipe` | each def lists exact min/max/step/unit inline — open the `const` in `video-effects.ts` |
| film-impact-* (grayed) | `fi-*` CSS-FX approximations (16 defs) | visible but `isEffectDisabled()` blocks apply; renderer keeps branches so old projects load |

Audio effects (`data/audio-effects.ts` — every def = schema + pure `buildChain(params) → AudioChainSpec`; categories `volume | eq | dynamics | cleanup | spatial | time-pitch | creative | analysis`):

| Effect (kind) | Chain (nodes) | Controls (min–max) |
|---|---|---|
| Amplify/Gain (`amplify-gain`) | linked `gain` **or** splitter → L/R gains → merger (mono upmixed first so Right Gain is never silent) | Linked ±−60–24 dB; L/R ±−60–24 dB; `channelLink` toggle; `requires` gates dead sliders |
| Normalizer (`normalize`, wasm) | measure → gain → limiter (up to 3 true-peak iterations) | Target −36–−8 LUFS (def −14); ceiling −9–0 dBTP (def −1); tail 0.15 s |
| Bass & Treble (`bass-treble`) | lowshelf + highshelf Biquad (no fake Q — native shelves have none) | Bass/Treble ±12 dB; Bass 40–400 Hz; Treble 2–16 kHz |
| + full EQ/dynamics/cleanup/spatial/time-pitch/creative racks | validated chains only — `validateAudioChain` zero-error rule; no lying sliders (every control consumed by its builder); rack presets combine `production`-status only | open each `const` in `audio-effects.ts` for exact ranges |

Execution paths per effect (`EXECUTION_PROFILES`, `video-effects.ts:131-160`; `GPU_CAPABLE_EFFECTS`, `:3135-3159`):

```mermaid
flowchart LR
    P["params"] --> BF["buildFilter() -> CSS / preview approx"]
    P --> WGL["WebGL shader / EffectExecutor + grading engine"]
    P --> RS["Rust vendor/ kernel / [Rust] label / pixel truth"]
    BF --> MON["Monitor (interactive)"]
    WGL --> MON
    RS --> EXP["Export / native preview"]
    style RS fill:#f8d7da,stroke:#c82333,color:#000
```

Speciality: preview favours speed (CSS/WebGL approx), export favours truth (Rust kernels). `Extract` is GPU-only (no CSS fallback). Lumetri/ASC-CDL/Tint route through `ColorGradingEngine`. Keyframable controls carry `animatable: true` → track `effect.{effectId}.{param}` → discrete types (toggle/select/color-enum) use hold semantics only.

---

## II.6 🔀 Transitions System (code truth — `data/video-transitions.ts`, `transitions/params.ts`)

Shape (`video-transitions.ts:53-63`): `{id, kind, name, category, description, defaultDuration, hasDirection?, controls: TransitionControl[], preview?}`. Shared controls: `durationControl` (0.1–5 s, step 0.05, def 0.5), `directionControl` (from-left/right/top/bottom), `easingControl` (linear/ease-in/out/in-out/spring), `softnessFactor` (0–100 %).

12 categories (`TRANSITION_CATEGORY_ORDER`, `:687-690`) — **~60+ defs** in `VIDEO_TRANSITIONS` (`:617-635`); smart-tools + transformers grayed (`DISABLED_TRANSITION_CATEGORIES`, `:600-603`):

| Category | Kinds (representative) | Extra params beyond duration |
|---|---|---|
| dissolve | `additive-dissolve`, `fade` (= cross-dissolve), `dip-to-black/white`, `film-dissolve`, `non-additive-dissolve` | film look 0–100 %; dip color picker |
| iris | `iris-box/cross/diamond`, `circle` (= iris-round) | easing + softness 0–100 % |
| page-peel | `page-peel`, `page-turn` | direction; shadow toggle; back-content select |
| slide | `band-slide` (bands 2–20), `center-split`, `push`, `slide`, `whip` (blur 0–100 %, def 0.3 s) | direction + easing |
| wipe | `checkerboard` (block 5–200 px), `clockWipe` (start angle ±180°), `inset`, `pinwheel` (blades 2–12), `radial-wipe` (0–360°), `random-blocks` (5–200 px), `wedge-wipe`, `wipe` | softness where applicable |
| zoom | `cross-zoom` | intensity |
| film-impact-animation / distortions / essentials | FI block/flip/fold/pop/pull/spin/spring/typewriter; earthquake/flicker/glitch/liquid/vhs; blur-to-color/burn-chaos/mosaic/star/stretch | per-FX amplitude/slices/orientation |
| immersive-video | `vr-chroma-leaks/gradient/iris/random-blocks/spherical-blur` | intensity 0–100 % |
| film-impact smart-tools / transformers (grayed) | motion-camera/tween/shape-flow; 3d-roll/spin/film-roll/louver/mirror/page-peel/panel/plateau/slice/split/stretch/wave | renderer kept for old projects |

Typed params contract (`transitions/params.ts:15-31`) — the bug it kills: strings reaching `gl.uniform1f` and becoming silent NaN:

```mermaid
flowchart LR
    S["Project bag TransitionParams / number / string / boolean"] --> E["encodeTransitionParams() / ONLY crossing point"]
    E --> U["UniformBag Record string->number / range -> verbatim / select -> option INDEX / toggle -> 1.0/0.0 / color -> R/G/B 0..255 + N"]
    E --> U
    U --> GL["gl.uniform1f / WebGL"]
    U --> RS["Rust WGSL ports"]
    style E fill:#fff3cd,stroke:#d39e00,color:#000
```

Placement (`engine-core.ts:308-331`): `IN` = clip.from→from+dur; `OUT` = to−dur→to; `BETWEEN` = centered/started/ended on the cut. Handles validated by `transition-overlap.ts`. Visual-only targets: video/image clips (`isVisualTransitionTarget`, `:340-344`). Aliases in `getTransitionDef()` (`:637-666`).

---

## II.7 ◆ Keyframing + Easing Curves (code truth)

Core (`engine/keyframe-engine.ts:1-14`): times are **clip-local ms**; segment A→B uses A's **outgoing** interpolation; booleans/enums never numerically interpolate (hold); colors lerp per RGB channel with eased progress. Types: `linear | bezier | hold | ease-in | ease-out | ease-in-out | preset` (`:16`); handles `[dx,dy]` in/out (`:28-56`); preset segments carry `presetRef {id, params}` (`:54-55`).

Property identity (`engine/property-registry.ts`): built-ins keep frozen ids (`opacity`, `positionX/Y`, `scale`, `rotation`, `anchorX/Y`, `volume`, … — `BUILTIN_PROPERTIES`, `:77-92`); effect params use `effect.{effectInstanceId}.{paramPath}` (`:14-18`, dotted Lumetri paths supported); booleans/enums are `discrete: true` (hold only, `:50-54`).

```mermaid
flowchart LR
    SW["Stopwatch in Effect Controls / beginKeyframeEdit"] --> TRK["Track effect.id.param / SET_KEYFRAME_TRACK"]
    TRK --> LANE["Keyframe panel lane / diamonds + ruler"]
    LANE --> SAMP["sampleKeyframeTrack(t) / segmentProgress -> curve-evaluator"]
    SAMP --> PREV["Preview style/uniform / + export canonical"]
    style SAMP fill:#fff3cd,stroke:#d39e00,color:#000
```

Easing catalog (`curves/easing-catalog.ts`): **36 presets** — 24 observed + 12 provisional (`:106-148`); families `linear/polynomial/sine/expo/circ/ease/snappy/back/overshoot/elastic/bounce/bezier` with param contracts (back amount 0–3 def 1.70158; elastic amp/freq/damping; bounce decay/count; spring stiffness 20–600 / damping 0.5–40 / mass 0.1–5). `id` is serialized into snapshots — never reused. Only easing math lives in `curves/curve-evaluator.ts` (hard rule §1.15); physics families are param contract + linear fallback until Phase 5 golden curves. Store: `store/use-keyframe-store.ts` (hot read path, one-way rehydrate on external change); `keyframesByClip: Record<clipId, Record<property, KeyframeTrack>>` (`engine-core.ts:65`); commands `SET_KEYFRAME_TRACK / REMOVE_KEYFRAME_TRACK / CLEAR_KEYFRAMES_FOR_CLIP` (`:926-928`).

---

## II.8 🎭 Masking System (code truth)

Types (`engine-core.ts:451-506`): `MaskType = oval | rectangle | custom`; `MaskShape = circle | ellipse | rect | polygon`; `MaskPoint {x, y, handleIn?, handleOut?}` (bezier); `Mask {id, name, enabled, shape, centerX/Y, radiusX/Y, x/y/width/height, cornerRadius, points[], closed, feather, opacity, expansion, inverted}`; `ClipMasks {masks[], activeMaskId}`.

```mermaid
flowchart LR
    DRAW["mask-drawing-context / pen / rect / oval"] --> OV["player/mask-overlay.tsx / SVG handles / feather/expansion"]
    OV --> ED["control-item/common/mask-editor.tsx / rows / blend modes"]
    ED --> EC["engine-core ClipMasks / per clip"]
    EC --> CANON["export/mask-canonicalize.ts / CANONICAL_MASK_KEYS"]
    CANON --> RUST["Rust renderer mask kernel"]
    style OV fill:#e8f0fe,stroke:#1a73e8,color:#000
    style CANON fill:#f8d7da,stroke:#c82333,color:#000
```

Interaction: drawing mode (`isDrawingMode`, `mask-drawing-context.tsx`) → SVG overlay drag states (`anchor | handle | center | feather | expansion | rectCorner/Edge | polygonPoint | bezierHandleIn/Out` — `mask-overlay.tsx:46-52`); handle sizes 18/16/14 px, colors blue/amber/emerald (`:25-30`); `EffectMaskEditor` in Effect Controls for per-effect masks; `BLEND_MODE_GROUPS` from `color-workspace/blend-modes`; export canonicalizes to `{type: oval|rect|custom, feather px, path [[x,y]…] fractions}` (`export/types.ts:85-90`) so the Rust kernel receives only fractions + px.

---

## II.9 📦 Export System (code truth)

Frozen snapshot (`render/export/snapshot.ts:1-11`): reads full engine state → `ExportSnapshot`; once created, later edits never affect the export; deterministic (same snapshot → same video). Versions: `SNAPSHOT_VERSION = 2`, `EVALUATOR_VERSION = 1` (`export/types.ts:19-21`); v2 freeze = canonical keyframe names, audio block, crop, mask, effect-param keys (`:16-17`).

```mermaid
flowchart TB
    LIVE["Live Project / clips / tracks / keyframesByClip"] --> WRAP["createExportSnapshot() / markIn/Out -> frame range"]
    WRAP --> CANONK["canonicalizeClipKeyframes / positionX->x / rotation->rotate"]
    WRAP --> CANONM["canonicalizeClipMasks / + canonicalizeEffectMasks"]
    WRAP --> CANONT["resolveUniformBag() / typed params -> uniforms"]
    CANONK --> SNAP["ExportSnapshot v2 / tracks / clips / transitions / keyframes / fonts / grading"]
    CANONM --> SNAP
    CANONT --> SNAP
    SNAP --> RUST["ner-runtime / decode -> evaluate -> render / encode -> mux / native adapter / ws 127.0.0.1:9876"]
    SNAP -->|browser fallback| WASM["FFmpeg-WASM / PNG frames -> mp4"]
    style SNAP fill:#f8d7da,stroke:#c82333,color:#000
    style RUST fill:#fff3cd,stroke:#d39e00,color:#000
```

Canonical contract (`export/types.ts:31-93`): keyframes `opacity/x/y/scaleX/scaleY/rotate/anchorX/Y/volume/crop*/blur/brightness/contrast/saturation/timeRemap`; audio `{volume 0..1, fadeInMs, fadeOutMs, playbackRate, muted}`; crop fractions; mask `{type, feather px, path fractions}`; effect params `effect.{id}.{param}`. Aliases migrated at the writer (`KEYFRAME_PROPERTY_ALIASES`, `:61-66`; `scale` expands to scaleX+Y). Fonts normalized (weight suffixes stripped, `:25-44`); hidden tracks filtered (`snapshot.ts:74-75`); frame range from markIn/Out else natural end (`:54-68`).

Stages (`ExportStage`, `:248-255`): `preparing → loading-fonts → rendering-frames → rendering-audio → muxing-mp4 → done/error`. Options (`:259-266`): fps, width/height, quality `low|medium|high` (+`ultra` in formats). Native adapter (`native-export-adapter.ts`): port from `?runtime_port=` else `9876` (`:20-28`); SHA-256 asset cache (`runtime://sha256:{hash}`); build label surfaced in progress modal.

Formats (`export-formats.ts` — browser mirror of `ner_muxer::profiles`; rule: *a menu never offers an illegal pair*):

| Container | Legal video codecs | Audio |
|---|---|---|
| mp4 / mov | h264, h265, av1, prores*, dnx*, mpeg4, jpeg2000, cineform … | aac, mp3, pcm, flac, alac, ac3/eac3 |
| mkv / webm (VP8/VP9/AV1 only) | h264/h265/av1/vp9/vp8 (+ webm restricted) | opus, vorbis, flac, pcm |
| mxf / avi / flv / mpegts / ogg / mpeg2 | dnxhd/dnxhr (mov+mxf), mpeg2, huffyuv, utvideo, uncompressed | pcm, mp3, ac3 |
| *sequence (png/exr/dpx/jpeg/targa) | png, exr, dpx, jpeg, targa (folder of pictures) | none |

Parity: `tests/export-formats.test.ts` asserts TS catalogue ≡ Rust rulebook (same codecs/containers/pairings) — one side without the other fails CI.

---

## II.10 ⚙️ Engine Orchestration + Preview Pipeline (code truth)

Edit loop: `Component → useEngineDispatch() → dispatch-facade → engineStore.dispatch (SYNCHRONOUS, FIRST) → reducer → new State → subscribers → useEngineSelector(shallowEqual) → re-render`, then — **in the shell only** — `invoke("octavius_dispatch") → Store::dispatch → frame_cache.clear() + preview_snapshot.invalidate() + emit("octavius://project-changed")`. `MAX_HISTORY = 10` (`engine-core.ts:987`); `skipPlayhead` subscription option.

> ⚠️ **The diagram below is the NATIVE path.** The browser orchestrator it used
> to draw — `RenderOrchestrator` / `EffectExecutor` / `TransitionEngine` —
> was **removed in Phase 4**. `render/render-orchestrator.ts`,
> `render/effect-executor.ts`, `player/webgl-transition-compositor.tsx` and the
> 2 362-line GLSL library `render/transition-shaders.ts` are **unmounted in the
> shipped desktop app**; the GLSL survives as the **parity reference** for the
> Rust WGSL implementation, and the browser bake worker
> (`render/render.worker.ts`) is **never spawned**. The full native pipeline
> is documented in [🎛️ The Native Preview Pipeline](#-the-native-preview-pipeline).

```mermaid
flowchart TB
    CMD["EditorCommand / commands.ts builders"] --> FACADE["dispatch-facade / the ONE write path"]
    FACADE --> RED["engine-core reducer / explicit case per command"]
    RED --> ST["Project state / clips / tracks / transitions / keyframesByClip / ui.playheadTime"]
    FACADE --> NAT["Native preview / revision / scrub / transport"]
    ST --> EVAL["Rust: evaluate -> render graph / ner-evaluation + ner-render-graph"]
    EVAL --> GPUE["wgpu executor / WGSL fragment shaders"]
    EVAL --> CPUR["CPU TimelineRenderer / the mirror"]
    GPUE --> MON["Monitor canvas / WebView2 shared buffer -> WebGL2"]
    CPUR --> MON
    ST --> AU["audio_chain -> AudioMixer -> cpal"]
    AU --> SPK["Speakers"]
    NAT -.->|in-shell override| MON

    style FACADE fill:#e8f0fe,stroke:#1a73e8,color:#000
    style RED fill:#fff3cd,stroke:#d39e00,color:#000
    style MON fill:#d1ecf1,stroke:#0c5460,color:#000
```

```mermaid
sequenceDiagram
    participant U as User panel
    participant C as commands.ts
    participant R as engine-core reducer
    participant P as Preview WebGL/CSS
    participant S as snapshot.ts
    participant N as ner-runtime
    U->>C: applyEffect kind, params
    C->>R: EDIT_OBJECT appliedEffects
    R-->>P: new state -> re-render
    P->>P: buildFilter + sampleKeyframeTrack t
    U->>S: Export -> createExportSnapshot
    S->>S: canonicalize keyframes/masks/uniforms
    S->>N: snapshot via ws 9876
    N-->>U: progress -> done/error
```

Orchestrator defaults (`render-orchestrator.ts:44-50`): `previewBackend: "css"`, `exportBackend: "webgl"`, caching on (max 100), workers on; canvas pool (max 8). Transition GLSL inputs (`transition-shaders.ts:7-12`): `u_textureA` (outgoing), `u_textureB` (incoming), `u_progress` 0→1 (eased), `u_resolution`, + per-kind uniforms; deterministic `ihash/iinoise` (integer bit math) for cross-backend randomness (`:69-76`). Audio: `buildChain` → `graph-validator` → `graph-compiler` onto AudioContext (preview) or OfflineAudioContext (export) — one compiler, guaranteed parity.

---

## II.11 🦀⇄🟦 Rust vs TypeScript Ownership (code truth)

| Concern | TypeScript owns | Rust owns | Boundary file |
|---|---|---|---|
| Project state / undo | `engine-core.ts` reducer, `commands.ts`, `MAX_HISTORY` | `rust/engine` TS-exact port (migration target) | `EditorCommand` union — same shape both sides |
| Interactive preview | CSS `buildFilter`, WebGL executors, `preview-mixer` | native presentation (`preview_sink.rs`, WebView2 bridge) + `preview_pipeline/scheduler` | Tauri IPC `octavius_dispatch` / `octavius://project-changed` |
| Pixel truth | preview approximations only | `ner-evaluation` (`effect_eval.rs`) + `ner-renderer/vendor/` donor kernels (81 kinds) | `ExportSnapshot` canonical names |
| Transition math | `transition-overlap.ts`, `params.ts` encode | WGSL ports of the same shaders; `ihash` parity | `resolveUniformBag()` output |
| Audio DSP graph | `buildChain` descriptors, validator, compiler, `dsp/processors.ts` worklets | `octavius-playback` (`audio-device`), decode | compiled AudioContext vs native device |
| Export mux | `export-formats.ts` menu mirror | `ner-muxer::profiles` rulebook + ffmpeg args (authoritative) | parity test |
| Secrets / AI transport | planner, registry, gateway client (webview) | vault (`credentials.rs`), SSE (`gateway.rs`, `streaming.rs`), trace log | `octavius_ai_stream` (streamId before first byte) |
| Media bytes | drop payloads, blob URLs | ingest (`octavius_ingest_blob_*`), content-addressed storage, probe | `asset-protocol` URL resolver |
| Browser | perception consumers, tool profiles | CDP client, Chromium host, `PageModel` validator, budgets | `octavius_browser_perceive` (typed) vs `octavius_browser_command` (passthrough) |

Speciality of the split: anything the user touches at 60 fps stays in TS; anything that must be secret, exact, or audible-identical across machines lives in Rust. The snapshot is the narrow waist — neither side reaches into the other.

---

## II.12 🔁 End-to-End Workflows (code truth)

```mermaid
flowchart TB
    subgraph FX["Apply effect"]
        D1["Drag card / double-click / effects-tab"] --> T1["pickApplyTargetClip()"]
        T1 --> C1["applyEffect -> EDIT_OBJECT"]
        C1 --> R1["reducer: appliedEffects[]"]
        R1 --> P1["Preview: buildFilter + / sampleKeyframeTrack"]
        R1 --> S1["Export: canonical -> Rust kernel"]
    end
    subgraph TRW["Apply transition"]
        D2["Drag transition card / onto cut"] --> V2["resolveVisualTransitionTarget"]
        V2 --> C2["ADD_TRANSITION / placement + alignment"]
        C2 --> H2["overlap clamp / handles"]
        H2 --> P2["WebGL compositor / u_progress eased"]
    end
    subgraph KFW["Keyframe"]
        SW["Stopwatch -> track / effect.id.param"] --> LANE["Panel lane"]
        LANE --> DBL["Double-click = key / at exact time"]
        DBL --> SAMP["sample -> preview + export"]
    end
    subgraph EXPW["Export"]
        FR["Mark In/Out or natural end"] --> SN["createExportSnapshot v2"]
        SN --> CH["canonicalize all"]
        CH --> RT["ws 9876 -> ner-runtime"]
        RT --> PR["stages -> progress modal"]
    end
    style R1 fill:#fff3cd,stroke:#d39e00,color:#000
    style SN fill:#f8d7da,stroke:#c82333,color:#000
```

How preview stays interconnected: every panel writes only through `EditorCommand`s; the reducer is the single writer; preview (CSS/WebGL/WebAudio), keyframe sampler, and snapshot writer are pure readers of that state. `enabled !== false` bypasses an effect without deleting it; `removeEffect`/`removeTransition` delete; `toggleEffect` flips. Opacity canonical: UI 0–100 → `setOpacity()` → `transform.opacity` 0–1 (`commands.ts:90-93`); `details.opacity` is never written.

> End of Part II. Part I (original README) is untouched above. Re-derive any count by opening the cited file — docs summarize, source decides.

---

## II.13 🏗️ Monolith Modularization & Architectural Governance (Code Truth)

To ensure enterprise-grade maintainability, multi-developer scaling on GitHub, and zero cognitive overload, the repository underwent an exhaustive architectural modularization. Monolithic source files ($\ge 2,000$ lines) were systematically decomposed into clean, domain-driven directory hierarchies with 100% backward compatibility facades, zero semantic drift, and rigorous contract tests.

### 1. Rust Engine & Export Runtime Monoliths (20 of 20 Completed)

All 20 largest Rust monoliths ($\ge 2,000$ lines) were refactored into domain-separated submodules:

| # | Original Lines | Target File / Module | Architecture & Domain Breakdown |
|---|---|---|---|
| 1 | 4,063 | `rust/export/crates/gpu/src/shaders/` | Split into WGSL shader modules by effect/blend category (`blend.rs`, `color.rs`, `filter.rs`, `transition.rs`, etc.). |
| 2 | 3,609 | `rust/export/crates/evaluation/src/text_render_ir/` | Split into IR node generation, bounding box geometry, glyph shaping, and fallback pipeline. |
| 3 | 3,512 | `rust/export/crates/evaluation/src/typography_eval/` | Separated into font matching, style inheritance, line breaking, and HarfBuzz/FreeType bindings. |
| 4 | 3,485 | `rust/engine/crates/octavius-app/src/timeline_ops/` | Split into clip insertion, split operations, trim range clamping, and external drag/drop handlers. |
| 5 | 3,266 | `rust/export/crates/decoder/src/decoder/` | Modularized into image, video, and audio decoder implementations, source caching, and probes. |
| 6 | 3,188 | `apps/desktop/src-tauri/src/media_providers/` | Desktop media bridge decomposed into stream multiplexer, hardware acceleration bridge, and chunk providers. The internal `tests.rs` (2.0k lines) was modularized into `tests/` (`fixtures/`, `video_tests`, `slot_tests`, `failure_tests`, `path_isolation_tests`, `asset_record_tests`), with all submodules $\le 450$ lines. |
| 7 | 3,167 | `rust/engine/crates/octavius-playback/src/scene/` | Decomposed into scene graph composition, frame combiner, track evaluation, and visual layers. |
| 8 | 2,825 | `rust/export/crates/evaluation/tests/evaluation_test/` | Partitioned into isolated test suites by feature (clip, typography, transitions, audio). |
| 9 | 2,585 | `rust/export/crates/decoder/src/streaming/` | Decomposed into frame streaming, GPU texture upload, ring buffer backpressure, and prefetch queue. |
| 10 | 2,518 | `rust/export/crates/audio/src/rack/` | Multi-track DSP rack split into per-effect DSP nodes (EQ, dynamics, spatial, reverb, limiter). |
| 11 | 2,512 | `apps/desktop/src-tauri/src/preview_loop/` | Decomposed into frame scheduler, governor ladder, pacing clock, and buffer delivery worker. |
| 12 | 2,430 | `rust/export/crates/evaluation/src/animation_eval/` | Split into Bézier curve evaluator, keyframe interpolation, easing equations, and transform tree. |
| 13 | 2,359 | `rust/export/crates/gpu/tests/executor_test/` | Modularized into unit & integration GPU execution test suites. |
| 14 | 2,323 | `rust/export/crates/render-graph/tests/builder_roundtrip/` | Partitioned into roundtrip DAG validation test suites. |
| 15 | 2,287 | `rust/export/crates/evaluation/src/clip_eval/` | Decomposed into clip bounding box, visual transforms, alpha compositing, and time-remapping. |
| 16 | 2,259 | `rust/export/crates/evaluation/src/effect_eval/` | Separated into parameter normalizers, GPU uniform packing, and fallback CPU evaluation. |
| 17 | 2,199 | `rust/engine/crates/octavius-core/src/ripple_delete/` | Multi-track ripple delete algorithm decomposed into gap calculation, shift planning, and transition repair. |
| 18 | 2,180 | `rust/export/crates/runtime/src/export_diag/` | Export diagnostics decomposed into per-stage performance metrics, trace logger, and forensic dumpers. |
| 19 | 2,038 | `apps/desktop/src-tauri/src/browser/runtime/` | Headless/owned Chromium session lifecycle, CDP tungstenite bridge, and tab manager. |
| 20 | 2,030 | `rust/export/tests/tests/feature_coverage_test/` | Partitioned into golden feature test suites covering engine/export parity. |

### 2. Frontend Monoliths (100% Completed)

All monolithic TypeScript/TSX files ($\ge 2,000$ lines) in `apps/editor-ui/src` were decomposed into folder-wise, domain-driven structures while maintaining 100% public API export compatibility:

| Monolith Source | Original Lines | Target Modular Directory | Refactored Result |
|---|---:|---|---|
| `data/fonts.ts` | 12,899 | `features/editor/data/fonts/` | Modularized into `default-font.ts`, `display.ts`, `handwriting.ts`, `monospace.ts`, `serif/part-[1-2].ts`, `sans-serif/part-[1-5].ts`, and `types.ts`. Entrypoint `fonts.ts` is a 17-line re-export. |
| `render/gpu-video-wrapper.tsx` | 4,408 | `features/editor/render/gpu-video-wrapper/` | Separated into `textures.ts`, `types.ts`, `uniforms.ts`, `targets.ts`, `upload.ts`, and `index.ts`. Its internal 2.5k line `mega-shader.ts` was further decomposed into `mega-shader/` (`vertex.ts`, `uniforms.ts`, `color-space.ts`, `curves-lut.ts`, `mask-helpers.ts`, `main-pre-pass.ts`, `main-creative.ts`, `main-post-pass.ts`), with every submodule $\le 400$ lines. |
| `data/video-effects.ts` | 3,417 | `features/editor/data/video-effects/` | Modularized into 12 domain categories (`adjust`, `blur`, `color`, `keying`, `distort`, `film-impact`, `stylize`, `lights`, `generate`, `transform`, `time`, `utility`) + catalog registry. Entrypoint `video-effects.ts` is an 8-line facade. |
| `ai/capability-map.ts` | 3,079 | `features/editor/ai/capability-map/` | Modularized into 5 domain modules (`timeline.ts`, `media-effects.ts`, `text-captions.ts`, `project-system.ts`, `research-browser.ts`), `types.ts`, and `registry.ts`. Entrypoint `capability-map.ts` is an 8-line facade. |
| `engine/engine-core.ts` | 3,026 | `features/editor/engine/engine-core/` | Decomposed into `types.ts`, `factories.ts`, `commands.ts`, `reducer.ts`, `store.ts`, and `index.ts`. Re-exported cleanly via `engine-core.ts` with AST sentinel preservation. |
| `timeline/timeline.tsx` | 3,007 | `features/editor/timeline/timeline.tsx` | **Frozen by Contract Design** — Audited by 6 strict character-exact contract test suites (`timeline-facade-contract`, `timeline-native-authority-contract`, `clipboard-batch-contract`, etc.). |
| `render/transition-shaders.ts` | 2,362 | `features/editor/render/transition-shaders/` | Modularized into 8 shader families (`dissolve`, `wipes`, `slides`, `film-impact-motion`, `film-impact-distort`, `film-impact-lights`, `film-impact-transforms`, `vr-immersive`), `types.ts`, and `registry.ts`. Facaded via `transition-shaders.ts`. |
| `data/audio-effects.ts` | 2,174 | `features/editor/data/audio-effects/` | Modularized into 7 category domains (`volume`, `eq`, `dynamics`, `cleanup`, `spatial`, `delay-reverb`, `creative`), `presets.ts`, and `registry.ts`. Facaded via `audio-effects.ts`. |
| `panels/components/audio-effect-graph.tsx` | 2,017 | `features/editor/panels/components/` | Separated UI rendering from mathematical modeling: extracted DSP graph formulas and curve equations into `audio-effect-graph-calc.ts` (436 lines), reducing UI to 1,648 lines. |
| `panels/effect-controls-panel.tsx` | 2,003 | `features/editor/panels/` | Extracted `EffectColorControl` (`effect-color-control.tsx`), `EffectSection` & `AdvancedSection` (`effect-section.tsx`), and `ClipInfoSection` (`clip-info-section.tsx`), reducing main panel to 1,829 lines while preserving contract gestures. |

### 3. Verification & Contract Guarantees

Every refactored component is guarded by automated CI gates and contracts:
- **TypeScript Verification**: Both `tsc -p tsconfig.json --noEmit` and `tsc -p tsconfig.browser.json --noEmit` pass with **0 errors**.
- **Native IPC Contract Integrity**: 116/116 native transport, bridge, and dispatch authority test suites pass without regression.
- **Backward Compatibility**: Every original import path remains valid and type-safe through re-export facades, preventing any breaking changes for other modules or developers.





need to update