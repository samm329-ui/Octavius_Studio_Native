# Keyframe System — Complete Implementation Plan for a Premium Video Editor

## 1. Objective

Build a single, canonical, Premiere-style keyframe system across the entire video editor.

The final system must allow users to animate every appropriate property that exists in the editor, including:

* Transform
* Opacity
* Crop
* Audio
* Time remapping
* Every animatable effect parameter
* Colors
* Toggles and enumerations
* Masks
* Mask geometry
* Mask feather/opacity/expansion
* Complex color controls
* Curves
* Color wheels
* Transition parameters where supported
* Other future animatable properties without modifying the keyframe engine itself

The system must preserve all existing editor functionality and must not introduce regressions in:

* Preview
* Export
* Native rendering
* Effects
* WebGL effects
* Masks
* Timeline behavior
* Undo/redo
* Project persistence
* Existing keyframes
* Existing projects

The core design principle is:

```text
                   CANONICAL KEYFRAME ENGINE
                            │
                     evaluate(time)
                            │
                    Evaluated Property State
                            │
          ┌─────────────────┼─────────────────┐
          ↓                 ↓                 ↓
      Transform           Effects            Audio
          ↓                 ↓                 ↓
       Preview           Preview            Preview
          │                 │                 │
          └─────────────────┼─────────────────┘
                            ↓
                      Canonical Frame
                            ↓
                ┌───────────┴───────────┐
                ↓                       ↓
            Browser Export          Native Export
```

There must not be separate animation semantics for preview, browser export, and native export.

---

# 2. Non-Negotiable Requirements

### Requirement 1 — Do not rewrite working functionality unnecessarily

The current keyframe engine already supports:

* keyframe creation
* deletion
* movement
* value changes
* interpolation
* transform animation
* time remapping
* playback sampling
* export canonicalization
* native evaluation

Those mechanisms should be retained unless a specific defect requires modification.

### Requirement 2 — One source of animation truth

There must ultimately be one canonical representation of:

```text
property
keyframes
time
value
interpolation
handles
metadata
```

Preview and export must consume the same evaluated result.

### Requirement 3 — Property animation must become generic

Do not expand:

```ts
AnimatableProperty =
  | "blur"
  | "brightness"
  | "contrast"
  | ...
```

indefinitely.

Effect properties should be represented using stable property paths, for example:

```text
effect.adjust-brightness.brightness
effect.gaussian-blur.bluriness
effect.directional-blur.angle
effect.cc-lumetri.exposure
effect.cc-lumetri.temperature
```

This prevents the keyframe engine from becoming coupled to the effect catalogue.

### Requirement 4 — Existing projects must remain loadable

Any schema change must include:

```text
old format
   ↓
migration
   ↓
new format
```

There must never be a silent loss of existing keyframes.

### Requirement 5 — Preview and export parity

If a property is keyframed:

```text
Preview(T) === Export(T)
```

within the expected rendering tolerance.

---

# 3. Current Architecture to Preserve

The current implementation already has:

```text
keyframe-engine.ts
use-keyframe-store.ts
engine-core.ts
commands.ts
use-keyframe-playback.ts
keyframe-panel.tsx
keyframe-timeline-lane.tsx
keyframe-graph-editor.tsx
snapshot-canonicalize.ts
native keyframe_eval.rs
effect_eval.rs
```

The architecture should therefore be evolved rather than discarded.

The biggest current weakness is not the existence of the engine. It is that effect animation is only partially connected to the live preview, while export/native evaluation is further ahead.

That asymmetry must be removed.

---

# 4. Phase 0 — Freeze the Current Behavior

Before changing the system, create a baseline.

The coding agent must first create an automated regression suite covering:

### Transform

```text
Position X
Position Y
Scale
Scale X
Scale Y
Rotation
Anchor X
Anchor Y
Opacity
```

### Crop

```text
Left
Right
Top
Bottom
```

### Audio

```text
Volume
```

### Existing effects

At minimum:

```text
Blur
Brightness
Contrast
Saturation
```

### Time remapping

Test:

```text
100%
50%
200%
freeze
reverse
speed ramp
```

### Existing interpolation

Test:

```text
linear
bezier
hold
ease-in
ease-out
ease-in-out
```

The exact current behavior should be captured before modifying the evaluator.

### Baseline requirement

The agent must run:

```bash
typecheck
lint
unit tests
existing integration tests
build
```

and record the result.

No keyframe migration should begin until the baseline is known.

---

# 5. Phase 1 — Establish Canonical Time

Every ordinary keyframe must use:

```text
clip-local timeline milliseconds
```

The canonical flow must be:

```text
Editor time
    ↓
Sequence/timeline time
    ↓
Clip-local time
    ↓
Keyframe evaluator
```

Never allow a UI component to invent its own time.

For example, this is forbidden:

```ts
Date.now()
```

for creating a keyframe.

Instead:

```ts
currentClipLocalTimeMs
```

must be supplied from the timeline/playhead state.

### Verification

The agent must create tests proving:

```text
same playhead position
        ↓
same keyframe timestamp
```

regardless of:

* UI component
* effect panel
* transform panel
* graph editor
* timeline
* undo/redo
* preview
* export

---

# 6. Phase 2 — Introduce a Canonical Property Identity

Create a general property identity model.

Conceptually:

```ts
type PropertyPath = {
  scope: "clip" | "track" | "effect" | "mask" | "transition";
  id: string;
  path: string;
}
```

Examples:

```text
clip.transform.position.x
clip.transform.position.y
clip.transform.scale
clip.opacity

clip.crop.left

clip.audio.volume

effect.adjust-brightness.brightness

effect.gaussian-blur.bluriness

effect.cc-lumetri.exposure

effect.cc-lumetri.colorWheels.shadows.r
```

The exact implementation can differ, but the important requirement is that the identity must be:

* stable
* serializable
* deterministic
* unique
* independent of UI labels
* independent of React component names

---

# 7. Phase 3 — Replace the Fixed Property Union with a Property Registry

Do not make the keyframe engine manually understand every effect.

Create a property registry/definition layer.

Conceptually:

```ts
PropertyDefinition {
    id
    label
    type
    defaultValue
    min
    max
    step
    unit
    animatable
    interpolationDomain
}
```

Possible types:

```text
number
vector2
vector3
color
boolean
enum
curve
path
structured
```

The existing `EffectControl.animatable` field should become the primary source for determining whether an effect control receives a keyframe stopwatch.

This is critical.

Adding a new effect in the future should not require editing the core keyframe engine.

---

# 8. Phase 4 — Generalize Keyframe Values

The current engine is primarily designed around scalar values.

Extend it to support different value domains.

## Scalar

Used for:

```text
opacity
brightness
contrast
blur
exposure
rotation
radius
amount
etc.
```

Interpolation:

```text
linear
bezier
hold
ease
```

## Vector

Used for:

```text
position
anchor point
mask position
2D effect centers
```

Interpolation:

```text
component/vector interpolation
```

## Color

Used for:

```text
Tint colors
Shadow tint
Highlight tint
Color wheels
Glow colors
```

The property definition must specify the interpolation domain.

Do not assume all colors should be interpolated identically.

## Boolean

Used for:

```text
invert
repeatEdgePixels
preserveLuminosity
mask invert
```

Use discrete/hold behavior.

## Enum

Used for:

```text
dimensions
lightType
waveType
viewMode
mode selections
```

Use discrete/hold behavior.

## Curve

Used for:

```text
Lumetri RGB curves
Lumetri Hue/Sat curves
```

This requires a dedicated curve representation.

## Path

Used for:

```text
mask paths
Bezier mask shapes
```

This requires correspondence-aware interpolation.

---

# 9. Phase 5 — Build the Generic Track Evaluator

The evaluator should expose one stable API:

```ts
evaluateProperty(property, timeMs)
```

or an equivalent architecture.

Internally:

```text
Property Definition
       ↓
Property Track
       ↓
Active Keyframe Segment
       ↓
Interpolation
       ↓
Typed Value
```

The evaluator must not care whether the property belongs to:

```text
Transform
Blur
Lumetri
Mask
Audio
Transition
```

It only evaluates the property type.

---

# 10. Phase 6 — Preserve Existing Interpolation

Current interpolation must remain compatible.

Initially support:

```text
linear
hold
bezier
ease-in
ease-out
ease-in-out
```

Then upgrade toward:

```text
Linear
Hold
Bezier
Auto Bezier
Continuous Bezier
```

The proposed architecture correctly separates temporal interpolation from spatial interpolation. That distinction should be preserved because position/motion needs different semantics from scalar properties.

---

# 11. Phase 7 — Proper Bezier Keyframe Model

A keyframe must eventually contain:

```text
time
value
incoming interpolation
outgoing interpolation
incoming handle
outgoing handle
```

The UI must support editing the handles.

Do not merely draw handles visually while discarding them during canonicalization.

The canonical representation must preserve them through:

```text
Editor
→ Snapshot
→ Browser export
→ Native export
```

Premiere-style Bezier behavior depends on control over the curve entering and leaving a keyframe.

---

# 12. Phase 8 — Improve Sampling Performance

Do not sort every track on every frame.

Normalize/sort keyframes when the track changes.

Then maintain:

```text
sorted keyframes
active segment
lookup index
```

During forward playback:

```text
frame N
   ↓
frame N+1
   ↓
frame N+2
```

the evaluator should avoid repeated:

```text
sort
full scan
```

This is important for performance because the editor already has a history of main-thread pressure.

The behavior must remain mathematically identical while reducing evaluation overhead.

---

# 13. Phase 9 — Single Source of Store Truth

The current module singleton plus engine-store mirror should be migrated carefully.

Target:

```text
Canonical Project State
        ↓
Keyframe access layer
        ↓
Preview/export consumers
```

Do not immediately rip out the existing singleton.

Instead:

### Stage A

Add synchronization tests.

### Stage B

Ensure project loading hydrates both representations.

### Stage C

Ensure undo/redo updates both.

### Stage D

Ensure serialization/deserialization works.

### Stage E

Only then consider removing redundant state.

This minimizes regression risk.

---

# 14. Phase 10 — Generic Effect Stopwatch

Stopwatches must become schema-driven.

Every effect control with:

```ts
animatable: true
```

gets:

```text
[ Stopwatch ]
```

automatically.

The flow becomes:

```text
EffectControl
      ↓
animatable === true
      ↓
Generic KeyframeControl
      ↓
PropertyPath
      ↓
KeyframeTrack
```

There should be no custom:

```text
GaussianBlurKeyframeLogic
BrightnessKeyframeLogic
LumetriKeyframeLogic
```

unless a property requires a specialized value editor.

---

# 15. Phase 11 — Animate Every Current Effect Property

The following effects must become keyframe-capable.

## Extract

```text
blackInput
whiteInput
softness
invert
```

## Levels

```text
inputBlack
inputWhite
gamma
outputBlack
outputWhite
```

## Lighting Effects

```text
intensity
ambientLight
lightType
lightColor
```

## ProcAmp

```text
brightness
contrast
saturation
hue
```

## Brightness

```text
brightness
```

## Contrast

```text
contrast
```

## Saturation

```text
saturation
```

## Brightness & Contrast

```text
brightness
contrast
```

## ASC CDL

```text
slopeR
slopeG
slopeB

offsetR
offsetG
offsetB

powerR
powerG
powerB

saturation
```

## Color Balance

```text
shadow RGB
midtone RGB
highlight RGB
preserveLuminosity
viewMode
highContrastThreshold
softness
```

## Video Limiter

```text
maxLuma
minLuma
```

## Tint

```text
mapBlack
mapWhite
tintAmount
```

## Invert

```text
invertAmount
```

## Posterize

```text
levels
```

## Sepia

```text
amount
```

## Glow

```text
amount
radius
```

## Camera Blur

```text
blurPercent
```

## Directional Blur

```text
angle
blurLength
```

## Gaussian Blur

```text
bluriness
dimensions
repeatEdgePixels
```

## Sharpen

```text
sharpenAmount
```

## Unsharp Mask

```text
amount
radius
threshold
```

## Reduce Interlace Flicker

```text
softness
```

## Lens Distortion

```text
curvature
horizontalDecentering
verticalDecentering
```

## Magnify

```text
magnification
centerX
centerY
size
```

## Mirror

```text
reflectionAngle
```

## Offset

```text
shiftX
shiftY
```

## Spherize

```text
radius
mode
```

## Turbulent Displace

```text
displacement
size
offset
complexity
evolution
```

## Twirl

```text
angle
radius
centerX
centerY
```

## Wave Warp

```text
waveType
waveHeight
waveWidth
direction
waveSpeed
phase
```

Film Impact is intentionally excluded from this implementation because those effects are not currently part of the active editor.

---

# 16. Phase 12 — Lumetri Keyframing

Lumetri requires its own implementation layer because it contains multiple value domains.

## Basic Correction

Animate:

```text
temperature
tint
saturation
exposure
contrast
highlights
shadows
whites
blacks
inputLut
```

`inputLut` is discrete.

## Creative

Animate:

```text
look
intensity
fadedFilm
sharpen
vibrance
saturation
shadowTint
highlightTint
tintBalance
```

`look` is discrete.

## Curves

Build a `CurveTrack` for:

```text
RGB Master
Red
Green
Blue

Hue vs Saturation
Hue vs Hue
Hue vs Luma
Luma vs Saturation
Sat vs Sat
```

A curve keyframe should represent an entire curve state rather than one scalar value.

## Color Wheels

Animate:

```text
shadow RGB
midtone RGB
highlight RGB
amounts
```

## HSL Secondary

Animate:

```text
color key
hue range
saturation range
luma range
denoise
blur
correction parameters
```

## Vignette

Animate:

```text
amount
midpoint
roundness
feather
invert
```

Native Lumetri currently does not preserve all nested modules, so implementation must explicitly close the preview/export/native parity gap before calling the feature complete.

---

# 17. Phase 13 — Masks

Masks must be treated as first-class animatable entities.

A mask should support keyframing of appropriate properties such as:

```text
Position
Scale
Rotation
Feather
Opacity
Expansion
Invert
Mask path
```

For simple shape masks:

```text
position(t)
scale(t)
rotation(t)
radius(t)
```

For Bezier/path masks:

```text
path(t)
```

must interpolate corresponding vertices/control points.

The architecture should not assume all masks are scalar properties.

A path-track model is required for arbitrary Bezier masks. The need for path correspondence is a known complexity of mask animation.

---

# 18. Phase 14 — Preview Integration

This is one of the highest-priority phases.

At every render time:

```text
timeline time
      ↓
clip local time
      ↓
evaluate all active keyframes
      ↓
canonical evaluated properties
      ↓
render
```

For transforms:

```text
Transform Override
```

For effects:

```text
Effect Runtime Parameters
```

For masks:

```text
Mask Runtime State
```

For audio:

```text
Audio Runtime Parameters
```

The preview renderer must consume the evaluated state every frame.

Do not make React state responsible for frame-by-frame animation.

Keep the existing ref/override approach where appropriate.

---

# 19. Phase 15 — Effect Renderer Integration

Each effect must receive evaluated parameters.

For example:

```text
Gaussian Blur

base value:
bluriness = 20

keyframes:
0s  → 0
2s  → 100

frame:
1s → evaluate() → 50
```

Then the actual WebGL/CSS/native effect gets:

```text
bluriness = 50
```

The keyframe engine must never directly manipulate WebGL uniforms.

Instead:

```text
Keyframe Engine
       ↓
Evaluated Effect State
       ↓
Effect Renderer
       ↓
WebGL / CSS / Native
```

This preserves separation of concerns.

---

# 20. Phase 16 — Export Integration

The exporter must consume the same evaluated state.

Target:

```text
Frame T
  ↓
evaluateSceneAtTime(T)
  ↓
evaluate keyframes
  ↓
evaluate effects
  ↓
render frame
```

Do not maintain a second interpolation algorithm in export.

The native evaluator can remain for native performance, but it must implement the same canonical semantics.

The export architecture should therefore be tested with:

```text
Preview evaluated value
vs
Browser export evaluated value
vs
Rust evaluated value
```

for the same:

```text
property
time
keyframes
```

---

# 21. Phase 17 — Time Remapping Remains Separate

Do not merge time remapping into ordinary property tracks.

Ordinary property animation answers:

```text
"What value does this property have at T?"
```

Time remapping answers:

```text
"What source timestamp should this clip display at T?"
```

This distinction is fundamental.

Keep:

```text
Timeline Time
      ↓
Time Remap
      ↓
Source Time
      ↓
Decoder
      ↓
Effects
```

rather than:

```text
Keyframe
   ↓
playbackRate
```

inside the ordinary effect/property pipeline.

---

# 22. Phase 18 — Transition Parameters

Transitions should be evaluated using transition-local time/progress.

Conceptually:

```text
Transition
├── progress(t)
├── parameters
│   ├── amount(t)
│   ├── softness(t)
│   └── direction(t)
```

The transition system should reuse the canonical property evaluator rather than inventing another animation system.

Transitions are relationships between clips rather than ordinary clip properties, so their scope must remain distinct.

---

# 23. Phase 19 — Keyframe Timeline UX

The editor should evolve toward a professional keyframe workflow.

Required functionality:

```text
Add keyframe
Delete keyframe
Move keyframe
Edit value
Previous keyframe
Next keyframe
Toggle animation
```

Then:

```text
Multiple keyframe selection
Drag selected keyframes
Copy
Paste
Duplicate
Delete
Snap
Time alignment
Value editing
```

And eventually:

```text
Graph editor
Value graph
Velocity graph
Bezier handles
Ease controls
```

Premiere exposes value and velocity graph concepts, so the system should eventually support both rather than only timeline diamonds.

---

# 24. Keyframe Groups

The UI should display properties hierarchically:

```text
Clip
│
├── Motion
│   ├── Position
│   ├── Scale
│   ├── Rotation
│   └── Opacity
│
├── Crop
│
├── Audio
│   └── Volume
│
├── Effects
│   ├── Gaussian Blur
│   │   └── Bluriness
│   │
│   ├── Lumetri
│   │   ├── Basic Correction
│   │   ├── Creative
│   │   ├── Curves
│   │   └── ...
│   │
│   └── ...
│
└── Masks
    ├── Mask 1
    └── Mask 2
```

This avoids turning the timeline into hundreds of unrelated rows.

---

# 25. Auto-Keyframing

Maintain the existing auto-keyframe behavior but make it generic.

When animation is enabled:

```text
Property change at T
      ↓
keyframe exists at T?
      ├── yes → update value
      └── no  → create keyframe
```

Important:

Changing a property without animation enabled must continue behaving exactly as it does today.

---

# 26. Keyframe Editing Rules

The agent must preserve these semantics:

### Before first keyframe

Use:

```text
defaultValue
```

or the defined pre-keyframe value policy.

### After last keyframe

Hold the final keyframe value.

### Between keyframes

Use selected interpolation.

### Hold

Return the left-side value until the next keyframe.

### Duplicate timestamps

The system must define deterministic behavior and must never produce undefined interpolation.

Recommended rule:

```text
one property + one exact timestamp
→ one canonical keyframe
```

unless there is a deliberate stepped/discrete representation.

---

# 27. Undo/Redo Requirements

Keyframe operations must be atomic.

These should each be undoable:

```text
Add keyframe
Delete keyframe
Move keyframe
Change value
Change interpolation
Change Bezier handle
Paste keyframes
Delete multiple keyframes
Enable/disable animation
```

Do not dispatch dozens of history operations while dragging a keyframe.

A drag operation should become:

```text
drag start
   ↓
transient updates
   ↓
drag end
   ↓
one undo entry
```

---

# 28. Copy/Paste Specification

Copying keyframes should preserve:

```text
relative time
value
interpolation
handles
property type
```

When pasting:

```text
source first keyframe = 0
        ↓
relative offsets preserved
        ↓
paste at target time
```

The system must support copying a group of keyframes across compatible properties.

---

# 29. Snapping

Keyframes should be able to snap to:

```text
timeline frames
clip start
clip end
markers
transition boundaries
other keyframes
playhead
```

Snapping must operate in the same canonical time domain.

---

# 30. Verification Architecture

The implementation should not be considered complete until all of these layers are verified.

## A. Pure evaluator tests

For every property type:

```text
default
one keyframe
two keyframes
multiple keyframes
before first
after last
exact keyframe time
midpoint
hold
linear
Bezier
invalid values
duplicate timestamps
```

## B. Property-type tests

### Number

Verify numerical interpolation.

### Vector

Verify each component.

### Color

Verify correct interpolation domain.

### Boolean

Verify discrete changes.

### Enum

Verify hold behavior.

### Curve

Verify curve state interpolation.

### Path

Verify point/control-point correspondence.

---

# 31. Preview Verification

For every test animation:

```text
Frame 0
Frame N/2
Frame N
```

capture the evaluated preview state.

Verify that:

```text
preview evaluated state
==
expected evaluator state
```

Do not rely only on visual inspection.

---

# 32. Export Verification

For the same project:

```text
Preview
Browser export
Native export
```

must produce equivalent animated parameter states.

Tests should include:

```text
Transform
Blur
Brightness
Color
Mask
Lumetri
Crop
Audio
Time Remap
```

where each is supported by the corresponding rendering backend.

---

# 33. Golden-Frame Regression Tests

Create small deterministic test projects.

Example:

```text
Project: keyframe-basic-01

Clip:
10 seconds

Position:
0s  → 0,0
5s  → 500,200
10s → 0,0

Opacity:
0s  → 0
2s  → 100
8s  → 100
10s → 0

Blur:
5s → 0
10s → 100
```

Render fixed frames:

```text
0
30
60
150
300
```

Compare against expected results.

This catches regressions much better than manually opening the application.

---

# 34. Cross-System Parity Tests

For every supported property:

```text
JS evaluator
      ↓
expected value

Rust evaluator
      ↓
actual value
```

Assert:

```text
abs(JS - Rust) <= tolerance
```

For:

```text
numbers
vectors
colors
```

For discrete properties:

```text
exact equality
```

---

# 35. Property Registry Tests

Every effect control marked:

```text
animatable: true
```

must automatically appear in the keyframe system.

The test should detect:

```text
schema says animatable
        ↓
missing keyframe registration
```

and fail.

This prevents future effects from accidentally becoming non-animatable.

---

# 36. Mask Regression Tests

For every existing mask type verify:

```text
mask renders without keyframes
mask renders with one keyframe
mask renders with multiple keyframes
mask path animation
mask feather animation
mask opacity animation
mask transform animation
mask export
```

Existing static masks must remain completely unchanged.

---

# 37. Performance Verification

Measure:

```text
evaluation time
frame render time
main-thread time
React render count
memory
```

Test with:

```text
10 keyframes
100 keyframes
500 keyframes
1000 keyframes
```

and:

```text
1 animated property
10 animated properties
50 animated properties
100+ animated properties
```

The system must not introduce a frame-by-frame `O(n log n)` sorting operation.

---

# 38. Regression Verification

Before merging:

```text
Existing projects load
Existing keyframes load
Existing effects work
Existing masks work
Existing transitions work
Existing WebGL effects work
Existing exports work
Existing audio works
Undo/redo works
Autosave works
Project reload works
```

The implementation is rejected if any unrelated feature regresses.

---

# 39. Agent Instructions

The coding agent must follow these instructions exactly.

```text
You are modifying an existing production video editor.

Primary objective:
Upgrade the existing keyframe architecture into a generalized, Premiere-style property animation system without breaking existing functionality.

DO NOT rewrite the editor.
DO NOT replace the existing rendering architecture.
DO NOT replace the current export pipeline.
DO NOT remove working WebGL effects.
DO NOT remove existing keyframe behavior.
DO NOT introduce Film Impact effects.
DO NOT modify unrelated systems unless required for keyframe integration.

First:
1. Inspect the entire current keyframe implementation.
2. Inspect all effect schemas.
3. Inspect mask models and renderers.
4. Inspect transforms.
5. Inspect timeline time conversion.
6. Inspect preview evaluation.
7. Inspect browser export evaluation.
8. Inspect native Rust evaluation.
9. Inspect serialization/persistence.
10. Inspect undo/redo.

Create a dependency map before editing.

Implement incrementally.

After every architectural change:
- run typecheck
- run lint
- run targeted tests
- run the existing test suite when practical
- verify no unrelated code changes occurred

Never change a time base casually.

All keyframe creation must use canonical clip-local timeline milliseconds.

Do not use Date.now() for animation keyframe timestamps.

Never duplicate interpolation logic between:
- UI
- preview
- export
- native runtime

The canonical evaluator is the authority.

Effect controls should derive keyframe support from EffectControl.animatable.

Do not create one keyframe implementation per effect.

Use stable property paths/namespaces.

Every new property must declare its value type and interpolation domain.

Boolean and enum properties must not be numerically interpolated.

Complex properties such as:
- Lumetri curves
- mask paths
- color wheels
must use structured track types rather than being flattened into fake scalar tracks.

Preserve keyframe data during:
- save
- load
- undo
- redo
- export canonicalization
- native serialization

Never silently discard Bezier handles.

Time remapping must remain a separate Timeline → SourceTime system.

Do not optimize the evaluator by changing its mathematical semantics.

When changing the keyframe schema:
1. create migration
2. test old project loading
3. test new project saving
4. test round-trip serialization

Do not merge the work until all regression checks pass.

If a subsystem is not understood, inspect it before modifying it.

If a proposed fix requires breaking an existing behavior, stop and document the conflict instead of silently changing behavior.
```

---

# 40. Agent Execution Order

The agent should implement in this exact broad order:

```text
STEP 1
Baseline + regression tests

STEP 2
Canonical time validation

STEP 3
Property identity / property-path system

STEP 4
Property-definition registry

STEP 5
Typed keyframe tracks

STEP 6
Generic evaluator

STEP 7
Existing transform migration

STEP 8
Existing crop/audio migration

STEP 9
Generic effect stopwatches

STEP 10
Effect keyframe preview integration

STEP 11
Effect export/native parity

STEP 12
Masks

STEP 13
Lumetri simple properties

STEP 14
Lumetri complex curves/HSL/wheels

STEP 15
Bezier handle editing

STEP 16
Graph editor improvements

STEP 17
Copy/paste/multi-select/snapping

STEP 18
Store cleanup and persistence hardening

STEP 19
Performance optimization

STEP 20
Full regression + golden-frame verification
```

Do not reorder this into a giant one-shot rewrite.

---

# 41. Definition of Done

The keyframe system is complete only when a user can do the following.

### Transform

```text
Position
Scale
Rotation
Anchor Point
Opacity
```

all with keyframes.

### Crop

```text
Left
Right
Top
Bottom
```

with keyframes.

### Effects

Any effect control marked animatable can be keyframed without writing custom keyframe logic for that effect.

### Masks

Mask properties and supported path properties can be animated.

### Lumetri

Basic correction, creative parameters, color wheels, curves, HSL secondary, and vignette are supported according to their respective value types.

### Timeline

Users can:

```text
add
delete
move
copy
paste
select
multi-select
snap
navigate
change interpolation
edit curves
```

### Animation quality

Supports:

```text
linear
hold
Bezier
ease
smooth transitions
```

with persistent Bezier handles.

### Preview

Animated values are visible immediately and correctly.

### Export

Preview and exported output match.

### Persistence

Close/reopen project without losing keyframes.

### Undo

Every meaningful keyframe edit is correctly undoable/redone.

### Performance

Animation does not introduce frame-by-frame expensive sorting or unnecessary React rendering.

---

# 42. Final Architectural Target

The finished system should look conceptually like this:

```
                ┌──────────────────────────────┐
                │       PROPERTY REGISTRY      │
                │                              │
                │ Transform                    │
                │ Effects                     │
                │ Masks                       │
                │ Audio                       │
                │ Transitions                 │
                │ Other future properties     │
                └──────────────┬───────────────┘
                               │
                               ↓
                ┌──────────────────────────────┐
                │       PROPERTY DEFINITION    │
                │                              │
                │ type                         │
                │ default                      │
                │ range                        │
                │ animatable                   │
                │ interpolation domain         │
                └──────────────┬───────────────┘
                               │
                               ↓
                ┌──────────────────────────────┐
                │        KEYFRAME TRACK        │
                │                              │
                │ time                         │
                │ value                        │
                │ interpolation                │
                │ handles                      │
                └──────────────┬───────────────┘
                               │
                               ↓
                ┌──────────────────────────────┐
                │       KEYFRAME EVALUATOR     │
                │                              │
                │ evaluate(property, time)     │
                └──────────────┬───────────────┘
                               │
                               ↓
                ┌──────────────────────────────┐
                │    CANONICAL EVALUATED STATE │
                └──────────────┬───────────────┘
                               │
           ┌──────────────────┼──────────────────┐
           ↓                  ↓                  ↓
      TRANSFORM             EFFECTS             MASKS
           │                  │                  │
           └──────────────────┼──────────────────┘
                              ↓
                       PREVIEW RENDER
                              │
                              ↓
                     BROWSER / NATIVE EXPORT


                  TIME REMAPPING
                        │
                        ↓
             Timeline → Source Time
                        │
                        ↓
                     Decoder
```

This architecture gives the editor a true property-animation layer rather than a collection of isolated keyframe features.

The most important implementation rule is:

> **Do not make the keyframe system aware of individual effects. Make the effects declare animatable properties, and make the keyframe system understand property types.**

That gives you a system where adding a future effect with:

```text
amount
radius
color
direction
mode
```

automatically gives that effect keyframing without rewriting the animation engine.

---

## ADDENDUM 2026-11-13 � native keyframe preset/curve authority landed (branch `feat/prebuilt-preset-curve-cleanup`)

The �1.15 "one easing authority" claim this document made was verified false during the deep audit and is now actually true. What landed:

**Authority.** `ner_curves::easing::evaluate_preset` (`rust/export/crates/curves/src/easing.rs`) is the single Rust evaluator � endpoint-exact (0 at u<=0, 1 at u>=1), all 39 presets, param-aware. The duplicate test-only table `ner_evaluation::easing_catalog` was deleted (its transition-easing shim moved to `transition_eval::apply_easing`, byte-identical). TS twin: `apps/editor-ui/src/features/editor/curves/easing.generated.ts`; parity locked via committed fixture `rust/export/tests/fixtures/easing-golden.json` (48 rows (39 default + 9 alt-param sets); TS `tests/easing-parity.test.ts` + Rust `golden_fixture_matches_the_rust_authority`).

**Params now honored everywhere.** The TS engine used to ignore `presetRef.params` entirely (`_params` underscore); the param sliders were decorative. Both evaluators now read them (back/overshoot `amount`, elastic `amplitude/frequency/damping`, spring `stiffness/damping/mass`).

**Spring is a real damped harmonic oscillator** (underdamped / critical / overdamped branches, `wn = sqrt(k/m)`, mass meaningful) � replacing the elastic-alias approximation. This intentionally changes the exported output of every `spring` segment authored before this date. **Bounce** keeps its classic fixed shape (no params � the catalog sliders `decay`/`count` were dead and are removed).

**timeRemap (speed) curves honor authored easings natively.** `source_time.rs` used to strip bezier handles and presets (preset ? linear). It now uses the structured integrator `compute_source_time_at_frame_structured` (`keyframe_eval.rs`) honoring handles, preset ids and params � matching the TS integration; the shared fixture `rust/export/tests/fixtures/source-time-easing-golden.json` pins TS?Rust (6 scenarios incl. bezier handles and param sets). The legacy tuple integrator remains only for tests.

**Velocity/Acceleration graph modes are honest.** Acceleration was a second-order difference mislabeled; now both modes scale to `per ms` / `per ms�` via the segment duration (`curve-math.ts`, h=1e-4 / h=1e-3), and analytic first derivatives exist for polynomials/sine/expo/circ/back/ease/snappy/bezier (`easing-derivatives.ts`) with element-wise verification against the evaluator.

**Catalog.** 39 pickable presets: `circIn`, `circInOut`, `elasticInOut` (evaluatable before, hidden), recategorized `spring` (own family/chip), dead bounce sliders removed.

**Other fixes:** incoming-handle fallback read the LEFT keyframe's legacy `handles.in` in three places (engine, graph, curve-tab, TS timeRemap integrator) � now one helper (`resolveIncomingHandle`) reading k1. Rust sampler is binary-search; exact keyframe hits now resolve the segment to the right (matches TS). `spring`'s "mass" slider does something. Unknown preset ids degrade to linear and now emit a snapshot-validation warning (never blocking). rAF-coalesced native track writes during handle drags (was one full-track serialization per pointermove per rAF). Segment stitching + value-range caches in the curve graph.

**Not done / explicitly out of scope:** VCS `keyframe_track` merge-conflict resolution UX; `octavius-core::keyframes::source_time_at_frame` remains unwired (superseded by `keyframe_eval::compute_source_time_at_frame_structured`); audio freq-domain exponential Hz ramps and preset support follow the same authority (presets honored; Hz ramp unchanged); motion presets (Remotion, export-blocked) untouched.

2026-11-13 � the "TS twin" mentioned above was deleted the same day in favor of the compiled Rust authority itself inside the editor: `rust/export/crates/curves-wasm` (numeric ABI, cdylib) linked synchronously via `easing.wasm.generated.ts`; UI keeps only pointer/layout/DOM code. See `KEYFRAME_PRESETS_GRAPHS_IMPLEMENTATION_REPORT_2026-11-13.md` �2.1.
