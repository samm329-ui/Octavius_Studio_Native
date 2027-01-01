# Octavius Studio Native
## Engineering Blueprint — Effect Controls, Subtitle and Text

**Mode:** Investigation and implementation planning only  
**Repository:** `D:\Octavius_Studio_Native`  
**Inspected HEAD:** `f26309319`  
**Implementation status:** Planning specification revised after focused source review. Engine and UI changes remain unimplemented.

**Review scope:** Sections 4.9, 5.11, 6.9, 8.10–8.11, 11.7, 14.5 and 15.6 incorporate the seven review findings. These sections clarify the earlier proposals and take precedence where a proposed behavior was previously described as established.

---

# 1. Executive architecture assessment

The current implementation already has a substantial native editing engine.

The remaining work is concentrated around **domain ownership, validation, planning and evaluation contracts**.

| Subsystem | Existing native capability | Remaining work |
|---|---|---|
| Effect Controls | Effect storage, mutations, animation evaluation, rendering, audio processing | Canonical parameter schemas, validation, adjustment ownership, atomic stack operations |
| Subtitles | Caption creation primitives, regrouping, keyframe partitioning, transition retargeting, transcription | Native import planning, authoritative timing policy, font-based grouping, richer validation |
| Text | Text clip creation, typography evaluation, font resolution, glyph shaping and rendering | Verify complete style coverage, deterministic font identity, native layout queries and mutation validation |
| Shared infrastructure | Revision fences, transaction receipts, native history, project projection | Strengthen domain validation and eliminate independent frontend decisions |

**The architecture can be completed by extending the existing Rust engine.**

There is no justification for rewriting the React panels or introducing another project-state engine.

The most important source finding is that a successful native mutation does not necessarily mean Rust validated the domain semantics.

For example, `UpdateEffect` currently deep-merges parameter JSON. That establishes native storage ownership, while leaving canonical effect-specific validation insufficiently demonstrated.

Similarly, caption regrouping is substantially implemented in Rust, including preservation logic. However, import planning and line measurements still originate in TypeScript.

### Recommended direction

1. Complete shared native validation and transaction contracts.
2. Extend the existing effect stack implementation.
3. Complete native caption import and regrouping semantics.
4. Complete the shared typography and font contract.
5. Wire existing panels to those capabilities.
6. Verify desktop interaction, persistence, preview and export.
7. Remove redundant authoritative frontend calculations only after parity.

---

# 2. Verified repository baseline

## 2.1 Source locations

The following abbreviations are used throughout this plan to keep source references readable.

| Prefix | Repository location |
|---|---|
| `E` | `apps/editor-ui/src/features/editor/` |
| `T` | `apps/desktop/src-tauri/src/` |
| `C` | `rust/engine/crates/octavius-core/src/` |
| `A` | `rust/engine/crates/octavius-app/src/` |
| `V` | `rust/export/crates/evaluation/src/` |
| `R` | `rust/export/crates/renderer/src/` |
| `G` | `rust/export/crates/gpu/src/` |
| `S` | `apps/editor-ui/tests/` |

For example, `C/reducer/captions.rs` identifies the full repository-relative Rust source path.

Line ranges refer to the working tree inspected during the investigation.

## 2.2 Evidence classifications

- **CONFIRMED** — Implementation and relevant caller verified.
- **PARTIALLY VERIFIED** — Relevant implementation exists, but complete behavior remains unproven.
- **MISSING** — Required capability is not established by the inspected implementation.
- **DUPLICATED** — Multiple active implementations perform overlapping authoritative work.
- **COMPATIBILITY** — Existing behavior supports older representations or alternate workflows.
- **UI-ONLY** — Legitimate interface or interaction responsibility.
- **UNVERIFIED** — Additional evidence is required.

## 2.3 Verified native foundations

| Source | Symbol | Finding |
|---|---|---|
| `C/commands.rs:102–221` | `EditorCommand`, `RegroupCaptions` | Existing typed command model |
| `C/commands.rs:275–295` | `ApplyEffect`, `UpdateEffect`, `ToggleEffect` | Existing effect mutations |
| `C/commands.rs:534–546` | `SetKeyframeTrack`, `SetKeyframeTracks` | Existing keyframe writes |
| `C/reducer/reduce.rs:25–33` | `reduce`, `reduce_inner` | Native mutation entry |
| `C/reducer/reduce.rs:636–650` | `UpdateClip` | Native clip patching |
| `C/reducer/reduce.rs:694–750` | Effect command branches | Apply, remove, update and toggle |
| `C/reducer/captions.rs:6–389` | `regroup` | Native caption regrouping |
| `C/reducer/text.rs:6–75` | `make_text_track`, `make_text_clip` | Native text/caption creation defaults |
| `C/reducer/keyframes.rs:216–389` | `partition_keyframe_value` | Keyframe partitioning |
| `A/dispatch_fenced.rs:24–94` | `RevisionFence`, `TransactionReceipt` | Existing revision and receipt contracts |
| `A/dispatch_fenced.rs:167–242` | `dispatch_batch_fenced` | Existing fenced batch execution |
| `T/commands/dispatch.rs:881–975` | `FencedDispatchResponse`, `octavius_dispatch_batch_fenced` | Native batch IPC |
| `T/commands/dispatch.rs:1011–1100` | `octavius_dispatch_fenced` | Native single-command IPC |
| `T/app.rs:103–128` | Tauri registration | Dispatch, project envelope and transaction commands registered |

## 2.4 Investigation limitations

The working tree already contains substantial modifications.

Those modifications were preserved.

This investigation used read-only source inspection, repository searches and Git status checks.

No tests, builds, formatters, dependency installations or desktop runtime sessions were executed during the planning investigation.

Consequently:

- Native compilation is not claimed.
- Desktop interaction is not claimed verified.
- Preview/export pixel parity is not claimed.
- Font shaping parity is not claimed.
- Performance improvements are not quantified.

---

# 3. Existing architecture and execution graphs

## 3.1 Current shared mutation architecture

~~~mermaid
flowchart TD
    UI[React panels and contextual controls]
    UI --> CMD[EditorCommand construction]
    CMD --> F[dispatch-facade.ts]
    F --> P[Local presentation state]
    F --> B[native-content-driver.ts]
    B --> T[Tauri fenced dispatch]
    T --> S[octavius-app native store]
    S --> R[octavius-core reducer]
    R --> H[Native history and revision]
    H --> REC[Transaction receipt]
    REC --> HYD[Native projection reconciliation]
    HYD --> UI
    S --> EV[Native evaluation]
    EV --> PRE[Native preview]
    EV --> EXP[Native export]
~~~

### Confirmed source path

`E/bridge/dispatch-facade.ts:222–394`

`createEditorDispatcher`

- Blocks edits during historical preview.
- Checks project replacement barriers.
- Snapshots the command.
- Applies presentation commands locally.
- Determines native routability.
- Begins projection transaction tracking.
- Uses fenced native dispatch.
- Requests projection reconciliation after accepted content edits.
- Reports declined or rejected edits.

`E/bridge/native-content-driver.ts:374–757`

The native router:

- Classifies interactive commands.
- Coalesces selected command types.
- Snapshots payloads.
- Sends commands through Tauri.
- Uses transaction status lookup after uncertain outcomes.
- Supports fenced batches and edit scopes.

`T/commands/dispatch.rs:891–975`

`octavius_dispatch_batch_fenced` accepts:

- Transaction ID.
- Expected revision fence.
- Commands.
- Optional scope ID.

It returns a fenced response containing the native result and changed slices.

## 3.2 Current execution sequence

~~~mermaid
sequenceDiagram
    participant UI as React control
    participant F as Dispatch facade
    participant B as Native bridge
    participant N as Rust store
    participant R as Native reducer
    participant P as Projection

    UI->>F: EditorCommand
    F->>B: Fenced command or batch
    B->>N: Transaction ID + expected fence
    N->>R: Validate and reduce
    R-->>N: Mutation outcome
    N-->>B: Receipt + fence + changed slices
    B-->>F: Applied / rejected / no-op
    F->>P: Request authoritative refresh
    P-->>UI: Updated projection
~~~

### Architectural issue

Validation must be distinguished at three levels.

1. **Wire validation** — Can Serde decode the command?
2. **State validation** — Does the clip or effect exist, and is editing allowed?
3. **Domain validation** — Is the value valid for that effect, font, timing policy or animation?

Existing code provides significant coverage for the first two.

The third requires a domain-by-domain audit and targeted extensions.

---

# 4. Effect Controls full investigation

## 4.1 Current component hierarchy

~~~text
effect-controls-panel.tsx
└── effect-controls/effect-controls-inner.tsx
    ├── MotionSection
    ├── OpacitySection
    ├── AdjustmentsSection
    ├── AudioSection
    ├── CropSection
    └── AppliedEffectsSection
        ├── Effect reorder controls
        ├── Effect context menu
        └── AppliedEffectRow
            ├── Parameter controls
            ├── Keyframe controls
            ├── Preset controls
            └── Gesture coalescer
~~~

Sources

- `E/panels/effect-controls-panel.tsx:1–100`
- `E/panels/effect-controls/effect-controls-inner.tsx:1–100`
- `E/panels/effect-controls/sections/applied-effects-section.tsx:1–280`
- `E/panels/effect-controls/applied-effect-row.tsx:41–165`
- `E/engine/effect-param-coalescer.ts:33–230`

## 4.2 Feature inventory

| Feature | Current execution | Classification | Proposed disposition |
|---|---|---|---|
| Add effect | Catalog selection → applied-effect construction → native command | CONFIRMED | Preserve UI, validate against native definition |
| Remove effect | Effect ID → `REMOVE_EFFECT` → reducer | CONFIRMED | Reuse |
| Reorder | React constructs reordered array → `UPDATE_CLIP` | CONFIRMED | Extend native semantic reorder validation |
| Enable/disable | Native toggle command exists | CONFIRMED | Reuse where appropriate |
| Row bypass | Some UI uses `params.__muted` | CONFIRMED | Preserve semantics and distinguish from enabled |
| Copy/paste | Effect context menu and clipboard paths | CONFIRMED | Preserve new instance identity |
| Duplicate | Copy/paste may provide duplication behavior | PARTIALLY VERIFIED | Verify explicit duplication callers |
| Multiple same-kind effects | Native application deduplicates by ID | CONFIRMED | Preserve independently |
| Numeric parameters | `UPDATE_EFFECT`, coalesced gestures | CONFIRMED | Reuse bounded mutation |
| Color and dropdowns | Discrete parameter updates | CONFIRMED | Native schema validation |
| Nested parameters | `setEffectParamValue`, deep merge | CONFIRMED | Validate canonical parameter paths |
| Defaults and presets | Frontend effect catalogs and preset definitions | CONFIRMED | Native definitions become canonical |
| Reset | Panel constructs default parameter values | PARTIALLY VERIFIED | Reset from native schema |
| Keyframing | `useEffectParamKeyframes`, native keyframe tracks | CONFIRMED | Reuse native tracks |
| Audio live adjustment | `syncAudioEffectParam` | CONFIRMED | Preserve native audio transport synchronization |
| Persistence | Applied effects stored in native clip state | CONFIRMED | Verify serialization and reopen |
| Undo/redo | Native history and edit scopes | CONFIRMED infrastructure | Verify gesture-level behavior |

## 4.3 Parameter edit execution

Source

`E/panels/effect-controls/applied-effect-row.tsx:64–115`

The current `applyParamChanges` function:

1. Reads current effect parameters.
2. Removes stale `__preset` metadata.
3. Applies changes with `setEffectParamValue`.
4. Dispatches `UPDATE_EFFECT`.
5. Synchronizes numeric audio parameters.
6. Calls `autoKeyframeIfAnimated` for supported scalar values.
7. Updates gesture feedback.

Numeric changes use the effect gesture coalescer. Discrete values dispatch directly.

~~~mermaid
sequenceDiagram
    participant U as Slider
    participant C as EffectParamGesture
    participant F as Dispatch facade
    participant R as Rust reducer
    participant K as Keyframe system
    participant N as Native renderer

    U->>C: Parameter change
    C->>F: UPDATE_EFFECT
    F->>R: Fenced command
    R->>R: Locate clip and effect
    R->>R: Deep merge params
    U->>K: Auto-keyframe if animated
    K->>F: Keyframe command
    R->>N: Updated project state
~~~

### Important gap

The parameter update and automatic keyframe update can be separate operations.

The desired contract should make a completed gesture a single logical edit when the parameter is animated.

The native engine should validate both changes together.

## 4.4 Native effect mutation behavior

`C/reducer/reduce.rs:694–742`

### `ApplyEffect`

The reducer:

- Locates the clip.
- Rejects an existing effect ID.
- Appends the effect.

It permits multiple effects of the same kind when their IDs differ.

### `RemoveEffect`

The reducer removes the matching effect ID.

The surrounding native history and keyframe cleanup behavior must be checked for the specific operation before treating removal as fully complete.

### `UpdateEffect`

The implementation performs:

~~~rust
e.params = deep_merge_value(&e.params, &params);
~~~

This is confirmed storage behavior.

**MISSING evidence of complete effect-specific validation at this boundary.**

The inspected branch does not itself establish:

- Supported effect kind.
- Allowed parameter names.
- Numeric ranges.
- Valid enum values.
- Required nested objects.
- Invalid floating-point handling.
- Cross-parameter constraints.
- Effect dependency requirements.

These must be validated in native domain code before mutation.

### `ToggleEffect`

The reducer changes `enabled` on the matching effect.

This is a suitable existing primitive.

## 4.5 Effect ordering

Source

`E/panels/effect-controls/sections/applied-effects-section.tsx:231–253`

The frontend currently:

1. Copies the applied-effect array.
2. Moves an element with `splice`.
3. Sends `UPDATE_CLIP` containing the new array.

Rust therefore receives the complete replacement ordering.

### Risk

An outdated frontend array can overwrite a concurrent parameter change or another stack mutation.

### Proposed native extension

Add a semantic operation only if existing commands cannot express it safely.

Proposed semantic payload

~~~text
Move effect instance
  clip ID
  effect ID
  destination position or neighboring effect ID
~~~

Native validation should ensure:

- Effect belongs to the clip.
- Destination is valid.
- Instance IDs remain unchanged.
- Keyframe property references remain valid.
- Locked tracks cannot be modified.
- No unrelated parameter changes are overwritten.

Prefer a neighboring effect ID where practical, because it is more robust than an index after concurrent edits.

This is a **proposed extension**, not an existing command.

## 4.6 Adjustment-effects compatibility

Source

`E/engine/adjustment-effects.ts:13–210`

Key symbols:

- `ADJUSTMENT_DEFS`
- `syncAdjustmentEffects`
- `normalizeAdjustmentEffects`
- `isOwnedAdjustment`
- `findOwnedAdjustment`
- `verifyAdjustmentSync`

The four mappings are:

| Adjustment detail | Effect kind | Parameter | Default |
|---|---|---|---|
| `blur` | `blur` | `radius` | `0` |
| `brightness` | `brightness` | `brightness` | `100` |
| `contrast` | `contrast` | `contrast` | `100` |
| `saturation` | `saturate` | `saturation` | `100` |

The module identifies owned adjustment instances using ID prefixes.

This protects generic effects of the same kind from accidental replacement or deletion.

### Confirmed ownership issue

The frontend still maintains adjustment detail values and maps them into the canonical effect collection.

`clip.appliedEffects` is intended as the canonical stack.

`details.blur`, `details.brightness`, `details.contrast` and `details.saturation` remain compatibility representations.

### Proposed resolution

Rust should own the adjustment mapping.

During migration:

- Read the owned adjustment effect by instance identity.
- Preserve generic effects with identical kinds.
- Preserve existing IDs and ordering.
- Convert legacy detail-only adjustments during an explicit compatibility operation.
- Never derive ownership solely from effect kind.
- Keep old serialized data readable.

After migration, the UI should receive adjustment display values as a projection of the canonical effect instance.

Do not silently remove legacy fields from saved projects until old-project round-trip fixtures pass.

## 4.7 Native evaluation and processing

Relevant source

- `V/effect_domain.rs:11–245`
- `V/effect_eval.rs`
- `V/feature_registry.rs:22–695`
- `V/keyframe_eval.rs:50–280`
- `rust/export/crates/effects/src/color_matrix.rs`
- `R/pipeline.rs`
- `R/lumetri.rs`
- `G/`

### Capability assessment

| Capability | Status |
|---|---|
| Effect domain classification | CONFIRMED |
| Native effect evaluation | CONFIRMED |
| Native pixel processing | CONFIRMED for implemented effects |
| Native audio effect processing | CONFIRMED infrastructure |
| Unknown effect classification | CONFIRMED |
| Feature coverage registry | CONFIRMED |
| Complete canonical parameter schema | MISSING evidence |
| Complete per-kind validation | MISSING evidence |
| Dependency validation for all effect kinds | UNVERIFIED |
| Exact preview/export support for every catalog item | UNVERIFIED |

`effect_domain` distinguishes audio and video effect kinds.

`feature_registry` provides coverage and feature information.

Neither should automatically be treated as a complete parameter schema registry.

### Required native work

Introduce or consolidate an authoritative effect definition contract containing:

- Stable kind identifier.
- Supported domain.
- Parameter types.
- Defaults.
- Ranges and enum choices.
- Nested parameter paths.
- Animation eligibility.
- Rendering support.
- Compatibility aliases.
- Dependency constraints where actually required.

Reuse existing native definitions wherever available.

Do not create a second independent schema alongside renderer-specific definitions.

## 4.8 Effect acceptance matrix

| Fixture | Expected |
|---|---|
| Two blur instances | Independent IDs and parameters |
| Quick blur plus generic blur | Quick control changes only its owned instance |
| Reorder during parameter editing | No lost parameter changes |
| Invalid numeric value | Rejected without mutation |
| Unknown parameter | Rejected or explicitly handled by compatibility policy |
| Animated parameter drag | One undo operation |
| Reset animated effect | Defined behavior for existing keyframes |
| Audio effect adjustment | Live audio and committed state agree |
| Preview/export | Same evaluated effect ordering and values |
| Old project | No change to appearance or identity relationships |


## 4.9 Six-section source crosswalk and completion work

This crosswalk supplements the applied-stack investigation above. Paths identify source evidence, and the completion column describes proposed work. None of the paths alone establishes desktop or pixel parity.

| Section | Current path and behavior | Native completion and verification |
|---|---|---|
| Motion | §E/panels/effect-controls/sections/motion-section.tsx§ exposes position, scale, rotation and anchor controls. §E/panels/effect-controls/effect-controls-inner.tsx§ routes transform edits through the clip transform update path. §C/model.rs§ stores transform values and §V/clip_eval/transform.rs§ evaluates transform/keyframes. | Establish the coordinate origin, units, anchor convention, uniform versus independent scale, and rotation convention. Trace UI keyframe names to evaluator names before changing storage. Reuse native source-time mapping in §V/clip_eval/source_time.rs§ for retimed and reverse clips. Test center/corner anchors, non-square media, animated scale and rotation, and trim/transition boundaries. |
| Opacity | §E/panels/effect-controls/sections/time-opacity-section.tsx§ combines opacity, blending, masks and time controls. UI opacity is a percentage mapped to normalized transform/details values. §V/clip_eval/compositing.rs§ evaluates opacity and blend behavior. Speed edits use §SET_CLIP_SPEED§ and native duration handling in §C/reducer/reduce.rs§. | Define one conversion at the native boundary. Verify blend modes, mask coordinates, transition multiplication and keyframes in preview/export. Treat speed, reverse and frame blending as source-time operations with their own constraints. Test zero/full opacity and speed limits. |
| Adjustments | §E/panels/effect-controls/sections/adjustments-crop-section.tsx§ exposes blur, brightness, contrast and saturation. §E/engine/adjustment-effects.ts§ updates details and applied effects through a compatibility path. | Resolve each adjustment to an owned effect instance using a stable ID, preserve old projects and remove dual writes only after migration tests. Verify default values, units, order and animated values against the pixel evaluator. |
| Audio | The same section file exposes volume 0–200%. §E/bridge/dispatch-facade.ts§ and §E/bridge/audio-param-sync.ts§ synchronize committed audio parameters. §C/model.rs§ stores volume; native audio automation and playback have separate evaluation paths. Pan is supported in other paths and must be checked without assuming it is a control in this section. | Trace volume and pan through native playback and export, including mute, automation, smoothing and effect ordering. Keep realtime playback updates bounded and reconcile them with committed state. Test sample levels, channel balance, automation ramps and seek/stop behavior. |
| Crop | The section exposes four percentage controls in clip details. §V/clip_eval/geometry.rs::evaluate_crop§ reads crop values and keyframes. §R/timeline/composite/media.rs§ consumes crop geometry. | Verify the percent-to-render-unit conversion end to end. The inspected UI exposes 0–100 and evaluator reads raw values, so the normalization boundary needs a fixture before parity is claimed. Define valid opposing-edge sums and coordinate order relative to transforms. Preserve existing aspect behavior; add constraints only where supported by the current UI or explicit design. |
| Applied Effects | Existing effect-stack commands add, remove, update and toggle instances. The React ordering path can replace an entire effect array. Native evaluation depends on effect kind and renderer support. | Validate parameters and instance identity natively, preserve multiple instances, and reorder by instance ID relative to another ID. Test stale revisions, missing IDs, disabled instances, animation, audio/video routing and preview/export ordering. |

### Source checks required for the six sections

- For Motion, inspect the stored transform and keyframe property names together. A UI label such as Position X does not establish that the evaluator consumes the same key. Add a round-trip fixture for each alias.
- For Opacity and Crop, capture the actual serialized values from the existing edit path and compare the evaluated geometry at known times. Include the legacy details representation.
- For Audio, follow both committed parameter synchronization and the playback/export automation evaluators. A stored volume value alone does not prove audible parity.
- For adjustments and applied effects, identify which renderer consumes each supported kind. Preserve unknown kinds and parameters through save/reopen even when execution is unsupported.
- Keep source-time conversion in the existing native evaluator. Do not create panel-specific speed or reverse calculations.

# 5. Subtitle Panel and caption system full investigation

## 5.1 Current feature hierarchy

~~~text
subtitle-panel.tsx
├── Caption target resolution
├── subtitle-edit-panel.tsx
│   ├── Caption-level controls
│   ├── Word selection
│   ├── Formatting
│   └── Animation controls
├── Preset gallery
└── Animation gallery

Caption import
├── caption-file-import.ts
├── caption-import-adapter.ts
├── caption-import-command.ts
├── caption-clip-factory.ts
└── use-caption-import.ts

Caption grouping
├── caption-words.tsx
├── caption-words-edit.ts
└── Rust reducer/captions.rs
~~~

## 5.2 Caption feature inventory

| Feature | Existing owner | Status |
|---|---|---|
| Caption selection | React | UI-ONLY |
| Multi-caption selection | React | CONFIRMED |
| Caption text editing | React command construction, Rust mutation | CONFIRMED |
| Caption creation | Native factory and frontend import factory | PARTIALLY VERIFIED |
| Caption deletion | Existing native clip deletion | CONFIRMED infrastructure |
| Caption track placement | Frontend planning plus native commands | PARTIALLY VERIFIED |
| SRT parsing | TypeScript | CONFIRMED |
| VTT parsing | TypeScript | CONFIRMED |
| Timing normalization | TypeScript import adapter | CONFIRMED frontend ownership; equivalent native import policy remains unverified |
| Synthetic word timing | TypeScript import adapter | CONFIRMED |
| Word editing | Subtitle UI and clip detail updates | CONFIRMED |
| Word formatting | Per-word detail maps | CONFIRMED |
| Regroup by word | Native reducer | CONFIRMED |
| Regroup by punctuation/pause | Native reducer | CONFIRMED |
| Regroup by time | Native reducer | CONFIRMED |
| Regroup by lines | Native reducer with browser metrics | CONFIRMED |
| Keyframe partition | Native implementation | CONFIRMED implementation |
| Transition retargeting | Native implementation | CONFIRMED implementation |
| Speaker attribution | No speaker field in inspected generation DTO | UNVERIFIED |
| Speech generation | Native caption engine | CONFIRMED |
| Generation cancellation | Native job commands | CONFIRMED |
| Caption animation | Native evaluation and UI configuration | CONFIRMED infrastructure |
| Preview/export rendering | Native typography pipeline | PARTIALLY VERIFIED parity |

## 5.3 Import execution

Sources

- `E/captions/caption-file-import.ts:17–135`
- `E/captions/caption-import-adapter.ts:13–110`
- `E/captions/caption-timeline.ts:68–128`
- `E/captions/caption-import-command.ts:19–90`
- `E/captions/caption-clip-factory.ts:17–100`
- `E/hooks/use-caption-import.ts:36–95`

~~~mermaid
flowchart LR
    F[SRT / VTT file]
    F --> P[TypeScript parser]
    P --> A[cuesToCaptionImport]
    A --> N[resolveNonOverlappingRanges]
    N --> W[distributeWordTimings]
    W --> C[planCaptionImport]
    C --> B[Native command batch]
    B --> R[Rust project mutation]
~~~

### Confirmed behavior

`cuesToCaptionImport`:

- Filters invalid cue times.
- Applies an offset.
- Rounds times.
- Clamps times to zero.
- Filters empty cues.
- Sorts by start and end.
- Resolves overlapping ranges.
- Generates synthetic word timings.
- Marks the timing source as synthetic.

Imported captions use a default minimum duration of 1 ms and zero gap unless options override those values.

This matters because authored short captions must not automatically receive the longer generated-caption minimum.

### `resolveNonOverlappingRanges`

`E/captions/caption-timeline.ts:82–127`

The algorithm:

1. Rounds the input range.
2. Swaps reversed endpoints.
3. Applies the minimum duration.
4. Trims the previous caption when possible.
5. Otherwise shifts the current caption forward.
6. Preserves output indexing for invalid placeholders.

This is an authoritative timing policy currently implemented in TypeScript.

### `planCaptionImport`

`E/captions/caption-import-command.ts:37–90`

The function:

- Reuses or creates a caption track.
- Creates clip IDs through `makeId`.
- Constructs word records.
- Creates caption clips.
- Adds provenance metadata.
- Produces `ADD_TRACK` and `ADD_CLIP` commands.

**Required change:** Move committed timing, placement and clip construction into Rust.

Keep SRT/VTT parsing in TypeScript.

## 5.4 Native caption creation

`C/reducer/text.rs:25–75`

`make_text_clip` creates a basic text or caption clip.

Existing defaults include:

- Five-second duration.
- `Inter` font family.
- White color.
- Center alignment.
- Font size 80 for text.
- Font size 60 for captions.

This is a native factory for simple creation.

It is not a complete replacement for imported captions with word timings, source metadata and style templates.

### Proposed extension

Reuse the native clip model and existing reducer factory.

Add an import-specific planner that accepts parsed cues and style references.

Avoid constructing a second caption storage format.

## 5.5 Native speech generation

Sources

- `E/bridge/native-captions-client.ts:105–173`
- `T/commands/captions.rs:59–60`
- `T/commands/captions.rs:138–325`
- `rust/engine/crates/octavius-captions/src/alignment/`
- `rust/engine/crates/octavius-captions/src/caption_layer.rs`

Registered commands are visible in `T/app.rs:242–252`.

Existing operations include:

- Model probe.
- Model status.
- Download and cancellation.
- Model import.
- Caption generation.
- Generation cancellation.

Native progress events

~~~text
octavius://captions-model-event
octavius://captions-progress
~~~

### Important distinction

Speech generation produces caption data.

Caption placement and project mutation are separate responsibilities.

The inspected generation DTO includes

~~~typescript
interface NativeCaptionResult {
  jobId: string;
  layers: CaptionLayerDto[];
  audioDurationS: number;
  totalChunks: number;
  accepted: number;
  rejected: number;
  avgScore: number;
}
~~~

Source

`E/bridge/native-captions-client.ts` — `NativeCaptionResult`

Word data includes start/end times, score, alignment method and timing confidence.

Speaker attribution is not demonstrated by this DTO.

### Proposed policy

Preserve speaker metadata already present in projects or supplied by an upstream source.

Do not invent speaker identities from punctuation or word grouping.

If diarization is required, specify a separate verified native model capability before exposing it as supported.

## 5.6 Existing native regrouping

Sources

- `E/control-item/common/caption-words-edit.ts:1–65`
- `E/control-item/common/caption-words.tsx:155–195`
- `C/reducer/captions.rs:6–389`
- `C/reducer/keyframes.rs:216–389`
- `C/reducer/transition_retarget.rs`

### Current native algorithm

`regroup`:

1. Validates unique clip IDs.
2. Checks the base track exists.
3. Requires caption clips on the same track.
4. Rejects linked captions.
5. Validates word timing values.
6. Builds groups according to the requested mode.
7. Identifies boundaries that must be preserved.
8. Protects boundaries associated with differing clip state.
9. Protects transition endpoints.
10. Constructs replacement clips.
11. Retargets transition endpoints.
12. Partitions keyframe data.
13. Remaps effect-related keyframe property IDs.
14. Commits the replacement plan.

### Confirmed preservation mechanism

The implementation is already more sophisticated than simple splitting.

It uses

- `partition_keyframe_value`
- `plan_transition_actions`
- `transition_retarget::endpoint_role`

It attempts to preserve transition entrance and exit relationships.

It constructs replacement data before modifying the project.

### Remaining concerns

**PARTIALLY VERIFIED**

- Behavior for overlapping source captions.
- Exact preservation of all typed interpolation modes.
- Multiple source captions with conflicting style metadata.
- Identity behavior when several captions merge.
- Word-level index maps after regrouping.
- Speaker metadata preservation.
- Transition durations when grouping crosses silent gaps.
- Interpolation at new boundaries.
- Effect instance identity remapping.

These require explicit fixtures.

Do not replace the current implementation with a blanket rejection of all animated or transitioned captions.

## 5.7 Browser measurement dependency

`E/control-item/common/caption-words.tsx:170–190`

For line grouping, the frontend measures words using Canvas

~~~typescript
ctx.font =
  `${base.details.fontSize || 16}px ${base.details.fontFamily || "Arial"}`;
~~~

It sends

- Word widths.
- Space width.
- Maximum width.
- Number of lines.
- Clip IDs.

The width calculation also subtracts a fixed margin from the configured width.

### Problem

These measurements can differ from native shaping because of

- Font weight.
- Font style.
- Per-word font overrides.
- Kerning.
- Ligatures.
- Fallback fonts.
- Variable font axes.
- Script shaping.
- Browser font loading state.

### Required native capability

Move committed line breaking into the native typography system.

The regroup operation should receive the desired grouping policy and style reference.

Rust should resolve the actual fonts and measure text using the same shaping rules used for rendering.

Keep browser measurement for immediate editing feedback where necessary.

## 5.8 Proposed native timing policy

The native planner must accept parsed cues and an explicit policy.

Required inputs

- Parsed cue text.
- Authored start and end times.
- Optional supplied word timings.
- Source format.
- Offset.
- Destination track.
- Placement mode.
- Minimum duration.
- Gap policy.
- Style reference.
- Expected project fence.

Required outputs

- Validated caption clips.
- Word timing provenance.
- Created IDs.
- Warnings for adjusted cues.
- Transaction result.

Rules

- Preserve authored timing where possible.
- Distinguish imported and generated timing.
- Preserve valid short cues.
- Do not silently drop malformed cues without reporting them.
- Respect locked tracks.
- Preserve existing speaker metadata.
- Do not overwrite unrelated clips.
- Use the same ordering and rounding policy for preview and commit.
- Reject the entire operation when policy cannot be satisfied safely.

## 5.9 Worked regrouping examples

The following are **proposed acceptance fixtures**. They describe the intended behavior to verify or implement.

### Example 1 — One caption becomes two

Input

~~~text
Caption C1
Timeline: 1000–3000 ms

Words
Hello   1000–1400
there   1450–1800
good    2100–2450
morning 2500–3000
~~~

Requested grouping

~~~text
Split after "there"
~~~

Expected

~~~text
C1a: 1000–1800
  Hello there

C1b: 2100–3000
  good morning
~~~

Preserve

- Track.
- Style.
- Word timings.
- Word formatting.
- Source provenance.
- Speaker metadata.

The original ID must have an explicit mapping to replacement IDs.

### Example 2 — Animated caption

Input

~~~text
C1: 1000–3000 ms

Opacity keyframes, clip-local
0 ms    → 0
800 ms  → 0.8
1500 ms → 1
2000 ms → 1
~~~

Split at timeline 2000 ms.

Expected

~~~text
C1a: 1000–2000
C1b: 2000–3000
~~~

The new boundary must evaluate to the original curve value at local 1000 ms.

For linear interpolation between 800 and 1500 ms

~~~text
0.8 + (1 - 0.8) × 200 / 700
≈ 0.857143
~~~

The first clip ends at that value.

The second begins at that value and retains the later keyframes with shifted local times.

For Bézier curves, preserve curve shape through segment subdivision and handle transformation.

Do not simply scale all keyframe times proportionally.

### Example 3 — Transition endpoint

Input

~~~text
C1: 1000–3000
Exit transition T1 attached to C1
~~~

Requested split at 2000 ms.

Expected

~~~text
C1a: 1000–2000
C1b: 2000–3000

T1 now references C1b's exit.
~~~

Preserve transition identity, duration, easing and placement.

If retargeting would invalidate overlap constraints, reject the operation atomically.

### Example 4 — Animation and transition together

Input

~~~text
C1: 1000–3000
Opacity animation
Exit transition T1
Per-word colors
~~~

Expected

- Partition opacity automation at the split.
- Retarget T1 to the final replacement.
- Remap per-word colors to each replacement's word indices.
- Preserve style and metadata.
- Record one undoable transaction.

### Example 5 — Rejected operation

Input

~~~text
C1: 1000–3000
Transition boundary at 3000
Requested regroup boundary crosses an indivisible word
~~~

If the requested plan cannot preserve the word and required boundary

~~~text
Result: rejected
Project revision: unchanged
Clip IDs: unchanged
Keyframes: unchanged
Transitions: unchanged
Undo history: unchanged
~~~

The user receives a reason identifying the conflicting boundary.

## 5.10 Identity and preservation strategy

The planner should calculate a complete replacement plan before mutation.

Each output clip must carry

- Source clip IDs.
- Source word indices.
- Original time interval.
- New time interval.
- Style provenance.
- Keyframe mapping.
- Effect ID mapping.
- Transition endpoint mapping.

For style differences, retain source boundaries unless an explicit merge policy preserves the differences.

For word-level maps, remap by source word identity or stable source index.

For overlapping transitions, use the existing native transition planning machinery.

For invalid input, return a structured failure before committing.

---

## 5.11 Timing contract for import and regrouping

**Existing representation.** §C/timebase.rs§ defines the rational §SequenceTimebase { num, den }§ and legacy FPS derivation. §C/time.rs§ defines §Tick§ at 254,016,000,000 ticks/second, rational frame-rate helpers and frame-boundary conversion. The current project model also stores §TimeRange§ endpoints as floating-point milliseconds and retains FPS with an optional persisted timebase in §C/model.rs§. The presence of ticks does not mean all persisted clip or word times are integer ticks.

**Proposed policy.** Use the persisted rational sequence timebase for frame-grid decisions. Parse SRT/VTT timestamps as input milliseconds, validate finite values and ranges, and convert once at the native boundary. Preserve existing project serialization and authored subframe timing unless a specific operation requires snapping. Use the existing tick/frame helpers for calculations and checked conversions back to the current model. Do not introduce a second persisted timing authority. For legacy projects, use the existing timebase resolver and surface ambiguous rates instead of guessing.

| Case | Required behavior |
|---|---|
| Frame grid | Use frame index and rational rate. At 24000/1001 fps a frame is 1001/24 ms and at 30000/1001 it is 1001/30 ms. Calculate boundaries from the index to avoid accumulated floating-point drift. Document floor versus ceiling for each operation using the existing helpers. |
| Caption range | Validate finite, nonnegative start and end with end greater than start. Preserve subframe cue times by default. If an operation explicitly snaps, specify its rounding policy and enforce a nonzero resulting duration. Reject or report impossible ranges rather than silently dropping a cue. |
| Overlap | Specify the existing import compatibility policy before replacing §resolveNonOverlappingRanges§. Test touching cues, nested cues and collisions too short to trim. Return normalized placements and any warnings in the import result. |
| Source versus timeline | Caption placement is in sequence time. Source-linked transcript times require an explicit source-to-timeline mapping through trim and speed. Reuse §V/clip_eval/source_time.rs§ for the forward mapping; inverse mapping for retimed or reverse clips needs explicit tests and a policy for non-invertible intervals. |
| VFR | Treat source timestamps and stream timebase as media metadata. Use decoder presentation timestamps where available, with sequence frames used for output sampling. Do not infer source frame times from average FPS. Verify the actual decoder PTS path before claiming VFR support. |
| Keyframes | Preserve clip-local keyframe coordinates and the existing partitioning conventions. Convert timeline positions through the clip bounds once. Test trims, transitions, reverse playback and fractional rates at exact boundaries. |
| Numerical safety | Reject NaN, infinity, negative durations and overflow before mutation. Test very short cues and long projects. Avoid accumulating rounded frame durations. |

Add native fixtures for 24, 25, 30000/1001 and 24000/1001 fps, VFR media with irregular PTS, reverse and variable-speed clips, and cues shorter than one frame. Compare save/reopen and preview/export sampling. VFR and inverse retiming remain unqualified until those fixtures run.

# 6. Text Panel and typography full investigation

## 6.1 Current UI hierarchy

~~~text
text-properties-panel.tsx
├── TextSection
├── FormatSection
├── ColorsSection
├── TransformSection
├── BackgroundSection
├── EffectsSection
├── AnimationsSection
└── PresetsSection
~~~

Sources

- `E/panels/text-properties-panel.tsx:1–110`
- `E/panels/components/text-section.tsx:68–300`
- `E/panels/components/format-section.tsx:36–220`
- `E/panels/utils/text-composition.ts`
- `E/panels/utils/per-word-effects.ts:19–100`
- `E/utils/fonts.ts:8–181`

## 6.2 Text feature inventory

| Feature | Current implementation | Ownership |
|---|---|---|
| Text creation | `make_text_clip`, creation commands | Native |
| Text entry | React editing controls | UI |
| Text modification | Clip detail updates | Native commit |
| Font family | Catalog selection and font loading | Shared interface/native resolution |
| Font size | Clip details and native typography | Native commit/evaluation |
| Weight | Font style controls | Native evaluation |
| Italic/style | Font face selection | Native evaluation |
| Alignment | Text details | Native layout |
| Color | Clip and word color data | Native rendering |
| Opacity | Transform/style values | Native evaluation |
| Letter spacing | Typography controls and layout fields | Native layout, parity unverified |
| Line spacing | Typography layout | Native layout |
| Position | Transform controls | Native transform |
| Scale | Transform controls | Native transform |
| Rotation | Transform controls | Native transform |
| Anchor | Transform data | Native evaluation |
| Text box | Typography and box styles | Native layout |
| Background | Text effect/style data | Native rendering |
| Stroke | Canonical stroke layers | Native rendering |
| Shadow/glow | Typography effect data | Native rendering |
| Per-word formatting | Word-indexed maps | Native render resolution |
| Per-word animation | Word animation evaluator | Native evaluation |
| Keyframes | Shared keyframe system | Native commit/evaluation |
| Selection | React text interaction | UI |
| Handles | Pointer geometry | UI |
| Templates | Frontend template application | Compatibility/domain planning |
| Undo/redo | Native history | Native |
| Save/reopen | Native project persistence | Native |

Some property-level rendering combinations remain partially verified.

The presence of an input and a serialized value does not establish that every renderer consumes the value.

## 6.3 Text mutation path

`E/panels/text-properties-panel.tsx:28–100`

The panel

1. Resolves the active clip.
2. Resolves multi-selection.
3. Loads required text faces through `ensureTextFaces`.
4. Constructs detail patches.
5. Dispatches `UPDATE_CLIP`.
6. Uses transform commands for geometry changes.

Text editing can also update multiple fields together.

`E/panels/components/text-section.tsx` constructs related text, word and line-break changes.

### Risk

Text changes can invalidate

- Word indices.
- Per-word styling.
- Caption timing.
- Selection.
- Text animation references.

A plain `UPDATE_CLIP` is insufficient as the sole semantic contract for all text replacement operations.

### Proposed native extension

Add a native text edit operation only for text changes requiring structural reconciliation.

It should accept

- Clip ID.
- Replacement text.
- Optional edit range.
- Existing text revision or project fence.
- Explicit preservation policy.

Rust should

- Validate the target clip.
- Retokenize using the approved policy.
- Preserve unaffected word identity and styles.
- Update affected index maps.
- Preserve caption timings where possible.
- Report ambiguous changes.
- Commit atomically.

Ordinary color, size and transform changes can continue through validated existing commands.

## 6.4 Native typography implementation

| Source | Symbol | Responsibility |
|---|---|---|
| `V/typography_eval/layout.rs:8–260` | `layout_caption`, `layout_with_style_full` | Layout |
| `V/typography_eval/builder.rs:11–430` | `BuiltLayout`, `build_layout` | Layout construction and word overrides |
| `V/typography_eval/word_box.rs:9–450` | `parse_typography_style`, `infer_clip_font` | Style interpretation |
| `V/typography_eval/words.rs:9` | `parse_word_data` | Word data extraction |
| `V/text_render_ir/builder.rs:415` | `build_text_render_ir` | Canonical text render representation |
| `V/text_render_ir/types.rs:11–200` | `TextRenderIR`, `FontIR`, `WordIR` | Render data structures |
| `V/text_render_ir/validation.rs:13` | `validate_text_render_ir` | IR validation |
| `V/word_resolve.rs:122–290` | Word behavior and color resolution | Word styling |
| `V/word_animation.rs:400–523` | `evaluate_word_animation_at_frame` | Word animation |
| `V/text_renderer/font_store.rs:370–500` | `shape_text_rustybuzz` | Glyph shaping |
| `V/text_renderer/skia_paint.rs` | Native paint implementation | Glyph rendering |
| `R/fonts.rs:158–460` | `build_font_store`, `load_cached_font` | Font discovery/cache integration |

## 6.5 Font shaping findings

The native implementation uses `rustybuzz`.

`V/text_renderer/font_store.rs:423–444`

The source constructs a face from font bytes, fills a Unicode buffer and shapes the text.

This establishes actual shaping functionality.

It does not establish complete parity for

- Bidirectional paragraph layout.
- Mixed-direction runs.
- Script-specific font fallback.
- Emoji color glyphs.
- Indic shaping across all supported fonts.
- Variable font axis consistency.
- Browser and native line-breaking equivalence.

### Important distinction

A matching family name does not establish matching font identity.

For deterministic rendering, the native engine needs to identify the exact font face and version.

## 6.6 Proposed font contract

Reuse the native font store.

A font reference should resolve to

~~~text
Font family
Font style
Weight
Font face identity
Font file fingerprint
Collection face index
Variation axes, where supported
~~~

The project should retain enough information to identify the selected face after reopening.

Do not embed font binaries into every clip.

### Resolution order

1. Exact project-bound font face.
2. Exact registered installed face.
3. Approved family/style match.
4. Script-compatible fallback.
5. Explicit missing-font diagnostic.

Record which fallback was used.

Preview and export must receive the same resolved font identity.

## 6.7 Typography layout contract

Use one native pipeline

~~~mermaid
flowchart TD
    C[Text or caption clip]
    C --> S[Resolve canonical style]
    C --> F[Resolve font faces]
    S --> B[Direction and script runs]
    F --> B
    B --> H[Glyph shaping]
    H --> L[Line breaking and layout]
    L --> W[Word and animation mapping]
    W --> IR[TextRenderIR]
    IR --> R[Native rasterization]
    R --> P[Preview]
    R --> X[Export]
~~~

Existing typography and IR modules should be extended.

Do not implement a second caption-specific text renderer.

### Required native extensions

Where absent or unverified

- Explicit font identity.
- Script-aware fallback.
- Bidirectional run handling.
- Cluster-to-word mapping.
- Stable line breaking.
- Layout diagnostics.
- Native measurement results.
- Consistent preview/export font resolution.

## 6.8 Multilingual requirements

| Text fixture | Verification |
|---|---|
| Latin ligatures | `office`, `affinity` |
| Combining marks | Precomposed and decomposed accented text |
| Devanagari | Conjuncts and vowel marks |
| Bengali | Conjuncts and combining signs |
| Arabic | Joining and right-to-left ordering |
| Mixed RTL/LTR | Arabic with Latin numbers |
| Emoji | Variation selectors and unsupported glyphs |
| CJK | Line breaking without spaces |
| Variable fonts | Weight and supported axis changes |

These should be tested against known font files.

Do not assume one font covers every script.


## 6.9 Structural text edits and word identity

**Existing behavior.** §E/panels/utils/caption-text.ts::retokenizeCaptionText§ tokenizes, uses sequence matching and falls back to positional/interpolated timing. It preserves selected flags and spacing, while word-indexed style maps and animation data need separate treatment. §E/panels/components/text-section.tsx§ invokes this path. Native caption regrouping in §C/reducer/captions.rs§ already plans replacements and partitions keyframes, but that does not establish safe arbitrary text replacement. Word entries do not provide a proven stable persistent ID.

**Proposed native algorithm.**

1. Read the clip, its word records, indexed styles, word effects and animation/keyframe references at the expected revision. Preserve the original snapshot for undo. Validate text/word alignment before editing.
2. Segment old and new text using a versioned Unicode-aware policy. Preserve grapheme clusters, punctuation and spacing. Use language-aware segmentation for scripts without whitespace boundaries. Define offsets in native Unicode terms and convert explicitly from UI UTF-16 offsets where needed.
3. Match unchanged spans with deterministic sequence alignment. Resolve repeated tokens using surrounding anchors and a documented tie rule. Record old-to-new correspondence before changing any indexed data.
4. For an unambiguous one-to-one substitution or punctuation edit between stable anchors, retain the word’s timing, style, effects and animation references. For split/merge operations, preserve provenance and use an explicit timing/style policy. Do not silently transfer a conflicting style from one word to another.
5. Assign genuinely inserted words new metadata and bounded timing according to the caption policy. Plain text clips need no invented speech timing. If timing cannot be allocated without changing neighboring authored timings, return a conflict or an explicit proposed adjustment.
6. Remap every word-indexed property and animation reference through the correspondence. Include colors, font family/weight/style, shadows, glows, strokes/outlines, word effects and any existing legacy maps. Audit §E/panels/utils/per-word-effects.ts§ and native word resolution for the complete field list. Preserve unknown metadata where its association is known.
7. Validate bounds, ordering, references and keyframe targets. If a removed or ambiguous word has attached authored animation or transitions, return a preservation conflict with affected items. Require an explicit resolution for destructive changes. Commit the complete result in one fenced operation.

No new permanent word-ID schema is required for the first implementation. If stable IDs are needed across operations, define a versioned migration and preserve compatibility with index-based projects before adopting them.

| Example | Expected result |
|---|---|
| “go go home” → “go home” | Use context and deterministic matching. If the two “go” entries have distinct authored styles and identity is ambiguous, return a conflict instead of guessing. |
| “hello” → “hello!” | Preserve the original word’s timing and styling when punctuation attachment is unambiguous. |
| One word → two words | Keep the original interval as the allowed span, apply the declared split policy, and report incompatible per-word effects. |
| Combining marks, emoji or non-space scripts | Never split a grapheme cluster. Test Japanese and Thai segmentation and bidirectional text with stable logical indexing. |
| Delete an animated word | Report the affected animation and require an explicit resolution. Undo must restore the complete prior state. |

Regrouping must also remap indexed word properties when captions are split or joined. Existing transition retargeting and keyframe partitioning remain in the native planner. Test a transition anchored inside a proposed split, differing source styles, and repeated edits followed by undo/redo.

# 7. Shared native capabilities and boundaries

The three panels should share the existing native model.

| Capability | Single owner | Existing implementation | Required extension |
|---|---|---|---|
| Project state | Native store | `octavius-app` | None structurally |
| Clip identity | Native project model | `octavius-core` | Stronger semantic edit mapping |
| Effect identity | Applied-effect instances | Native clip state | Preserve through stack operations |
| Effect validation | Native effect domain | Partial | Canonical schemas and validation |
| Caption timing | Native caption planner | Partial | Import planning |
| Caption regrouping | `C/reducer/captions.rs` | Existing | Complete preservation contracts |
| Text editing | Native clip mutation | Existing primitives | Structural text replacement |
| Font resolution | Native font store | Existing | Stable identity and diagnostics |
| Typography | Native evaluation | Existing | Verify shaping and fallback |
| Keyframes | Native project and evaluator | Existing | Validate typed updates |
| Transitions | Native transition model | Existing | Safe retargeting |
| Render evaluation | Native evaluation | Existing | Verify shared behavior |
| History | Native store | Existing | Gesture-level atomicity |
| IPC | Existing Tauri bridge | Existing | Reuse fenced commands |
| Persistence | Native project serialization | Existing | Version-aware migration tests |

### Boundary rule

The UI may calculate temporary pointer geometry and display values.

It should not independently decide the final committed result of domain operations.

---

# 8. Native API and data-contract design

## 8.1 Reuse existing contracts

The current repository already defines

`A/dispatch_fenced.rs:24–94`

~~~rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash,
         Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionFence {
    pub epoch: Uuid,
    pub revision: u64,
}
~~~

Existing `TransactionReceipt` contains

~~~rust
pub struct TransactionReceipt {
    pub transaction: Uuid,
    pub command_tag: String,
    pub payload_digest: u64,
    pub base: RevisionFence,
    pub result: Option<RevisionFence>,
    pub outcome: ReceiptOutcome,
    pub id_mappings: Vec<IdMapping>,
}
~~~

These are existing repository structures.

**Do not introduce a competing revision or receipt system.**

## 8.2 Existing native dispatch

`T/commands/dispatch.rs:881–905`

Existing response

~~~rust
pub(crate) struct FencedDispatchResponse {
    pub applied: bool,
    pub fence: RevisionFence,
    pub receipt: TransactionReceipt,
    pub changed: Vec<String>,
}
~~~

The actual source uses fully qualified type paths.

The registered command is

~~~text
octavius_dispatch_batch_fenced
~~~

Its payload contains

~~~text
transactionId
expectedFence
commands
scopeId
~~~

The existing single-command equivalent is

~~~text
octavius_dispatch_fenced
~~~

Use these command boundaries for committed domain edits.

## 8.3 Proposed capability A — Effect definitions

**Proposed location**

~~~text
C/effects/
~~~

Before creating this module, inspect existing model and registry definitions and place the functionality alongside the existing authoritative effect model.

**Proposed functions**

~~~rust
// Design pseudocode. Names are proposed.

fn effect_definition(
    kind: &str
) -> Result<EffectDefinition, EffectError>;

fn validate_effect_update(
    effect: &AppliedEffect,
    patch: &serde_json::Value
) -> Result<ValidatedEffectUpdate, EffectError>;
~~~

### Input

- Effect kind.
- Existing effect instance.
- Parameter patch.

### Output

- Canonical definition.
- Validated parameter patch.
- Structured validation failure.

### Validation

- Supported kind.
- Valid parameter paths.
- Finite numeric values.
- Allowed ranges.
- Enum membership.
- Valid nested values.
- Animation eligibility.
- Compatibility fields.

### Wiring

Extend existing `ApplyEffect` and `UpdateEffect` reducer branches.

A separate Tauri command for every parameter is unnecessary.

Expose read-only definitions through the existing project/native capability boundary if no suitable metadata endpoint exists.

## 8.4 Proposed capability B — Effect stack operations

Reuse

- `ApplyEffect`
- `RemoveEffect`
- `UpdateEffect`
- `ToggleEffect`
- `UpdateClip`

For reordering, extend the command model only if array replacement cannot meet concurrency and identity requirements.

Proposed semantic payload

~~~json
{
  "type": "MOVE_EFFECT",
  "payload": {
    "clipId": "clip-1",
    "effectId": "effect-2",
    "beforeEffectId": "effect-1"
  }
}
~~~

**Proposed command, not currently verified as registered.**

A move must preserve

- Instance ID.
- Parameters.
- Enabled state.
- Keyframes.
- Mask references.
- Other stack members.

No renderer operation should occur inside the UI.

## 8.5 Proposed capability C — Animated parameter commit

Reuse existing

~~~text
UPDATE_EFFECT
SET_KEYFRAME_TRACK
SET_KEYFRAME_TRACKS
~~~

A fenced batch should contain the effect update and necessary keyframe mutation.

Required behavior

- One revision boundary.
- One undo step.
- Validate the entire batch.
- Reject stale clip/effect identity.
- Preserve typed keyframe values.
- No partially committed parameter/keyframe pair.

Use the existing fenced batch for a completed gesture. A live edit scope has separate conflict and cancellation semantics described in section 8.10.

## 8.6 Proposed capability D — Native caption import

**Proposed location**

~~~text
C/reducer/captions/import_plan.rs
~~~

**Proposed Rust function**

~~~rust
// Design pseudocode. Uses existing project and command models.

fn plan_caption_import(
    project: &Project,
    request: &CaptionImportRequest,
) -> Result<CaptionImportPlan, CaptionImportError>;
~~~

The plan should contain existing `EditorCommand` values or native equivalent mutation operations.

### Proposed request fields

~~~typescript
interface CaptionImportRequest {
  cues: Array<{
    startMs: number;
    endMs: number;
    text: string;
  }>;
  format: "srt" | "vtt";
  sourceName: string;
  offsetMs: number;
  targetTrackId: string | null;
  minDurationMs: number;
  gapMs: number;
  style: CaptionStyleReference;
}
~~~

This is a proposed DTO, not an existing exported interface.

`CaptionStyleReference` should reuse the existing style representation where possible.

### Output

- Created caption IDs.
- Destination track ID.
- Timing adjustments.
- Warnings for adjusted cues.
- Existing transaction receipt.

### Validation

- Finite times.
- Valid cue order after normalization.
- Valid track.
- Locked-track enforcement.
- Bounded input size.
- Supported format provenance.
- Valid style values.

### Cancellation

Planning may be cancelled before commit.

A committed import cannot be cancelled through an unrelated job cancellation.

Undo must reverse the completed import as one operation.

## 8.7 Proposed capability E — Native regrouping

Extend existing

`C/reducer/captions.rs::regroup`

Do not create a second regrouping engine.

Replace the authoritative dependency on frontend `wordWidths` with a native layout policy.

Proposed conceptual request

~~~json
{
  "type": "REGROUP_CAPTIONS",
  "payload": {
    "clipIds": ["caption-1", "caption-2"],
    "mode": "linesPerCaption",
    "linesPerCaption": 2
  }
}
~~~

The existing command currently supports `wordWidths`, `spaceWidth` and `maxWidth`.

Those fields must remain compatible during migration.

Native measurement should derive committed widths from resolved fonts and clip styles.

The planner must return or expose replacement ID mappings through the existing transaction machinery where appropriate.

## 8.8 Proposed capability F — Native text replacement

**Proposed location**

~~~text
C/reducer/text.rs
~~~

Reuse existing clip models.

Add a semantic operation for structural text changes.

Required input

~~~text
clip ID
new text
optional edit range
preservation policy
~~~

Required behavior

- Validate text clip type.
- Preserve unaffected formatting.
- Remap word-indexed properties.
- Preserve valid caption timing.
- Reject ambiguous timing changes when necessary.
- Keep unrelated animation intact.
- Use existing transaction receipts.

A simple style patch should not invoke this operation.

## 8.9 Proposed capability G — Native layout query

**Proposed location**

~~~text
V/typography_eval/
~~~

Expose a read-only layout query through a small Tauri command if no suitable existing query can be reused.

Required input

- Clip ID or bounded draft style.
- Project fence.
- Requested time.
- Layout dimensions.

Required output

- Resolved font identity.
- Layout bounds.
- Line boundaries.
- Word/cluster mapping.
- Missing-font warnings.

Do not return glyph bitmaps or complete project snapshots for ordinary panel feedback.

Cache by content, style, resolved font identity and layout constraints.

Queries must not mutate project history.

---

## 8.10 Transaction contract and proof obligations

**Source evidence.** §A/dispatch_fenced.rs::dispatch_batch_fenced§ checks the receipt for the same transaction ID, payload digest and base fence, rejects ID reuse with a different payload, checks the current fence and lineage, and refuses an open legacy batch. It rejects history navigation, clipboard and lifecycle commands before starting the batch. It begins a batch, dispatches commands until one returns false, then ends the batch or cancels it and restores revision, lineage revision, audio revision and changed-slice bookkeeping. §T/commands/dispatch.rs§ holds the editor-store lock during dispatch. §A/dispatch.rs§ contains batch/history snapshot behavior. This is source-level evidence of rollback for a failed command under the lock. It does not prove all domain-invalid values return failure.

**Required contract.** Validate the complete domain operation against the fenced state. Prefer one fenced batch for a committed gesture, including its keyframe update. A successful batch creates one undo step when state changes. A rejected command must restore project content, history and all relevant revision counters. Audit commands that can return true without changing state, and distinguish a committed no-change result from a mutation. Reject unsupported side effects before execution. Validate invalid keyframe values and references before committing.

| Scenario | Required verification |
|---|---|
| First command succeeds, second fails | Assert project, history, revision, audio revision and lineage equal the pre-batch state. No preview invalidation or audio side effect should escape a rejected batch. Check the receipt and retry behavior. |
| Invalid keyframe value | Exercise malformed, nonfinite, out-of-range and wrong-target keyframes through the real reducer path. Confirm whether rejection is explicit. Add validation if a reducer currently accepts an invalid value or silently skips it. |
| Concurrent revision change | A stale base fence fails before mutation. The store lock serializes writes during the batch. A competing edit after commit receives a new revision. Verify with competing calls. |
| Cancellation during batch | The current locked batch is not interruptible mid-dispatch. Cancellation must wait for its outcome. A timeout or cancellation of the UI request does not prove native rollback. If interruptible work is needed, plan off-lock and recheck the fence before the short commit. |
| Timeout after execution | Query §octavius_transaction_status§ using the original ID. A matching receipt permits reconciliation; retry only with the same ID, payload and base where supported. Receipts are bounded and can be lost on restart. An unknown outcome requires state reconciliation before another edit. |
| Undo/redo | Verify one history entry for a changed batch, none for failure, and exact restoration of content including keyframes, transitions and IDs. Test no-change batches separately. |

### Scoped editing and isolation

§A/dispatch_fenced.rs::begin_edit_scope§ snapshots project and history. Scoped batches advance the scope’s fence after successful commits. §finish_edit_scope§ refuses to restore when a foreign revision or an open legacy batch is detected. It removes the scope and returns an error in those cases. Already committed scoped edits remain. With no conflict, cancellation restores the snapshot while preserving current UI state and advances the revision; a scope commit groups history and advances the revision. A failed atomic batch has different revision behavior.

Use local UI drafts for transient drags when possible. For live native updates, use existing scoped operations only with their documented conflict behavior. On conflict, stop the gesture, refresh state and inform the user that prior applied edits remain. Never restore a whole-project snapshot over another edit. Test foreign content changes, persistent UI changes, an open legacy batch, project replacement and repeated finish calls. The existing tests in §A/dispatch_fenced.rs§ are source evidence and must be run and extended during implementation.

## 8.11 Effect definitions and renderer support reconciliation

The existing catalog and native components have different responsibilities. §E/engine/adjustment-effects.ts§ contains compatibility mapping, the frontend effect catalogs contain labels/defaults/presets, §V/effect_domain.rs§ classifies effect kinds, and §V/feature_registry.rs§ describes feature coverage. Classification and feature coverage do not establish complete parameter schemas or executable support. Inspect §V/effect_eval.rs§ and the actual renderer/audio consumers for each kind.

Create a reconciliation matrix before adding a native registry. For each kind record its stable ID, domain, parameter names/types/units/defaults/ranges, keyframe eligibility, presets, compatibility aliases, evaluator, renderer or audio processor, and preview/export support. Include unsupported and unknown kinds. Resolve conflicts against existing saved projects and actual evaluator behavior with explicit migration tests.

Choose one native source for machine-readable semantics in a dependency-safe shared module. Reuse existing definitions where possible and have evaluators and validation consume them. Expose the necessary metadata to the UI through the existing native boundary or generated bindings. React may own labels, categories and presentation. Avoid maintaining an independently authoritative TS schema or a second Rust registry. Presets should reference validated parameters and retain version compatibility.

A kind is executable only after its validation and real processing path are verified. Unsupported saved effects must round-trip without data loss and produce an explicit capability warning when rendering is requested.

# 9. Frontend-to-native wiring design

## 9.1 Effect Controls

Current

~~~text
AppliedEffectRow
 → applyParamChanges
 → UPDATE_EFFECT
 → dispatch facade
 → native reducer
~~~

Target

~~~text
AppliedEffectRow
 → bounded parameter intent
 → existing native command
 → native validation
 → native mutation
 → receipt
 → projection refresh
~~~

### Proposed frontend example

This uses the existing command style.

~~~typescript
import { dispatchEditorCommand } from "../../bridge/dispatch-facade";

async function updateEffectParameter(
  clipId: string,
  effectId: string,
  params: Record<string, unknown>,
) {
  return dispatchEditorCommand({
    type: "UPDATE_EFFECT",
    payload: {
      clipId,
      effectId,
      params,
    },
  });
}
~~~

This is an illustrative use of the existing bridge.

It should not become an additional independent dispatch layer.

## 9.2 Gesture handling

Reuse

`E/engine/effect-param-coalescer.ts`

Relevant symbols

- `EffectParamCoalescer`
- `EffectParamGesture`
- `MAX_PENDING_EFFECT_PARAMS`

Existing maximum pending parameter count

~~~typescript
export const MAX_PENDING_EFFECT_PARAMS = 256;
~~~

### Required gesture contract

- Pointer movement updates local control feedback immediately.
- Intermediate native updates are bounded.
- Newer values supersede older pending values for the same property.
- Final pointer release flushes the latest value.
- One completed gesture produces one undo entry.
- Cancellation affects only the gesture that owns the scope.
- Late responses cannot restore an older value.

Do not require a blocking native round trip for every pointer movement.

## 9.3 Subtitle import

Current

~~~text
parse → normalize → create clips → dispatch batch
~~~

Target

~~~text
parse → native import request → native plan and commit
      → receipt → select created captions
~~~

Keep

- `caption-file-import.ts`
- File selection.
- Import error presentation.
- Progress and cancellation UI.

Replace

- Authoritative timing calculations in `caption-import-adapter.ts`.
- Frontend clip construction for committed imports.
- Frontend track-placement decisions that must be authoritative.

Retain compatibility helpers until all generation and import callers migrate.

## 9.4 Text editing

Use local editing buffers.

For typing

1. Maintain the current input string locally.
2. Apply immediate selection and composition feedback.
3. Coalesce committed text changes.
4. Send semantic text replacement where structural mapping is required.
5. Reconcile native results.
6. Preserve caret position where possible.

IME composition must not be committed as an independent edit for every intermediate composition event.

Existing source

`E/panels/utils/text-composition.ts`

The UI should continue to own input composition and selection behavior.

## 9.5 AI and contextual callers

The same native validation must apply to

- `E/ai/tools/effects-tools.ts`
- `E/ai/tools/text-tools.ts`
- `E/ai/tools/caption-tools.ts`
- `E/ai/tools/keyframe-tools.ts`
- Context menus.
- Keyboard shortcuts.
- Timeline creation tools.
- Preset application.

Panel-only validation is insufficient.

Every caller must converge on the same native domain rules.

---

# 10. State ownership and revision flow

## 10.1 State ownership matrix

| State | Frontend | Rust | Rule |
|---|---|---|---|
| Panel visibility | Yes | No | UI state |
| Selected tab | Yes | No | UI state |
| Active control | Yes | No | UI state |
| Clip selection | Local projection | Canonical clip identities | Selection must reference valid IDs |
| Slider draft | Yes | No | Temporary |
| Effect parameters | Projection | Yes | Native commit |
| Effect order | Projection | Yes | Native stack |
| Effect enabled state | Projection | Yes | Native commit |
| Adjustment values | Derived | Yes | Resolve from canonical effect |
| Caption text | Editing buffer | Yes | Native committed value |
| Caption timing | Projection | Yes | Native policy |
| Word timing | Projection | Yes | Native validated |
| Caption grouping | Preview | Yes | Native commit |
| Word styles | Projection | Yes | Native canonical data |
| Font selection UI | Yes | Resolution | Native resolved face |
| Text layout | Visual feedback | Yes | Native committed layout |
| Keyframe selection | Yes | No | UI state |
| Keyframe data | Projection | Yes | Native tracks |
| Interpolation | Display | Yes | Native evaluation |
| Transition endpoints | Projection | Yes | Native relationships |
| Undo history | Display | Yes | Native history |
| Project serialization | No | Yes | Native persistence |
| Rendered frame | Display | Yes | Native processing |
| Export | Settings UI | Yes | Native render/encode |

## 10.2 Revision flow

~~~mermaid
sequenceDiagram
    participant UI
    participant Bridge
    participant Store as Native store
    participant Mirror as UI projection

    UI->>Bridge: Edit against revision R
    Bridge->>Store: Transaction ID + fence R
    alt Valid edit
        Store->>Store: Validate and commit
        Store-->>Bridge: Receipt + revision R+1
        Bridge->>Mirror: Refresh affected projection
    else Stale revision
        Store-->>Bridge: Rejected
        Bridge->>Mirror: Refresh authoritative state
        Mirror-->>UI: Display current values
    else Unknown transport outcome
        Bridge->>Store: Transaction status lookup
        Store-->>Bridge: Existing receipt or unknown
    end
~~~

## 10.3 Optimistic updates

Keep optimistic values in interaction state.

Do not mutate an independent project model.

A draft should be associated with

- Clip ID.
- Effect ID or text field.
- Gesture identity.
- Project epoch.
- Expected revision.

When native state arrives, reconcile the draft only if it still belongs to the same operation.

## 10.4 Rejected commands

On rejection

1. Preserve the native project.
2. Remove the rejected draft.
3. Refresh affected projection state.
4. Present an actionable error.
5. Keep the user's editable input where possible.

Do not silently display a value that Rust rejected.

## 10.5 Stale responses

`E/bridge/native-content-driver.ts:570–630`

The existing batch path validates receipt transaction identity and base fence.

Extend testing for

- Project switch during a drag.
- Late receipt after undo.
- Two controls changing one effect.
- Native job completion after project replacement.
- Transaction ID reuse with a different payload.

## 10.6 Undo and redo

Native history remains authoritative.

Use existing

- `octavius_edit_scope_begin`
- `octavius_edit_scope_finish`
- Fenced batch dispatch.
- Native history commands.

Avoid global cancellation of unrelated edits.

An operation's cancellation should affect only its own scope.

## 10.7 Project replacement

The existing facade blocks commands during project replacement.

Preserve that barrier.

Invalidate

- Pending panel drafts.
- Outstanding layout queries.
- Gesture tokens.
- Caption import plans.
- Font resolution results tied to the old project.

A stale callback must never mutate the newly opened project.

---

# 11. Storage and resource ownership

## 11.1 Fonts

Native font files should be shared by resolved identity.

Avoid duplicating font bytes per clip.

Use bounded caches for

- Font metadata.
- Parsed faces.
- Shaping results.
- Layout results.

The cache key must include the resolved face identity.

## 11.2 Text layout

Recommended key inputs

~~~text
text content
style
font identity
layout width
line spacing
letter spacing
direction
variation axes
~~~

Invalidate on relevant changes only.

A color change should not force reshaping when geometry remains unchanged.

## 11.3 Effect parameters

Store parameters once in the canonical applied-effect instance.

Adjustment UI values should be derived.

Avoid

- Independent effect parameter stores.
- Full stack copies per pointer event.
- Per-frame full project serialization.

## 11.4 Caption storage

Store

- Caption text.
- Word timing.
- Style references or canonical style fields.
- Source provenance.
- Animation and transition references.

Do not persist temporary grouping measurements as authoritative project data.

## 11.5 History memory

Use native history facilities.

Large caption imports should create one transaction.

Measure memory consumption for

- 100 captions.
- 1,000 captions.
- 10,000 captions.

These are proposed benchmark fixtures, not measured limits.

Determine whether native history copies entire affected structures or stores smaller changes before optimizing.

## 11.6 Temporary job resources

Import and generation jobs should release

- Temporary cue buffers.
- Font measurement requests.
- Temporary audio decode buffers.
- Cancelled job results.

Cancellation must not delete committed project assets.

---

## 11.7 Portable font assets and lifecycle

**Existing evidence.** §R/fonts.rs§ builds a native font store, and §V/text_renderer/font_store.rs§ uses font bytes with Rustybuzz shaping. §E/utils/fonts.ts§ loads browser fonts. These paths do not establish portable project font embedding or license enforcement. A family name or fingerprint alone cannot make a face available on another machine.

**Proposed lifecycle.**

1. Resolve the selected face to a stable content fingerprint, face index and variation axes. Record the family/style for display and the resolution policy for fallback. Validate actual bytes when loading a referenced asset.
2. For project fonts, support a manifest referencing project-managed assets or an external font reference. Bundle font bytes only when the license permits embedding and redistribution. For restricted or unknown rights, retain a reference and request local installation or relinking. Do not automatically copy system fonts.
3. On open, resolve project assets, then permitted installed faces by fingerprint. Detect missing or changed files. Offer relinking or an explicit fallback choice and record the resolved face and warning. Avoid silently accepting a different font with the same family name.
4. Preview and export must use the same resolved face bytes, index, axes and fallback chain for a given project revision. Include per-script fallback and missing-glyph checks. Freeze the resolution for an export job and invalidate layout caches when resolution changes.
5. Save manifests and allowed assets through the existing project asset lifecycle. Handle project duplication, packaging, relinking and deletion without removing assets still referenced by another clip. Bound font and layout caches. Validate asset paths and content on load.

Test opening offline on another machine, a missing font, a same-name different font, a restricted font, a collection face and variable axes. Verify save/reopen idempotence and native preview/export consistency. Asset bundling and license handling are proposed capabilities and require implementation evidence.

# 12. Compatibility and migration strategy

## 12.1 Effect compatibility

### Existing representation

~~~json
{
  "details": {
    "brightness": 125
  },
  "appliedEffects": [
    {
      "id": "brightness_example",
      "kind": "brightness",
      "params": {
        "brightness": 125
      },
      "enabled": true
    }
  ]
}
~~~

This is an illustrative representation consistent with the adjustment mapping.

### Target ownership

The native applied-effect instance owns the committed value.

The quick adjustment control resolves its display value from that instance.

### Migration rules

- Existing canonical instance wins where its ownership is unambiguous.
- Legacy detail-only adjustment requires an explicit conversion.
- Preserve IDs where already present.
- Preserve unrelated same-kind effects.
- Preserve effect order.
- Do not invent new ownership for generic effects.

Conflicting legacy data needs a documented precedence rule based on historical rendering behavior.

## 12.2 Caption compatibility

Preserve

- Existing `words`.
- Timing source.
- Per-word styles.
- Caption metadata.
- Track IDs.
- Keyframe references.
- Transition references.

Do not rewrite synthetic timings into supposedly aligned timings.

Retain the distinction between

~~~text
authored
synthetic
aligned
~~~

Map existing values without claiming these are the exact current enum names.

## 12.3 Text compatibility

Existing projects may use

- Family names.
- Font URLs.
- Legacy text effects.
- Per-word override maps.
- Legacy stroke fields.

Native resolution should interpret these through compatibility adapters.

New font identity information should supplement existing projects without changing visual output silently.

## 12.4 Version-aware migration

Migration should be

1. Read old project.
2. Validate schema version.
3. Resolve known legacy fields.
4. Build a migration plan.
5. Validate references.
6. Apply atomically.
7. Record migration version.
8. Save only through the native persistence path.

An interrupted migration must leave the original project recoverable.

## 12.5 Idempotence

Running migration twice should not

- Duplicate effects.
- Generate additional caption clips.
- Recreate keyframe tracks.
- Change transition IDs.
- Repeatedly alter timing.

## 12.6 Unsupported content

Unknown effects and fonts must remain representable.

Report unsupported behavior.

Do not discard data to make a project fit the new schema.

---

# 13. Performance and IPC considerations

## 13.1 Effect interaction

Current coalescing is already implemented.

Extend it only where measurements show excessive traffic.

Measure

- Commands per gesture.
- Bytes per command.
- Native queue wait.
- Native validation time.
- Projection update time.
- UI render time.

## 13.2 Caption imports

Avoid transferring a complete project.

Send parsed cues once.

Native code should perform normalization and return compact results.

For large imports, plan off the UI thread and commit under a revision fence.

If the project changed during planning, revalidate or reject the plan.

## 13.3 Text editing

Avoid sending all clip data on every keystroke.

Use bounded text changes and targeted projection refreshes.

Retain local composition feedback.

## 13.4 Layout measurement

Do not request native layout for every pointer event.

Recommended behavior

- Immediate local handles.
- Coalesced layout requests.
- Native results tagged by request identity.
- Discard stale responses.
- Final native layout at commit.

## 13.5 Preview invalidation

Invalidate only affected content where existing native infrastructure supports it.

Relevant source

`E/render/preview-cache/invalidate-rules/`

Native invalidation behavior must be checked alongside the native dispatch implementation.

Do not add another independent cache invalidation system.

## 13.6 Measurement requirement

No latency, RAM or bundle-size improvement is claimed.

The baseline must include comparable desktop sessions with identical

- Project.
- Media.
- Fonts.
- Hardware.
- Build mode.
- Preview quality.
- Panel visibility.

---


# 14. File-level disposition matrix

## 14.1 Effect Controls

| File | Current responsibility | Action | Verification |
|---|---|---|---|
| `E/panels/effect-controls-panel.tsx` | UI controls and property rows | Retain UI | Interaction tests |
| `E/panels/effect-controls/effect-controls-inner.tsx` | Selection and control composition | Retain | Multi-selection |
| `E/panels/effect-controls/applied-effect-row.tsx` | Parameter edits and animation | Refactor | Atomic animated updates |
| `E/panels/effect-controls/sections/applied-effects-section.tsx` | Stack order and context actions | Refactor | Reorder identity |
| `E/engine/adjustment-effects.ts` | Adjustment mapping | Replace authoritative mapping | Legacy fixtures |
| `E/engine/effect-param-coalescer.ts` | Bounded gesture updates | Retain and extend | Cancellation and ordering |
| `E/data/video-effects/` | Effect metadata | Retain presentation metadata | Schema parity |
| `E/data/audio-effects/` | Audio metadata | Retain presentation metadata | Audio parameter parity |
| `C/commands.rs` | Command definitions | Extend selectively | Serialization |
| `C/reducer/reduce.rs` | Native effect mutation | Extend validation | Invalid patches |
| `V/effect_domain.rs` | Domain classification | Reuse | Unknown kinds |
| `V/effect_eval.rs` | Evaluated effects | Reuse | Animated values |
| `V/feature_registry.rs` | Coverage | Reuse | Unsupported features |

## 14.2 Captions

| File | Current responsibility | Action | Verification |
|---|---|---|---|
| `E/panels/subtitle-panel.tsx` | Selection and tabs | Retain | Selection scope |
| `E/panels/subtitle-edit-panel.tsx` | Caption and word edits | Refactor domain writes | Word maps |
| `E/panels/utils/caption-targets.ts` | Target selection | Retain UI | Multi-select |
| `E/captions/caption-file-import.ts` | SRT/VTT parsing | Retain | Parsing fixtures |
| `E/captions/caption-import-adapter.ts` | Timing and word synthesis | Replace committed planning | Import parity |
| `E/captions/caption-import-command.ts` | Clip planning | Replace with native planning | Track placement |
| `E/captions/caption-clip-factory.ts` | Clip construction | Retain compatibility until migrated | Style parity |
| `E/captions/caption-timeline.ts` | Timing policy | Migrate authoritative functions | Timing fixtures |
| `E/hooks/use-caption-import.ts` | UI orchestration | Refactor | Cancellation |
| `E/control-item/common/caption-words.tsx` | Grouping UI and measurement | Retain UI, remove committed measurement after parity | Native line layout |
| `E/control-item/common/caption-words-edit.ts` | Edit intent classification | Retain UI | In-place versus restructure |
| `E/bridge/native-captions-client.ts` | Native generation | Extend only as needed | Job lifecycle |
| `C/reducer/captions.rs` | Native regroup | Extend | Preservation |
| `C/reducer/keyframes.rs` | Keyframe partition | Reuse | Curve fidelity |
| `C/reducer/transition_retarget.rs` | Endpoint mapping | Reuse | Transition preservation |
| `C/reducer/text.rs` | Native clip defaults | Extend | Creation parity |

## 14.3 Text and typography

| File | Current responsibility | Action | Verification |
|---|---|---|---|
| `E/panels/text-properties-panel.tsx` | Text panel | Retain | Multi-edit |
| `E/panels/components/text-section.tsx` | Text and font UI | Refactor structural commits | IME and font selection |
| `E/panels/components/format-section.tsx` | Formatting | Retain controls | Style parity |
| `E/panels/utils/text-composition.ts` | Editing composition | Retain UI | Composition |
| `E/panels/utils/per-word-effects.ts` | Word style operations | Split UI and authoritative rules | Word remapping |
| `E/utils/fonts.ts` | Browser font loading | Retain UI | Font loading |
| `V/typography_eval/builder.rs` | Layout construction | Extend | Script shaping |
| `V/typography_eval/layout.rs` | Layout | Reuse/extend | Line breaks |
| `V/typography_eval/word_box.rs` | Style interpretation | Reuse | Legacy styles |
| `V/text_render_ir/builder.rs` | Text IR | Reuse | IR coverage |
| `V/text_renderer/font_store.rs` | Font shaping | Extend where necessary | Font fixtures |
| `V/word_animation.rs` | Word animation | Reuse | Time evaluation |
| `R/fonts.rs` | Font loading | Extend identity contract | Reopen parity |

## 14.4 Shared infrastructure

| File | Action |
|---|---|
| `E/bridge/dispatch-facade.ts` | Retain and extend domain error handling |
| `E/bridge/native-content-driver.ts` | Retain fenced transport |
| `E/bridge/native-authority-hydrate.ts` | Retain projection |
| `E/bridge/native-authority.ts` | Retain revision authority |
| `E/store/use-keyframe-store.ts` | Retain projection, reduce authoritative sampling |
| `E/engine/keyframe-engine/part_01.ts` | Retain interaction functions, migrate duplicated evaluation |
| `E/engine/keyframe-engine/part_02.ts` | Review source-time evaluation |
| `C/command_registry.rs` | Extend command metadata for new operations |
| `A/dispatch_fenced.rs` | Reuse transaction ownership |
| `T/commands/dispatch.rs` | Reuse native IPC |
| `T/app.rs` | Register only genuinely new endpoints |
| `S/native-effect-contract.test.ts` | Extend contract coverage |
| `S/native-captions-contract.test.ts` | Extend import/regroup coverage |
| `S/text-native-dispatch-contract.test.ts` | Preserve and extend |
| `S/font-contract.test.ts` | Extend font identity cases |
| `S/keyframe-segment-golden.test.ts` | Preserve differential coverage |

### Removal policy

No React panel is a removal candidate.

Remove individual authoritative helpers only after all callers, including AI tools and compatibility paths, have migrated.

---

## 14.5 Property-to-renderer traceability

The following is a source crosswalk and a set of verification tasks. “Trace pending” means the complete UI-to-render path has not been demonstrated. Record actual serialized values, native command and renderer output in fixtures before marking a row qualified.

| UI control | Stored property and mutation | Evaluation and rendering evidence | Qualification |
|---|---|---|---|
| Motion position, scale, rotation, anchor | Transform x/y, scaleX/scaleY, rotate, anchorX/anchorY via clip updates | §V/clip_eval/transform.rs§ → native compositing | Trace pending for UI keyframe aliases, coordinate units and anchors. Compare output at fixed frame indices. |
| Opacity and blend | Transform opacity, details blend mode and masks via clip updates | §V/clip_eval/compositing.rs§ → §R/timeline/composite/media.rs§ and compositing | Test normalized opacity, blend modes, masks and transition interaction. |
| Speed and reverse | Clip speed command and clip details | §V/clip_eval/source_time.rs§ → source frame selection | Test static, animated and reverse mapping, source bounds and audio behavior. |
| Blur, brightness, contrast, saturation | Details and applied-effect instances via adjustment compatibility path | §V/effect_domain.rs§ and actual pixel effect evaluator → renderer | Trace pending per kind. Verify units, defaults, order and animation. |
| Volume and pan | Clip audio properties and native audio synchronization | Native audio automation and playback session → audio output/export | Volume is exposed in this panel; pan has other callers. Compare rendered sample levels and live playback. |
| Crop | cropLeft/Right/Top/Bottom in details via clip updates | §V/clip_eval/geometry.rs::evaluate_crop§ → §R/timeline/composite/media.rs§ | Trace pending for percent normalization and keyframes. Test edge sums and transform order. |
| Applied effects | Instance ID, kind, enabled state and parameters via effect commands | Domain classification → kind-specific evaluator → renderer or audio processor | Qualify every supported kind and preserve unsupported instances. Verify reorder and multi-instance behavior. |
| Text font and layout | Text details, font identity, size, alignment and formatting via clip mutation | §V/typography_eval/builder.rs§ → §V/text_render_ir/builder.rs§ → native shaping and painting | Test resolved face, line breaks, shaping, direction and fallback. Compare preview/export using identical inputs. |
| Text color, decoration and transforms | Clip style and transform details | Text render IR → native text painting and compositing | Trace each color, stroke, shadow, glow, alignment and transform field. A stored value alone is insufficient. |
| Per-word style and animation | Word-indexed style/effect maps and animation data | §V/word_resolve.rs§ and §V/word_animation.rs§ → text render IR and painting | Test word remapping, animation at fixed times, split/merge, undo and persistence. |
| Caption timing and transitions | Caption clip display/trim ranges, words, keyframe tracks and transition endpoints | Native caption planner → keyframe/transition evaluation → text rendering | Test fractional rates, boundary transitions and import/regrouping against saved projects. |

For each row, retain a fixture with the UI input, serialized command, committed state, evaluated representation and preview/export result. Record tolerances and unsupported combinations. The preview and export paths must use the same evaluation inputs, including font resolution, frame time and effect order.

# 15. Test and runtime verification matrix

## 15.1 Rust unit tests

| Area | Required cases |
|---|---|
| Effect validation | Unknown kind, invalid path, range, nested value |
| Effect stack | Add, remove, toggle, reorder, duplicate IDs |
| Adjustments | Same-kind generic effects preserved |
| Captions | Short cues, overlap, offset, malformed timing |
| Regroup | Words, lines, time, punctuation, locks |
| Keyframes | Typed values, handles, boundary interpolation |
| Transitions | Entrance, exit, overlap, retarget |
| Text | Replacement, style remapping, word references |
| Fonts | Exact face, fallback, missing font |
| Transactions | Stale fence, duplicate transaction ID |
| History | Undo/redo restores exact state |
| Persistence | Save/reopen and migration idempotence |

## 15.2 Existing frontend tests to inspect and extend

| Test | Intended use |
|---|---|
| `S/native-effect-contract.test.ts` | Native effect wiring |
| `S/native-captions-contract.test.ts` | Caption command contract |
| `S/caption-import-command.test.ts` | Existing import planning behavior |
| `S/caption-import-acceptance.test.ts` | Import acceptance |
| `S/caption-words-edit.test.ts` | In-place versus restructure behavior |
| `S/caption-timeline-build.test.ts` | Existing timing behavior |
| `S/text-native-dispatch-contract.test.ts` | Text mutation routing |
| `S/text-canonical-writers.test.ts` | Text writer consistency |
| `S/text-subsystem-ui-contract.test.ts` | UI preservation |
| `S/font-contract.test.ts` | Font behavior |
| `S/keyframe-segment-golden.test.ts` | Interpolation parity |
| `S/keyframe-typed-roundtrip.test.ts` | Typed animation |
| `S/transition-easing-parity.test.ts` | Transition easing |
| `S/native-edit-scope-contract.test.ts` | Transaction isolation |
| `S/native-persistence-contract.test.ts` | Persistence |

No tests were executed during this planning investigation.

## 15.3 Differential fixture example

Proposed fixture

~~~json
{
  "name": "caption-import-overlap",
  "cues": [
    {
      "startMs": 1000,
      "endMs": 2000,
      "text": "First cue"
    },
    {
      "startMs": 1800,
      "endMs": 2600,
      "text": "Second cue"
    }
  ],
  "policy": {
    "minDurationMs": 1,
    "gapMs": 0
  },
  "expectedRanges": [
    [1000, 1800],
    [1800, 2600]
  ]
}
~~~

This expected result follows the inspected frontend trimming policy.

Native implementation should reproduce it unless an explicitly approved policy change is required.

## 15.4 Typography golden tests

Use fixed font files and record

- Font fingerprint.
- Glyph IDs.
- Cluster mapping.
- Advances.
- Line breaks.
- Layout bounds.
- Raster output.

Compare preview and export using the same project and font assets.

Allow only documented raster differences where rendering backends legitimately differ.

## 15.5 Desktop acceptance campaign

Actual desktop tests must include

1. Add multiple same-kind effects.
2. Reorder while changing parameters.
3. Drag an animated slider rapidly.
4. Undo and redo the entire gesture.
5. Import SRT and VTT.
6. Regroup captions with existing animation.
7. Regroup captions with transitions.
8. Edit individual words.
9. Change text while word styles exist.
10. Select missing fonts.
11. Render multilingual text.
12. Save and reopen.
13. Compare preview and exported frames.
14. Switch projects during pending operations.
15. Cancel imports and generation jobs.

A successful compile is insufficient.

---

## 15.6 Focused qualification gates

These are implementation acceptance tests, not results of this planning review.

- Run native fenced-batch and scope tests, then add failure injection for a valid first edit followed by an invalid keyframe. Assert state, revision, history and external side effects. Exercise timeout/receipt recovery and conflicting scopes.
- Run six-section round trips through actual commands. Test motion aliases, crop units, opacity/blend, audio automation, adjustment compatibility and applied-effect ordering.
- Run timebase fixtures with fractional rates, short cues, VFR source timestamps and retimed/reverse clips. Establish the decoder PTS evidence before marking VFR qualified.
- Run structural text fixtures with duplicate words, punctuation, grapheme clusters, non-space scripts and indexed animations. Confirm conflicts preserve the original project.
- Run portable-font fixtures with licensed assets, restricted/missing fonts and fallback. Compare the resolved face and layout in preview and export.
- Run desktop acceptance with real interactive edits, playback, undo/redo, save/reopen and export. Collect timings and memory measurements before claiming performance gains.

# 16. Failure modes and mitigation

| Hazard | Root cause | Verification | Prevention and failure handling |
|---|---|---|---|
| Two project owners | Direct frontend content writes | Compare native and UI state | Native-only commits, reconcile |
| Duplicate effects | Kind-based identity | Two same-kind effects | Use instance IDs |
| Adjustment drift | Independent detail values | Legacy project fixture | Native canonical mapping |
| Lost parameters | Whole-stack replacement | Concurrent reorder and edit | Semantic move or fenced validation |
| Invalid parameters | Unchecked JSON merge | Invalid nested patch | Native schema validation |
| Timing drift | Different normalization | Overlap fixtures | One native policy |
| Keyframe loss | Naive split | Animated regroup | Native partition and boundary sampling |
| Transition corruption | Deleted endpoint | Transition regroup | Native retarget planning |
| Word style loss | Index changes | Split styled caption | Source-word mapping |
| Speaker loss | Flattened metadata | Speaker-tagged fixture | Preserve provenance |
| Font mismatch | Same name, different bytes | Font fingerprint test | Stable native font identity |
| RTL errors | Incorrect run ordering | Mixed-script fixture | Script-aware layout |
| Stale receipt | Delayed IPC | Artificial response delay | Fence and generation checks |
| Unrelated cancellation | Global batch ownership | Concurrent edits | Scoped transaction ownership |
| Excessive IPC | Per-pointer commits | Measure request rate | Coalescing |
| Excessive memory | Full snapshots and caches | Large project profiling | Bounded caches and targeted refresh |
| Migration corruption | Partial conversion | Interrupt migration | Atomic, versioned migration |
| Preview/export mismatch | Different evaluation inputs | Frame comparison | Shared evaluation and font resolution |
| Broken old projects | Removed legacy fields | Historical fixtures | Preserve adapters |
| UI regression | Removing interaction logic | Desktop gesture tests | Retain React controls |

---

# 17. Dependency graph and implementation sequence

## 17.1 Dependency graph

~~~mermaid
flowchart TD
    A[Shared contracts and baseline fixtures]
    A --> B[Effect validation and stack]
    A --> C[Font identity and typography]
    A --> D[Caption timing planner]
    C --> E[Native caption line grouping]
    D --> F[Caption import commit]
    B --> G[Effect UI wiring]
    C --> H[Text mutation and layout wiring]
    E --> I[Regroup preservation]
    F --> J[Subtitle UI wiring]
    I --> J
    G --> K[Shared desktop acceptance]
    H --> K
    J --> K
    K --> L[Retire obsolete frontend authority]
~~~

## 17.2 Task 1 — Shared contracts

**Objective**

Establish shared validation and revision behavior.

**Files**

- `C/commands.rs`
- `C/command_registry.rs`
- `C/reducer/reduce.rs`
- `A/dispatch_fenced.rs`
- `T/commands/dispatch.rs`
- `E/bridge/dispatch-facade.ts`

**Reuse**

Existing command and receipt infrastructure.

**Output**

Documented domain errors and consistent atomic mutation behavior.

**Acceptance**

Stale and invalid edits leave project state unchanged.

**Rollback**

Keep existing command shapes supported during migration.

## 17.3 Task 2 — Effect definitions and mutation

**Objective**

Make native effect definitions authoritative.

**Files**

- `C/reducer/reduce.rs`
- Native effect model and registry modules
- `V/effect_domain.rs`
- `V/effect_eval.rs`
- `E/engine/adjustment-effects.ts`
- `E/panels/effect-controls/applied-effect-row.tsx`

**Dependencies**

Task 1.

**Output**

Validated effect parameters, stable ordering and adjustment ownership.

**Tests**

Effect stack, invalid values, animation and compatibility.

**Rollback**

Retain legacy adjustment decoding until migration is verified.

## 17.4 Task 3 — Font identity and layout

**Objective**

Establish deterministic typography inputs.

**Files**

- `R/fonts.rs`
- `V/text_renderer/font_store.rs`
- `V/typography_eval/`
- `V/text_render_ir/`

**Dependencies**

Task 1.

**Output**

Resolved font identity and layout contract.

**Tests**

Multilingual shaping, fallback, line breaks.

**Rollback**

Retain existing font references and compatibility resolution.

## 17.5 Task 4 — Caption import planning

**Objective**

Move authoritative import timing and placement into Rust.

**Files**

- New native caption planning module.
- `C/reducer/text.rs`
- `C/reducer/captions.rs`
- `E/captions/caption-import-adapter.ts`
- `E/captions/caption-import-command.ts`
- `E/hooks/use-caption-import.ts`

**Dependencies**

Task 1. Can run alongside effect work.

**Output**

Native validated import operation.

**Tests**

Existing import fixtures plus native differential tests.

**Rollback**

Retain the existing parsing and compatibility planner until parity passes.

## 17.6 Task 5 — Caption regroup preservation

**Objective**

Complete native grouping and metadata preservation.

**Files**

- `C/reducer/captions.rs`
- `C/reducer/keyframes.rs`
- `C/reducer/transition_retarget.rs`
- `E/control-item/common/caption-words.tsx`

**Dependencies**

Tasks 1 and 3.

**Output**

Native measured grouping with preserved animation, transitions and styles.

**Acceptance**

All five worked examples pass.

**Rollback**

Retain the existing width-based command contract until native layout equivalence is established.

## 17.7 Task 6 — Structural text editing

**Objective**

Move authoritative text replacement and word remapping into Rust.

**Files**

- `C/reducer/text.rs`
- `C/reducer/reduce.rs`
- `E/panels/components/text-section.tsx`
- `E/panels/text-properties-panel.tsx`
- `E/panels/utils/per-word-effects.ts`

**Dependencies**

Tasks 1 and 3.

**Output**

Safe native text replacement with style preservation.

**Tests**

IME, word styles, Unicode, animation.

**Rollback**

Keep ordinary text patches supported for operations that do not require structural remapping.

## 17.8 Task 7 — Shared animation integration

**Objective**

Ensure all three panels use the same native evaluation semantics.

**Files**

- `C/reducer/keyframes.rs`
- `V/keyframe_eval.rs`
- `V/animation_eval.rs`
- `V/word_animation.rs`
- `E/engine/keyframe-engine/`
- `E/store/use-keyframe-store.ts`

**Dependencies**

Tasks 2, 5 and 6 for final parity.

**Output**

One committed animation model with responsive UI interaction.

**Tests**

Typed values, curves, retiming and reverse playback.

## 17.9 Task 8 — Desktop qualification

**Objective**

Prove complete interaction and rendering parity.

**Dependencies**

All functional tasks.

**Output**

Desktop evidence, preview/export comparisons and persistence results.

No compatibility removal before this gate.

## 17.10 Task 9 — Remove obsolete authority

**Objective**

Remove only migrated functions.

Potential candidates

- Authoritative timing portions of `caption-timeline.ts`.
- Import planning in `caption-import-command.ts`.
- Browser metrics used for committed caption grouping.
- Independent adjustment synchronization.
- Redundant frontend animation evaluation.

Retain necessary UI and compatibility behavior.

---

# 18. Missing evidence and unresolved decisions

| Question | Current evidence | Required resolution |
|---|---|---|
| Are all catalog effects natively supported? | Partial | Build kind-by-kind coverage table |
| Does every effect have canonical validation? | Not established | Inspect and consolidate schemas |
| Are all adjustment legacy formats known? | Partial | Historical project fixtures |
| Does native regroup preserve every typed curve? | Implementation exists | Differential boundary tests |
| Are speaker identities persisted consistently? | Unverified | Inspect historical data and generation outputs |
| Does native font fallback cover all scripts? | Partial | Fixed-font multilingual tests |
| Are preview/export font bytes identical? | Unverified | Capture resolved face fingerprints |
| Does text replacement preserve all word maps? | Partial | Structural edit fixtures |
| Does every text style reach native rasterization? | Partial | IR consumption and pixel tests |
| Are all source-time mappings equivalent? | Partial | Reverse and variable-speed tests |
| Is native undo isolated across concurrent gestures? | Infrastructure exists | Concurrent desktop tests |
| Are historical projects recoverable after migration interruption? | Unverified | Recovery tests |

### Explicit unresolved design decisions

**Caption identity**

Determine when a regroup retains an original ID and when it creates new IDs.

The policy must be consistent with existing references and native transaction mappings.

**Text tokenization**

Determine how word identity survives punctuation changes, Unicode grapheme changes and multilingual text without spaces.

**Effect compatibility**

Determine precedence when old adjustment details disagree with an owned effect instance.

Use historical rendering evidence.

**Font persistence**

Determine which existing project font fields can carry stable identity without a schema migration.

**Native layout query**

Determine whether an existing native endpoint can expose the required layout metrics before adding a new command.

---

# 19. Final acceptance criteria

The consolidation is complete only when all of the following hold.

## Architecture

- [ ] React retains the complete existing interface.
- [ ] Rust owns committed project mutation.
- [ ] Rust validates effect parameters.
- [ ] Adjustment controls resolve to canonical effect instances.
- [ ] Caption timing and placement have one native owner.
- [ ] Caption regrouping preserves keyframes and transitions.
- [ ] Text replacement preserves applicable formatting.
- [ ] Typography uses a shared native evaluation pipeline.
- [ ] Native font identity is consistent across reopening and rendering.

## Transactions

- [ ] Every committed edit uses native ownership.
- [ ] Invalid operations leave the project unchanged.
- [ ] Stale revisions cannot overwrite newer edits.
- [ ] Gesture cancellation is isolated.
- [ ] Undo/redo restores exact prior state.
- [ ] Project replacement invalidates stale work.

## Rendering

- [ ] Native preview and export evaluate the same committed state.
- [ ] Effect ordering is identical.
- [ ] Animated values agree.
- [ ] Caption line breaks agree.
- [ ] Font fallback is deterministic.
- [ ] Multilingual shaping passes fixtures.

## Desktop experience

- [ ] Effect Controls remain fully interactive.
- [ ] Subtitle editing remains fully interactive.
- [ ] Text editing remains fully interactive.
- [ ] Rapid dragging remains responsive.
- [ ] Text composition works correctly.
- [ ] Existing presets and templates remain usable.
- [ ] Save/reopen preserves visual output.
- [ ] Actual desktop preview/export tests pass.

---

# Final target architecture

~~~mermaid
flowchart TB
    subgraph UI[React / TypeScript]
        EC[Effect Controls]
        SP[Subtitle Panel]
        TP[Text Panel]
        IS[Interaction state]
        PR[Native state projection]
    end

    EC --> B
    SP --> B
    TP --> B
    IS --> B

    B[Existing Tauri command boundary]

    subgraph Native[Rust native editor]
        TX[Revision and transaction ownership]
        PS[Canonical project state]
        EF[Effect validation and evaluation]
        CP[Caption planning and regrouping]
        TY[Typography and font resolution]
        KF[Keyframes and transitions]
        HI[History and persistence]
    end

    B --> TX
    TX --> PS
    PS --> EF
    PS --> CP
    PS --> TY
    PS --> KF
    PS --> HI

    EF --> RE[Native render evaluation]
    CP --> RE
    TY --> RE
    KF --> RE

    RE --> PV[Native preview]
    RE --> EX[Native export]

    TX --> PR
~~~

## Final recommendation

**Complete these three capability layers within the current consolidation.**

The highest-priority engineering dependencies are

1. Native effect validation and canonical adjustment ownership.
2. Native font identity and typography measurement.
3. Native caption import planning and preservation-safe regrouping.
4. Native structural text editing.
5. Shared animation, transaction and rendering verification.

The existing Rust infrastructure provides much of the foundation.

The remaining work should extend that infrastructure through targeted, validated operations while preserving the existing React experience.

**No engine or UI implementation has been started by this planning work. Only this blueprint was revised during the focused review. Tests and desktop qualification remain outstanding.**

