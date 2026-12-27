# Adjustment effects lose enablement on UI reload

## Evidence

The [mounted inspector run](inspector-adjustments-reload.log) enters four
values through the production numeric controls and the native fenced
dispatch facade. The Tauri MockRuntime commits each change. Native save
and reload retain the effect instances and evaluation produces the expected
parameters at 1000 ms.

| Control | Authored | Native evaluated value |
| --- | --- | --- |
| Brightness | 150 | 1.5 |
| Contrast | 125 | 1.25 |
| Saturation | 75 | 0.75 |
| Blur | 12 | 12 pixels |

The harness then loads the native project into the production UI store using
its normal `LOAD_PROJECT` action. Local `saturate` and `blur` become disabled
and receive `__quarantine=unsupported-kind`. Native and persisted instances
remain enabled at this boundary. Editing brightness to 160 then sends the
locally disabled instances in the next clip update. Native evaluation omits
both effects, and the saved project retains them disabled.

## Ownership and correction

`engine-core/reducer.ts::quarantineUnsupportedEffectKinds` runs during
`LOAD_PROJECT`. Its video lookup uses the UI video catalog, which names
these effects `saturation` and `gaussian-blur`. The quick adjustment writer
in `adjustment-effects.ts` emits `saturate` and `blur`. The native
`EffectParams::from_browser` mapping accepts both spellings. The next
adjustment update copies the local effect stack into the native command.

Define one canonical effect-kind contract and resolve supported aliases
before quarantine. Preserve instance IDs, order, parameters and enablement.
Keep unknown kinds explicitly quarantined. Test quick adjustments through
native save/open, UI hydration, a subsequent unrelated edit and undo/redo.
Compare evaluated effects and rendered pixels before and after reopening.

The test uses a synthetic clip and mounted inspector with loopback transport
to Tauri MockRuntime. It proves the UI hydration and native state divergence.
It does not establish physical preview pixels or a packaged desktop launch.

## Reproduction

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --effects`.
The harness deliberately reloads the UI store and edits brightness afterward.
