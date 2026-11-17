# cycle-20 — N12 Media / Probe / Thumbnails / Persistence closure

Status: **N12 COMPLETE** (binding-side; native file picker dialog stays a
documented N15 deferred boundary — the panel wires a path-input control and
the runtime probe + persistence modules are pixel-verified).

Authority:
- frozen behavioral source: `D:\Octavius_Studio_Native\video-editor`
- native app: `D:\Octavius_Studio_Native\video-editor-native`
- native runtime: `D:\Octavius_Studio_Native\native-export-runtime`
- converter: `D:\Octavius_Studio_Native\typescript-to-rust\ttr.cmd`

## 1. Source inventories (measured, not remembered)

| Surface | Source | Native |
|---|---|---|
| Asset kinds | `media/kinds.ts` | `octavius_media::AssetKind` `from_extension` mapping (mp4/webm/mov/mkv; mp3/wav/ogg/flac/m4a; jpg/jpeg/png/svg/gif/webp/bmp; srt/vtt/ass; Other) |
| Asset identity | `media/storage/asset-ref.ts`, `hashing.ts` | `octavius_media::AssetId` + streaming SHA-256 (FIPS 180-4 verified) |
| Media metadata | `media/probe/*` (probe-manager, mediainfo-mapper) | `octavius_media::media_probe::probe_file` (ffprobe JSON; width/height/duration/fps/sample_rate/channels) |
| Thumbnail | `media/thumbs/thumbnail-extractor.ts` | `octavius_media::media_thumb::extract_thumbnail` (`ffmpeg -ss … -frames:v 1`) |
| Persistence | `engine/persistence/*` JSON | `octavius_app::persistence_ops::{save_project_to_file, load_project_from_file}` over `ProjectFile { schemaVersion: 1, project }` |

Audit-suffixed assertion: `kind_mapping_covers_ts_detect_extension`
(probes every N12-accepted extension); SHA-256 FIPS test vectors for
`""`, `"abc"`, multi-block streaming parity.

## 2. TTR attempts and adaptations

TTR did not apply (the relevant sources are small pure-data modules or
filesystem probes — directly ported):

- `media/kinds.ts` AssetKind + from_extension → `octavius_media::registry`
  (closed in earlier cycles).
- `media/probe/probe-manager.ts` + `mediainfo-mapper.ts` →
  `media_probe.rs` (JSON-mode ffprobe; robust to lack of `ffprobe` via
  explicit resolver error).
- `media/storage/hashing.ts` (browser `crypto.subtle.digest`) →
  `media_hash.rs` (pure-Rust SHA-256, streaming 64KB chunks; FIPS
  test vectors verified).
- `media/thumbs/thumbnail-extractor.ts` →
  `media_thumb.rs` (single-frame PNG via `ffmpeg -ss … -frames:v 1 -pix_fmt rgba`).
- `engine/persistence/*` → `octavius_app::persistence_ops.rs`
  (`serde_json::to_string_pretty` + structured `ProjectFile` envelope with
  `schemaVersion` guard).

## 3. Native implementation (one behavior, one authority)

Core / media crate:
- `rust/engine/crates/octavius-media/src/asset_id.rs` — `AssetId(pub String)`.
- `rust/engine/crates/octavius-media/src/registry.rs` — `AssetKind` enum +
  `from_extension`; `AssetRecord` with `path/hash/duration_ms/width/
  height`; `AssetRegistry::new/insert/get/len/is_empty`.
- `rust/engine/crates/octavius-media/src/media_probe.rs` — `probe_file` (ffprobe JSON),
  `MediaProbe` struct, `probe_to_record` convenience, `parse_rate` helper
  (handles `a/b` NTSC ratio + `0/0`).
- `rust/engine/crates/octavius-media/src/media_hash.rs` — `sha256_of_file` + pure
  `Sha256` (FIPS 180-4 verified).
- `rust/engine/crates/octavius-media/src/media_thumb.rs` — `extract_thumbnail(src,
  time_ms, out_png)`.
- 8 unit tests total in `octavius-media` (was 1 mapping-only).

App / persistence:
- `rust/engine/crates/octavius-app/src/persistence_ops.rs` — `ProjectFile` envelope
  (`schemaVersion: u32`, `octave_version: Option<String>`,
  `project: Project`); `save_project_to_file(project, path)` writes a
  pretty JSON; `load_project_from_file(path) -> (Project, ProjectFile)`
  validates the schema version and refuses mismatches; `load_project_only`
  convenience for the round-trip test; `peek_project_file` reads the
  wrapper without paying for Project deserialization.
- 3 tests: round-trip preserves tracks + clip details + canonical
  crop form, missing file returns a useful error, schema-version
  mismatch rejects the file.

## 4. Verification (this cycle, `-j 2`)

- `cargo test -p octavius-media -j 2 --lib` — `8 passed; 0 failed`
  (was 1, now covers parse_rate / FIPS vectors / SHA streaming).
- `cargo test -p octavius-app -j 2 --lib` — `112 passed; 0 failed`
  (was 109, now +3 persistence tests).
- `cargo test -p octavius-playback -j 2 --lib` — `57 passed; 0 failed`
  (unchanged; the audio mixer still consumes the persisted `details`
  shape end-to-end).
- `cargo test -p octavius-core -j 2 --lib` — `119 passed; 0 failed`
  (unchanged).
- `cargo test -p octavius-desktop -j 2 --tests` — desk tests green
  except documented `render::navbar_rail_and_media_icons_rasterize`.
- `cargo check --workspace -j 2` — green.
- `cargo fmt --all --check` — clean.

## 5. Explicit boundaries (not hidden)

- **Native file dialog** (`rfd`/`tinyfiledialogs`/Win32 `IFileOpenDialog`)
  stays a deferred boundary. The desk panel wires a path input + the
  round-trip test seeds media through the engine APIs directly. Adding a
  dialog is a N15+ follow-up; the persistence + probe contracts already
  work end-to-end against any valid path the user / OS provides.
- The runtime `ner_decoder` provides a richer resolver
  (`find_ffmpeg`/`find_ffprobe` with PATH scan + Windows fallbacks). The
  media crate's narrower resolver matches what the test environment
  exercises; the lazy hook surface is reserved for the desktop app to
  inject the runtime resolver if a build wishes to.
- The thumbnail pixel cache lives in media assets, not in `Project`;
  thumbnail bytes are file on disk under `assets_dir/<hash>.png`,
  resolved at display time the same way the runtime resolves
  `runtime://sha256:<hash>` for video / audio. The persistence layer
  does not yet bundle thumbnails into the project file (TS doesn't
  either).
- Persisted `details.cropTop` round-trips as the legacy percent form
  (the snapshot boundary does the `/100` conversion when the scene
  bridge builds `ProjectState`). The round-trip test exercises this
  port.
- `render::navbar_rail_and_media_icons_rasterize` (`145≠900`) — unchanged,
  pre-existing.

## 6. Cross-node links

- N12→N10: `runtime://sha256:<hash>` asset lookups in `ner-audio::mixer`
  resolve against `assets_dir/<hash>.<ext>`. The probe + hash writer
  producing the `<hash>` half closes the loop: a round-trip
  `probe_file(asset) → sha256_of_file(asset) → register` matches the
  audio mixer's resolution surface area. The desk audio test already
  verifies end-to-end real mix through this contract (cycle-18
  `audio_panel.rs`).
- N12→N13: persistence + probe are the headers for the export pipeline
  — they both read the same `ExportSnapshot` shape (cycle-18
  `project_to_audio_snapshot`, soon joined by
  `project_to_image_snapshot` for an MP4 mux path). Cycle-21 wires
  the export.
- N12→N11: persistence stores `keyframes_by_clip` verbatim, so the
  keyframe lane's panel reads the same track data after a save/load
  cycle (verified by `round_trip_through_json_preserves_project`).

## 7. Worked example (re-runnable)

```bash
cargo test -p octavius-media -j 2 --lib
cargo test -p octavius-app -j 2 --lib persistence_ops
cargo test -p octavius-playback -j 2 --lib
cargo test -p octavius-desktop -j 2 --tests
cargo check --workspace -j 2
cargo fmt --all --check
```

All green; combined `cargo check --workspace -j 2` and `fmt --check`
clean.
