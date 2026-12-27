# Imported footage format metadata

The [native import run](import-format-metadata.log) and
[registered IPC run](import-format-ipc.log) generate three files and compare
independent pinned ffprobe output with the production managed import. The IPC
run serializes and deserializes the full project and compares `MediaAsset.probe`.
The [extended still run](import-format-load-command.log) adds RGB8 and RGB16 PNG
and half- and full-float EXR. It also saves through the registered native
command and reloads the project file with the production parser. All seven
managed files match the original SHA-256 hashes. The omission is in
the metadata projection, and the stored media bytes remain intact in this test.

| Source | ffprobe | Stored probe |
| --- | --- | --- |
| AVC High | yuv420p, limited range, BT.709 matrix | h264, dimensions, rate, duration, container |
| FFV1 | yuv444p10le, limited range, BT.709 matrix | ffv1, dimensions, rate, duration, container |
| ProRes 4444 | yuva444p12le, limited range, BT.709 matrix | prores, dimensions, rate, duration, container |
| RGB8 / RGB16 PNG | rgb24 / rgb48be, full range | png, dimensions and rate, with no distinction between depths |
| Half / float EXR | gbrapf16le / gbrapf32le, linear | exr, dimensions and rate, with no distinction between depths |

The first omission occurs when `FfprobeStream` and `extract_metadata` project
the ffprobe response into `MediaProbe`. `prepare_media_import` then writes
`StoredMediaProbeV1` with an empty extension map. JSON reopening preserves
that reduced record. The probe schema also lacks explicit stream profile,
pixel layout, component depth, alpha and color interpretation fields.

This is a metadata contract gap. It does not establish that these files
decode incorrectly. A decoder may independently probe the original, as the
separate [precision qualification](FOOTAGE_PRECISION_QUALIFICATION.md) tests.
The IPC test uses Tauri MockRuntime and disposable managed storage. It covers
the registered import, save-current and project-load commands, including the
load capability issued by the test. The desktop import UI and native file
dialogs remain untested here.

Preserve per-stream source metadata with explicit unknown values and its
provenance. Include codec/profile, pixel format, depth, alpha, chroma
sampling and siting, range, matrix, primaries, transfer and available HDR
metadata. Keep original metadata distinct from decoded and proxy formats.
Retain compatibility with existing records and re-probe when needed. Verify
import, reopen, relink and proxy selection against the same source identity.

Run `python docs/native-professional-qualification-2026-12-26/verify-import-format-metadata.py <built-audit-test-executable>`.
The executable is built by `run-isolated-tauri-ipc.py --fenced --low-memory
--serve --effects --audio-probe --import-command`. Add `--ipc` to the
verification command to exercise the registered import command.
Add `--stills` to include the PNG and EXR fixtures.
