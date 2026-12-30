# Object selection uses timeline time as source time

**Defective in the tested trimmed and moved clip.** The production object
selection overlay passes `playheadTime` as `timeMs` to
`octavius_mask_segment_frame`. The native command passes that value directly
to the source provider. The native scene's `clip_time_context` maps timeline
time to source time first.

The [native IPC probe](fenced-ipc-audit.rs) uses a clip starting at timeline
2000 ms with source trim 1500 ms. At timeline 2250 ms the scene requests
source 1750 ms. The selection command receives and decodes 2250 ms when
given the overlay's value. A disposable instrumentation hook records actual
decoded byte hashes. [The log](mask-source-time.log) shows distinct hashes
and decoded PTS 1720 and 2240 ms respectively. The cursor is warmed at zero
before the two forward requests. Both segmentation responses have identical
matte bytes in this fixture. This does not establish correct selection.

The first demonstrated mismatch is the time coordinate at the UI to
native request boundary. The native response does not identify the decoded
PTS or backend. The identical mattes are a separate limitation of the
default segmentation route under this fixture. See
[the fallback investigation](MASK_FALLBACK_FINDING.md). The test does
not qualify a loaded neural model, reverse or variable-speed clips, the
overlay's final display, or export.

Use the authoritative evaluated source time for the selected clip and
return the actual decoded PTS, source identity and model identity with
the matte. Reject decoding failures before inference. The current command
can retain its placeholder buffer after a failed decode. In the cold
fixture, the streaming provider reported a failed seek in the independent
decoder probe and the command returned a matte without a decoded-frame
capture. Keep that failure distinct from the time-coordinate mismatch.
Fence asynchronous results against clip, project, frame and prompt generation
before displaying or storing them.

The [mounted overlay probe](mask-overlay-async.log) also delays a request
for clip a, switches to clip b, resolves the old response and presses
Enter. The production component displays the old success and dispatches
the three old contour points to b with an empty prompt list. The test
uses a controlled IPC response and records the dispatch call. Native
mutation and persistence are outside this mounted test. The request
counter advances on new segmentation requests, and the clip-change
effect clears prompts and the result without advancing that counter.
Clear and remove operations also need to invalidate pending requests.
Run `node docs/native-professional-qualification-2026-12-26/run-mask-overlay.cjs`
to repeat the headless component test.

Reproduce from the repository root with
`python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --audio-probe --mask-source-time`.
The runner builds a disposable mock-runtime shell, adds a read-only
decoded-frame capture to its command, and generates a moving-subject
FFV1 fixture. Application source remains unchanged.
