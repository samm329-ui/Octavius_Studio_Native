# Stereo pan continuity

The [ring capture](audio-pan-ring.log) uses a dual-mono 48 kHz sine, clip gain
50%, and the existing native mixer. The audit invokes the production
`syncAudioClipPan` and flushes its IPC controller. No visible clip-pan
control was identified among its callers. This is a bridge and mixer test.

| Pan | Left RMS | Right RMS |
| --- | ---: | ---: |
| 0 | 0.0863132 | 0.0863132 |
| 0.001 | 0.0609847 | 0.0610806 |
| 1 | 0.000000004 | 0.0863132 |
| -1 | 0.0863132 | 0 |

The live update is measured after 4,800 frames of settling, before a separate
seek capture. Both routes agree on these values within the measured precision.
Moving just off center drops each channel by about 3 dB. The live mixer
skips gain at exact center and applies cosine/sine gains immediately outside
the center threshold. The static `apply_pan` helper has the same branch.
The first demonstrated discontinuity is in gain application.

Define the stereo pan law and use a continuous function for both paths.
For balance, unity at center can be preserved with continuous attenuation
of the opposite channel. For equal-power panning, specify the center gain
and channel mapping explicitly. Verify center crossings, automation and
export against the chosen law. The test excludes physical device output and
does not establish audible artifacts during the slew.

Run `run-mounted-inspector-probe.py <audit-test-executable> --pan` after
building with `run-isolated-tauri-ipc.py --fenced --low-memory --serve
--effects --audio-probe --import-command`.
