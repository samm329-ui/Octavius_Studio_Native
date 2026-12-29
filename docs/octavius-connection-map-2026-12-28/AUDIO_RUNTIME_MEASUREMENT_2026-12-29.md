# Octavius audio runtime measurement

Recorded 2026-12-29 03:31–03:32 IST (UTC+05:30). Scope is the Milestone 1 measurement pass in the [implementation plan](AUDIO_IMPLEMENTATION_PLAN_2026-12-29.md). No application or instrumentation changes were made. This report is partial and does not qualify the audio release gate.

## Baseline and provenance

- Repository `D:\Octavius_Studio_Native`, branch `production-readiness`, tracking `origin/production-readiness`.
- HEAD `070b8fea9482ae0957c8e91c86cee7b286a654f5`, commit time 2026-12-29 02:53:32 IST. The [baseline report](AUDIO_BASELINE_REPORT_2026-12-29.md) describes the source inspection.
- `git --no-optional-locks status --short --branch` showed untracked audit/recovery files, the two audio documents, media fixtures, a package and test output. No tracked changes were shown. Existing files were preserved. The new report is also untracked until explicitly added.
- The existing `D:\octavius-tauri-target\debug\octavius-tauri-shell.exe` was launched without a build. Its file timestamp was 02:18:20, earlier than HEAD. Its source revision is unknown. The frontend `apps/editor-ui/out/index.html` timestamp was 2026-12-25 21:42:08. The loaded UI was associated with localhost:3002 in the native window inspection. These observations cannot establish a matching binary/frontend/HEAD build.
- The app process was PID 6176, started 03:24:42 IST. No branch operations, builds, application-code edits or browser automation were performed.

## Desktop observation

The native desktop editor displayed an untitled project with synthetic video clips. Play was activated and the visible timecode advanced from approximately `00:00:37:28` through `00:01:15:22`; playback was paused around `00:01:20:20`. The displayed video changed. This confirms visible transport progression in that session. It does not establish audio playback or synchronization. The fixture manifest identifies the visible synthetic video fixtures as having no audio streams.

An attempt was made to open the 10-second WAV through the native file picker. The picker closed, but successful import, audition and output were not established. An overlapping window subsequently obscured editor controls. The test editor was minimized to avoid disturbing other desktop activity. The launched process was left open because the project state was not established as disposable. No project was explicitly saved.

## Process observations

Windows `Get-Process -Id 6176` sampled the editor process during visible playback at roughly one-second intervals, 03:25:33–03:25:38 IST.

| Sample | Working set MiB | Private MiB | CPU seconds (cumulative) | OS threads |
|---|---:|---:|---:|---:|
| 1 | 259.1 | 473.7 | 40.27 | 97 |
| 2 | 255.7 | 475.1 | 41.53 | 97 |
| 3 | 255.2 | 474.8 | 42.94 | 97 |
| 4 | 256.8 | 476.7 | 44.31 | 97 |
| 5 | 257.4 | 477.0 | 45.91 | 97 |

At 03:27:42 IST after pause, the observed working set was 198,119,424 bytes and private memory was 534,765,568 bytes. At 03:31:35 IST the process reported 92,127,232 working-set bytes, 528,859,136 private bytes and 105 OS threads. These are whole-process snapshots. They do not identify audio allocations, audio workers, peak memory, child-process memory or a leak. Working set and private bytes measure different quantities. No controlled repeated-workload or settled-memory comparison was completed.

## Output device probe and media

The existing `D:\octavius-tauri-target\debug\octavius-loopback-envelope.exe` was run for three seconds with a new CSV in the temporary directory. Its [source](../preview-native-presentation-qualification/diagnostic-followup-20261228/loopback-probe/src/main.rs) writes callback level envelopes and configuration, without audio samples. It reported `sample_rate=48000,channels=2`. The CSV had only its two header lines, with zero callback records. The executable revision and selected device name were not established. This is default-output configuration evidence, not proof that Octavius opened that device or emitted sound. No system volume or device settings were changed.

The WAV fixture `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/audio_48k_stereo_10s.wav` was independently read with Python's `wave` module. It contains 480,000 frames, 48,000 Hz, two channels and two bytes per sample, for 10 seconds. No production audio audition was verified.

## Evidence and gaps

| Measurement | Result |
|---|---|
| Visible play/pause on existing timeline | Observed as described above |
| Actual audio device opened by Octavius | Unverified |
| Default output format | Probe header reports 48 kHz stereo |
| Physical audio, continuity and A/V sync | Unverified |
| Effective ring size, occupancy, producer gaps, underruns | No fresh session telemetry collected |
| Session create, decode and queue timings | Not measured |
| Audio worker retirement and overlap | Not measured; OS thread count is not a worker count |
| Process memory | Limited snapshots above; no child-process or allocation attribution |
| Seek, replacement, concurrent jobs | No verified audio-specific run |
| Representative cinema media | Not qualified; short WAV and silent video are insufficient |

The earlier [baseline](AUDIO_BASELINE_REPORT_2026-12-29.md) compares historical 4,096- and 8,192-frame traces. Those observations are not measurements from this run. The default source constant does not establish the effective runtime ring size.

## Verdict

**Measurement pass incomplete.** No audio defect was reproduced with enough evidence to identify a last correct stage and first incorrect stage. No corrective change is justified by this pass alone. Keep Milestones 2–7 and the audio release gate open. A matching executable and frontend, an active audio fixture, existing session diagnostics and representative embedded-audio/multitrack media are needed to close the remaining measurements. No instrumentation edits were made.
