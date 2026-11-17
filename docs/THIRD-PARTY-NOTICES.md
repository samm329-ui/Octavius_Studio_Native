# Third-party notices for the Transit audio workstation integration

This file documents the exact third-party source incorporated into the Octavius repository
to provide the dedicated audio workstation. It is the Octavius-side attribution entry required
by the integration plan. The full upstream attribution file is preserved at
[`rust/engine/vendor/transit/TRANSIT-ATTRIBUTION.md`](rust/engine/vendor/transit/TRANSIT-ATTRIBUTION.md) and the upstream notice at
[`rust/engine/vendor/transit/TRANSIT-NOTICE.md`](rust/engine/vendor/transit/TRANSIT-NOTICE.md).

## Transit 0.7.2 (pinned snapshot)

- **Source**: `transit-main.zip` supplied to this repository as the pinned baseline.
  - Version: 0.7.2 (workspace `Cargo.toml`), edition 2024, rust-version 1.90, resolver 3.
  - Archive commit identifier: `e2d73d4f5d549fd268d0b83f5c2cf59012f8bae9`.
  - License: MIT OR Apache-2.0 ([`rust/engine/vendor/transit/TRANSIT-LICENSE-MIT`](rust/engine/vendor/transit/TRANSIT-LICENSE-MIT),
    [`rust/engine/vendor/transit/TRANSIT-LICENSE-APACHE`](rust/engine/vendor/transit/TRANSIT-LICENSE-APACHE)).
  - Upstream base: SoundCraft by storytold (<https://github.com/storytold/soundcraft>), MIT OR
    Apache-2.0.
- **Incorporated crates** (vendored under `rust/engine/vendor/transit/crates/transit-*`, compiled into the same native
  application; not launched as a separate application):
  `transit-time`, `transit-math`, `transit-rt`, `transit-audio-backend`, `transit-audio-io`,
  `transit-audio-wasapi`, `transit-audio-asio`, `transit-audio-jack` (Linux-only, not built by
  default), `transit-midi`, `transit-midi-io`, `transit-opus`, `transit-parametric-eq`,
  `transit-instrument-core`, `transit-sampler-core`, `transit-macro-osc`, `transit-resonator`,
  `transit-modal-voice`, `transit-random-sequencer`, `transit-texture`, `transit-granular`,
  `transit-modulator`, `transit-dsp`, `transit-model`, `transit-mix`, `transit-engine`,
  `transit-playback`, `transit-plugin-host`, `transit-clap-host`, `transit-vst3-host`,
  `transit-au-host` (macOS-only, mostly empty elsewhere), `transit-test-support`.
- **Not incorporated**: `transit-ui-studio`, `apps/transit`, `apps/transit-cli`,
  `transit-automation` (the MCP/control-server integration package - never used as the audio
  automation engine or as a bridge), `xtask`, `tools/audio-bench`, and the dev-only C++ oracle
  `transit-macro-osc-oracle` (deleted locally; it existed only for upstream null tests).
- **Local patches to adopted source** (all mechanical path renames for the `transit-*` directory
  layout, plus licensing-hygiene deletions; no algorithm or DSP behavior was modified):
  see [`TRANSIT_INTEGRATION.md`](TRANSIT_INTEGRATION.md#local-patches) for the exact list.

## Bundled firmware-derived material (Emilie Gillet / stmlib / eurorack, MIT)

The following adopted Transit crates are Rust ports of MIT-licensed firmware/stmlib material.
Their per-file notices are preserved in the vendored crates
(`rust/engine/vendor/transit/crates/transit-texture/LICENSE-THIRD-PARTY`, `rust/engine/vendor/transit/crates/transit-granular/LICENSE-THIRD-PARTY`,
`rust/engine/vendor/transit/crates/transit-modulator/LICENSE-THIRD-PARTY`, `rust/engine/vendor/transit/crates/transit-macro-osc/LICENSE-THIRD-PARTY`,
`rust/engine/vendor/transit/crates/transit-resonator/LICENSE-THIRD-PARTY`, `rust/engine/vendor/transit/crates/transit-modal-voice/LICENSE-THIRD-PARTY`,
`rust/engine/vendor/transit/crates/transit-random-sequencer/LICENSE-THIRD-PARTY`) and in the preserved upstream notice.

- Texture insert (`transit-texture`): Copyright 2017 Emilie Gillet (eurorack),
  Copyright 2012 Emilie Gillet (stmlib), written by transit from C++.
- Time Stretcher insert (`transit-granular`): Copyright 2014 Emilie Gillet (eurorack),
  Copyright 2012 Emilie Gillet (stmlib), written by transit from C++.
- Cross Modulator insert (`transit-modulator`): Copyright 2014 Emilie Gillet (eurorack),
  Copyright 2012 Emilie Gillet (stmlib), written by transit from C++.
- Macro Oscillator instrument (`transit-macro-osc`): port of Emilie Gillet's macro oscillator
  firmware via Oliver Rockstedt's Rust port (sourcebox/mi-plaits-dsp-rs); Copyright 2016
  Emilie Gillet (eurorack), Copyright 2012 Emilie Gillet (stmlib), (c) 2022 Oliver Rockstedt.
- Resonator instrument (`transit-resonator`), Modal Voice instrument (`transit-modal-voice`),
  Random Sequencer MIDI effect (`transit-random-sequencer`): same lineage; Copyright 2014/2015
  Emilie Gillet (eurorack), Copyright 2012 Emilie Gillet (stmlib).

## libopus 1.6.1 (BSD 3-clause) - `transit-opus`

- Used for Opus encode/decode in `transit-audio-io`. Vendored, unchanged, built from source
  (`rust/engine/vendor/transit/crates/transit-opus/vendor`, `rust/engine/vendor/transit/crates/transit-opus/LICENSE-THIRD-PARTY`).
- Copyright Xiph.Org, Skype Limited, Octasic, Jean-Marc Valin, Timothy B. Terriberry, CSIRO,
  Gregory Maxwell, Mark Borgerding, Erik de Castro Lopo, Mozilla, Amazon.
- Redistribution in source and binary form is permitted under the BSD-3-clause terms reproduced
  in the license file noted above. No endorsement by copyright holders is implied.

## cpal fork (Apache-2.0)

- `rust/engine/vendor/transit/crates/cpal` is vendored, unmodified, from `https://github.com/derekmwright/cpal` at pinned
  revision `31b5dd4d0bcd4b38924cea42e991dbae87f84479` ("Reviewed WASAPI lifetime", upstream PR
  #1406; fork-only worker observation and signed timestamp fixes). License: Apache-2.0
  (`rust/engine/vendor/transit/crates/cpal/LICENSE`). It is a drop-in replacement for crates.io `cpal` 0.16.0 and is wired
  in through `[patch.crates-io]` in both `rust/engine/Cargo.toml` and
  `apps/desktop/src-tauri/Cargo.toml` (cargo's patch tables are workspace-scoped, so both
  workspaces must declare it).
- Rationale and upstream status are documented in ADR 0046 of the Transit snapshot
  (`docs/adr/0046-retire-cpal-from-windows-builds.md`), which deprecates cpal for Windows audio
  in favor of the native WASAPI/ASIO backends (`transit-audio-wasapi`, `transit-audio-asio`).

## craft-docpath (MIT OR Apache-2.0)

- `rust/engine/vendor/transit/crates/craft-docpath` is vendored, unmodified except for un-inherited workspace metadata,
  from `https://github.com/storytold/craft-libs` at pinned revision
  `82a24b006eefa036b43c09a67fb9a3fbd17ffe63` (`rust/engine/vendor/transit/crates/craft-docpath`).
  License: MIT OR Apache-2.0 (`rust/engine/vendor/transit/crates/craft-docpath/LICENSE-MIT` / `LICENSE-APACHE` upstream;
  licenses are preserved by the upstream repository's `licenses/` layout and by
  `rust/engine/vendor/transit/TRANSIT-LICENSE-*` for the vendored Transit tree).
- Used by `transit-engine` for stored-path containment ("which paths stored in a session may be
  opened").

## OpenDaw

OpenDaw (GPLv3) is **not** incorporated, linked, referenced as a dependency, or used as a source.
It was considered and rejected during planning as licence-incompatible with this product.
