# Paused audio-only source clock loses the seek position

**Defective in the tested audio-only path.** The [mounted Source Monitor run](source-mounted-range.log) uses a generated one-second 48 kHz WAV at 25 fps. A Shift+Right step returns 400 ms from the registered native command. The next status response returns 0 ms while paused. A second Shift+Right returns 400 ms again, where 800 ms is expected. The UI accepts the status position. The run uses a loopback Tauri MockRuntime adapter and no physical audio device.

The same run marks In at 0 and Out at 400 before the next poll, verifies both review values in the native project and reopened file, and inserts the selection. The local, native and reopened clips agree on the 0–400 ms source and timeline windows. The harness observes the mounted UI projection and invokes the actual Out button before the next poll to make this timing deterministic. It does not establish physical playback or presentation.

## First incorrect boundary

`commands/source_monitor.rs::octavius_source_step_frame` computes the new position from `audio_only_snapshot`, seeks, and returns the computed position. `commands/source_stream.rs::octavius_source_status` instead obtains the position from `source_audio_playhead`. In `commands/source_audio.rs`, this calls `clock_playhead_ms`, which returns `None` unless the device is playing with a recent clock. Both the status path and `audio_only_snapshot` substitute zero for `None`. The paused seek position is therefore absent from the status contract and from the next relative step's starting point. The observed step response is correct; the following status is the first incorrect boundary.

## Correction specification

Keep an authoritative paused source position in the source-session owner. Update it on seek and step, and return it while paused or when no valid device clock exists. Use the device clock only when valid for the current session and playback generation. Fence status responses against session changes. Preserve the separation between the playback device clock and the editable source position.

Test repeated positive and negative steps, seek then pause, polling after a seek, both range marks, source switching and audio-device unavailability. Compare command response, subsequent status, UI position, persisted marks and inserted clip windows at the same source time. Verify real device playback separately.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --source-range`.
