# Octavius Studio Native — Text & Subtitle Native Ownership Implementation Plan

## 1. Objective

Complete the migration of Text and Subtitle editing behavior into Rust while preserving the existing React/TypeScript interface.

- **React/TypeScript** owns interface, input, selection, presentation and interaction.
- **Rust** owns editing rules, canonical project state, validation, formatting, presets, animation, typography, layout, transformations, rendering and history.
- **Tauri IPC** provides typed communication with the native engine.
- **Native preview/export** evaluate the committed project consistently.

This plan covers the complete Text and Subtitle editing surface, shared controls, related native effects and rendering dependencies. Removing TypeScript editing algorithms does not require removing React components. Event handlers, accessibility, drafts and presentation remain in the shell.

## 2. Executive assessment

| Responsibility | Current owner | Target owner |
|---|---|---|
| Text input, IME, cursor | React/browser | React/browser |
| Structural text replacement | Rust | Rust |
| Font picker | React | React |
| Font resolution | Shared | Rust |
| Formatting decisions | Mostly TypeScript | Rust |
| Transform state | Rust | Rust |
| Semantic transform conversion | TypeScript | Rust |
| Per-word edits | TypeScript + Rust storage | Rust |
| Caption layout settings | TypeScript + Rust evaluation | Rust |
| Decorations | TypeScript patches + Rust rendering | Rust |
| Text animation presets | TypeScript + Rust helpers | Rust |
| Caption templates | TypeScript + Rust helpers | Rust |
| Animation evaluation | Rust | Rust |
| Font measurement | Rust | Rust |
| Caption import planning | Rust | Rust |
| Undo/redo and persistence | Native | Native |
| Preview/export | Rust with presentation paths | Shared native semantics |

The existing [native text operations](../rust/engine/crates/octavius-app/src/text_ops.rs) include `set_font`, `apply_animation`, `apply_caption_template`, `update_transform_key`, `update_details_json`, `add_text` and `add_caption`. Reuse these capabilities where appropriate. Their existence alone does not prove the production panels use them or that they enforce the fenced transaction contract.

## 3. Architecture

### Current

~~~text
React / TypeScript
  Input, font picker, formatting controls
  Per-word maps, effect merging, preset construction
  Animation patches, layout settings, linked calculations
       |
       v
Generic UPDATE_CLIP / native commands
       |
       v
Rust project store -> history -> typography/animation evaluation
                                      |
                                      v
                               Native preview/export
~~~

### Target

~~~text
React/TypeScript shell
  Controls · focus · selection · input drafts · accessibility
       |
       v
Typed native intent + revision fence + transaction identity
       |
       v
Rust validation and editing operations
  Typography · word styles · decorations · backgrounds
  Transforms · caption layout · presets · animation
       |
       v
Existing project store -> transaction/history -> changed entities
       |                                      |
       v                                      v
Native evaluation                    Reconciled UI projection
  Fonts · layout · animation
  Text raster · compositing
       |            |
       v            v
    Preview       Export
~~~

### Requirements

1. Preserve the current interface and interaction design.
2. Execute and validate every committed edit in Rust.
3. Eliminate authoritative word-map construction and preset generation in TypeScript.
4. Preserve unrelated properties, timing, keyframes and transitions.
5. Use existing history, revision fencing and transaction infrastructure.
6. Preserve compatibility with existing project files.
7. Share native evaluation semantics between preview and export.
8. Report unsupported capabilities explicitly.
9. Avoid REST endpoints, full-project IPC and unnecessary copies.
10. Keep UI-only selection, drafts and accessibility local.

## 4. Feature inventory and ownership

The [TXT-018 inventory](text-subtitle-workstream/TXT-018_FEATURE_INVENTORY.md) is historical evidence. Recheck every visible control against current source before implementation.

### 4.1 Typography

| Feature | Current behavior | Target |
|---|---|---|
| Text content | Native SET_CLIP_TEXT, local draft | Preserve structural editing |
| Word metadata | Native remapping | Expand compatibility tests |
| Font family and face | TS selection and metadata, native font store | Native face-ID resolution |
| Weight, bold, italic | TS property updates | Native validated typography |
| Underline, strike | TS formatting updates | Native decoration state |
| Size | Generic update | Native validation |
| Alignment and case | Generic updates | Typed native operations |
| Letter/word spacing | TS unit serialization | Numeric native intent, compatible storage |
| Line height | TS conversion | Native validation and evaluation |
| Text mode and line breaks | TS settings | Native layout semantics |
| Font loading | Browser and native | Browser UI loading, native render authority |

### 4.2 Position and transforms

| Feature | Current behavior | Target |
|---|---|---|
| X/Y position | Native transform fields | Preserve and validate |
| Uniform scale | TS percentage conversion and two axis updates | One atomic native operation |
| Independent scale | Native transform fields | Atomic patch |
| Rotation | Native transform | Central validation |
| Anchor X/Y | TS percentage conversion | Native normalization |
| Opacity | Native transform | Native validation and normalization |
| Canvas alignment | UI geometry calculations | Native evaluated bounds |
| Word position/rotation/scale | TS indexed maps | Native targeted word transforms |
| Keyframes | Existing native infrastructure | Atomic transform/keyframe editing |
| Multi-selection | TS loops | One native transaction per gesture |

### 4.3 Color and decorations

| Feature | Current behavior | Target |
|---|---|---|
| Fill color | Generic update | Native color validation |
| Linear/radial gradient, stops, angle | TS builds objects | Native gradient operations |
| Shadow and multiple layers | TS constructs arrays | Native layer operations |
| Glow, spread, intensity | TS constructs settings | Native validation |
| Stroke thickness | TS conversion | Native canonical units |
| Outline | Native render path, legacy representations | Native editing and compatibility |
| Layer enable, removal, ordering | TS merges arrays | Targeted native layer commands |
| Word decorations | TS indexed maps | Native word overrides |
| Reset and inheritance | TS patch construction | Explicit native semantics |

### 4.4 Backgrounds

| Feature | Current behavior | Target |
|---|---|---|
| Enabled, solid color | Generic update | Typed native operation |
| Gradient | TS fields | Native gradient operation |
| Glass tint | Existing native capability | Preserve capability contract |
| True backdrop blur | Unsupported | Separate native compositing decision |
| Opacity | TS percentage conversion | Native normalization |
| Padding X/Y | Generic update | Native validation |
| Linked/individual corners | TS calculates linked fields | Native linked-corner operation |
| Border width/color | Generic update | Native background operation |
| Box shadow | TS patch construction | Native layer operation |
| Per-word background | TS maps | Native targeted override |
| Reset | TS patch composition | Native reset policy |

The [text effect capability contract](../apps/editor-ui/src/features/editor/panels/text-effect-capabilities.ts) explicitly says glass exports as translucent tint and legacy boxBlur has no visual effect. Preserve the serialized value without advertising unsupported blur.

### 4.5 Subtitle-specific features

| Feature | Current behavior | Target |
|---|---|---|
| Caption text | Native structural editing | Preserve |
| Timing and overlap | Native planning | Centralize checks on all edit paths |
| Word timing | Native structures/evaluation | Native targeted edits |
| Word selection | React | Keep local |
| Word font, color, size, opacity | TS builds maps | Native mutation |
| Word transform and decorations | TS builds maps | Native mutation |
| Power/keyword flags | TS replaces word array | Native targeted role operation |
| Straight/break layout | TS constructs settings | Native layout intent |
| Centre/splash, isolate, balance, power size | TS constructs settings | Native layout intent |
| Regrouping | Native measurement plus existing logic | Complete native planning and preservation |
| SRT/VTT | TS parsing, Rust placement | Native parsing if pursuing full native input processing |
| Templates | TS construction and Rust helpers | Native catalog application |
| Caption transitions | Native project infrastructure | Verify preservation during regroup |

### 4.6 Animation

| Feature | Current behavior | Target |
|---|---|---|
| Slide up/down/left/right | TS patch construction | Native preset ID |
| Pop up/down | TS patch construction | Native preset ID |
| Zoom in/out | TS patch construction | Native preset ID |
| Typewriter | TS settings | Native evaluation and settings |
| Spin/flip/rotation | TS settings | Native channel semantics |
| Duration/stagger | Generic update | Native validated settings |
| Impact/motion variability | Generic update | Native validated settings |
| Selected words | TS selection and settings | Native validation |
| Entry/exit/loop/reset | Existing native evaluators, TS assignment | Native operations |
| Legacy names | Native registry/evaluation paths | Compatibility tests |
| Gallery cards | Browser UI animation | Presentation only |

The [native registry](../rust/engine/crates/octavius-core/src/text_animations_registry.rs) contains 12 gallery keys and 61 legacy preset names. Registry membership does not prove correct rendering for every key.

### 4.7 Presets

| Feature | Current behavior | Target |
|---|---|---|
| Text quick styles | TS definitions | Native canonical definitions |
| Decorative text presets | TS composition | Native preset application |
| Caption templates | TS construction and Rust helpers | Native catalog by ID |
| Preview cards | Browser presentation | Native descriptors plus UI presentation |
| Active detection | TS comparisons | Native derived status where semantic |
| Multi-selection | TS loops | Native batch per-target application |
| Reset | TS patch construction | Explicit native reset |

## 5. Source evidence and before/after

### 5.1 Per-word formatting

[subtitle-edit-panel.tsx](../apps/editor-ui/src/features/editor/panels/subtitle-edit-panel.tsx) currently copies and changes indexed maps.

~~~typescript
const mapKey = perWordKeys[key];
const current =
    (details[mapKey] as Record<number, unknown>) ?? {};
const next: Record<number, unknown> = { ...current };

for (const idx of selection.wordIndices) {
    if (mapKey === "wordBackgrounds") {
        const existing = (next[idx] as Record<string, unknown>) ?? {};
        next[idx] = { ...existing, [key]: value };
    } else {
        next[idx] = value;
    }
}
dispatchToAll({ [mapKey]: next });
~~~

The UI chooses storage keys and reconstructs maps from a potentially stale projection. Send clip ID, selected indices and desired value. Rust resolves the current map and changes only the requested fields.

~~~typescript
// Proposed interface
await sendTextEdit({
    type: "SET_WORD_COLOR",
    clipId,
    wordIndices: selection.wordIndices,
    color,
});
~~~

### 5.2 Per-word transform

The same panel maps transform names to storage fields.

~~~typescript
const wordTransformMap: Record<string, string> = {
    x: "wordXs",
    y: "wordYs",
    rotate: "wordRotations",
    scaleX: "wordScales",
};
~~~

Move mapping, validation, units and preservation to Rust. Keep selection local.

### 5.3 Global effect merging

[text-properties-panel.tsx](../apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx) reads current frontend state.

~~~typescript
const currentEffects =
    (engineStore.getState().clips[id]?.details as any)?.effects ?? {};

engineDispatch({
    type: "UPDATE_CLIP",
    payload: {
        clipId: id,
        details: { effects: mergeEffects(currentEffects, safeValue) },
    },
});
~~~

[per-word-effects.ts](../apps/editor-ui/src/features/editor/panels/utils/per-word-effects.ts) has a shallow merge.

~~~typescript
export const mergeEffects = (
    current: unknown,
    patch: unknown,
): Record<string, any> =>
    ({ ...(current ?? {}), ...(patch ?? {}) });
~~~

The [native clip reducer](../rust/engine/crates/octavius-core/src/reducer/clips.rs) shallow-merges details. The [native text helper](../rust/engine/crates/octavius-core/src/text.rs) already has text-specific merge behavior. Add targeted native decoration operations without globally changing UPDATE_CLIP semantics.

### 5.4 Animation application

[Text animation section](../apps/editor-ui/src/features/editor/panels/components/animations-section/part_01.tsx) constructs defaults in TypeScript.

~~~typescript
const handleApply = useCallback(
    (animKey: string) => {
        const def = ANIMATIONS.find((a) => a.key === animKey);
        dispatchPatch({
            animations: { in: { name: animKey } },
            animDurationMs: def?.defaultDurationMs ?? 250,
            perWordStaggerMs: def?.defaultStaggerMs ?? 40,
        });
    },
    [dispatchPatch],
);
~~~

Existing native helper in text.rs

~~~rust
pub fn text_animation_details(key: &str) -> Option<Value> {
    let item = text_animations::gallery_by_key(key)?;
    let animations = if item.loop_ {
        json!({"in": null, "out": null, "loop": {"name": key}})
    } else {
        json!({
            "in": {
                "name": key,
                "direction": item.direction.unwrap_or("normal")
            },
            "out": null,
            "loop": null
        })
    };
    Some(json!({
        "animations": animations,
        "perWordStaggerMs": item.default_stagger_ms,
        "animDurationMs": item.default_duration_ms
    }))
}
~~~

The app-level `apply_animation` calls this helper. Integrate through the existing fenced store path. Test Spin/Flip carefully because the Text panel writes an entry animation while the helper and Subtitle gallery distinguish loops.

### 5.5 Caption animation

[Animation gallery](../apps/editor-ui/src/features/editor/panels/animation-gallery-panel/part_02.tsx) currently decides channels and defaults.

~~~typescript
const item = ANIMATIONS.find((a) => a.key === key);
void dispatchEditorCommands(captionClipIds.map((id) => {
    const animations = item?.loop
        ? { in: null, out: null, loop: { name: key } }
        : {
            in: { name: key, direction: item?.direction ?? "normal" },
            out: null,
            loop: null,
        };
    return updateDetails(id, {
        animations,
        perWordStaggerMs: item?.defaultStaggerMs ?? 40,
        animDurationMs: item?.defaultDurationMs ?? 250,
    });
}));
~~~

Proposed target

~~~typescript
await sendTextEdit({
    type: "APPLY_TEXT_ANIMATION",
    clipIds: captionClipIds,
    animationId: key,
});
~~~

### 5.6 Caption templates

[caption-template-apply.ts](../apps/editor-ui/src/features/editor/data/caption-template-apply.ts) builds a patch per caption.

~~~typescript
const commands = clipIds.map((clipId) => {
    const clip = state.clips[clipId];
    const words = (clip?.details?.words as WordFlag[] | undefined) ?? [];
    const patch = buildTemplateDetailsPatch(template, words);
    return updateDetails(clipId, {
        ...patch,
        appliedTemplateId: template.id,
    });
});
return dispatchEditorCommands(commands);
~~~

The same file constructs layered shadow, glow, stroke and outline data and converts fractional stroke widths. Reconcile these semantics with [native caption templates](../rust/engine/crates/octavius-core/src/caption_templates.rs) before switching to ID-only commands.

~~~rust
pub fn apply_caption_template_details(id: &str, text: &str) -> Value {
    caption_templates::template_details_patch(id, text)
}
~~~

### 5.7 Caption layout

[layout-section.tsx](../apps/editor-ui/src/features/editor/panels/components/layout-section.tsx) constructs behavior and replaces word metadata.

~~~typescript
const writeBehavior = (patch: Record<string, any>) => {
    const next = { ...wb, ...patch };
    if (patch.layoutMode) {
        next.mode = patch.layoutMode === "break" ? "break" : "straight";
    }
    onPropertyChange("wordBehavior", next);
};
~~~

~~~typescript
const updated = words.map((w, i) =>
    i === selectedWordIndex ? { ...w, is_power: !w.is_power } : w,
);
onPropertyChange("words", updated);
~~~

Use native layout patches and targeted role operations. Preserve timing and unrelated word metadata.

### 5.8 Transform and spacing

[transform-section.tsx](../apps/editor-ui/src/features/editor/panels/components/transform-section.tsx)

~~~typescript
onChange={(v) => {
    const scaleFactor = v / 100;
    onTransformChange("scaleX", scaleFactor);
    onTransformChange("scaleY", scaleFactor);
}}
~~~

[spacing-section.tsx](../apps/editor-ui/src/features/editor/panels/components/spacing-section.tsx)

~~~typescript
const write = (key: string, value: number) =>
    onPropertyChange(key, key === "lineHeight" ? String(value) : `${value}px`);
~~~

The spacing excerpt uses a TypeScript template literal. Send numeric semantic values and let Rust serialize legacy units where necessary. Uniform scale should update both axes atomically.

### 5.9 Font selection and structural text

[text-section.tsx](../apps/editor-ui/src/features/editor/panels/components/text-section.tsx) loads UI faces and writes font fields.

~~~typescript
const loaded = await ensureCatalogFace(font.name, fontWeight, fontStyle);
onPropertyChange("fontFamily", font.name);
if (font.url) onPropertyChange("fontUrl", font.url);
~~~

Use a native face ID for committed selection. Keep browser font loading for the editor input and picker.

The same component already uses native structural edits.

~~~typescript
void dispatchEditorCommands(targets.current.map((id) => ({
    type: "SET_CLIP_TEXT" as const,
    payload: { clipId: id, text: value },
})));
~~~

[Native structural editing](../rust/engine/crates/octavius-core/src/reducer/text_edit.rs) checks clip type and size, maps words, preserves indexed metadata and rejects unsafe remapping. Extend tests for repeated words, punctuation and Unicode.

## 6. Proposed Rust structure

Reuse existing modules before adding new ones. Proposed additions are marked with +.

~~~text
rust/engine/crates/octavius-core/src/
  commands.rs
  command_registry.rs
  model/
  text.rs
  fonts.rs
  caption_templates.rs
  caption_file_plan.rs
  text_editing/                 +
    mod.rs                     +
    intent.rs                  +
    validation.rs              +
    typography.rs              +
    word_style.rs              +
    decorations.rs             +
    background.rs              +
    transforms.rs              +
    animation.rs               +
    presets.rs                 +
    caption_layout.rs           +
    compatibility.rs           +
    errors.rs                  +
  reducer/
    reduce.rs
    locks.rs
    clips.rs
    effects.rs
    keyframes.rs
    text_edit.rs
~~~

Application integration uses octavius-app dispatch, dispatch_fenced, text_ops, changed_slices and history. Desktop integration uses existing Tauri dispatch commands. Rendering remains under rust/export/crates/evaluation, including typography_eval, typography/animation, animation_eval, word_animation, word_resolve and text_renderer.

Do not introduce a second project store, renderer, history system or redundant preset catalog.

## 7. Native command contract

Prefer existing commands where they express the correct operation. New operations should express intent and resolve against current native state.

Proposed initial typed contract

~~~rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TextEditIntent {
    SetFontFace {
        #[serde(rename = "clipIds")]
        clip_ids: Vec<String>,
        #[serde(rename = "faceId")]
        face_id: String,
    },
    SetFontSize {
        #[serde(rename = "clipIds")]
        clip_ids: Vec<String>,
        #[serde(rename = "sizePx")]
        size_px: f64,
    },
    SetWordColor {
        #[serde(rename = "clipId")]
        clip_id: String,
        #[serde(rename = "wordIndices")]
        word_indices: Vec<usize>,
        color: String,
    },
    SetUniformScale {
        #[serde(rename = "clipIds")]
        clip_ids: Vec<String>,
        percent: f64,
    },
    ApplyAnimation {
        #[serde(rename = "clipIds")]
        clip_ids: Vec<String>,
        #[serde(rename = "animationId")]
        animation_id: String,
    },
    ApplyCaptionTemplate {
        #[serde(rename = "clipIds")]
        clip_ids: Vec<String>,
        #[serde(rename = "templateId")]
        template_id: String,
    },
}
~~~

This is design code, not an existing wire protocol. Decide whether to integrate variants directly into EditorCommand or use a typed nested intent. The proposed tag names and TypeScript examples must be aligned with the existing command envelope before implementation.

Additional contracts include TextTarget, WordTarget, TypographyPatch, DecorationKind, DecorationLayerPatch, BackgroundPatch, CaptionLayoutPatch, AnimationSettingsPatch, TextTransformPatch and TextEditError.

Define set, reset, inherit, disable, remove, replace and merge separately. An absent field means unchanged. Explicit reset restores the defined default. Bound target counts and validate types, finite numbers, ranges and permissions. Generate frontend types from the native contract where practical.

## 8. Typography and fonts

Rust owns face resolution, size validation, weight/style normalization, decorations, alignment, case, spacing and compatibility serialization.

Reuse fonts.rs, fonts_registry.rs, text.rs, text_ops.rs and the [native font store](../rust/export/crates/evaluation/src/text_renderer/font_store.rs).

~~~rust
pub fn finite_in_range(
    value: f64, min: f64, max: f64,
) -> Result<f64, &'static str> {
    if !value.is_finite() {
        return Err("Value must be finite");
    }
    if value < min || value > max {
        return Err("Value is outside the supported range");
    }
    Ok(value)
}
~~~

Use feature and renderer contracts for bounds. Slider limits alone do not define valid persisted values.

Existing native face helper

~~~rust
pub fn set_font_details(clip: &Clip, face_id: &str) -> Option<Value> {
    let face = fonts::face_by_id(face_id)?;
    let mut out = clip.details.as_object().cloned().unwrap_or_default();
    for (k, v) in fonts::font_details_for_face(face).as_object()? {
        out.insert(k.clone(), v.clone());
    }
    Some(Value::Object(out))
}
~~~

Resolve the face, validate it, update associated fields together and preserve unrelated details. Support project-specific fonts and missing-font diagnostics. Register assets through the existing font pipeline. Apply multi-selection atomically and verify the same face in preview and export.

## 9. Native per-word editing

~~~text
Select words -> React keeps selection
   -> Send clip ID + word indices + value + revision fence
   -> Rust validates current text and targets
   -> Rust updates requested word fields
   -> Commit one history transaction
   -> Refresh affected projection
~~~

Proposed helper preserving the current wordColors representation

~~~rust
use serde_json::{json, Value};

pub fn plan_word_color(
    details: &Value,
    indices: &[usize],
    color: &str,
) -> Result<Value, &'static str> {
    let hex = color.strip_prefix('#').ok_or("Expected a hex color")?;
    if !matches!(hex.len(), 6 | 8)
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Invalid hex color");
    }
    let words = details.get("words")
        .and_then(Value::as_array)
        .ok_or("Caption has no word metadata")?;
    if indices.is_empty() {
        return Err("No words selected");
    }
    if indices.iter().any(|&index| index >= words.len()) {
        return Err("Word selection is stale");
    }
    let mut colors = match details.get("wordColors") {
        Some(Value::Object(map)) => map.clone(),
        None | Some(Value::Null) => serde_json::Map::new(),
        _ => return Err("Invalid word color data"),
    };
    for &index in indices {
        colors.insert(index.to_string(), Value::String(color.to_ascii_lowercase()));
    }
    Ok(json!({ "wordColors": colors }))
}
~~~

This helper only prepares a patch. Integrate lock checks, revision validation and commit through the existing reducer. Check accepted color formats before adopting the hex-only example.

Generalize with typed style fields for color, font family/weight/style/size, decoration, letter/word spacing, opacity, case, alignment and gradient. Each field needs a storage mapping, units, validation, reset semantics, legacy compatibility and render tests.

### Stale selection

Indexed maps depend on word positions. Verify the clip and text revision before applying indices. Reject stale selections and refresh rather than styling a different word. Consider stable word IDs only if revision fencing cannot meet the requirement, with a separately tested schema migration.

### Per-word decorations

Support shadow, glow, stroke, outline, background, gradient and transforms. Resolve each target word independently. Preserve unrelated overrides and distinguish inheritance from an explicit disabled override.

## 10. Native decoration system

The [effects section](../apps/editor-ui/src/features/editor/panels/components/effects-section/part_02.tsx) constructs layers. The [per-word helpers](../apps/editor-ui/src/features/editor/panels/utils/per-word-effects.ts) normalize historical forms.

~~~rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecorationKind {
    Shadow,
    Glow,
    Stroke,
    Outline,
}
~~~

Implement add, update, remove, enable/disable, reorder, clear, copy/apply and restore-inheritance operations. Resolve legacy single objects, arrays, and enabled/layers objects through a compatibility adapter. Preserve unknown fields where safe and reject unsafe conversions.

~~~text
Read legacy form -> normalize native editing representation
  -> apply targeted layer operation -> serialize compatible form
~~~

Use stable layer identity within the editing contract. If existing serialized layers have no IDs, define a revision-scoped targeting strategy before introducing persistent IDs.

The [native painter capability gate](../rust/export/crates/evaluation/src/text_renderer/skia_paint.rs) routes unsupported Skia cases to the existing native legacy painter. Preserve correctness routing and benchmark both paths. [TXT-049](text-subtitle-workstream/TXT-049_AUTONOMOUS_IMPROVEMENT_REPORT.md) documents the reasons.

## 11. Native background editing

Rust owns enable state, fill mode, gradient, padding, opacity, border, corner linking, box shadow and word overrides.

Proposed linked-corner helper

~~~rust
use serde_json::{json, Value};

pub fn linked_corner_patch(radius: f64) -> Result<Value, &'static str> {
    if !radius.is_finite() || radius < 0.0 {
        return Err("Invalid corner radius");
    }
    Ok(json!({
        "boxRadiusLinked": true,
        "boxRadius": radius,
        "boxRadiusTL": radius,
        "boxRadiusTR": radius,
        "boxRadiusBL": radius,
        "boxRadiusBR": radius
    }))
}
~~~

Verify renderer precedence between linked and individual corners before integration. Preserve glass tint behavior and legacy boxBlur. Real backdrop blur requires sampling the underlying composition and must be scoped as a separate native capability.

## 12. Native transforms

Reuse the canonical transform fields x, y, scale_x, scale_y, rotate, opacity, flip_x, flip_y, anchor_x and anchor_y.

~~~rust
use octavius_core::commands::TransformPatch;

pub fn uniform_scale_patch(percent: f64)
    -> Result<TransformPatch, &'static str>
{
    if !percent.is_finite() || percent <= 0.0 {
        return Err("Scale must be positive and finite");
    }
    let scale = percent / 100.0;
    Ok(TransformPatch {
        scale_x: Some(scale),
        scale_y: Some(scale),
        ..Default::default()
    })
}
~~~

Check existing scale bounds and compatibility. Native alignment must use canvas dimensions, evaluated text bounds, anchor, rotation and scale. Reuse the geometry evaluator. Implement multi-target operations and keyframe-aware updates.

~~~text
Begin gesture -> bounded native updates in existing edit scope
   -> commit one undo entry
   -> cancel only this gesture's edits
~~~

Never roll back unrelated edits made while a gesture is active.

## 13. Native caption layout

~~~rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptionLayoutMode { Straight, Break }

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptionBreakMode { Centre, Splash }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionLayoutPatch {
    pub layout_mode: Option<CaptionLayoutMode>,
    pub break_mode: Option<CaptionBreakMode>,
    pub isolate_power: Option<bool>,
    pub balance: Option<bool>,
    pub power_size: Option<f64>,
}
~~~

Merge against the current native wordBehavior. Keep mode/layoutMode compatibility. Define power_size units and validate them. Preserve timing, speaker metadata, word flags and unrelated formatting.

Proposed targeted role operation

~~~text
SET_CAPTION_WORD_ROLE
  clipId
  wordIndex
  role
  enabled
  expected revision
~~~

## 14. Native animation

Reuse [animation registry](../rust/engine/crates/octavius-core/src/text_animations_registry.rs), text_animation_details and existing native [gallery evaluator](../rust/export/crates/evaluation/src/typography/animation/gallery.rs) and [word evaluator](../rust/export/crates/evaluation/src/word_animation.rs).

~~~text
React gallery -> animation ID -> Rust registry
  -> validate ID, defaults, direction and channel
  -> validate word targets -> commit
  -> native frame evaluation
~~~

Implement duration, stagger, impact, variability, selected words and clear operations. Validate IDs and numerical settings. Preserve unknown legacy IDs on load with diagnostics. Reject unsupported new IDs.

Native descriptors should supply ID, label, category, default duration, default stagger and looping. UI retains icon and presentation styling.

~~~rust
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationDescriptor {
    pub id: String,
    pub label: String,
    pub category: String,
    pub default_duration_ms: f64,
    pub default_stagger_ms: f64,
    pub looping: bool,
}
~~~

Trace animation_eval, word_animation, typography/animation and typography_eval through actual preview/export callers. Identify schema and compatibility differences before removing any evaluator. Test every exposed animation at multiple timestamps, including loops and selected words.

## 15. Native presets

Sources include [caption templates](../apps/editor-ui/src/features/editor/data/caption-templates.ts), [caption application](../apps/editor-ui/src/features/editor/data/caption-template-apply.ts), [native templates](../rust/engine/crates/octavius-core/src/caption_templates.rs) and [text presets](../apps/editor-ui/src/features/editor/panels/components/presets-section.tsx).

Rust resolves preset IDs, fonts, layer defaults, widths, opacity, word rules and preservation policy. Apply each preset against each target's own text and metadata.

The current TypeScript stroke conversion includes

~~~typescript
const strokePxOf = (w: number) =>
    w < 1 ? w * (template.typography.fontSize ?? 120) : w;
~~~

Compare the native catalog with current TypeScript definitions and resolve differences before migrating. Do not convert a value twice.

Migration steps

1. Export current preset definitions and outputs.
2. Compare native defaults and compatibility behavior.
3. Create native fixtures and render representative frames.
4. Switch UI to native IDs and descriptors.
5. Remove duplicate TypeScript construction after verification.

## 16. Caption import and regrouping

[Native file planner](../rust/engine/crates/octavius-core/src/caption_file_plan.rs) handles cue validation, limits, offsets, sorting, range resolution, track selection, clip construction and cue metadata. The [native client](../apps/editor-ui/src/features/editor/bridge/native-caption-file-client.ts) still sends parsed cues.

For the requested native processing boundary, move SRT/VTT parsing to Rust using authorized file access.

~~~text
React file picker -> authorized native file access
  -> Rust parser -> existing caption planner
  -> revision-fenced commit
~~~

Preserve cue IDs, supported VTT settings, Unicode, BOM and line endings. Report malformed cues, bound file sizes, support cancellation and progress for long jobs.

Regrouping must preserve caption identity where possible, word timing, speaker metadata, style overrides, keyframes, transitions and track placement. Report retained, created and removed identities. Reject unsafe relationship changes or obtain an explicit user decision.

## 17. Transaction integration

Reuse [dispatch_fenced.rs](../rust/engine/crates/octavius-app/src/dispatch_fenced.rs).

~~~rust
pub struct RevisionFence {
    pub epoch: Uuid,
    pub revision: u64,
}
~~~

~~~text
Intent + transaction identity + fence
  -> validate revision, target types and locks
  -> compute targeted changes
  -> commit existing store and history
  -> return receipt and changed entities
  -> reconcile UI projection
~~~

Distinguish committed, no-op, rejected, stale revision, locked target, invalid value, unsupported capability and uncertain outcome. Map these to existing receipts and error envelopes where possible.

If commit succeeded and projection refresh failed, retry the read or query the original transaction identity. Never resubmit the edit just because a refresh timed out.

## 18. React after migration

Keep component rendering, mouse/keyboard events, focus, accessibility, local selection, drafts, IME composition, scroll, popovers, UI-only thumbnails, error display and native IPC transport.

Remove authoritative formatting algorithms, preset generation, word-map merging, caption placement, project history and duplicate native animation evaluation.

~~~typescript
// Proposed adapter shape, using existing fenced dispatch infrastructure
export async function sendTextEdit(
    intent: TextEditIntent,
): Promise<TransactionReceipt> {
    return dispatchNativeTextIntent(intent);
}
~~~

The adapter is proposed. Implement it using the existing transaction identity, receipt validation, error handling and reconciliation machinery. Generate wire types where practical.

Keep text drafts responsive while typing. Defer structural commits during IME composition. Preserve rejected drafts and explain failures. Prevent stale responses from replacing newer drafts or a switched project.

## 19. Preview and export consistency

~~~text
Canonical project + timestamp
  -> native font resolution
  -> word styles and layout
  -> animation and transforms
  -> decorations and text raster
  -> compositing
     |          |
  Preview     Export
~~~

Preview may differ in resolution and scheduling. Both paths must resolve equivalent text semantics.

[TXT-050](text-subtitle-workstream/TXT-050_VISUAL_QUALITY_REPORT.md) documents specific font, background and raster corrections. [TXT-060](text-subtitle-workstream/TXT-060_PROGRAM_MONITOR_QUALITY.md) documents a monitor backing-size defect and correction. These reports do not establish complete visual qualification.

Compare project state, evaluated typography, native frames, actual Program Monitor output and exported frames at identical timestamps. Record font identity, renderer, resolution and display scaling. Use documented tolerances and visual inspection.

## 20. Performance

Avoid full word-map transmission, repeated complete details clones, excessive IPC during sliders, broad cache invalidation, repeated font measurement and unbounded history.

Use targeted operations, bounded target counts, native font caches and existing resource reservations. Invalidate only affected clips. Keep blocking work off the UI thread and cancel superseded planning requests.

| Metric | Measurement |
|---|---|
| Edit latency | Input to native receipt |
| Projection latency | Receipt to reconciled UI |
| Preview latency | Commit to displayed frame |
| IPC | Bytes per edit |
| CPU | UI and native separately |
| Memory | Process private bytes and tracked allocations |
| History | Bytes per gesture |
| Scrubbing | p50/p95 seek latency |
| Rendering | Frame time and dropped frames |
| Fonts | Cold/warm resolution latency |
| Large captions | Edit time against word count |

Set budgets after measuring the baseline. Architectural changes alone do not establish performance gains.

## 21. Compatibility

Preserve existing project serialization initially. Cover legacy font fields and URLs, custom fonts, single-layer effects, wordBoxes, wordBackgrounds, wordShadows, wordGlows, wordStrokes, wordOutlines, old animation names, unknown IDs, wordBehavior.mode/layoutMode, boxBlur, keyframes and transitions.

For each fixture load, edit one property, save, reopen and compare state and output. Preserve unknown fields where safe. Report unsafe data explicitly.

## 22. Implementation phases

### Phase 0 — Baseline and inventory

Enumerate visible controls, TS handlers, native reducers, render consumers, existing helpers and serialized forms. Capture representative fixtures, preview/export baselines and performance. Exit when every control has an owner and native path or documented gap.

### Phase 1 — Typography

Integrate native font selection, weight/style, size, alignment, case, spacing and line height. Reuse the font registry, text_ops and native font store. Remove duplicate TS metadata construction after round-trip tests.

### Phase 2 — Per-word editing

Implement typed word styles, colors, opacity, gradients, transforms, decorations and roles. Remove perWordKeys/wordTransformMap mutation and whole-word-array replacement after tests. Exit when Rust resolves all targeted edits.

### Phase 3 — Decorations and backgrounds

Implement layer operations, enable/disable, reorder, background modes, padding, borders, linked corners and word overrides. Preserve legacy data. Qualify native preview/export and painter performance.

### Phase 4 — Animation and presets

Integrate existing native helpers, descriptors, apply/clear, settings, selected words and templates. Compare every exposed ID and defaults. Remove duplicate TS authoritative catalogs after qualification.

### Phase 5 — Layout and transforms

Implement native layout settings, roles, alignment, uniform scale, anchors and atomic keyframe edits. Verify multi-selection and gesture cancellation.

### Phase 6 — Import and regrouping

Move parsing if required by the full native boundary. Reuse the existing planner, preserve relationships and timing, and support progress/cancellation. Verify save/reopen.

### Phase 7 — Frontend simplification

Remove duplicate editing algorithms and catalogs after callers use native operations. Preserve UI components, drafts, IME, selection, accessibility, presentation and IPC.

### Phase 8 — Integrated qualification

Run native reducer and transaction tests, frontend wire tests, desktop interaction, rendering, parity, persistence, history, performance and compatibility checks. Compilation alone is insufficient.

## 23. Effect Controls integration

Reuse existing APPLY_EFFECT, REMOVE_EFFECT, UPDATE_EFFECT, UPDATE_EFFECT_AT, TOGGLE_EFFECT, MOVE_EFFECT and SET_ADJUSTMENT. Inspect [native effect reducer](../rust/engine/crates/octavius-core/src/reducer/effects.rs) and [validation](../rust/engine/crates/octavius-core/src/effects.rs).

Replace whole-stack UPDATE_CLIP paths for copy/paste, removal and bypass in [applied-effects-section.tsx](../apps/editor-ui/src/features/editor/panels/effect-controls/sections/applied-effects-section.tsx) with instance-targeted native operations. Preserve stable IDs, ordering, keyframes, bypass semantics and atomic history.

Text glyph shadows and video blur have different rendering semantics. Share validation/transaction infrastructure where appropriate without forcing both into one representation.

The [video](qualification/THREE_PANEL_VIDEO_EFFECT_COVERAGE.csv) and [audio](qualification/THREE_PANEL_AUDIO_EFFECT_COVERAGE.csv) matrices list 120 video and 29 audio definitions. Catalog membership does not prove parameter rendering or preview/export parity.

## 24. Test plan

### Native unit tests

- Typography — valid/invalid faces, custom fonts, weight, italic, decorations, size, spacing and unrelated properties.
- Words — single/multiple targets, invalid/stale indices, inheritance, reset, existing overrides and concurrent text edits.
- Decorations — add/update/remove, multiple layers, ordering, enable state, legacy representation and preservation.
- Background — solid, gradient, tint, padding, border, linked/individual corners, reset and legacy boxBlur.
- Transforms — position, scale, rotation, anchor, opacity, keyframes and invalid numbers.
- Animation — every gallery ID, unknown IDs, loops, duration, stagger, selected words, clear and legacy behavior.
- Caption layout — straight/break, centre/splash, power role, isolation, balance, timing and speaker preservation.

### Integration and concurrency

Commit, check receipt and revision, reconcile projection, undo, redo, save, reopen and compare. Test locked tracks, deleted clips, stale revisions, multi-selection and project switching.

Exercise font and background edits concurrently, text changes during word selection, preset application during animation edits, interrupted gestures, lost receipts and projection retry. Single user gestures should default to all-or-nothing multi-target behavior.

### Rendering

Capture regular/bold/italic, underline/strike, gradients, shadow/glow/stroke/outline, layered decorations, backgrounds, word styles, break layout, typewriter, slide, pop, zoom, spin, flip, rotation and karaoke. Compare native evaluation, actual monitor and export.

### Unicode

Include English, Hindi, Arabic, Hebrew, Chinese, Japanese, Korean, Thai, emoji, combining marks, mixed scripts, RTL, repeated words and punctuation. Verify segmentation, shaping, fallback and metadata preservation.

### Desktop

Type text, change font and size, apply bold/italic, position/scale, add layers, apply presets and animations, edit caption words, import SRT/VTT, regroup, undo/redo, save/reopen, switch projects and compare preview/export. The [three-panel report](qualification/THREE_PANEL_IMPLEMENTATION_2026-12-31.md) records outstanding interactive acceptance.

## 25. Breaking points and mitigation

| Risk | Mitigation |
|---|---|
| Generic shallow merge dependencies | Add targeted commands without globally changing UPDATE_CLIP |
| Stale word indices | Fence text revision and reject stale selection |
| Legacy effects | Normalize compatibly and preserve unknown fields |
| Font mismatch | Resolve exact faces and report missing assets |
| Animation default changes | Golden fixtures, especially loop channels |
| Multi-selection overwrites | Resolve each target independently |
| Drag history growth | Existing scoped gestures and one undo entry |
| Cancellation | Roll back only scoped edits |
| IPC timeout | Query original transaction identity |
| Preview lag | Fence projection and label stale display |
| Painter fallback cost | Benchmark representative decorated text |
| Old project data loss | Round-trip compatibility fixtures |
| Unknown preset | Reject new IDs, preserve old IDs with diagnostics |
| Glass blur | Preserve capability limitation |
| Complex scripts | Unicode shaping and segmentation tests |
| Large captions | Bound work and payloads |
| Whole-stack replacement | Target stable effect instances |
| Export mismatch | Shared evaluation and measured parity |

## 26. Source-file migration map

| Existing path | Planned change |
|---|---|
| panels/text-properties-panel.tsx | Native intents for semantic edits |
| panels/subtitle-edit-panel.tsx | Remove word-map mutation and effect merging |
| panels/components/text-section.tsx | Retain drafts and picker; native committed edits |
| panels/components/format-section.tsx | Formatting intents |
| panels/components/spacing-section.tsx | Native canonical units |
| panels/components/colors-section.tsx | Typed color/gradient edits |
| panels/components/background-section/ | Native background operations |
| panels/components/effects-section/ | Native layer operations |
| panels/components/transform-section.tsx | Atomic transform operations |
| panels/components/layout-section.tsx | Native layout and role edits |
| panels/components/animations-section/ | Native animation application |
| panels/animation-gallery-panel/ | Native descriptors and commands |
| panels/components/presets-section.tsx | Native preset IDs |
| data/caption-template-apply.ts | Remove authoritative template construction |
| panels/utils/per-word-effects.ts | Move editing normalization to Rust |
| bridge/native-caption-file-client.ts | Thin native adapter |
| octavius-core/src/text.rs | Reuse and extend helpers |
| octavius-app/src/text_ops.rs | Integrate through fenced operations |
| reducer/text_edit.rs | Structural editing and compatibility |
| reducer/reduce.rs | Dispatch new operations |
| command_registry.rs | Classify commands |
| reducer/locks.rs | Enforce target locks |
| history.rs | Capture bounded edits |
| changed_slices.rs | Publish changed projections |
| dispatch_fenced.rs | Preserve transaction semantics |

## 27. API design rules

Prefer targeted commands and IDs. Make logical edits atomic. Define units, defaults, reset, inheritance and disabled states explicitly. Use existing serde conventions, command registry, lock checks, history capture, changed-slice reporting and wire-contract tests.

A Rust helper alone is incomplete until the production UI, native dispatch, persistence and rendering paths are integrated.

## 28. Removal and retention

Remove TS word-map reconstruction, authoritative effect merging, preset definitions, animation default construction, caption layout mutation, whole-word-array replacement, multi-step transform commits and duplicate project normalization after replacements pass.

Retain React components, JSX, styles, controls, drafts, IME, selection, accessibility, UI-only previews and native IPC transport. Trace callers of CSS preview helpers before removing them. Keep helpers used by presentation surfaces.

## 29. Definition of done

### Architecture

- [ ] Every Text and Subtitle control has a documented owner.
- [ ] Every committed edit executes in Rust with validation and fencing.
- [ ] No duplicate authoritative TypeScript editing algorithms remain.
- [ ] Presets and animations have canonical native definitions.
- [ ] Word styling, decorations, backgrounds and layout use native operations.
- [ ] Transform and keyframe edits are atomic where required.

### Functionality

- [ ] Existing projects load and save correctly.
- [ ] Fonts resolve consistently.
- [ ] Text edits preserve word metadata.
- [ ] Caption timing and relationships remain correct.
- [ ] Presets and animations render as intended.
- [ ] Undo/redo and project switching work.

### Quality

- [ ] Preview/export parity is verified.
- [ ] Complex scripts and layered decorations are qualified.
- [ ] Large projects are profiled.
- [ ] IPC and history growth are bounded.
- [ ] Stale responses cannot overwrite newer edits.
- [ ] Timeouts cannot duplicate commits.
- [ ] Desktop interactions are verified.

## 30. Recommended order

Per-word edits -> typography -> decorations/backgrounds -> presets/animations -> layout/transforms -> import/regrouping -> obsolete TypeScript removal -> desktop qualification.

The native foundation is substantial. Reuse existing implementations, connect missing production paths and add targeted operations where necessary. The proposed interfaces and snippets in this plan have not been compiled or integrated. Full desktop qualification remains open.
