# Before and after

The left side describes current source wiring. The right side describes proposed contracts. Neither diagram implies a single shared execution queue.

## Current

```mermaid
flowchart LR
 U[UI drafts and controls] --> F[Dispatch bridge]
 F --> S[Native Store]
 S --> V[Slice invalidation]
 V --> N[Snapshot rebuilder]
 N --> P[Live preview worker]
 P --> R[Ring and delivery]
 R --> C[Canvas]
 U --> Q[Audio driver and session command]
 Q --> A[Audio session preparation]
 S --> A
 A --> W[Audio worker and device]
 U --> X[Export command and snapshot]
 S --> X
 I[Still scheduler] --> O[Still response]
 B[Bake worker] --> K[Artifact store]
 K --> J[Reader]
 J --> R
```

## Proposed

```mermaid
flowchart LR
 U[Gesture drafts] --> F[Typed commit bridge]
 F --> S[Store and history]
 S --> T[Timeline Runtime]
 T --> E[Dependency evaluation]
 E --> P[Live preview coordinator]
 P --> R[Render executor]
 R --> D[Identity gate and delivery]
 D --> C[Canvas]
 T --> A[Audio plan]
 A --> W[Prepared audio and device]
 S --> X[Export frozen snapshot]
 X --> Y[Export worker and mux]
 O[Noncritical resource admission] -. reservations .-> P
 O -. permits .-> Y
```

| Area | Current limitation | Proposed contract | Preserve |
|---|---|---|---|
| Editing | Separate drafts and native batches | Gesture lifecycle and fenced final receipt | Snapping, linked edits, undo and web fallback |
| Timeline | Revision-wide index and snapshot invalidation | Immutable interval views and expanded old/new ranges | Full rebuild on unknown changes |
| Evaluation | Repeated projection and broad invalidation | Dependency versions and time-local evaluation | Full evaluation as oracle |
| Cache | Separate identities and budgets | Explicit owner-local keys, lifetimes and dependency propagation | Independent cursors and disk artifacts |
| Preview | Live, still and bake schedule separately | Specialized queues with bounded resource admission | ORPV, native surface gate and pixel profiles |
| Audio | Preparation, live parameters and device ring have separate lifetimes | Fenced session replacement and protected refill | Device ownership, source audition and PCM semantics |
| Resources | Tracked pressure excludes parts of process and GPU usage | Noncritical reservations and process-tree observation | OAMR policy and local eviction |
| Export | Canonical desktop path and legacy callers | Shared evaluation contract with frozen snapshots | Formats, timing, cancellation and safe promotion |
| Shell | WebView2 plus separate Chromium and panel work | Visibility-based subscriptions with explicit job lifetime | Browser tabs, layouts and disabled features |

Detailed files, risks, verification and rollback are in [T1–T8](04_TARGET_ARCHITECTURE.md). The [roadmap](06_MIGRATION_ROADMAP.md) sequences these changes.


## Audio-specific changes

| Area | Current | Proposed benefit and preserved boundary |
|---|---|---|
| Waveform analysis | Combined-channel fine peaks, memory LRU and on-demand merge | Per-channel source-relative multiresolution peaks, validated persistent chunks and UI resolution selection. Preserve independent analysis ownership. |
| Audio decoding | Symphonia first, conditional FFmpeg float pipe, backend not established for the reported source | Compare identical stream and sample ranges under test-only selection. Preserve automatic fallback until evidence identifies a defect. |
| Audio synchronization | Callback consumption feeds drift correction against a monotonic anchor | Epoch-bound output-frame mapping, device latency evidence and bounded video correction. Preserve transport and one audible owner. |
| PCM preparation | Eligible clips use windows, other clips retain whole dry and rendered buffers | Explicit buffer accounting and state-aware bounded processing. Retain admitted whole-clip fallback for operations that require it. |

