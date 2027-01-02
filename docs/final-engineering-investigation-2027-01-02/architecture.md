# Architecture and source audit

## Boundaries observed in source

```mermaid
flowchart TD
  UI["React editor panels, timeline and interaction"] --> F["Dispatch facade and projection"]
  F -->|"Tauri commands and revision fences"| S["Desktop command handlers"]
  S --> A["Octavius app store and command execution"]
  A --> C["Core project model, reducers and history"]
  A --> P["Project serialization and persistence"]
  A --> V["Version history and merge services"]
  S --> T["Transport and playback clock"]
  T --> Q["Preview scheduling and render worker"]
  Q --> E["Evaluation and renderer"]
  E --> D["Media providers and decoder"]
  E --> G["GPU rendering"]
  G --> W["Win32 native preview surface"]
  W --> UI
  T --> R["Live audio session and PCM ring"]
  R --> L["Legacy reader"]
  R -. "opt-in" .-> B["GStreamer worker and shared memory"]
  R --> O["CPAL device output"]
  S --> X["Export queue and runtime"]
  X --> E
  X --> M["Encoder and muxer"]
```

The diagram describes ownership and major paths. It does not imply that every arrow is a direct function call. The UI retains local presentation state and a projection of native state. The dispatch facade includes presentation-only local paths and native fenced paths. This makes a claim that all TypeScript is purely visual too broad without checking individual commands.

## Edit and persistence

The React entry point is `apps/editor-ui/src/features/editor/editor.tsx`. The dispatch facade in `bridge/dispatch-facade.ts` chooses local presentation updates or native dispatch and reconciliation. The desktop registers fenced commands in `apps/desktop/src-tauri/src/app.rs`. The native store implements command execution, revision fences, receipts, batch scopes and history in `rust/engine/crates/octavius-app/src/dispatch.rs` and `dispatch_fenced.rs`. Core model and reducer code lives in `octavius-core/src`.

The persistence writer clones the project, prunes dangling track references and synthesizes missing media records from clip details before encoding and atomic writing. The loader decodes through `octavius-format`. The saved candidate can differ from the in-memory project. Atomic writing alone does not qualify power-loss recovery on every filesystem.

## Media and time

Media registration and probing are in `octavius-media/src`. Clip and time models are in `octavius-core/src`. Evaluation resolves clips and timing in `rust/export/crates/evaluation/src`, while the decoder supplies video and audio providers. The renderer consumes evaluation and provider output. VFR correctness requires checking source frame identities as well as timestamps. A nominal frame rate cannot establish that property.

## Preview, GPU and audio

The desktop preview worker is in `preview_loop/render.rs` and delivery in `preview_loop/delivery.rs`. `preview_scheduler.rs` limits speculative priming. The native child surface and Windows lifecycle are in `preview_surface`, with presentation identity and deadline policy in `monitor_presentation`. The React surface component measures and controls the host geometry. Diagnostic readback exists separately in `preview_surface/qualification.rs`.

Playback and device output live in `octavius-playback/src`. The PCM ring, device clock and session are distinct components. The live session can use the experimental GStreamer worker through the reader adapter. Legacy remains the default. The desktop playback clock is in `playback_clock.rs`. Previous GStreamer qualifications are preserved under `docs/architecture/unified-live-media-audit-2027-01-01` and do not establish current-build equivalence.

## Effects, text and export

Core registries and edit operations live in `octavius-core` and `octavius-app`. Evaluation contains effect, transition, keyframe and typography evaluation. The renderer and GPU crates implement rendering and execution. Mask processing spans core mask models, `mask-intel` and desktop tracking. Caption import and export use core planning and desktop commands. The export runtime coordinates rendering, encoding and muxing. Shared evaluation code reduces duplication, but code sharing alone cannot prove preview/export pixel or audio parity.

## Resources and packaging

The desktop governor samples pressure and invokes reclaimers. Its test overrides are debug-gated. GPU budgets are also represented in `ner-gpu`. The Tauri configuration includes browser, FFmpeg, GStreamer and ONNX resources and an offline WebView installer mode. Configuration presence cannot prove that an installer works on a clean machine. The release script is `packaging/scripts/build-release.ps1`.

## Review coverage

The source inventory records file hashes for tracked and nonignored untracked files at the start of the investigation. The declaration and import indexes use lexical matching. Cargo metadata lists targets and declared dependencies for each workspace. These indexes support navigation across the repository and do not establish execution or prove every implementation correct. The consolidated ledger links source anchors and related test files to the remaining qualification gates. Historical documentation was preserved and is not treated as current runtime evidence.
