# Power-Word Detection Cross-Analysis

**Reference project:** `power-word-detection-main` (Python)
**Target implementation:** Octavius Studio native caption subsystem (Rust)
**Analysis type:** static, source-backed cross-analysis
**Scope:** the reference caption/power-word pipeline and the corresponding native caption path
**Non-goals:** modifying a pipeline, changing the reference project, running inference, or judging visual design quality

---

## 1. Bottom line

The native caption crate is no longer a thin translation of the reference project. It has a recognizably equivalent stage order, but it also adds cancellation, token-timestamp capture, evidence-based chunk validation, per-word timing provenance, fail-closed model installation, and preservation of manual captions during regeneration. Those are meaningful improvements over the reference behavior.

However, the native implementation is **not yet functionally equivalent** to the reference project:

1. **Both implementations violate the advertised power-word cap.** In medium intensity, a 10-word segment can receive 5 power words even though the configured maximum is 2. The control is an effective density rule, not an enforced maximum.
2. The native implementation has **no LLM refinement** (its production refiner is identity), **no semantic embedding provider**, and no true translation step. These are defensible local-first choices, but they remove reference capabilities rather than reproduce them.
3. Native `ScoringMode::KeywordOnly` still awards a constant 0.6 semantic contribution because the semantic function always returns 1.0. The mode name and the arithmetic disagree.
4. Neither implementation supports selecting a source time range for caption generation; both process the supplied media file as a whole.
5. The reference preview is simulated rather than media-synchronized, and its word-level export does not match the frontend’s grouped-line presentation.

**Assessment:** the native path is a credible offline caption core with stronger robustness and provenance than the reference. It should be described as **partial functional parity with intentional local-only reductions**, not as a complete port. The shared cap defect should be corrected before using intensity as a product-level guarantee.

---

## 2. Method and evidence basis

This analysis is based on direct inspection of:

- the reference archive `power-word-detection-main.zip`, extracted for review from `power-word-detection-main/`;
- the native caption engine under `rust/engine/crates/octavius-captions/`;
- the native Tauri caption command in `apps/desktop/src-tauri/src/commands/captions.rs`;
- the native caption-generation UI and regeneration path in `apps/editor-ui/`;
- the existing native audit at [captioning-clipping-audit/README.md](../captioning-clipping-audit/README.md).

Reference evidence citations use archive-member paths. Native citations use repository paths. Line references identify the inspected source snapshot.

**Not verified in this analysis:** no Python pipeline, Rust pipeline, Tauri command, or live editor flow was executed. No transcription model was run. No output file was compared with ground-truth timestamps. No latency, quality, or sync accuracy was measured. All runtime-behavior conclusions below are inferred from source.

Labels used in this document:

- **Verified reference** — observed directly in the Python source.
- **Verified native** — observed directly in the Rust or Tauri source.
- **Preserved** — native source intentionally reproduces the reference behavior.
- **Intentionally changed** — the native behavior differs by design.
- **Lost capability** — the reference capability has no corresponding native implementation.
- **Defect** — behavior contradicts or cannot support its own contract.
- **Unverified** — plausible but not demonstrated here.

---

## 3. What the reference project actually does

Despite its name, the reference project is a complete captioning service, not only a power-word detector. Its effective flow is:

1. Extract audio with FFmpeg.
2. Estimate audio quality and adaptive thresholds.
3. Split audio into overlapping chunks with fades.
4. Transcribe each chunk through Groq Whisper.
5. Detect language with Unicode-script heuristics.
6. Remove fillers.
7. Refine grammar and spelling with Groq Llama; optionally request Hinglish transliteration.
8. Apply hallucination and quality scoring.
9. Merge chunks in index order and remove overlapping words.
10. Split merged text into sentences and distribute the parent chunk’s time evenly.
11. Force-align words with WhisperX/wav2vec2.
12. Clamp drift and validate alignment.
13. Detect power words with an LLM and a heuristic fallback.
14. Emit word-level SRT and VTT.
15. Group words into lines in a separate preview UI.

This is a cloud-assisted, two-pass, full-file pipeline. The frontend does not play the source media during preview: `VerticalPreviewPage.tsx` advances a store clock with `requestAnimationFrame`, and the preview frame is a rendered caption composition.

---

## 4. Stage-by-stage parity

| Stage | Reference behavior | Native behavior | Status | Assessment |
|---|---|---|---|---|
| Audio ingress | FFmpeg extraction to MP3/WAV | Tauri converts source to 16 kHz mono PCM WAV before calling the crate | Preserved with platform adaptation | Native converts explicitly and fails if FFmpeg is unavailable. |
| Source range | No range parameter in the job/pipeline API | Tauri command takes a whole `source_path`; no range parameter | Preserved limitation | Neither can caption only the active timeline range. |
| Quality analysis | SNR, onset speech rate, adaptive thresholds | Quality estimation plus chunk-level validation | Preserved and improved | Native has evidence-based accept/reject logic that the reference lacked. |
| Chunking | 30 s / 2 s normal; 15 s / 3 s strict; 50 ms fades | Same overlap-chunk design and strict-mode switching | Preserved | Native also exposes measured quality warnings. |
| Transcription | Groq `whisper-large-v3`, text response; no timestamps | Installed whisper.cpp model; token timestamps requested when available | Intentionally changed | Native removes cloud dependency and gains acoustic evidence. |
| Token/word evidence | None from ASR; timing comes from later forced alignment | Reconstructs words from whisper tokens and labels measured vs interpolated timing | Intentionally changed | Strong provenance improvement. |
| Language detection | Unicode-block detector; Romanized Hindi is treated as English | Equivalent detector, with target language overriding the detected label for En/Hi/Hinglish | Preserved plus behavioral change | The native override can hide real detection mismatches. |
| Filler removal | Regex list includes `tum` and `ha` | Native rules preserve those reference entries | Preserved | Same false-positive risk for genuine Hindi/Hinglish words. |
| Refinement | Groq Llama grammar/spelling; Hinglish transliteration only special case | Injected `TextRefiner`; installed production engine uses identity | Lost capability | Native does no grammar correction or Hinglish transliteration. |
| Target language | Target reaches LLM; only `hinglish` receives a special transliteration prompt | Target selects whisper language and affects pipeline branches; no translation provider | Lost capability | En/Hi selection is not a translation implementation in either project, but native has no fallback LLM at all. |
| Hallucination guard | Word-count check; n-gram function exists but is not called | Word-count check plus separate n-gram warning in quality validation | Preserved and improved | Native actually uses the n-gram check as a warning. |
| Semantic/keyword scoring | Embedding model if loaded, otherwise semantic similarity returns 1.0 | Embedding mode has no provider; semantic similarity always returns 1.0; keyword Jaccard remains | Preserved fallback, native contract defect | Native labels the production mode keyword-only but still includes the constant semantic weight. |
| Confidence | `hi`/`bn`/`en` compared with long detector names, so always Hinglish 0.72 | Same bug available behind compatibility; fix flag changes thresholds | Preserved default, optional fix | The native fix exists but default `PipelineConfig::default()` disables it. |
| Merge | Index order; deduplicate up to 10 overlapping words; keep chunk time window | Same behavior | Preserved | Deduplication does not repair the retained timing window in either implementation. |
| Sentence split | Punctuation and length limits; parent time distributed uniformly | Equivalent split and uniform sentence-time distribution | Preserved | Timing is interpolated before alignment, so sentence windows are not acoustic evidence. |
| Alignment | WhisperX forced alignment; one full-audio call; error aborts the job | Token-evidence matching when available; deterministic fallback when not | Intentionally changed | Native offers honest timing labels, but may fall back rather than fail. |
| Drift clamp | Consecutive-word gap correction | Same clamp | Preserved | This is still a post-processing correction, not evidence of true boundaries. |
| Alignment validation | Averages word scores; failure logs a warning only | Same warning-only policy | Preserved | Workers can ship captions after validation failure. |
| Power-word detection | LLM picks, heuristic fallback, final guarantee | Offline length/priority heuristics, final guarantee | Intentionally changed | Deterministic and testable, but loses context-sensitive semantic judgment. |
| Power-word cap | `max_per_segment` advertised as 1/2/3 | Same effective-maximum math; native does not consult `max_per_segment` in the detector | Preserved defect | Medium intensity can select 5 of 10 words. |
| Subtitle export | Word-level SRT/VTT with bold power words | Typed caption layers; no SRT/VTT emitted by the crate | Intentionally changed | Export capability is absent from this path, not silently preserved. |
| UI preview | Simulated timer-driven preview, no media element | Editor timeline overlays caption clips but context depends on the active media workflow | Verified difference | The reference cannot validate real audio sync in preview. |
| Job control | Background thread, no cancellation endpoint | Per-job cancellation token, child-process termination, explicit cancel command | Intentionally changed | Significant operational improvement. |
| Regeneration | Not applicable to this UI model | Deletes only overlapping auto-generated captions for the same source; manual captions are preserved | Native improvement | The prior audit’s destructive-regeneration concern is no longer valid. |
| Model handling | Requires a Groq key; cloud call at run time | Requires verified installed local model; fails closed | Intentionally changed | Local-first reproducibility improves, but users must install models. |

---

## 5. The power-word cap defect

This is the clearest shared correctness problem.

### 5.1 Advertised behavior

Both projects define three intensity levels:

| Intensity | Configured `max_per_segment` |
|---|---:|
| Light | 1 |
| Medium | 2 |
| Aggressive | 3 |

The reference defines these values in `caption_engine/config.py`, and the native crate mirrors them in its typed config. The native intensity enum also exposes `max_per_segment()`.

### 5.2 Implemented behavior

Both implementations instead compute an *effective maximum*:

```text
if word_count >= SHORT_SEGMENT_THRESHOLD:
    effective_max = max(1, word_count / divisor)
else:
    effective_max = 1
```

For medium intensity the divisor is 2. A 10-word sentence is at or above the threshold of 4, so both implementations allow **5** power words. That exceeds the configured maximum of 2. Native `detect_power_words` never reads `max_per_segment`; it computes and uses the proportional value for both initial selection and the final guarantee.

Consequences:

- The labels “Light”, “Medium”, and “Aggressive” currently behave as **power-word density** settings, not as hard caps.
- A long segment can receive more highlighted words than a short segment at the same intensity.
- The guarantee of at least one power word is unconditional; that is intended by both implementations, but it compounds the cap problem for an entirely filler-like segment.
- Existing tests do not catch this because they exercise short segments where the proportional value happens to stay at or below the configured cap.

### 5.3 Reference tests miss the case

The reference test called `test_medium_max_2` uses a short segment. The native test set similarly preserves short-segment expectations. Neither suite contains a 10-word medium-intensity assertion, nor an invariant check such as:

```text
power_count <= intensity.max_per_segment
```

### 5.4 Required correction

The fix should not be inferred from the divisor alone. First define the intended product rule:

- **Hard cap:** select at most `max_per_segment` words, then guarantee at least one only when the segment has at least one word.
- **Density target:** rename the control and configuration to make clear that it is a target or ratio rather than a maximum.

If the advertised contract remains “max per segment”, the detector must enforce the absolute cap and tests should assert the invariant across light/medium/aggressive intensity and segment lengths from 1 to at least 30 words.

---

## 6. Reference findings that the README overstates or hides

The reference README is useful as a description of intent, but it is stale in several material places.

| README claim | Actual source evidence | Assessment |
|---|---|---|
| The frontend uses CDN React with “no Node.js” requirement | The actual frontend is a Next.js application with package scripts and source imports | Stale setup documentation |
| Repeated n-gram hallucination checks are active | `check_hallucination` calls only the word-count check; `repeat_ngram_check` is not called there | Overstated protection |
| Hinglish uses the Hindi alignment model | Alignment chooses the Hindi model only for target `hi` or `bn`; Hinglish uses the English model | README contradicts runtime selection |
| Semantic scoring is meaningful when the model is available | Semantic similarity returns 1.0 whenever embeddings are unavailable, and no provider validation is shown | Weak scoring contract |
| Target selection handles language output | Only `hinglish` receives a transliteration prompt; `en`/`hi` do not receive a translation instruction | Not a true translation feature |
| Hinglish is a caption language | Detection is Unicode-script based; Romanized Hinglish is judged as English | Language model mismatch |

Additional reference defects found in source:

- **Language/confidence mismatch:** the detector returns long names while the confidence function compares short codes, so every language receives the Hinglish threshold of 0.72.
- **Filler false positives:** `tum` and `ha` are stripped globally as fillers even when they are genuine words.
- **Uniform timing:** a chunk’s time is divided evenly across sentences before forced alignment, so chunks with pauses or unequal sentence lengths begin from inaccurate windows.
- **Overlap retention:** deduplication removes text overlap from the merge but retains the original chunk window, so timing can include words that are no longer in the text.
- **Word-level export versus grouped preview:** SRT/VTT emits one word per cue while the preview groups words into lines; successful preview alignment does not guarantee an equivalent exported subtitle file.
- **Simulated preview:** there is no audio or video element in the reference preview path, so preview timing cannot verify actual media synchronization.
- **Whole-job failure:** an alignment failure is re-raised and aborts the job rather than producing a degraded result.
- **No cancellation:** the backend starts a background thread and has no visible cancellation route.
- **Full-file only:** no source-range parameter is present in the job API or pipeline.

---

## 7. Native implementation: material improvements

These are verified improvements relative to the reference and should not be lost in a parity effort.

1. **Cancellation is real.** The Tauri command stores a cancellation token per job, checks it in the pipeline, and terminates the FFmpeg conversion child under a bounded wait.
2. **Time provenance is explicit.** Word timings carry an alignment method and optional timing confidence. The engine distinguishes measured transcript tokens from interpolation.
3. **Chunk validation can reject content.** The native validator checks empty text, repetition, ASR confidence, timing integrity, language mismatch, hallucination, and chunk-boundary duplication.
4. **Model use fails closed.** Missing or unverified models do not silently fall back to an inaccurate engine.
5. **Manual captions survive regeneration.** Regeneration removes only overlapping automatic captions tied to the same source, leaving manual edits intact.
6. **UI operation records status and progress.** The Tauri command emits incremental progress and a stable job identifier.
7. **N-gram repetition is actually checked**, albeit as a warning rather than the sole guard.
8. **Confidence behavior can be fixed without rewriting the port**, through the existing option and tests.

---

## 8. Native implementation: current defects and risks

### 8.1 Defect — scoring mode does not control scoring

The Tauri command passes `ScoringMode::KeywordOnly`, but the dual scorer computes:

```text
semantic * 0.6 + keyword * 0.4
```

and the semantic function returns 1.0 in all cases. The test named `t061_dual_keyword_only_expected` explicitly expects that constant semantic contribution. As a result:

- the caller cannot actually request keyword-only behavior;
- the score has a fixed 0.6 component independent of text;
- changing the mode has no effect;
- confidence gates may accept a refined text based on a score that is mostly a constant.

This is a contract defect even if it accidentally reproduces the reference’s unavailable-model fallback. The implementation should either implement mode-dependent scoring or rename the mode and remove the misleading weight. Tests should assert each mode separately.

### 8.2 Defect — source-range captioning is absent

The Tauri generation command accepts `source_path` but no start/end or range selector. The captured pipeline also has no source-range field. Captioning therefore processes the entire selected file. This is consistent with the reference limitation, but it is a gap for the native editor’s trimming workflow and should not be implied by trim-aware UI copy.

### 8.3 Risk — target language overwrites detection

During chunk processing, native code sets the detected language to the requested target for `hi`, `en`, and `hinglish`, while leaving it from detection for `bn`. This can repurpose a detector result as an output instruction. The downstream chunk-language warning then cannot detect a mismatch for those targets. If the product needs both “what language is spoken” and “what language should be emitted”, those should be separate fields.

### 8.4 Capability gap — no grammar/translation refinement

The production engine bundle installs an identity refiner. The architecture supports injection, but the shipped path does not use any local or remote refinement model. This preserves native reliability but loses:

- grammar correction for transcription mistakes;
- spelling normalization;
- Hinglish transliteration;
- true target-language conversion.

This should be classified as an intentional first-release limitation, not a hidden implementation.

### 8.5 Capability gap — semantic scoring is absent

The native scorer has no embedding provider. `Embedding` and `KeywordOnly` are declared as distinct modes, but semantic similarity is hard-coded to 1.0. Keyword Jaccard remains active. If the product claims semantic correction quality, that claim needs a real provider and a failure policy.

### 8.6 Warning-only validation

Alignment validation logs a warning and allows the pipeline to finish. Chunk validation can reject text earlier, but the final alignment quality gate does not fail the run. This may be an acceptable degraded-output policy, but it should be reflected in status and UI confidence rather than treated as a passed alignment.

### 8.7 Deterministic selection is weaker than the reference

The native power detector uses word length and optional priority categories. It has no context model. It can pick a long but semantically weak word, and its “priority ranking” path is opt-in and disabled by default. This is intentional offline behavior, but it reduces the quality ceiling relative to the reference’s LLM selection when that service is available.

### 8.8 Known inherited defects

- `tum`/`ha` filler false positives remain.
- Temporal overlap is removed from text without a corresponding timing correction.
- The effective-maximum bug remains.
- Pre-alignment sentence times are distributed uniformly.

---

## 9. User-facing workflow comparison

| Workflow aspect | Reference | Native | Implication |
|---|---|---|---|
| Input | Upload a media file to the web service | Select media in the editor and generate captions | Native fits an editor; reference fits a standalone service. |
| Model requirement | Groq key plus local alignment/embedding models | Installed local whisper/profile, explicit model setup | Native is more reproducible and private; setup is heavier. |
| Job feedback | Progress callbacks over a background job | Progress events + typed result | Comparable, native has cancellation. |
| Regeneration | Job starts a new file-level result | Regenerates overlapping automatic layers and preserves manual edits | Native is substantially safer. |
| Preview | Synthetic timer preview only | Editor playback context with caption layer timing | Native is closer to a real editing workflow, but runtime synchronization was not executed here. |
| Export | SRT/VTT word-level files | Caption layers in the editor; no SRT/VTT in this path | Product-level export requirement is still open. |
| Range editing | Whole upload only | Whole selected file only | Neither supports partial-file captioning through the inspected interfaces. |
| Failure behavior | Alignment failure aborts the job | Several failures abort; alignment validation warns; deterministic fallback may produce interpolated timing | Native degrades more gracefully, but the resulting provenance must be surfaced. |

---

## 10. Test coverage assessment

The repository’s existing tests are useful but do not prove the claims that matter most.

Observed coverage:

- **Reference:** heuristic selection, filler handling, intensity constants, and at least one short medium-intensity max test.
- **Native:** config defaults, confidence compatibility/fix tests, guessing/alignment tests, merging, caption-layer mapping, quality validation, and intensity enum tests.

Missing coverage that matters:

1. A 10-word medium segment must not select more than 2 power words.
2. The same invariant at light and aggressive intensity.
3. A selected set must never exceed the configured absolute maximum.
4. `ScoringMode::KeywordOnly` must produce a score independent of semantic similarity.
5. A mismatched target language must be detected separately from the requested output language.
6. Alignment validation failure must be exposed in the job result or downgrade its status.
7. A full pipeline test with a small media fixture (or deterministic injected transcriber/aligner) should assert word count, monotonic times, power count, and caption-layer mapping.
8. An integration check should verify that regenerating captions preserves manual captions and removes only overlapping automatic ones.

No tests were run for this report, so the coverage assessment is static.

---

## 11. Recommended port decisions

### Priority 0 — correctness

1. **Enforce the absolute power-word cap** or rename the setting. This must be tested at both short and long segment lengths.
2. **Make scoring modes truthful.** Either implement a keyword-only formula or make the semantic provider mandatory for embedding mode.
3. **Expose alignment provenance to the job result and UI.** A warning-only success should not appear equivalent to verified acoustic alignment.

### Priority 1 — user-visible parity

4. **Add source-range support** from the timeline selection through the Tauri command into the pipeline, with timestamps translated back by the range offset.
5. **Separate detected language from requested output language.**
6. **Define a local refinement strategy** for grammar, spelling, and Hinglish transliteration, or explicitly mark the native path as transcription-only. Do not silently promise reference-level text cleanup.
7. **Define semantic scoring ownership.** Either add a local embedding model/provider or remove semantic weight from the offline mode.

### Priority 2 — quality and hardening

8. **Fix filler-word handling** for Hindi/Hinglish lexical words; use a context-aware list or narrow the patterns.
9. **Correct timing after overlap removal** instead of retaining an unchanged parent window.
10. **Add an end-to-end fixture test** covering transcription through export or caption-layer output.
11. **Revisit speaker diarization and multi-speaker labels** separately; neither implementation provides them in the inspected path.

---

## 12. Acceptance criteria for a future “parity complete” claim

A future implementation should be able to demonstrate all of the following:

- [ ] A configured maximum is a real maximum for every segment length and intensity.
- [ ] The power detector has an explicit, tested policy for filler-only segments.
- [ ] Keyword-only and semantic scoring modes produce demonstrably different arithmetic.
- [ ] Detected source language and requested output language are independently observable.
- [ ] The output records whether word timing was measured, interpolated, or clamped.
- [ ] A source-range request generates captions only for that range.
- [ ] Manual captions survive regeneration; only matching automatic captions are removed.
- [ ] SRT/VTT export, if it remains a requirement, is produced by the native pipeline or documented as intentionally absent.
- [ ] A real pipeline fixture passes with at least one high-confidence and one low-quality path.
- [ ] The UI surfaces degraded alignment or rejected chunks rather than presenting them as fully verified.

---

## 13. Evidence map

### Reference project

- Pipeline orchestration and alignment failure behavior: `power-word-detection-main/caption_engine/main.py` around lines 30–201.
- Intensity maxima and threshold constants: `power-word-detection-main/caption_engine/config.py` lines 22–109.
- Effective maximum computation and final guarantee: `power-word-detection-main/caption_engine/power_detector.py` lines 140–311.
- Filler list including `tum` and `ha`: `power-word-detection-main/caption_engine/preprocessor.py` lines 1–14.
- Confidence language comparison and missing-delta access: `power-word-detection-main/caption_engine/confidence.py` lines 7–28.
- Groq transcription and LLM usage: `power-word-detection-main/caption_engine/transcriber.py`, `caption_engine/llm_judge.py`.
- Word-level rendering: `power-word-detection-main/caption_engine/renderer.py` lines 18–80.
- Background thread and job routes: `power-word-detection-main/backend/api/jobs.py` lines 24–180.
- Simulated preview clock: `power-word-detection-main/frontend/src/components/VerticalPreviewPage.tsx` lines 63–74.
- Grouped-line preview and forced power promotion: `power-word-detection-main/frontend/src/lib/utils.ts` lines 26–100.
- Reference claims checked against source: `power-word-detection-main/README.md` lines 11–155.
- Existing unit tests: `power-word-detection-main/tests/test_power_detector.py`.

### Native implementation

- Pipeline stages and evidence path: `rust/engine/crates/octavius-captions/src/pipeline.rs`.
- Power selection and effective-maximum logic: `rust/engine/crates/octavius-captions/src/power/detect.rs` lines 15–105.
- Config defaults and intensity limits: `rust/engine/crates/octavius-captions/src/config.rs`.
- Confidence compatibility/fix behavior: `rust/engine/crates/octavius-captions/src/scoring/confidence.rs`.
- Dual scoring and its keyword-only test: `rust/engine/crates/octavius-captions/src/scoring/dual.rs`.
- Chunk quality validation: `rust/engine/crates/octavius-captions/src/quality_validate.rs`.
- Token-to-word evidence and interpolation: `rust/engine/crates/octavius-captions/src/alignment/evidence.rs`.
- Caption-layer mapping and no-SRT test: `rust/engine/crates/octavius-captions/src/caption_layer.rs`.
- Tauri command, whole-file conversion, cancellation, and job flow: `apps/desktop/src-tauri/src/commands/captions.rs`.
- Caption UI controls and generation path: `apps/editor-ui/src/features/editor/timeline/auto-caption-modal.tsx`.
- Regeneration and caption-layer insertion: `apps/editor-ui/src/features/editor/timeline/header.tsx`.

---

## 14. Final verdict

- **Reference implementation:** functionally broad and cloud-assisted, but its documentation overstates several safety and language features, its preview is synthetic, and its cap guarantees are not enforced.
- **Native implementation:** materially stronger in evidence, cancellation, validation, model handling, and regeneration safety; materially weaker in semantic selection, refinement, translation, and export. It still carries the shared cap defect.
- **Port status:** partial, architecture-equivalent parity with intentional local-first reductions. The next correctness gate is not another broad comparison; it is a small set of invariant tests around selection caps, scoring modes, language metadata, and alignment provenance.
