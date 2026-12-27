# Inspector geometry and time controls

The [mounted run](inspector-geometry-tail.log) exercises the production
inspector and dispatch facade through Tauri MockRuntime. The native test
persists and reloads the project after each command and evaluates the clip
at 1000 and 2100 ms. The synthetic source supplies a media reference for
time evaluation. It does not supply rendered pixels.

| Control | Native and reopened result | Evaluated result |
| --- | --- | --- |
| Opacity | 60% becomes transform opacity 0.6 | 0.6 |
| Crop left, right, top, bottom | 10%, 15%, 5%, 20% | 0.10, 0.15, 0.05, 0.20 |
| Speed | 200%, display 0–2350 ms, trim 0–4700 ms | Source 2000 ms at timeline 1000 ms |
| Frame Blending | frameBlending retained | Pixel interpolation remains unverified |

## Partial speed edit

The speed handler first dispatches the new `timeRemap` and then a
`TRIM_CLIP` with the recomputed display duration. The harness rejects
the second command before native dispatch. At 250%, the native and
reopened clip retain the old 2350 ms display duration. The corresponding
duration for the 4700 ms source range is 1880 ms. At 2100 ms the evaluator
returns source 4700 ms, the trim endpoint, while the clip is still present.
The local store also retains the new speed and old duration.

Give the speed and duration change one native transaction. Compute both
from the same clip revision and validate overlap and linked-clip rules
before committing. Test rejection, undo, redo and save/reopen with
speed changes near transitions. Verify the resulting displayed frames
under the declared endpoint policy.

The test injects a transport failure. It establishes the behavior under
that interleaving and does not measure its frequency in the desktop app.
The [adjustment reload finding](ADJUSTMENT_RELOAD_FINDING.md) covers a
separate hydration failure in the same panel.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --effects`.
