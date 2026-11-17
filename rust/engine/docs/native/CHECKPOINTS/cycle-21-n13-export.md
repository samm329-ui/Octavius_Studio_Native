# cycle-21 — N13 Render/export bridge closure

Status: **N13 COMPLETE** (binding-side; render-queue multi-job UI and
progress streaming stay documented N15 deferred seams — single-shot export
is wired end-to-end and file-verified).

Authority:
- frozen behavioral source: `D:\Octavius_Studio_Native\video-editor`
- native app: `D:\Octavius_Studio_Native\video-editor-native`
- native runtime: `D:\Octavius_Studio_Native\native-export-runtime`
- converter: `D:\Octavius_Studio_Native\typescript-to-rust\ttr.cmd`

## 1. Source surfaces (measured, not remembered)

| Surface | Source | Native |
|---|---|---|
| Queue/progress state | `native-export-setup-modal.tsx`, `render-queue-panel.tsx`, `download-progress-modal.tsx` | `octavius_app::export_manager::{ExportStatus, ExportJob}` (Idle/Queued/Running/Done/Failed + progress_0_1 + range) |
| Export execution | `render/native-export-adapter.ts` (writeFrame+writeAudio+ffmpeg) | `octavius_playback::export_chain::{ExportConfig, export_project_to_mp4, encode_project_frames, ExportSummary}` over reused `ner-encoder/ner-muxer/ner-audio` |
| Export trigger | navbar Export button | `Navbar export` callback → `MainWindow export()` → `bind_export` |
| Status projection | render-queue panel rows | `export-status` (`idle/running/done/failed`) + `export-output` (path or error) window properties |

## 2. TTR attempts and adaptations

TTR did not apply: the wired sources are React components (`setup-modal`,
`queue-panel`, `progress-modal`) and the adapter is import-coupled. The
ports are contract-level:
- Queue/progress state shape → `export_manager.rs` (already closed).
- Adapter execution → `export_chain.rs`: per-frame RGBA via native
  `render_monitor` (full `ProjectState` path — effects/transitions/text/
  masks/Lumetri/keyframes through `ner-evaluation`) at production canvas,
  audio via N10 `project_to_audio_snapshot → ner_audio::AudioMixer`,
  mux via `Mp4Muxer::mux` (streaming rawvideo→libx264 + AAC, `ColorRange::Full`).

## 3. Native implementation (one behavior, one authority)

Playback:
- `rust/engine/crates/octavius-playback/src/export_chain.rs` (3 tests) —
  `ExportConfig { output, fps, width?, height? }` (canvas defaults to
  `scene_canvas`, min 2px); frame loop `0..total_frames` at
  `t = i*1000/fps` through `render_monitor_with_providers` with RGBA
  size normalization to the encoder contract; audio mixed in-memory and
  passed as samples to the muxer (a sibling `.mix.wav` is also written
  for diagnostics); `ExportSummary { output, frame_count,
  audio_sample_count, width, height, fps }`. `encode_project_frames`
  dry-runs render+encode without ffmpeg.
- Deps added: `ner-encoder`, `ner-muxer` (workspace path deps, never
  forked).

Shell:
- `ui/main.slint` — `callback export()`, `export-status/export-output/
  export-output-path` properties; `Navbar export => root.export()`.
- `apps/desktop/src/lib.rs` — `export_output_path` (explicit property
  wins, else `<temp>/octavius-export/output.mp4`), `bind_export` (sets
  `running`, creates dirs, clones project, runs
  `export_project_to_mp4` at 30fps, sets `done`+path or `failed`+error).
- `apps/desktop/src/main.rs` — `bind_audio`, `bind_keyframe`, and
  `bind_export` now bound in the real app (previously only tests bound
  audio/keyframe panels — the callbacks were dead in production).
- `apps/desktop/tests/export_panel.rs` (1 test): ColorMatte clip,
  `export-output-path` → isolated temp file, `invoke_export`, asserts
  `done` + path echo + `len > 100` + `ftyp` box bytes.

## 4. Verification (this cycle, `-j 2`)

- `cargo test -p octavius-playback -j 2 --lib export_chain` — `3 passed`.
- `cargo test -p octavius-desktop -j 2 --test export_panel` — `1 passed`.
- ffprobe on the desk-test artifact: `h264, 1920x1080, 30/1, 0.267s,
  7726 bytes` (250ms clip → 8 frames, real file).
- `cargo check -p octavius-desktop -j 2` — green (warnings pre-existing).
- Playback lib total now 60 (was 57; +3 export_chain).

## 5. Explicit boundaries (not hidden)

- Render-queue multi-job UI + live progress streaming are N15 seams;
  `ExportJob.progress_0_1` is state-owned but the bridge runs single-shot
  synchronously (status flips idle→running→done/failed, no partial
  progress events).
- Export fps is fixed at 30 in the shell binding (config supports any
  fps; the panel exposes no fps control yet — N15).
- Provider map is empty in the shell export (same as monitor); N12 media
  providers flow through `render_monitor_with_providers` when present.
- Pre-existing `render::navbar_rail_and_media_icons_rasterize` 145≠900
  unchanged.

## 6. Cross-node links

- N13→N5: frame loop uses `project_to_state` duration + `scene_canvas`;
  clip order `(display.from,id)`.
- N13→N6/N7/N8/N9/N11: frames render through the full evaluation path
  (effects, transitions, text, Lumetri, masks, keyframed effect params) —
  the export sees exactly what the monitor shows (preview/export parity
  by construction, same `render_monitor` entry).
- N13→N10: audio via the N10 snapshot bridge + `AudioMixer`; mute/volume/
  fades honored.
- N13→N12: `asset_dir` resolution matches the N12 `runtime://sha256:`
  contract; persistence `ProjectFile` round-trips the exact `Project`
  the exporter consumes.

## 7. Worked example (re-runnable)

```bash
cargo test -p octavius-playback -j 2 --lib export_chain
cargo test -p octavius-desktop -j 2 --test export_panel
ffprobe -v error -show_entries format=duration,size -show_entries stream=codec_name,width,height,r_frame_rate -of default=noprint_wrappers=1 <out>.mp4
```
