# Implicit State Machines — Remaining Register (post second-pass remediation, 2026-11-12)

Snapshot after the second remediation pass on `hidden_bugs` (now **22+ commits**,
all in this branch). Audit doc (`./2026-11-12_implicit_state_machines_audit.md`)
holds full evidence per item. Severity: H/M/L.

**Fixed in pass 1 (see commits `9232226c..e853ef33`):** pixel mute parity (`fc9fa30d`),
promote backup-swap (`77cd9c06`), runtime WarmingUp→Ready + honest Degraded caps (`e0a30ae3`),
diag integrity + no cross-job diag leak (`2d45bbcb`), preflight suite compile fix (`02ef64ae`),
history dialogs reset + overlay exclusivity (`adbe98a4`), `vaultBusy` rename (`9a53ab88`),
keyframe WeakSet provenance + selection/clipboard clears (`2f4d5043`), pointercancel ×3 + seek-session
release (`5bf75c0f`), crop image step (`b275a4ea`), export modal stage honesty + unknown-state warn
(`3b45270b`), BYPASS ALL from engine (`8749c3ce`), silence panel clipId re-run (`8adf90a1`),
revealing stuck flag (`e853ef33`).

**Fixed in pass 2 (this session):**
- VCS journal fold rejects illegal transitions + unmatched compensation (`cf92646c`)
- Blocking-transaction `publication_stage` derived from evidence, not breadcrumbs (`362832f6`)
- `untracked_*` pseudo-transactions gated on pending recovery (`5961494d`)
- Conflict resolve journals `matches_intent_target` (`7578c458`)
- Connector jobs claim the shared single-flight slot; can no longer bypass exports (`1ca5d8e5`)
- `audio_temp.wav` collision → unique per job (`05677faf`)
- `SET_EXPORT_STATE` fail-explicit export-stage invariants (`bf42d6f3`)
- Media-search failProvider no longer poisons a run (`9f2e2064`)
- Crop: engine `step` is the single authority (`54de1165`)
- Curve graphs single drag record; waveform `idle`/`ready` distinction (`502ba291`)
- Object-selection request-id guard + honest errors; mask-track run record merged (`6dd98932`)
- Source monitor: video element is the playback authority (`afbecc68`)
- Recovery dialog: one `op` enum (`b337f3d6`)
- Scene interactions: one target list; mount-safe ref (`d6ea833d`)
- ai-settings: probe reset on provider change; keyboard index clamp (`343f20a8`)
- Timeline context dialogs mutually exclusive (`9e8c6faa`)
- Presets: save form resets; delete-all removes storage key (`817e320f`)

**Audited areas with no implicit state machines found:** connector/src (pure), capabilities ACL,
recording runtime (explicit `Phase` with transition table), `AcquisitionState`, recordly
`RecordingSessionState`, `AgentRun`, `NativePreviewStreamState`, `MattePreviewState`, `PersistStatus` unions.

---

## A. Transport & playback authority — HIGHEST REMAINING RISK

| # | Area | Issue | Sev | Status |
|---|---|---|---|---|
| A1 | Rust engine ↔ desktop ↔ editor | Transport state mirrored across `TransportState` (9 pub fields) ↔ desktop `transport.rs` (10 hand-repeated mirror blocks) ↔ TS `ui.isPlaying` ↔ native transport driver latches ↔ `live-playhead.ts` ↔ `native-preview-driver.ts` — desync representable per observer | H | OPEN |
| A2 | preroll possession | `Option<PlaybackPreroll>` + `preview_generation` + cancel flag; any edit discards armed preroll; promotion race vs pause | H | OPEN |
| A3 | dual audio engines | `audio_session` vs legacy `PreviewAudioSink` both driven at every transport site; drift-correction knows only the session | H | OPEN |
| A4 | editor UI mirror | `native-transport-driver` 3 latches + `native-preview-driver` (`previewEnabled`/`previewRequested`/`explicitEpoch`) + `live-playhead` — 3 authorities for 1 fact | H | OPEN |
| A5 | seek session leak | **fixed `5bf75c0f`** | — | FIXED |
| A6 | native-authority invisible mode | `isNativeShell()` × `isNativeAuthority()` fork history semantics at two duplicated facade sites (`dispatch-facade.ts:155,248`); `skipHistory` hidden global | M | OPEN |
| A7 | paused-preview debt | `gestureDeferredRefresh`/`dragGestureActive` + `matte-readiness.pending` + `queued/inFlight/requestEpoch/cancelSent` — "is a refresh owed?" unanswerable in one place | M | OPEN |
| A8 | playback alive in two places | `isPlaying` mirrored into `live-playhead.ts`; `native-preview-driver` epoch latches never sleep | M | OPEN |

## B. Export / backend / handshake

| # | Area | Issue | Sev | Status |
|---|---|---|---|---|
| B1 | connector jobs bypass single-flight | **fixed this pass (`1ca5d8e5`)** — they claim/release the shared slot now | H | FIXED |
| B2 | two stage taxonomies | `protocol::JobState` vs `runtime::events::Stage`; percent hardcoded ×2 | M | OPEN |
| B3 | "which backend" has no enum | 6 carriers: preflight `Option<&'static str>` (None=GPU!) → job.rs → `RenderPipeline.gpu/backend/last_backend` → executor `live_nonblocking` → `cpu_only_transition_in_frame` | M | OPEN |
| B4 | `RuntimeState` dead fork | `handshake.rs` unused; `invariants::is_capability_valid` dead; `PROTOCOL_VERSION` defined twice | M | OPEN |
| B5 | `ExportAccepted`/`Connector*Accepted` free-text `status` | wire untyped; clients cannot validate | M | OPEN |
| B6 | 4 publish conventions | `.part-` vs `.{ext}.tmp` vs `.stream.tmp` vs asset-by-sha256; `.stream.tmp` PNG names job-agnostic (`frame_%06d.png`) | M | PARTIAL (audio_temp fixed 05677faf; rest OPEN) |
| B7 | `promote_output` destroy-then-rename | **fixed (`77cd9c06`)** | — | FIXED |
| B8 | `DiagReached` false FAILED | **fixed (`2d45bbcb`)** | — | FIXED |
| B9 | `ValidationResult.valid` stored | `check_project` fabricates clean result; `valid` derived 4× | M | OPEN |
| B10 | `StreamHandle` Option-triple | `child/stdin/stderr_drain`; `abort()` no-op (Drop kills); stream path reimplements buffered path | M | OPEN |
| B11 | merged-clip 3 storage ways | `is_merged` bool / `clip_type` / `merged_clip_data` — independently writable | M-L | OPEN |
| B12 | `Transition.reverse` two-axis | `placement`+`reverse`+`incoming_clip_id`; `TransitionParticipation` untyped 7-field record | M-H | OPEN |
| B13 | `RenderGraphCache` 0-sentinel | `previous_graph_hash==0`; `check_structure` mutates stats+hash | L | OPEN |
| B14 | last-good-media trio + executor per-call vecs | bytes/order/LRU invariants ad hoc; `live_nonblocking` untyped | M-L | OPEN |
| B15 | export TS `UIState` 10 scalars | invariants now enforced at write-time (`bf42d6f3`); blind `?? merge` itself remains | M | PARTIAL |

## C. VCS / recovery / migration

| # | Area | Issue | Sev | Status |
|---|---|---|---|---|
| C1 | transaction phase vs evidence | still a multi-signal reconstruction (staging, hashes, generation, seq) | H | OPEN (fold now rejects illegal sequences `cf92646c`, but no persisted Phase) |
| C2 | migration delete-gate | `MigrationActiveMarker` + schema heuristics gate repo-root `remove_dir_all`; `active` field write-only; crate `open` refuses on marker presence | H | OPEN — **do not run migration on this branch** |
| C3 | `untracked_*` refs publications | **fix (`5961494d`)**: gated on pending recovery; intent/lock still absent by design | H | PARTIAL |
| C4 | `resolve_conflict` bypass | user-supplied validated project is the spec (test spec §Conflict-Isolation) — accepted; now journals `matches_intent_target` (`7578c458`) | H | DESIGN: ACCEPTED + OBSERVED |
| C5 | journal fold accepts any order | **fixed (`cf92646c`)** — illegal transitions and unmatched compensation now fail closed | M-H | FIXED |
| C6 | `publication_stage` breadcrumb lie | **fixed (`362832f6`)** — derived from evidence for blocking transactions | M | FIXED |
| C7 | compensation bool pair | `compensation_started/completed` — ≥16 representable combos; ≥6 asymmetric gates | M | OPEN |
| C8 | `.swpbackup` orphan | never swept at open; crash mid-swap leaves missing working file unnoticed | M | OPEN |
| C9 | `abandon_<id>` phantom transactions | events-only journals without intent file; invisible to crash registry | M | OPEN |
| C10 | generation as phase | reseal gate is `==`; unrelated publication stalls compensation forever (fails closed) | M | OPEN |
| C11 | `HeadRef` two Options | invalid combos rejected only at load | L | OPEN |
| C12 | `dirty/journal_seq` dead fields | serialized forever as noise | L | OPEN |
| C13 | reflog outside funnel | reflog failure after durable publication routes to compensation (wrong class) | L-M | OPEN |
| C14 | seq strategies diverge | `next_seq_for` re-reads journal; conflict.rs uses `view.last_seq+1` | L-M | OPEN |
| C15 | dual store | stored `record.status` vs derived view — twin writers, different readers | M | OPEN |
| C16 | evidence sentinel `""` | absent-file ≡ reference-only overloaded | L-M | OPEN |

## D. Editor state stores (TS/engine reducer)

| # | Area | Issue | Sev | Status |
|---|---|---|---|---|
| D1 | export `UIState` | reducer invariants enforced (`bf42d6f3`); scalars + module globals + blind `??` merge still the representation | H | PARTIAL |
| D2 | AI busy arbitration | `AgentRun` vs SDK status; `isAgentBusy` unchanged — documented as deliberate precedence, tested design | M-H | ACCEPTED (by design) |
| D3 | 0-sentinels ×3 modules | `lastSeenRevision=0` = "unobserved"; `snapshot.revision=0`; three modules, no shared initialized type | M | OPEN |
| D4 | project-swap 7-step | `hydrateFromNativeProject` sequence encodes one implicit `SwappingProject` phase; no token; partial failure undetectable | M | OPEN |
| D5 | VCS dirty/revision triple | `is_dirty`+`current_revision`+`saved_revision` never checked jointly; navbar 5s poll, fetch failure swallowed | M-L | OPEN |
| D6 | storage vs native save | `editor-storage` catch{} swallows quota failure; dual save truth for ~5s | M | OPEN |
| D7 | boot double `LOAD_PROJECT` | localStorage → native hydrate → migration → mirror install are racing phases; user edit in window mirrors into Rust store being replaced | L-M | OPEN |
| D8 | global grading effect | `workspace × enabled × hasGradingParams` hidden state machine; race with AI writer | M-L | OPEN |
| D9 | undo tri-track | TS stacks (10) vs native (120) vs hook-local; `SnapshotHistoryEntry.kind?` optional discriminant | M | OPEN |
| D10 | `agent-tasks` redo wiped by any dispatch | documented design? `engineStore.subscribe(() => {if taskRedoStack.length = []})` | M | OPEN |
| D11 | `agent-tasks` lifecycle | `activeTask/activeRun/batchOpen/editorMutated`; half-open joins; `status` union unbounded | M | OPEN |
| D12 | media-search run machine | `PREPARING`/`IMPORTING`/`IDLE` dead; `failProvider` now tolerant (`9f2e2064`); aggregate completion derives inline | M | PARTIAL → FIXED |
| D13 | upload vocab ×3 | engine `completed\|uploading\|failed` vs `upload-service.ts` `uploaded\|failed` vs Rust `status: String` | M | OPEN |
| D14 | audio-effects registry | per-def `status`/`implementation` strings; `" [Rust]"` in display name; two overlapping hide/remove lists; removed kinds in preset tests | M-L | OPEN |
| D15 | crop two-writer | engine single authority (`54de1165`); `area` still local-effect-synced to engine (fine); `setStep` dispatch-only | M-L | PARTIAL → FIXED |
| D16 | AI store tuplet | `connection/gateway/vaultBusy/lastError`; forgetKey keeps `connection`; `refreshGateway` failure leaves `gateway:null` + `connection` truth ambiguous | M-L | OPEN |
| D17 | `useCanUndo/Redo` double subscribe | local engine subscribe paints early in shell (documented why); native mirror also fires | L | ACCEPTED (by design) |
| D18 | `editor.tsx` boot race | `bootstrapped` ref vs async native hydrate | L | OPEN |
| D19 | `setStep` residual `useState` dup | `setStep` local state now deleted | L | FIXED |
| D20 | preset delete-all resurrect | **fixed** — empty list removes storage key (`817e320f`) | L | FIXED |
| D21 | pexels duplicates | 4 duplicated fetch paths ×2 hooks; `hasNextPage` can coexist with `error` | L | OPEN |
| D22 | dispatch-facade authority mode | invisible `isNativeAuthority()` fork at 2 duplicated sites | M | OPEN |

## E. Components (React)

| # | Area | Issue | Sev | Status |
|---|---|---|---|---|
| E1 | Lumetri curves | **fixed (`502ba291`)** — one drag record each | L-M | FIXED |
| E2 | `StaticWaveformGraph` done-as-idle | **fixed (`502ba291`)** — distinct `ready` | L | FIXED |
| E3 | mask overlay mode vs context | `isDrawing`/`drawnPoints`/`drawnHandles`/`drawingDrag` local vs context `is*Mode`; `drafting` ORs context+engine tool; orphaned draft on external mode flip | M | OPEN |
| E4 | object-selection races | **fixed (`6dd98932`)** — request-id guard; truthful failure messages | M | FIXED |
| E5 | source-control-panel `playing` | **fixed (`afbecc68`)** — video events own state | M | FIXED |
| E6 | rotoscope `phase`×`proc`×`offline`×store | 4 correlated tri-states; derived `currentFrame` in state; undo/redo stacks survive clip switch | M | OPEN |
| E7 | `MaskTrackControls` | **fixed (`6dd98932`)** — single `active` record | L-M | FIXED |
| E8 | ai-settings tuple/index | **fixed (`343f20a8`)** — probe reset; clamp | L-M | FIXED |
| E9 | auto-caption modal | five variables for one progress surface; `generationProgress=100` survives across opens | L-M | OPEN |
| E10 | recovery dialog | **fixed (`b337f3d6`)** — op enum | L | FIXED |
| E11 | pointer-media-drag | `activeTargetId` shadow of hover phase (low) | L | OPEN |
| E12 | `use-pointer-drag` | **fixed (`5bf75c0f`)** — pointercancel + shared primitive hardened | M-H | FIXED (pass 1) |
| E13 | interactions `targets` dup | **fixed (`d6ea833d`)** — one list; ref for moveable effect | L | FIXED |
| E14 | preset gallery | **fixed (`817e320f`)** — reset on open; storage truth | L | FIXED |
| E15 | timeline context menu | **fixed (`9e8c6faa`)** — rename/speed/autoCut mutually exclusive | L | FIXED |
| E16 | preview-drawing-overlay | `draftRect`/`draftPoints` — uncorrelated by construction | L | OPEN |
| E17 | `is-dragging-over-timeline` dead hook | module-level subject never emitted; consumers permanently see false; feature necrosis | L-M | OPEN |
| E18 | `menu-item/*` pagination/flags | `isLoading`+`isMoreLoading` can both be true; audio-list flag soup | L | OPEN |
| E19 | menu-bar/navbar dialogs | same stacking class; history-modal class fixed, navbar retains 5 independent dialog booleans | L | OPEN |
| E20 | `AudioFxCard` benign | intentional small clusters | L | BY DESIGN |
| E21 | curve graphs | **fixed (`502ba291`)** | L-M | FIXED |

## F. Audio rack & DSP (uncommitted working-tree area — read-only audit)

| # | Area | Issue | Sev | Status |
|---|---|---|---|---|
| F1–F8 | rack paths, live/whole-clip, wet/dry triple, multiband solo/bypass order, dual gate impls, mastering sub-stage, adopted modules, spec-shift fixed-FFT | untouched deliberately — DSP semantics + parity harness are the user's call | M-L | OPEN / USER-GATED |

## G. Decoder / preview / diagnostics

| # | Area | Issue | Sev | Status |
|---|---|---|---|---|
| G1 | EOS twice | decoder one-shot vs streaming twin — drift-prone | M | OPEN |
| G2 | `StreamOpRecord` 8 bools | `ok`+`served_pts=None` representable; `stalled` vs `timed_out` indistinguishable | L | OPEN |
| G3 | preview cache 3 taxonomies | `PersistedArtifactStatus`/`PreviewSegmentState`/`PreviewJobState` — no total mapping; no `Cancelled` | M-L | OPEN |
| G4 | cache `cancel()` rewrites terminal `Ready`→`Cancelled` | `cancel_sequence` correctly guards — asymmetry in one file | M | OPEN |
| G5 | `queued_chunks` shadow state | 7 ad-hoc mutation sites; derived count possible | M-L | OPEN |
| G6 | forensic `PairResult{passed,skipped}` | contradictory `false,true`; `StageStatus::Skipped` never constructed | L-M | OPEN |
| G7 | `TraceStatus` ordinal | enum `Ord` = display + severity; ordering semantics baked per-match | L-M | OPEN |
| G8 | `service.json` on Windows | cannot distinguish dead vs hung runtime | L | OPEN |
| G9 | power-word pipeline free-string | DB `status` unconstrained; percent→step heuristic substring; both WS and polling call `fetchSegments`; crashed jobs stuck at `processing` forever | H | OPEN — out of critical path (sub-project) |
| G10 | Chromium CEF | `browser_ready` never cleared on crash → `ensure()` can return dead browser as LIVE; per-tab `ready` write-once; auth dialog never decrements | H | OPEN — unaunched surface |
| G11 | power-word models | lazy `global` singleton; model-probe failures silently degrade capability | M | OPEN |
| G12 | connector single-flight | **fixed this pass (`1ca5d8e5`)** | H | FIXED |

## Count

- Fixed total so far: **42** (pass 1: 22 · pass 2: 20)
- Accepted by design: D2, D17, E20, C4(tracked+observed), A5-fixed pass-1
- Open: **~67** — 8 HIGH, 21 MEDIUM, ~38 LOW (unchangeds from audit; several downgraded or closed)

## Priority for pass 3

1. A1–A4 transport unification (cross-OS, cross-process, data-corruption surface)
2. C1–C2 VCS protocol rewrite (repo-level; blocked by migration-gate)
3. G9 / G10 — close or explicitly gate these surfaces in release notes
4. B15 / D1 continued export-UI convergence; B9's fabricated `check_project` result
5. G4 cache-cancel asymmetry; G5 horizon cleanup; remaining LOW sweep
