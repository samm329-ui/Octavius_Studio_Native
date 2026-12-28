# Octavius Studio — Timeline Stress and Concurrency Report

**Result: the tested Timeline logic has three failing assertions.** The broader integration remains unqualified for cinema-grade reliability.

I executed actual TypeScript implementation code and existing tests. I also ran several deterministic 100,000-iteration stress loops in memory.

## 1. Actual execution results

| Test area | Executed | Result |
|---|---:|---|
| Existing targeted test suite | 221 tests | 218 passed, 3 failed |
| Overwrite geometry | 100,000 iterations | 0 invariant failures |
| Projection ownership | 100,000 scenarios | 228,572 checks passed |
| Command mailbox | 100,000 updates | 0 detected final-value errors |
| Magnetic snapping | 100,000 iterations | 0 detected lock/release errors |

These stress loops exercised selected real TypeScript functions. Native Rust execution, actual GPU rendering and real desktop IPC were not stress-tested in these loops.

### Existing test results

```mermaid
pie title Targeted test results
    "Passed" : 218
    "Failed" : 3
```

### Stress coverage

```mermaid
xychart-beta
    title "Executed stress scenarios and updates"
    x-axis ["Overwrite", "Projection", "Mailbox", "Snap"]
    y-axis "Iterations" 0 --> 100000
    bar [100000, 100000, 100000, 100000]
```

## 2. Confirmed failing areas

| Priority | Failure | Evidence |
|---|---|---|
| High | Overwrite keyframe boundaries | Head trim produces an additional boundary keyframe that the test does not expect |
| Medium | Malformed animation rejection contract | Correctly throws in the tested case, but the error message differs from the expected contract |
| High | Audio parameter synchronization test | Stale-response rejection count was `0`, expected `1` |

### Failure 1 — Animated clip overwrite

**Source:** [timeline-overwrite.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-overwrite.ts)

**Test:** [timeline-overwrite-keyframes.test.ts](D:/Octavius_Studio_Native/apps/editor-ui/tests/timeline-overwrite-keyframes.test.ts)

When an animated clip is overwritten at its head, the resulting keyframe collection contains an additional synthesized keyframe at time zero.

This could be intentional interpolation preservation. The current test expects only surviving authored keyframes.

**Risk**

- Preview animation may differ from expected animation.
- Native and frontend keyframe partitioning need parity verification.
- Undo and subsequent trims could operate on different keyframe collections.

**Required resolution**

Define the expected boundary-keyframe contract, then compare TypeScript and Rust output for identical inputs.

### Failure 2 — Malformed keyframes

The test expects `Malformed keyframe track`.

The implementation throws `Unsupported or malformed animated curve; overwrite rejected`.

The tested invalid input is rejected. The assertion failure establishes a contract mismatch, not evidence of corrupted state.

### Failure 3 — Audio parameter synchronization

**Source:** [audio-param-sync.ts](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts)

The test failed twice across separate executions of the targeted tests.

The implementation requires an installed audio session token. The test does not explicitly install one. The execution path can reject the update before reaching the mocked transport.

**Likely cause:** test setup no longer satisfies the session ownership requirement. A real native audio failure has not been established.

---

# 3. Timeline multiverse tree

The central problem is the number of possible states and event orderings.

```mermaid
flowchart TD
    A["Timeline state"] --> B["Interaction"]
    A --> C["Native activity"]
    B --> D["Select"]
    B --> E["Move"]
    B --> F["Trim"]
    B --> G["Split / delete"]
    B --> H["Seek / playback"]
    B --> I["Track / media operations"]
    E --> J["Local projection"]
    F --> J
    G --> J
    I --> J
    J --> K["Native command queue"]
    K --> L["Rust execution"]
    L --> M["Accepted"]
    L --> N["Rejected / unknown"]
    M --> O["Revision event"]
    N --> P["Reconciliation"]
    O --> P
    P --> Q["Updated UI"]
    H --> R["Native transport and audio"]
    R --> S["Playback ticks / frames"]
    S --> Q
```

Every branch can intersect with

- Project switching
- Undo or redo
- Playback or pause
- Another edit
- Window blur
- Escape or pointer cancellation
- IPC delay or failure
- Native revision changes
- Media decoding delays
- Audio session replacement

These intersections are where the greatest uncertainty lies.

## 4. Where the tested 100,000 overwrite cases went

The stress test used six geometry classes, with varying clip positions, durations, playback rates and reverse flags.

```mermaid
xychart-beta
    title "Overwrite stress distribution"
    x-axis ["Disjoint", "Head", "Tail", "Split", "Cover", "Touch"]
    y-axis "Cases" 0 --> 20000
    bar [16667, 16667, 16667, 16667, 16666, 16666]
```

The checked invariants were

- Moving clip survives.
- No remaining same-track overlap with the moving clip.
- Surviving display intervals have positive duration.
- Surviving source intervals have positive duration.

**Limitation:** these checks do not establish exact source-frame correctness, animation parity, linked-track behavior or Rust parity.

---

# 5. Failure exposure by subsystem

| Subsystem | Main risk | Evidence |
|---|---|---|
| Overwrite geometry | Incorrect residual intervals | 100,000 selected cases passed |
| Animated overwrite | Keyframe boundary disagreement | Confirmed test failure |
| Snap | Stale lock across gestures | 100,000 isolated reset/lock/release cases passed |
| Projection ownership | Stale draft overwrites newer draft | 228,572 selected checks passed |
| Mailbox | Obsolete slider updates execute | 99,000 superseded, final values correct |
| Audio synchronization | Session replacement and stale responses | Test failure, likely fixture/session mismatch |
| Native commit | Revision changes before commit | Source-level risk |
| Project switching | Late response from previous project | Source-level risk |
| Playback | Clock, audio and frame disagreement | Contract tests only |
| Clipboard | Copy succeeds or fails independently of delete | Source-level risk |
| Rendering | Old frame arrives after newer seek | Existing targeted contract tests passed |
| Resource management | GPU/audio buffers under prolonged stress | Not measured |

**Important:** the colors below indicate engineering priority, not measured failure probability.

```text
Animation overwrite       █████  Confirmed assertion failure
Audio session handling    █████  Confirmed assertion failure
Native commit ownership   █████  High-risk intersection
Project switch + edits    █████  High-risk intersection
Playback + seek + edit    █████  High-risk intersection
Clipboard cut/paste       ████░  Async sequencing risk
Large timeline snapping   ███░░  Scaling risk
Ruler and viewport        ██░░░  Mostly local
```

# 6. Critical operation combinations

These are the combinations I would prioritize for cinema-grade qualification.

| Sequence | Potential failure | Current status |
|---|---|---|
| Move → project switch → late commit | Edit reaches wrong project | Ownership guards exist; full runtime unverified |
| Trim → Escape → late response | Cancelled trim reappears | Guarded in projection logic |
| Trim → blur | Partial trim commits on focus loss | Source confirms completion behavior |
| Move → another move on same clip | Old draft wins | Latest-target checks tested |
| Move → unrelated edit → release | Revision fence rejects move | Possible rejection |
| Split → overwrite animated clip | Keyframes duplicated or shifted | Related failing test |
| Cut → native copy failure → delete | Clipboard and project diverge | Source-level risk |
| Paste → project refresh failure | UI may retain stale state | Needs injected failure |
| Play → seek → pause → play | Clock and audio disagree | Transport contract tests passed |
| Seek A → seek B → frame A arrives | Stale frame displayed | Preview guards exist |
| Audio slider → session replacement | Old session update applied | Token checks exist; native behavior unverified |
| Ripple delete → locked linked track | Sync or lock policy violated | Needs cross-track integration test |
| Drop media → create track → cancel | Orphan track or partial edit | Needs rollback testing |
| Undo → pending edit → redo | History and project diverge | Requires native integration test |

# 7. Frontend/backend crossing points

```mermaid
flowchart LR
    A["React Timeline"] --> B["TypeScript gesture logic"]
    B --> C["Optimistic project state"]
    B --> D["Native bridge"]
    D --> E["Tauri IPC"]
    E --> F["Rust reducer"]
    F --> G["Receipt and revision"]
    G --> D
    F --> H["Project changed event"]
    H --> C
    F --> I["Preview and audio systems"]
    I --> J["Frames and transport ticks"]
    J --> A
```

### Frontend-owned

Pointer tracking, geometry, zoom, scroll, snapping, temporary clip positions, selection visuals, menus and ruler drawing.

### Backend-owned in native-authority mode

Committed project mutations, native history, playback clock, native rendering, audio execution and native media processing.

### Round-trip operations

Move, trim, split, delete, overwrite, track changes, source insert, transport seeks and preview requests.

### Backend-initiated notifications

- `octavius://project-changed`
- `octavius://playback-tick`

A change event is not a full project snapshot. Reconciliation may separately request `octavius_get_project`.

# 8. Segregation required to prevent interference

I recommend explicitly testing these ownership boundaries.

| State domain | Owner | Must not be overwritten by |
|---|---|---|
| Pointer gesture | Frontend gesture session | Old gesture completion |
| Temporary clip projection | Current gesture | Stale native hydration |
| Committed project | Native authority | Old frontend snapshot |
| Playback position | Native clock on desktop | Stale seek response |
| Audio session | Current native session token | Previous session updates |
| Preview frame | Current request/revision | Older render completion |
| Project identity | Project generation | Previous project requests |
| Undo history | Native history in authority mode | Duplicate local history |

Existing protections include revision fences, project generation, command mailbox ordering, projection ownership and audio session tokens.

Relevant code:

- [Projection transactions](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts)
- [Command mailbox](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/command-mailbox.ts)
- [Native content driver](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/native-content-driver.ts)
- [Audio parameter synchronization](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts)
- [Preview revision handling](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/player/native-preview-revision.ts)

# 9. Why 100,000 iterations cannot cover every permutation

Even 20 distinct operations have approximately **2.43 quintillion** possible orderings before adding timing, clip properties or failure conditions.

```text
20! = 2,432,902,008,176,640,000
```

The practical approach is a combination of

1. Exhaustive testing of small state machines.
2. Seeded randomized testing for larger combinations.
3. Controlled asynchronous scheduling.
4. Fault injection at every IPC boundary.
5. Native/frontend differential testing.
6. Long-running real desktop resource tests.

# 10. Qualification plan

| Gate | Acceptance requirement | Current status |
|---|---|---|
| Geometry | No invalid intervals or unintended overlaps | Selected stress cases pass |
| Animation | Identical surviving keyframes and interpolation | Failing test |
| Audio ownership | Old session cannot alter current session | Test needs investigation |
| State ownership | Stale drafts cannot replace newer drafts | Selected checks pass |
| Native parity | Same TS/Rust outcome for identical edits | Not established |
| IPC failure recovery | No lost or duplicate committed edits | Not established |
| Playback synchronization | Audio, clock and pixels agree | Not established |
| Resource bounds | Stable memory under prolonged editing | Not measured |
| Undo/redo | Exact state restoration across mixed operations | Partial contract coverage |

## Final assessment

The tested geometry, snapping, mailbox and projection safeguards performed well within the selected scenarios. **The Timeline is not yet proven safe across all concurrent operations.**

The immediate priorities are the three failing assertions, native/TypeScript parity for animated overwrite, and controlled tests for project switching, delayed IPC, playback during editing and undo during pending commits.

No source files were modified. The stress runs were in memory. The reported results are actual execution results for the selected tests, with untested native and GPU behavior explicitly excluded.