# Native silent-device clock observation

The [device enumeration](audio-device-enumeration.log) reports WASAPI with
the default Realtek speakers at stereo 48 kHz F32. The
[native session run](audio-silent-device-clock.log) opens the actual default
output using a generated all-zero stereo WAV. It does not change volume or
open an input device. This is a debug test of the production `AudioSession`,
with real CPAL device callbacks.

At the 1,001 ms sample the device was still unopened and the playhead was 0.
At 1,202 ms it reported device status 1, four callbacks and a 52 ms playhead.
At 10,025 ms it reported 886 callbacks, 8,872 ms playhead and zero underruns.
The device-derived clock was about 17 ms behind the playhead at that sample.
After pausing, the playhead remained 8,872 ms and the device clock returned
None. A paused seek set the playhead to 5,000 ms. Resuming reached 5,800 ms
with 966 callbacks and zero reported underruns.

The [overlap run](audio-waveform-device-overlap.log) repeats the silent
device session while one worker repeatedly analyzes the same WAV for channel
waveforms. It completed 127 analysis passes. At 10,022 ms it reported 880
callbacks, an 8,812 ms playhead and zero underruns. This single pair of runs
does not establish a general performance or admission budget. The workload
contains no video, export or neural inference.

The startup interval includes native session/device startup on this one run.
The clock is an estimate derived from device timing, not an independent
physical measurement. Silence cannot establish audible fidelity, physical
latency or video synchronization. No loopback recording or display capture
was performed. Test longer mixed workloads, real output signals and device
changes before setting product latency and drift budgets.

The [Source Monitor clock finding](SOURCE_RANGE_CLOCK_FINDING.md) uses
`clock_playhead_ms()` for paused status. This run independently confirms that
the session retains a paused position while that device clock returns None.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --audio-device`.
Use `--audio-mixed` in place of `--audio-device` for the waveform overlap.
