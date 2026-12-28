# Native crate dependency map

Direct repository-local Cargo dependencies in normal and target-specific dependency tables. Optional edges are marked. This is a build dependency map, not a runtime call graph. Dev and build dependencies are excluded. Vendored dependencies outside the indexed crate directories are omitted.

| Crate | Local dependencies | Manifest |
|---|---|---|
| `craft-audio` | `craft-media`, `craft-xml` (optional) | [Cargo.toml](../../rust/engine/crates/craft-audio/Cargo.toml) |
| `craft-media` | None indexed | [Cargo.toml](../../rust/engine/crates/craft-media/Cargo.toml) |
| `craft-xml` | None indexed | [Cargo.toml](../../rust/engine/crates/craft-xml/Cargo.toml) |
| `ner-audio` | `ner-curves`, `ner-decoder`, `ner-protocol` | [Cargo.toml](../../rust/export/crates/audio/Cargo.toml) |
| `ner-color` | None indexed | [Cargo.toml](../../rust/export/crates/color/Cargo.toml) |
| `ner-curves` | None indexed | [Cargo.toml](../../rust/export/crates/curves/Cargo.toml) |
| `ner-curves-wasm` | `ner-curves` | [Cargo.toml](../../rust/export/crates/curves-wasm/Cargo.toml) |
| `ner-decoder` | `ner-color`, `ner-protocol` | [Cargo.toml](../../rust/export/crates/decoder/Cargo.toml) |
| `ner-effects` | None indexed | [Cargo.toml](../../rust/export/crates/effects/Cargo.toml) |
| `ner-encoder` | `ner-color`, `ner-protocol` | [Cargo.toml](../../rust/export/crates/encoder/Cargo.toml) |
| `ner-evaluation` | `ner-color`, `ner-curves`, `ner-effects`, `ner-forensic`, `ner-mask-intel`, `ner-protocol`, `ner-snapshot` | [Cargo.toml](../../rust/export/crates/evaluation/Cargo.toml) |
| `ner-forensic` | None indexed | [Cargo.toml](../../rust/export/crates/forensic/Cargo.toml) |
| `ner-gpu` | `ner-color`, `ner-decoder`, `ner-evaluation`, `ner-forensic`, `ner-mask-intel`, `ner-protocol`, `ner-render-graph` | [Cargo.toml](../../rust/export/crates/gpu/Cargo.toml) |
| `ner-mask-intel` | `ner-protocol` | [Cargo.toml](../../rust/export/crates/mask-intel/Cargo.toml) |
| `ner-muxer` | `ner-decoder`, `ner-encoder`, `ner-protocol` | [Cargo.toml](../../rust/export/crates/muxer/Cargo.toml) |
| `ner-preflight` | `ner-evaluation`, `ner-protocol`, `ner-snapshot` | [Cargo.toml](../../rust/export/crates/preflight/Cargo.toml) |
| `ner-protocol` | None indexed | [Cargo.toml](../../rust/export/crates/protocol/Cargo.toml) |
| `ner-render-graph` | `ner-evaluation`, `ner-mask-intel`, `ner-protocol` | [Cargo.toml](../../rust/export/crates/render-graph/Cargo.toml) |
| `ner-renderer` | `ner-color`, `ner-decoder`, `ner-effects`, `ner-evaluation`, `ner-forensic`, `ner-gpu`, `ner-mask-intel`, `ner-protocol`, `ner-render-graph`, `ner-snapshot` | [Cargo.toml](../../rust/export/crates/renderer/Cargo.toml) |
| `ner-runtime` | `ner-audio`, `ner-decoder`, `ner-encoder`, `ner-evaluation`, `ner-forensic`, `ner-gpu`, `ner-mask-intel`, `ner-muxer`, `ner-preflight`, `ner-protocol`, `ner-render-graph`, `ner-renderer`, `ner-snapshot` | [Cargo.toml](../../rust/export/crates/runtime/Cargo.toml) |
| `ner-snapshot` | `ner-curves`, `ner-protocol` | [Cargo.toml](../../rust/export/crates/snapshot/Cargo.toml) |
| `octavius-app` | `octavius-core`, `octavius-format`, `octavius-mds`, `octavius-media` | [Cargo.toml](../../rust/engine/crates/octavius-app/Cargo.toml) |
| `octavius-audio-lab-core` | `craft-audio`, `rnnoise`, `soundcraft-dsp` | [Cargo.toml](../../rust/engine/crates/octavius-audio-lab-core/Cargo.toml) |
| `octavius-captions` | None indexed | [Cargo.toml](../../rust/engine/crates/octavius-captions/Cargo.toml) |
| `octavius-clipping` | `octavius-core` | [Cargo.toml](../../rust/engine/crates/octavius-clipping/Cargo.toml) |
| `octavius-core` | `ner-curves`, `ner-snapshot` | [Cargo.toml](../../rust/engine/crates/octavius-core/Cargo.toml) |
| `octavius-format` | `octavius-core` | [Cargo.toml](../../rust/engine/crates/octavius-format/Cargo.toml) |
| `octavius-mds` | None indexed | [Cargo.toml](../../rust/export/crates/mds/Cargo.toml) |
| `octavius-media` | `ner-decoder` | [Cargo.toml](../../rust/engine/crates/octavius-media/Cargo.toml) |
| `octavius-playback` | `ner-audio`, `ner-decoder`, `ner-encoder`, `ner-evaluation`, `ner-mask-intel`, `ner-muxer`, `ner-protocol`, `ner-renderer`, `ner-snapshot`, `octavius-core`, `octavius-media` | [Cargo.toml](../../rust/engine/crates/octavius-playback/Cargo.toml) |
| `octavius-preview-cache` | `ner-decoder`, `ner-evaluation`, `ner-protocol`, `ner-snapshot`, `octavius-core`, `octavius-media` | [Cargo.toml](../../rust/engine/crates/octavius-preview-cache/Cargo.toml) |
| `octavius-tauri-shell` | `craft-audio`, `ner-audio`, `ner-decoder`, `ner-evaluation`, `ner-gpu`, `ner-mask-intel`, `ner-muxer`, `ner-protocol`, `ner-renderer`, `ner-runtime`, `octavius-app`, `octavius-audio-lab-core`, `octavius-captions`, `octavius-clipping`, `octavius-core`, `octavius-format`, `octavius-mds`, `octavius-media`, `octavius-playback`, `octavius-preview-cache`, `octavius-vcs` | [Cargo.toml](../../apps/desktop/src-tauri/Cargo.toml) |
| `octavius-vcs` | `octavius-core`, `octavius-format` | [Cargo.toml](../../rust/engine/crates/octavius-vcs/Cargo.toml) |
| `rnnoise` | None indexed | [Cargo.toml](../../rust/engine/crates/rnnoise/Cargo.toml) |
| `soundcraft-dsp` | None indexed | [Cargo.toml](../../rust/engine/crates/soundcraft-dsp/Cargo.toml) |
| `trimora-bootstrap` | None indexed | [Cargo.toml](../../rust/export/crates/bootstrap/Cargo.toml) |