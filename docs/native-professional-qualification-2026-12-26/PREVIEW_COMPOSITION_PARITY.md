# Matched CPU and GPU preview composition

**Confirmed for four identity-transform frames.** The production generic preview
renderer produced identical RGBA8 output on its CPU and GPU routes at frames
0, 30, 60 and 90 of a 640×360, 30 fps H.264 fixture. The independent FFmpeg
decode differs slightly from both routes.

| Frame | CPU/GPU mean absolute difference | CPU/reference | GPU/reference |
| --- | ---: | ---: | ---: |
| 0 | 0 | 1.499 | 1.499 |
| 30 | 0 | 1.567 | 1.567 |
| 60 | 0 | 1.616 | 1.616 |
| 90 | 0 | 1.653 | 1.653 |

Differences are averaged across all RGBA8 channels and pixels in 0–255 code
units. The CPU and GPU contexts use blocking acquisition, separate media
caches, the same project and font store, matching canvas and output geometry,
and GPU readback. The probe asserts the actual GPU backend. The reference
decodes the same file sequentially with FFmpeg. Color conversion differences
may contribute to the reference difference. The probe does not isolate them.

The [log](preview-composition-parity.log) establishes output parity for this
simple fixture. It does not capture individual upload or shader intermediates,
live nonblocking frame identity, the desktop presentation surface, effects,
alpha, HDR or other codecs. The [live memo finding](LIVE_FRAME_MEMO_IDENTITY.md)
shows a separate temporal identity failure under delayed live decoding.
The [fast preview trace](FAST_PREVIEW_FRAME_AGE.md) records returned source
timestamps on the production fast path.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --preview-composition`
from the repository root. The disposable native test build uses the current
source and installed GPU and GStreamer runtimes.
