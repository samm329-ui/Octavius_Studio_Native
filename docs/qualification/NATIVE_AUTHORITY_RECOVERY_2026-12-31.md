# Native authority recovery and qualification

## Implemented

The projection coordinator distinguishes pending, reconciled and failed reads. A committed fence is carried from native receipts through single and batch dispatch. A read must reach that fence before the UI accepts it. Failure blocks edits and saves, and Retry refresh reads native state without resubmitting the edit. Project switches discard old reads. A stalled read times out after 15 seconds.

Startup now keeps the editor closed while restoring the project. Unreadable storage, rejected sequence normalization and failed native hydration lead to a recovery screen. It offers retry, native file open and copying both stored values. Opening a replacement first preserves the current stored bytes, and refuses if a different recovery copy would be overwritten. Session guards cover the dispatch facade, autosave and native save commands. Media initialization runs only after restoration or explicit open.

AI animation and audio ducking edits now wait for native results. Browser acquisition retains its existing sequential progress and human-takeover workflow. Project mirroring groups folder, asset and upload changes into a native batch and waits for projection before placement. Selection, playhead, zoom, scroll and playback-rate calls remaining in AI tools are presentation or transport actions. They retain their existing drivers. Upload-store content actions now use the native dispatch facade, and caption preset application submits one batch.

## Resource and preview findings

The cold snapshot join previously waited up to three seconds even when a still render supplied a shorter budget. It now respects the caller's budget, including zero, and limits each sleep to the remaining time. The snapshot builder still clones the project while holding the Store lock on a miss. It already coalesces concurrent builds and serves the last valid snapshot. The native presentation path retains a GPU texture when the frame has one, while CPU-only tap frames require a compact copy. Changing these ownership rules needs measurements and GPU/device-lifetime validation. No throughput or memory improvement is claimed here.

## Desktop qualification

Use a disposable project with linked audio/video, captions, text, effects and transitions. Record hardware, driver, media codecs, resolution and build revision for each run.

1. Open, edit, undo/redo, save, close and reopen. Compare clip identity, keyframes, transitions and caption styles.
2. Play and scrub a multi-track sequence, including rapid seeks and edits during playback. Capture native presentation latency, dropped frames, CPU, GPU, memory and audio/video drift. Use `octavius_preview_diagnostics` and its bounded frame-latency statistics where available.
3. Compare native preview and exported frames at cuts, transitions and animated text/effects. Check audio duration, channel layout and synchronization in the exported file.
4. With a disposable storage profile, test corrupt session data and rejected native hydration. Confirm editing and save are blocked, both stored values survive, and opening a valid file restores editing. Test failed projection refresh and retry without repeating the edit.

These desktop checks remain outstanding. Store-probe and TypeScript tests do not establish window presentation, audio-device timing or export parity.
