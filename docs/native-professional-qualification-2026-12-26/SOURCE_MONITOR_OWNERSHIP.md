# Source Monitor session ownership

## Native stale-close reproduction

The [isolated Tauri mock run](source-open-close-native-ipc.log) opens two
audio-only assets from a generated WAV through the registered open command.
It then invokes the registered close command for stale session A. The
response is successful, the owner remains B and the audio session is absent.
The earlier [seeded test](source-close-native-ipc.log) also reproduced the
same disposal with a directly prepared session.
The test asserts this defective behavior. It never starts an audio device.
The fixture exercises the audio-only case. The video-handle variant and
overlapping asynchronous opens remain source-level findings.

## Delayed open response

The [store and native IPC run](source-panel-delayed-reply.log) opens A through
the production Source Monitor store and registered mock IPC. The loopback
adapter holds A's completed response, opens B and delivers B first, then
delivers A. The UI store ends with A active and session `source-1`, while
the native owner remains B, `source-2`. Both native opens succeeded.

This is a controlled response-delivery interleaving. It establishes the
store's stale-response behavior with real native commands. It does not
measure how often WebView2 delivers responses in this order, or qualify
the mounted Source Monitor, physical audio or displayed frames.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --source-panel`.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --source-close`
from the repository root. The shadow build adapts the command's Wry handle to
MockRuntime and leaves its body unchanged.

**Defective** `apps/desktop/src-tauri/src/commands/source_monitor.rs:241-265` checks the requested session before removing the current video handle, but calls `dispose_source_audio` regardless of whether the requested session matched. `commands/source_audio.rs:124-127` removes the single global audio session. Closing stale session A after B becomes current therefore keeps B's video handle and disposes B's audio. The UI can send closes without awaiting them in `panels/source-monitor/source-monitor-store.ts:217-228`. The interleaving follows directly from these operations. A desktop reproduction has not been run.

**Defective** `source_monitor.rs:196-213` waits for a blocking audio installation, then assigns `audio_session_id` without verifying the current video generation. `source_audio.rs:25-36` and the installation at line 120 replace the global session independently. Two overlapping opens can finish their audio creation in reverse order. The older completion can replace the newer audio and overwrite its owner ID. The native video handle and audio session can then refer to different assets. Open requests also await provider creation before taking the generation lock at lines 140-170, so request order alone does not determine installation order.

**Partial** `source-monitor-store.ts:157-205` applies an open response to the active UI without a request-generation check. Its polling response at lines 110-123 maps a returned position onto the then-active asset. Whether the user can trigger each ordering in the packaged application needs an interaction run.

## Correction specification

The Source Monitor session owner should own video and audio under one session identity and generation. Allocate a request generation before asynchronous preparation. Prepare outside the lock, then install only if the generation is still current. Dispose only the rejected preparation or the replaced session owned by that generation. Closing a stale session must leave the current session untouched. The UI should fence open, status and close results against the active request and project generation.

Exercise delayed A and fast B in both provider-open and audio-install phases, stale close after B, close during open, audio-only assets and failed audio installation. Verify the active asset, video, audio, clock and UI identity together. Keep the existing best-effort silent-video behavior explicit when audio preparation fails.
