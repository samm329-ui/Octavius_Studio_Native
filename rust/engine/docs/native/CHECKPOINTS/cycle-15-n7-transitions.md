# Cycle 15 — N7 Transitions (CLOSED)

Campaign node 3/3. Consumes the N5 evaluation context; effects (N6) are
proven to run inside the same evaluated clip the transition pass wraps.

## Source inventory + extraction

- `data/video-transitions.ts` — `VIDEO_TRANSITIONS` measured FROM source:
  **67 entries** (31 direct definitions + 36 factory-built FI/VR entries via
  the five transcribed factory templates; source order preserved),
  `defaultDuration` in SECONDS, `TransitionControl` shapes incl. shared
  `durationControl/directionControl/easingControl/softnessFactor`,
  `DISABLED_TRANSITION_CATEGORIES` = smart-tools + transformers →
  **15 disabled kinds** (`isTransitionDisabled` kind-set parity),
  `getTransitionDef` canonical aliases (`cross-dissolve`→`fade`,
  `iris-round`→`circle`).
- Evidence: `docs/native/TRANSITION_INVENTORY.json` +
  `tools/migration/extract-transition-inventory.cjs` →
  `rust/engine/crates/octavius-core/src/transitions_registry.rs`.
- Note (recorded, not obeyed blindly): the stale "104 kinds" prose in
  `ai/tools/transition-tools.ts` contradicts the code it enumerates
  (`VIDEO_TRANSITIONS.filter(!disabled)` = 52). Registry numbers come from
  the source data itself.
- `data/transitions.ts` — legacy 15-entry thumbnail list (kind+direction
  variants); NOT an evaluation registry; not transcribed.
- `engine/engine-core.ts` — `APPLY_TRANSITION` (same-track rule, duplicate
  pair+placement guard, interval-overlap guard, handle clamp via
  `clampTransitionDuration`), `REMOVE_TRANSITION`, `UPDATE_TRANSITION`
  (N3.6 closed; wiring now live).
- `panels/transition-panel.tsx` — browser handleApply: place auto/start/end/
  between pair resolution with 1ms neighbor tolerances, `previous` = latest
  `to ≤ from+1`, `next` = first `from ≥ to−1`; disabled kind early-return;
  duplicate/overlap/handle guards; numeric control defaults build; toast
  outcomes. Inspector: duration slider (0.1–5s @0.05s), alignment buttons
  (center/start/end), easing select, reverse toggle.
- `player/transitions/timings/{linear,spring}-timing.ts` — TTR attempted:
  `Unsupported bare/package import 'remotion'` (dialect); spring is a
  presentation-timing option and never enters engine
  `Transition["easing"]` — documented, engine set is exact.

## Implementation + wiring

- `octavius-core::transitions` — lookup incl. aliases, `is_transition_disabled`
  (kind set), `default_duration_ms` (`round((defaultDuration ?? 0.5) * 1000)`
  — transition-tools apply path), `enabled_transitions` (52 = list_transitions).
- `octavius-app::transition_ops` — TS browser pair resolution (pure),
  effective placement (`incoming ? BETWEEN : OUT`), numeric-default params,
  duplicate check.
- Runtime reuse (never forked): `ner-evaluation::transition_eval` owns
  `compute_transition_overlap` (presentation/render windows, handle math),
  `compute_transition_progress` (render-window raw fraction +
  `apply_easing` cubic-bezier), `evaluate_transitions` (dissolve =
  two-layer opacity; non-dissolve = single A/B Transition-node path per
  FAMILY_RENDERER; edge IN/OUT = black counterpart). `ner-renderer` owns
  per-kind pixel/frame renderers with `normalize_transition_kind` →
  cross-dissolve fallback for unsupported kinds (runtime contract,
  documented — not a fake).
- Timeline bridge (the N4→N7 deferred seam): `timeline_view::project_bridges`
  ports `timeline.tsx:2267-2366` exactly — 8px visual floor,
  alignment-derived anchor from the OUTGOING clip's `display.to` cut (clips
  unmodified by transitions), 20%..80% lane band, amber/white selected
  border, kind-first-two-words + `X.Xs` labels, hidden-track gating; Slint
  repeater with 4px edge handles: click → `set_selection([t.id])` (TS
  selection-by-transition-id semantics preserved), handle drag → TS sign
  convention (left `+dx`, right `−dx`, floor 100ms) dispatched per move
  exactly like TS (un-batched).
- UI (Slint): transition browser (67 rows, disabled grayed) + place cycle
  (Auto/Start/End/Between) + inspector (duration slider, alignment cycle,
  engine-easing cycle, reverse, remove) → `bind_transitions` →
  `Store.dispatch` (`APPLY/UPDATE/REMOVE_TRANSITION`) → evaluation →
  `push_monitor`. Apply failures surface on the notice host (TS toast
  channel).

## Evaluation order (§11 — determined from source/runtime, not assumed)

`ner-evaluation::EvaluationEngine::evaluate`: clip pass (`clip_eval`
computes transition-adjusted windows, then transform → compositing →
**effects** per clip) → `evaluate_transitions` (mutates
`transition_opacity`/Transition-node state) → z-sort → `ner-renderer`
applies effects to the clip's own pixels, then composites attenuated by
`transition_opacity`. Proven by
`transition_chain::evaluation_order_effects_then_transition_per_runtime_authority`
(same clip carries effect stack + attenuated opacity; the effect visibly
changes the transitioned frame).

## Tests

- `octavius-core::transitions` — 6 (count==67, unique ids/kinds + duration
  control on every entry + source anchors first/last, aliases, disabled
  set==15 & enabled==52, default-duration ms, easing option set + wipe
  duration/direction/softness source-exact).
- `octavius-app::transition_ops` — 5 (auto closest-junction, place modes,
  empty project, numeric defaults incl. string→0, place cycle).
- `octavius-playback::transition_chain` — 10 PIXEL tests: dissolve A→B
  monotonic handoff; duration change moves the actual interval; easing
  changes progress at the same timestamp (linear 0.25 vs ease-in-out 0.156);
  wipe direction mirrors output (half-region equality); removal restores
  hard cut + replacement changes output; edge OUT fades to black; start/end
  alignment windows; alias kinds blend; ordering (above); bridge tests in
  timeline_view (6 total incl. geometry/selected/hidden gating).
- `apps/desktop/tests/transitions_panel.rs` — headless real window: browser
  67 + gate, disabled rejected, apply wipe (auto BETWEEN) → transitions
  projected + inspector + blend at cut; duplicate rejected with notice;
  duration slider widens interval (frame changes at 1300); alignment/easing/
  reverse cycles update the projection; undo×6 → hard cut restored (history
  parity), redo → back; place cycle covers TS modes; remove restores cut;
  bridge geometry (x 75 / w 50 @ zoom 1), bridge click → selection-by-id +
  inspector bind; left-handle +100px → 1500ms (bridge widens); right-handle
  −60px → 2100ms. Raster scenario: dissolve shows a visible red+blue blend
  (>5000 blend px) in the real window snapshot where the hard cut showed
  none.
- `apps/desktop/tests/preview_pipeline.rs` — all six cross-node pipelines
  (timeline→player→monitor; +effect; +transition; +both; seek→exact frame;
  play→advancing frames; pause+seek reproduces the byte-identical frame).
- Regressions: N3 core 55→67 (+effects/transitions), N3.5 dispatch (+
  transient test), N4 timeline_wiring 19/19, kit/icons/color-picker green;
  `ner-renderer` 56, `ner-evaluation` 246+71+2+3 green.

## Boundaries

- `spring` timing is presentation-only (never engine state — TS parity).
- Transition-clip-type clips (`ClipType::Transition`) are skipped by the
  bridge: no TS export/preview renders them (export contract type list has
  no `"transition"`).
- Unsupported render kinds normalize to `cross-dissolve` by the runtime
  contract (`normalize_transition_kind`) — recorded, not hidden.
- Undo/redo history-depth divergence stays the documented N3 behavior
  (native 120 vs TS 10; snapshot redo).
- Bridge resize handle drag dispatches per move (TS-faithful; no batching
  added).

## Status

**N7: COMPLETE** — all 67 source-defined transitions accountable
(identity/params/duration/progress/easing/direction/relationship/overlap/
evaluation/render), picker + bridge + inspector wired through the real
command path, serialization via Project serde, undo/redo proven, integrated
with the player observably (window-raster dissolve).
