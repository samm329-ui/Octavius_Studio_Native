# 09 — Audio Engine Audit

## Findings

### AUD-001 — `AudioSession` Real-Time Callback Is Lock-Free & Allocation-Free, But `create()` Decodes Full Clips Up Front
- **Status**: CONFIRMED ARCHITECTURE / BOTTLENECK
- **Severity**: Medium | **Classification**: Memory allocation / Startup latency
- **Source**: `rust/engine/crates/octavius-playback/src/audio_session.rs:1-65`
- **Observation**: `AudioSession`'s real-time audio callback (`write_samples` / `fill_f32`) drains a lock-free SPSC `PcmRing` (`32 * 128 = 4096` frames) with zero allocations, zero mutexes, and zero DSP. However, `AudioSession::create()` decodes and pre-renders every audible clip's **entire** PCM buffer into `Vec<f32>` in memory (`RenderedClip { l: Vec<f32>, r: Vec<f32> }`) before playback can start.
- **Impact**: High RAM usage and multi-second `create()` latency on long timelines or projects with many audio/video clips.

### AUD-002 — `octavius_audio_load` Runs Blocking `AudioSession::create` Directly Inside `async fn`
- **Status**: CONFIRMED DEFECT (cross-ref `ORCH-004`)
- **Source**: `apps/desktop/src-tauri/src/commands/audio.rs:56-65`
- **Technical Cause**: Blocks a Tokio async runtime worker thread instead of using `spawn_blocking`.

> **Current remediation plan:** `19_AUDIO_ARCHITECTURE_FORENSIC_AUDIT.md` supersedes
> this historical audit for the Stage 0–5 remediation order, exit gates and
> telemetry. Use it with `docs/performance-investigation/19_AUDIO_ARCHITECTURE_FORENSIC_AUDIT.md`.

### AUD-003 — `AudioAnalysisEngine` Polls `octavius_audio_session_tap` at 20 Hz via `rAF`
- **Status**: CONFIRMED (Controlled)
- **Source**: `apps/editor-ui/src/features/editor/panels/audio-analysis-engine.ts:122-130`
- **Observation**: `AudioAnalysisEngine` consolidates audio metering/spectrum into a single `rAF` loop throttled to `TAP_INTERVAL_MS = 50` (20 Hz) with an in-flight guard (`TAP_TIMEOUT_MS = 1000`). This is bounded, though it should ensure it parks completely when no audio panel/meter is mounted or when transport is paused and silent.
