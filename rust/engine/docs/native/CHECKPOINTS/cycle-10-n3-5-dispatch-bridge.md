# Checkpoint — cycle-10 N3.5 dispatch bridge (first wired path)

Strict execution directive, N3.5 per `CONVERSION_GRAPH.md` (was NOT_STARTED).

## What source was migrated
- No new TS behavior ported. This cycle wired existing N3 engine behavior to
  the native shell: `engine-core.ts` `EngineStore.dispatch` ordering +
  `SET_PLAYHEAD` path + `TimelineMetrics.screen_x_to_ms` (existing N4
  authority) + `TimelineView` seek callback declarations (previously
  dead-ended inside `timeline.slint`).

## What was implemented
- `rust/engine/crates/octavius-app/src/dispatch.rs` — `Store { project, history }`, the
  single native dispatch authority: `push_cmd` (TS `is_undoable` exclusion)
  then `reduce`; `undo`/`redo` direct (TS `engineStore.undo()` parity).
- `apps/desktop/src/main.rs` — project/history `Rc` pair replaced by
  `Rc<RefCell<Store>>`; toggle/undo/redo/timer handlers route through it;
  new `on_seek`: lanes-local px → `TimelineMetrics::new(ui.zoom,
  ui.scroll_x).screen_x_to_ms` → `set_playhead` → `dispatch` → `apply_state`.
- `apps/desktop/src/lib.rs` — `apply_state` now projects
  `project.ui.playhead_time` → `playhead-ms` Slint property.
- `ui/main.slint` — `playhead-ms` property, `seek(float)` callback, forwards
  `TimelineView.seek → root.seek` and binds `playhead-ms` down.
- `ui/timeline.slint` — ruler `TouchArea` emits `seek(mouse-x)`; payload
  documented as lanes-local px with N4 owning exact ruler↔lane offsets.

## What was tested
- 5 new `dispatch::tests` (all pass): mutating dispatch pushes history +
  mutates; playhead skips history; selection skips history; undo restores
  pre-dispatch snapshot incl. redo availability; seek px→metrics→playhead
  mapping with history exclusion.
- `cargo fmt` clean; `cargo check -p octavius-app -p octavius-desktop
  --all-targets` pass (one pre-existing `kit.rs` unused-mut warning).
- `cargo test -p octavius-app -p octavius-core`: 47 + 55 pass, 0 fail.
- `cargo test -p octavius-desktop`: all pass except pre-existing
  `navbar_rail_and_media_icons_rasterize` (left 145 vs right 900 — byte
  identical to before this cycle, unrelated, still open).

## What remains / blocked
- 78 engine commands still `WIRING_INCOMPLETE` (bridge exists; per-command
  Slint emitters + payload mapping land with their N4–N14 UI nodes).
- `LOAD_PROJECT` → N12; `SET_PLAYER_REF`/`SET_SCENE_MOVEABLE_REF` → N5.
- Exact ruler↔lane coordinate sharing (rail width, scroll-sync) → N4.
- Desktop render-height failure → separate shell integration issue.

## Evidence
- Bridge: `rust/engine/crates/octavius-app/src/dispatch.rs` (+ tests).
- Wired path: `ui/timeline.slint` TouchArea → `ui/main.slint`
  seek/playhead-ms → `apps/desktop/src/main.rs` `on_seek` →
  `apps/desktop/src/lib.rs` `apply_state`.
