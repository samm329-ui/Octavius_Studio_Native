# Octavius Studio — Timeline Engineering Analysis

I examined the Timeline frontend implementation, its command bridges, editing logic, native interfaces, and relevant test contracts using Gravitas’s read-only review approach.

**My main conclusion is that the Timeline already has substantial professional editing infrastructure. Its biggest architectural concern is the coordination of multiple editing paths, particularly during concurrent gestures and project changes.**

The Timeline is a central editing subsystem. It controls interactions that affect Preview, audio, project state, source monitoring, effects, transitions, history, and export.

---

# 1. How the Timeline is organized

The main entry point is [timeline.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline.tsx).

It coordinates several specialized modules.

```text
TIMELINE
│
├── Toolbar and transport
├── Ruler and playhead
├── Track headers
├── Video/audio/text/subtitle lanes
├── Clip rendering
├── Selection
├── Drag and drop
├── Trim and ripple
├── Snapping
├── Transitions
├── Markers
├── Context menus
├── Audio waveforms
└── Native editing connections
```

These modules share project state through the editor’s engine and bridge layers.

### Architectural flow

```text
User interaction
      │
      ▼
Timeline React component
      │
      ├── Local interaction logic
      │      ├── Pointer movement
      │      ├── Snapping
      │      ├── Selection
      │      └── Visual drafts
      │
      ▼
Editor command
      │
      ▼
Dispatch facade / gesture transaction
      │
      ▼
Native content driver
      │
      ▼
Command mailbox
      │
      ▼
Tauri IPC
      │
      ▼
Rust project authority
      │
      ├── Project revision
      ├── Undo/redo history
      ├── Audio plan changes
      └── Preview invalidation
               │
               ▼
         Native rendering
               │
               ▼
         Program Monitor
```

The Timeline does not render the final cinema frame itself. It defines and modifies the editorial arrangement that the native renderer evaluates.

---

# 2. Frameworks and technologies used by Timeline

| Technology | Actual responsibility | Assessment |
|---|---|---|
| React | Timeline components, controls, selection, gesture lifecycle | Appropriate |
| TypeScript | Editing commands, geometry, snapping, trim calculations, planning | Appropriate |
| HTML/CSS | Clip rectangles, track lanes, handles, overlays | Appropriate, with scaling limits |
| HTML Canvas 2D | Ruler and visual analysis drawing | Appropriate for these workloads |
| Browser `requestAnimationFrame` | Coalescing pointer movement and updating visual positions | Appropriate |
| `ResizeObserver` | Timeline viewport and ruler geometry | Appropriate |
| Tauri IPC | Native editing commands, transport, waveform requests | Appropriate for committed operations |
| Rust | Authoritative project state and editing operations | Appropriate |
| Native playback engine | Timeline evaluation and playback coordination | Appropriate |
| GStreamer | Video source decoding used by Preview | Indirect Timeline dependency |
| wgpu | Native GPU composition for Preview/export | Indirect Timeline dependency |
| Native audio engine | Playback, mixing and audio session management | Indirect and direct control connections |
| FFT utilities | Audio spectrogram visualization | Specialized analysis path |
| Lucide React | Toolbar and track icons | Presentation only |

### What I found about rendering frameworks

The visible Timeline primarily uses React elements positioned using time-to-pixel geometry.

The ruler uses Canvas 2D.

The Timeline's media preview is handled through the native rendering infrastructure.

The existence of Remotion packages in [package.json](D:/Octavius_Studio_Native/apps/editor-ui/package.json) does not establish that Remotion controls Timeline playback. The Timeline implementation explicitly describes the native clock as the playhead authority.

I did not establish an active MLT or GStreamer editing-timeline framework in the inspected frontend Timeline paths. GStreamer participates through the media decoding infrastructure described in the connection map.

---

# 3. How many panels connect to Timeline?

I identified **16 relevant panel or subsystem relationships**, counting each functional surface once.

This count includes direct and indirect relationships. Some are optional panels that open only when requested.

| # | Panel/subsystem | Connection to Timeline |
|---|---|---|
| 1 | Program Monitor | Timeline time and composition determine displayed output |
| 2 | Source Monitor | Insert/overwrite source ranges into Timeline |
| 3 | Project Media | Drag assets onto tracks |
| 4 | Effect Controls | Selected clips expose editable parameters |
| 5 | Transition Panel | Transition settings and duration affect Timeline |
| 6 | Keyframe Editor | Keyframes belong to clips and properties |
| 7 | Text Properties | Text clips and their parameters |
| 8 | Subtitle panel | Subtitle clips and timing |
| 9 | Timeline Markers | Sequence and clip marker positions |
| 10 | Audio Workspace | Audio range selection, tools and waveform views |
| 11 | Audio Lab | Selected audio clip can be processed |
| 12 | Rotoscope | Selected clip receives mask/matte operations |
| 13 | Video Scopes | Read-only analysis of resulting Preview |
| 14 | Export Workspace | Exports the current project composition |
| 15 | Caption generation | Produces timed caption clips |
| 16 | Preview render cache | Generates reusable preview ranges |

This is an architectural inventory. It does not mean 16 panels invoke the native backend simultaneously.

The principal layout is in [editor-areas.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/layout/editor-areas.tsx) and [sidebar-panels.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/layout/sidebar-panels.tsx).

---

# 4. Timeline operation analysis

Below are the main operation blocks, their actual logic and their expected responsiveness.

The speed ratings are **source-based estimates**. I have not measured latency on a running Octavius installation.

| Operation | Main connection | Expected speed | Assessment |
|---|---|---|---|
| Select clip | Local state + dispatch | Fast interaction | Appropriate |
| Multi-select | Linked selection logic | Fast | Appropriate |
| Move clip | Local draft → native batch | Fast draft, variable commit | Good design |
| Trim clip | Local draft → fenced commit | Fast draft, variable commit | Good design |
| Split clip | Editing command → Rust | Moderate | Appropriate |
| Ripple delete | Planner → project mutation | Variable | More expensive |
| Overwrite | Drop resolution → native command | Variable | Complex |
| Link/unlink | Project command | Moderate | Appropriate |
| Track mute | Track update + audio coordination | Variable | Needs runtime verification |
| Track solo | Track update + audio coordination | Variable | Needs runtime verification |
| Track visibility | Track update → Preview | Moderate | Appropriate |
| Lock track | Track update | Usually quick | Appropriate |
| Add/delete tracks | Owned native batch | Moderate | Appropriate |
| Transition resize | Local draft → native commit | Fast draft | Good design |
| Snap | TypeScript calculation | Fast for small projects | Scaling concern |
| Scrub | Native transport + render requests | Variable | Dependent on decoding |
| Play/pause | Native transport and audio | Variable | Hardware-dependent |
| Zoom/scroll | Local viewport logic | Usually fast | Appropriate |
| Waveform | Native analysis + cached tiles | Variable on first load | Background workload |
| Insert from Source Monitor | Owned edit plan → native batch | Variable | Good ownership model |
| Media drag/drop | Asset validation + placement | Variable | Complex |
| Generate captions | Native job → timed clips | Slow background task | Separate workload |
| Auto Cut Silence | Audio analysis → ripple plan | Slow background task | Separate workload |
| Preview cache generation | Background native job | Slow background task | Separate workload |

These represent 22 operation categories in this review. Individual options inside each category can have separate behavior.

---

# 5. Block 1 — Timeline rendering and geometry

### Main files

- [timeline.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline.tsx)
- [timeline-geometry-hook.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-geometry-hook.ts)
- [timeline-tracks-layer.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-tracks-layer.tsx)
- [timeline-clip.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/items/timeline-clip.tsx)

### How it works

The frontend converts editorial time into screen positions.

```text
Clip start/end time
        +
Timeline zoom
        +
Track geometry
        ↓
Pixel position and width
        ↓
React clip element
```

The geometry hook maintains maps for track positions, clip IDs and track information.

The Timeline also uses horizontal virtualization.

In `timeline-tracks-layer.tsx` the inspected implementation contains

```text
Virtualization threshold = 40 clips
Overscan = 400 pixels
```

Above the threshold, clips outside the viewport plus overscan can be excluded from rendering. Selected and dragged clips receive special handling.

### Performance judgment

**Appropriate, with a remaining scaling limitation.**

Virtualization reduces the number of mounted clip elements. The code still filters the clip collection when computing visible clips.

Consequently, a large project can still incur work proportional to the total clip count even when only a small portion is visible.

### Cinema-grade concern

A feature-length project can contain thousands of edits, multiple tracks and complex audio layouts.

I would investigate timeline interval indexing and track-local queries if profiling shows large-project stalls.

The current virtualization mechanism should be retained.

---

# 6. Block 2 — Clip selection

### Source

[timeline-clip-interactions.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-clip-interactions.ts)

### Logic

Clicking a clip determines the active tool.

For normal selection

```text
Pointer click
   ↓
Read current selection
   ↓
Resolve linked clips
   ↓
Apply modifier-key behavior
   ↓
SET_SELECTION
   ↓
Inspector and other consumers update
```

Linked video and audio clips can be selected together.

Shift/Ctrl/Command modifiers change selection membership.

### Track Select Forward

[track-forward-selection.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/engine/track-forward-selection.ts) uses the native command

```text
octavius_track_forward_selection
```

The frontend has a TypeScript fallback.

Shift can request selection across tracks.

### Assessment

Normal selection is lightweight.

Track Select Forward requires an asynchronous native request in the desktop shell.

### Potential concurrency issue

The inspected click handler awaits the result and then applies selection.

There is no visible request-generation check in that specific handler before applying the result.

A delayed response could therefore compete with a newer selection.

**Priority — medium, conditional.**

This should be verified with rapid successive selections and project switching.

---

# 7. Block 3 — Moving clips

### Source

[timeline-drag-session.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-drag-session.ts)

This is one of the most important Timeline modules.

### Actual operation

```text
Mouse down
   ↓
Capture clip and project revision
   ↓
Wait for movement threshold
   ↓
Calculate target time
   ↓
Resolve destination track
   ↓
Apply snapping
   ↓
Update local visual draft
   ↓
Move linked companions
   ↓
Mouse up
   ↓
Resolve overlapping clips
   ↓
Submit native batch
   ↓
Reconcile with Rust
```

### Important details

The movement threshold is approximately 3 pixels.

Pointer movement is coalesced using `requestAnimationFrame`.

During the gesture, `dispatchDragPreview` updates the local engine projection with history suppressed in native mode.

On release, the operation uses a native projection transaction and a batch commit.

The commit path is defined in [native-projection-commit.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-projection-commit.ts).

### Why this is good

Sending a complete native edit for every mouse movement would generate unnecessary IPC and undo history.

The current design separates interactive feedback from authoritative commit.

### Multi-operation behavior

Linked clips are moved together, and overwrite resolution is included in the committed command list.

A rejected native batch requests reconciliation.

However, a concurrent edit can invalidate the original revision fence. That can cause a gesture to be declined.

### Assessment

**Good interaction architecture. Native commit latency remains variable.**

The design protects against some conflicting operations, but successful interaction under arbitrary simultaneous editing has not been demonstrated.

---

# 8. Block 4 — Snapping

### Source

[snap-engine.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/engine/subsystems/snap-engine.ts)

The implementation includes

- Magnetic attraction.
- Hard snapping.
- Hysteresis.
- Clip boundaries.
- Playhead snapping.
- Collision calculations.

### Actual thresholds

| Parameter | Value |
|---|---:|
| Magnetic zone | 20 px |
| Hard lock | 2 px |
| Unlock threshold | 6 px |
| Legacy snap threshold | 8 px |

### How it works

The engine compares the moving clip's start/end against neighboring clip boundaries and the playhead.

It converts pixel thresholds into timeline milliseconds using the current zoom.

This makes snapping behave consistently in screen space at different zoom levels.

### Important finding 1 — scaling

The inspected `magneticSnap` path obtains clips from the project and filters them for the target track.

This occurs during drag processing.

The effective work grows with project clip count.

Large timelines may experience increasing drag cost even when only a handful of clips are visible.

### Important finding 2 — snapping and collision are coupled

The Timeline currently calls

```text
magneticSnap(..., { allowOverlap: false })
```

The snap engine's position resolver performs collision clamping when overlap is disallowed.

The drag module also has an overwrite-resolution step at release.

This creates a potential inconsistency between the intended overwrite workflow and the live position permitted when snapping is enabled.

The exact behavior depends on the target positions and neighboring clips.

**Priority — investigate.**

For professional editing, magnetic snapping and overwrite policy should be independently defined. Turning snapping off should not unintentionally change editorial overwrite semantics.

### Important finding 3 — native snap implementation

A native snap subsystem exists in [snap.rs](D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/commands/snap.rs).

The inspected Timeline drag path calls the TypeScript `snapEngine.magneticSnap`.

I found no literal native snap invocation in the searched frontend paths.

That does not establish that the native implementation is unused by every possible caller.

### Recommendation

Retain the local snap path for pointer interaction.

Before removing native snap infrastructure, establish whether programmatic editing or other clients use it.

---

# 9. Block 5 — Trim and ripple trim

### Source

[timeline-trim-handler.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-trim-handler.ts)

### Logic

```text
Grab clip edge
   ↓
Capture original trim
   ↓
Convert pointer delta to timeline time
   ↓
Quantize delta to sequence frames
   ↓
Convert display delta to source delta
   ↓
Account for reverse and playback speed
   ↓
Preview trim locally
   ↓
Commit final trim
```

The code uses

```text
frame duration = 1000 / fps
```

It rounds the pointer delta to frame-sized increments.

Source-time adjustment uses the clip source rate.

Reverse playback changes which source boundary moves.

### Ripple behavior

When the active tool is `rippleEdit`, the trim command carries the ripple flag.

The operation may alter downstream timeline geometry.

### Performance

Normal trim preview is relatively lightweight.

Ripple trim can involve more clips and therefore more state calculation.

### Concurrency protection

The native path creates a projection transaction.

Escape cancels the draft.

Mouse release flushes pending movement and commits the final command.

### Assessment

**Good source-level design.**

The most important unresolved cases are mixed frame rates, reverse clips, speed changes and simultaneous edits to linked clips.

Existing tests include [timeline-trim-lifecycle.test.ts](D:/Octavius_Studio_Native/apps/editor-ui/tests/timeline-trim-lifecycle.test.ts) and [f01-split-trim-source-time.test.ts](D:/Octavius_Studio_Native/apps/editor-ui/tests/f01-split-trim-source-time.test.ts).

I inspected test contracts without executing them.

---

# 10. Block 6 — Razor and split

### Source

[timeline-clip-interactions.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-clip-interactions.ts)

### Logic

The Razor tool calculates a cut position within a clip.

It checks that the cut falls strictly between the clip's displayed boundaries.

It then dispatches `splitClip`.

The native engine has split-related project and history logic.

### Related systems

- Keyframes.
- Linked clips.
- Source trim mapping.
- Transitions.
- Undo history.
- Preview revision.

Splitting a clip with animated properties is substantially more complex than splitting a static clip.

### Assessment

**Appropriate command architecture.**

The main qualification requirement is preservation of animation and source-time continuity across the split.

The native changed-slice classification explicitly handles split operations in [changed_slices.rs](D:/Octavius_Studio_Native/rust/engine/crates/octavius-app/src/changed_slices.rs).

---

# 11. Block 7 — Overwrite

### Source

[timeline-overwrite.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-overwrite.ts)

Overwrite has several distinct cases.

```text
Dropped clip overlaps another clip
          │
          ├── Full coverage → delete neighbor
          ├── Head overlap → shorten neighbor
          ├── Tail overlap → shorten neighbor
          └── Middle overlap → split neighbor
```

The planner also handles linked companion clips when their ranges match.

It partitions keyframe data.

It rejects some unsupported animated time-remapping cases rather than silently discarding curves.

The active drag path submits a `RESOLVE_OVERWRITE` command so Rust can apply the corresponding native operation.

### Performance

Potentially expensive with many overlapping clips, linked groups and keyframes.

The operation is performed at commit rather than continuously for every pointer movement.

### Risk

Frontend and Rust both contain relevant editing logic.

The important requirement is parity between their results.

### Assessment

**Keep the native overwrite operation.**

The frontend needs enough planning for immediate interaction, but duplicated complex editing algorithms increase maintenance and parity risk.

---

# 12. Block 8 — Ripple delete

### Source

[timeline-ripple-actions.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-ripple-actions.ts)

The frontend builds a ripple plan using `planRippleDelete`.

The inspected default scope is all unlocked tracks.

It validates the plan and displays a confirmation preview.

On confirmation it dispatches `rippleDelete` with linked synchronization preserved.

### Connections

```text
Timeline selection or In/Out
          ↓
Ripple planner
          ↓
Validation
          ↓
Confirmation dialog
          ↓
RIPPLE_DELETE
          ↓
Rust project state
          ↓
Preview/audio/history
```

### Finding — success feedback is optimistic

The inspected confirmation handler dispatches the command and immediately shows a success toast.

The dispatch hook returns `void`, so the handler does not wait for native acceptance.

If the native operation subsequently declines, the success toast can be misleading.

**Priority — medium.**

For a destructive editorial operation, confirmation of the native result should govern the success message.

### Speed

Planning and native execution both depend on affected project size.

A ripple operation affecting hundreds of clips will inherently cost more than a single split.

---

# 13. Block 9 — Transitions

### Source

[use-transition-resize.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/use-transition-resize.ts)

Transition resizing uses an owned draft.

The code calculates duration from pointer movement, with a minimum of 100 ms in the inspected handler.

It updates the local projection during movement.

At release it submits a fenced batch.

### Other panel connections

The Transition Panel controls transition properties.

Preview evaluates the resulting transition.

Export consumes the project transition data.

### Assessment

**Good separation of interaction and commit.**

### Concern

The transition resize handler updates local state directly during the gesture.

The final native commit must succeed before the authoritative timeline changes.

Concurrent revisions can cause the commit to be rejected.

---

# 14. Block 10 — Timeline ruler and playhead

### Sources

- [ruler.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/ruler.tsx)
- [playhead.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/playhead.tsx)
- [native-transport-driver.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/player/native-transport-driver.ts)

### Ruler

The ruler draws tick marks using Canvas 2D.

It selects intervals based on zoom and available space.

It uses device-pixel ratio for canvas dimensions.

It avoids reallocating the canvas bitmap when its dimensions are unchanged.

### Playhead

The playhead uses an imperative DOM style update.

During playback it samples `livePlayheadRef` through `requestAnimationFrame`.

This avoids re-rendering the entire React Timeline on every playback tick.

### Scrubbing

Scrubbing communicates with native transport and preview refresh mechanisms.

The native transport owns playback position.

The frontend maintains visual position and seek-session state.

### Performance

**One of the better-designed frontend paths.**

The local playhead movement is cheap.

Actual frame arrival depends on native decoding, evaluation, rendering and presentation.

A smooth playhead does not guarantee a fresh displayed frame.

---

# 15. Block 11 — Playback and transport

### Source

[header.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/header.tsx)

The Timeline header contains

- Previous frame.
- Play/pause.
- Next frame.
- Mark In.
- Mark Out.
- Timecode.
- Frame counter.
- Zoom controls.
- Fit timeline.
- Snap toggle.
- Marker creation.
- Caption generation/import controls.

### Native connections

The transport driver invokes commands including

```text
octavius_playback_play
octavius_playback_pause
octavius_playback_seek
octavius_playback_step_frame
octavius_playback_set_rate
octavius_playback_set_loop
```

Transport responses and native events update frontend state.

Audio control also participates where required.

### Performance

Play/pause commands are small.

Starting playback can involve audio preparation and decoder readiness.

Seek and frame-step operations can require decoding work.

### Assessment

**Appropriate native ownership.**

Important verification remains around rapid seek, playback end, looping and audio synchronization.

The frontend contains seek-session logic to suppress stale ticks during active dragging.

---

# 16. Block 12 — Track headers

### Source

[track-headers/part_02.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/track-headers/part_02.tsx)

Track controls include

- Visibility/output.
- Lock/unlock.
- Mute.
- Solo.
- Track creation.
- Track deletion.
- Track ordering.
- Track naming.
- Lane height.
- Group output controls.

### Connection behavior

Individual toggles use `updateTrack`.

Bulk operations can build an owned command batch.

Track changes can affect

```text
Track header
     ↓
Project state
     ├── Visual composition
     ├── Audio plan
     └── Timeline geometry
```

### Important distinction

Locking a track primarily affects editing permissions.

Muting and soloing affect audio eligibility.

Hiding a video track changes the rendered composition.

These operations should carry different invalidation requirements.

### Assessment

**Good conceptual separation.**

Bulk operations are more expensive than individual toggles.

The audio consequences of mute/solo during playback still require integrated verification.

---

# 17. Block 13 — Source Monitor integration

### Sources

- [source-edit.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/panels/source-monitor/source-edit.ts)
- [source-insert.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/source-insert.ts)

The Source Monitor is a separate editing context.

It supplies source media and source In/Out ranges.

### Insert workflow

```text
Source Monitor
   ↓
Select source range
   ↓
Choose video/audio track patching
   ↓
Validate source and project ownership
   ↓
Plan insertion
   ↓
Shift eligible downstream material
   ↓
Submit owned native batch
```

### Overwrite workflow

The inserted source range occupies the destination interval.

Overlapping timeline material must be resolved according to the edit policy.

### Important protection

`source-edit.ts` captures an owned project snapshot.

It checks for project changes before submitting the batch.

It rejects missing media and invalid source ranges.

### Assessment

**Strong source-level ownership design.**

This is an important professional NLE workflow and should be preserved.

---

# 18. Block 14 — Project Media and drag/drop

### Sources

- [timeline-media-drop.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-media-drop.ts)
- [new-track-drop-resolver.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/new-track-drop-resolver.ts)
- [pointer-media-drag.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/drag/pointer-media-drag.ts)

### Workflow

```text
Project Media / Source Monitor
       ↓
Drag payload
       ↓
Timeline hit testing
       ↓
Resolve real track or new-track band
       ↓
Validate media type
       ↓
Create track if necessary
       ↓
Place media clip
       ↓
Update project
       ↓
Preview requests new composition
```

There are pointer-based and HTML drag/drop entry points.

The Timeline routes pointer-based drops into the same drop handler using a synthetic drag event.

That reduces divergence between the two interaction mechanisms.

### Performance

Hover feedback can be fast.

Actual placement can wait for media validation, import or native processing.

### Concern

The inspected drop preparation includes track creation before some later validation.

The complete failure/rollback behavior of every drop path needs further verification.

A rejected media placement should not leave an unwanted empty track.

---

# 19. Block 15 — Audio waveform and spectrogram

### Sources

- [audio-waveform.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx)
- [audio-data-loader.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/audio-data-loader.ts)
- [clip-spectrogram.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/items/clip-spectrogram.tsx)

### Waveform

The native path requests waveform peaks.

The frontend caches source-time tiles.

Multiple identical in-flight requests can share the same promise.

The inspected code processes required tiles sequentially.

During playback it yields 50 ms between completed tile requests.

This leaves room for playback and interaction.

### Spectrogram

The spectrogram uses audio data and FFT utilities.

This is an analysis workload.

### Performance

Cached waveforms can be fast.

First-time decoding and spectrogram generation can be expensive.

### Cinema-grade recommendation

Maintain waveform data independently from the continuous playback audio stream.

Ensure waveform requests cannot monopolize native decode resources during playback.

The existing native peak and tile-cache approach is worth retaining.

---

# 20. Block 16 — Context menu and secondary tools

### Source

[timeline-context-menu-manager.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-context-menu-manager.tsx)

The context menu connects Timeline to many other subsystems.

| Option | Destination |
|---|---|
| Cut/copy/paste | Clipboard and project editing |
| Clear | Clip deletion |
| Ripple delete | Ripple planner |
| Link/group | Linked clip state |
| Rename | Clip metadata |
| Speed/duration | Clip time mapping |
| Scale/fit | Transform parameters |
| Label | Clip metadata |
| Rotoscope | Rotoscope panel |
| Clean Audio | Audio Lab |
| Clip this video | Clipping workflow |
| Render In-to-Out | Preview cache jobs |
| Select track clips | Timeline selection |
| Add track | Track creation dialog |
| Merge/unmerge | Project clip operations |
| Paste attributes | Effect/parameter edits |
| Remove attributes | Effect/parameter edits |

### Finding — attribute operations

The inspected attribute dialog applies commands through `cmds.forEach(dispatch)` and immediately reports the count of edits applied.

That count represents planned commands.

It does not establish that every native command was accepted.

For multi-clip attribute changes, an owned batch would provide clearer all-or-nothing feedback.

**Priority — medium.**

### Finding — paste recovery

The Timeline paste handler falls back to local paste when its native asynchronous path throws.

An exception after native paste has already committed but before hydration completes could produce ambiguous recovery behavior.

This is a conditional risk requiring targeted verification.

The safe contract is to establish the native outcome before attempting a local replacement.

---

# 21. The actual frontend/backend command architecture

The central editing connection is [dispatch-facade.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts).

The relevant components are

```text
useEngineDispatch
      ↓
Dispatch facade
      ↓
Local optimistic projection
      ↓
Native content driver
      ↓
Command mailbox
      ↓
Fenced native dispatch
      ↓
Rust project
      ↓
Receipt / reconciliation
```

### Key files

| File | Responsibility |
|---|---|
| [engine-provider.tsx](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/engine/engine-provider.tsx) | React access to engine state |
| [dispatch-facade.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts) | Local/native dispatch coordination |
| [native-content-driver.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-content-driver.ts) | Native command routing |
| [command-mailbox.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/command-mailbox.ts) | Queue ordering and coalescing |
| [native-projection-transactions.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts) | Draft ownership and reconciliation |
| [native-projection-commit.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-projection-commit.ts) | Revision-checked batch commit |
| [dispatch.rs](D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/commands/dispatch.rs) | Native dispatch boundary |
| [dispatch_fenced.rs](D:/Octavius_Studio_Native/rust/engine/crates/octavius-app/src/dispatch_fenced.rs) | Native transaction fencing |
| [changed_slices.rs](D:/Octavius_Studio_Native/rust/engine/crates/octavius-app/src/changed_slices.rs) | Determines affected project state |

---

# 22. Can it handle multiple operations together?

The architecture contains several protections.

## A. Command mailbox

The mailbox distinguishes

- Critical commands.
- Normal commands.
- Interactive commands.

Critical operations include undo, redo and batch boundaries.

Interactive values can be coalesced by key.

For example, multiple updates to the same effect parameter can replace obsolete pending values.

### Ordering rules

An interactive update cannot overtake an earlier critical barrier or an earlier structural command with the same relevant dependency scope.

This is important for maintaining edit order.

### Limit

The mailbox still executes work serially.

A slow in-flight native operation can delay later operations.

Priority scheduling cannot interrupt an already executing command.

---

## B. Projection transactions

The Timeline creates local interaction identities.

Transactions track

- Project generation.
- Base revision.
- Target object.
- Draft revision.
- Commit ID.
- Accepted revision.
- Transaction state.

A later gesture on the same target can supersede an older draft.

Reconciliation waits for active optimistic work to settle.

### Important consequence

[commitProjectionBatch](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-projection-commit.ts) requires the native project revision to match the gesture’s base revision.

An unrelated project edit can therefore invalidate a gesture even if the two operations touch different clips.

This is a conservative correctness policy.

It may reject otherwise compatible concurrent operations.

For professional collaborative interaction within one editor session, finer-grained conflict detection could improve usability, provided it preserves native authority.

---

## C. Multiple sliders

The command mailbox test includes a scenario with six controls and 20 updates per control.

Its assertions expect 114 obsolete values to be coalesced, leaving the final six values plus the initial command.

This is a useful test design.

I read the test in [command-mailbox.test.ts](D:/Octavius_Studio_Native/apps/editor-ui/tests/command-mailbox.test.ts). I did not run it in this review.

### Overall concurrency verdict

**The architecture has meaningful concurrency controls.**

I cannot certify error-free simultaneous operation from source inspection alone.

The most important remaining cases are

- Drag while another control changes a clip.
- Trim while effects are updated.
- Undo during an active gesture.
- Project replacement during native commit.
- Ripple delete during playback.
- Source insert while another edit is pending.
- Rapid selection requests returning out of order.

---

# 23. Timeline → Preview connection

The Timeline communicates with Preview primarily through project state.

```text
Timeline edit
      ↓
Native project mutation
      ↓
Changed slices
      ↓
Preview revision invalidation
      ↓
Snapshot/evaluation
      ↓
Decoder and compositor
      ↓
GPU output
      ↓
Program Monitor
```

A clip movement changes when that clip is visible.

A trim changes source-time mapping.

A transition changes compositing.

A track visibility change changes the active layer set.

These edits do not require the Timeline to send rendered pixels.

### Speed

Local Timeline feedback can precede native Preview output.

The native rendering delay depends on

- Media decoding.
- GPU effects.
- Layer count.
- Resolution.
- Cache validity.
- Frame delivery.
- Presentation.

### Assessment

This separation is correct.

The user should be able to distinguish a locally displayed draft from an accepted edit and a rendered Preview frame.

---

# 24. Timeline → Audio connection

The Timeline modifies audio-relevant project state.

Examples include

- Clip movement.
- Trimming.
- Splitting.
- Track mute.
- Track solo.
- Clip volume.
- Clip pan.
- Speed changes.

Rust classifies audio-affecting operations in [changed_slices.rs](D:/Octavius_Studio_Native/rust/engine/crates/octavius-app/src/changed_slices.rs).

The dispatch facade also synchronizes committed clip volume and pan changes through the existing audio parameter controller.

### Important improvement since the earlier Preview audit

The inspected [dispatch-facade.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts#L57) now contains `syncCommittedClipAudio`.

It routes committed `UPDATE_CLIP` volume and pan values to the audio session synchronization functions.

This addresses the previously documented missing frontend connection at the source level.

### Remaining risk

Project commit and audio-session update are separate operations.

The Preview implementation report records a possible project-replacement race for an audio parameter RPC already in transit.

Actual audible synchronization remains unverified.

---

# 25. Which connections are fast?

## Generally low overhead

These operate primarily within the frontend.

- Pointer tracking.
- Playhead position updates.
- Local selection calculations.
- Scroll synchronization.
- Zoom geometry.
- Clip visual drafts.
- Small snap calculations.
- Track header visual changes.

These are suitable for interactive feedback.

## Moderate or variable

These require native execution or additional work.

- Clip commit.
- Split.
- Track updates.
- Transition commit.
- Native track-forward selection.
- Undo/redo.
- Source insertion.
- Native project reconciliation.

The actual latency depends on project size, mailbox backlog and native execution.

## Potentially expensive

These involve larger project changes or media processing.

- Ripple delete across many tracks.
- Complex overwrite.
- Bulk attribute operations.
- Waveform generation.
- Spectrogram generation.
- Media import.
- Caption generation.
- Silence detection.
- Preview cache generation.
- Export.
- Decoder-heavy scrubbing.

These should be treated as background or cancellable operations where appropriate.

**No actual latency measurements were collected in this review.** The ratings describe workload and execution structure.

---

# 26. What should be simplified?

I would prioritize these areas.

| Priority | Area | Recommendation |
|---|---|---|
| P1 | Native success feedback | Tie destructive-operation success messages to confirmed native outcomes |
| P1 | Uncertain paste outcomes | Establish commit status before falling back |
| P1 | Snap/overwrite policy | Separate magnetic snapping from collision and overwrite rules |
| P2 | Concurrent selection | Fence asynchronous selection results against newer user intent |
| P2 | Large-project snapping | Profile full-project scans and consider track-local indexing |
| P2 | Concurrent gestures | Improve conflict reporting and investigate safe independent-edit handling |
| P2 | Attribute operations | Prefer owned native batches for multi-command changes |
| P2 | Media drop failures | Verify track creation and placement rollback together |
| P3 | Duplicate snap implementations | Establish actual callers before removing legacy/native paths |
| P3 | Timeline visual scaling | Profile virtualization and geometry computation on long projects |

These are recommendations based on the inspected code. Some are demonstrated source-level inconsistencies and others are conditional risks.

---

# 27. What should be retained?

I would preserve the following architecture.

### 1. Native project authority

Rust remains responsible for authoritative project changes.

### 2. Local visual drafts

Dragging and trimming should remain responsive without requiring native acknowledgement for every pointer movement.

### 3. Fenced commits

Revision and project-generation checks protect against stale edits.

### 4. Bounded command mailbox

This prevents unlimited interactive command accumulation.

### 5. Separate native transport

Playback time belongs to the native transport.

### 6. Separate Source Monitor

Source time and program timeline time have different ownership.

### 7. Virtualized clip rendering

This is important for long timelines.

### 8. Native waveform analysis

Continuous audio playback and waveform visualization have different resource requirements.

### 9. Explicit editing planners

Ripple, overwrite and source insertion require specialized rules.

Removing these planners would make complex editorial operations less predictable.

---

# 28. Professional cinema-editor assessment

| Capability | Source-level assessment |
|---|---|
| Responsive visual editing | Good architecture |
| Frame-based trim | Implemented |
| Linked clip handling | Implemented |
| Native project authority | Implemented |
| Undo grouping | Designed into native batches |
| Concurrent edit protection | Implemented with conservative revision fences |
| Large timeline rendering | Virtualization implemented |
| Snapping | Implemented; policy and scaling concerns |
| Source insertion | Owned batch workflow |
| Ripple editing | Implemented; feedback needs improvement |
| Transition editing | Owned draft/commit workflow |
| Audio integration | Native routes present |
| Playback synchronization | Runtime qualification required |
| Preview synchronization | Revision-based integration present |
| Export consistency | Shared project authority; output qualification required |
| Error recovery | Present in several paths; coverage incomplete |

### Overall judgment

**The Timeline has a credible foundation for a professional nonlinear editor.**

The strongest architectural choices are local gesture previews, authoritative native commits, revision fencing, bounded command scheduling and separate transport ownership.

The main opportunities concern consistent operation outcomes, conflict handling, large-project performance and verification across simultaneous editing workflows.

---

# 29. Verification evidence

I inspected the following test contracts among others.

- [Timeline drag contract](D:/Octavius_Studio_Native/apps/editor-ui/tests/timeline-drag-session-contract.test.ts)
- [Trim lifecycle](D:/Octavius_Studio_Native/apps/editor-ui/tests/timeline-trim-lifecycle.test.ts)
- [Snap hysteresis](D:/Octavius_Studio_Native/apps/editor-ui/tests/snap-engine-hysteresis.test.ts)
- [Projection base fence](D:/Octavius_Studio_Native/apps/editor-ui/tests/projection-base-fence.test.ts)
- [Native authority contract](D:/Octavius_Studio_Native/apps/editor-ui/tests/timeline-native-authority-contract.test.ts)
- [Command mailbox](D:/Octavius_Studio_Native/apps/editor-ui/tests/command-mailbox.test.ts)
- [Overwrite tests](D:/Octavius_Studio_Native/apps/editor-ui/tests/timeline-overwrite.test.ts)
- [Ripple tests](D:/Octavius_Studio_Native/apps/editor-ui/tests/ripple-delete.test.ts)

Some tests inspect source structure. Others exercise individual functions with controlled dependencies.

Their presence establishes intended coverage. It does not establish that the current checkout passes them.

### What changed

No files were modified.

### Evidence limits

This was a source-level review. I did not run tests, launch the desktop application, benchmark Timeline latency or perform GPU/audio measurements.

### Highest-value next verification

Use a large cinema-style project and exercise these combinations

1. Drag and trim while playback is running.
2. Edit effects while dragging a clip.
3. Ripple-delete linked video/audio across multiple tracks.
4. Switch projects while a gesture commit is pending.
5. Rapidly select clips using Track Select Forward.
6. Insert from Source Monitor while the Timeline changes.
7. Test snapping with overwrite enabled and disabled.
8. Measure pointer-to-visual latency, native commit latency and time to the first matching Preview frame.

**Those measurements would establish which connections are actually fast on your hardware and whether the Timeline remains reliable under concurrent editorial work.**

VERDICT: PASS for the read-only source review. Runtime qualification remains open.