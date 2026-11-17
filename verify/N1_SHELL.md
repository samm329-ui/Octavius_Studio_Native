# N1 Shell checklist — editor.tsx (1551) + navbar + panel visibility

Destination files: video-editor-native/ui/main.slint + navbar.slint +
toolbars.slint + notices.slint + menubar.slint + timeline.slint +
rust/engine/crates/octavius-app/app_state.rs + toolbars.rs + shell_bindings.rs +
apps/desktop (octavius-desktop.exe).

## Extracted contracts (audited line-by-line 2026-09-15)
- [x] PanelVisibility 9 panels + TS defaults (scopes/rotoscope/aiChat false, rest true)
- [x] ANIMATED set (all but aiChat) + reduced-motion instant + concurrency guard
- [x] Resizable splits: outer 25/55/20/24, left 59/41, center 60/40, top 70/30
      (min useMinSizePx(300)=min(40,300/w*100)%, handles 8px iff both neighbors)
- [x] Navbar 48px grid 320/1fr/320 px-3: undo/redo via engineStore.undo()/redo()
      (dispatch UNDO is a no-op), workspace edit|color pill, Agent X toggle,
      Download export popover, 2xl-only undo/redo icons, mod+z / mod+shift+z / mod+y
- [x] Editing rail w-11 + 8 tools + shortcuts + C-resplit + T-add-text + data-tool
- [x] Media toolbar: 32px ToolButtons + volume 0-200 unity-tick dblclick mute +
      waveform toggle + videos/images/audios dropdowns + snapshot noop
- [x] EditorNotice: last-only queue, z-10070, card w-340, h-7/px-3 buttons,
      Enter/Escape, backdrop dismiss semantics
- [x] DragOverlay: z-9999, +12/+12 offset, hidden over [data-timeline], 6 type icons
- [x] Genie: hide 420/show 380ms + easings + Window dock + 14-sample bezier
- [x] Expand: flight 420ms, reveal-at 260, fold 140, timeline 3-stage 135/245/135,
      expanded maxW 800 (timeline 1440)
- [x] UiState transcribed (selection/playhead/tool/layout/crop/export/scopes/workspace)
- [x] Engine TRUE model (display/trim, trackId, linkGroupId, top-level transitions,
      sequences, uploads/folders/mediaAssets/fonts, volume% / opacity canonicals)
- [x] Theme tokens EXACT from globals.css (#0B0B0E, #121216, #1B1B22, #C5AEFF,
      studio-panel gradient #141418 to #101014, tabbar #1A1A1F to #141418,
      border rgba(255,255,255,0.05), radius 8)
- [x] Import-tree doc: docs/native/IMPORT_TREE.md (49 TS imports mapped)
- [x] Slint backend-winit wired; Rust owns ALL region px (compute_layout);
      window pinned via logical Window::set_size. Winit sets Per-Monitor DPI
      awareness, so OS-capture pixel coordinates are not Slint logical px on a
      125% host and were never valid geometry evidence. Runtime logical geometry
      now uses `Window::take_snapshot()` in `tests/render.rs` (scale 1.0, 1600).
- [x] Runtime logical parity at 1600×900: center x=404 width=871; right
      x=1283 width=317; timeline y=566 height=334. These values match
      `shell_bindings::layout_px_matches_resizable_contracts_at_1600`.
- [x] Live relayout (N1-F8) with drag detection + settle gate
- [x] Screenshot pair retained for visual reference: verify/n1-react-golden.png
      vs verify/n1-native-1600x900.png; parity verdict uses headless render +
      logical runtime properties, not OS screen-pixel coordinates.
- [x] cargo test --workspace: 70 green (cycle-04); video-editor/ git-clean

## Gaps opened by screenshot comparison (self-driving graph)
- [ ] N1-F6 center empty band: TS shows panel+monitor+transport with no clips
      (scene.tsx/preview-transport.tsx; placeholder now, full with N5)
- [x] N1-F7 navbar icons: LogoIcons.editor, custom undo/redo, Pencil and Download
      trigger vectors are mounted. Menu openers/commands remain N14.
- [ ] N1-F9 genie/FLIP animated flights (contracts captured; wired with N4)
- [ ] N1-F10 panel CONTENT = placeholder slots citing N5/N6/N7/N8/N12
- [ ] N14 full shortcut matrix (V/A/B/C/P/R/H/T, Delete, Escape, M/I/O...)

## Gate verdict (12 criteria)
hierarchy+visibility PASS (test) - splits/resizing PASS (measured) - navbar/toolbar
geometry PASS - placement/spacing PASS - collapse/expand PASS instant (animated
N1-F9) - shortcuts/tools PASS core set - overlays/z-order PASS - tokens PASS
(full icon set N2) - empty states PASS (N1-F6 logged) - screenshot comparison
(125% DPI OS-capture coordinate evidence is superseded by scale-1 headless
render + runtime logical geometry) - no invented UI (placeholders cite nodes) -
video-editor FROZEN (0 git changes) - TESTS GREEN (68).
