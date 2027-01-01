# Native Caption Pipeline: Backend, Engine and Editor Workflow Audit

**Reviewed branch:** `feature/trimming-caption-pipeline`  
**Reviewed revision:** `a6db34f0f`  
**Worktree:** `D:\Octavius_Studio_Native_worktrees\trimming-captions`  
**Date:** 2026-12-26

This review covers the native caption system actually integrated into Octavius Studio: the Rust engine, the Tauri command bridge, model provisioning, the caption result contract, and the editor workflow around generating and placing captions. The Python Power Word Detection interface is not the subject of this review.

## Verdict

The native caption system is a serious, coherent local-first implementation. Its strongest parts are its clean ownership boundaries, fail-closed model verification, offline inference path, explicit timing provenance, cancellation-aware chunk loop, and careful conversion of word timings into non-overlapping timeline captions.

It is **not ready to be called production-ready** for three reasons:

1. There is no executed end-to-end accuracy evidence. The only real-model, real-speech evaluation is ignored, and the tests run here compiled without the Whisper backend.
2. The timing path can throw away acoustic evidence because sentence windows are constructed from uniform interpolation before measured token times are matched.
3. Quality failures and low-confidence timing are mostly invisible to the editor user. The backend can produce a clean-looking caption track after rejecting speech or falling back to estimated word times.

The correct description today is **a strong offline implementation with promising engineering foundations, still at a pre-release accuracy/experience gate**.

## Evidence standard

- **Verified in code:** confirmed by reading the named files at the review revision.
- **Tested:** observed from the command recorded in [Verification](#verification).
- **Unverified:** not executed in this review. This includes the Tauri commands, FFmpeg conversion, real Whisper inference, the full editor workflow, and any subjective accuracy claim.
- **Expected:** reasoned from the implementation but not observed in a running application.

No source files were changed for this review.

## 1. Architecture as implemented

```text
Editor: Auto Caption / model setup
        |
        v
Explicit model readiness check
        |
        v
Tauri: octavius_captions_generate
        |
        +--> FFmpeg decodes the whole source to 16 kHz mono s16le WAV
        |       in a temporary directory
        |
        +--> pinned model resolver: requested profile must be hash-verified
        |
        +--> EngineBundle: Whisper transcriber + deterministic aligner + identity refiner
        |
        +--> Rust pipeline: quality -> overlap chunks -> transcription -> filtering
        |       -> merge -> sentence split -> word alignment -> drift clamp
        |       -> alignment validation -> power-word selection
        |
        +--> CaptionLayer mapping: is_power -> bold, timing provenance preserved
        |
        v
Editor: clip placement with trim/speed mapping -> non-overlapping caption clips
```

The important architectural decision is that this is **not a caption microservice**. It is an in-process library with a typed Tauri adapter. Each layer has a narrow responsibility:

- `octavius-captions` accepts normalized audio and produces segment/word data. It does not run FFmpeg, write project state, or emit SRT/VTT.
- The Tauri command owns host-specific work: finding FFmpeg, decoding media, locating app data, installing/verifying models, emitting progress events, and mapping results into DTOs.
- The editor owns user intent, project mutation, styling, timeline replacement, and trim/speed placement.

That separation is good. It makes the engine testable and prevents export or UI concerns from leaking into the transcription core.

### Main components

| Layer | File | Responsibility |
|---|---|---|
| Engine API | `rust/engine/crates/octavius-captions/src/lib.rs` | Public types and pipeline entry point |
| Pipeline | `rust/engine/crates/octavius-captions/src/pipeline.rs` | Progress, quality gate, chunking, transcription, alignment, scoring, power words |
| Whisper adapter | `src/inference/whisper.rs` | whisper.cpp model load and timed token extraction |
| Inference boundary | `src/inference/mod.rs` | Transcriber/aligner/refiner traits and engine assembly |
| Alignment | `src/alignment/evidence.rs` | Token-to-word reconstruction and explicit interpolation |
| Quality gate | `src/quality_validate.rs` | Empty/repetitive text, ASR confidence, timing, language, hallucination checks |
| Power words | `src/power/detect.rs` | Deterministic dictionary/heuristic selection |
| Caption adapter | `src/caption_layer.rs` | Engine segments to caption-layer words and validation |
| Model manager | `src/models/{manifest,download,resolver,manager}.rs` | Pinned manifests, download, import, verification |
| Tauri bridge | `apps/desktop/src-tauri/src/commands/captions.rs` | Jobs, media conversion, events, DTOs |
| Editor bridge | `apps/editor-ui/src/features/editor/bridge/native-captions-client.ts` | Typed invocation and event listeners |
| Timeline placement | `apps/editor-ui/src/features/editor/captions/caption-timeline.ts` | Layer-preserving splitting, non-overlap, trim/speed mapping |

## 2. Backend design: what is genuinely good

### 2.1 Clear local-first boundary

The generation path never uploads media. The model is installed or imported locally under a canonical model root, resolved through one shared resolver, and loaded in-process. The Tauri command has no Python service, no localhost port, and no inference-time network call.

The download path is a separate, explicit feature. The retrieval client verifies the pinned SHA-256 while the file is being written. A server that ignores a range request is detected and the partial file is restarted from the beginning rather than appended incorrectly.

This is a real offline architecture, not an online service with an “offline” label.

### 2.2 Fail-closed model handling

The manifest pins model identity by SHA-256. A file that merely exists is not considered installed:

- The resolver re-hashes the file and requires the expected digest.
- Generation passes an explicit requested profile into `resolve_profile`.
- If that profile is not genuinely installed, the request fails instead of silently substituting the larger or smaller model.
- Model import copies to a temporary file, verifies the digest, and only then publishes the model.
- Settings and model identity are parsed through typed enums rather than free-form strings at the engine boundary.

This is one of the strongest parts of the implementation. It is also appropriately honest about roles: the reserved LLM role cannot cross the bridge because no LLM engine is currently built.

### 2.3 Job isolation and cleanup

Generation and downloads use per-job cancellation tokens keyed by job id. The token is installed before work starts, and an RAII guard removes it on normal return or panic. Cancelling one job cannot change another job’s token.

The FFmpeg child has a watchdog timeout and receives cancellation while it is running. The temporary WAV directory is removed by RAII. The engine’s chunk overlap uses in-memory audio and does not create temporary chunk files.

This is materially better than a single global “cancel” flag or leaked temporary audio.

### 2.4 Evidence and provenance are explicit inside the engine

The engine distinguishes:

- Whisper token timing as `WhisperToken`.
- A timing value supplied through another route as `ForcedAlignment`.
- Estimated placement as `Interpolated`.

Missing token timestamps, invalid boundaries, and missing token probabilities are not silently converted into high-confidence measurements. This provenance survives into the caption DTO and is placed into the caption clip metadata.

This is the right contract. Its current weakness is that the user interface does not communicate it, and one upstream step discards good evidence before it reaches the contract.

### 2.5 Engine checks before publication

Before returning caption layers, the adapter checks segment and word time validity and score range. The editor then enforces a separate invariant:

- Captions do not overlap.
- Words inside a caption do not overlap.
- Existing layers are preserved rather than flattened and regrouped across speaker/silence boundaries.
- Word times are mapped through the source clip’s trim and speed, not just added to the clip’s timeline start.
- Manual captions without a generated marker are not deleted.

The caption timeline implementation is notably careful. It prefers shortening an earlier caption to shifting a later one, can split at pauses, and has special handling for invalid ranges. That is a meaningful quality improvement over a naive “group every N words” caption builder.

## 3. Pipeline procedure, phase by phase

### 3.1 Init and input contract

The Tauri command always decodes the source to 16 kHz mono signed 16-bit PCM before passing it to the pure engine. The Rust WAV decoder itself rejects a WAV that is not already in that exact format. That strictness is good for the library boundary, but it means the engine is not independently usable on YouTube, MP4, stereo, 44.1 kHz, or compressed audio without the app’s FFmpeg adapter.

Progress starts at 5%. A cancelled or failed engine run emits a final `-1` percentage phase. The failure path also closes the logger with the error.

### 3.2 Audio quality estimate

The engine computes SNR, estimated speech rate, and RMS using an in-process FFT path. A measurement failure falls back to safe defaults rather than taking down the job.

The quality tier affects chunking and thresholds. Low-SNR audio uses stricter, shorter chunks. There is no separate speech/non-speech detector that drops silent input before transcription; silence and empty transcripts are handled later.

### 3.3 Chunking

Normal audio uses 30-second windows with 2-second overlap. Strict audio uses 15-second windows with a 3-second overlap. Each chunk has a short fade to reduce boundary clicks.

Progress runs from 15% to 65% over the chunks. That range is fixed by chunk count, not by measured cost. Long or difficult chunks therefore do not affect the apparent time remaining.

### 3.4 Transcription

Whisper currently runs as a local in-process backend:

- One Whisper state is held behind a mutex inside a transcriber, so one engine instance performs one inference at a time.
- Threads are available parallelism capped at eight, with a fallback of four.
- Token timestamps are requested with the experimental token-timestamp API.
- Token text, token probability, and token start/end times are extracted.
- Tokens outside the segment time window are discarded.
- Language is explicitly set to `en`, `hi`, or `bn`; Hinglish uses Whisper auto-detection because it has no single Whisper language code.

The main limitation is practical: on CPU, a large model over a long file will be slow. Tauri runs the pipeline in a blocking worker, so the webview remains responsive, but the generation itself is still computationally expensive.

### 3.5 Text cleaning and refinement

Filler removal runs before the refiner. The production engine uses `IdentityRefiner`, so the “refinement” phase currently trims text and returns it unchanged. It does not correct spelling, grammar, punctuation, transliteration, or proper nouns.

This is honest (the build does not pretend an LLM is active), but it means a large part of the reference project’s potential correction quality is not present yet.

### 3.6 Quality validation

The quality gate evaluates independently observable signals:

- Empty text.
- Single-word transcripts (warning).
- Highly repetitive text (reject).
- Mean ASR token confidence below 0.40 (reject); below 0.70 is a warning.
- Missing confidence evidence (warning).
- Missing timing evidence (warning).
- Partial word timing coverage below half (warning).
- Invalid word boundaries (reject).
- Language mismatch (warning, but see the defect below).
- Hallucination word-count mismatch (reject).
- Repeated n-grams (warning).
- Chunk-boundary duplication (warning).

This is a real gate, unlike a constant-score gate. But accepted warnings never reach the user, and rejected chunk evidence is retained in the global evidence list even though that chunk produces no accepted text.

### 3.7 Merge and sentence construction

Chunks are merged in order, with overlap-aware deduplication. Sentence splitting uses a maximum word count provided by the caller and a strict maximum for low-quality audio.

The current implementation distributes each merged segment’s duration uniformly across its sentences. That is only a temporary window. It is not measured sentence timing.

### 3.8 Word alignment

The aligner uses the measured word evidence where it matches a sentence’s word sequence and time window. Every other word is inserted with explicit `Interpolated` provenance and no timing confidence.

A drift-clamp pass ensures monotonic timing. The alignment validation result is computed and then discarded. It does not change the returned result, does not create a visible warning, and does not block completion.

### 3.9 Power words

Power-word detection is deterministic and offline. It uses filler lists and priority/dictionary rules or a longest-word heuristic. Every non-empty segment is then guaranteed at least one power word.

This makes the feature reliable as a styling pass, but the guarantee also means a user cannot ask for “no emphasis.” There is no intensity level that disables power-word marking.

### 3.10 Result

The pipeline returns typed segments, metrics, and duration. It deliberately has no SRT/VTT or export fields. The Tauri layer maps power-word flags to bold, and the editor writes those to caption clips.

## 4. Editor workflow

### 4.1 Model setup first

The product does not silently download a model during transcription. When the user requests captions and no profile is verified, the editor opens a setup dialog. This is good product behavior: the user chooses to install a model, sees progress, and can cancel.

The setup dialog checks device memory and disk space to recommend Quality or Lite. It exposes the only supported model role (transcription) through the probe result. It does not offer an LLM model, which is consistent with the current engine.

### 4.2 Generate and place

The user selects language, a word limit, and an emphasis level, then starts generation. The change in the editor is intentionally transactional: model generation finishes first, then clips, tracks, and selection are applied through ordered editor commands. If the native reducer rejects the batch, the UI reports failure rather than leaving a half-applied timeline.

This is the correct pattern for a timeline with undo/redo and a native engine.

### 4.3 Replacement and preservation

When generating again, only captions marked as generated for the same source name and overlapping the new caption range are removed. Manual captions are preserved. This protects user-authored captions and reduces the risk of deleting unrelated work.

It also exposes a workflow edge: generated captions from a previous run outside the new caption range can remain behind, and the source-name marker is not a unique media identity. Two different media files with the same filename can be treated as the same source for replacement. This is discussed under defects.

### 4.4 Styling and timeline behavior

Generated captions receive the project’s standard font, highlight color, word behavior, and power-word flags. Timings are converted from seconds to milliseconds, mapped through clip trim and speed, and clamped to avoid overlaps. Word-level bold and timing metadata are carried into the caption clip.

The UI includes focused progress, a cancel action, and user-safe error copy. Raw filenames, hashes, and error codes stay in the native layer. The language of the error copy is also much calmer than the underlying status strings.

## 5. Defects and gaps

Severity is based on impact on caption correctness, user trust, or reliability. These are static findings unless explicitly marked as tested.

### F1 — Blocker: no end-to-end accuracy evidence at this revision

Evidence:

- The crate’s real-world evaluation is an `ignored` test in `tests/eval_real_audio.rs`.
- The executed test command used the crate’s default features. The default feature set is empty; `backend-whisper` and `model-download` are enabled only by the desktop shell. Therefore the run below did not compile or execute the Whisper adapter tests.
- No real GGUF model was loaded, no real speech was transcribed, and no WER/CER was measured.

Impact: the test suite proves a great deal about sequencing and invariants, but it does not prove that the Rust conversion preserves reference recognition quality. A footprint of 182 passing tests should not be mistaken for accuracy sign-off.

Required before claiming production readiness: run the ignored evaluation with the verified models and real speech fixtures, record WER/CER and word timing error, and run the real Tauri + FFmpeg path against representative Hindi, English, Hinglish, and Bengali media.

### F2 — High: sentence interpolation discards measured word timing

**Code:** `src/pipeline.rs:192-217`, `src/alignment/evidence.rs:165-179`

Merged chunk text is split into sentences and each sentence receives an equal slice of the chunk’s total duration. This artificial time window is then used as a filter when matching measured Whisper words:

> measured evidence is accepted only if its start and end fit inside the interpolated sentence window.

A fast sentence followed by a long pause can therefore have real measured words rejected or reassigned to the interpolated fallback. The stronger source of truth—Whisper token times—is downstream of an estimate. The alignment code then labels these fallbacks honestly, but accuracy has already been lost and the UI does not show it.

Impact: the NLE can show captions with correct-looking but estimated per-word highlighting, especially in long segments, pauses, and uneven speech. This is the most important correctness flaw in the caption timing design.

Recommended correction: build sentence boundaries from evidence-aware phrases, or match each sentence to the token evidence in chronological order without first constraining it to a uniform time division. At minimum, use the segment window as a last resort and preserve every valid measured token time as the primary candidate.

### F3 — High: language selection suppresses detection checks

**Code:** `src/pipeline.rs:114-122`, `src/pipeline.rs:148-151`, `src/quality_validate.rs:141-148`

The target language is written into the detected language for English, Hindi, and Hinglish. As a result:

- an English selection makes the quality gate see “detected English” even if the ASR/detector found otherwise;
- Hindi is treated the same way;
- Hinglish is unconditionally treated as detected Hinglish;
- Hinglish chunks bypass the score threshold and receive a score of `1.0`.

This turns a user preference into an assertion about the audio. It removes the language-mismatch warning exactly when it would be most useful. The backend supports Bengali, but the auto-caption modal only offers English, Hindi, and Hinglish, so Bengali capture exists only through other calling paths.

Impact: selecting the wrong language, or misclassifying mixed-language audio, produces confident captions and removes a primary quality signal. Hinglish is treated as a special “always accepted” path rather than a measured result.

Recommended correction: keep `detected` as a measurement and `target` as a hint. Never overwrite detection with the target. Add an explicit “auto” mode and expose the selected language to the user. Treat Hinglish output as needing a language/mixed-script check rather than a constant perfect score.

### F4 — High: quality outcomes and alignment warnings are not visible in the product

**Code:** `src/pipeline.rs:224`, `src/quality_validate.rs:164-170`, `apps/desktop/src-tauri/src/commands/captions_dto.rs:70-77`

The quality validator returns warnings, but pipeline processing only uses a rejection boolean. The detailed warnings do not enter `PipelineResult`. The alignment validator is called and its result is discarded. The Tauri DTO returns only aggregate chunk counts and average score; the editor does not surface those aggregates to the user.

The user can therefore receive:

- a caption track from which some chunks were silently dropped;
- word timings that are mostly interpolated;
- a completion screen that looks identical to a fully measured, fully accepted run.

This is the biggest gap between backend honesty and user honesty. The engine knows the quality; the product does not communicate it.

### F5 — High: every request processes the entire source file

**Code:** `apps/desktop/src-tauri/src/commands/captions.rs:251-260`, `apps/editor-ui/src/features/editor/timeline/header.tsx:257-263`

The generate command receives a source path, not a time range. FFmpeg converts the whole file, Whisper transcribes the whole file, and only then does the editor map the result through the selected clip’s trim and display offset.

Impact: a five-second clip cut from a one-hour source still pays for one hour of decoding and transcription. The correct trim/speed placement does not remove the wasted work. For long videos this is both slow and unnecessary CPU/energy use, and the progress bar appears stuck at the early stage for a long time.

Recommended correction: pass the source clip’s in/out range into the command, decode only that range, run the engine with source offsets, and keep the existing placement mapping. Alternatively, implement a resumable per-source transcription cache with explicit invalidation.

### F6 — High: cancellation cannot interrupt an active Whisper inference

**Code:** `src/pipeline.rs:85-97`, `src/inference/whisper.rs:51-65`

The engine checks cancellation before each chunk and between major stages. It does not pass a cancellation callback into Whisper inference, and the transcriber’s pipeline is synchronous. A user who presses “Cancel generation” stops the next chunk but waits for the current inference to finish.

With CPU-only inference and the quality model, one 30-second chunk can take a noticeable fraction of the total job. The cancel button is available, but its effect is delayed.

This is not a data-loss bug; the token guard and temporary cleanup still operate. It is a responsiveness and expectation gap.

### F7 — Medium: the configured per-segment power-word cap is not enforced

**Code:** `src/power/detect.rs:40-45`, `src/power/detect.rs:69-103`, `assets/pipeline-config.json:43-45`

The config defines `max_per_segment` as 1, 2, and 3. The runtime ignores it. It instead computes:

```text
effective_max = (word_count / intensity_divisor).max(1)
```

For a ten-word sentence at Medium, the intensity divisor is two, so the effective maximum is five—not the configured maximum of two. Light can select ten in a 30-word sentence rather than one, and Aggressive can select thirty rather than three.

Impact: “Light / Medium / Aggressive” does not mean the number of emphasized words. The UI promises a certain punch level, while the engine can emphasize a much larger fraction of the sentence than expected. This is especially visible with longer sentence layers.

The existing test suite’s Medium test uses four words and passes by accident; it does not test the values that expose the cap failure.

Recommended correction: apply the configured `max_per_segment` as a hard upper bound, or redefine the intensity contract explicitly and remove the unused setting. Add tests for 10-, 30-, and 100-word segments at all three intensities.

### F8 — Medium: profile choice is not treated as durable user intent

**Code:** `apps/editor-ui/src/features/editor/ai/utils/transcribe.ts:75-92`, `apps/editor-ui/src/features/editor/timeline/header.tsx:232-263`

The setup dialog recommends Quality or Lite and lets the user choose. After setup, generation selects the first installed profile found by the probe. The resolver’s default preference is Quality then Lite. The profile is passed by the caller, so the explicit command path is safe, but the higher-level flow can silently use Quality because both profiles are installed even if the user selected Lite.

Impact: on a lower-memory machine with both models installed, the app can choose the slower/larger model. The user’s tier choice is lost across interactions and sessions because it is component state rather than a persisted setting.

Recommended correction: store the selected profile as an explicit user preference and pass it through every generation entry point. If a preference is not set, prefer the probe’s recommended tier rather than the first installed tier.

### F9 — Medium: generation and download jobs have no machine-wide concurrency policy

The job maps isolate jobs, which is good for cancellation, but there is no semaphore or global “one generation at a time” guard. Different job ids can start additional generations. Each `EngineBundle::installed` creates and loads its own Whisper state.

Impact: two simultaneous long jobs on a memory-constrained machine can load two copies of a large model and compete for CPU. There is no queue, resource rejection, or backpressure. The current UI usually prevents this by state, but the backend does not enforce it.

Recommended correction: make the resource policy explicit. A single caption worker queue is the simplest safe model; reject or queue a second job with a typed “busy” response. The UI can then show a queued state instead of allowing accidental parallel model loads.

### F10 — Medium: regeneration can leave stale captions and can collide by filename

**Code:** `apps/editor-ui/src/features/editor/timeline/header.tsx:350-362`

Replacement is keyed by:

- `generatedCaptionFor.sourceName`, and
- overlap with the min/max range of the new caption output.

The first criterion is not a unique asset identity. Two media files with the same display name can share the marker. The second criterion can leave old generated captions untouched when a new run produces a shorter span than the previous run because of trailing silence, dropped chunks, or different split boundaries. The old captions still look generated by the same source.

Impact: the user can end up with mixed generations. For same-named media, regenerating one can delete captions from another.

Recommended correction: mark generated captions with the asset id/native path and the generation job id. Replace by source-range or full source identity, but preserve track-specific manual edits. A generation should record the full replaced range, not infer it from the first and last caption that happened to survive.

### F11 — Medium: readiness probes re-hash large models synchronously

**Code:** `apps/desktop/src-tauri/src/commands/captions.rs:71-83, 99-136`, `src/models/manager.rs:219-234`

`model_infos` calls `list_installed`, and `list_installed` computes a full SHA-256 for every present model file. `octavius_captions_probe` and `octavius_captions_status` are synchronous Tauri commands. The caption button calls `probeCaptions` before every generation.

For the quality model, this is a full read of a multi-gigabyte file each time the dropdown is opened or the caption action is invoked. The correctness benefit is real, but the cost is paid repeatedly on the UI path.

Impact: a freeze or a visible delay before generation starts is a credible risk, especially with a quality model on a slow disk or while another job is using the disk. This was not measured at runtime in this review.

Recommended correction: verify once at install/import and cache the digest plus file size/mtime; re-check on an explicit “verify models” action or when an integrity error occurs. Do not hash the full model on every UI probe.

### F12 — Low: the UI language set is narrower than the engine contract

The engine supports `bn` through parsing, language detection, storage, and Whisper. The auto-caption modal offers only English, Hindi, and Hinglish. The user cannot select Bengali in this primary flow.

Either expose it or remove it from the product contract until there is a supported UX path. An engine-only language option that users cannot reach creates a misleading impression of coverage.

### F13 — Low: the timing provenance survives, but the user cannot see it

The DTO carries `alignment` and `timingConfidence`; the timeline clip stores them. However, the visible caption UI and success state do not differentiate measured words from interpolated words, and no warning is shown when most timings are estimated.

This undermines the value of the engine’s careful provenance work. Users may assume that word-level highlighting is fully measured. A compact warning such as “Timing was estimated for some words” is enough; it does not require showing raw confidence values.

### F14 — Low: “Words per Sentence” is actually a caption-line limit

The modal labels the setting “Words per Sentence,” but the help text says “Maximum words per caption line.” The backend uses it as a sentence maximum, and the editor also splits layers by this count. The label is misleading for a multiline visual layout.

Rename it to “Words per caption line” or separate sentence length from on-screen line width.

### F15 — Low: the UI still references a remote font

The generated caption style sets a Google Fonts `fonts.gstatic.com` URL and calls `loadFonts`. This is outside the inference path, but it contradicts a strict “everything works offline” promise for first-run/styled-caption rendering if the font is not already bundled or cached.

For the backend this is not a security or privacy problem in the audio path. For the product, the claim should be precise: inference is offline; the chosen font asset may still require network unless bundled. The editor should bundle or fall back to an installed font.

### F16 — Low: an event listener can leak on generation failure

The progress listener is unlistened after the native call resolves, but not in a `finally` path. If generation rejects or throws before that line, the listener remains active. A later job can then produce duplicate or stale progress updates in the old UI state.

Use `try/finally` or an effect-scoped subscription keyed by job id.

## 6. Design observations the tests do not capture

### 6.1 Scoring is mostly a compatibility layer

`semantic_similarity` always returns `1.0`. The dual scorer always computes that semantic component plus keyword retention. `ScoringMode::KeywordOnly` does not actually restrict scoring to keywords.

This is documented in comments and covered by a test that expects the reference behavior. It is not a hidden mistake as much as a preserved source quirk. It does mean the quality score is not a strong independent correctness measure. The stronger real signals are the ASR confidence and timing evidence checks.

### 6.2 Confidence has a compatibility mode

The default configuration enables the reference language-confusion compatibility behavior. That helps parity with the old Python implementation but is not a trustworthy user-facing confidence model. Since the refiner is currently identity and semantic similarity is constant, confidence scores should not be presented to users as accuracy percentages without additional calibration.

### 6.3 The content cache and JSONL logs are not active in the desktop build

The content-cache feature is not wired into the pipeline, and the crate’s optional JSONL logger is not enabled by the desktop shell’s dependency features. The cache hash is only a length/config hash, not a content hash, so it is not safe for real reuse if enabled later.

This is fine as long as those features remain dormant. They should be treated as prototype scaffolding, not as delivered product capabilities.

## Verification

Command run from `rust/engine`:

```text
cargo test -p octavius-captions
```

Result at the reviewed revision:

- **182 passed, 0 failed**
- **1 ignored**: `tests/eval_real_audio.rs::wer_cer_and_word_boundary_error`
- Compilation warning: `observability.rs` has one unused `filename` field.

Test groups included:

- 149 unit tests for audio, alignment, language, power words, scoring, configuration, model resolution, and the pipeline.
- 12 evidence/quality tests.
- 11 pipeline integration tests.
- 10 model-manager tests.
- One ignored real-audio evaluation.

The command used the crate’s default features. The desktop shell enables:

```toml
features = ["backend-whisper", "model-download"]
```

Therefore this run does not establish that the real Whisper adapter compiled or that a pinned GGUF model loaded successfully. It also does not verify FFmpeg conversion, Tauri command execution, event delivery, model download, or any editor rendering path.

## What works well

1. **The architecture is local-first and in-process.** No hidden cloud transcription service is in the path.
2. **Model handling is strict.** Pinned hashes, explicit install, import verification, and no silent downgrade.
3. **Cancellation and temporary-file ownership are designed deliberately.**
4. **The timing provenance contract is honest.** Measured, forced, and interpolated timings are not conflated inside the engine.
5. **The caption timeline adapter is careful.** Separate layer preservation, no-overlap enforcement, pause-based splitting, and trim/speed mapping are all implemented.
6. **The editor preserves manual captions.** Generated captions have a marker, and the primary replacement path does not delete captions lacking it.
7. **The product avoids raw engine internals in user messaging.** Friendly errors and processing stage labels are a deliberate UX layer.

## Recommended order of work

### Before any production-readiness claim

1. Run the real-model evaluation and the real Tauri/FFmpeg path. Record WER/CER, word-boundary error, and timing error on representative audio. Treat the current ignored test as a required release gate, not an optional benchmark.
2. Fix the sentence-window/evidence interaction (F2). This is the main accuracy architecture risk.
3. Keep detected language separate from user target language and remove the Hinglish constant-accept path (F3).
4. Surface a concise quality result to the user: rejected chunks, estimated timings, and a clear retry path (F4/F13).

### Before broad use

5. Add source-range decoding or a safe per-source cache to avoid transcribing the whole source for a trimmed clip (F5).
6. Add a job queue or explicit concurrency limit (F9).
7. Persist the selected model profile and use it consistently (F8).
8. Make cancellation interrupt the active inference chunk, or explicitly state that the current chunk must finish (F6).

### Follow-up quality work

9. Enforce the configured power-word cap and add long-segment tests (F7).
10. Improve replacement identity and stale-caption cleanup (F10).
11. Cache model verification results instead of hashing on every probe (F11).
12. Add the Bengali path or remove it from the exposed capability set (F12).
13. Bundle or fall back to a local font for the caption style (F15).
14. Fix the progress-listener cleanup path (F16).

## Bottom line

This is not a thin wrapper around Whisper. It is a deliberately engineered offline caption subsystem with a real quality gate, model security, timing provenance, and a careful editor adapter. Those are substantial strengths and should be preserved.

The system’s current weakness is not that it lacks sophistication. It is that the accuracy-critical evidence path still has a structural flaw, and the user experience hides the uncertainty that the engine work went to such lengths to represent. Fix those two things first; then prove them with real audio, real models, and the actual desktop path before describing the pipeline as production-ready.
