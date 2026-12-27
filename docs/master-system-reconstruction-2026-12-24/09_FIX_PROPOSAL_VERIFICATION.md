# Verification of the proposed fixes against the current source (2026-12-24)

> **Update 2026-12-26:** This is the original 2026-12-24 audit record and is preserved unchanged for history. For the current system state see `10_UPDATE_2026-12-26.md` in this folder (diagram, registers and data files there carry `update2026-12-26` blocks).

Read-only review of the reviewer's 8 code contracts and the older PERF-001..010 findings against the
checkout. No application source was modified.

## 0. Repository state note

- At the start of this session: branch `production-readiness`, HEAD `580b2983`, 21 modified tracked files.
- During the session another process committed those 21 files as four commits ending at
  **`fad4551e5`** ("test(desktop): cover forced preview matte refresh and cache accounting"); the tree is
  now clean apart from untracked docs.
- All line numbers below are from the current tree (= `fad4551e5`). `08_VERIFICATION_REPORT.md` cites
  `580b2983`; for the files it discusses the working-tree content was the same as `fad4551e5`.

Legend: **MATCH** = snippet/claim matches code; **API-MISMATCH** = direction right, identifiers do not
exist; **CONFIRMED** / **FALSE** / **PARTIAL** for the underlying claim.

---

## 1. MatteCache lock ordering (VF-01)

### Underlying claim — CONFIRMED

- `DirectoryMatteProvider::read_frame` holds the shared mutex across `put`: `provider_dir.rs:211-215`
  (`self.cache.lock()...put(set_id, layout.cache_key.clone(), Arc::clone(&arc))`, temporary guard lives
  to end of statement). `get_matte` calls `read_frame` (`provider_dir.rs:234-245`).
- `MatteCache::put` calls `request_memory_admission` (`cache.rs:214-225`); over the hard ceiling
  `request_memory_admission` runs `enforce_pressure_policy(true)` (`resource_pressure.rs:771-792`) which
  invokes every registered callback (`:720-746`); the shell registers `"matte_cache"` which locks the same
  `Arc<std::sync::Mutex<MatteCache>>` (`state/core.rs:521-535`), and the preview provider is given that
  shared Arc (`commands/mattes.rs:302-305`, `:317-327`).
- `MatteCache` already has byte budget, tier scaling, LRU, unique-allocation accounting, admission and
  `reclaim_for_tier` (`cache.rs:12-14,114-141,278-319`; tests `cache.rs:437-625`,
  `provider_dir_tests.rs:146-206`). The reviewer's "do not rebuild those" is correct.
- `put` is the only production caller of admission under this lock (the other `MatteCache::put` hits are
  tests: `commands/mask_intel.rs:448-451,603-604`, `tests/preview_matte_tests.rs:400`, `cache.rs` tests).

### Reference snippet vs actual API — API-MISMATCH (structure usable, names do not compile)

| Snippet | Actual |
|---|---|
| `frame.retained_bytes()` | `MatteFrame` has no such method (`matte.rs:48-135`); the cache uses `frame.data.capacity()` (`cache.rs:156,170,191,207`) |
| `AdmissionClass::NonEssential` | `AdmissionPriority::{Essential, NonEssential}` (`resource_pressure.rs:749-752`) |
| `ensure_admission_allowed(decision)?` | no such fn; check `matches!(outcome, AdmissionOutcome::RejectedHardCeiling { .. })` (`:754-765,771-824`) |
| `Result<(), CacheError>` | `MatteCache::put(&mut self, mask_id: &str, key: impl Into<String>, frame: Arc<MatteFrame>) -> bool` (`cache.rs:182`) |
| `cache.put_after_admission(...)` | does not exist; `put` (`:182-244`) must be split or its admission moved |
| `insert_shared(cache: &Arc<Mutex<MatteCache>>, ...)` | no such free function; provider holds the `Arc` (`provider_dir.rs:75`) |

**Design nuance the snippet misses:** `put` computes `growth_delta = incoming_unique_bytes - replaced_unique_bytes`
where `replaced_unique_bytes` depends on the entry currently stored at `(mask_id, pts)` and
`incoming_unique_bytes` is `0` when the same `Arc` is already retained (`cache.rs:187-213`). If admission
is computed before taking the lock, two things must still be handled under the lock:
1. the Arc-already-retained case (zero growth → no admission needed);
2. the replaced-bytes deduction can race another producer between the pre-check and the insert — either
   re-check the delta after acquiring the lock and admit again, or admit the conservative
   `frame.data.capacity()` and rely on the hard ceiling as soft guidance.

The reviewer's invariant is right: **admission/reclamation must happen outside the cache mutex**; keep
tier-budget rejection and `evict_lru_to` inside the lock.

### Test feasibility

`provider_dir_tests.rs:146-206` exercises shared-cache accounting/reclaim with `MatteCache::with_budget(16)`,
but **no reclaimer is registered for that cache instance** (the only registration is the shell's
`state/core.rs:523`), so that test cannot hit the deadlock. The regression test has to live where an
`AppState` (or a reclaimer that locks the same mutex) exists, e.g. `apps/desktop/src-tauri/src/tests/`,
using `set_memory_ceilings` / `set_subsystem_bytes` (already used by existing tests at
`resource_pressure.rs:1083,1118`, `renderer/src/types.rs:846`), then `sync_preview_matte` provider
`get_matte` on an over-ceiling path.

**Verdict: proceed; adjust API names and the admission/peek/recheck semantics.**

---

## 2. Muxer bounded finalization (VF-22)

### Underlying claim — CONFIRMED

- `StreamHandle::finish(mut self) -> Result<PathBuf>`: `self.drop_stdin(); let mut child = self.child.take()?; child.wait()` — no timeout (`muxer/src/lib.rs:927-952`).
- `SequenceStreamHandle::finish(mut self) -> Result<usize>`: same `child.wait()` (`:1170-1196`).
- 300 s bound exists only in legacy `run_streaming_stdin_mux` (`:138,704`), which also has an inline
  try_wait loop (`:206-237`).
- Pipeline calls `handle.finish()` / `seq.finish()` with no cancel argument (`runtime/src/pipeline.rs:1002-1009`)
  although `cancel: &CancellationToken` is in scope (`:189-192`).
- Watchdog fails after 15 min silence and cancels the token (`commands/export_watchdog.rs:29-31,93-120`);
  worker loop is one thread (`commands/export.rs:1126-1138`); loop continues after `Err`, but a blocked
  `wait()` never returns and no `catch_unwind` protects the loop from panics.

### Reference snippet vs actual API — API-MISMATCH

| Snippet | Actual |
|---|---|
| `self.cancel_token.is_cancelled()` | `StreamHandle` has no cancel token; fields are `child: Option<Child>`, `stdin: Option<ChildStdin>`, `stderr_drain: Option<JoinHandle<Vec<u8>>>`, `tmp_path`, `final_path`, `audio_file`, `frame_bytes` (`muxer/src/lib.rs:892-900`) |
| `self.finish_timeout` | no field; no constant in muxer except `STREAM_MUX_TIMEOUT` (legacy only) |
| `MuxerError`, `build_ffmpeg_error`, `join_stderr_drain` | muxer returns `anyhow::Result`; helpers do not exist |
| `fn finish(&mut self) -> Result<(), MuxerError>` | `finish(mut self)` consumes self, returns `PathBuf` / `usize`; `StreamHandle::Drop` (`:979-996`) is the cleanup path (`child.kill(); child.wait();`; joins drain; removes tmp + audio wav) |
| `self.child` | `Option<Child>` — `finish` currently `take()`s it |

**Feasible shape:** add a private `wait_child_finish(child: &mut Child, deadline: Duration, cancelled: impl Fn() -> bool) -> anyhow::Result<ExitStatus>`
in `muxer/src/lib.rs` (or a shared crate); change both `finish` signatures to accept a cancel predicate /
`&tokio_util::sync::CancellationToken` (`ner-muxer` already depends on `tokio-util`, `muxer/Cargo.toml`);
change `pipeline.rs:1002-1009` to pass `cancel`; keep the stderr drain handle and join it after the wait (both
on success and failure paths); on cancel/timeout kill + wait + join drain, remove temp/sequence files and return
an error that the pipeline maps to `ExportError::Mux(...)`; keep the `.stream.tmp` -> final rename in the
stream `finish`; do not let one job's error break the worker loop.

**Shared-helper note:** no shared bounded-wait helper exists today.
- `commands/media.rs:89-134 wait_child_bounded` — `pub(crate)` to the shell crate (and does job-object
  assignment + stderr drain thread).
- `ner-decoder/src/ffmpeg.rs:104 run_ffmpeg_bounded` — `pub(crate)`.
- `muxer` legacy inline loop `:206-237`; `commands/export_watchdog` has its own loop.
"One shared helper" requires putting it in a crate visible to `ner-muxer` and `ner-decoder` (e.g. `ner-protocol`
or a small utility crate) or accepting duplication.

**Verdict: proceed; signatures must change along the chain pipeline → finish.**

---

## 3. OAMR accounting (VF-02 / VF-06 / VF-17)

### Claims — CONFIRMED

- Admission is advisory by design (test `resource_pressure.rs:969-980`); `Essential` never rejected
  (`:812-814`). Do **not** change the Essential policy. Callers using Essential: `audio_session.rs:2077,2114`,
  `readback_ring.rs:327`, `preview_pipeline/ring.rs:449`.
- Unaccounted retained memory exists: reader `queue_bytes` (local counter only, `preview_render/reader.rs:60,444-479`);
  FrameStream inflight (`frame_stream.rs:75-89,387-424` — private soft/hard/forgiven counters);
  the tap copy (`preview_pipeline/tap.rs:67-110`, a copied `Vec<u8>` + spare buffer, not counted);
  delivery-held frame after `take_latest` moves the `RenderedFrame` out of the slot and ring accounting
  drops it (`ring.rs:576-597`), while the frame is still alive in the delivery worker; `ShaderCache`
  (`gpu/src/shader_cache.rs`), `FastPathCache` (single slot, `preview_pipeline/render.rs:263-275` — no
  memory lifecycle needed).

### `AccountedQueue` snippet vs actual API — API-MISMATCH

- No `QueueError`, `AccountedQueue`, or `max_bytes`; reader has `VecDeque<QueuedFrame>` + `queue_bytes`
  with several manual `queue_bytes = 0` sites (`reader.rs:150,190,224,289,505`) — any accounting wrapper
  must cover all of them (or replace them with a helper).
- `SubsystemMemory` is a fixed 10-variant enum (`resource_pressure.rs:41-52`); `RECLAIMER_POLICY` is a
  fixed-size array `[_; 10]` and `reclaimer_policy` is exhaustive (`:67-128`); the unit test asserts
  `RECLAIMER_POLICY.len() == 10` and every variant has a registered tag or exemption reason >= 40 chars
  (`:937-967`); `subsystem_slot` is exhaustive (`:616-628`); `AggregateMemorySnapshot` has 10 named fields
  + `total_bytes` (`:421-434`); `aggregate_memory_snapshot` sums them (`:655-689`). Adding a variant
  means updating all of these, the policy table, and that test.
- `SubsystemAccounting::new(SubsystemMemory)` is `pub const fn`, `.set(u64)` is `pub`, and `Drop` resets
  to 0 (`:388-419`) — usable as the snippet suggests.
- Alternative without new variants is not available (no generic slot API), so new `SubsystemMemory`
  variants (e.g. `ReaderQueue`, `FrameStreamInflight`) with `ReclaimerPolicy::Exempt(reason)` or
  `Registered` are the realistic route.

### Double-counting check (reviewer's caution)

- Reader → ring: the buffer is **moved** via `std::mem::take(&mut item.rgba)` (`reader.rs:310`), so counting
  the reader queue and the ring at different times does not double count; the charge must move/release in step.
- Ring → FrameStream: `FrameStream::send_rgba_inner` allocates a **new** `Vec` (`message.try_reserve_exact`,
  `frame_stream.rs:525-556`) and counts `HEADER_LEN + pixels.len()` (`:519`). It is a distinct allocation;
  counting both is correct. On allocation failure it retracts the charge (`:527`).
- Tap: `LastFrameTap::tap_with_context` copies into a new/pooled `Vec` (`tap.rs:67-110`) — a third distinct
  allocation, currently unaccounted.
- `RenderedFrame.texture` is `Option<Arc<wgpu::Texture>>`; `frame_retained_bytes` counts every texture as
  `w*h*4` (`ring.rs:253-260`) regardless of format (`Rgba16Float` is 8 bytes/px) — under-count for quality
  profile.
- FrameStream detach deliberately converts outstanding bytes to `forgiven_bytes` rather than releasing
  (`frame_stream.rs:272-284`) because dead-context payloads may still sit in the Tauri queue. Adding a
  "release on shutdown" as the reviewer lists would **under-count** the Tauri-retained payloads unless
  the channel itself drops them; duplicate acks already find nothing (`note_ack_kind`, `:303-326`), send
  failure retracts (`:572`), and the hard check includes forgiven bytes (`:412-417`).

**Verdict: proceed only with Essential policy preserved and the enum/test/policy updates included; do not
"release on detach".**

---

## 4. Mask inference lifecycle (VF-08)

### Underlying claims — CONFIRMED

- Per-call engine: `NativePromptSegmentationEngine::default()` at `commands/mask_intel.rs:46` (`segment_frame`)
  and `:225` (`track_sequence`). `default()` probes dirs and calls `Sam2Engine::load_from_dir`
  (`inference.rs:59-71`); `load_from_dir` creates five sessions (`sam2_engine.rs:50-58`); `ort_sys.rs:36-59`
  sets `with_intra_threads(4)` per session and tries DirectML then CPU.
- Blocking loop in async command: `octavius_mask_track_sequence` is `async fn` (`mask_intel.rs:190`), and the
  body contains **no `.await` and no `spawn_blocking`** (grep over `mask_intel.rs`), running decode +
  `engine.segment_frame` + `propagate_track` loop (`:249-359`). Note `octavius_track_mask` (`commands/dispatch.rs:271-343`)
  does use `spawn_blocking`.
- No supersession: `mask_intel.rs:220` `state.mask_track_cancels.lock().insert(req_id.clone(), flag)`
  replaces the map entry without setting the previous flag (contrast `dispatch.rs:292-299`). So a second
  run with the same requestId does not stop the first (and a fresh requestId always adds a new entry).

### Reference snippet vs actual API — API-MISMATCH

| Snippet | Actual |
|---|---|
| `state.active_mask_runs` | no such field; `AppState::mask_track_cancels: Mutex<HashMap<String, Arc<AtomicBool>>>` (`state/core.rs:305,610`; `parking_lot::Mutex`) |
| `MaskError::LockPoisoned` | not a variant; `MaskError` = InvalidMatte, Io, Serde, DuplicateAsset, UnknownAsset, AssetInUse, UnknownMatteSet, MissingMatte (`mask-intel/src/error.rs:4-27`); `parking_lot::Mutex::lock()` returns the guard, not `Result` |
| `engine.track_sequence(input, cancel)` | no such method; engine implements `SegmentationBackend` (`segment_frame`, `propagate_track`, …) and is `Clone` (`inference.rs:31-32,73`) |
| `tokio::task::spawn_blocking` | the shell's `tokio` dependency declares only `time, fs, io-util`; the established pattern is `tauri::async_runtime::spawn_blocking` (`commands/captions.rs:242`) |

**Session reuse caveat is justified by the code:** `worker.rs:3` states "DirectML requires single-threaded
command dispatch without DirectX resource collisions"; `Sam2Engine` holds `ort::Session` in `ort 2.0.0-rc.2`
(`mask-intel/Cargo.toml`, `Cargo.lock`), and `session.run(&self)` is called on a shared `Arc<Sam2Engine>`
(`sam2_engine.rs:80-81,121-122,...`). Whether `Session` is `Send + Sync` and safe for concurrent `run` in this
ORT version must be checked against ort 2.0.0-rc.2 (not vendored in this repo); serializing through a
`Mutex<Sam2Engine>` or an engine-per-worker is the safe default. `NativePromptSegmentationEngine` is
`Clone` (two `Arc<Mutex<...>>` + `Option<Arc<Sam2Engine>>`), so a cached engine can be stored in AppState
once the Send/Sync question is settled.

`octavius_mask_segment_frame` also builds a new engine per call and runs synchronously; `octavius_track_mask`
(the older tracker) is unrelated (uses `mask_tracking.rs`).

**Verdict: proceed; correct field/error/API names and use `tauri::async_runtime::spawn_blocking`; cache the
engine only after an ORT Send/Sync + DirectML concurrency check.**

---

## 5. PreviewRing ordering (VF-16)

- The reviewer's "reproduce first" is consistent with the code:
  - Ring fences only generation and revision (`ring.rs:464-510`); no frame-index check; `take_latest` returns the
    last pushed (`ring.rs:576-597`); delivery does no index check (`delivery.rs:280-386`, only identity/age).
  - Frontend admission (`preview-context.ts:212-234`) checks revision, generation, fence generation, and
    monotonic **sequence** — not frame index — so a same-era out-of-order frame would pass (its ORPV sequence is
    newer because it was sent later).
- **Correction to the proposed invariant:** `current.frame_index >= previous.frame_index` for same
  generation+revision is **not valid across loop wrap**. The playback clock folds the playhead inside the loop
  (`PlaybackEngine::loop_wrap`, `engine.rs:156-166`) and publishes the wrapped desired index
  (`playback_clock.rs:595`) without bumping `preview_generation`; the live worker detects the backward jump
  only as a timing marker (`render.rs:426-430`). Backward seek does bump generation
  (`state/transport.rs:459-462`), stills bump generation (`core.rs:1040-1045`), so those are covered. The
  acceptance invariant needs a wrap allowance (`loop_in_ms`/`loop_out_ms` from the transport) or to ignore
  samples where the scheduler's desired index itself jumped backward.
- No existing test records producer/publish order; the proposed `PublishRecord` instrumentation is new work.

**Verdict: reproduce first; extend the invariant for loop wrap.**

---

## 6. Clipping subprocess lifecycle (VF-27)

### Underlying claim — CONFIRMED

- `render_one` uses `cmd.status()` with no timeout and inherits stdio (`octavius-clipping/src/render.rs:70-104`);
  `render_all` checks `cancelled()` only between clips (`:111-131`). `render_one` sets
  `CREATE_NO_WINDOW` on Windows. `render_args` builds a 3-input concat command.

### Snippet vs actual crate — API-MISMATCH

- No `ClipRenderError` (the crate uses `ClippingError`, `octavius-clipping/src/errors.rs`) — variants include
  `Cancelled`, `MediaIo(String)`, `FfmpegUnavailable(String)`.
- No `render_timeout` constant; no helper in `octavius-clipping` (dependencies: serde, serde_json, thiserror,
  octavius-core, md-5 — `Cargo.toml`). It cannot use the shell's `commands/media.rs::wait_child_bounded`
  (`pub(crate)` to the shell) or `ner_decoder::ffmpeg::run_ffmpeg_bounded` (`pub(crate)`). "Use the same helper
  as the muxer" requires a shared location; today the muxer has no such public helper (see §2).
- The snippet uses `Stdio::null()`/`Stdio::piped()` + `wait_child_bounded`; the actual helper is a new private
  function to add in `render.rs` (spawn, drain stderr thread, `try_wait` loop, kill+wait on cancel/timeout,
  join drain).
- Shell already does bounded/cancellable ffmpeg audio conversion (`commands/clipping_worker.rs:48-81`) and
  transcript cancel between chunks; the uncancellable part is the library `render_one`.

**Verdict: proceed with a crate-local bounded helper (`ClippingError::Cancelled` / `MediaIo`), keeping
`CREATE_NO_WINDOW` and the concat args.**

---

## 7. Resource telemetry shutdown (VF-28)

- Claim confirmed: `resource_telemetry.rs:141-155` spawns `loop { capture_once(); sleep(500ms) }` and never
  reads `running`; `stop_sampler()` only sets `running = false` (`:157-160`). Also: after stop, a later
  `start_sampler()` sees `running == false` and spawns **another** thread, so repeated start/stop accumulates
  threads (opt-in; started at setup when `OCTAVIUS_RESOURCE_TELEMETRY` is set, `app.rs:604-608`, or via
  `octavius_resource_telemetry_start`, `commands/system.rs:64-71`).
- The reviewer's snippet does not match the module layout: `start_sampler()` takes no args and returns `()`;
  there is no `JoinHandle` stored; `stop_sampler()` is called from a sync Tauri command. `STATE` is
  `OnceLock<Mutex<State>>` (`:125-139`).
- Feasible shape: store `Option<JoinHandle<()>>` inside `State` (or a separate static), use a shared
  `AtomicBool` + `park_timeout(500ms)` + `unpark()` on stop, check the flag at the top of the loop, make
  `start_sampler` idempotent, and `stop_sampler` take the handle out before joining (so join is not under the
  `STATE` lock; beware joining from the UI thread while `capture_once` is mid-capture). The function signature
  `stop_telemetry(stop, worker)` would become internal helpers.
- `capture_once` locks `STATE` (`:182-192`); `summary()` locks it too (`:263`).

**Verdict: proceed; implement inside the existing `State`, not with a parameter-passed JoinHandle.**

---

## 8. Bootstrap CLI mismatch (VF-19)

- Confirmed: `bootstrap/src/launcher.rs:34-36` passes `--port` and `--token`; `runtime/src/main.rs:31-51`
  `Cli` has `daemon`, `port`, `idle_timeout`, `stop`, `diag`; `Cli::parse()` at `:84`.
- Verify which fix is right: runtime auth is configured from **`NER_RUNTIME_TOKEN` env or `runtime.toml`**
  (`runtime/src/config.rs:29-46`); release builds require a token (`:50-65`); the WS session authenticates the
  `Hello { token }` against it (`runtime/src/session.rs:14-15,84-90`). The launcher generates a token
  (`launcher.rs:27`) but never sets `NER_RUNTIME_TOKEN`; it prints the token (`:47`).
  - Minimal consistent fix: pass `cmd.env("NER_RUNTIME_TOKEN", &token)` before spawn; no CLI change.
  - Or add `#[arg(long)] token: Option<String>` to `Cli` and feed it into the same `load_auth_token` path
    (e.g. `std::env::set_var` before loading, or pass directly); must not log it if the reviewer's
    "never logged" rule is adopted (today `launcher.rs:47` prints it to stdout).
- `--daemon` is parsed but unused (not relevant to this fix).

**Verdict: proceed; the env-var route is the smaller change and matches existing config.**

---

## 9. Older PERF findings re-verified at current HEAD (fad4551e5)

| ID | Finding | Status at current HEAD | Evidence |
|---|---|---|---|
| PERF-001 | 1440p/4K export validation uses preview-capped decoding | **FIXED** | `runtime/src/validate.rs:382-388` sets `with_output_box(exp.width, exp.height)` before `get_frame`; tests `decode_check_frame_validates_1440p/4k` (`:606-612`) with `assert_decode_check_preserves_resolution` (`:557-604`) |
| PERF-002 | `roll_edit` clamp panic | **FIXED** | `octavius-core/src/timeline_ops.rs:710-733 checked_clamp_edit_delta` returns `Err` on invalid bounds; `roll_edit` uses it (`:773-777`); tests `test_roll_edit_rejects_short_clips_and_non_finite_without_mutating` (`timeline_ops_tests.rs:148-172`), boundary clamp no-op (`:175-190`) |
| PERF-004 | Audio clips decoded twice during export pre-pass | **STILL PRESENT** | `ClipVoice::new` pre-pass drains `DryVoice → RateStage → DryGen → SourceReader::open` (`audio/src/lib.rs:1334-1404, 1170-1224, 969-1003, 789-802`); streaming mix pulls `gen_chunk` from a second `DryGen` (`:1557+`); `DryGen` uses streaming `SourceReader` (Symphonia, ffmpeg-pipe fallback), not `DECODED_AUDIO_CACHE` (only used by `decode_audio_file`, `:2575-2598`). Pre-pass = full decode per clip, then decode again during mixing |
| PERF-005 | Full-project clones and JSON snapshots during edits | **PARTIALLY FIXED** | Compact clip-edit history covers AddClip/DeleteClip/MoveClip/SplitClip/TrimClipEdge/UpdateClip+TrimClip (`history.rs:965+`); UpdateEffect uses param-diff (`dispatch.rs:140-193`). **All other commands** (tracks, effects apply/remove, transitions, markers, keyframes, masks, folders, etc.) still do `let before = self.project.clone(); ... self.history.push(&before)` (`dispatch.rs:216-220`), and `push` serializes the whole project with `serde_json::to_string` (`history.rs:663-665`) |
| PERF-006 | Excessive concurrent software FFmpeg streams | **PARTIALLY MITIGATED** | Per-provider adaptive limit now depends on resolution/bit depth/threads/tier: `streaming/types.rs:505-534` (≤1080p 4, ≤4K 2, >4K 1; >8-bit or threads≤2 → ≤2; Elevated ≤2, Critical 1), used at `windows.rs:110-119`. Global ceiling is still a fixed 16/8/4 (`types.rs:549-558`) not core-scaled, enforced at `streaming/process.rs:227` and `gstreamer_provider.rs:1061` |
| PERF-007 | Synchronous export frame pipeline and GPU transfers | **STILL PRESENT** | Sequential loop `runtime/src/pipeline.rs:816-964`: `evaluate_indexed` → `render_frame_timed` → canonicalize → `write_frame`; readback is a blocking poll in `gpu/src/executor/passes.rs`; no overlap/threading. Measured 24.7 fps not re-measured |
| PERF-008 | Per-frame O(N) skipped-clip scan and frame-cache copying | **STILL PRESENT** | `collect_skipped` called per tick/cache hit (`preview_loop/render.rs:237,553,758`) and scans `snapshot.required_sources` + all project clips (`preview_pipeline/render.rs:602-633`); `cached_frame_rgba` allocates and copies (`commands/preview.rs:781-793`, `try_reserve_exact` + `extend_from_slice`) |
| PERF-009 | Deep copies in temporal and decoded-audio cache hits | **STILL PRESENT** | `TemporalFrameCache::get` does `self.entries.push_back(entry.clone()); Some(entry.1)` — full frame clone per hit (`renderer/src/types.rs:470-478`); `DecodedAudioCache::lookup` returns `(*entry.data).clone()` (`audio/src/lib.rs:84-92`); hit path for decoded cache at `:2583-2589` |
| PERF-010 | Duplicate project serialization and synchronous native localStorage persistence | **PARTIALLY MITIGATED** | Autosave now debounced 800 ms with 5 s max wait and `requestIdleCallback` deferral (`editor.tsx:237-337`), but still `JSON.stringify(project)` + synchronous `localStorage.setItem` (`editor-storage.ts:118-124`), and every non-SET_PLAYHEAD command schedules it (including SET_SELECTION/SET_ZOOM/SET_SCROLL, `editor.tsx:301-302`). Whole-project JSON snapshots also remain via PERF-005 |

Note: the old documents targeted `344eaf756…`; these are re-checked against the current tree. PERF-001 and
PERF-002 are in the four commits made after `580b2983`, so they were broken at the audited HEAD but are
fixed in the current tree.

---

## 10. Disposition table

| Reviewer item | Verified against code | Recommended action |
|---|---|---|
| 1 MatteCache lock ordering | Defect CONFIRMED; snippet API-MISMATCH (`MatteFrame::retained_bytes`, `AdmissionClass`, `CacheError`, `put_after_admission` absent); only `provider_dir.rs:211-215` calls `put` in production | Proceed; split `put` into admit-outside-lock + `put_admitted` and keep the Arc-already-retained zero-growth and replaced-bytes recheck; test in the shell crate with the real reclaimer registered |
| 2 Muxer bounded finalization | Defect CONFIRMED; snippet API-MISMATCH (fields/signatures/errors); no shared helper exists; finish needs a cancel parameter threaded from `pipeline.rs:1002-1009` | Proceed; add bounded wait to both finish methods; kill+reap+join drain; keep `.stream.tmp`/sequence cleanup |
| 3 Reader/FrameStream OAMR accounting | Gaps CONFIRMED; pattern needs 2 new `SubsystemMemory` variants + policy/test/exhaustive-match updates; Essential bypass must stay; no double-count between reader→ring and ring→FrameStream (copies/moves); tap and delivery-held frame are separate unaccounted copies; detach→forgiven is deliberate | Proceed with enum/test updates; do not release on detach; consider tap and delivery-held window; fix FP16 texture byte estimate (`ring.rs:253-260`) |
| 4 Mask inference lifecycle | CONFIRMED; snippet API-MISMATCH (`active_mask_runs`, `LockPoisoned`, `track_sequence`); engine-per-call; `tauri::async_runtime::spawn_blocking` is the in-repo API; DirectML single-thread note in `worker.rs:3` | Proceed; reuse `mask_track_cancels` with supersede-on-insert; cache engine in AppState only after ORT Send/Sync + DirectML concurrency verification |
| 5 PreviewRing ordering | "Reproduce first" — agree; proposed invariant must allow loop wrap (no generation bump on wrap in `playback_clock.rs:595`); frontend admits by sequence, not frame index | Build the PublishRecord test with wrap allowance before any ring change |
| 6 Clipping subprocess | CONFIRMED; snippet API-MISMATCH (`ClipRenderError`, `render_timeout`, no local helper); shell's helper is not reachable from `octavius-clipping` | Proceed; add crate-local bounded wait with concurrent stderr drain and `ClippingError::Cancelled`/`MediaIo` |
| 7 Telemetry shutdown | CONFIRMED; snippet layout mismatch (global State, no stored JoinHandle, sync stop command); repeated start/stop currently leaks threads | Proceed; store handle in State + AtomicBool + park_timeout/unpark; make start idempotent |
| 8 Bootstrap token | CONFIRMED; auth source is `NER_RUNTIME_TOKEN` env or `runtime.toml` (`config.rs:29-46`), session validates Hello token (`session.rs:84-90`); launcher prints token (`launcher.rs:47`) | Prefer `cmd.env("NER_RUNTIME_TOKEN", &token)`; or add `--token` and route it to the same config; decide on console print |
| 9 PERF-001..010 | 001 FIXED, 002 FIXED, 004 STILL PRESENT, 005 PARTIAL, 006 PARTIAL, 007 STILL PRESENT, 008 STILL PRESENT, 009 STILL PRESENT, 010 PARTIAL | Carry 004/005/006/007/008/009/010 forward as a re-verified backlog; 001/002 can be dropped |

## 11. What could not be certified statically

- Whether `ort::Session` (ort 2.0.0-rc.2) is `Send + Sync` and safe for sharing one `Sam2Engine` across
  concurrent calls with the DirectML EP.
- Runtime measurements (any of the historical fps/ms numbers); the tests were not executed and the app
  was not run.
- Whether a subsequent agent commit changes any of the cited lines; the tree moved once during this
  session (see §0).
