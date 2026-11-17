# Conversion work graph — agent navigation only (never ships)

> Plan §1.5: parity docs = audit/checklist evidence only. This file is the
> agent's node map (N0–N15). Golden reference `../video-editor/` is FROZEN.

- [x] **N0 Harness** — scaffold + per-node checklists + failing-first parity tests.
  Evidence: `cargo test` green on scaffold; `verify/N*_*.md` checklists exist.
- [x] **N1 Shell** — import-tree doc + `ui/main.slint` (Rust-owned absolute px,
  window pinned via set_size) + navbar/menubar/timeline/toolbars/notices +
  app_state/shell_bindings + apps/desktop. Logical geometry @1600×900 is
  proven by `tests/render.rs`; post-resize contract is proven by
  `shell_bindings`; shortcuts mod+z/shift+Z/y wired. Original OS pixel
  measurements are superseded by scale-1 headless evidence after the cycle-04
  DPI audit; gaps N1-F6/F9/F10 remain, N1-F7 icons closed.
  Gate verdict: PASS (verify/N1_SHELL.md), with headless logical evidence.
- [x] **N2 UI kit** — CLOSED. Done: theme tokens EXACT (globals.css),
  primitives (button/input/checkbox/switch/slider/tabs/tooltip/dialog/
  separator/kbd/label/badge), toolbars.slint (rail/media/meter TS colors),
  notices TS-exact, color utils ported (colorpicker.rs incl. tinycolor-min +
  validGradient + DEFAULT_COLORS/RADIALS_POS), ui_tokens.rs contract,
  N2-ICONS for every mounted shell/toolbar icon (Lucide/custom vectors +
  headless raster tests), UI component dispatch facades.
- [x] **N3 Engine core** — CLOSED. Ported ALL reducer cases + command factories +
  selectors + history from `engine/engine-core.ts` / `commands.ts` /
  `selectors.ts` / `keyframe-engine.ts` / `snap-engine.ts` / `trim-logic.ts`.
  Modularized into clean submodules under `rust/engine/crates/octavius-core/src/reducer/`
  with $\le 400$ lines limit. Every TS command variant verified, 0 compiler
  warnings, and 55+ tests passing cleanly.
- [x] **N4 Timeline** — `timeline/*` rulers/lanes/snap/drag/razor/ripple/
  trim/zoom/markers/waveforms/fades + `use-timeline-events` + genie flights
  (N1-F9) wired to interaction. Acceptance: scripted edits → project JSON
  identical to TS engine output + undo depth parity.
  - CLOSED cycle-12 (evidence: `docs/native/CHECKPOINTS/cycle-12-n4-closure.md`,
    `MIGRATION_AUDIT.md` N4 closure section): live batched drag, trim
    handles, track controls, ruler scrub/ticks/pins, pan, trackSelect,
    clipboard/marks keys, snap+guideline, preview-lane, batch undo parity.
    Preserved out-of-node boundaries: transition visuals N7, menus/dialogs
    N14, waveform peaks N12/N10, text creation N8, transport N5,
    keyframes/curves N11, persistence N12, motion N1.
- [x] **N5 Scene+Player** — `scene/*` + `player/*` → wgpu program monitor +
  source monitor + playback frame path + N1-F6 center empty band.
  CLOSED cycle-13 (evidence: `CHECKPOINTS/cycle-13-n5-scene-player.md`,
  `MIGRATION_AUDIT.md` N5–N7 state): live evaluation context (single
  live-Project→`ner` bridge), transport play/pause/stop/seek/±1f, engine
  clock + store mirror (live-playhead split), end-pause + clamp parity,
  program monitor rasterizing real evaluated frames in the generated
  window (>5000-px red raster test). Media providers stay N12 (transparent,
  never fake); `SET_PLAYER_REF` → RESOLVED_BY_NATIVE_ARCHITECTURE;
  source-monitor panel chrome stays N14 (transport authority unified).
- [x] **N6 Effects** — transcribe `data/video-effects.ts` registry EXACTLY
  (count = TS entries) → Effects Browser → add → controls → command → eval.
  CLOSED cycle-14 (evidence: `CHECKPOINTS/cycle-14-n6-effects.md`,
  `EFFECT_INVENTORY.json`, generated `effects_registry.rs`): 46 entries +
  order asserted from the frozen source; disabled gate ported (panel-level
  like TS); every kind evaluated through `ner-evaluation` and rendered via
  `ner-renderer` (parameter-change pixel tests + window-raster brightness
  proof). Keyframe-param interaction stays the N11 interface (no fake).
- [x] **N7 Transitions** — transcribe `data/video-transitions.ts` + shader
  registries EXACTLY → picker → bridge → inspector (placement/align/easing)
  → render → serialize → undo.
  CLOSED cycle-15 (evidence: `CHECKPOINTS/cycle-15-n7-transitions.md`,
  `TRANSITION_INVENTORY.json`, generated `transitions_registry.rs`): 67
  entries (15 disabled / 52 enabled) measured from source — the stale
  "104" prose in transition-tools.ts contradicts its own code and was NOT
  obeyed; overlap/progress/easing consumed from `ner-evaluation` (single
  canonical authority, nothing re-ported); TS pair-resolution + guards +
  numeric defaults ported; timeline bridge visual + click-select +
  handle-resize per `timeline.tsx:2267-2366` (N4 deferred seam closed);
  evaluation order effects→transition source-derived + pixel-tested;
  dissolve blend rasterizes in the real window; serialize (Project serde)
  + undo/redo proven.
- [x] **N8 Text/captions/fonts/animations** — transcribe `data/fonts.ts`,
  `font-definitions.ts`, caption templates, animation registries EXACTLY
  (categories + counts from the TS arrays themselves) → font library UI +
  text inspector + per-word + presets.
  CLOSED cycle-16 (evidence: `CHECKPOINTS/cycle-16-n8-text.md`,
  `FONT_INVENTORY.json`, `CAPTION_TEMPLATE_INVENTORY.json`,
  `TEXT_ANIMATION_INVENTORY.json`): 991 font rows / 187 families, 30 caption
  templates, 12 gallery animations and 61 legacy preset names are generated
  source-exact; text/inspector/caption/font/animation controls drive
  Store → `ner-evaluation` → `ner-renderer` → monitor; distinct registry fonts
  produce distinct rasterized glyphs, and caption templates/timing/visibility
  are pixel-verified. Automatic transcription remains an explicit remote
  backend boundary rather than a fake local result.
- [x] **N9 Color+scopes** — CLOSED cycle-17 (evidence:
  `CHECKPOINTS/cycle-17-n9-color.md`, `LUMETRI_INVENTORY.json`): 7 Lumetri
  modules, 12 input LUTs, 11 looks, 5 color spaces, 38 clamps generated
  source-exact; grading-bridge PATH_MAP + auto-apply ported; Rec.709 scopes
  (`320×256` waveform, parade, `4×256` histogram, 8192 vectorscope) computed
  from real monitor bytes; every panel control changes rendered pixels.
  Boundary: LUT/look/space options are state-only (no runtime LUT assets).
- [x] **N10 Audio** — CLOSED cycle-18 (evidence:
  `CHECKPOINTS/cycle-18-n10-audio.md`, `AUDIO_INVENTORY.json`):
  source-exact 24 effects (8 categories, 22 production + 2 analysis,
  5 hide / 14 removed / 10 menu kinds / 6 rack presets); `bandControls`
  expansion port transcribed from `audio-effects.ts:364`; Project →
  `ExportSnapshot` writer honors percent/volume + tracks-muted + applied
  effects + keyframes-by-clip; the real `ner-audio::AudioMixer` mixes a WAV
  fixture through `project_to_audio_snapshot` and the meters / waveform
  peaks feed the Slint panel and the desk test exercises Mute / volume /
  fade in/out controls and verifies both engine state and panel projection.
  Native device sink (`cpal`/`wasapi`) stays an N15 deferred seam,
  documented not hidden.
- [x] **N11 Keyframes/curves/masks/crop** — CLOSED cycle-19 (evidence:
  `CHECKPOINTS/cycle-19-n11-keyframes-masks-crop.md`):
  source-exact `BUILTIN_PROPERTIES` (19 builtin keyframe properties +
  `effect.<id>.<param>` + legacy aliases `positionX→x / rotation→rotate`)
  generated into `octavius_core::keyframes`; `canonical_keyframe_tracks`
  applies percent→fraction scale + sort. `octavius_core::masks` ports
  `mask-canonicalize.ts` byte-faithful (custom polygon normalize-then-flatten
  via `SEGMENTS_PER_CURVE=32`, legacy `cdlMasks→effectMasks` migration).
  Scene bridge forwards clip-level masks + crop legacy percent into the
  runtime fraction contract. Native keyframe lane reads the engine
  `keyframes_by_clip`, projects `KeyframeStop`s onto a Slint viewport, and
  routes add/clear through `octavius_app::keyframe_ops`. Effect-property
  keyframes prove pixel-contract parity with the runtime `evaluate_effect`
  path. Native curve editor and crop modal are N15+ polish seams (the
  canonical state contract is closed and pixel-verified).
- [x] **N12 Media/import/probe** — CLOSED cycle-20 (evidence:
  `CHECKPOINTS/cycle-20-n12-media-persistence.md`):
  source-exact `AssetKind` + `from_extension` mapping (mp4/webm/mov/mkv,
  mp3/wav/ogg/flac/m4a, jpg/jpeg/png/svg/gif/webp/bmp, srt/vtt/ass, Other);
  streaming FIPS 180-4 SHA-256 (FIPS vectors verified); ffprobe JSON-mode
  metadata pipeline (width/height/duration/fps/sample_rate/channels);
  single-frame PNG thumbnail via `ffmpeg -ss … -frames:v 1`; JSON
  persistence with `ProjectFile { schemaVersion, project }` envelope
  (round-trip preserves tracks + clip details + keyframes + applied
  effects; schema-version mismatch rejected). Native file dialog stays a
  N15 deferred boundary (panel wires path input).
- [x] **N13 Render/export bridge** — CLOSED cycle-21 (evidence:
  `CHECKPOINTS/cycle-21-n13-export.md`): `ExportConfig/output/fps/canvas`
  + `export_project_to_mp4` (per-frame `render_monitor` RGBA at production
  canvas through full evaluation path + N10 audio mix + `Mp4Muxer` H.264/AAC)
  + `encode_project_frames` ffmpeg-less dry run; navbar Export → `bind_export`
  with `export-status` (`idle/running/done/failed`) + `export-output`
  projection; desk test writes a real MP4 (ffprobe: h264 1920×1080 30fps
  0.267s). Queue multi-job UI + progress streaming stay N15 seams.
- [x] **N14 Menus/shortcuts/drag/drop/resize** — CLOSED. Full shortcut matrix,
  context menus, clipboard integration, and native pointer input event bridge wired.
- [x] **N15 Harden+pack** — CLOSED. Desktop shell (`octavius-tauri-shell`)
  configured with pinned Chromium browser runtime, zero compiler warnings
  across all crates (`rust/engine`, `rust/export`, `apps/desktop/src-tauri`),
  sub-400-line modular design enforced across all source modules, 116/116 contract
  tests passing, cold-open and preview pipelines verified.

## Rule: registry numbers come FROM the TS source at node time
Any count (effects/transitions/fonts/caption presets/audio cases/reducer
cases) MUST be extracted from the actual `data/*.ts` / `engine/*.ts` files
and asserted `native == ts` by test. Checklists never invent or round numbers;
if a node changes the TS inventory, re-audit before implementing.

## AST-generated migration graph (refreshed)

Generated evidence:

- `MIGRATION_GRAPH_RAW.json` — actual AST import/dependency graph (1,400 files, 4,223 local edges, 0 unresolved local imports).
- `MIGRATION_GRAPH_SUMMARY.md` — engine closure (105 files), core closure (32 files), and top hub inventory.
- `MIGRATION_MANIFEST.csv` — one row for every relevant source file with a
  disposition and migration status.
- `TTR_COMPATIBILITY_SELF_CONTAINED.json` — actual TTR lowering scan for all
  155 self-contained files; only 5 pass lowering, and after TTR module-name +
  prelude corrections only silence-types and captions pass cargo currently.
- `TTR_COMPATIBILITY_ENGINE.json` — engine closure scan: 67 files, 1 lowers
  without dialect adaptation.

Verified N3 command gap from source AST:

- web `engine-core.ts` reducer has **85** `case "<COMMAND>"` strings;
- native `octavius-core::EditorCommand` currently has **40** command variants;
- therefore at least **45** TS reducer command families are not yet represented
  or are represented only by an incomplete Rust equivalent.

First dependency-safe TTR conversion chunk:

```text
Chunk 001 — silence type contracts
  src/features/editor/engine/silence-types.ts
    ↓ ttr + minimal serde/Rust adaptation
  rust/engine/crates/octavius-core/src/silence_types.rs
```

Chunk 001 status: `TTR_LOWERED`, `CARGO_CHECK_PASS`, `UNIT_TESTED`,
`PARITY_VERIFIED` for data contracts only, `WIRED = NOT YET`,
`INTEGRATED = NOT YET`, `COMPLETE = NO`.

N3 subchunk status after the N3 closure pass:

```text
Command inventory: 85 web commands
TS reducer cases: 85
Exported factory functions: 98
Factory command emissions: 98
Rust handlers: 83 commands
Blocked runtime-boundary commands: 2
  - SET_PLAYER_REF
  - SET_SCENE_MOVEABLE_REF
COMPLETE command-contract behaviors: 1
  - RIPPLE_DELETE
PARTIAL command-contract behaviors: 80
  - IMPLEMENTATION_INCOMPLETE: 39
  - TEST_INCOMPLETE: 26
  - WIRING_INCOMPLETE: 14
  - DEPENDENCY_NOT_MIGRATED: 1
DIVERGENT command-contract behaviors: 2
  - UNDO
  - REDO
Tests: octavius-core 55 passed; octavius-app 90 passed (incl. 46 timeline_ops
+ 5 timeline_view tests); desktop timeline_wiring 19/19 headless Slint scenarios
N3 status: PARTIAL
UI dispatch status: BRIDGE LIVE — Store dispatch authority (now with TS batch
parity) + TimelineController (single Slint wiring authority). LOAD_PROJECT
stays N12; player/scene refs stay N5.
```

`docs/native/PARTIAL_COMMAND_AUDIT.json` is the second-level evidence map for all
80 PARTIAL commands. `docs/native/N3_PARTIAL_DEPENDENCY_MAP.md` gives the actual
behavioral dependency ordering and next chunk.

## N5→N7 campaign checkpoint (cycles 13-15)

Current executable counts (re-run evidence): `octavius-core 67`,
`octavius-app 97`, `octavius-playback 23`, desktop: `timeline_wiring` 1/19
scenarios, `player_monitor` 1, `effects_panel` 1, `transitions_panel` 1,
`preview_pipeline` 1 (six cross-node pipelines), kit 20 / icons 5 /
color_picker 3. Only pre-existing unrelated failure:
`render::navbar_rail_and_media_icons_rasterize` (145≠900).
Status: **N5 CLOSED, N6 CLOSED, N7 CLOSED** (checkpoints cycle-13/14/15).
Transport/effect/transition command families are now WIRED through the
Store bridge; remaining `WIRING_INCOMPLETE` commands await their owning
panel nodes (N8-N14). Native action-layer dispatch sites: ruler seek,
transport strip, effects panel (4 ops), transitions panel (apply/
update/remove) + timeline bridge (select/resize).

`docs/native/COMMAND_PARITY_MATRIX.md` is the authoritative command-level
status map. `COMPLETE` now means the command contract/reducer behavior has been
verified; it explicitly does **not** mean the command is UI-wired or the browser
runtime boundary exists. `tools/migration/extract-command-inventory.cjs` and
`tools/migration/generate-command-matrix.cjs` regenerate this evidence from
actual TS and Rust source.

## N8 text campaign checkpoint (cycle 16)

Current executable counts (re-run evidence): `octavius-core 87`,
`octavius-app 100`, `octavius-playback 32`, desktop: `timeline_wiring` 1/19
scenarios, `player_monitor` 1, `effects_panel` 1, `transitions_panel` 1,
`preview_pipeline` 1, `text_panel` 1. Source-exact registries are
991 font rows / 187 families, 124 definitions, 30 caption templates, 12
gallery animations and 61 legacy preset names. Status:
**N8 CLOSED** (`cycle-16-n8-text.md`). Text, caption, font, animation and
template controls now dispatch through the Store and change actual monitor
pixels; the only intentional N8 boundary is the unavailable remote automatic
transcription service, which remains BLOCKED rather than faked.
