# Checkpoint — cycle-11 N4 timeline ops + wiring (first wired slice)

N4 per `CONVERSION_GRAPH.md` (`timeline/*` + use-timeline-events + shortcuts).
N3/N3.5 work untouched: `Store` is still the single dispatch authority;
`TimelineController` only maps Slint events to existing ops/commands.

## Inventory source
Full interaction→command map surveyed from frozen source (selection, razor,
delete/ripple, drag, trim, clipboard, track ops, markers, zoom/scroll,
playhead, 30+ shortcuts, context menus, tools). Implemented this cycle: the
interaction core + all emitters expressible without N5/N11/N12/N14 UI.

## TTR
Attempted via bun on `new-track-drop-resolver.ts`, `scroll-sync.ts`,
`clip-clipboard.ts`, `time-scale.ts` — all fail structurally:
`Unsupported ExportNamedDeclaration` (clip-clipboard also cross-module
import rule). Dialect cannot lower ES exports at all → minimal semantic
ports with source-derived tests. Recorded in `timeline_ops.rs` header.

## What was implemented
- `rust/engine/crates/octavius-app/src/timeline_ops.rs` (+20 tests): SnapEngine port
  (magnetic/lock/hysteresis/collision/legacy), tool-id parse (cut/slip
  rejected), link-aware select + shift-toggle + clear, frame-snapped razor,
  split-at-playhead with fallback + bound-guard evidence, partitioned
  delete, snap-aware move fan-out, frame-quantized trim, TS-exact
  copy/paste/cut, clone/link/unlink/unmerge, markers + ±0.5 seek, zoom
  steps, marks-or-selection ripple with plan guards, lane layout math.
- `rust/engine/crates/octavius-app/src/timeline_view.rs` (+3 tests): lane rows, clip
  blocks, playhead x, tool ids through `TimelineMetrics`.
- `apps/desktop/src/lib.rs`: `TimelineController` (store + snap + press
  state), `apply_timeline`, `refresh`, `bind_timeline` (now also owns
  toggle/undo/redo — main.rs slimmed to match).
- `ui/timeline.slint` + `ui/main.slint`: ClipBlock/LaneRow repeaters,
  selection tint, playhead line, press/release/click/razor/empty emitters,
  active-tool + playhead-x + models forwarded, keyboard
  (Delete/C/V/M/+/- plus existing undo/redo).
- `apps/desktop/tests/timeline_wiring.rs`: one end-to-end test, 7 headless
  scenarios through the REAL generated MainWindow (invoke_* → assert store
  + Slint properties). Single #[test] — Slint testing platform is
  thread-pinned ("initialized in another thread" if split across tests).

## Behavioral corrections found by tests (TS won every time)
- Paste playhead clamps to content end (got [3000,5000], not [5000,7000]).
- Markers live in `timeline_markers` vec, not the `markers` JSON map.
- Trim extension needs source handles (soft-recovery clamp is real).
- Snap lock target itself collides → collision clamp wins (TS order).
- Split replaces the id with (1)/(2) halves; out-of-range split is false.
- Zoom ×1.5 then ×0.75 ≠ identity (matches TS multiply semantics).

## Verification
- `cargo fmt` clean; `cargo check --all-targets` clean (one pre-existing
  kit.rs warning).
- octavius-app 70 + octavius-core 55 pass; desktop kit/icons/color +
  timeline_wiring pass.
- `render` suite: only the pre-existing `navbar_rail...` failure, byte
  identical (left 145 vs right 900), unrelated, still open.

## Remaining N4 (dependency-ordered)
- Exact ruler↔lane rail offsets + scroll-sync container + hand pan.
- Track-header buttons (mute/lock/hide/add/remove) on real header UI.
- Trim/transition-resize handles as press/release emitters (ops ready).
- Context menus + menubar items (N14), waveforms/fades/curves visuals
  (N4/N11), text-tool creation (N8), preview-cache bar (N5), Space/transport
  (N5), copy/paste/cut menu+shortcut emitters (ops ready, N14).
- Second-level audit reclassification for now-wired commands (deferred
  dedicated pass — JSON matrices intentionally untouched this cycle).
