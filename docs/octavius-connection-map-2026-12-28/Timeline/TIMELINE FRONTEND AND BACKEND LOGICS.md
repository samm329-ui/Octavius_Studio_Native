## Timeline — Frontend and backend classification

I checked the Timeline implementation and its native bridges. There are **five distinct execution patterns**.

| Type | Execution pattern | Example |
|---|---|---|
| A | Frontend only | Ruler drawing, hover, scroll |
| B | Frontend → backend | Update native project state |
| C | Frontend → backend → frontend | Seek, frame step, edit receipt |
| D | Backend → frontend | Playback ticks, project-change events |
| E | Frontend + backend working together | Clip dragging, trimming, playback |

A single Timeline operation can use several patterns.

## 1. Frontend operations

| Operation | Where work happens | Backend involved? |
|---|---|---|
| Timeline layout | React components and CSS | No for layout |
| Ruler drawing | Canvas 2D | No |
| Zoom | Local geometry and UI state | State may also be mirrored |
| Horizontal scrolling | DOM scroll position | No for scrolling |
| Vertical scrolling | DOM and track geometry | No for scrolling |
| Hovering clips | Pointer events and local state | No |
| Context menu opening | React menu state | No |
| Clip hit testing | DOM coordinates and track geometry | No |
| Drag ghost | Frontend rendering | No |
| Drag threshold | Pointer-distance calculation | No |
| Magnetic snapping | TypeScript snap engine | No for active calculation |
| Drag auto-scroll | Animation frames and scrolling | No |
| Trim preview | TypeScript clip projection | Native commit afterward |
| Track height | Frontend geometry | Primarily local |
| Audio range selection | Local audio editor store | No for range calculation |
| Clip virtualization | Frontend visibility filtering | No |
| Playhead visual movement | Local animation and clock interpolation | Native clock supplies authority during playback |
| Track-forward selection | Frontend requests native selection | Native with TypeScript fallback |

### Important distinction

A frontend operation can update a state field that is subsequently mirrored to Rust. That does not mean Rust performs the original pointer or drawing calculation.

Key files:

- [Timeline](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline.tsx)
- [Drag session](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-drag-session.ts)
- [Trim handler](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-trim-handler.ts)
- [Snap engine](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/engine/subsystems/snap-engine.ts)
- [Audio range gesture](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/audio-range-gesture.ts)

## 2. Backend operations

These are the native execution responsibilities reached through the bridges.

| Operation | Native responsibility | Return path |
|---|---|---|
| Project mutation | Rust command reducer updates project | Dispatch receipt and project-change event |
| Clip move | Apply clip geometry changes | Receipt and revision |
| Clip trim | Apply source/display geometry changes | Receipt and revision |
| Split | Create resulting clip structures | Receipt, IDs or project refresh as needed |
| Overwrite | Resolve affected clips through deletion, trimming or splitting | Batch result and revision |
| Track creation | Add track to native project | Receipt and project state |
| Track changes | Apply visibility, mute, lock and related changes | Revision/event where applicable |
| Playback | Native transport clock | Transport response and playback ticks |
| Seek | Move native transport position | Transport response |
| Frame step | Advance native transport by frames | Transport response |
| Preview frame | Native rendering pipeline | Render result |
| Native preview surface | Attach, resize and show native surface | Surface command responses |
| Audio playback | Native audio driver and sink | Native transport/audio coordination |
| Waveform peaks | Native audio data processing when requested | Peak data returned to UI |
| Undo/redo | Native history under native authority | Project revision and refreshed state |

Some backend work runs independently after the initiating request. The frontend does not need to issue a new command for every playback frame.

## 3. Frontend ↔ backend connection map

### A. Project editing

```text
Mouse / keyboard
       ↓
Timeline interaction handler
       ↓
TypeScript command factory
       ↓
Dispatch facade
       ├── Local optimistic projection
       │        ↓
       │   Immediate UI update
       │
       └── Native content router
                ↓
           Tauri IPC
                ↓
       Rust command reducer
                ↓
       Receipt + revision
                ↓
       Project-change event
                ↓
       Frontend reconciliation
```

The frontend can show an edit before native execution completes.

The bridge supports fenced dispatch using `octavius_dispatch_fenced`. A response includes the revision fence, outcome and changed slices. Uncertain outcomes can trigger `octavius_transaction_status` lookup.

Relevant files:

- [Dispatch facade](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts)
- [Native content driver](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-content-driver.ts)
- [Rust dispatch commands](D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/commands/dispatch.rs)
- [Revision mirror](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts)

### B. Playback

```text
Timeline Play button
       ↓
Native transport driver ──→ Native playback clock
       │                             ↓
       └── Native audio driver    playback-tick event
                                     ↓
                              Frontend clock anchor
                                     ↓
                              Timeline playhead
```

The native clock is the playback authority in the desktop path. Frontend animation can interpolate between native updates.

Important commands include

- `octavius_playback_play`
- `octavius_playback_pause`
- `octavius_playback_seek`
- `octavius_playback_step_frame`
- `octavius_playback_set_loop`

Return paths include the command response and `octavius://playback-tick`.

[Transport driver](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/player/native-transport-driver.ts) · [Playback clock](D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/playback_clock.rs)

### C. Preview rendering

```text
Timeline seek or project edit
          ↓
Preview scheduling
          ↓
Native render request / surface configuration
          ↓
Native rendering pipeline
          ↓
Rendered frame or native surface presentation
```

Two relevant native connections are `octavius_render_frame` and `octavius_preview_config`. The native surface host also sends attach, bounds and visibility commands.

A Timeline edit can therefore update project state first, then cause the paused preview to refresh through the project-change notification.

[Preview driver](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/player/native-preview-driver.ts) · [Preview revision listener](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/player/native-preview-revision.ts) · [Surface host](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts)

### D. Backend event notifications

| Native event | Frontend consumer | Purpose |
|---|---|---|
| `octavius://project-changed` | Revision mirror and subscribers | Detect changed project slices |
| `octavius://playback-tick` | Transport and playhead infrastructure | Follow native playback |
| Project snapshot via `octavius_get_project` | Hydration/reconciliation paths | Recover authoritative project state |

The project-change event carries change information. It does not necessarily contain the complete project. A separate snapshot request is used when full reconciliation is required.

## 4. Classification of major Timeline operations

| Operation | Frontend | Backend | Feedback |
|---|---|---|---|
| Select clip | Hit test and selection state | Mirrored when routed | Usually local immediate |
| Select forward on track | Collect intent | `octavius_track_forward_selection` | IDs returned |
| Move clip | Drag, snap, linked preview | Commit move and overwrite | Receipt and revision |
| Trim clip | Frame quantization and source-rate calculation | Apply final trim | Receipt and reconciliation |
| Ripple trim | Calculate requested edge and ripple mode | Apply edit affecting other clips | Revision and updated project |
| Split | Build command at time | Execute project mutation | Receipt |
| Delete | Select targets and construct command | Delete project entities | Receipt |
| Ripple delete | Plan affected ranges | Execute native edit | Result through dispatch |
| Copy | Local clipboard handling | Native clipboard path | Async response |
| Cut | Copy then delete flow | Native mutation | Separate results |
| Paste | Determine intent and destination | Native paste or fallback path | Project refresh |
| Add track | Build track identity | Store track | Receipt |
| Reorder track | Compute intended order | Update project | Revision |
| Mute/solo | Toggle requested state | Apply native state, affect audio plan | Event/driver response |
| Transition resize | Draw temporary duration | Commit transition change | Receipt |
| Source insert | Validate range and plan shift | Submit owned batch | Batch result |
| Waveform | Draw peaks | Compute/fetch peaks | Peak data |
| Spectrogram | Visualization and FFT path | Audio data may be native | Audio data response |
| Seek | Immediate visual position | Native seek | Transport response |
| Play/pause | Button and intent | Clock and audio execution | Response and ticks |
| Zoom/scroll | Geometry and DOM | No rendering work required | Local |
| Marker | Build marker | Persist via routed command | Revision |
| Caption import/generation | UI, parsing or job coordination | Depends on chosen caption path | Job/import results |

## 5. How difficult operations coordinate

### Clip dragging

1. Frontend captures the original clip and project generation.
2. Pointer movement is processed through animation-frame scheduling.
3. The snap engine calculates candidate boundaries.
4. Linked clips can move together in the local projection.
5. On release, the destination is checked again.
6. New tracks may be created, including paired audio tracks.
7. Move commands and `RESOLVE_OVERWRITE` are assembled.
8. The native batch is submitted with revision checks.
9. Reconciliation is requested after completion or failure.

**Performance concern** — snapping scans clip collections. Large timelines can increase pointer-processing cost. The native commit also depends on the revision still being valid.

### Trimming

1. Convert pointer distance into timeline milliseconds.
2. Quantize the change to sequence frames.
3. Convert display-time delta into source-time delta using clip speed.
4. Reverse the source edge for reversed clips.
5. Preview locally.
6. Submit the final trim when the gesture ends.

Escape cancels the gesture. Window blur follows the completion handler, which can commit the current trim.

### Multiple simultaneous edits

The native projection machinery tracks transaction ownership and project generation. The command mailbox serializes native work and can supersede pending interactive updates.

This provides coordination, with limitations.

- An in-flight command cannot simply be preempted.
- A stale revision can cause a commit to be declined.
- Project switching invalidates old ownership.
- Some callers dispatch without awaiting the native result.
- Several commands may need a batch to maintain consistency.
- A rejected edit may require fetching the authoritative project again.

[Projection transactions](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts) · [Projection commit](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-projection-commit.ts) · [Command mailbox](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/command-mailbox.ts)

## 6. Which connections are fast?

| Connection | Expected behavior | Evidence level |
|---|---|---|
| Pointer → local drag preview | Responsive, frame-scheduled | Source-based |
| Scroll → ruler | Local rendering | Source-based |
| Playhead animation | Local visual updates | Source-based |
| UI → native edit batch | IPC and reducer dependent | Unmeasured |
| Native → project event | Asynchronous notification | Unmeasured |
| Seek → preview frame | Decode/render dependent | Unmeasured |
| Waveform request | Can be expensive on uncached media | Source-based |
| Full project hydration | Sensitive to project size | Unmeasured |
| Native mailbox | Serial execution can queue work | Source-based |
| Snap calculation | Sensitive to clip count | Source-based |

I cannot honestly assign measured millisecond timings or certify error-free concurrent operation from source inspection alone.

## 7. Framework and infrastructure ownership

| Technology | Timeline role |
|---|---|
| React | Components, menus, interaction state |
| TypeScript | Geometry, gestures, snapping, command planning |
| DOM/CSS | Clip layout, scrolling and visual controls |
| Canvas 2D | Ruler and waveform-related drawing |
| Tauri IPC | Frontend/native command transport |
| Rust | Native project execution and transport |
| Native audio | Playback and audio processing |
| GStreamer / wgpu | Native preview media/rendering infrastructure |
| Web Audio/browser facilities | Selected fallback or audio-data paths |

The Timeline does not need to invoke GStreamer for every mouse movement. Its editing interaction layer is predominantly TypeScript, with native execution at specific boundaries.

## 8. Professional editor assessment

The most important boundary is between **temporary interaction state** and **committed project state**.

| Priority | Area | Finding |
|---|---|---|
| High | Edit consistency | Optimistic state must reconcile with native results |
| High | Concurrent edits | Revision fences and ownership matter across overlapping operations |
| High | Cut/paste | Separate asynchronous steps deserve failure testing |
| High | Playback/preview | Native clock, audio and displayed frames must agree |
| Medium | Large projects | Snap scans and full-state hydration can become expensive |
| Medium | Error reporting | Fire-and-forget dispatch can show success before native completion |
| Medium | Resource usage | Waveform caches and native preview resources need measured budgets |

**Verification status:** This classification is based on inspected source and bridge definitions. I did not run the application, benchmark latency, or execute concurrency tests. No files were modified. The remaining proof requires integrated tests covering rapid edits, project switching, playback during edits, failed IPC, and large timelines.