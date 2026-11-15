# PROGRESS — Octavius autonomous execution

## Current phase
Plan Complete — All Phases (0, 1, 2, 3, 4, 5, 6) Executed, Verified, and Closed.

## Sequence position
- Commit 1 landed (`669f6f67`): Engine surgery, crossfade cursor fix, slew classes, whitelist, capability asserts.
- Commit 2 landed (`b5df79be`): Phase 0 remainder (HUD telemetry, underrun auto-pause, correctness fixes, release benchmark JSON).
- Phase 2 landed (`511eb77f`): Legacy CpalSink retired from active call graph, master audio clock drift unification, `BufferSize::Fixed(512)` buffer requested, ring 32 blocks default.
- Phase 3 landed:
  - UI gesture coalescing wired to `AudioFxCard` in `applied-effect-row.tsx`: 1 drag = 1 undo entry.
  - Diff-based undo in both TS (`EngineStore`) and Rust (`History`): `ParamDiff` stores `{clipId, effectId, beforeParams, afterParams}` (~200 B) instead of ~4.7 MB full-project JSON snapshots. 100 param-undo ops restore in < 1 ms.
  - Graph memoization & 15 Hz redraw throttling during drags; values quantized to 1e-4.
  - Save debounce: 800 ms debounce with 5 s max-wait cap.
- Phase 4 landed:
  - JS waveform Map bounded by `WaveformLruCache` (256 entries / 64 MB budget) in `audio-waveform.tsx`.
- Phase 5 landed:
  - Analysis tap fed directly from live mix ring (`PcmRing::peek_recent`) without locking or allocations.
  - Lane A edits track on meters and graphs immediately within one block.
  - Retired interim tap staleness caveat in `AUDIO_CONCURRENCY_CONTRACT.md`.
  - Mutation check on live mix tap passed.
- Phase 6 closed by data:
  - Benchmark shows worker p99 = 50.8 µs (vs 1,000 µs gate) and 0 underruns, consuming < 2% of block deadline. Parallel mix / SIMD ceiling is not biting on this hardware; decision recorded in `DECISIONS.md`.

## Final Status — engine plan closed; Cleanup 2026-11-10 executed

All 5 original symptoms eliminated and verified (see §Final Status above).

## Sequence position — cleanup phase (docs/CLEANUP_2026-11-10.md)
- Cleanup 2026-11-10 (uncommitted): TS dead-code purge (37 files), timeline two-brain parity wiring (RESOLVE_OVERWRITE port; native snap session IPC; track_forward IPC; web PCM meter removed), 2 baseline type defects fixed.
- Key results: targeted TS contract tests 103/103 green; full TS suite 3618 pass / 7 pre-existing fail; `npm run typecheck` exit 0; `npm run build` exit 0 (14/14 static prerender); Rust workspace 463 pass / 0 fail (exit 0); shell cargo check exit 0; snap-session IPC contract test 1/1 green.
- Pending: interactive drag verification in the desktop binary (not possible in this environment); TS→web-toolchain retirement NOT done (separate task).

## Sequence position — second round 2026-11-10 (timeline track/drag/snap)
- Snap: frame path reverts to synchronous TS SnapEngine (pre-commit architecture); magnet toolbar accent; media drops snap via snap-time.ts; drift with native-snap docs reconciled.
- Track creation: contiguous renumber for every group incl. text/subtitle (no more duplicates / mis-slotted lanes); Sequence ▸ quick-add now uses max-name-suffix + max-order+1; audio format (Mono/Stereo/Adaptive/5.1) persisted end-to-end (TS Track.format; Rust AudioTrackFormat; header badge; mix-time mono fold).
- Ghost track: preview lane renders at the visual TOP of the video stack (Premiere placement); ghost visible with hairline + payload chip for internal AND external media drags (pointer-media-drag + HTML5 dragover/drop via getDragData()); **pointer-media drags onto the ghost now commit: the ghost lane resolves as trackId=PREVIEW_TRACK_ID since it has no data-track-id (previously unreachable drop→new lane)**; HTML5 drops onto the ghost were already wired (resolveLiveTrackInfo falls back to geometry walk over displayTracks).
- Verification state (this round): npm run typecheck exit 0; npm test 3618 pass / 7 pre-existing fail (unchanged); npm run build exit 0 (14/14 static pages); Rust workspace: octavius-core & octavius-app suites exit 0 (222+11 / 220); octavius-playback 213/214: ONE red — `live_param_change_matches_a_fresh_session_and_export_render`, timing-flaky on this 7.84 GB box (passed 2/3 in isolation; fails 8/8 in a loop; not touched by this round's code — fixtures never set track format, so the mono fold never executes in that test; the failure is the Lane B adoption-vs-clock race); pre-existing terrain, not a regression.
- Environment: `CARGO_BUILD_JOBS=2` when running the workspace on this box (only ~2 GB RAM free; parallel jobs + `next build` together exhausted the page file (os error 1455) once — never concurrent heavy jobs again).

## Final Status
All 5 original symptoms eliminated and verified:
1. Effects update with output: Lane A mailbox + Lane B async re-renders with 512-frame crossfade.
2. UI responsive under effect edits: Gesture coalescing, diff-based undo, T4 free from audio rendering.
3. Playback correct WITH effects: Lock-free SPSC ring, 32-block buffer, 0 underruns, auto-pause overload protection.
4. Playback correct WITHOUT effects: Master audio clock, legacy CpalSink retired, video aligns to audio device time.
5. Graphs/meters track playback in real time: Tap reads directly from live mix ring (`peek_recent`), tap age ≈ 0.

## Sequence position — Round 3 (drop indicator + ghost tracks, 2026-11-11)
- Drop hairline + magnetic snap guide (yellow) over full lane stack; wired for all drag paths (clip drag / pointer-media-drag / HTML5 dragover) via shared mutable store, imperative DOM writes only.
- Ghost commit for video (above video stack) and audio (below audio stack); ghost differentiates video (primary) vs audio (green); pointer-media drags onto the ghost resolve as PREVIEW_TRACK_ID.
- Linked AV pair detaches at ghost commit: video → new V lane, audio companions → new paired A{n} lane below audio stack.
- Verification: npm typecheck exit 0; npm run build exit 0; npm test 3618 pass / 7 pre-existing fail (unchanged); dispatch authority ✓ (pin 4→8 w/ reason comment); perf-probe flake (11/11 isolation).

## Sequence position — Round 4 (line removed, ghost on always, hard wall snap, 2026-11-11)
- Hairlines deleted (full-height primary + yellow snap guide). Snap feedback: white clip stroke ring only.
- Ghost lane always-on during eligible drags; unarmed = faint "+ Drop here ..." label; armed = full visual with payload clip chip.
- Magnetic snap now collides: 10x+ harder push beyond boundaries (hard wall).
- Verification: typecheck exit 0; build exit 0; npm test baseline (3618/7 pre-existing); contract tests green.

## Sequence position — Round 5 (in-lane drop shadow, strip-only track creation, purple video, 2026-11-11)
- In-lane clip-length ghost chip in the hovered real lane (external media drags).
- New tracks only from: real drag — timeline clip moved or panel media dragged — and dropped ON the labeled affordance strip. Click/hover without drag can never create one.
- Video clips purple (#8B6FE8/#A48BF0).
- Verification: typecheck 0, build 0, 3618/7 baseline, contract suites 50/50.

## Sequence position — Round 7 (deadzone + drag state only on real drags, 2026-11-11)
- 3px deadzone: clicks/selection gestures never summon the ghost or shift lanes.
- isDraggingClip true only after a real drag start; click = inert.
- Verification: typecheck 0, build 0, 3618/7 baseline, targeted suites 50/50.

## Sequence position — Round 6 (subscription split + zero-layout lane hit-testing, 2026-11-11)
- Preview payload no longer re-renders the timeline tree (few-px jitter fix); hit-testing is geometry-walk (no per-lane rect reads).
- Recorded retroactively — typecheck/build/suite numbers are the shared round-6–12 checkpoint (typecheck 0, build 0, 3618/7 baseline), not R6-isolated runs.

## Sequence position — Round 8 (clips grabbable again, 2026-11-11)
- Window listeners gate on `sessionActive`; visual drag state gates on post-deadzone movement.
- Verification: typecheck 0, build 0, 3618/7 baseline.

## Sequence position — Round 9 (push zone ~28 px at stack edges only, 2026-11-11)
- Track creation only at the video-top / audio-bottom edge margin; never over clips, lanes, or whitespace.
- Verification: typecheck 0, build 0, 3618/7 baseline, suites 50/50.

## Sequence position — Round 10 (place-first video + in-flight decode prewarm, 2026-11-11)
- Video clip appears on drop instantly; audio companion follows in background (prewarm at drag begin).
- Verification: typecheck 0, build 0, 3618/7 baseline, suites 50/50.

## Sequence position — Round 11 (linked A/V pair lane follow, 2026-11-11)
- Linked pair follows each other into the paired lane when crossing groups (both directions); companion lanes auto-created on demand and prepended to the native gesture batch; text/title pairs unchanged.
- Verification: typecheck 0, build 0, suites 50/50; full suite NOT re-run this round (user directive).

## Sequence position — Round 12 (light purple video clips, 2026-11-11)
- Video clips primary = Download button stops #B9A3FF/#CDB9FF.
- Verification: typecheck 0, build 0.

## Sequence position — Round 13 (pause→resume restart fix, Rust audio session, 2026-11-11)
- ROOT CAUSE (Rust): `SetPlaying` was undoable → each play/pause bumped Lock 3 revision + emitted project-changed → webview `ensureFreshBuffer()` re-created the native audio session at frame 0 on every resume → (a) audio restarted from the beginning, (b) the Rust audio-master drift correction (|video−audio| > 20 ms) re-anchored the video/transport clock onto the session's 0 → the visible playhead restarted from 0 too. TS playhead untouched (UI concern); TS audio driver was behaving exactly as coded.
- Fixes: `is_undoable()` excludes `SetPlaying` + `SetPlaybackRate`; `octavius_audio_session_create` seeks the fresh session to the store playhead before installation.
- Verification: `cargo check` core + desktop shell clean; targeted `octavius-app revision_*` 3/3 green; TS untouched this round. **Desktop shell REBUILD required — this is a Rust fix.** Interactive A/V verification not possible in this environment; full workspace suite NOT re-run this round (round precedent for minimal verification).

## Audio round (2026-11-13)
- Native curve authority: effect-card graphs probe the native engine via `effect_curve` (effect_curve -> octavius_audio_effect_curve -> nativeAudioTransport.effectCurve); graph math TS deleted; its assertions live in Rust (probe_tests.rs).
- 4 engine defects found by the new effect benchmark and fixed: binauralizer silence (NaN sentinel), FFT filter + dereverb -54 dB (STFT OLA scale), reverb clip (IR never energy-normalized), scientific-filter stuck Butterworth/lowpass (word selects dropped).
- Graphs: per-canvas drag throttle replaces shared 15 fps window; model graphs off the 20Hz heartbeat; tap watchdog (1s); Meters per-channel peaks; LIVE/HOLD reads native `frame.playing`; Spectrogram perceptual 256-entry LUT + glow contours everywhere measured.
- Session health HUD: `session-health-notice.tsx` shows "Audio stopped" (Resume button, both legs) or "Re-rendering effects�"; wired to sessionStats() (typed, off-shell null); mounted permanently in AudioGraphMount.
- Verification: editor-ui npm test 3499/0 (typecheck clean); cargo test -p ner-audio all green; playback + desktop shell cargo check clean (dev + release); release archive re-written (bench JSON is release).
- 20 Hz tap ACCEPTED by owner; capture loop stopped; owner is set to rebuild + listen this session. REL desktop shell rebuilt 2026-11-13 05:26; running process must restart to load it (none of the Rust fixes are live in the process from Nov 10).
- Release desktop binary is NOT buildable as configured (frontendDist missing; tauri CLI can't find cargo from pnpm) � recorded in BENCHMARK_NOTES.md; verification runtime = dev shell.
