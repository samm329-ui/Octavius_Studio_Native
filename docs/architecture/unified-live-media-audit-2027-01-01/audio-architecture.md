# Current audio architecture

All implementation findings here are source-confirmed. See the [numbered excerpts](source-evidence.md) for exact source and the [qualification report](migration-and-qualification.md) for test status.

## Lifecycle and ownership

| Stage | Caller → callee | Ownership and behavior |
| --- | --- | --- |
| Create | `octavius_audio_session_create` → `AudioSession::create_at` | Tauri creates on a worker, checks epoch, project identity and audio revision before installation, then adopts current transport intent. The shell owns the installed session and token. |
| Prepare | `AudioSession` preparation workers → `prepare_audio_window_cancellable` → `AudioMixer::prepare_dry_clip_cancellable` | Session selects windows and priorities, decodes source ranges, resamples, trims and applies clip processing. Window identity includes source and render inputs. Cancellation is checked around expensive operations. |
| Decode | `prepare_dry_clip_cancellable` → `decode_audio_range_selected` | Auto policy tries Symphonia subject to qualification. AAC is deliberately routed to FFmpeg for priming-aware behavior. Other decode failures can also trigger FFmpeg. These are live preparation dependencies. |
| Output | render worker → bounded `PcmRing` → CPAL callback | Worker owns DSP and produces PCM. Callback drains, applies master volume, converts samples and fills missing output with silence. One device stream is owned by the audio thread. |
| Start | transport → `arm_audio_session_if_ready` → `play_at` or `seek_ms` / buffering | Readiness is evaluated at the requested time. Unready sessions park while preparation proceeds. The clock can retry against the current video position. |
| Clock | callback → `DeviceClock::record` → `clock_playhead_ms` → playback clock | Submitted frames and reported device delay support a presentation estimate. The transport uses valid observations for drift handling. This is an estimate, not a measured speaker position. |
| Seek | transport → `reseek_audio_session_to` → `seek_ms_internal` → `publish_plan` | A new destination invalidates queued work and re-prioritizes preparation. A separate clock-realignment path may preserve preparation. Preserve generation checks and deterministic DSP preroll. |
| Pause and stop | transport / command → `pause`, dispose | Session parks output; disposal invalidates the shell epoch and removes ownership. Keep worker and device teardown separate from callback execution. |
| Recovery | playback clock → `drift_action` / readiness gate; device selection → `restart_audio_output` | Clock recovery and reseek are rate-limited. Device switch reopens the stream and attempts rollback on failure. Automatic physical unplug/reconnect recovery needs desktop verification. |
| Live edits | native audio command → session parameter setters | Session updates eligible clip/track parameters and publishes plans or replacement clip data. Stateful or whole-buffer effects require special handling. Preserve preview/export DSP parity. |

## Current topology

```mermaid
flowchart LR
  C[Octavius transport controller] --> S[AudioSession preparation and DSP]
  S --> D[Symphonia or FFmpeg range decoder]
  S --> R[Bounded PCM ring]
  R --> O[CPAL device callback]
  O --> K[Device clock estimate]
  K --> C
  C --> V[GStreamer video frame providers]
  V --> G[Octavius scene renderer and native presenter]
```

The live video providers are independently managed frame sources. A shared GStreamer clock is not currently established by the video decoder alone. The Octavius transport coordinates the two paths.

## Preserve during migration

* Session token, project epoch, audio revision and seek generation rejection.
* Prepared-window priority, cancellation, memory budgets and readiness gating.
* Existing mixer/rack behavior, automation, fades, rate handling and DSP preroll.
* Nonblocking callback, underrun accounting, silence behavior and bounded recovery.
* Device selection, rollback and output lifecycle.
* Audio-clock validity, drift trimming and loop/rate-specific behavior.

The session's exact path varies with feature flags, clip complexity and preparation state. Source comments describing earlier stages can differ from current code. In particular, inspect current seek reconstruction before replacing any fallback path.
