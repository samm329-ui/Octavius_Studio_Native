# Octavius Studio Native — Master Engineering Implementation Specification

**Scope** — Native architecture, subsystem ownership, resource management, migration and desktop qualification.

**Status** — Proposed implementation specification. Source inspection and historical test results inform this plan. No release approval is implied.

**Relationship to existing documents** — This specification consolidates the desktop architecture investigation, Workstream G resource audit, three-priority consolidation plan, regression investigation and subsequent engineering verdict. Preserve the existing evidence and qualification reports in this directory. The earlier whole-repository unification specifications remain relevant. Reconcile overlapping requirements with [02_AUTHORITATIVE_CONTRACTS.md](02_AUTHORITATIVE_CONTRACTS.md), [03_UNIFIED_DEFECT_CATALOGUE.md](03_UNIFIED_DEFECT_CATALOGUE.md) and [08_REQUIREMENT_TRACEABILITY_MATRIX.md](08_REQUIREMENT_TRACEABILITY_MATRIX.md) before changing shared contracts. Record conflicts and decisions in [07_CONTRADICTION_LOG.md](07_CONTRADICTION_LOG.md).

## 1. Executive decision

Keep React/TypeScript as the complete interactive interface, Tauri as the desktop host, and Rust as the authority for committed editing state and native processing. Preserve working native capabilities and complete the contracts between them. Target predictable behavior on an 8 GB Windows machine, with measured limits for more constrained configurations.

The implementation sequence is

1. Establish a current baseline and decision register.
2. Stabilize native command confirmation, reconciliation and history.
3. Qualify panels and core editing, including the historical failing tests.
4. Complete native startup restoration and safe persistence migration.
5. Consolidate durable matte revision storage.
6. Extend existing resource admission and workload coordination.
7. Measure and optimize snapshot and preview costs.
8. Remove proven redundant components and qualify the release.

Instrumentation and independent read-only investigations can proceed early. Changes to ownership or storage must respect the dependencies and gates below.

## 2. Evidence and scope

### 2.1 Baseline observed during the architecture review

| Item | Observed value |
|---|---|
| Branch | `production-readiness` |
| HEAD | `f26309319155f756ac4d6c472c6df07c44bf36f2` |
| Tracked files | 9,355 |
| Modified / deleted / untracked entries | 167 / 50 / 40 |
| Source files scanned for architectural signals | Approximately 3,633 |

These values describe the reviewed checkout. Refresh them before implementation. The working tree contained substantial existing changes. Preserve unrelated modifications and coordinate ownership.

### 2.2 Source coverage

| Area | Files scanned | Responsibility |
|---|---:|---|
| `apps/editor-ui/src` | 935 | UI, interaction, bridge, projections |
| `apps/editor-ui/tests` | 397 | Frontend and native contract tests |
| `apps/desktop/src-tauri/src` | 269 | Desktop host, IPC, services |
| `rust/engine` | 939 | Project model, editing, media, playback, persistence |
| `rust/export` | 586 | Evaluation, rendering, decode, encode, resource protocols |
| `connector` | 57 | External service integration |
| `verify` | 72 | Verification scripts and contracts |
| `tools` | 35 | Engineering utilities |
| `scripts` | 4 | Repository automation |
| Other source areas | 339 | Additional infrastructure |

The scan searched source text for cloning, storage, Base64, reservations, blocking work, dispatch and frame callbacks. Principal boundaries were inspected directly. This is not a line-by-line semantic proof of every source file. Binary assets and vendored source were excluded from the pattern scan. Text occurrences include tests and comments and do not establish runtime frequency.

### 2.3 Evidence labels

| Label | Meaning |
|---|---|
| Source confirmed | Relevant code was inspected |
| Previously tested | A supplied report records a test result |
| Runtime confirmed | A new execution demonstrated the behavior |
| Inferred risk | Code permits a cost or failure that needs measurement |
| Proposed | Design or policy awaiting implementation |
| Unverified | Evidence is insufficient |

No new builds, full test runs or hardware benchmarks were performed in the read-only architecture review. Historical results must be refreshed on the implementation baseline.

## 3. Current architecture and target boundaries

```mermaid
flowchart TD
    UI["React / TypeScript editor"] --> BR["Tauri command bridge"]
    BR --> STORE["Rust authoritative Store"]
    STORE --> HIST["History / fences / receipts"]
    STORE --> EVENTS["Revision and projection updates"]
    EVENTS --> UI
    STORE --> SNAP["Render snapshot"]
    SNAP --> EVAL["Native evaluation"]
    EVAL --> PREVIEW["Preview rendering"]
    PREVIEW --> SURFACE["Native presentation surface"]
    EVAL --> EXPORT["Export pipeline"]
    STORE --> MEDIA["Media and decode services"]
    STORE --> AUDIO["Program and source audio"]
    STORE --> SAVE["Persistence and recovery"]
    STORE --> MATTE["Matte references and storage"]
    GOV["Existing pressure and admission infrastructure"] -.-> PREVIEW
    GOV -.-> MEDIA
    GOV -.-> EXPORT
    GOV -.-> MATTE
    GOV -.-> AUDIO
```

This diagram shows logical responsibilities. Resource-admission coverage and some durable matte responsibilities are target improvements, not claims that every connection already exists.

| Responsibility | Authoritative owner | Interface role |
|---|---|---|
| Committed project | Rust Store | Render projection |
| History | Native transactions and history | Trigger undo/redo and display status |
| Clip timing | Native timeline logic | Drag and display provisional geometry |
| Effects | Native definitions, validation and evaluation | Controls, selection, drafts |
| Keyframes | Native model and evaluation | Interactive keyframe editing |
| Text | Native project model and typography evaluation | Text entry, IME, formatting, handles |
| Captions | Native planning and committed timing | Import selection, editing and grouping UI |
| Rendering | Native evaluation and rendering | Monitor controls and status |
| Audio | Native session services | Transport and mixer controls |
| Media | Native asset and decoder services | Browsing and placement |
| Persistence | Native save and recovery | File dialogs and progress |
| Matte revisions | Currently browser revisions plus native staging | Rotoscope interaction |
| Resources | Existing native pressure and reservation mechanisms | Status and actionable errors |

Selection, focus, viewport state, text drafts, accessibility and provisional gesture feedback belong in the frontend. Committed timing, rendering and durable history must have one authoritative interpretation.

## 4. Architecture decision register

| ID | Component | Decision | Condition or reason | Phase |
|---|---|---|---|---|
| AD-001 | React panels | KEEP | Preserve interaction design | All |
| AD-002 | Rust Store and reducers | KEEP | Canonical project state | 1 |
| AD-003 | Native history | KEEP | Preserve transactional undo/redo | 1–2 |
| AD-004 | Revision fences and receipts | KEEP | Stale work and idempotency protection | 1 |
| AD-005 | Frontend projection | KEEP / HARDEN | Required for UI rendering | 1 |
| AD-006 | Frontend authoritative reducers | CONSOLIDATE | Only after native behavior is qualified | 1–2 |
| AD-007 | AI edit confirmation | REPLACE behavior | Some paths inspect state before confirmation | 1 |
| AD-008 | Native preview surface | KEEP | Existing presentation path | 2, 7 |
| AD-009 | Frame streaming | INVESTIGATE | Identify consumers and fallback needs | 7 |
| AD-010 | Program and source audio | KEEP / AUDIT | Distinct responsibilities | 2, 5 |
| AD-011 | Legacy audio sink | INVESTIGATE | Prove duplicate activation before retirement | 2, 7 |
| AD-012 | Browser project autosave | MIGRATE | Native restoration must work first | 3 |
| AD-013 | Browser recovery backup | KEEP | Protect legacy data | 3 |
| AD-014 | IndexedDB matte revisions | MIGRATE | Preserve exact history | 4 |
| AD-015 | Base64 matte transfer | REPLACE CONDITIONALLY | Benchmark bounded binary transfer | 4 |
| AD-016 | Native matte staging | KEEP / EXTEND | Reuse validation and publication | 4 |
| AD-017 | Masking inference | INVESTIGATE | Evaluate capability parity separately | 4–5 |
| AD-018 | Resource governor | KEEP / EXTEND | Existing pressure management | 5 |
| AD-019 | VRAM reservations | KEEP / EXTEND | Audit allocation coverage | 5 |
| AD-020 | Render scheduler | KEEP / TUNE | Existing priorities and cancellation | 5–6 |
| AD-021 | Project clones | MEASURE / OPTIMIZE | Establish real costs | 6 |
| AD-022 | Derived playback state | KEEP | Needed for evaluation | 6 |
| AD-023 | Source-time mapping | CROSS-VERIFY | Keep provisional UI calculations | 2 |
| AD-024 | FFmpeg | AUDIT | Verify production consumers | 7 |
| AD-025 | GStreamer | AUDIT | Verify plugin dependency closure | 7 |
| AD-026 | ONNX runtime | KEEP PENDING AUDIT | Native inference dependencies | 5, 7 |
| AD-027 | Native VCS and recovery | KEEP | Preserve historical references | 3–4 |
| AD-028 | Derived caches | KEEP / BOUND | Respect active readers | 5 |
| AD-029 | New database engine | DEFER | No demonstrated need | All |
| AD-030 | WebView2 | KEEP | Interface host | All |
| AD-031 | Universal CPU scheduler | DEFER | Extend admission first | 5 |
| AD-032 | Whole-project structural sharing | DEFER | Profile copying and edit cost first | 6 |
| AD-033 | Desktop qualification | REQUIRED | Runtime acceptance gate | 2, 7 |
| AD-034 | Packaging cleanup | CONDITIONAL | Prove lack of required consumers | 7 |

Each decision needs source references, owner, dependencies, implementation status, test evidence and a rollback plan. Link superseded decisions rather than silently dropping findings.

## 5. Native command authority

### 5.1 Source evidence

- `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts`
- `apps/editor-ui/src/features/editor/bridge/native-content-driver.ts`
- `apps/editor-ui/src/features/editor/bridge/native-command-result.ts`
- `apps/editor-ui/src/features/editor/bridge/native-authority-hydrate.ts`
- `rust/engine/crates/octavius-app/src/dispatch_fenced.rs`
- `apps/desktop/src-tauri/src/commands/dispatch.rs`
- `apps/editor-ui/src/features/editor/ai/tools/effects-tools.ts`

The native receipt includes transaction identity, command tag, payload digest, base fence, optional result fence, outcome and entity mappings. The AI effect tool contains fire-and-forget dispatch followed by an immediate projection read. This can report an incorrect result before native execution completes.

### 5.2 Required implementation

1. Inventory committed-edit callers, including AI tools, keyboard shortcuts, timeline gestures and panel actions.
2. Distinguish submitted, committed, rejected, no-op and uncertain outcomes.
3. Validate transaction identity, base fence and command tag before accepting a receipt.
4. Reconcile entity mappings and the native projection without overwriting transient UI state.
5. Fence work by project epoch and generation.
6. Preserve operation-scoped undo and cancellation behavior.
7. Await confirmation when reporting a successful committed edit.
8. Prefer bounded affected-entity results where supported. Avoid full-project reads for every slider update.

### 5.3 Example confirmation pattern

The existing `dispatchAndReadNativeProject` helper is a correctness-oriented starting point. The following is illustrative and must be adapted to actual ID mappings and receipt semantics.

```typescript
const project = await dispatchAndReadNativeProject(
  applyEffect(clipId, kind, params, effectId)
);
if (!project) {
  return { ok: false, error: "The edit was not confirmed." };
}
const applied = project.clips[clipId]?.appliedEffects
  ?.some(effect => effect.id === effectId);
return applied
  ? { ok: true, verified: true, clipId, effectId }
  : { ok: false, error: "The effect could not be verified." };
```

Pass the active edit scope when applicable. Resolve authoritative IDs before checking the result. A null response can hide different failure modes, so use the richer receipt path where uncertainty must be distinguished from rejection. This example is unsuitable as a per-frame slider transport.

### 5.4 Command lifecycle

```mermaid
sequenceDiagram
    participant UI as UI or AI tool
    participant B as Native bridge
    participant R as Rust Store
    participant P as Projection
    UI->>B: Submit command with identity and fence
    B->>R: Execute fenced operation
    R-->>B: Receipt and resulting revision
    B->>B: Validate outcome and project generation
    B->>P: Reconcile affected state
    B-->>UI: Confirm outcome
```

Response and event delivery may arrive in either order. Consumers must not assume that a successful transport response is a committed edit.

### 5.5 Failure and edge cases

| Case | Required behavior |
|---|---|
| Invalid parameter | Reject with useful validation detail |
| Duplicate transaction, same payload | Resolve idempotently |
| Duplicate transaction, different payload | Reject reuse |
| IPC timeout | Query status where supported; preserve uncertainty if unresolved |
| Unknown outcome | Reconcile before offering a retry |
| Project switch before execution | Reject stale request |
| Project switch after execution | Prevent stale UI publication |
| Temporary IDs replaced | Reconcile dependent references |
| Batch invalid | Preserve documented atomicity |
| Undo during pending edit | Enforce ordering and history semantics |
| Gesture cancelled | Restore only the gesture's changes |

A JavaScript timeout does not prove native execution stopped. Do not retry a non-idempotent operation with a fresh transaction ID while its outcome is unknown.

## 6. Editing subsystem qualification

### 6.1 Effect Controls

Keep parameter controls, effect selection, stack ordering, preset browsing and keyframe interaction. Native code owns definitions, validation, effect identity, parameter evaluation, execution and history.

Inspect `panels/effect-controls`, `panels/effect-controls-panel.tsx`, `engine/effect-param-coalescer.ts`, `rust/export/crates/evaluation/src/effect_eval.rs`, `effect_domain.rs` and `rust/engine/crates/octavius-core/src/effects.rs`.

For a gesture, update the local draft immediately, submit bounded native updates under the correct scope, commit one intended history action and reconcile the result. On cancellation, discard provisional state and cancel only the owned native scope.

Test invalid values, range boundaries, effect removal during editing, clip deletion, reordered stacks, animated parameters, simultaneous edits, project switching and undo after release. Verify actual video and audio processing for supported parameters.

### 6.2 Subtitle and captions

Keep `subtitle-panel.tsx`, `subtitle-edit-panel.tsx` and `caption-preview.tsx`. Inspect `rust/engine/crates/octavius-captions`, `octavius-app/src/text_ops.rs` and `commands/captions.rs`.

The frontend may parse SRT/VTT into input records. Rust validates timing, placement, overlaps, word grouping, identity, speaker metadata and animation relationships before committing.

Proposed plan contract, subject to existing type reconciliation

```rust
// Design sketch, not an existing API.
struct CaptionImportPlan {
    project_epoch: Uuid,
    base_revision: u64,
    captions: Vec<PlannedCaption>,
    warnings: Vec<CaptionImportWarning>,
}
```

Validate overlapping, negative, zero-duration and out-of-bounds cues. Preserve IDs, keyframes, transitions and speaker metadata through regrouping. Test Unicode, bidirectional text, multiline cues, cancellation, stale plans, undo/redo and save/reopen.

### 6.3 Text and typography

Keep `text-properties-panel.tsx` and interactive transform handles. Inspect `octavius-app/src/text_ops.rs`, `rust/export/crates/evaluation/src/typography_eval.rs`, `text_render_ir.rs`, `word_animation.rs` and `word_resolve.rs`.

Native evaluation must resolve fonts, shaping, layout, transforms and per-word animation consistently for preview and export. Persist stable font identity and provide explicit missing-font behavior.

Test multiple font styles, variable axes where supported, ligatures, emoji, complex scripts, right-to-left text, wrapping, edits that shift word offsets and reopening with missing fonts.

### 6.4 Timeline and source time

Inspect `engine/clip-source-time.ts`, `engine/clip-time.ts`, `engine/time-scale.ts`, `rust/export/crates/evaluation/src/clip_eval/source_time.rs`, `octavius-app/src/timeline_ops.rs` and `timeline_view.rs`.

Keep provisional drag calculations. Native evaluation decides committed timing and rendered source sampling. Share numerical fixtures for trim, split, reverse, variable speed, nested clips and transitions.

```json
{
  "name": "constant-speed-forward",
  "timelineStartMs": 1000,
  "sourceStartMs": 2000,
  "playbackRate": 2.0,
  "timelineTimeMs": 1500,
  "expectedSourceTimeMs": 3000
}
```

This simple fixture assumes forward constant speed. Specify frame-boundary conventions and tolerances separately for reverse and animated remapping. Compare both implementations against independent expected values.

### 6.5 Transitions and keyframes

Inspect `octavius-app/src/transition_ops.rs`, `keyframe_ops.rs`, `rust/export/crates/evaluation/src/transition_eval.rs` and `keyframe_eval.rs`. Preserve transition placement, relationship IDs and typed interpolation.

Test IN and OUT transitions on one clip, transition ownership after split, overlapping clips, moved keyframes, duplicate times, removed effects, undo/redo and preview/export evaluation.

## 7. Regression qualification

### 7.1 Historical baseline

The previous frontend run reported 4,059 tests, 3,914 passed and 145 failed across 42 files. These are historical results. Refresh them against the current checkout.

See [the failure inventory](../qualification/THREE_PANEL_REGRESSION_FAILURES_2026-12-31.md) and [the panel implementation report](../qualification/THREE_PANEL_IMPLEMENTATION_2026-12-31.md).

### 7.2 Classification

| Category | Example | Required action |
|---|---|---|
| Product defect | AI reports an unconfirmed edit | Correct behavior and add regression |
| Fixture defect | Color Matte DOM mock lacks geometry | Complete fixture |
| Obsolete contract | Preview test expects frame events | Test current surface behavior |
| IPC contract mismatch | Fixed transaction ID in mock | Derive matching receipt from request |
| Optional field mismatch | Audio Lab expected epoch omitted | Test required and optional keys separately |
| Missing integration | Test assumes synchronous local reducer | Exercise native-backed execution |
| Environment issue | Missing native probe or asset | Make prerequisites explicit |
| Unresolved | Cause not established | Keep open with reproduction |

The historical 35 failures in three AI files and 18 preview failures indicate concentrated investigation areas. They do not establish 53 independent defects.

### 7.3 Test layers

| Layer | Purpose |
|---|---|
| TypeScript unit | Parsing, drafts, geometry and pure transformations |
| Rust unit | Reducers, timing, history, evaluation |
| Native bridge probe | Actual native command execution and receipts |
| Tauri integration | Registration, serialization, lifecycle |
| Desktop interaction | Real panels, playback, editing and audio |
| Fault injection | Timeouts, pressure, cancellation, crash recovery |
| Performance | Comparable measured workloads |

Reuse `rust/engine/crates/octavius-app/examples/editor_bridge_probe.rs` and `apps/editor-ui/tests/native-store-integration.test.ts` where applicable. A probe does not replace Tauri or desktop tests. Preserve meaningful assertions when updating stale contracts.

### 7.4 Preview contract correction

`installNativePreview()` currently states that native surface presentation owns program pixels and no frame stream is attached. The historical frame-event tests conflict with that implementation. Preserve tests for any supported stream consumers, and add current surface tests for activation, geometry, visibility, failure and supersession.

## 8. Native persistence and recovery

### 8.1 Source evidence

`apps/editor-ui/src/features/editor/editor.tsx` calls `loadProjectFromStorage()` and hydrates native state. `layout/editor-storage.ts` retains `acs_project_v1` and `acs_project_v1_recovery` and writes JSON to browser storage. The configured debounce is 800 ms. Native save/load and recovery commands exist in `commands/project.rs` and `commands/vcs.rs`.

Hydration replaces the native Store. Browser data must not automatically overwrite an unrelated or newer native recovery session.

### 8.2 Startup resolver

```rust
// Proposed interface. Use existing recovery types when possible.
enum StartupResolution {
    RestoreNative { checkpoint_id: String },
    ChooseRecovery { candidates: Vec<RecoveryCandidate> },
    OfferLegacyImport,
    StartEmpty,
    RestoreFailed { reason: String },
}
```

Discover and validate candidates. Compare project identity and checkpoint lineage. A process-local revision or timestamp alone cannot prove cross-launch ancestry. Offer a choice when candidates cannot be safely ordered.

### 8.3 Migration sequence

1. Preserve original browser bytes, including unreadable data.
2. Parse and validate legacy schema and asset references.
3. Compare native identity and lineage.
4. Write a native checkpoint atomically.
5. Read back and validate the checkpoint.
6. Record migration success only after verification.
7. Schedule native checkpoints from committed revisions.
8. Retire routine browser full-project writes after recovery qualification.
9. Retain the legacy reader and original recovery data.

Store project ID, session lineage, checkpoint ID, parent checkpoint, committed revision, format version and integrity status. Fence publication against project replacement.

### 8.4 Failure behavior

| Failure | Required response |
|---|---|
| Disk full | Preserve previous valid checkpoint |
| Crash during write | Restore last complete checkpoint |
| Corrupt browser JSON | Preserve original bytes |
| Corrupt native checkpoint | Reject candidate and retain recovery evidence |
| Conflicting sessions | Offer explicit selection |
| Project switch during save | Prevent cross-project publication |
| Save copy | Preserve original save target |
| Missing asset | Keep relinkable identity |
| Save during edit | Capture one consistent committed revision |

Acceptance requires a fresh launch to restore an unsaved session without routine browser project storage. Verify all three panels after save/reopen.

## 9. Rotoscope durable storage

### 9.1 Source evidence

Inspect `rotoscope/browser/matte-store.ts`, `rotoscope/browser/worker-client.ts`, `rotoscope/bridge/matte-stage-client.ts`, `matte-preview-stager.ts`, `apps/desktop/src-tauri/src/commands/mattes.rs` and `rust/export/crates/mask-intel/src/staging.rs`.

IndexedDB stores sets, chunks, commands and revisions. The staging client uses `dataBase64: bytesToBase64(alpha)`. A changed staging signature can cause already-published frames to be transferred again. Actual transfer volume needs measurement.

### 9.2 Ownership

Separate segmentation and tracking computation from durable revision storage. Existing browser inference may remain a producer while native storage is qualified. Do not rewrite the masking engine solely to remove IndexedDB.

```mermaid
flowchart TD
    UI["Rotoscope controls"] --> PRODUCER["Segmentation / tracking producer"]
    PRODUCER --> WRITER["Native revision writer"]
    WRITER --> CHUNKS["Immutable frame chunks"]
    WRITER --> MANIFEST["Revision manifest"]
    MANIFEST --> REF["Project revision reference"]
    REF --> PREVIEW["Native preview"]
    REF --> EXPORT["Native export"]
```

### 9.3 Proposed revision contract

```rust
// Design sketch. Preserve legacy IDs and parent relationships.
struct MatteRevisionManifest {
    set_id: String,
    revision_id: String,
    parent_revision: Option<String>,
    width: u32,
    height: u32,
    format: MattePixelFormat,
    frames: Vec<FrameChunkRef>,
    checksum: String,
}
```

Provide create, import, exact-revision read, bounded chunk read, changed-frame commit, validation, atomic publication, cancellation and reader pinning. Preserve inherited unchanged frames and command history. Undo changes the revision reference.

### 9.4 Transfer and migration

1. Inventory legacy sets, commands, reachable revisions and chunk relationships.
2. Preserve original records.
3. Write unpublished native staging data.
4. Validate dimensions, byte lengths, frame indices, timestamps and checksums.
5. Preserve revision identity and parent relationships.
6. Publish manifests atomically.
7. Compare old and new resolution for every reachable revision.
8. Verify preview/export and undo/redo.
9. Switch new durable writes to native storage.
10. Retain legacy reads for unmigrated projects and history.

Benchmark raw Tauri request bodies against Base64 using bounded batches. Binary IPC can still copy data. At 1920×1080, Alpha8 is 2,073,600 bytes and RGBA8 is 8,294,400 bytes per frame. Base64 adds approximately one third to payload size before other allocation costs.

### 9.5 Failure cases

| Case | Required behavior |
|---|---|
| Cancel transfer | Remove unpublished staging only |
| Duplicate timestamp | Reject or apply explicitly specified policy |
| Missing or corrupt frame | Reject publication |
| Concurrent edit | Validate base revision or preserve explicit branch |
| Project switch | Fence publication |
| Disk full or crash | Preserve prior published revision |
| Undo/redo | Resolve exact referenced revision |
| VCS restore | Keep referenced historical revisions |

Do not garbage-collect old records until projects, history, recovery, VCS and active readers have been accounted for.

## 10. Preview and rendering

### 10.1 Source evidence

`apps/desktop/src-tauri/src/preview_loop/delivery.rs` calls `preview_surface::present_with_trace`. The inspected worker treats native presentation as its program sink and drops failed frames without automatically reading them back through a different transport. Separate frame-streaming infrastructure exists.

Trace normal playback, paused frames, scrubbing, resizing, native surface unavailability, device loss and historical preview. Determine actual consumers before retiring any path.

### 10.2 Measurement

Record requested, evaluated, rendered, presented, rejected and dropped frames. Measure decode, evaluation, queue wait, GPU submission/completion, presentation, readback bytes and upload bytes separately.

At 1920×1080 and 25 frames/s, one full-frame payload per frame gives

| Format | Payload rate |
|---|---:|
| RGBA8 | 207.36 MB/s |
| RGBA16 | 414.72 MB/s |
| NV12 | 77.76 MB/s |

These are theoretical payload rates. Memory-bus traffic and actual copies require measurement.

### 10.3 Adaptation

Reduce preview resolution when pixel-dependent rendering is the bottleneck. For decode, I/O or queue delays, address the corresponding stage. Preserve latest-seek supersession and requested export quality. Measure CPU and GPU work separately.

## 11. Snapshot memory and project copying

### 11.1 Source evidence

`preview_loop/warmer_and_rebuilder.rs` contains `Arc::new(s.project.clone())` while holding the Store lock. Playback projection creates derived state. Existing readers can retain older snapshots through shared references.

Distinguish deep `Project::clone()`, reference-counted `Arc::clone()`, derived playback projection, transaction rollback checkpoints and serialized project output. Each has a different lifetime and correctness role.

### 11.2 Instrument first

- Store lock wait and hold duration.
- Project clone duration and allocated bytes.
- Playback projection and total snapshot build duration.
- Live snapshot count, reader lifetime and discarded builds.
- Peak retained memory across project switches.
- Interactive edit and seek latency.

Inspect unnecessary preview-attachment copies independently from transaction rollback copies. Preserve rollback guarantees.

### 11.3 Conditional design

```rust
// Proposed only if measurements justify it.
struct ProjectRevision {
    epoch: Uuid,
    revision: u64,
    project: Arc<Project>,
}
```

Whole-project `Arc::make_mut()` can move copying into interactive edits. Evaluate structural sharing of independently mutable collections only after measuring real allocation and lock costs. Preserve immutable reader views, monotonic publication and cancellation.

Acceptance requires no stale publication, no starvation during continuous edits, release of obsolete generations and measured improvement without unacceptable editing latency regression.

## 12. Audio ownership and continuity

Inspect `rust/engine/crates/octavius-playback/src/audio_session.rs`, `commands/audio.rs`, `source_audio.rs`, `audio_output.rs`, `audio_lab.rs` and `player/native-audio-driver.ts`.

Program audio, source audition and legacy sink paths may serve different roles. Trace device ownership, activation, clock, shutdown and buffer preparation before removal.

Define idle, preparing, ready, playing, paused, seeking, failed and shutdown transitions. Fence old sessions by project and seek generation. Keep device callbacks bounded and avoid blocking I/O, project cloning, model inference and general scheduler waits.

Measure callback deadline misses, underruns, preparation latency, seek-to-audio latency, AV drift, buffer occupancy and peak preparation memory. Test device unplug, device change, source audition, effect updates, project switch and playback during export or transcription.

## 13. Media, decoding and proxies

Inspect `rust/engine/crates/octavius-media`, `rust/export/crates/decoder`, `muxer`, `encoder`, `commands/media.rs`, `source_monitor.rs` and `waveform_store.rs`.

Inventory supported codecs, hardware and software fallback, stream limits, decoder threads, working sets, cancellation, file handles and cache ownership. Coordinate active decode with background proxy generation.

Generate proxies when measured source complexity warrants them. Identity must include source content or modification identity, settings, resolution, frame-rate policy, color metadata and algorithm version. Reject stale proxies when source media changes.

Test moved files, replaced files at the same path, variable frame rate, HDR, corrupt containers, unsupported codecs, missing streams, cancellation and disk exhaustion.

## 14. Resource management

### 14.1 Existing infrastructure

Inspect `apps/desktop/src-tauri/src/resource_governor.rs`, `rust/export/crates/protocol/src/resource_pressure.rs` and `vram.rs`.

Existing mechanisms include pressure sampling, process-tree telemetry, reclaimers, foreground/background reservations, GPU reservations and bounded render scheduling. The historical audit reports approximately 500 ms sampling, elevated physical pressure at 15% available and critical at 7%. Commit-headroom thresholds were 768 MiB and 384 MiB. Verify policy constants against the implementation baseline.

Tracked budgets do not cover all process allocations. Decoder working sets, WebView, snapshots, models, temporary buffers and external runtimes require separate accounting or observation.

### 14.2 Operation inventory

| Operation | Primary resources | Priority |
|---|---|---|
| Audio callback | Bounded buffers, real-time CPU | Deadline protected |
| Playback decode | RAM, CPU, optional GPU | Interactive |
| Preview render | RAM, GPU, CPU | Interactive |
| Project load/save | RAM, CPU, disk | Foreground |
| Proxy generation | CPU, RAM, disk | Background |
| Export | CPU/GPU, RAM, disk | User requested |
| Transcription | Model RAM, CPU/GPU | Background |
| Segmentation | Model RAM, CPU/GPU | Interactive or background |
| Matte migration | RAM, disk, IPC | Background |
| Snapshot rebuild | RAM, CPU, possibly GPU | Interactive |

Measure peak demand and lifetime for each operation. Extend existing reservation APIs before considering a new scheduler.

### 14.3 Proposed admission metadata

```rust
// Proposed metadata, not a replacement for existing reservation APIs.
struct OperationDemand {
    operation_id: Uuid,
    project_epoch: Uuid,
    estimated_ram_bytes: u64,
    estimated_vram_bytes: u64,
    estimated_cpu_slots: u32,
    estimated_disk_bytes: u64,
    priority: OperationPriority,
}
```

CPU slots are estimates of demand, not mandatory thread counts. Preserve real-time audio outside general-purpose scheduling.

### 14.4 Reservation lifetime

```rust
// Illustrative pattern. Adapt error and cancellation types to the owner.
let permit = try_reserve_background(estimated_bytes)
    .ok_or(JobError::InsufficientResources)?;
let result = run_background_operation(cancel_token);
// Account for any retained allocation before releasing the permit.
drop(permit);
result
```

Keep reservations alive for the operation. Transfer accounting to retained owners before release. Ensure error and cancellation paths release resources. Check disk headroom independently; preflight cannot guarantee space remains available.

### 14.5 Pressure behavior

At 200 MB available physical RAM, treat the system as an emergency condition. Defer new optional jobs, cancel obsolete work, reclaim unpinned caches, reduce prefetch and adapt preview where effective. Protect project recovery and report failures. Full-quality continuous playback cannot be guaranteed.

Recover gradually after pressure falls. Never silently reduce export quality, delete project assets, unload active models or revoke active render readers.

### 14.6 CPU, GPU and model coordination

Limit simultaneous expensive jobs before changing every codec thread count. Measure internal codec and inference concurrency. Track DXGI budget and usage where available, including shared memory on integrated GPUs.

Track model identity, device, active users, retained bytes, last use and reload cost. Evict idle models only when no active user depends on them. Blocking work needs cooperative cancellation checkpoints; dropping a task handle does not necessarily stop the work.

## 15. Export

Inspect `rust/export/crates/runtime`, `renderer`, `encoder`, `muxer`, `evaluation`, `commands/export.rs` and `octavius-app/src/export_manager.rs`.

Capture a consistent project revision. Validate requested output, estimate peak memory and destination space, run with owned permits, write a distinguishable temporary output, finalize and validate before publishing completion.

Test cancellation before start and during decode/encode, disk full, missing media, GPU/encoder failure, concurrent export, editing during export and project switching. Preserve requested output quality and verify preview/export semantics against independent fixtures.

## 16. Storage and packaging

| Storage | Classification | Policy |
|---|---|---|
| Project files | Durable | User controlled |
| Native recovery | Durable recovery | Retention and integrity |
| VCS history | Durable history | Reference aware |
| Matte revisions | Durable project data | Pin referenced revisions |
| Browser backups | Legacy recovery | Preserve during migration |
| IndexedDB matte records | Legacy durable | Preserve until verified |
| Waveform cache | Derived | Bounded eviction |
| Preview artifacts | Derived | Pin active readers |
| Proxies | Derived media | Identity-aware retention |
| Audio Lab output | Derived or referenced | Check project references |
| Model files | Installed resources | No automatic deletion |
| Temporary staging | Temporary | Clean unpublished stale data |

The historical audit measured approximately 1.719 GiB in local runtime directories. This is disk usage, not installer size or resident RAM.

`apps/desktop/src-tauri/tauri.conf.json` packages browser, FFmpeg, GStreamer and ONNX resources. Trace actual consumers, loaded modules, supported formats, fallback behavior and licenses before reducing packages. Measure installed size and startup separately.

Remove a component only after its responsibility is understood, required consumers are migrated, compatibility is covered and rollback is defined. Preserve native VCS, project files, recovery data, active resources and required runtimes.

## 17. Implementation phases and gates

| Phase | Work | Exit gate |
|---|---|---|
| 0 | Baseline, source ownership, regression inventory, telemetry plan | Reproducible baseline and decisions |
| 1 | Native command confirmation, receipts, reconciliation, scoped history | No false success or stale publication |
| 2 | Panels, timeline, transitions, audio, media and preview qualification | Native-backed behavior and desktop scenarios pass |
| 3 | Native startup recovery, legacy import, checkpoint scheduling | Independent restore and crash tests pass |
| 4 | Native matte revisions, bounded transfer and migration | Historical parity and undo/redo pass |
| 5 | Resource admission, CPU coordination, model and storage lifetimes | Pressure and mixed workloads degrade safely |
| 6 | Snapshot, lock, preview and copy measurements; targeted optimization | Comparable improvement without correctness regression |
| 7 | Proven redundancy removal, packaging and hardware qualification | Release matrix and rollback evidence complete |

Phase 1 is the first implementation package. Baseline instrumentation and failure classification may proceed alongside it. Do not retire browser storage, change snapshot ownership or remove runtime dependencies before the corresponding gates.

## 18. Qualification matrix

### 18.1 Functional cases

| ID | Scenario | Expected result |
|---|---|---|
| F01 | Add and reorder effects | Native stack matches UI |
| F02 | Animate parameter | Correct evaluation and undo |
| F03 | Cancel slider gesture | Original committed state preserved |
| F04 | Edit text and font | Correct native layout and reopen |
| F05 | Import and regroup subtitles | Timing and metadata preserved |
| F06 | Trim, split and reverse | Correct source sampling |
| F07 | Add IN and OUT transitions | Stable placement and identity |
| F08 | Change audio effect | Native audio graph updated |
| F09 | Source audition | Defined session ownership |
| F10 | Save and reopen | Equivalent committed project |
| F11 | Restore recovery | Chosen valid session restored |
| F12 | Edit and undo matte | Exact revision resolution |
| F13 | Export | Valid requested output |
| F14 | Switch project during work | No stale publication |

### 18.2 Failure and edge cases

| ID | Fault | Expected result |
|---|---|---|
| E01 | IPC timeout | Query status or report uncertainty |
| E02 | Native rejection | Reconcile UI and report reason |
| E03 | Duplicate transaction | Idempotent result |
| E04 | Reused ID with different payload | Reject |
| E05 | Project switch | No cross-project mutation |
| E06 | Disk full during save | Previous checkpoint intact |
| E07 | Crash during checkpoint | Restore complete checkpoint |
| E08 | Corrupt legacy data | Preserve original bytes |
| E09 | GPU allocation failure | Safe fallback or clear error |
| E10 | Critical memory pressure | Defer heavy work |
| E11 | Decoder failure | Controlled error |
| E12 | Audio device unplug | Recoverable state |
| E13 | Cancel export | No completed partial output |
| E14 | Cancel matte migration | Existing revisions intact |
| E15 | Missing font | Explicit substitution or error |
| E16 | Missing media | Relinkable asset retained |
| E17 | Concurrent edits | Defined conflict or ordering |
| E18 | Shutdown | Release owned resources |
| E19 | Stale render completion | Discard result |
| E20 | Repeated seek | Latest request wins |

### 18.3 Performance workloads

Measure empty startup, 1080p and 4K playback, multi-track editing, effect-heavy timelines, captions, animated text, rapid scrubbing, continuous slider gestures, export/transcription/proxy during playback, rotoscope processing, large saves, repeated project switches, long playback, low RAM and low disk.

Record hardware, OS, revision, build mode, codec, project fixture, resolution, frame rate, CPU utilization, wall-clock latency, private bytes, working set, GPU budget/usage, audio underruns, presentation rate, p50/p95/p99, peak memory and sample count.

Compare identical workloads before and after. Distinguish accumulated CPU time from elapsed time. Publish supported hardware envelopes only after measurement.

## 19. Ownership and coordination

One integration owner maintains the decision register and phase gates. Bounded subsystem owners may work independently after agreeing on shared interfaces.

| Owner | Scope |
|---|---|
| Integration | Contracts, dependencies, gates |
| Native authority | Store, IPC, receipts, AI confirmation |
| Editing | Panels, timeline, history qualification |
| Persistence | Startup, recovery, migration |
| Masking | Matte storage and revision lifecycle |
| Resources | Admission, CPU/GPU, memory and model residency |
| Preview | Presentation, snapshots and measurements |
| Audio | Sessions and synchronization |
| Packaging | Runtime dependency audit |
| Qualification | Test classification and desktop evidence |

Coordinate shared edits to `dispatch-facade.ts`, `native-content-driver.ts`, `dispatch_fenced.rs`, project commands, snapshot rebuilding and resource pressure APIs. Do not overwrite unrelated working-tree changes.

Each handoff records changed files and symbols, old/new ownership, reused implementation, compatibility behavior, failure handling, tests and actual outputs, remaining risks and rollback.

## 20. Release acceptance

1. Successful committed edits correspond to native outcomes.
2. Existing React panels retain their functionality.
3. Native history and revision fencing remain correct.
4. Native recovery works independently of routine browser autosave.
5. Legacy projects and matte history remain recoverable.
6. Preview and export agree on supported evaluation semantics.
7. Audio remains synchronized under measured mixed workloads.
8. Resource pressure produces controlled degradation and useful errors.
9. Snapshot lifetime and memory costs are measured.
10. All historical failures have evidence-backed dispositions.
11. Desktop interaction, fault and hardware qualification are recorded.
12. Every removal has a verified dependency and rollback decision.

## 21. Immediate implementation package

Start with native authority and regression stabilization. Inspect the bridge, AI tool wrappers, Rust fenced dispatch and related tests. Correct premature success reporting, validate receipts, handle uncertainty and reconcile the committed projection. Add native-backed tests for rejection, timeout, duplicate transactions, ID mapping and project switching.

Preserve local UI drafts and responsive gestures. Do not introduce a full-project fetch on every frame. Run the affected tests and then the full regression suite. Record actual results and remaining desktop acceptance work.

## 22. Review limits and verification

This document is a plan. The source review confirmed representative boundaries and scanned source text broadly. It did not establish runtime frequency, full hardware compatibility, a complete per-file semantic audit or release readiness. Historical test counts and performance findings require fresh validation on the current checkout.
