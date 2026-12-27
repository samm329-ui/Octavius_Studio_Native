# Octavius Studio — Automatic Captioning and Intelligent Clipping Audit

**Scope:** read-only audit and specification. No application source, dependencies, models, configuration, or existing project files were changed. The only intended artifact is this new report.

**Repository state:** branch `production-readiness`, HEAD `a6db34f0fbff74739cf98d7d9320f0baf9b4978e`. The working tree already contained modified and untracked files before this audit; they were left untouched.

**Reference material:** extracted copies of `Trimora_v2-main` and `power-word-detection-main` under the audit temporary root `C:\Users\jishu\AppData\Local\Temp\dsh-1ThFEk\octavius-audit-refs-6b449b78`. Reference paths below are relative to that root. Native paths are relative to this repository.

**Evidence labels used in this report**

| Label | Meaning |
|---|---|
| **Verified Python** | Read directly from the supplied Python reference source. |
| **Verified native** | Read directly from the current Rust/TypeScript source. |
| **Preserved** | Behaviour or constant exists in both the reference and the native implementation. |
| **Intentionally changed** | Native behaviour differs by design and the difference is visible in source. |
| **Unintentionally changed/lost** | A difference not justified by the source, or a behaviour that undermines a stated requirement. |
| **Missing** | Required behaviour is absent from the current implementation; absence is stated only after targeted source search. |
| **Proposed improvement** | Recommendation, not a current behaviour. |
| **Unverified** | Not established by source inspection; requires a test or measurement. |

## A. Executive assessment

Octavius now has a credible **local-first foundation** for both systems. Captioning uses explicitly installed, SHA-256-pinned local models and produces timeline caption items. Clipping has a real, discoverable UI path, deterministic ranking with richer evidence than the reference, persisted results, rendered previews, explicit import, undo-batched insertion, and source-range validation.

The implementation is **not ready for general release as a complete fulfilment of the requested user experience**. It is suitable for a controlled engineering pilot with explicit guardrails once the P1 items below are fixed. The blockers are behavioural and data-integrity issues, not missing scaffolding.

Highest-impact findings:

1. **Caption scope is wrong for a selection-based editor.** The caption command has no source-region input. The UI chooses the first selected media clip and transcribes its *whole source file*; captions are then placed/filtered using the clip. A user who selects a region or clip does not get an explicit "this range only" choice. **Verified native; missing required UX.**
2. **Regeneration can destroy manual edits to previously generated captions.** The UI deletes every prior auto-generated caption from the same source that overlaps the new caption span. Manual captions without the generated marker survive, but edits made *to generated captions* do not. **Verified native; data-loss risk.**
3. **The 1–3 power-word rule is not enforced.** The original fallback and the native port both use `max(1, word_count / divisor)` for sufficiently long segments. With an eight-word line and aggressive intensity, the divisor is 1, so the native path can select up to eight words. **Verified Python and native; product requirement unmet.**
4. **There is no speaker separation or diarization.** No speaker field, diarization stage, or speaker-aware track allocation was found in the native caption pipeline, types, command, or UI. **Missing.**
5. **Clipping analyzes the entire source media before filtering to the selected clip.** This is deliberate in the source comments ("ASR sees the WHOLE media file"), but the UI calls the entry point "Clip this video". It can waste work and return no candidates for a selected clip even when that clip is usable. **Verified native; scope/UX gap.**
6. **The `half-cosine` graph mechanism does not exist in the supplied original.** The original graph service links consecutive segments with `next` edges and serializes the graph as an artifact/context. It does not implement a half-cosine curve or a weighted path search. The native implementation correctly ports the triplet candidate model instead. **Verified Python; requirement premise not substantiated.**

The native port preserves the reference's main numerical policy: duration window, score gate, 15/40/10 pruning, candidate-score weights, ranking-stage weights, narrative/context penalties, final blend, and MMR quality/diversity coefficients. The larger gaps are in **timebase scope, edit safety, speaker support, and explanatory UX**, not in those constants.

**Readiness verdict:** **Conditional GO for a controlled local pilot; NO-GO for product release.** Fix the P1 data-integrity and requirement gaps before describing captioning as selection-scoped, diarized, or 1–3 power-word compliant, or before allowing users to rely on regeneration as a non-destructive operation.

## B. Original Python algorithm reconstruction

### B.1 Segmentation and timing

The original builds atomic segments from transcript chunks.

1. Split chunk text into sentences.
2. Allocate the chunk's time span evenly across sentences: `step = span / max(len(sentences), 1)`.
3. Assign each sentence `seg_start = chunk.start + i * step` and `seg_end = min(chunk.end, seg_start + step)`.
4. Merge segments shorter than the configured minimum (1.2 seconds).

Evidence: `Trimora_v2-main/backend/services/segmentation_service.py:72-75`; the `MIN_SEGMENT_SECONDS` threshold is rooted in `Trimora_v2-main/backend/config/thresholds.py`.

This is **linear sentence interpolation**, not word-level realignment. It assumes even delivery inside each chunk. Word-level timings later added to the native pipeline do not change the clipping decision timebase.

### B.2 Graph construction — the "half-cosine" question

`GraphService.build_graph` creates nodes and, for each adjacent pair, one edge:

`GraphEdge(source=left.id, target=right.id, relation="next")`

Evidence: `Trimora_v2-main/backend/services/graph_service.py:9-29`.

The production pipeline builds this graph at `production_pipeline.py:465` and uses a graph artifact for orchestration context at `production_pipeline.py:693-695`. Direct inspection found **no half-cosine interpolation, no edge-combination score, and no path-selection loop over graph edges**. Cosine similarity appears in narrative, novelty, and optimizer services; that is a different mechanism. **Verified Python.** Any roadmap item that assumes this algorithm exists should be cancelled or based on a new, explicitly specified design.

### B.3 Candidate generation and scoring

Candidates are **hook/body/ending triplets**, not fully written or composed narratives.

- Hooks, bodies, and endings are sorted and pruned by type; caps are 15 hooks, 40 bodies, and 10 endings.
- The candidate loop combines a hook, a body, and an ending subject to chronology, overlap, and gap rules.
- The base score is the weighted sum of the three atomic feature scores. Flow contributes a separate term.

Weights preserved in native constants (evidence below) are:

| Component | Weight |
|---|---:|
| hook | 0.35 |
| body | 0.25 |
| ending | 0.20 |
| flow | 0.20 |

Evidence for the original composition and scoring: `Trimora_v2-main/backend/services/scoring_service.py:39-64`, `:82-120`, and duration/flow methods at `:152-168`. The native equivalents are in `rust/engine/crates/octavius-clipping/src/config.rs:14-31`.

A consequence is that a "clip" may contain **three disjoint source ranges**. Gaps between them are not part of a rendered clip. The original concept is "best hook + body + ending", not a guaranteed contiguous edit.

### B.4 Ranking, story composition, and diversity

The reference ranking orchestration applies sequential gates and scoring. The native port mirrors its stage structure:

`hard constraints → narrative → context → hook quality → density → retention → novelty → confidence-weighted final rank → tie-break → MMR`

Stage weights are 0.25 hook quality, 0.20 narrative, 0.15 context, 0.15 density, 0.15 retention, and 0.10 novelty. Final rank uses the stage blend. These are preserved exactly in `rust/engine/crates/octavius-clipping/src/config.rs:33-39`; the original values are in `Trimora_v2-main/backend/config/ranking_config.py:6-11`.

Global diversity selection uses:

`mmr = lambda_quality * quality - lambda_diversity * max_sim`

with `lambda_quality = 0.7` and `lambda_diversity = 0.3`.

Evidence: original `Trimora_v2-main/backend/ranking/optimizer.py:19-20,43-54`. Native constants: `config.rs:70-72`. The ranking is then sorted by final score. This is **verified preserved** at the formula/constant level; numerical equivalence still needs golden-vector testing.

The reference also contains a deterministic beam-search story composer (`backend/services/deterministic_story_composer.py`). This is separate from the triplet generator. The native implementation has story/composer components, but the clipping worker still produces hook/body/ending candidates. The existence of a richer story composer should not be mistaken for fully composed clip generation.

### B.5 Selection and rendering

The reference's duration window is 15–90 seconds, with a maximum inter-segment gap of 30 seconds, a score gate of 0.35, and a top-k of 20. The native constants match: `config.rs:6-12,26-31`.

The selected candidates are then rendered from their source ranges. In the native path the render operation concatenates the three ranges and **drops the gaps** (`concat=n=3:v=1:a=1` is the relevant renderer contract). This means:

- `duration` is the sum of the three rendered segments, not the span from hook start to ending end;
- a candidate's visible source span can be much longer than its rendered duration;
- the preview can legitimately look non-contiguous.

This is a preserved reference behaviour, but it is a user-experience disclosure gap whenever the UI labels only the rendered duration.

### B.6 Power-word detection

The original power-word detector is cloud-first: it creates a Groq client from `GROQ_API_KEY`, requests an LLM selection per segment, and falls back to a deterministic heuristic and a final guarantee. Evidence: `power-word-detection-main/caption_engine/power_detector.py:76-86,140-151,186-305`; model configuration at `caption_engine/config.py:95-109`.

The intensity rule is:

`effective_max = max(1, len(words) // divisor)` when the segment meets the short-segment threshold, otherwise 1, where light=3, medium=2, aggressive=1.

Evidence: `power_detector.py:165-178,245-246`. This rule **does not impose an absolute three-word ceiling**. It is therefore a reference limitation, not an example of a strict 1–3 product rule.

## C. Native architecture

### C.1 Captioning components

```mermaid
flowchart LR
  UI[Caption modal / header] -->|sourcePath, language, intensity, profile, wordsPerLine| CMD[Tauri caption command]
  CMD -->|resolve + verify profile| RES[Model resolver]
  RES --> ENG[EngineBundle::installed]
  CMD -->|ffmpeg decode whole source to 16 kHz mono WAV| ASR[Local whisper decoder]
  ENG --> ASR
  ASR --> PIPE[octavius-captions pipeline]
  PIPE --> SEG[Sentence segmentation + word alignment]
  SEG --> PWR[Local power-word detector]
  PWR --> LAY[Caption layers / words]
  LAY --> CMD
  CMD -->|caption result| HDR[Editor header]
  HDR --> SPLIT[splitLayerIntoLines: 1–8 words, pause and overlap rules]
  SPLIT --> TL[Timeline caption items]
```

Key native components:

- Tauri command: `apps/desktop/src-tauri/src/commands/captions.rs`. The command accepts `source_path`, language, intensity, profile, words-per-line, and job id, but **no region**.
- Engine and local model loading: `rust/engine/crates/octavius-captions/src/inference/mod.rs:114-170`.
- Caption pipeline, alignment and merge: `octavius-captions/src/pipeline.rs`.
- Power words: `octavius-captions/src/power/detect.rs`; the divisor rule is the same as the Python fallback.
- Timeline line splitting and collision rules: `apps/editor-ui/src/features/editor/captions/caption-timeline.ts` (`CAPTION_GAP_MS=20`, `SILENCE_GAP_MS=500`, minimum durations).
- UI start point: `apps/editor-ui/src/features/editor/timeline/auto-caption-modal.tsx` and `header.tsx`.

**Actual caption selection—verified native:** `header.tsx:177-199` picks the first selected media clip, and if none is selected, picks the first media clip on the timeline. `header.tsx:257-263` passes only that clip's resolved source path and the model/line settings. There is no selected source range or timeline-range control.

### C.2 Clipping components

```mermaid
flowchart LR
  UI[Timeline context menu] --> PANEL[Clip this video panel]
  PANEL -->|start(clip_id)| CMD[Tauri clipping start]
  CMD --> STORE[Timeline store: source path + SourceMapping]
  STORE --> DEC[ffmpeg full-media ASR]
  DEC --> CAP[Caption pipeline: medium, 8 words/sentence]
  CAP --> SENT[TimedSentence list]
  SENT --> RUN[run_with_mapping]
  RUN --> FEAT[Features → story/graph context → triplets → ranking]
  FEAT --> EVID[Evidence + 20-candidate result set]
  EVID --> RENDER[Render top candidates to staged job files]
  RENDER --> RESULT[Persist ClipSet + MP4s]
  RESULT --> PANEL
  PANEL -->|explicit selected ids| IMPORT[Import command]
  IMPORT --> UNDO[One undo batch, source-preserving insertion]
```

- Entry point: `apps/editor-ui/src/features/editor/timeline/timeline-context-menu-manager.tsx` renders `ClipThisVideoPanel`; it is reachable, not an absent feature.
- Job start and command contract: `apps/desktop/src-tauri/src/commands/clipping.rs:110-149`. The clip id is resolved to a full source file and a `SourceMapping`. The source comment explicitly says ASR sees the whole media file.
- Worker: `apps/desktop/src-tauri/src/commands/clipping_worker.rs`. It decodes, runs the caption pipeline at medium intensity and eight words per sentence, converts caption segments to `TimedSentence`, runs clipping and renders candidates.
- Candidate/ranking logic: `octavius-clipping/src/segment.rs`, `candidates.rs`, `ranking.rs`, `source_range.rs`, `timebase.rs`, `story.rs`, `composer.rs`, `v101.rs`, `semantic.rs`, `render.rs`, `store.rs`.
- UI: `apps/editor-ui/src/features/editor/timeline/clip-this-video-panel.tsx`; client interface in `bridge/native-clipping-client.ts`.
- Results UI includes progress and cancel, per-candidate video preview, score and rank evidence, transcript lines, selection, explicit import, and a delete control. Import is called only from the explicit action and is wrapped in one history revision.
- Persistence: Tauri commands load stored results by clip id (`clipping.rs:265-272`), so closing and reopening the panel can recover a completed set.

### C.3 Model and dependency lifecycle

```mermaid
flowchart TB
  PROFILE[Profile selection: Quality or Lite] --> RESOLVE[Resolve installed model]
  RESOLVE --> VERIFY[SHA-256 verification at resolution]
  VERIFY --> LOAD[EngineBundle::installed: create engine]
  LOAD --> JOB1[Caption job]
  LOAD --> JOB2[Clipping worker's ASR stage]
  JOB1 --> UI1[Caption items]
  JOB2 --> UI2[Timed sentences]
  LOAD -.no process-level cache observed.-> X[New model load per job]
```

Model profiles are explicit, verified, and local. The manifest pins SHA-256 values; the quality profile is approximately 1.08 GB and the lite profile approximately 190 MB (`octavius-captions/src/models/manifest.rs`). Download code stages a partial file, resumes with an HTTP Range request, verifies SHA-256, then atomically renames (`models/download.rs`). A local import path and a model setup dialog exist.

No process-level cache of loaded engines or shared transcript cache was found in the command paths. `EngineBundle::installed` is constructed in the caption command at `captions.rs:284` and again in `clipping_worker.rs:86`. A clipping run and a caption run for the same source therefore repeat decode and model work. **Verified native; proposed improvement for shared infrastructure.**

## D. Migration-parity report

| Area | Reference / expectation | Native behaviour | Classification |
|---|---|---|---|
| ASR execution | Reference power-word package is cloud-first; clipping reference orchestrates transcription externally | Local whisper model, explicit profiles, hash validation | **Intentionally changed**; meets local-first goal. Accuracy and latency **unverified**. |
| Model acquisition | No unified pinned-install UX in the reference material reviewed | Explicit catalog, download, resume, checksum, local import, cancel | **Intentionally changed / improvement** |
| Sentence timing | Chunk time evenly distributed across sentences, merge short segments | Same rule, word timings carried but candidates use sentence times | **Preserved**; quality opportunity |
| Graph construction | Consecutive `next` edges; graph artifact/context | No half-cosine path algorithm; triplet candidate model retained | **Preserved premise corrected**. Half-cosine is not an original feature. |
| Candidate shape | Hook/body/ending triplets with possible gaps | Hook/body/ending triplets with gap constraints | **Preserved** |
| Candidate gates | 15–90 s, max 30 s gap, min score 0.35, 15/40/10 pruning, top 20 | Same constants in `config.rs` | **Preserved** |
| Score weights | 0.35 / 0.25 / 0.20 / 0.20 | Same constants | **Preserved** |
| Ranking stages | Six stage weights and penalties | Same six weights, penalties, final blend, MMR 0.7/0.3 | **Preserved** at constant/formula level; numerical equivalence **unverified** |
| Story composition | Deterministic beam-search story composer exists | Story/composer modules exist; worker uses triplet candidates | **Partially preserved / needs explicit product decision** |
| Power-word model | Cloud LLM first, heuristic fallback, divisor-based guarantee | Local heuristic/priority selection and divisor-based final guarantee | **Intentionally changed** to local-deterministic; output quality **unverified** |
| Power-word count | Divisor rule, not strict 1–3 | Same divisor rule; long lines can exceed 3 | **Preserved limitation; product requirement unmet** |
| Speaker handling | No native speaker-aware path found; reference material also did not provide a diarization implementation | No speaker field, no diarization batch, no speaker labels | **Missing** |
| Caption source selection | Timeline selection generally implies scoped editing | First selected media clip; entire source file always transcribed | **Missing required scope UX** |
| Caption regeneration | Users expect repeat generation not to discard edits | Overlapping prior auto captions are deleted by source; manual-only captions are preserved, but manual edits to generated items are not | **Unintentionally changed/lost** |
| Caption timing placement | Word-level data available | Engine word timings exist; UI splits lines to 1–8 words, 20 ms caption gaps, 500 ms silence threshold | **Intentionally added / preserved constraints** |
| Clipping selected-clip scope | UI entry point is "Clip this video" | Whole source ASR, then candidates filtered by visible source range | **Verified native**; scope and cost mismatch |
| Clipping results UX | Preview/control before insertion | Preview, score/rank, transcript, selection, explicit import, persistence, delete guard | **Intentional improvement** |
| Source preservation | No source mutation | Imports are new generated clips; original media is not overwritten; insertion is explicit and undo-batched | **Preserved / improvement** |
| Ranking evidence | Explainability is useful; source rank must describe displayed set | Evidence is richer, but post-ranking source-range filtering truncates `ranking.ranked` without synchronizing `clip_set.ranking_evidence` | **Unintentionally changed / consistency bug** |

## E. Algorithm correctness review

### E.1 What is demonstrably correct

**Verified native and preserved:** the primary weights and gates listed in section D match the Python values exactly. The MMR expression, final sort, triplet composition, hard duration window, gap limit, minimum candidate score, pruning caps, top-k, and retry/candidate order are implemented in Rust with the same policy. The native source-range/timebase layer adds typed visibility checks that the reference did not have.

**Verified native:** caption UI line construction enforces a 20 ms separation between neighboring caption items and respects pauses of at least 500 ms, with minimum caption/word durations. These are sensible rendering constraints.

### E.2 Correctness and behaviour defects

1. **Power-word ceiling (`D-01`).** Native `Intensity::divisor` returns 3/2/1 and the detector computes a divisor-based effective maximum. This mirrors the original but does not satisfy the requirement of no more than three highlighted words. It also contradicts any user-facing "max" label that implies a strict cap. **Verified native.**
2. **Speaker attribution (`D-02`).** Native caption types/pipeline have no speaker identity or simultaneous-speech handling. Every caption is placed without speaker ownership. **Missing.**
3. **Scope/timebase (`D-03`).** Captions use a single source path. The UI does not offer "full media", "visible clip", and "custom range" as separate choices. A timeline clip's trim is not passed to ASR. **Verified native.**
4. **Regeneration safety (`D-04`).** Matching prior generated captions by source and time overlap is sufficient to replace generated output, but not to preserve user edits. There is no revision/dirty state, conflict surface, or merge. **Verified native data-loss path.**
5. **Clip scope and cost (`D-05`).** ASR runs against the full media before source-range filtering. This can be intentional for consistent source timebases, but it must be explicit in the UI and, ideally, cached. **Verified native.**
6. **Stale ranking evidence (`D-06`).** The clipping pipeline copies `ranking.ranking_evidence` into the result before worker-level source filtering. The worker truncates the ranked vector but not the evidence vector. On filtered sets, ranks in the evidence can refer to candidates no longer displayed. **Verified native.**
7. **Timing precision (`D-07`).** Word timings travel with sentences, but segment start/end are still derived from interpolation. Candidate boundary decisions can be off even though aligned word timestamps are available. This is **preserved** from Python, not a regression.
8. **Rendered duration vs source span (`D-08`).** Dropping gaps is intentional in the triplet design, but the result's duration does not communicate how much source is skipped. **Preserved but under-explained.**
9. **Output-count guarantee (`D-09`).** Up to 20 is enforced; a guarantee of 15–20 high-quality usable candidates is not. If fewer than 15 survive score, source-range, or safety gates, the UI can show fewer without explaining why. **Missing product guarantee.**
10. **Caching and reuse (`D-10`).** Per-job model loading and repeated full ASR waste time and memory. It is a shared-infrastructure gap, not a scoring bug. **Verified native.**
11. **Quality of local power-word detection (`D-11`).** The native deterministic comparator/priority heuristic is a material algorithm change from the original per-segment LLM. Local-first justifies the change, but there is no evidence yet of comparable selection quality. **Unverified.** Do not claim parity on semantics or quality; claim only the preserved divisor/fallback structure.

### E.3 Algorithmic premise correction

The requested audit looked for a "half-cosine" graph mechanism. There is no such function or path objective in the supplied original. The original graph is a linear adjacency artifact. Implementing a half-cosine feature would be a **new product feature**, not parity. This should be recorded in the backlog as an experiment, not a migration defect.

## F. Exact user-experience specification

### F.1 Common generation contract

For both captioning and clipping:

- The entry point must display the **effective input scope** before work starts.
- The user must be able to choose or at least confirm the source and time range.
- Model/profile selection and download must be explicit, with size and hardware suitability shown.
- Cloud inference must not be implicit; a local-only product must work with no network after models are installed.
- Long operations expose stage, percentage, cancel, and retry-without-losing-input states.
- Generated results must be reviewable before they alter the user's edit, unless the user explicitly opts into auto-apply.
- Insertion is explicit, undoable as one revision, and never destructive of original media.
- Failures identify the stage: model, decode, ASR, ranking, source-range validation, render, or import.

### F.2 Automatic captions

**Launch and scope.** From a selected media clip, the modal must show one of: fully selected source media, visible portion of selected clip, or custom in/out range. The initial default should be unambiguous. A user who selects "visible clip" must not receive a transcript of the whole source silently.

**Settings.**

- Language: auto-detect if available, otherwise the supported explicit choices.
- Model profile: at least Lite and Quality, with approximate size and minimum RAM.
- Caption line width: 1–8 words, exactly as the UI advertises.
- Power-word intensity: light, medium, aggressive, with an explicit, testable maximum of three highlighted words per caption line.
- Speaker mode: off by default or "detect speakers"; no speaker metadata should be invented when unsupported or uncertain.
- Optional advanced controls: punctuation/casing, number formatting, filler removal, and speaker naming. These should not be hidden under an intensity setting.

**Generation and review.** Show a preview of timing and text with word highlighting. The user can edit text and word timing. Generation of a range replaces only the generated output for that range after confirmation that names the affected caption items. The product may offer auto-apply only as an opt-in.

**Edit preservation and regeneration.** A caption edited by the user is "dirty." On regeneration the system must preserve dirty text/timing/word-highlight edits or explicitly offer a selectable overwrite after showing the diff. It must not silently delete all overlapping generated captions. At minimum, protect text edits; a later enhancement can merge timing. Undo must restore the complete prior generated set and its edits.

**Multiple speakers.** When two speakers overlap, captions must assign the segment to a speaker track and visually identify the speaker. Placement must avoid text collisions. If diarization confidence is low, the UI must allow review/merge rather than inventing a confident label. Speaker naming must persist per media source.

**Post-edit state.** A generated caption's provenance must remain inspectable (model/profile/range), but provenance must not make it undeletable or make the item a second class of caption. Manual and generated captions share one editing surface.

### F.3 Intelligent clipping

**Entry and scope.** "Clip this video" must state that analysis uses the full source file with the selected clip as the allowed result window, or offer a source-only analysis mode. If only 10 usable candidates exist, the UI should say why rather than pretending 20 were found.

**Progress.** Show deterministic stages: decoding, transcription, feature extraction, story composition, ranking, source validation, rendering. Percentage can advance only; cancel must stop conversion and rendering with bounded latency and leave no published partial result.

**Result card.** Each result must show:

- video preview;
- title and transcript snippet;
- source ranges and rendered duration, including a clear indication when gaps are omitted;
- total score, final score, rank, and an inline "why this ranked" panel;
- selection checkbox, import, and delete;
- clear indication if it is not eligible for import because it references media outside the visible clip.

**Selection and insertion.** Selection is per candidate. Default selection can be "recommended" only if labelled as such; a blanket pre-selection of all candidates is acceptable only if the import action remains explicit. Import must be one undoable edit, insert after the source, and never mutate source clips.

**Persistence and deletion.** Results remain discoverable after closing the panel. Deleting results must not break imported clips. The current guard that refuses deletion while files are in use is correct; keep it and explain it in the UI.

## G. Shared infrastructure specification

This is the target architecture for both systems; it does not describe what is fully present today.

1. **Single model registry.** One catalog for all local roles (ASR, alignment, diarization/embedding, optional language models), with stable id, revision, SHA-256, size, minimum RAM, license, capability, and compatible backends. The manifest should be the only source of model truth for both captioning and clipping.
2. **One verified install root.** Use the current shared model root. Verify hash before use; download into a staging file; publish atomically; resume safely; tolerate a server that ignores Range by discarding the stale partial. This is already the right pattern in `models/download.rs` and should remain the shared contract.
3. **Job API with explicit scope.** A common request contains source identity, scope (whole source, source range, timeline clip), timebase, model/profile, options, and cancellation token. Avoid subsystem-specific source-path-only APIs.
4. **Content-addressed transcript cache.** Key raw transcripts by source content identity, ASR model revision, language, and relevant decode settings. Invalidate on source change, model revision, option change, or user request. Keep generated captions and manual edits separate so clearing ASR cache cannot erase edit state. Cache only raw artifacts, not user-facing results masquerading as fresh output.
5. **Process-level engine cache.** Reuse loaded model handles across jobs, keyed by model revision and transcriber options, with bounded size and eviction. Verify once, then reuse. This avoids paying a 1 GB model load for every caption run and clipping run.
6. **Scheduler and resource controls.** Set a configurable concurrency limit; serialize or queue conflicting GPU/NPU use; expose CPU-thread budget. Cancellation must propagate through decode, inference, ranking, and render. Jobs must publish only final files atomically and must clean job-private staging on failure.
7. **Versioning and diagnostics.** Persist model revision, pipeline version, option schema version, and stage timings for support. Never store credentials for default local operation. Local telemetry must be opt-in if it includes content.
8. **Quality telemetry.** Log anonymous, aggregate count/score distributions and timing only if permitted by the user. Human-labelled quality fixtures are the primary correctness gate; the model never grades itself.
9. **Compatibility gate.** A migration or model revision must pass stored golden fixtures for segmentation, ranking, caption splitting, and import before release.
10. **Source-preservation invariant.** Every operation works from a read-only source reference. Any export/import creates new artifacts and a reversible edit.

## H. Gap and defect register

Severity: P0 = crash, security, or total data loss blocker; P1 = requirements or user-data integrity failure; P2 = significant quality, scope, or performance gap; P3 = minor polish.

| ID | Severity | Evidence label | Finding and evidence | Required change | Acceptance criteria |
|---|---|---|---|---|---|
| H-01 | P1 | Missing / Verified native | Captions transcribe the whole source of the first selected media clip; no region control. Evidence: `captions.rs` command signature has no range; `header.tsx:177-199,257-263`. | Add explicit source scope to command and UI; pass source timebase and trim. | A user can choose whole source, visible clip, or custom range; generated captions never include text outside the chosen range; scope is shown before generation. |
| H-02 | P1 | Preserved limitation | 1–3 power-word requirement is not met for long lines. Divisor math can select more than three. Evidence: `octavius-captions/src/types.rs:131-143`; `power/detect.rs`; Python `power_detector.py:165-178`. | Enforce a strict per-line maximum after selection; test light/medium/aggressive at 1, 3, 4, and 8 words. | Every generated line has at most the configured maximum, capped at 3, at all intensities and supported line lengths. |
| H-03 | P1 | Missing | No speaker-aware processing, fields, or UI. | Add a local diarization/attribution stage with confidence, speaker labels, and multi-speaker placement. | Overlapping speakers receive separate attributable segments; low-confidence labels are reviewable; no speaker is invented from a single voice. |
| H-04 | P1 | Unintentionally changed/lost | Regeneration deletes overlapping auto captions by source and time; manual-only captions survive, but edits to generated items do not. Evidence: `header.tsx:350-362`. | Add dirty-state tracking and merge/replace confirmation; preserve edited content by default. | Regeneration preserves text/timing edits unless the user explicitly chooses overwrite; undo restores the prior set. |
| H-05 | P2 | Verified native | Clipping ASR covers the whole media even when the user selected a clip. Evidence: `clipping.rs:140-149`. | Either offer source-only mode with clear disclosure or analyze the requested scope with correct mapping; add transcript reuse. | UI states the scope; no hidden whole-file analysis; repeated caption+clipping work reuses the transcript. |
| H-06 | P2 | Unintentionally changed | Source-range filtering runs after ranking and truncates `ranking.ranked` but not `clip_set.ranking_evidence`; displayed ranks can refer to removed candidates. Evidence: `pipeline.rs:201`, `clipping_worker.rs:173-229`, DTO `clipping_dto.rs:195`. | Rebuild or filter evidence with the surviving candidate set; add a consistency assertion. | Every displayed candidate has exactly one consistent evidence row; ranks are contiguous and match visible ordering. |
| H-07 | P2 | Preserved limitation | Word timings exist but segment start/end still use chunk interpolation. Evidence: `octavius-clipping/src/segment.rs:5-6`; Python `segmentation_service.py:72-75`. | Use aligned word timings for segment boundaries where confidence is acceptable; fall back deterministically. | Boundary timestamps track word timing; golden tests cover fallback and confidence thresholds. |
| H-08 | P2 | Preserved but under-disclosed | Render drops gaps and reports rendered duration; source span can be much longer. Evidence: triplet ranges and `render.rs` concat contract. | Show both source span and rendered duration; mark omitted gaps in the preview. | User can see exactly which source ranges are used and what time was removed. |
| H-09 | P2 | Missing | No guarantee that 15–20 high-quality candidates are returned when enough material exists. Evidence: `PREVIEW_TOP_K=20`; `MIN_CANDIDATE_SCORE=0.35`; no minimum-result policy found. | Separate "eligible candidates found" from "requested sample"; report gate counts and make ranking thresholds visible. | User sees count and reasons; product does not promise 15–20 when gates legitimately produce fewer. |
| H-10 | P2 | Missing | No process-level engine cache or transcript reuse; model loads per job. Evidence: `EngineBundle::installed` called at `captions.rs:284` and `clipping_worker.rs:86`; no cache found. | Add bounded engine cache and shared transcript cache as specified in G. | Model loads once per revision while idle capacity remains; second job on same source/model skips ASR. |
| H-11 | P2 | Unverified | Native local power-word quality is not benchmarked against the original LLM-first behavior. | Build a labelled Hinglish/English fixture set; compare precision/recall of top-word selection. | Quality report with confidence intervals; release decision recorded; no unsupported parity claim. |
| H-12 | P3 | Verified native | Caption insertion uses first selected media clip rather than the caption surface's active clip; wording and scope can surprise. Evidence: `header.tsx:177-199`. | Show target clip and allow change before generating. | User confirms or changes the target; no silent fallback to the first media clip. |

## I. Additional opportunities

1. **Use word timings instead of interpolation**, with confidence-aware boundary handling. This improves both caption accuracy and clipping hooks.
2. **Compose contiguous narratives** from the hook/body/ending model when gaps are large, rather than only trimming three disjoint ranges. Keep the triplet as a baseline and make composition experimental.
3. **Local semantic embeddings for narrative scoring** with a small, versioned model; benchmark against the reference's similarity thresholds before changing policy.
4. **Transcript and analysis reuse across captioning and clipping** could remove duplicated ASR, decode, and model startup. This is a user-visible speedup greater than most micro-optimizations.
5. **Review/diff workflow for regeneration** with highlighted changes, keep/replace per segment, and undo preview.
6. **Candidate explanation panel** that translates ranks and gate failures into plain language, not only raw scores.
7. **Quality instrumentation** with an internal label set, including Hinglish, overlapping speech, music, accents, and short social clips.
8. **Cancel responsiveness**: test during download, ffmpeg decode, inference, ranking, and render, and clean staging artifacts on every path.
9. **Structured diagnostics** that record stage time and gate counts without transcript content by default.
10. **Product copy correction**: remove or rewrite "Clip this video" if full-source analysis remains. Honest scope is a feature, not an apology.

## J. Test and performance qualification plan

### J.1 Verification status in this audit

- **Completed:** direct source inspection of Python reference and native implementation, targeted searches for the graph and half-cosine premise, model lifecycle inspection, UI reachability inspection, and source-range/regeneration inspection.
- **Not completed:** test execution was blocked by the environment, not by test failures:
  - `node --import tsx --test tests/native-captions-contract.test.ts tests/native-clipping-contract.test.ts` failed with `spawn EPERM` when Node's runner or esbuild attempted a child process.
  - Running the contract files directly also failed with `spawn EPERM` in esbuild.
  - `cargo test -p octavius-clipping --lib` could not open the configured target lock. The configured target directory was outside the writable sandbox; changing project configuration was out of scope.
- **Consequence:** no test-pass claim is made. The defects above are established from source, not from runtime failures.

### J.2 Required test suite before release

**Captioning**

- Scope matrix: test source ranges chosen outside/inside a clip, trim offsets, gaps, and multi-clip sources.
- Word-line matrix: 1–8 words, punctuation, Hinglish code-mixing, numbers, and long tokens.
- Power-word count for all intensities and line lengths; assert strict maximum of three.
- Timing: pause boundaries, minimum durations, non-overlap, and missing word timings.
- Regeneration: preserve manual captions, preserve edited generated captions, no stale ghosts, undo completeness.
- Speaker fixtures: one speaker, two overlapping speakers, rapid turn-taking, low confidence.
- Model lifecycle: missing, partial, corrupt hash, successful resume, cancel during download, import, and delete.
- UI contract: target clip, progress, cancel, review, apply, failure messages.

**Clipping**

- Golden candidate/rank vectors from Python for any cases where the native port intends numerical parity.
- Timebase property tests: source time vs timeline time, trimmed clips, offset insertion, end-of-media, non-finite ranges.
- MMR determinism and tie-breaking; duplicate semantic candidates; filtering consistency.
- Exact three-range rendering; gaps dropped; rendered duration equals rendered stream; audio/video match.
- Source-range filter after ranking: evidence rows, ranks, and displayed candidates agree.
- Persistence, reopen, delete guard while imported, delete after removal of imports.
- Import is explicit, undo restores the exact previous state, and original media hashes are unchanged.

**Shared infrastructure**

- Cache hit/miss invalidation on model revision, source mutation, option change, and explicit clear.
- Concurrent jobs for the same source/model; no duplicate loading; memory ceiling respected.
- Cancellation latency at each stage; no published partial files; no orphan staging output.
- Model download with server ranging, a server ignoring Range, interrupted writes, and hash mismatch.

### J.3 Quality evaluation

Use a fixed, human-labelled corpus covering Hinglish, English, background music, overlapping speakers, quiet audio, and long pauses. Score power-word selections and clip candidates separately. For clipping, measure hook/body/ending precision, narrative coherence, duplicate rate, and top-5 usability. For captions, measure word error rate, timing boundary error, and power-word precision/recall. Report uncertainty and version the fixtures. Do not use tests only that compare a new implementation with itself.

### J.4 Performance measurements to establish

For each supported profile and a reference machine, measure:

- cold model load time and memory;
- ASR time per minute of audio;
- full clipping analysis time and stage breakdown;
- render time per selected candidate;
- peak process memory, CPU threads, and GPU/NPU use;
- cancel latency from request to stopped work;
- UI progress cadence (proposed: at least one update per second during work);
- second-run improvement from cache and transcript reuse.

Set budgets from measured baseline and product requirements; do not silently treat no measurement as acceptable. Storage and cache size must be bounded and show reclaimable space in settings.

## K. Dependency-ordered implementation roadmap

**Phase 0 — Baseline and contract harness (read-only preparation for implementation)**

Create the test environment outside the restricted target directory, capture the existing dirty-tree baseline, and freeze golden fixtures for segmentation, candidate gates, rankings, caption line splitting, and rendering. Record model revisions and current timing. Exit gate: reproducible tests can run and fail for the stated reasons when a defect is reintroduced.

**Phase 1 — Protect user edits and make generation explicit**

Address H-04 and H-12 first. Add dirty-state/revision tracking, regeneration diff/merge, explicit target confirmation, and undo. Exit gate: editing a generated caption and regenerating cannot lose text or timing without an explicit overwrite; tests cover this. This must precede any further caption-generation work.

**Phase 2 — Correct caption scope and power-word contract**

Address H-01 and H-02. Add explicit source/timeline range to the caption request and UI; enforce a strict three-word ceiling after selection. Exit gate: scope and cap tests pass across language/intensity/line-width combinations.

**Phase 3 — Clipping scope, timing, and evidence correctness**

Address H-05 through H-09. Decide and document whether clipping analyzes entire media or selected scope; make the UI truthful; add transcript reuse if Phase 1 of shared infrastructure is available; correct post-filter evidence; use word timing where allowed. Exit gate: timebase tests, evidence-consistency tests, and preview/duration disclosure are complete.

**Phase 4 — Shared model and transcript infrastructure**

Address H-10 and the architecture in G. Add a single registry-backed install root, bounded engine cache, and content-keyed raw transcript cache. Exit gate: two sequential jobs with the same source/model reuse loading and ASR; invalidation and cancellation tests pass.

**Phase 5 — Speaker support and quality experiments**

Address H-03 and H-11. Introduce local diarization as a versioned model deployment, with confidence and review. Benchmark the deterministic power-word detector and any embedding/story changes against the labelled corpus. Exit gate: speaker fixture results are reviewable; quality claims are measured. Do not market full diarization until overlapping-speech recovery is demonstrated.

**Phase 6 — Release readiness**

Run the full J suite, audit all requirement claims against source and tests, verify no network is required after installation, and confirm user-edit/undo invariants. Only then remove the pilot-only limitation.

## L. Final readiness verdict

**NO-GO for general release.** The product has strong local-first engineering and a real clipping pipeline, but it cannot yet claim the requested experience without qualification:

- caption generation is not scoped to a user-selected range and can overwrite edits to generated captions;
- the 1–3 power-word guarantee is not enforced even though the UI exposes power levels;
- speaker-aware and multi-speaker behaviour is absent;
- clipping does full-source analysis behind a "this video" entry point and can show stale rank evidence after selection filtering;
- the caching and reuse necessary for a responsive local editing workflow is not present across jobs;
- runtime tests were not executable in this audit environment, so no verified performance or quality claim can be made.

**GO conditionally for a controlled engineering pilot**, with the pilot clearly described as local deterministic captioning plus hook/body/ending clip discovery, no diarization guarantee, and no non-destructive regeneration promise until Phase 1 is complete. Re-evaluate readiness after Phase 3 and again after Phase 6.

The correct immediate engineering priorities are, in order: **protect edits, make scope honest, enforce the strict power-word limit, then fix clipping evidence/scope and add shared caching.** The half-cosine graph premise is not a migration dependency and should not drive the roadmap.
