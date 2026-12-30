## Practical Timeline stress results

I ran a bounded, seeded stress test against the actual Timeline TypeScript implementation.

### Results

| Test | Volume | Detected failures |
|---|---:|---:|
| Overwrite geometry | 100,000 cases | 0 |
| Split → move → trim → undo → redo | 100,000 operations | 0 |
| Projection ownership | 100,000 scenarios | 0 |
| Mailbox updates | 100,000 updates | 0 |
| Magnetic snapping | 100,000 cases | 0 |
| Delayed reconciliation | 3,000 scenarios | 0 stale applications |
| Existing targeted tests | 221 tests | **3 failed** |

### Mixed-operation stress

```mermaid
xychart-beta
    title "Executed mixed operations"
    x-axis ["Split", "Move", "Trim", "Undo", "Redo"]
    y-axis "Operations" 0 --> 20000
    bar [20000, 20000, 20000, 20000, 20000]
```

Across 20,000 scenarios, I varied playback speed, reverse direction, clip duration and split position.

The test checked positive clip intervals, track membership and exact clip-state restoration after undo/redo. **60,000 invariant checks passed.**

### Asynchronous race testing

| Scenario | Runs | Stale state applied |
|---|---:|---:|
| New draft during native-state read | 1,000 | 0 |
| Project generation changes during read | 1,000 | 0 |
| Gesture cancelled during read | 1,000 | 0 |

These tests used controlled asynchronous responses through the real projection coordinator.

## Where problems remain

```text
Timeline qualification
│
├── PASS  Selected geometry invariants
├── PASS  Mixed edit and history checks
├── PASS  Projection ownership checks
├── PASS  Mailbox coalescing
├── PASS  Snap lock/release
│
├── FAIL  Animated overwrite boundary assertion
├── FAIL  Malformed-animation error contract
├── FAIL  Audio synchronization test
│
└── UNTESTED
    ├── Real Rust execution under load
    ├── Desktop IPC failures
    ├── GPU memory and frame stability
    ├── Native audio session replacement
    └── Preview/export parity
```

### Highest-priority findings

1. **Animated overwrite** creates a boundary keyframe that an existing test does not expect. Whether that is incorrect requires checking interpolation and native parity.
2. **Malformed animation** is rejected, but the error message differs from the test contract.
3. **Audio synchronization** fails a stale-response assertion. The test appears to lack the session token now required by the implementation.

All three failures reproduced in a separate test run.

### Important queue result

Of 100,000 interactive updates, the mailbox executed 1,000 final updates and superseded 99,000 obsolete updates. The final values matched expectations in the tested batches.

## Conclusion

The selected frontend editing logic handled the tested workload successfully. The greatest remaining uncertainty is the **real frontend–Rust–audio–GPU boundary**.

For cinema-grade qualification, the next valuable test is a bounded native integration run that deliberately delays, rejects and reorders responses during edits, playback and project switching.

These results are source-level and in-memory execution evidence. They do not establish error-free desktop operation. No repository files were modified.

## Timeline recheck — verified failure analysis

I investigated the actual failure paths more closely. **There are now two concrete behavioral problems reproduced in memory**, plus a frontend/backend parity concern.

The earlier 100,000-iteration tests missed these cases because they used mostly ordinary clips and successful responses.

### 1. Confirmed problems

| Priority | Problem | Evidence |
|---|---|---|
| **P1** | Overwrite leaves overlapping clips when a linked companion is locked | Reproduced |
| **P1** | Superseded audio failures still trigger the failure handler | Reproduced |
| **P1** | Old audio-session responses can be accepted after session replacement | Reproduced with controlled responses |
| **P2** | Linked-clip matching differs between TypeScript and Rust | Source comparison confirmed |
| **P2** | Valid animated color tracks cannot be split in the tested path | Reproduced |
| **P3** | Existing malformed-keyframe test expects an outdated error message | Confirmed assertion mismatch |

## 2. Overwrite with locked linked audio

This is the most important editing issue I found.

### Reproduction

Initial state

```text
Video V1    [ BASE 0----------------4000 ]
            [                            ] [ MOVER 5000–6000 ]

Audio A1    [ LINKED AUDIO 0--------4000 ]
              TRACK LOCKED
```

Move `MOVER` to 1000 ms, then resolve overwrite.

### Actual result

```text
Video V1    [ BASE 0----------------4000 ]
                  [ MOVER 1000–2000 ]

Audio A1    [ LINKED AUDIO 0--------4000 ]
              TRACK LOCKED
```

**The move succeeds and overwrite resolution leaves the overlap intact.**

The TypeScript planner skips the linked group when any companion is locked. The move has already occurred.

The Rust implementation also contains a skip for locked linked companions. I inspected that logic but did not execute the native reducer.

### Required behavior

The edit should have a defined atomic outcome.

- Reject the move if the intended overwrite would require modifying locked content.
- Or explicitly support overlapping clips with a defined compositing policy.

For the current overwrite workflow, I recommend rejecting the entire move before committing it.

**Source**

[Timeline overwrite planner](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/timeline/timeline-overwrite.ts)

[TypeScript reducer](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/engine/engine-core/reducer.ts)

[Rust timeline operations](D:/Octavius_Studio_Native/rust/engine/crates/octavius-core/src/timeline_ops.rs)

---

## 3. Audio synchronization failure handling

I tested three controlled cases against the actual `AudioParamSyncController`.

| Scenario | Native mock calls | Stale rejected | Failure callbacks |
|---|---:|---:|---:|
| No session token | 0 | 0 | 2 |
| Old successful update superseded | 2 | 1 | 0 |
| Old failed update superseded | 2 | 0 | **1** |

### What breaks

```text
Audio parameter = 1
        |
        v
Request A begins
        |
Audio parameter = 2
        |
        v
Request A fails late
        |
        v
Failure handler still runs
        |
        v
Request B succeeds
```

The success handler checks the request sequence. The failure handler checks the context epoch but does not check whether a newer update superseded the request.

The default failure handler can mark native audio stale and schedule a rebuild.

This creates a plausible unnecessary interruption when an obsolete request fails after a newer value has been queued.

### Session replacement

A separate controlled test produced

```json
{
  "requestTokens": ["old"],
  "currentToken": "new",
  "currentMarks": 1,
  "staleRejected": 0
}
```

The old response still called `onSessionCurrent` after the token changed.

Whether this causes audible disruption in the desktop application depends on session lifecycle and the native driver. The callback behavior itself is reproduced.

**Source**

[Audio parameter sync](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts)

[Native audio driver](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/player/native-audio-driver.ts)

### Recommended correction

Validate request sequence, context epoch and session ownership on both success and failure paths. Preserve error reporting for genuinely current failures.

---

## 4. Linked clip frontend/backend mismatch

The TypeScript overwrite planner matches linked companions using exact equality.

```ts
c.display.from === clip.display.from
c.display.to === clip.display.to
```

Rust uses a tolerance of less than `0.5 ms` for each boundary.

### Tested example

```text
Video:  0.0 ───────────── 4000.0 ms
Audio:  0.1 ───────────── 4000.1 ms
```

After overwriting video between 1000 and 2000 ms, the TypeScript result retained the entire audio companion.

With precisely equal boundaries, both video and audio were split.

| Offset | TypeScript outcome |
|---|---|
| 0 ms | Both edited |
| 0.1 ms | Only video edited |

The Rust source would include the near-matching companion under its tolerance rule. Native execution parity remains to be verified.

This is a credible source of temporary frontend/native disagreement.

**Recommendation** define one shared timebase and linked-boundary policy, then test both implementations against the same fixtures.

---

## 5. Animated color split

The keyframe sampler successfully interpolated a red-to-blue color track.

```text
At 0 ms       #FF0000
At 500 ms     #800080
At 1000 ms    #0000FF
```

The split planner declined the same linear color track.

The reducer also left a clip unchanged when splitting an animated color fixture at its midpoint.

This establishes a supported sampling operation with a restricted editing path. It may be an intentional limitation, but the UI needs to explain a declined split if this is a supported authoring workflow.

[Keyframe sampler](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/engine/keyframe-engine/part_01.ts)

[Keyframe split planner](D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/engine/engine-core/split-keyframes.ts)

---

## 6. Reassessment of the three earlier failed tests

| Earlier failure | What the deeper check established |
|---|---|
| Extra boundary keyframe | The planner deliberately synthesizes boundary values to preserve interpolation. The test expects authored keys only. Contract disagreement remains. |
| Malformed keyframe error | The planner rejects malformed data. The failure is the expected error string. |
| Audio stale-response count | The test lacks a session token. With a token, the successful supersession test behaves as expected. A separate stale-failure problem remains. |

I would avoid treating all three failed assertions as three confirmed production defects.

### Additional interpolation checks

I sampled 3,000 split curves across linear, hold, Bezier, easing and preset modes.

| Mode | Cases | Maximum sampled numeric difference |
|---|---:|---:|
| Linear | 500 | 0.000000000000021 |
| Hold | 500 | 0 |
| Bezier | 500 | 0.0000143 |
| Ease-in | 500 | 0.0000131 |
| Ease-out | 500 | 0.0000131 |
| Ease-in-out | 500 | 0.0000099 |
| Preset | 500 | 0.0000201 |

These small differences need an agreed numerical tolerance. They do not establish visible rendering defects.

## 7. Failure map

```mermaid
flowchart TD
    A["Timeline edit"] --> B["Check target and linked tracks"]
    B --> C["Move local clip"]
    C --> D["Resolve overwrite"]
    D --> E{"Linked track locked?"}
    E -->|No| F["Trim / split / delete"]
    E -->|Yes| G["Skip neighbor"]
    G --> H["Confirmed overlap remains"]
    H --> I["Native commit and reconciliation"]
```

```mermaid
flowchart TD
    A["Audio update A"] --> B["A in flight"]
    B --> C["Update B queued"]
    C --> D{"A completes"}
    D -->|Success| E["Sequence checked"]
    D -->|Failure| F["Failure handler"]
    F --> G["Possible audio invalidation"]
```

## 8. What the previous stress results actually establish

| Area | Confidence after recheck |
|---|---|
| Basic clip geometry | Good for tested inputs |
| Split/move/trim/undo | Good for selected single-clip scenarios |
| Linked locked-track editing | **Failure reproduced** |
| Audio success supersession | Passed controlled test |
| Audio failure supersession | **Failure reproduced** |
| Audio session replacement | Ownership gap reproduced in isolation |
| TypeScript/Rust parity | **Potential mismatch identified** |
| Native desktop execution | Unverified |
| GPU and audio resource stability | Unmeasured |

The previous stress tests did not exercise every operation combination. Their passing results should not be interpreted as a clean release qualification.

## 9. Recommended repair order

1. **Make overwrite and move atomic** when locked linked tracks are involved.
2. **Correct audio response ownership** for stale success and failure callbacks.
3. **Unify linked-boundary matching** between TypeScript and Rust.
4. **Define animated-keyframe split behavior**, including color tracks.
5. **Update test contracts** only after confirming the intended boundary semantics.
6. **Run native differential tests** using identical project inputs and compare resulting geometry, keyframes and track membership.

## Verification status

I reproduced the findings using the actual TypeScript implementation with controlled in-memory inputs. I also inspected the corresponding Rust paths. I did not run the desktop application or native integration tests.

**No repository files were changed.** The confirmed issues remain open.