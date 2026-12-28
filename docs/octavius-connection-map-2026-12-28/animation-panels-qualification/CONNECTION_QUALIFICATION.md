# Animation connection qualification

## Scope and baseline

This pass covers connections among Keyframes, the keyframe strip, Curve, Transitions, Effect Controls, Timeline, transport, native project state, Preview, audio and export. It follows actual callers in the current checkout, including conditional native and local routes. It does not qualify interpolation mathematics, maximum track capacity, physical display or device playback. Those are separate workstreams requested after connection discovery.

Observed branch `production-readiness`, HEAD `b060c35b3`. The working tree may change independently. The [connection register](connection-register.md) describes the routes. The [failure register](connection-failures.md) distinguishes observed code behavior from possible failures. The [evidence ledger](connection-evidence.md) records the tests run in this pass.

## Verdict conventions

**Source established** means a caller and consumer were found. **Contract pass** means a relevant automated test passed with the stated scope. **Unverified** means the complete live loop has not been demonstrated. **Source inconsistency** describes a specific difference in code. **Fail** is reserved for a reproduced failing criterion. A contract pass does not qualify a physical frame or native device.

## Connection graph

```mermaid
flowchart TD
  E[Effect Controls] --> K[Shared keyframe store]
  K --> KP[Keyframe panel and strip]
  KP --> K
  K --> C[Curve graph and staged track]
  C --> D[Editor projection and dispatch]
  K --> D
  T[Timeline transition and clip selection] --> TP[Transitions panel]
  TP --> D
  T --> D
  D --> I[Native IPC mailbox]
  I --> R[Rust project and history]
  R --> A[Receipt or boolean result]
  R --> V[Project changed event]
  A --> D
  V --> M[Revision mirror]
  M --> P[Preview refresh or active playback]
  R --> S[Native scene and export snapshot]
  S --> P
  S --> X[Export renderer and encoder]
  P --> N[Native program surface]
  K --> U[Audio parameter queue]
  U --> Q[Native audio session]
  H[Timeline playhead / seek] --> B[Native transport and audio]
  B --> M2[Transport ticks and anchors]
  M2 --> H
  H --> KP
  H --> E
  H --> C
```

The graph shows dependencies, not a promise that every arrow fires on every edit. A revision event carries change information. Full project hydration occurs on explicit reconciliation, history and project-loading paths. It is not guaranteed by the event alone. The native program sink currently drops unsuccessful presents. Private inspection PNGs have a separate response route.

## Timing and value ownership

- Timeline time is in milliseconds. The frontend `getClipLocalTimeMs` computes `max(0, timelineMs - clip.display.from)`. Navigation back to the timeline adds the clip start. Source-media time and retiming are separate mappings and require their own verification.
- Effect controls display the static control value when no track is animated, and sample the track at clip-local time when animated. The keyframe store's `getValue` falls back to the property default when no track exists. A default can differ from the clip's static value, so callers must supply the intended base value when creating a first key.
- Keyframe data stores times, values and interpolation or handles. Curve edits stage changes to that same track representation. The graph samples a frontend evaluator for display. Native scene conversion and export use canonical track data and native evaluation. Agreement at a given time and revision requires parity tests.
- Rust owns committed project content and history in native authority mode. The frontend owns selection, focus, draft interaction and an optimistic projection. The live audio session is a separate consumer with its own token and update queue.
- A displayed control value, accepted project edit, submitted GPU image and physically displayed frame are separate milestones.

## Scheduling interpretation

Local selection and pointer feedback avoid IPC. Track writes and slider updates can coalesce. Preview's 33 ms interactive throttle and 120 ms trailing debounce are configured scheduling intervals. They are not measured input-to-display latency. A fenced native operation can wait behind earlier work, and frame rendering depends on media, GPU and surface availability.

## Next qualification stage

Use the [failure register](connection-failures.md) for live rejection and ordering checks. Capture project identity, revision, command, receipt, selected clip/property, playhead and presented frame identity. Then perform the separate numerical, multitrack capacity and Preview/export parity work described in the supplied qualification scope. No capacity or release claim is made here.
