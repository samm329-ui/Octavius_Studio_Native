# N2 UI kit checklist — `components/ui/*` (37) + color-picker + shared

Sources: components/ui/*, color-picker/**/*, shared/* (drag-data, draggable,
icons, logos, octavius-icons, portal-overlay), uploads.tsx, theme-provider.tsx.
Destination: `ui/theme.slint` + `ui/primitives.slint` + icon vectors.

## Status (audited 2026-09-15)
- [x] Token contract extracted EXACT from globals.css (button.tsx cva sizes,
      input/checkbox/switch/slider/tabs/tooltip/dialog/notice geometry, z 9999
      < 10070, breakpoints 1024/768, volume 0–200 unity-tick) →
      `rust/engine/crates/octavius-app/src/ui_tokens.rs` (21 tests) + mirrored in
      `ui/primitives.slint`; MainWindow embeds an invisible kit self-test row
      instantiating every primitive (compile+layout gate, tree-shake safe).
- [x] Slint primitives implemented with TS geometry: AppButton (6 variants ×
      4 sizes), AppInput (TextInput + placeholder + blur-commit), AppCheckbox
      (16px + ✓), AppSwitch (32×18, 14px travel, 180ms), AppSlider (8 track/
      20 thumb), AppTabsList (studio-tabbar h-9, 11px triggers, active tint),
      AppTooltip (popover px-3 py-1.5), AppDialog (512 p-6 rounded-lg),
      AppSeparator, AppKbd, AppLabel, AppBadge
- [x] toolbars.slint rebuilt exact: EditingRail (44px #0E0E12, 32px buttons,
      active gradient #25252D→#1D1D23 + rgba(180,150,255,.35) ring),
      MediaToolbar (#0d0e0f/95, #1B1B22 buttons), VerticalMeter (w-8, 6px
      track green→yellow→red, 2px white/70 peak, dB labels 7/6px)
- [x] notices.slint exact: #1B1B22 card w-340, border rounded-lg, h-7/px-3
      buttons, text-xs, backdrop dismiss semantics
- [x] theme.slint tokens from globals.css (background #0B0B0E, card #121216,
      popover #1B1B22, primary #C5AEFF/#1A1330, muted-foreground #9A9AA3,
      border .05, radius 8, studio-panel gradient, tabbar gradient)
- [x] Per-token tests green (`cargo test --workspace`: 68 at cycle-04); runtime
      icon mounting verified by deterministic scale-1 `Window::take_snapshot`
      headless test; OS screenshots retained as auxiliary evidence only
- [x] **N2-ICONS**: current TS-mounted vectors ported to `ui/icons.slint`:
      editing rail (MousePointer2/List/ArrowRightLeft/Scissors/Pen/Square/Hand/
      Type 12px), media (Upload/Type/Video/Captions/Image/Music/Camera/Volume2/
      Volume1/VolumeX/AudioWaveform 14px), navbar custom undo/redo + editor logo,
      Edit Pill Pencil. Tests compare TS/Lucide path data and rasterize them.
- [x] **N2-COLORPICKER utils**: all 13 `color-picker/utils/*` + `helpers.ts`
      ported TS-exact to `rust/engine/crates/octavius-app/src/colorpicker.rs` — hex↔rgba
      (3/6-digit, pad, NaN), rgbaToArray (transparent/short-hex/rgb runs),
      isValidHex/Rgba, getHexAlpha defaults, checkFormat (rgb|hsl|hex8 rule),
      getAlphaValue/onlyDigits(3-then-strip)/onlyLatins(7), validGradient
      (stops→rgb strings, position math, both error strings), indexActiveTag,
      DEFAULT_COLORS=24 + RADIALS_POS=9 with active center (count tests)
- [x] **N2-COLORPICKER solid visual**: popover 288px/16 padding, segmented
      Solid/Gradient tabs (40px list, 4px p-1, 4px rounded triggers), 154px
      saturation/brightness board, 11-stop hue ribbon, 10px tracks, 6px
      checkerboard, 14px/2px-ring pointers, Hex + alpha input row. Geometry is
      checked against TS/CSS by `tests/color_picker.rs` and rasterized by
      `tests/render.rs` (`ColorPickerPreview`).
- [ ] **N2-COLORPICKER gradient visual**: result/mode/angle/position controls,
      gradient markers and stop editors (utils are already ported).
- [ ] Rule enforced after N2: no ad-hoc controls outside kit
- [ ] **N2-DND**: shared/drag-data.ts + draggable.tsx payloads → native drag
      model (with N14 pointer state machines)
- [ ] **N2-MISSING-UI**: accordion, autosize-input, avatar, border-beam,
      card, chat-message, copy-button, drawer, dropdown-menu, droppable,
      file-preview, horizontal-scroll, image-loading, interrupt-prompt,
      markdown-renderer, mode-toggle, popover, resizable, scroll-area,
      select, sonner, textarea, toggle-group, toggle, visually-hidden —
      batch 2 (dialog/tooltip/tabs/slider/input/checkbox/switch/badge/kbd/
      label/separator/border done in batch 1)
- [ ] Rule enforced after N2: no ad-hoc controls outside this kit
