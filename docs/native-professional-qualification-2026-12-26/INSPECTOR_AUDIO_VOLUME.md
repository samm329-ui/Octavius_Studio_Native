# Inspector volume and mixed PCM

The [mounted run](inspector-volume-pcm.log) uses the production inspector,
dispatch facade and registered Tauri MockRuntime commands. An audit-only
audio session references a generated stereo 48 kHz sine WAV. Its clip ID
matches the selected inspector clip. The selected project clip is a video
fixture, so the independently installed session tests the volume command's
live mixer path rather than normal session construction for that clip.

The device-free hook drains the same PCM ring used by the device callback.
The disposable playback dependency exposes the existing test hook without
changing its body. Captures seek to zero and pull 4,800 stereo frames.
Baseline RMS was 0.1726263994. After entering 50%, RMS was 0.0863131997,
giving a ratio of 0.5. The native project and reopened project both retained
50%. The harness now asserts the ratio within 0.01.

This establishes the tested gain path through the mixer and ring. It does not
establish physical device output, real-time latency, or the behavior of
linked audio selection, automation or multiple simultaneous clips.

Run the isolated build with `--fenced --low-memory --serve --effects
--audio-probe` using `run-isolated-tauri-ipc.py`. Then run
`run-mounted-inspector-probe.py <built-test-executable> --audio`.
