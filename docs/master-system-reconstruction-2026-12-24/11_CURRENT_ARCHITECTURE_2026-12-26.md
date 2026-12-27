# Current architecture — 2026-12-26

## Scope and provenance

The reconstruction uses base HEAD `a6db34f0fbff74739cf98d7d9320f0baf9b4978e`
on `production-readiness` plus the implementation changes present in the
working tree during this review. The file hashes in
`data/working-tree-evidence.json` identify the changed implementation and test
files. The model is a targeted update to the committed-HEAD reconstruction in
`10_UPDATE_2026-12-26.md`. The earlier audit reports and their historical
verdicts remain available.

| Measure | Committed-HEAD model | Current working-tree model |
| --- | ---: | ---: |
| Regions | 45 | 45 |
| Nodes | 602 | 610 |
| Edges | 656 | 669 |
| Confirmed / partial / declared-unused / gated / dead nodes | 571 / 14 / 7 / 6 / 4 | 578 / 15 / 7 / 6 / 4 |
| Source inventory files / lines | 3,666 / 1,624,430 | 3,671 / 1,625,765 |
| Registered Tauri commands | 296 | 296 |
| Commands mentioned / not mentioned in editor source | 228 / 68 | 228 / 68 |

## Audio transport and decoding

The desktop playback clock calls `follow_audio_session_readiness`. An unready
destination parks the audio session. While buffering, the shell calls
`request_preparation_at_ms` to update the worker's priority without
invalidating queued PCM or rebuilding the render plan. The session still owns
the bounded ring, device clock and device resampler. The legacy preview sink
is a separate fallback.

The shared decoder reconciles packet timestamps with source-frame positions.
It inserts silence for gaps beyond timestamp tolerance, trims overlapping
frames and rejects gaps exceeding 60 seconds. The FFmpeg path and desktop audio
extraction use the shared timestamp filter. Range decoding adds sample trimming.
The export mixer and source reader apply the same packet reconciliation.

## Waveform ownership and presentation

The shell owns persistent per-channel chunks keyed by source hash, range and
bucket count. The store uses a 512 MiB budget and version 2 keys. Large visible
requests may bypass full-file hashing and persistence to reduce first-paint
latency. The UI coalesces in-flight requests and draws signed extrema from
fixed source-time tiles. Overlap aggregation preserves extrema and weights RMS
by overlap. Missing tiles remain empty. The PCM fallback retains channels.

AAC waveform analysis prefers the existing FFmpeg range decoder for seek
consistency. A failed FFmpeg request can fall back to in-process decoding with
a warning. Exact seek parity on that fallback remains unqualified
(`RISK-072`). The source-specific investigation is recorded in
`docs/implementation/audio-playback-waveform-investigation-2026-12-26/REPORT.md`.

## Text, fonts and rendering

The editor resolves requested family, weight and italic style against concrete
catalog faces. Browser loads use `FontFace` descriptors and deduplicate requests.
The picker uses available catalog faces when present. The export snapshot
collects base and per-word face requirements, prefers catalog assets and can
derive fallback URLs. Native font-store construction infers weight and style
from face names. Weight-only word overrides are not independently collected
by the browser and snapshot face-loading loops. Missing assets can also prevent
parity (`RISK-074`).

Text rendering remains within the existing evaluation and GPU texture path.
The feature-enabled production Skia path calls `requires_legacy_painter`
before returning. Unsupported animation, decoration and effect combinations
use the existing legacy painter. The text preset builder clears per-word box
and effect overrides. Legacy `boxBlur` remains serialized and the current
caption-box glass mode is a tint. Native backdrop blur remains unimplemented.

## Verification

- Regenerated the inventory, IPC surface and literal usage audit, model,
  traceability, coverage, technology map and HTML diagram. The tracked
  validator passed JSON parsing, unique IDs, edge endpoints, trace counts,
  embedded model equality and renderer syntax.
- Ran `node --import tsx --test tests/txt050-face-and-box-integrity.test.ts tests/waveform-signed-envelope.test.ts`
  from `apps/editor-ui`. Eight tests passed.
- The existing audio investigation records eight passing opt-in Rust probes
  using a local candidate source. The forced hold test established stale
  priority and recovery. The tested AAC range matched continuous analysis
  after the FFmpeg policy change. The candidate's identity relative to the
  affected user project remains unconfirmed.
- The audio investigation used headless probes. Physical Windows audio,
  actual video presentation timing, the affected project and full desktop
  restart remain unqualified. Full application typechecking was interrupted
  in that investigation. No new full Rust, Tauri or visual export build was
  run for this documentation update.

## Remaining boundaries

The earlier P0 independent legacy batch cancellation issue, disabled VCS
surface, advisory OAMR admission and incomplete integration qualification
remain recorded in the prior reports. Their verdicts were not re-tested here.
The new partial AAC policy node and risks `RISK-072` through `RISK-074` capture
the current fallback and qualification limits. Register entries
`DISC-040` through `DISC-042` describe the newly mapped relationships.

The literal IPC audit can miss dynamically constructed command names. The
coverage matrix assigns source areas to regions and records cited files; it
does not establish individual behavioral coverage of every file. The AST
graph counts in the earlier report were not regenerated for this update.
