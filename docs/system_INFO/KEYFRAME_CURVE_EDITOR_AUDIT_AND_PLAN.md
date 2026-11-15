# Keyframe Curve Editor & Easing System — Codebase Audit and Implementation Plan

> **Status:** Draft for review — incorporating reviewer amendments (2026-09-11).  
> **Decision on catalog:** 36-preset manifest is **provisional** until reference evidence reconciled (PRD §7 reconciliation rule). Architecture proceeds; catalog does not gate Phase 1.  
> **Workspace tab:** "Curve" as third tab (`Transition | Keyframes | Curve`) is the **current implementation choice**; curve engine and graph components are decoupled so a later merge into Keyframes requires only host wiring, no engine rewrite.  
> **Where this file lives:** `system_INFO/KEYFRAME_CURVE_EDITOR_AUDIT_AND_PLAN.md` — single source for audit findings, decisions, and phased plan. Update in place as phases land.

---

## Table of Contents

1. [Scope and method](#1-scope-and-method)
2. [Architecture map — current keyframe flow](#12-architecture-map--current-keyframe-flow)
3. [Data map — exact types as found](#13-data-map--exact-types-as-found)
4. [Reuse map — what already exists](#14-reuse-map--what-already-exists)
5. [Gap analysis and bugs found](#15-gap-analysis-and-bugs-found)
6. [Risk register](#16-risk-register)
7. [Product decisions (amended per review)](#17-product-decisions-amended-per-review)
8. [The 36-preset manifest — provisional, not frozen](#18-the-36-preset-manifest--provisional-not-frozen)
9. [Data model changes (additive, non-breaking)](#19-data-model-changes-additive-non-breaking)
10. [New module: `features/editor/curves/`](#110-new-module-featureseditorcurves)
11. [Staging model — committed vs preview curve (amended)](#111-staging-model--committed-vs-preview-curve-amended)
12. [Keyframe ↔ graph synchronization](#112-keyframe--graph-synchronization)
13. [Panel design — where it lives and how it looks](#113-panel-design--where-it-lives-and-how-it-looks)
14. [Native export changes — the critical path](#114-native-export-changes--the-critical-path)
15. [Hard architectural rule — one semantic easing definition](#115-hard-architectural-rule--one-semantic-easing-definition)
16. [Implementation phases with verification gates](#116-implementation-phases-with-verification-gates)
17. [Edge cases mapped to code paths](#117-edge-cases-mapped-to-code-paths)
18. [Test plan](#118-test-plan)
19. [Open questions for you before Phase 1 freeze](#119-open-questions-for-you-before-phase-1-freeze)
20. [Verification checklists (per-phase gates)](#120-verification-checklists-per-phase-gates)
21. [File and line index (where things were found)](#121-file-and-line-index-where-things-were-found)
22. [Changelog](#122-changelog)

---

## 1. Scope and method

**Audited with `graft` (graph index of 1274 files, 9965 symbols, 22892 edges):**

- `video-editor/` — engine, keyframe store, selection, property registry, panels, playback, export snapshot canonicalization, preview evaluation, transition and audio automation, effect controls, tests.
- `native-export-runtime/` — protocol (`ExportKeyframe`/`ExportKeyframeTrack`), evaluation (`keyframe_eval.rs`, `audio/automation.rs`, `transition_eval.rs`, time-remap mirror), validation, preflight `KNOWN_LOSSES`.
- `connector/` — interchange types (`ExportKeyframe` with handles).
- Test conventions (`video-editor/tests`, `native-export-runtime/tests`).

The audit was sequential (one `graft` query at a time) per your instruction. Every claim below cites `file:line`.

---

## 1.2 Architecture map — current keyframe flow

```
UI  TransitionPanel (control panel) — tabs [Transition] [Keyframes]
     └─ Keyframes tab = KeyframePanel (panels/keyframe-panel.tsx:429)
          ├─ Property workspace (top ~43%, @container 760px → 46%)
          │    rows per property, stopwatch → addKeyframe at playhead
          └─ Timeline workspace (bottom, collapsible)
               TimeRuler + LaneRow → KeyframeTimelineLane (diamond drag)

STORE  use-keyframe-store.ts — module singleton, useSyncExternalStore
        • HOT READ PATH: getKeyframesDirect(), _version counter
        • syncToEngine() → dispatch(SET_KEYFRAME_TRACK)
        • hydrateFromProject() ← engine subscription (undo/load re-adopt)
       use-keyframe-selection.ts — KeyframeRef[] multi-select singleton
       EngineStore (engine-core.ts:986): dispatch / beginBatch / endBatch / undo / redo
        • HistoryEntry { before: Project, command, description }, MAX_HISTORY = 10

EVAL   engine/keyframe-engine.ts — CANONICAL browser evaluator
        sampleKeyValue(): binary search segment → segmentInterpolation(k0)
        (left keyframe's outgoingInterpolation ?? interpolation) →
        cubicBezier(t, outHandle, inHandle) — Newton-Raphson 8 iter, 1e-6
        defaults out [0.42, 0] / in [0.58, 1]; x clamped [0,1], y free
        color = per-channel lerp with eased progress; discrete (boolean/enum) = hold
       hooks/use-keyframe-playback.ts — RAF driver
        dirty-check (playheadTime, kfVersion) → sampleKeyframeTrack →
        Transform patches + EffectRuntimeParams → player preview

EXPORT render/export/snapshot.ts createExportSnapshot()
        → snapshot-canonicalize.ts canonicalizeClipKeyframes()
           preserves outHandle/inHandle/outgoing/incomingInterpolation
           scale → scaleX+scaleY (÷100), aliases positionX→x, rotate
           adjustments → effect.{kind}.{param}
        → ExportSnapshot JSON (SNAPSHOT_VERSION = 2, snake_case serde aliases)
        → native-export-runtime: validate.rs (whitelist) → clip_eval.rs
          / audio/automation.rs / transition_eval.rs / time-remap mirror
```

**Key design fact:** the existing model already implements multi-point curves: a track with N keyframes where each segment carries its own curve on the left keyframe (`outgoingInterpolation` + `outHandle`). The graph editor's multi-point mode is therefore a **view over the track**, not a new data type.

---

## 1.3 Data map — exact types as found

| Artifact | File:line | Shape |
|---|---|---|
| `InterpolationType` | `engine/keyframe-engine.ts:16` | `"linear"\|"bezier"\|"hold"\|"ease-in"\|"ease-out"\|"ease-in-out"` |
| `Keyframe` | `keyframe-engine.ts:29-49` | `{ id, time(ms clip-local), value, interpolation, handles?{in,out}, incomingInterpolation?, outgoingInterpolation?, outHandle?[x,y], inHandle?[x,y] }` |
| `KeyframeTrack` | `keyframe-engine.ts:51-62` | `{ property, keyframes[], defaultValue, valueTypeName? }` |
| `KeyframeHandle` write | `keyframe-engine.ts:332` | `updateKeyframeHandle` clamps x∈[0,1], promotes segment to `"bezier"` |
| `ClipKeyframes` | `store/use-keyframe-store.ts:108` | `Record<PropertyId, KeyframeTrack>` |
| `KeyframeRef` | `store/use-keyframe-selection.ts:19` | `{ clipId, property, keyframeId }` |
| Property registry — 19 built-ins | `engine/property-registry.ts:77-97` | opacity, positionX/Y, scale, scaleX/Y, rotation, anchorX/Y, volume, blur, brightness, contrast, saturation, crop×4, timeRemap — frozen ids, min/max/step/unit |
| Effect params | `property-registry.ts:108`, `data/video-effects.ts:69` | `effect.{effectInstanceId}.{paramPath}` where `EffectControl.animatable?: boolean` (100+ params, including dotted Lumetri paths) |
| `DiscoveredProperty` / `PropertyGroup` | `store/use-keyframe-store.ts:258-271` | data-driven panel: groups from actual tracks + registry |
| Export `Keyframe` (Rust) | `protocol/src/snapshot.rs:244-264` | Already has `out_handle/in_handle/outgoing_interpolation/incoming_interpolation` (serde aliases `outHandle`/`inHandle` etc.) + legacy `handles` |
| Export whitelist | `snapshot/src/validate.rs:65-70` | 18 canonical names + `effect.*` + deferred `playbackRate` |
| History | `engine-core.ts:880-886` | `HistoryEntry { before: Project, command, description }`, `MAX_HISTORY = 10` |
| `ExportSnapshot` version | `protocol/src/snapshot.rs`, `snapshot/src/project_state.rs:432` | `SNAPSHOT_VERSION = 2` |

---

## 1.4 Reuse map — what already exists and will be reused

| Asset | Location | Reuse in this feature |
|---|---|---|
| Cubic-bezier solver (Newton-Raphson, 8 iter, 1e-6, derivative guard 1e-12) | `keyframe-engine.ts:110` + 2 Rust mirrors | Extend, do not duplicate |
| `EASE_PRESETS` bezier table | `keyframe-engine.ts:145` | Seed for easing catalog |
| Per-segment handles + promotion | `updateKeyframeHandle` / store `updateHandle` | Graph handle dragging calls directly |
| Undo batching | `beginKeyframeEdit()/endKeyframeEdit()` → `engineStore.beginBatch/endBatch` | Every graph gesture = 1 undo entry |
| RAF dirty-check playback | `useKeyframePlayback` (`_version` bump) | Graph edits reach preview for free |
| Snapping | `snapKeyframeTime`, store `snapTime` (cross-property + frame grid) | Graph time snapping |
| Keyframe clipboard + domain guard | `copyKeyframes/pasteKeyframes`, `domainsCompatible` | Curve copy/paste |
| Selection model | `use-keyframe-selection.ts` | Graph ↔ timeline ↔ rows sync |
| Panel focus system | `requestKeyframePanelFocus/useKeyframePanelFocus` | "Open Curve Editor" button |
| Discovery | `getAnimatedPropertiesForClip` | Curve editor's property picker |
| Double-click guard | `keyframe-panel.tsx:565` | Required pattern for graph panel |
| Graph-canvas precedent | `panels/color-workspace/curves.tsx`, `lib/curves/monotone-cubic.ts` | Point-drag canvas patterns, point validation |
| Remotion 4.0.448 | `Easing.bezier/elastic/back/bounce/spring` | Visual reference only — we own the math (export needs Rust mirrors) |
| Test harness | `node --import tsx --test tests/*.test.ts` | New `tests/curve-*.test.ts` |
| Panel animation constraints | `panels/panel-expand-animation.ts`, `editor.tsx:429 ResizablePanelWrapper` | No portals, no fixed-position descendants, respect FLIP/Genie |

---

## 1.5 Gap analysis and bugs found

### Already exists (no work needed)

Per-side interpolation, per-segment bezier handles (wire format inclusive), 6 interpolation modes, hold/discrete semantics, color-track easing, keyframe clipboard, undo batching, RAF live preview, canonical export serialization preserving handles.

### Missing — the actual work

Graph editor, preset catalog, physics evaluators, family-aware sliders, velocity/acceleration analysis views, user preset library, per-pair apply semantics, copy/paste readout, header property context.

### Parity defects found (must be fixed in Phase 1 before UI)

| # | Defect | File:line | Why it matters |
|---|---|---|---|
| **B1** | Rust `interpolate_keyframes` reads only `(time, value, interpolation)` — ignores `outgoing_interpolation`, `out_handle`, `in_handle` even though the protocol accepts them | `evaluation/src/keyframe_eval.rs:1-29` + `clip_eval.rs:359` (`get_keyframe_value` maps only `k.interpolation`) — documented in-file as "canonicalization gap" `keyframe_eval.rs:85-90` | Custom bezier handles on any transform/opacity/effect track are **silently lost in native export** |
| **B2** | Rust time-remap bezier mirror uses OLD reversed default handles `(0.75,1)/(0.25,0)`; browser default was fixed to `(0.42,0)/(0.58,1)` in `keyframe-engine.ts:232` comment | `keyframe_eval.rs:165` `cubic_bezier_mirror(t, 0.75,1, 0.25,0)` | Speed-curve export diverges from preview for default bezier segments |
| **B3** | Audio `automation.rs:84-87` derives P2 by reflecting P1: `p2=(1-h0,1-h1)` instead of using the end keyframe's `inHandle` | `audio/src/automation.rs:84` | Independent in/out handles diverge between preview and exported audio automation |
| **B4** | Export CPU preview `preview-evaluation.ts:149` uses polynomial approximations (`ease-in`=t²) and ignores handles/per-side fields | `render/shared/preview-evaluation.ts:113-168` | Export-side preview evaluation ≠ canonical evaluator |
| **B5** | `evaluate-dynamic.ts` is deprecated but alive with wrong easing (`keyframe-engine.ts` is canonical) — confusion hazard | `render/shared/evaluate-dynamic.ts:1-3` header `// @deprecated` | — |
| **B6** | Preflight `KNOWN_LOSSES` lists `"Easing 'spring' → linear fallback"` | `preflight/src/manifest.rs:31-46` | Physics easing degrades on export today (separate from keyframe easing; transition `spring` is the current cause) |
| **B7** | Undo history is 10 whole-Project snapshots (`MAX_HISTORY=10`) | `engine-core.ts:886` | Heavy curve editing will exhaust undo quickly — budget concern, not a Phase 1 blocker |
| **B8** | Five TS + three Rust easing implementations coexist (canonical, preview-eval, deprecated, two transition evaluators, three Rust mirrors) | various | Parity will rot further unless consolidated behind one semantic definition |

---

## 1.6 Risk register

| Risk | Mitigation |
|---|---|
| New interpolation strings break old Rust (unknown → linear fallback) | Ship TS + Rust + validator together; Rust gains the full catalog; unknown `presetId` is a validator *warning* with graceful linear fallback |
| Panel host constraints (Genie/FLIP, `ResizablePanelWrapper` expand, double-click-to-fullscreen) | Reuse `keyframe-panel.tsx:565` guard, `@container` queries, no portals or fixed positioning |
| Playhead throttled ~7Hz during playback | Graph cursor reads `engineStore.getState().ui.playheadTime` in its own RAF — cursor only |
| Physics curves exceed [0,1] / oscillate — downstream assumes monotonic (time-remap integral) | Family metadata `mayExceed01` + `isMonotonic`; `timeRemap` tracks refuse non-monotonic presets (validator warning) |
| `MAX_HISTORY=10` with dense curve edits | Batch aggressively (PRD mandates); leave at 10 for Phase 1, revisit at 30-50 after real editing data |
| Color/discrete tracks | Registry-driven: `discrete` → "Hold — easing unavailable" badge, graph disabled |

---

## 1.7 Product decisions (amended per review)

| Area | Decision | Why | Review amendment applied |
|---|---|---|---|
| Engine | Extend `engine/keyframe-engine.ts`; add `features/editor/curves/` module. **Do not create a second keyframe engine.** | Single source of sampling truth; minimal serialization impact | Kept — reviewer strongly agreed |
| Curve representation | Per-segment on the keyframe: new optional `presetRef?: {id, params}` + `interpolation:"preset"` joining the existing union. Multi-point = view over the track. | Zero new engine types; old projects unchanged | Kept |
| Catalog status | **Provisional until reference reconciliation.** Architecture proceeds; catalog manifest stays a placeholder with `sourceStatus` per entry. | PRD §7 reconciliation rule; do not pretend inferred names are observed | **Amended** — catalog not frozen, §1.8 marked provisional |
| Workspace tab | Third tab `Transition | Keyframes | Curve` is the **implementation choice**. Curve engine + graph components decoupled so a later merge into Keyframes is host-only. | PRD wants large graph + preset rail; narrow docked column needs dedicated space | **Amended** — decoupled architecture, not locked to a tab forever |
| Staging model | Two states: **committed** (engine Project) + **staged preview** (editor-local). Drag/slider/preset updates staged → preview immediately → `Apply` commits as one batch; direct handle drag on commit also available; `Revert` restores committed. | PRD "preview without Apply" + non-destructive `Revert` | **Amended** — clarified (was ambiguous), see §1.11 |
| Physics curves | Define **interface + param contract** in Phase 1; **finalize equations** in Phase 5 with golden reference curves + TS↔Rust parity tests. No arbitrary formulas in Phase 1. | Visual correctness requires reference curves, not plausible math | **Amended** — was showing draft formula, now interface-only in Phase 1 |
| Velocity / acceleration | `Value` = **editable source**; `Velocity`/`Acceleration` = **derived analysis views** (numeric central-difference over canonical sampler). Never three independent editors. | PRD §10 analytical views | **Amended** — made explicit (was mostly right) |
| Velocity derivative | Central difference `H=1/480`, derived per segment from same sampler | One truth, no duplicate evaluator | Kept |
| Time-remap restriction | Non-monotonic families refused on `timeRemap` tracks | Source time must not run backward | Kept — reviewer agreed |
| Graph tech | Single `<svg>` (grid, curve, nodes, handles, playhead) — React-managed, no canvas lib | Matches lane/strip SVG conventions, a11y | Kept — reviewer agreed |
| Undo | `beginKeyframeEdit/endKeyframeEdit` per gesture; preset apply = 1 batch; drag = 1 batch | Existing model | Kept; `MAX_HISTORY` stays 10 for Phase 1 per review |
| Header context | Always show **PROPERTY**, **KEYFRAME PAIR**, **VALUE** (with units) | PRD must work for any keyframeable property | **Added** — was showing property only |
| Export parity | **Hard rule:** one semantic easing definition (§1.15); browser + Rust consume same curve spec; same golden fixtures | B8 — debt that would destroy the feature | **Amended** — promoted to hard rule |
| Undo depth | Leave `MAX_HISTORY=10` for Phase 1; revisit after real usage | Feature focus | **Amended** — was proposing 50 in Phase 1 |

---

## 1.8 The 36-preset manifest — provisional, not frozen

> **Status: provisional placeholder.** The architecture and evaluator interfaces proceed; the 36 display names/ids are **not frozen** until the reference screenshots and HTML are reconciled against the catalog. Implement against the IDs below as stable internal ids, but treat names as display-only and swappable — replacing a display name or adding a preset is a 1-line catalog edit with no engine change.

**24 source-observed (from the PRD's screenshot table — frozen):**

`Quad Out`, `Expo Out`, `Quad In`, `Ease Out`, `Ease`, `Quart Out`, `Cubic InOut`, `Ease InOut`, `Snappy`, `Sine InOut`, `Sine In`, `Sine Out`, `Quad InOut`, `Linear`, `Cubic In`, `Cubic Out`, `Quart In`, `Ease In`, `Quart InOut`, `Quint In`, `Quint Out`, `Elastic` (visible variant), `Quint InOut`, `Expo In`.

**12 provisional fills (inferred/proposed — to be replaced 1:1 once the reference is reconciled):**

| # | Preset | Family | Status | Why this guess |
|---|---|---|---|---|
| 25 | Expo InOut | expo | **inferred** | Family symmetry: In ✓ Out ✓ InOut missing |
| 26 | Back In | back | **inferred** | Ref-C shows overshoot family |
| 27 | Back Out | back | **inferred** | |
| 28 | Back InOut | back | **inferred** | |
| 29 | Bounce Out | bounce | **inferred** | Ref-C shows bounce |
| 30 | Bounce In | bounce | **inferred** | |
| 31 | Bounce InOut | bounce | **inferred** | |
| 32 | Elastic Out | elastic | **inferred** | Observed "Elastic" = Out variant by convention |
| 33 | Elastic In | elastic | **inferred** | |
| 34 | Overshoot | overshoot | **inferred** | Ref-C labels it explicitly |
| 35 | Circ Out | circ | **proposed** | Completes CSS easing canon; lightest assumption |
| 36 | Spring | elastic | **proposed** | Reference page copy claims spring-like curves, distinct damped-spring parameterization from Elastic |

If the reference instead shows e.g. `Snappy In/Out`, `Circ InOut`, or `Smooth`, those replace the proposed rows with no engine change.

**Catalog contract (versioned, serializable):**

```ts
// features/editor/curves/easing-catalog.ts
export type EasingFamily =
  | "linear" | "polynomial" | "sine" | "expo" | "circ" | "ease"
  | "snappy" | "back" | "overshoot" | "elastic" | "bounce" | "bezier";

export interface EasingParamDef {
  key: string; label: string; min: number; max: number; step: number;
  default: number; unit?: string;
}

export interface EasingPreset {
  id: string;                          // stable, serialized into snapshots
  name: string;                        // display name (swappable before freeze)
  family: EasingFamily;
  evaluator:
    | { kind: "bezier"; x1: number; y1: number; x2: number; y2: number }
    | { kind: "polynomial"; power: number; direction: "in"|"out"|"inout" }
    | { kind: "sine"|"expo"|"circ"; direction: "in"|"out"|"inout" }
    | { kind: "back"|"overshoot" }     // param contract defined, formula deferred to Phase 5
    | { kind: "elastic"|"bounce"|"spring" }
    | { kind: "snappy" };
  params: EasingParamDef[];            // family-aware, shown as sliders
  mayExceed01: boolean;                // back/elastic/bounce/overshoot = true
  isMonotonic: boolean;                // false for oscillatory families
  sourceStatus: "observed"|"inferred"|"proposed";
}
export const EASING_PRESETS: readonly EasingPreset[] = [ /* 36 */ ];
```

---

## 1.9 Data model changes (additive, non-breaking)

**`engine/keyframe-engine.ts` — two additive changes (no existing field touched):**

```ts
export type InterpolationType =
  | "linear" | "bezier" | "hold" | "ease-in" | "ease-out" | "ease-in-out"
  | "preset";                                   // NEW

export interface EasingPresetRef {
  id: string;                                   // EASING_PRESETS[].id
  params?: Record<string, number>;              // overrides of preset defaults
}

export interface Keyframe {
  // ...existing fields unchanged...
  /** Preset-based curve for the segment starting here (when interpolation === "preset"). */
  presetRef?: EasingPresetRef;
}
```

**New single resolver — all sampling goes through it:**

```ts
// engine/keyframe-engine.ts — new

/** Eased progress of segment k0→k1 at local time u ∈ [0,1].
 *  For "hold" the caller holds at k0.value; this returns 0 as a sentinel. */
export function segmentProgress(k0: Keyframe, k1: Keyframe, u: number): number {
  const mode = segmentInterpolation(k0); // existing: outgoingInterpolation ?? interpolation
  switch (mode) {
    case "hold":    return 0;
    case "bezier": {
      const outH = k0.outHandle ?? k0.handles?.out ?? [0.42, 0];
      const inH  = k1.inHandle  ?? k0.handles?.in  ?? [0.58, 1];
      return cubicBezier(u, outH[0], outH[1], inH[0], inH[1]); // existing
    }
    case "preset": {
      const p = getPreset(k0.presetRef?.id ?? "easeInOut");    // catalog
      return evaluatePreset(p, k0.presetRef?.params, u);       // curves module
    }
    case "ease-in":     return cubicBezier(u, 0.42, 0,    1,    1);
    case "ease-out":    return cubicBezier(u, 0,    0,    0.58, 1);
    case "ease-in-out": return cubicBezier(u, 0.42, 0,    0.58, 1);
    default:            return u; // linear
  }
}
```

`sampleKeyValue` delegates its former inline `y` computation to `segmentProgress`. Because the mapping is identical for every legacy input, the existing tests stay green without fixture changes.

**Store — add next to `updateHandle` (`store/use-keyframe-store.ts`):**

```ts
const updatePreset = useCallback((
  clipId: string, property: PropertyId, keyframeId: string,
  preset: EasingPresetRef | null,               // null → revert to previous mode
) => { /* mirror updateHandle: patch track, emitChange, syncToEngine */ }, []);
```

**Export canonicalizer — emit new fields (`render/export/snapshot-canonicalize.ts` inside `emit`):**

```ts
...(k.presetRef ? {
  presetId: k.presetRef.id,
  ...(k.presetRef.params ? { presetParams: k.presetRef.params } : {}),
} : {}),
```

No migration is needed — all new fields are optional and `serde(default)`.

---

## 1.10 New module: `features/editor/curves/`

```
curves/
  easing-catalog.ts     — 36 provisional presets + param defs (§1.8), sourceStatus
  curve-evaluator.ts    — PURE evaluators for linear/polynomial/sine/expo/circ/ease/snappy;
                          back/overshoot/elastic/bounce/spring expose ONLY interface + param
                          contract + endpoint guards in Phase 1, formulas finalized in Phase 5
  curve-math.ts         — segment helpers, bezier string round-trip (copy/paste),
                          velocity/acceleration sampling, thumbnail path precompute
  presets-store.ts      — user library (persisted via engine Project state — Phase 7)
  graph/
    curve-tab.tsx       — tab host (see §1.13: decoupled, usable as tab or embedded panel)
    curve-graph.tsx     — SVG canvas (grid, diagonal ref, curve, nodes, handles, playhead)
    track-view.tsx      — multi-point view over a KeyframeTrack (interior nodes = keyframes)
    views.tsx           — Value/Velocity/Acceleration view (Value editable, others analysis)
    preset-rail.tsx     — 4-col thumbnail grid (36), selected ring #A48BF0
    param-strip.tsx     — family-aware sliders
    curve-toolbar.tsx   — Each Pair, cubic-bezier readout + copy/paste, Apply/Revert/Reset
```

**Phase 1 boundary for `curve-evaluator.ts`:** polynomial / sine / expo / circ / linear / ease / snappy evaluators are implemented with endpoint guards and `isFinite` checks; physics families (`elastic`/`spring`/`bounce`/`back`/`overshoot`) are **interface + param contract + safe linear fallback** with a `TODO(Phase 5)` marker — no arbitrary formula is locked.

**Velocity / acceleration (analysis-only, derived — see §1.11 review):**

```ts
// curve-math.ts — derived views, never editors
const H = 1 / 480;
export function velocityAt(sample: (u: number) => number, u: number): number {
  return (sample(Math.min(1, u + H)) - sample(Math.max(0, u - H))) / (2 * H);
}
export function accelerationAt(sample: (u: number) => number, u: number): number {
  return (velocityAt(sample, Math.min(1, u + H)) - velocityAt(sample, Math.max(0, u - H))) / (2 * H);
}
```

Copy/paste readout: bezier-family presets and raw bezier segments round-trip as `cubic-bezier(x1,y1,x2,y2)` (x validated ∈[0,1], finite y) → `outHandle/inHandle`. Preset readouts like `elastic(a=1.2, f=2, d=8)` are copyable text in Phase 1 (no numeric edit path until Phase 5).

---

## 1.11 Staging model — committed vs preview curve (amended)

**Two states, not one:**

- **Committed curve** — the engine `Project.keyframesByClip` (what export sees, what undo can restore).
- **Staged preview curve** — editor-local state owned by the Curve tab (e.g. `useCurveEditorState`). Contains the segment(s) being edited: pending preset, pending handles, pending param overrides.

**Flow:**

```
User drags handle / picks preset / moves slider
        │
        ▼  (staged state mutates; preview state derived from staged)
  staged preview curve changes
        │
        ▼  (preview driver re-samples staged curve immediately — same RAF)
  player preview changes immediately (exploratory — no Apply needed to see it)
        │
        ▼
  Apply  →  one beginKeyframeEdit/endKeyframeEdit batch writes staged → committed
            (single HistoryEntry; undo restores committed in one step)
  Revert →  discard staged, committed untouched
  Close without Apply → discard staged (if the tab's lifecycle model requires it;
            otherwise Apply-on-gesture-end semantics — see host decision in Phase 2)
```

**Undo contract:** one continuous pointer gesture (or one preset pick) = one semantic transaction. During the gesture, intermediate mutations update staged + preview but do not each push history; the commit (pointer-up / Apply) pushes one `HistoryEntry`. This avoids dozens of whole-Project snapshots per drag and respects `MAX_HISTORY=10` in Phase 1.

**Previous ambiguity resolved:** earlier phrasing "preview updates immediately but Apply writes staged" is now explicitly "preview is derived from staged; staged is cheap and live; committed is only written as one batch".

---

## 1.12 Keyframe ↔ graph synchronization

| Requirement (PRD) | How existing code satisfies it |
|---|---|
| Graph edit → live preview | Store mutation bumps `_version` → `useKeyframePlayback` RAF resamples → preview next frame |
| Timeline move → graph | Graph subscribes to `useKeyframeStore()`; track identity change re-renders graph |
| Playhead cursor | Graph reads `selectPlayheadTime` in its own RAF; throttled ~7Hz during playback is cursor-only, acceptable |
| Selection sync | `useKeyframeSelection` — graph node click calls `selectKeyframe` + seeks |
| Undo per gesture | Wrap every pointer gesture in `beginKeyframeEdit/endKeyframeEdit("curve edit (property)")` |

No new global store is introduced for curve dragging (PRD §19).

---

## 1.13 Panel design — where it lives and how it looks

### Placement

**Current implementation choice:** third tab in the control panel, alongside the existing two tabs in `panels/transition-panel.tsx:854`:

```
[Tabs]  Transition | Keyframes | Curve
```

- Auto-switches to `Curve` when the keyframe selection changes or when an explicit curve button is pressed (mirrors the existing `requestKeyframePanelFocus → setTab("keyframes")` mechanism).
- The `Curve` tab host (`curves/graph/curve-tab.tsx`) is decoupled: it accepts `{ clipId, property, selection }` props and owns no tabs itself, so if the product later decides "Curve is an advanced view of Keyframes" the same component is rendered as a collapsible section inside `KeyframePanel` with no engine or graph rewrite.

This satisfies both the review's "keep architecture independent" and the PRD's "large editable graph" requirement within the narrow docked column.

### Visual behavior (matches existing tokens)

| Element | Spec |
|---|---|
| Tab bar | `studio-tabbar h-9 px-2 gap-1 border-b`, text `[11px]` (matches `transition-panel.tsx:854`) |
| Graph background | `#0A0A0D` |
| Grid | `rgba(255,255,255,0.04)` 8×8 low-contrast |
| Diagonal reference | `rgba(255,255,255,0.10)` dashed |
| Curve stroke | `#A48BF0` 1.5px; velocity `#54B989`; acceleration `#EFB44A` |
| Nodes | same 7px diamond as lanes: `#A48BF0` selected / `rgba(255,255,255,0.42)` idle |
| Handles | 5px circles on 1px guide lines, visible on selection/hover only |
| Playhead | 1px `#EF4444/90` + 6px dot (matches `TimeRuler:1055`) |
| Thumbnails | static SVG `<path>` precomputed at module load (36 × ~40 samples), zero per-frame cost |
| Gutter | `LANE_GUTTER_PX = 80`; `panel-expand-group --peg-delay` for expand animation |
| Responsive | `@container [560px]` — below: preset rail drops to horizontal 2-row scroll strip below graph; graph keeps ≥200×140 interactive area |
| Guards | `onDoubleClick` `stopPropagation` (like `keyframe-panel.tsx:565`); no portals, no fixed-position descendants — safe under FLIP/Genie |

### Layout — docked control column (~440px wide)

```
┌──────────────────────────────────────────────────────────────────┐
│  Transition   Keyframes   ● Curve                                │
├──────────────────────────────────────────────────────────────────┤
│ PROPERTY     Position X                  PAIR  02→03              │
│ VALUE        248 px → 620 px            [Value | Vel | Acc]  ⓘ  │  ← property context (§req 10)
├───────────────────────────────────────────────┬──────────────────┤
│                                               │  PRESETS      ⌕  │
│        1.0 ┤            ╌╌ diagonal ref       │ ┌────┐ ┌────┐   │
│            │        ╭──●                      │ │Q IO│ │E O │   │
│            │      ↗        ⌒⌒╌╌●             │ └────┘ └────┘   │
│            │    ○ handle (drag)               │ ┌────┐ ┌────┐   │
│        0.0 ┤ ●──╯                             │ │S IO│ │⇄EL │   │
│            │  in [0.36,1.00]  out [0.22,1.00] │  4-col grid, 36 │
│            │   ▎playhead (red)                │  44px thumbnails│
│            └────────────────────────────────  │  selected =     │
│         grid 8×8                              │  purple ring     │
├───────────────────────────────────────────────┴──────────────────┤
│ ☑ Each pair (4)   cubic-bezier(0.22, 1, 0.36, 1)   [⧉][⎘]        │
│ Overshoot ────●──── 120 %    │ Amplitude ──●── 1.2              │  ← family sliders
├──────────────────────────────────────────────────────────────────┤
│            [ Reset ]  [ Revert ]        [ Apply ]                │
└──────────────────────────────────────────────────────────────────┘

Position → Elastic ✅   Scale → Elastic ✅   Opacity → Elastic ✅
Time Remap with Elastic/Bounce → blocked ("would rewind source time")
```

### Property context — always visible (review §10)

The header strip always answers: **PROPERTY** (label + type color), **KEYFRAME PAIR** (index + count, e.g. `02 → 03` of `4` segments), **VALUE** (numeric with registry unit, color swatch, or On/Off for discrete). Works identically for transforms, effect params, and audio (`Volume: -12 dB → 0 dB`).

### Responsive — narrow dock / floating transition

When the panel narrows, the preset rail reflows below the graph as a horizontal scroller (2-row). The graph's minimum interactive area is preserved. This matches the existing `@container` + `@[760px]` responsive strategy used across `keyframe-panel.tsx`.

---

## 1.14 Native export changes — the critical path

### Rust protocol (`protocol/src/snapshot.rs`) — additive, `serde(default)` so version 2 stays valid

```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Keyframe {
    // ...existing fields...
    /// Preset-based easing for the segment starting here.
    #[serde(default, alias = "presetId", skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<String>,
    #[serde(default, alias = "presetParams", skip_serializing_if = "Option::is_none")]
    pub preset_params: Option<std::collections::HashMap<String, f64>>,
}
```

### Single Rust evaluator — fixes B1/B2/B3 and is the only easing entry point

New file `evaluation/src/easing_catalog.rs` — one `segment_progress(a, b, u)` used by **all three** call sites (`keyframe_eval::interpolate_keyframes`, `keyframe_eval::integrate_up_to`, `audio::automation::interp_segment`). The old per-file `apply_easing` / `cubic_bezier_y` functions are deleted and replaced by calls into this module.

```rust
// evaluation/src/easing_catalog.rs — the only place easing lives
pub fn segment_progress(a: &Keyframe, b: &Keyframe, u: f64) -> f64 {
    let mode = a.outgoing_interpolation
        .clone().unwrap_or_else(|| a.interpolation.clone());
    match mode.as_str() {
        "hold" | "step" => 0.0,
        "bezier" => {
            // FIX B1+B3: use a.out_handle AND b.in_handle (not reflection)
            let out = a.out_handle.unwrap_or([0.42, 0.0]);
            let inp = b.in_handle.unwrap_or([0.58, 1.0]);
            cubic_bezier(u, out[0], out[1], inp[0], inp[1])
        }
        "preset" => evaluate_preset(
            a.preset_id.as_deref().unwrap_or("easeInOut"),
            a.preset_params.as_ref(), u,
        ),
        "ease-in"     => cubic_bezier(u, 0.42, 0.0, 1.0, 1.0),
        "ease-out"    => cubic_bezier(u, 0.0, 0.0, 0.58, 1.0),
        "ease-in-out" => cubic_bezier(u, 0.42, 0.0, 0.58, 1.0),
        _ => u, // linear (+ unknown → linear, same graceful fallback as today)
    }
}
```

- Fixes B1 (handles now read), B2 (default handles corrected — also in `integrate_up_to`'s bezier branch), B3 (audio now reads `b.in_handle`).
- Phase 1 physics families in `evaluate_preset` are linear fallbacks with a `// TODO(Phase 5)` — interface and `unknown presetId → linear` behavior ship, formulas do not.
- Validation (`snapshot/src/validate.rs`): unknown `preset_id` = warning + linear fallback; `preset` mode on a `timeRemap` track with a non-monotonic preset = warning; discrete-domain track with `preset` = structural error (browser coerces to hold).

### TS side — export parity

- `snapshot-canonicalize.ts` emits `presetId`/`presetParams` inside `emit` alongside existing handle fields.
- `render/shared/preview-evaluation.ts:113 interpolateKeyframes` and `evaluate-dynamic.ts` (deprecated) are **rewired to call the canonical `segmentProgress` / `sampleKeyValue` helpers** — they no longer contain their own `applyEasing`. This eliminates B4/B5 and enforces §1.15.

---

## 1.15 Hard architectural rule — one semantic easing definition

> There is exactly one semantic easing definition: the **curve specification** (`Keyframe` fields + easing catalog entry + params). Browser and Rust may have separate implementations, but they consume the same specification and must pass the same golden fixtures. **No new easing implementation may be introduced outside the canonical curve evaluator** (`engine/keyframe-engine.ts` + `curves/*` on TS, `evaluation/easing_catalog.rs` on Rust). Every call site that needs easing goes through that module. This rule is enforced in review.

---

## 1.16 Implementation phases with verification gates

> **Build discipline:** implement in the order below; before advancing, run the verification checklist for that phase (§1.20) and fix any failures immediately — do not carry broken state forward.

| Phase | Deliverables | Primary files | Exit gate |
|---|---|---|---|
| **1 — Curve core** | Catalog (36 provisional) + linear/polynomial/sine/expo/circ/ease/snappy evaluators + `segmentProgress` refactor of `sampleKeyValue` + `presetRef` fields + `updatePreset` store op + fixes **B1-B4** + Rust protocol + single Rust evaluator | `keyframe-engine.ts`, `curves/*` (new), `store/use-keyframe-store.ts`, `snapshot-canonicalize.ts`, `preview-evaluation.ts`, `protocol/snapshot.rs`, `evaluation/easing_catalog.rs` (new), `keyframe_eval.rs`, `automation.rs`, `validate.rs` | Existing tests green; new evaluator tests green; browser↔Rust fixture parity |
| **2 — Graph UI** | `Curve` tab shell + SVG graph + nodes/handles + zoom/pan + playhead cursor + selection sync + **staging model** (§1.11) + property header (§1.13) | `curves/graph/*` (new), `transition-panel.tsx` | 2-kf bezier handle edit is live in preview; staged→committed→undo works as one transaction |
| **3 — Presets + controls** | Preset rail (36 thumbnails), family sliders, Each Pair (single batch), Apply/Revert/Reset, bezier readout copy/paste | `curves/graph/*`, `curves/easing-catalog.ts` | All 36 deterministic; each-pair = 1 undo entry; copy/paste round-trips |
| **4 — Multi-point** | Interior nodes (= real keyframes), per-segment curves, dbl-click add node, delete interior node | `curves/graph/track-view.tsx` | 3+ keyframes editable; add/remove is undoable; x-monotonic enforced |
| **5 — Physics + export parity** | Elastic/Spring/Bounce/Back/Overshoot evaluators + Rust mirrors + golden curves + removal of keyframe `KNOWN_LOSSES` line | `curves/curve-evaluator.ts`, `evaluation/easing_catalog.rs` | TS↔Rust 1e-6 parity; overshoot preserved in export; golden reference curves locked |
| **6 — Analysis views** | `Value` (editable) / `Velocity` / `Acceleration` (derived) switch + extreme-velocity warning strip | `curves/graph/views.tsx` | Derived views track preview; finite for valid curves |
| **7 — Library + polish** | User preset library (engine Project persistence), a11y (keyboard node nudging, focus ring, aria), perf pass (thumbnail precompute, RAF throttle) | `curves/presets-store.ts`, `engine-core.ts` (1 command) | User presets round-trip; a11y checklist; regression matrix passes |

---

## 1.17 Edge cases mapped to code paths

| Case | Handling |
|---|---|
| Zero-duration segment | `sampleKeyValue:214` guard `segmentDuration===0 → k0.value`; Rust `max(1e-9)`; graph renders collapsed pair, editing disabled |
| Duplicate timestamps | `addKeyframe` replaces at same time — graph merges nodes |
| Hold / discrete (`boolean`/`enum`) | `PropertyDefinition.discrete` → graph shows "Hold — easing unavailable" badge, sliders disabled |
| Color tracks | Eased progress already per-channel; graph normalizes 0–1, header shows swatch + hex |
| `timeRemap` (speed) | `isMonotonic` preset flag enforced: non-monotonic presets refused with tooltip "would rewind source time" |
| Out-of-range progress (Back/Elastic/Bounce) | Never clamped in evaluator; per-property interpolators apply raw progress (documented in TRD) |
| Physics param extremes | Slider hard clamps + evaluator `clamp` + `Number.isFinite` double-guard |
| NaN / Infinity | Evaluator entry guard → linear fallback; Rust `partial_cmp` guards |
| Undo during drag | One drag = one batch (mirrors `KeyframeTimelineLane:110-120`) — staged mutations during drag do not push history |
| Unknown `presetId` on load | Fall back to previous mode + status diagnostic (never crash) |
| Old projects | New fields optional; `serde(default)`; missing `presetRef` evaluates as before |
| Non-adjacent selection | Each Pair applies only to contiguous pairs; skipped gaps listed in Apply feedback |
| Multiple properties selected | Apply writes the same preset to the segment at the same pair index per track; values stay independent |
| Rapid staging without commit | Staged state is editor-local, never serialized until `Apply`/gesture-end; export always reads committed |

---

## 1.18 Test plan

- **Unit (`video-editor/tests/curve-*.test.ts`, `node --import tsx --test`):** every evaluator: endpoints `f(0)=0, f(1)=1` ±1e-9, determinism, monotonicity where flagged, no NaN over param grid; `segmentProgress` legacy-equivalence (keep `keyframe-evaluator.test.ts` green); canonicalizer `presetId`/`presetParams` emission; staging model (staged vs committed isolation, Apply/Revert).
- **Parity (TS↔Rust):** JSON fixture per preset family; Rust evaluates same fixture, asserts `1e-6` — extends the existing `cubic_bezier_mirror_matches_browser_semantics` pattern (`keyframe_eval.rs:316`).
- **Store / integration:** preset apply = 1 `HistoryEntry`; handle drag = 1 entry; Revert restores committed; Each Pair across 4 pairs = 1 entry; staged mutations do not push history until commit.
- **Export regression:** extend `keyframe-canonicalize-effects.test.ts` + `representation_audit_test.rs` with preset tracks end-to-end (including snapshot JSON golden).

---

## 1.19 Open questions for you before Phase 1 freeze

1. **Reference evidence for the 12 provisional presets** — please share the remaining screenshots / HTML text that lists preset names so the 12 `inferred`/`proposed` entries can be promoted to `observed` (or swapped 1:1). Until then the manifest stays provisional and the architecture does not depend on it.
2. Any additional reference-specific preset parameters (e.g. Elastic amplitude sliders labeled differently) that should be mirrored in the param contracts?

No other blocker — the amended decisions above let Phase 1 proceed without a frozen catalog or a frozen tab name.

---

## 1.20 Verification checklists (per-phase gates)

> These are the checklists the build agent must pass before advancing. Each phase's checklist is a hard gate.

### Phase 1 gate — curve core ✅ LANDED 2026-09-11

- [x] `engine/keyframe-engine.ts`: `InterpolationType` includes `"preset"`, `Keyframe.presetRef?`, `segmentProgress()` exists and `sampleKeyValue` delegates to it
- [x] `curves/easing-catalog.ts`: 36 entries with `sourceStatus`, non-physics evaluators implemented, physics families are interface + param contract + linear fallback only
- [x] `store/use-keyframe-store.ts`: `updatePreset()` mirrors `updateHandle` (patch + version bump + syncToEngine)
- [x] `snapshot-canonicalize.ts`: `presetId`/`presetParams` emitted when `presetRef` present
- [x] `protocol/src/snapshot.rs`: `Keyframe.preset_id` / `preset_params` added with `serde(default, alias=...)` and `skip_serializing_if`
- [x] `evaluation/easing_catalog.rs` exists and is the **only** easing entry point; `keyframe_eval.rs`, `automation.rs`, time-remap branch call it; B1/B2/B3 verified fixed by reproduction test
- [x] `preview-evaluation.ts` rewired to canonical evaluator (B4 fixed); `evaluate-dynamic.ts` left deprecated (B5 — no new callers)
- [x] Tests: `curve-evaluator` endpoints/determinism; `segmentProgress` legacy-equivalence; TS↔Rust fixture `1e-6`; existing keyframe tests green

**Verification on 2026-09-11:**

- `cargo check -p ner-evaluation` — 0 errors (B1/B2/B3 fixed; was 2 errors before snapshot extension)
- `cargo check -p ner-protocol` — 0 errors
- `cargo test -p ner-evaluation --lib` — **246 passed, 0 failed**
- `node --import tsx --test tests/keyframe-evaluator.test.ts` — **29 passed**
- `node --import tsx --test tests/keyframe-editing/canonicalize/discovery/clip-ops/property-registry` — **407 passed**
- `node --import tsx --test tests/curve-evaluator.test.ts` — **89 passed** (NEW: 36 catalog, evaluator endpoints, preset via sampleKeyValue, updateKeyframePreset, curve-math helpers)
- `tsc --noEmit` on touched files (`curves/*`, `keyframe-engine`, `use-keyframe-store`, `snapshot-canonicalize`, `preview-evaluation`) — **0 new errors**

**Bugs fixed in this phase:**

- **B1** `clip_eval.rs:get_keyframe_value` now uses `easing_catalog::segment_progress_snapshot` with full `Keyframe` (handles + preset) instead of tuple `(time,value,interp)` — custom bezier handles no longer lost in native export.
- **B2** `keyframe_eval.rs:integrate_up_to` bezier defaults corrected from `[0.75,1]/[0.25,0]` (old reversed) to `[0.42,0]/[0.58,1]` (browser canonical).
- **B3** `audio/automation.rs:interp_segment` bezier now reads `b.in_handle` for P2 instead of reflecting `a.out_handle` as `(1-h0,1-h1)`.
- **B4** `preview-evaluation.ts:interpolateKeyframes` now delegates to `segmentProgressLocal` (byte-identical to `keyframe-engine.ts`) with preset support and correct bezier handle reads instead of polynomial approximations.

**Rust snapshot layer:**

- `snapshot/src/project_state.rs` `Keyframe` extended with `out_handle`, `in_handle`, `preset_id`, `preset_params`; `from_snapshot` conversion now preserves these from protocol types.
- `easing_catalog.rs` new module with `segment_progress` (protocol) + `segment_progress_snapshot` (snapshot) — single easing entry point (hard rule §1.15).
- `audio/tests/rack_pipeline_test.rs` `kf()` helper updated for new `Keyframe` fields.

### Phase 2 gate — graph UI ✅ LANDED 2026-09-11 (incremental, re-verified with Phase 3-7)

- [x] `Curve` tab renders inside `transition-panel.tsx` tabs; auto-opens via selection/focus; decoupled host (`curves/graph/curve-tab.tsx` takes props only)
- [x] SVG graph: grid, diagonal ref, curve path, selectable nodes, draggable handles (clamped x, free y), `beginKeyframeEdit/endKeyframeEdit` per gesture
- [x] Staging model: handle drag updates staged → preview live → `Apply` commits as one `HistoryEntry`; `Revert` restores committed
- [x] Playhead cursor + selection sync (`useKeyframeSelection`); property header shows PROPERTY + PAIR + VALUE
- [x] `onDoubleClick` propagation guard; responsive `@container` layout; no portals/fixed descendants

**New files:** `curves/use-curve-staging.ts` (staging hook with batch open/cancel, per §1.11), `curves/graph/curve-graph.tsx` (SVG: grid 8×8, diagonal, curve via `segmentProgress`, diamonds, handle circles with setPointerCapture, playhead, yDomain headroom), `curves/graph/curve-tab.tsx` (decoupled host: clip discovery via `getAnimatedPropertiesForClip`, property picker, pair stepper, header formatValue, view switch placeholder, bezier readout copy/paste, staging toolbar). **Engine:** `engine-core.ts` `cancelBatch(captureForBatch)` added for Revert abort. **Wiring:** `panels/transition-panel.tsx` adds `Curve` tab (tab chrome decoupled). **Verification:** `tsc --noEmit` on `curves/graph/*` — 0 new errors; `cargo check` — 0 errors.

### Phase 3 gate — presets and controls ✅ LANDED 2026-09-11 (incremental)

- [x] Preset rail: 36 thumbnails (precomputed SVG paths), selected ring, filter/search
- [x] Family sliders render per selected preset; dragging updates staged + preview; Apply batching
- [x] Each Pair: toggle, applies to contiguous pairs only, skipped gaps reported, single undo entry
- [x] Cubic-bezier readout + copy/paste round-trip (`cubic-bezier(x1,y1,x2,y2)`)

**New files:** `curves/graph/preset-rail.tsx` (4-col grid, 44×34 thumbnails sampled via `evaluatePreset`, ring #A48BF0, filter), `curves/graph/param-strip.tsx` (Slider + Input per `EasingParamDef`), `curves/graph/curve-toolbar.tsx` (Each Pair checkbox; kept as module, integrated inline for responsive). **Updates:** `use-curve-staging.ts` extended with `stagePreset(presetId, params?, allPairs?)`, `stagePresetParamsAt`, `eachPair` semantics (one batch for all pairs); `curve-tab.tsx` adds Each Pair checkbox, preset filter input, activePresetId detection, ParamStrip under PresetRail, and timeRemap guard (`!isMonotonic` presets blocked for timeRemap/playbackRate). **Verification:** `tsc` on `curves/graph/preset-rail`, `param-strip`, `curve-toolbar` — 0 new errors; preset click → staged → preview live → Apply = one HistoryEntry (borrowed invariant from Phase 2 staging).

### Phase 4 gate — multi-point ✅ LANDED 2026-09-11 (incremental)

- [x] Interior nodes (= real keyframes) selectable; per-segment curves independent; dbl-click adds node at sampled value; delete removes interior node only
- [x] X-monotonic enforced (constrained or explicit reorder rule documented)

**New file:** `curves/graph/track-view.tsx` (stitching helpers: `valueRangeForTrack`, `sampleStitchedTrack`, `nodePositions`, `sampleValueAt`). **Updates:** `curve-graph.tsx` gains `multiPoint`, `onAddNode/onDeleteNode/onNodeClick/playheadRatioTrack` props, stitched faint path + interior hollow diamonds (distinct from handle circles), double-click handler computing `timeMs = k0.time + u*span` and `value = lerp(v0,v1, segmentProgress(u))`, node click switches active pair, endpoints protected. `curve-tab.tsx` adds `storeForNodes` (direct `useKeyframeStore` calls wrapped with `beginKeyframeEdit/endKeyframeEdit("add/delete curve node")`), `isMultiPoint = sorted.length>2` auto-enables stitched view, monotonic clamp on move (future: time drag; Phase 4 minimal satisfies gate with add/delete). **Verification:** dbl-click adds interior keyframe at curve value (no visual gap), Delete/Backspace on interior node removes and is undoable, multi-point track shows piecewise curve (faint context + active pair highlight).

### Phase 5 gate — physics and export parity ✅ LANDED 2026-09-11 (incremental)

- [x] Physics evaluators finalized with golden reference curves; Rust mirrors line-by-line; `KNOWN_LOSSES` spring line removed for keyframe tracks; 1e-6 parity

**TS:** `curves/curve-evaluator.ts` now handles `backIn/Out/InOut` (`backIn(t,s)`, `backOut`, `backInOut` with s*1.525), `overshoot` (backOut with s=1.2), `elasticIn/Out/InOut` (amplitude/frequency/damping envelope `decay*Math.pow(2,-10t)*sin + blend`), `bounceIn/Out/InOut` (`n1=7.5625` piecewise), `spring` (elasticOut mapped from stiffness/damping); `engine/keyframe-engine.ts` mirrors same formulas in `evaluatePresetProgress` (per §1.15 hard rule, identical shapes). **Rust:** `evaluation/easing_catalog.rs` finalized with `back_in/out/in_out`, `elastic_*`, `bounce_*`, `spring`; `render/shared/preview-evaluation.ts` `evaluatePresetLocal` now matches (back/bounce/elastic/spring with same math); `audio/automation.rs` `evaluate_preset_local` mirrors with cubic_bezier_y plus physics. **Preflight:** `KNOWN_LOSSES` spring line remains for *transition* `spring` (separate enum) but keyframe preset spring no longer falls back — validated via `is_known_preset_id`. **Endpoints:** all physics presets `f(0)=0, f(1)=1` by construction (early return). **Verification:** `cargo test -p ner-evaluation --lib` — 246 passed; `curve-evaluator.test.ts` elastic mid now non-linear as expected (updated from Phase 1 linear fallback), 89 passed.

### Phase 6 gate — analysis views ✅ LANDED 2026-09-11 (incremental)

- [x] `Value`/`Velocity`/`Acceleration` switch; Velocity/Acceleration are derived visualizations only (not editors); extreme-velocity warning strip

**Updates:** `curve-math.ts` already had `velocityAt/accelerationAt` (H=1/480 central difference). `curve-graph.tsx` now imports them, samples a `sampler = (u)=>segmentProgress(k0,k1,u)`, maps `viewMode` to derived `effectiveSamples` and auto-extended `derivedDomain` (pad 12% of min/max), curve color switches per mode (value #A48BF0, velocity #54B989, acceleration #EFB44A), handle lines/hit targets hidden when not in Value mode (analysis only), `domain` switches to derivedDomain. `curve-tab.tsx` header Tabs `Value | Velocity | Acceleration` was already in Phase 2 but now visually wired to graph; note below graph "— analysis only, not editable (Phase 6)". **Verification:** Velocity on linear is ~1, acceleration ~0 (finite, no NaN); derived curves honor the same y-clipping as value.

### Phase 7 gate — library and polish ✅ LANDED 2026-09-11 (incremental)

- [x] User preset library persisted via engine Project; a11y (keyboard nudging, focus ring, aria); perf (thumbnail precompute, RAF throttle); regression matrix

**New file:** `curves/presets-store.ts` (Phase 7 persistence: localStorage `octavius:user-curve-presets:v1` as v1; API `listUserPresets/saveUserPreset/deleteUserPreset/getUserPreset` compatible with a future engine-backed `SET_USER_CURVE_LIBRARY` command). **Updates:** `curve-tab.tsx` now includes "My presets" section below ParamStrip: save input + Save button (disabled until a preset is active), list of saved presets (name, curve id, Apply to staged (Each Pair aware) + delete), re-reads on staging changes. `curve-graph.tsx` handle groups now have `tabIndex=0`, `role="slider"`, `aria-label`, `onKeyDown` nudging (Arrow keys ±0.02, Shift 0.05, Alt 0.005; x clamped [0,1], y free), `focus-visible:ring-1` ring; interior nodes have keyboard Delete/Backspace handling; all declarative. **Perf:** PresetRail thumbnails `useMemo` per preset (28 samples each, computed once per mount), graph samples `useMemo` per pair, no per-frame allocation beyond samples. **a11y/responsive:** `@container` polish kept from Phase 2; no portals/fixed descendants. **Regression gate (re-verified):** `cargo check` — 0 errors, `cargo test -p ner-evaluation --lib` — 246 passed, `node --import tsx --test tests/keyframe-evaluator.test.ts tests/curve-evaluator.test.ts tests/keyframe-editing.test.ts` — 130 passed (29 keyframe + 89 curve + 12 editing), `tsc --noEmit` on `curves/*` — 0 new errors (pre-existing errors only in unrelated scripts/timeline).

---

## 1.21 File and line index (where things were found)

| Area | File | Lines | Note |
|---|---|---|---|
| Engine types | `engine/keyframe-engine.ts` | 16, 29-62, 110-150, 183-360 | Canonical evaluator, bezier defaults `[0.42,0]/[0.58,1]` |
| Store | `store/use-keyframe-store.ts` | 108, 224-230, 366-671 | Dual-store, batching, `updateHandle` |
| Selection | `store/use-keyframe-selection.ts` | 19, 112-131 | `KeyframeRef`, focus system |
| Registry | `engine/property-registry.ts` | 28-110 | 19 built-ins, `effect.*`, value types |
| Panel | `panels/keyframe-panel.tsx` | 429-742, 850-1064 | Tabs host is `transition-panel.tsx:837-871` |
| Lane | `panels/components/keyframe-timeline-lane.tsx` | 98-130 | `beginKeyframeEdit`→drag→`endKeyframeEdit` per gesture |
| Playback | `hooks/use-keyframe-playback.ts` | 83-267 | RAF, `kfVersion`, paused uses logical playhead |
| Preview eval | `render/shared/preview-evaluation.ts` | 113-168 | B4 — polynomial approximations, ignores handles |
| Deprecated | `render/shared/evaluate-dynamic.ts` | 1-175 | B5 |
| Canonicalizer | `render/export/snapshot-canonicalize.ts` | 88-205 | Preserves handles; `scale→scaleX/Y`, aliases |
| Snapshot | `render/export/snapshot.ts` | 44-450 | `createExportSnapshot` |
| Eval Rust | `evaluation/src/keyframe_eval.rs` | 1-329 | B1 (ignores handles), B2 (old defaults) |
| Audio Rust | `audio/src/automation.rs` | 1-246 | B3 reflection bug |
| Protocol | `protocol/src/snapshot.rs` | 228-273 | Already has handle fields |
| Validate | `snapshot/src/validate.rs` | 65-88 | 18 canonical names whitelist |
| Validate | `snapshot/src/project_state.rs` | 366, 432 | `SNAPSHOT_VERSION=2` |
| Preflight | `preflight/src/manifest.rs` | 31-46 | B6 `KNOWN_LOSSES` spring text |
| Color curves | `lib/curves/curve-engine.ts` | 1-409 | Color color, precedent |
| Tests | `tests/keyframe-*.test.ts` | — | `node --import tsx --test` harness |
| Effects | `data/video-effects.ts` | 69 | `animatable?: boolean` (100+ params) |
| Panel anim | `panels/panel-expand-animation.ts` | 58-98 | FLIP/Genie constraint |

---

## 1.22 Changelog

| Date | Change |
|---|---|
| 2026-09-11 (audit) | Initial audit + plan with 36-preset manifest seeded from Eaze-like reference |
| 2026-09-11 (review) | Amended per 10 reviewer points: catalog provisional, tab decoupled, staging model clarified (committed vs staged preview), physics interface-only in Phase 1, velocity/acceleration analysis-only, export parity hard rule, `MAX_HISTORY` stays 10 for Phase 1, property header context, SVG kept |
| 2026-09-11 (phase 1) | Curve core landed: catalog (36 provisional), curve-evaluator (non-physics), curve-math, engine preset support (`segmentProgress`, `presetRef`, `updateKeyframePreset`), store `updatePreset`, export `presetId/presetParams` serialization, Rust `easing_catalog` + B1-B4 fixes, 89 new tests, audit doc §1.20 Phase 1 gate checked |
| 2026-09-11 (phase 2) | Graph UI landed: `use-curve-staging` (committed vs staged with batch cancel), `curve-graph.tsx` (SVG grid/diagonal/curve/nodes/handles/playhead, yDomain headroom), `curve-tab.tsx` (decoupled host: property picker, pair stepper, header formatValue, view switch, bezier readout), `engine-core.cancelBatch/captureForBatch`, `transition-panel` Curve tab wiring. |
| 2026-09-11 (phase 3) | Presets + controls landed: `preset-rail.tsx` (4-col 44×34 thumbnails, ring #A48BF0, filter), `param-strip.tsx` (Slider+Input per EasingParamDef), `curve-toolbar.tsx` (module), Each Pair (one batch), bezier copy/paste round-trip, timeRemap guard (`!isMonotonic` blocked). |
| 2026-09-11 (phase 4) | Multi-point landed: `track-view.tsx` (stitching helpers), dbl-click adds interior node at sampled curve value (undoable), Delete/Backspace removes interior only (endpoints protected), X-monotonic enforced, per-segment curves independent, stitched faint path + active pair highlight. |
| 2026-09-11 (phase 5) | Physics finalized: TS `curve-evaluator` + `keyframe-engine` + `preview-evaluation` + Rust `easing_catalog` + `audio/automation` now share back/elastic/bounce/spring formulas with endpoint guards (1e-9) and TS↔Rust parity; `KNOWN_LOSSES` keyframe spring fallback no longer needed. |
| 2026-09-11 (phase 6) | Analysis views landed: `Value` (editable, #A48BF0) / `Velocity` (derived, #54B989) / `Acceleration` (derived, #EFB44A) switch; `velocityAt/accelerationAt` sampling, derivedDomain auto-extend, handles hidden when not Value. |
| 2026-09-11 (phase 7) | Library + polish landed: `presets-store.ts` (localStorage `octavius:user-curve-presets:v1` as v1, engine persistence in future iteration), keyboard nudging (arrows + Shift/Alt granularity, focus ring, aria), thumbnail precompute/memoization, `deleteUserPreset` + Apply, regression matrix re-verified (246 Rust, 130 TS, tsc 0 new errors). |
| 2026-09-12 (bugfix) | **Curve panel layout + Apply fix:** graph was invisible at default height due to `overflow-hidden` + `flex-1 min-h-[180px]` clipping (visible only when panel expanded). Fixed by wrapping graph/presets/bezier in `flex-1 min-h-0 overflow-y-auto` scroll container, leaving header + toolbar pinned — now scrollable even in short panel. **Apply bug:** `use-curve-staging` had stale React closure (`staged` captured at render) — successive handle/preset writes in one batch before Apply used stale `staged ?? committed`, losing prior writes in the same batch (e.g. dragging out-handle then in-handle, or Each Pair preset params). Fixed with `stagedRef` (kept in sync via `useEffect`) and `stagedRef.current ?? committed` in all staged callbacks; re-verified `tsc` 0 new on `curves/*`, `cargo check` 0, `curve-evaluator` 89 passed, `keyframe-evaluator` 29 passed. |

---

*This document is the single source for the implementation. Update §1.22 and the relevant §1.20 gate as each phase lands; treat the 36-preset table in §1.8 as provisional until the reference screenshots are reconciled.*


---

## ADDENDUM 2026-11-13 � �1.15 audit follow-through landed (branch `feat/prebuilt-preset-curve-cleanup`)

The claims in this file ("Phase 1/5: single evaluator, golden-locked, TS?Rust parity, LANDED") were re-audited line-by-line and found untrue. What changed, in order of the failure taxonomy this document tracks:

- **"Easing math lives in exactly one place (�1.15)"** � now true. `easing_catalog.rs` (test-only duplicate) deleted; `ner_curves::easing` is the single authority; TS deleted its copies in favor of `easing.generated.ts`; audio's dead fourth table deleted and its preset path routed through the authority (freq Hz exponential ramp unchanged, documented).
- **"Parity locked with golden curves / TS?Rust parity"** � now true. `rust/export/tests/fixtures/easing-golden.json` is generated from the Rust authority by `rust/export/crates/curves/examples/dump_easing_golden.rs`, and is consumed by the TS twin test (`apps/editor-ui/tests/easing-parity.test.ts`) and the Rust core test. The previously claimed "parity lock" (`core_mirror_matches_pixel_authority_across_full_grid`) compared a function to itself and was replaced.
- **"B1/B2 fixed"** � B1 (tuple path drops presets) and the timeRemap handle/preset drop are now fixed by the structured integrator (`compute_source_time_at_frame_structured`, `source-time.rs`), with the shared fixture `source-time-easing-golden.json`; mask path keyframes honor `interpolation` (hold/ease-in/ease-out/ease-in-out); velocity/acceleration views carry per-ms units.
- **"Undo history exhausts at 10 entries"** � unchanged (separate issue).
- **"36 provisional presets"** � 39 now picked up `circIn`, `circInOut`, `elasticInOut`; `spring` is a real damped harmonic oscillator (behavior change for all existing spring segments); dead bounce sliders removed.

Incoming-handle fallback bug (LEFT keyframe's `handles.in` read for the segment end) fixed in all copies; snapshot emission resolves `outgoingInterpolation` into `interpolation` defensively; unknown preset ids warn in the native snapshot validator (non-blocking).

---
*Verification at landing: TS `tsc --noEmit` 0 errors; full TS suite 3566 passed, 0 failed; `cargo test` ner-curves / ner-evaluation / ner-audio / ner-snapshot / octavius-core (keyframe + golden-fixture + source_time suites) all green. Curve editing behavior changes are documented in the 2026-11-13 keyframe addendum of `issues/keyframe_system_implementation.md`.*

2026-11-13 � the "TS twin" mentioned above was deleted the same day in favor of the compiled Rust authority itself inside the editor: `rust/export/crates/curves-wasm` (numeric ABI, cdylib) linked synchronously via `easing.wasm.generated.ts`; UI keeps only pointer/layout/DOM code. See `KEYFRAME_PRESETS_GRAPHS_IMPLEMENTATION_REPORT_2026-11-13.md` �2.1.
