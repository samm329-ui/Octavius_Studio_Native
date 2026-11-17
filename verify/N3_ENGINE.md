# N3 Engine core checklist — 85 reducer cases + commands + selectors + 120 undo

Sources: engine-core.ts (85 cases), commands.ts (60+ factories), selectors.ts,
keyframe-engine.ts, property-registry.ts, trim-logic.ts, snap-engine.ts (+subsystems),
time-scale.ts, clip-time.ts, track-select.ts, transition-context/instance/overlap.ts,
render-graph-ir.ts, silence-*.ts, ripple-delete/* (7), adjustment-effects.ts,
lumetri-types.ts, mappers.ts, presentation-clip.ts, preview-cache-middleware.ts,
texture-state-machine.ts, engine-hooks.ts, engine-provider.tsx, adapters.
Destination: `rust/engine/crates/octavius-core` (+ `octavius-app::timeline` metrics only).

Seeded (extend to all 85): add/move/split/delete, linked move, trim head/tail,
effect apply/remove/update/toggle, transitions in/out, selection/playhead/zoom/
canvas/fps/label, track add/remove/update + 24–72px clamp, 120-cap, selectors.

- [ ] Command-by-command test vs TS reducer outputs (all 85)
- [ ] Memoized selector parity (same inputs/outputs)
- [ ] 120 undo depth enforced
