# Audio repeat check with desktop screenshots

Recorded 2026-12-29 03:33–03:41 IST (UTC+05:30). This repeats the earlier limited [runtime measurement](AUDIO_RUNTIME_MEASUREMENT_2026-12-29.md) using the existing debug executable. It does not qualify the current source revision or the audio engine for release.

## Evidence

- [All 45 original window screenshots, with timestamps](audio-desktop-captures-2026-12-29-0333/SCREENSHOT_INDEX.md)
- [Contact sheet](audio-desktop-captures-2026-12-29-0333/contact-sheet.jpg)
- [Playback process samples](audio-desktop-captures-2026-12-29-0333/process-playback.csv)
- [Loopback during first audition](audio-desktop-captures-2026-12-29-0333/loopback-audition-active.csv) and [rewound audition](audio-desktop-captures-2026-12-29-0333/loopback-audition-rewound.csv)

Screenshots are point-in-time Windows window captures, taken after actions and at roughly 1–2 second intervals during playback or audition. They are not a frame-by-frame recording. The index records save times in UTC. The initial play-click screenshot was displayed during the check but was not saved because the first capture handler expected PNG instead of JPEG. Subsequent captures were saved as original JPEGs.

## Findings

| Observation | Evidence and interpretation |
|---|---|
| Playback advanced in two runs | The timecode and test image changed in the captured views. See `03`, `04`, `13`–`16` in the index. This does not establish uninterrupted audio. |
| Audio-buffer warning appeared | [06](audio-desktop-captures-2026-12-29-0333/06-audio-warning-0.jpg) shows “Audio stopped. The audio buffer ran out” with a missing-frame count and a Resume control. It remained visible after pausing. No fresh engine telemetry establishes the cause or incident count. |
| Black screen on a gap | [10](audio-desktop-captures-2026-12-29-0333/10-seek-gap-immediate-0.jpg) shows black after seeking into the gap between visible clips. A black frame at a gap is consistent with an empty timeline. |
| Black immediately after seeking into a clip | [11](audio-desktop-captures-2026-12-29-0333/11-seek-second-clip-0.jpg) shows black at about 17:25; [12](audio-desktop-captures-2026-12-29-0333/12-second-clip-settled-0.jpg) shows an image at the same timecode later. The elapsed delay and exact failing stage were not measured. |
| Apparent image sizing in captured window | [09](audio-desktop-captures-2026-12-29-0333/09-seek-near-start-settled-0.jpg) shows the image filling the monitor viewport; [33](audio-desktop-captures-2026-12-29-0333/33-repeat-seek-settled-0.jpg) shows image content in only its upper-left portion. Native window capture may differ from physical display composition. Root cause remains unverified. |
| WAV audition correlated with output levels | The first and reopened-from-zero auditions coincided with nonzero system loopback RMS. The intervening attempt started from the end and produced zero nonzero callbacks. System loopback includes all applications, so attribution to Octavius is not conclusive. |

The default-output probe reported 48 kHz stereo. The first audition capture contained 1,487 callback records, 1,022 above RMS 0.000001, maximum 0.07948405. The reopened audition contained 938 records, 930 above that threshold, maximum 0.08956624. The end-position attempt contained 2,500 records with zero nonzero RMS. The earlier probe during timeline playback recorded 296 zero-RMS callbacks. No raw audio was recorded by the envelope probe. Output format is the probe's default device configuration, not proof of the device selected by the editor.

## Process and baseline

Branch `production-readiness`, HEAD `070b8fea9482ae0957c8e91c86cee7b286a654f5`. Existing untracked files were preserved. The executable `D:\octavius-tauri-target\debug\octavius-tauri-shell.exe` was timestamped 02:18:20, before HEAD's 02:53:32 commit. Its revision and the loaded frontend revision remain unknown. No build was performed.

Five process samples during the second playback run showed working set 326,930,432–354,398,208 bytes, private memory 597,327,872–597,336,064 bytes and 104 OS threads. These are process-wide snapshots. They do not establish audio worker counts, memory leaks or peak allocations.

The native picker imported the WAV into the open untitled project, producing a second media-list entry with the same name. No project save was requested or performed. The program was paused after testing. The fixture has 48,000 Hz, two channels, 16-bit samples and a 10-second duration. The editor was left open for inspection.

## Remaining uncertainty

Effective ring capacity, occupancy, actual underrun counters, session replacement, worker retirement, queue timings, physical A/V sync and representative embedded-audio or multitrack workloads remain unverified. The visible warning is evidence of a reported underrun, with no proven root cause. No application code, instrumentation or settings were changed. No repair or later milestone was started.
