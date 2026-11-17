# editor.tsx import-tree walkthrough (N1 evidence — agent navigation only)
> Source: `video-editor/src/features/editor/editor.tsx` (1551 lines).
> Each import below maps to its native destination. Order = TS import order.

| # | TS import | Native destination | Node |
|---|-----------|-------------------|------|
| 1 | `./data/font-imports` (lazy font CSS) | system fonts + `ab_glyph` + transcribed `fonts.ts` registry | N8 |
| 2 | `react` hooks | Rust fns + Slint bindings (no hooks runtime) | N1 |
| 3 | `react-dom` createPortal | Slint layers/popups (`notices.slint`, overlays in `main.slint`) | N1 |
| 4 | `player/lib/audio-data` (audioDataManager) | `octavius-playback` + ner-audio | N10 |
| 5 | `player/lib/use-audio-meter-feed` | meter feed binding | N10 |
| 6 | `player/items/audio-bars/audio-utils` (RMS/dB) | ner-audio DSP (reused) | N10 |
| 7 | `hooks/use-current-frame` | `octavius-playback::engine` transport | N5 |
| 8 | `engine/engine-hooks` (usePlayerRef) | native playback controller boundary (`RUNTIME_REF_BOUNDARIES.md`); never serialized | N5 / blocked |
| 9 | `engine/selectors` (selectFps…) | `octavius-core::selectors` (done, TS-exact) | N3 ✅ |
| 10 | `engine/engine-provider` | single store owner in desktop `main.rs` | N3 |
| 11 | `panel-visibility-context` (9 panels) | `octavius-app::app_state` (done, matrix-tested) | N1 ✅ |
| 12 | `panels/mask-drawing-context` | mask tool state | N11 |
| 13 | `panels/hsl-eyedropper-context` | eyedropper state | N9 |
| 14 | `engine/engine-core` (Project/Clip/…) | `octavius-core::model` (done, TS-exact) | N3 ✅ |
| 15 | `engine/adjustment-effects` (normalize) | eval normalization | N6 |
| 16 | `engine/commands` | `octavius-core::commands` wire-exact | N3 ✅ |
| 17 | `media/storage/asset-resolver` + `asset-ref` | `octavius-media` (done, N12 edge next) | N12 |
| 18 | `render/color-grading-engine` (boot init) | ner-gpu passes (N9; canvas 1920×1080 float) | N9 |
| 19 | `engine/lumetri-types` (validate on boot) | validation ported (N9) | N9 |
| 20 | `store/use-data-state` + `use-layout-store` | `UiState` + `AppState` (done) | N1 ✅ |
| 21 | `hooks/use-timeline-events` | timeline interaction module | N4 |
| 22 | `hooks/use-player-engine-sync` | playback sync | N5 |
| 23 | `hooks/use-shortcuts` + `panels/timeline-markers` | shortcut matrix | N14 |
| 24 | `@/components/ui/resizable` | Slint splits (sizes 59/41, 70/30, 65/35) | N1 ✅ |
| 25 | `panels/panel-animation-layer` + `panel-expand-animation` | native timers (420/260/140, 135/245/135) | N1 ✅ |
| 26 | `@/components/ui/tabs` | `primitives.slint` AppTabs | N2 |
| 27 | `timeline` (Timeline, 2600 lines) | `timeline.slint` + interaction + `timeline.rs` | N4 |
| 28 | `scene` (Scene) | wgpu program monitor + native Moveable/selection controller (`RUNTIME_REF_BOUNDARIES.md`) | N5 |
| 29 | `navbar` (Navbar, 479) | `navbar.slint` (done) | N1 ✅ |
| 30 | `control-item-horizontal` + `control-list` | inspector rows | N6 |
| 31 | `crop-modal/crop-modal` | crop tool | N11 |
| 32 | `drag-overlay` | `notices.slint` DragOverlay (done) | N1 ✅ |
| 33 | `menu-list` (+horizontal) | asset browsers | N12 |
| 34 | `control-item/floating-controls` | floatingControl slot | N6 |
| 35 | `panels/video-scopes-panel` | scopes surface ~30fps | N9 |
| 36 | `panels/color-workspace` | 5-zone workspace | N9 |
| 37 | `ai/ui/ai-panel` | AI panel + skills/tools | N8+ |
| 38 | `panels/project-panel` | asset registry UI | N12 |
| 39 | `panels/effect-controls-panel` (1633) | inspector | N6 |
| 40 | `panels/text-properties-panel` + `subtitle-panel` | text inspector | N8 |
| 41 | `panels/transition-panel` | transition inspector | N7 |
| 42 | `panels/source-control-panel` | source monitor | N5 |
| 43 | `panels/rotoscope` mount+panel | rotoscope UI | N11 |
| 44 | `panels/audio-graph-mount` | audio graph UI | N10 |
| 45 | `audio/test-harness/mount` (dev-only dynamic) | NOT SHIPPED (dev-only, plan §2) | — |
| 46 | `editing-toolbar` (8 tools) | `toolbars.slint` EditingRail + `toolbars.rs` (done) | N1 ✅ |
| 47 | `timeline/decibel-meter` | meter widget | N10 |
| 48 | `utils/fonts` + `constants` + `data/fonts` | font library (12 cats/100+) | N8 |
| 49 | persistence (`acs_project_v1`, 800ms debounce, blob-filter, NaN heal, volume migrate, guides merge) | native FS + sqlite-style store via octavius-project (N12/N13); rules transcribed 1:1 | N12 |

## AST-generated migration graph (current phase)

The authoritative file-to-file dependency source is now
`MIGRATION_GRAPH_RAW.json`, generated from actual TypeScript AST imports with
no manual guessing. The human entry point is `MIGRATION_GRAPH_SUMMARY.md`.

Verified graph counts (refreshed from live AST):

- relevant AST files scanned: **1,400** (TS/TSX under `apps/editor-ui`,
  excluding generated `node_modules`, `.next`, `dist`, `build`, and bundled
  `public/ffmpeg` runtime blobs)
- local TypeScript import edges: **4,223**
- unresolved local import edges after AST resolver correction: **0**
- complete `src/features/editor/engine/**` transitive closure: **105 files**
- `engine-core.ts + commands.ts + selectors.ts` transitive closure:
  **32 files**

First TTR-compatible behavioral conversion candidate is:

```text
video-editor/src/features/editor/engine/silence-types.ts
  ↓
rust/engine/crates/octavius-core/src/silence_types.rs
```

It is dependency-safe: the TS file has zero imports and zero exported
runtime side effects. TTR lowering plus cargo verification passes. The native
Rust module now exists and is registered in `octavius-core`. Its parity tests
pass, but it is not yet functionally wired to silence UI state/commands, so
its migration status remains **UNIT_TESTED / NOT COMPLETE**.
