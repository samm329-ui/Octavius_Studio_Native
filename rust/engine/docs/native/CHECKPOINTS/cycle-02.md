# Cycle 02 — N1 Slint backend wiring + geometry parity (2026-09-15)

## Bugs found (evidence, not guesses)
1. **Window runaway growth +76px/cycle**: Slint winit auto-fits the platform
   window to content LAYOUT MIN (backend applies `layout_constraints()` from
   root layout_info; compiler layout.rs promotes `width:`→min+max on layout
   children). MediaToolbar 48px + ruler 28px inside the timeline region =
   the +76 structural offset per relayout. FIX: Rust owns absolute px
   (compute_layout → RegionPx); regions are plain positioned Rectangles
   (min-width 0, zero propagation); platform window PINNED via
   `Window::set_size` — the web model (viewport sizes content, never vice
   versa) restored.
2. **set_size units (EMPIRICAL)**: `set_size(Physical(w,h))` on this host
   yields a **w×h logical client** (DPI 125%: env 1200→client 1200 logical).
   pin_window must NOT pre-multiply by scale. Documented at call site.
3. **Slint `horizontal-stretch` does not reproduce TS flex-%** (regions got
   preferred-based sizes, shares skewed 40%/55%/25% at 1200 and clipped at
   1536-px logical screens). Replaced by Rust arithmetic splits — which is
   also the true react-resizable-panels mapping (JS computes px, not CSS).
4. `compute_compact` borrow conflict, `if`-block layout props, `:=` readback,
   percent-on-x, `accept-focus`/bool-vs-EventResult — all fixed in-file.
5. **N1-F8 real bug**: initial apply raced the pin; settle timer with
   position-drag detection now re-applies after every settle (verified live
   resize 1600→1400: edges 435/445/1104/1114 = re-derived contract).

## Measured parity (runtime, Win32 client-exact)
- 1600×900: L 0–497 · handle · C 507–1262 · handle · R 1272–1596;
  content-y 56; navbar 48; y-edges 48/56/… exact.
- 1400×700 after drag: 435/445/1104/1114/1396 (contract 435.2/445/1103.8/1114).
- Theme tokens transcribed from globals.css: #0B0B0E/#121216/#1B1B22,
  studio-panel gradient #141418→#101014, tabbar #1A1A1F→#141418,
  primary #C5AEFF, border rgba(255,255,255,.05), radius 8.

## Shortcuts + callbacks (N1-F1/F2 closed)
- mod+z / mod+shift+z / mod+y → History undo/redo direct (NOT dispatch —
  documented no-op in TS); FocusScope key-pressed; Navbar can-undo/can-redo
  flags wired; toggle-panel re-derives geometry (hidden ⇒ 0 ⇒ space+handle
  release; solo ⇒ 100).

## Files
apps/desktop/src/main.rs (rewritten), rust/engine/crates/octavius-app/src/shell_bindings.rs
(RegionPx absolute + 6 tests), rust/engine/crates/octavius-core/src/history.rs
(redo_depth), ui/{main,navbar,timeline,toolbars,theme}.slint.

## Tests: 33 green · video-editor/ frozen (git 0) · capture pair in verify/
N1-react-golden.png vs N1-native-1600x900.png

## Gaps opened by screenshot comparison (self-driving)
- N1-F6: center empty-state band (TS paints panel+monitor+transport; source
  scene.tsx/preview-transport.tsx → ships with N5 scene, placeholder now)
- N1-F7: navbar MenuBar/real items/icons (menu-bar.tsx; icons N2)
- N1-F9: genie/FLIP animated flights (contracts captured; N4 wiring)
- N1-F10: panel content = node work (N5/N6/N7/N8/N12), placeholders cite nodes
- N14: full shortcut matrix (V/A/B/C/P/R/H/T, Escape)
