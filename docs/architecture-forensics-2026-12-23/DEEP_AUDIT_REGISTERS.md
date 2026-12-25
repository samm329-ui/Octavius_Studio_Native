# Deep Audit Registers

Companion to `MASTER_DEEP_ARCHITECTURE.md`. Every row is derived from source inspection, the graft graph, or the executed repository analyzer. No production code was modified.

## 1. Repository identity

| Item | Value |
|---|---|
| Path | `D:\Octavius_Studio_Native` |
| Branch | `production-readiness` |
| HEAD at audit | `580b2983c` (docs(oamr-forensics): add PLAYBACK_AND_DECODING_ROOT_CAUSE_REPORT.md) |
| Sync | in sync with `origin/production-readiness` (0 ahead / 0 behind) |
| Working tree | 21 modified source files (+2,086 / −224, uncommitted WIP) · untracked build/media/docs artifacts incl. this dossier |
| Workspaces | `rust/engine` (15 members) · `rust/export` (19 members) · `apps/desktop/src-tauri` · root `Cargo.toml` empty |
| Scale | 9,157 files · 3,067,530 code-ish lines (analyzer) |

## 2. Investigation scope

**Inspected:** graft wiring graph (3,291 files / 38,555 symbols / 69,518 edges), `tools/analyze_repo.py` output, Tauri command registration (`app.rs`), shell state/runtime modules, engine state and persistence, media ingestion, decoder admission, playback/delivery pipeline, render/GPU executor, export runtime, audio live/export, text pipeline, caches and resource-pressure registry.

**Not inspected line-by-line:** the full 3.07M-line repository. Individual menu items, every schema field, every effect, every browser/perception module, and every clipping module were not enumerated. See §8.

## 3. Coverage matrix

| Layer | Scope | Nodes | Evidence | Status |
|---|---|---:|---|---|
| L0 | Product requirements | 5 | User positioning + analysis docs | Covered |
| L0B | Product surfaces | 8 | App entry points | Covered |
| L1 | Frontend architecture | 14 | Source + analyzer hubs | Covered |
| L1C | UI control surface | 6 | `menu-bar.tsx`, `editing-toolbar.tsx` (8 tools, V A B C P R H T) | **Partial** — individual menu items not enumerated |
| L2 | IPC boundary | 4 | `app.rs`, gate 261/261 | Covered |
| L3 | Shell runtime | 20 | Source `apps/desktop/src-tauri/src` | Covered |
| L4 | Authoritative state | 15 | `dispatch.rs`, `project.rs`, `octavius-format` | Covered |
| L4C | Project schemas | 10 | `octavius-core/src/model.rs` (38 top-level types) | **Partial** — fields not mapped |
| L5 | Media ingestion | 11 | `commands/media.rs`, `asset_store.rs`, `media_ops.rs` | Covered |
| L6 | Decode | 9 | `decoder/src/streaming/*` | Covered |
| L7 | Evaluate | 9 | `evaluation` crate | Covered |
| L8 | Render/GPU | 10 | `renderer`, `render-graph`, `gpu` | Covered |
| L9 | Delivery | 6 | `preview_loop`, `monitor_presentation`, `frame_stream` | Covered |
| L10 | Export | 17 | `runtime`, `muxer`, `commands/export.rs` | Covered |
| L10B | AI/captions/clipping/browser | 7 | `ai/*`, `octavius-captions`, `octavius-clipping`, `browser/*` | **Partial** — file-level, models/providers not established at runtime |
| L11 | Audio | 14 | `audio_session.rs`, `ner-audio`, `cpal` | Covered |
| L12 | Caches/resources | 19 | graft cache/pool inventory + `resource_pressure` | **Partial** — per-cache budgets not all traced |
| L12B | Concurrency inventory | 11 | Static mention counts (see §7) | Measured counts, not runtime instances |
| L13 | Evidence/qualification | 7 | TEST_ANALYSIS | Covered |
| L14 | Legend | 8 | — | n/a |
| L15 | Technology map | 15 | `package.json`, `Cargo.toml` | Covered; 6 declared-but-unverified |
| L16 | OAMR registry | 7 | `resource_pressure`, `resource_governor.rs` | Covered |

## 4. Traceability index (node prefix → evidence)

| Prefix | Evidence location |
|---|---|
| `V_*` | Product requirements (user positioning) |
| `P_*` | App entry points: `apps/editor-ui/src/app/*`, `main.rs` |
| `UI_*` | `apps/editor-ui/src/features/editor/**` |
| `UIC_*` | `menu-bar.tsx`, `editing-toolbar.tsx`, `timeline-header-toolbar.tsx`, `*context-menu*`, settings dialogs |
| `IPC_*` | `apps/desktop/src-tauri/src/app.rs` |
| `SH_*` | `apps/desktop/src-tauri/src/{playback_clock,preview_pipeline,preview_loop,preview_render,frame_stream,monitor_presentation,resource_governor,process_lifecycle}.rs` |
| `ST_*` | `rust/engine/crates/octavius-{app,core,format,vcs}` |
| `SCH_*` | `rust/engine/crates/octavius-core/src/model.rs` |
| `MD_*` | `commands/media.rs`, `octavius-app/src/{asset_store,media_ops,timeline_ops}.rs`, `octavius-media` |
| `DC_*` | `rust/export/crates/decoder/src/**` |
| `EV_*` | `rust/export/crates/evaluation/src/**` |
| `RG_*`, `GPU_*` | `rust/export/crates/{render-graph,gpu}/src/**` |
| `DL_*` | `preview_loop/delivery.rs`, `monitor_presentation/*`, `frame_stream.rs` |
| `EX_*` | `rust/export/crates/runtime/src/pipeline.rs`, `muxer/src/lib.rs`, `commands/export.rs` |
| `AU_*` | `octavius-playback/src/audio_session.rs`, `rust/export/crates/audio/src/lib.rs`, `cpal` |
| `CA_*` | Cache structs (§4 of the forensics dossier) + `ner-protocol::resource_pressure` |
| `AI_*` | `apps/desktop/src-tauri/src/ai/**` |
| `CAP_*` | `rust/engine/crates/octavius-captions/src/**` |
| `CLIP_*` | `rust/engine/crates/octavius-clipping/src/**`, `commands/clipping_import.rs` |
| `BROWSER` | `apps/desktop/src-tauri/src/browser/**` |
| `MASK_AI` | `rust/export/crates/mask-intel/**` |
| `CON_*` | Measured counts in §7 |
| `TECH_*` | `apps/editor-ui/package.json`, `rust/**/Cargo.toml` |
| `OAMR_*` | `ner-protocol::resource_pressure`, `resource_governor.rs` |

## 5. Discrepancy register

| ID | Discrepancy | Resolution | Class |
|---|---|---|---|
| D-01 | TEST_ANALYSIS lists 1440p/4K validator rejection, roll-edit panic and unbounded MatteCache as P0 | The uncommitted working tree already contains fixes for all three; HEAD (`580b2983c`) does not (`with_output_box`, `checked_clamp_edit_delta`, `MATTE_CACHE_BYTE_BUDGET` = 0 occurrences in HEAD) | Stale finding vs WIP |
| D-02 | MatteCache described as having no budget | Working tree: 64 MiB budget, pressure tiers, LRU, admission (`mask-intel/src/cache.rs`) | Stale |
| D-03 | Tauri command count: 274 (handler scan) vs 254/321 (analyzer) vs 261/261 (bridge gate) | Parser disagreement on macros and cfg attributes; gate count is authoritative | Counting method |
| D-04 | `state/core.rs:43` comment says VCS enabled across release/test builds, line 44 sets `false` | Code wins: VCS is disabled; the comment is stale | Doc vs code |
| D-05 | "Cache hit clones the full video frame" (TEST_ANALYSIS, general) | `FrameCache::get` returns `&RgbaFrame` (`frame_cache.rs:466`); full-frame clone is established only for `TemporalFrameCache` and `DecodedAudioCache` | Overgeneralized |
| D-06 | "274 commands" in the forensics dossier vs analyzer surface | Same parser issue as D-03 | Counting method |
| D-07 | Hardware decode 0.21× | Measured in the earlier campaign; not re-measured in this pass | Needs re-run |
| D-08 | Export audio pre-pass double decode | Pre-pass confirmed in source (`audio/src/lib.rs:1334-1345`); the second decode is reported by TEST_ANALYSIS, not independently re-measured here | Partially verified |
| D-09 | No memory leak claimed anywhere | Consistent: no 4-hour memory curve exists; MatteCache budget gap was a policy gap, not a proven leak | Consistent |

## 6. Failure and risk register (summary of F-01…F-40)

| Subsystem | Trigger | Root cause | Consequence | Safeguard | Missing safeguard | Evidence | Runtime verification |
|---|---|---|---|---|---|---|---|
| Decoder admission | 8–12 simultaneous streams | Aggregate ceiling 16 ignores CPU capacity | p95 142 ms → 3,577 ms; preview stalls | Adaptive per-provider limit; pressure tiers | Core-aware aggregate budget | `streaming/types.rs:549-558` + measured table | Re-run concurrency benchmark |
| Export loop | Any export | Serial decode → render → readback → mux | 40.47 ms/frame at 720p multilayer = 24.7 FPS | One submit per frame; pooled textures | Stage overlap; device reuse | `runtime/src/pipeline.rs:816-900` | Measure after change |
| History | Edits without compact delta | Full project clone + JSON snapshot | 56.389 ms vs 4.345 ms; 96–152 ms on 4-hour ops | Compact clip/param paths; batch merge | Delta coverage; exact float round-trip | `dispatch.rs:196-260` | 4-hour edit benchmark |
| Media Panel | Any upload-set change | Re-probe + full re-hash of every upload | Cost grows with library | Content-addressed storage already has the hash | Reuse stored hash; probe only missing | `project-panel.tsx:955-975` | Import into 100-asset project |
| Text | Any animated caption | Re-shape + new TextBlob + redraw per frame | Transform-only edits pay full cost | Typeface and raster surface caches | Shaped-run and glyph cache | `layout.rs:337,388`, `skia_paint.rs:225,345` | Profile static vs moving caption |
| Render graph | Every frame | Rebuild + validate + topo sort | CPU prep per frame (unmeasured share) | Graph validation exists | Topology-keyed compiled graph | `renderer/src/pipeline.rs:1263` | Instrument graph build time |
| Preview scan | Every live frame | `collect_skipped` scans all clips | O(2,640) per frame even on cache hit | Interval index exists elsewhere | Use index in this path | TEST_ANALYSIS | 4-hour project profile |
| Snapshot rebuild | Render-relevant edit | `project_to_state` rebuilds everything | ~72 ms debug per edit | Revision-keyed snapshot cache | Incremental update | TEST_ANALYSIS | Measure release |
| Export audio | Any export with audio | Measurement pre-pass decodes whole clip, then streaming decodes again | Wasted decode before streaming starts | Reuse cache in reference path | Gate pre-pass on effect need | `audio/src/lib.rs:1334-1345` | Count decode calls |
| GPU init | Every export job | New device/pipelines per job | 649–1,535 ms per job | — | Process-wide device reuse | TEST_ANALYSIS | Measure after change |
| MatteCache | Mask-heavy editing | Budget existed only in WIP | Unbounded growth risk (not proven leak) | WIP: budget + tiers + LRU | Commit the WIP + runtime curve | `mask-intel/src/cache.rs` | 4-hour mask workload |
| ReadbackRing | Heavy readback | In-flight buffers outside accounting | Accounting understates real use | Ring bounded to 4 slots | Account in-flight buffers | TEST_ANALYSIS | Instrument |
| Canvas preview | WebGPU canvas path | GPU → CPU → JS → GPU | 31.64 MiB per 4K frame round trip | Native surface path avoids it | Default to native / zero-copy path | `delivery.rs:421-474` vs readback | Measure both paths |
| VCS | Version commands | `VCS_ENABLED = false` | 34 commands error out; candidate pipeline unreachable | Complete library | Enable switch; wire candidate path | `state/core.rs:44` | Enable and test |
| Native preview proof | Default preview | `PROOF_RECORDED = false` | Native-only preview ships unproven | Test guarding false authority claims | Record the parity proof | `preview_default.rs:86,94` | Run GATE 2 |
| Quality path | Full-quality export | 24.7 FPS measured on `Rgba8Fast` only | FP16 quality performance unknown | Quality profile exists | Benchmark FP16 | TEST_ANALYSIS | Measure |
| 4-hour project | Long sessions | Playback/export not qualified; media unbound | Cannot claim production readiness | Structure verified | Real-media 4-hour run | TEST_ANALYSIS | Full qualification |

## 7. Technology and dependency map (verified)

| Technology | Version | Used at |
|---|---|---|
| Next.js / React / TypeScript | 16.0.7 / 19 / 5 | `apps/editor-ui` |
| Zustand / Radix / Tailwind | 5 / various / 4 | UI state and components (Zustand usage in feature stores) |
| Tauri | 2 | `apps/desktop/src-tauri` |
| wgpu / WGSL | 0.19 | `rust/export/crates/gpu`, preview surface |
| FFmpeg / ffprobe | subprocess | `decoder`, `muxer`, media probe |
| GStreamer | 0.25 | `decoder` GStreamer provider |
| Skia | text renderer backend | `evaluation/src/text_renderer` |
| rustybuzz / ttf-parser / ab_glyph | 0.20 / 0.25 / 0.2 | Text shaping and fonts |
| cpal (vendored fork) | 0.16 | Audio device callback |
| Symphonia | 0.5 | Audio container/read |
| rubato | 0.14 | Audio resampling |
| tokio | 1 (full) | Export runtime async |
| serde / serde_json | 1 | IPC + persistence |
| parking_lot | 0.12 | Store and runtime locks |
| Windows APIs (Win32, PDH) | `windows` crate | Job objects, telemetry |
| mp4 | 0.14 | Muxing support |

**Declared but usage not verified:** Remotion 4.0.448 (and its sub-packages), `pg`, `kysely`, `socket.io-client`, `@mediapipe/tasks-vision`, `@google/genai`, `ai` / `@ai-sdk/*`.

## 8. Unresolved and runtime-only questions

- Every individual menu item, toolbar button and context-menu command: only the surface components were identified, not each item's full execution path. **UNRESOLVED.**
- Every field of every project schema: only the 38 top-level types were listed. **PARTIAL.**
- Source Monitor internals beyond its command surface. **UNTRACED.**
- Per-tool timeline state machines. **UNTRACED.**
- React-side ORPV v2 admission gate. **UNKNOWN.**
- Actual latency/dropped-frame counts after any change: no instrumented run was performed. **RUNTIME-ONLY.**
- AI models/providers actually used at runtime; browser perception internals; clipping pipeline internals beyond file names. **NOT ESTABLISHED.**
- Whether ffmpeg's RGB→YUV matrix matches the configured color tags. **UNKNOWN.**
- External reference research (MCP/Firecrawl). **DEFERRED.**

## 9. Closure report

| Criterion | Status |
|---|---|
| Repository identity and audited HEAD recorded | Met (§1) |
| Diagram extended with grouped layers, colors and notation | Met — 271 nodes, 22 layers, one connected graph |
| Every UI control traced | **Not met** — surface components only |
| Every schema field mapped | **Not met** — top-level types only |
| Every pipeline reconstructed end to end | Met for import, playback, export, audio, text core; partial for AI/clipping/browser |
| Every cache and resource lifecycle traced | **Partial** — budgets not established for every cache |
| Every technology connected to its implementation | Met for verified list; 6 declared-but-unverified marked |
| Discrepancy register against existing documents | Met (§5) |
| Failure and risk register | Met in summary form (§6, F-01…F-40) |
| No production code modified, no commits | Met |

**Final completeness assessment:** the master diagram is now a substantially deeper, source-grounded map of the implemented system (271 nodes across 22 grouped layers). It is **not** yet the line-by-line certification the assignment describes: the UI control inventory, schema fields, and several AI/browser/clipping internals remain unresolved or unverified, and every performance claim still awaits an instrumented runtime measurement. Those are recorded above rather than silently omitted.
