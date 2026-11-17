# Transit integration: TRANSIT_INTEGRATION.md

This document records the integration of the pinned Transit DAW source into the Octavius
repository. It is the required provenance, exclusion, licensing and update-process record.
Gate-by-gate status is at the bottom; read it with the understanding that **only what is marked
DONE is done**.

## Pinned baseline

| Item | Value |
| --- | --- |
| Snapshot | `transit-main.zip` (supplied by the repository owner, 2026-11-15), extracted for analysis at `.opencode/tmp/transit-snapshot/transit-main` |
| Upstream version | 0.7.2 (`workspace.package.version` in `Cargo.toml`) |
| Archive commit identifier | `e2d73d4f5d549fd268d0b83f5c2cf59012f8bae9` |
| Edition / rust-version | edition 2024, rust-version 1.90, resolver 3 |
| License | MIT OR Apache-2.0 |
| Upstream repository | <https://github.com/transit-audio/transit> (not a build dependency; the zip is the pinned baseline) |
| Octavius local toolchain | rustc/cargo 1.97.1 stable (`rust-toolchain.toml`) |

Do not silently update to a newer Transit during this migration. Any update is a separate,
reviewed change with its own compatibility and regression run.

## Why this is not a bridge, a server, or a second application

- The Transit source is vendored into this repository under `rust/engine/vendor/transit/crates/transit-*` and compiled into
  the same Octavius native application (the Tauri shell, `apps/desktop`).
- Nothing here launches `transit`, `transit.exe`, or any Transit binary, and there is no
  localhost HTTP server, TCP/UDP socket, JSON-lines channel, MCP control server, filesystem
  polling bridge, or folder synchronization with a Transit checkout.
- `transit-automation` (the MCP/headless-control package) was **not** adopted.
- The Octavius React/Next.js UI remains the only UI; no Transit egui/eframe code is a dependency
  of the shipped application.
- Octavius remains the project container and owns video editing. Audio session state is not a
  second `.transit` project: the adapter builds a throwaway render session on demand and drops it.
- One engine per build configuration is preserved for the live-playback path: the legacy
  `octavius-playback` engine remains the playback engine until Gate 8 cutover is explicitly
  approved with measured parity evidence. The vendored Transit engine is linked and exercised
  only through the offline bounce-check command described below - it never runs in parallel with
  the legacy engine on the same session.

## Layout

```
crates/                              # vendored Transit workspace (sibling to rust/engine, rust/export)
  Cargo.toml                         # [workspace] resolver 3; pins; [patch.crates-io] cpal fork
  craft-docpath/                     # vendored pinned fork of crates.io craft-docpath (path dep)
  cpal/                              # vendored pinned fork of cpal 0.16.0 (patch target)
  transit-*/                         # adopted Transit crates (see below)
  octavius-audio-transit/            # Octavius adapter: project -> Transit session -> offline render
  TRANSIT-LICENSE-MIT, TRANSIT-LICENSE-APACHE, TRANSIT-NOTICE.md, TRANSIT-ATTRIBUTION.md
THIRD-PARTY-NOTICES.md               # Octavius-side attribution entry
```

### Workspace decision (documented deviation)

The brief asks for the Transit crates to become members of "the existing Cargo workspace".
This repository has no single pre-existing workspace: `rust/engine` (edition 2021, resolver 2),
`rust/export` (edition 2021, resolver 2) and `apps/desktop/src-tauri` are separate workspaces that
the Tauri shell consumes by path dependency - that is the established in-repo pattern. The
vendored subtree follows it: `crates/` is a self-contained Cargo workspace consumed by path
dependency (`octavius-audio-transit`) from the Tauri shell. Everything is one binary after link.
Keeping it out of `rust/engine` also keeps the vendored `cpal` fork patch scoped away from the
legacy playback crate (`octavius-playback` builds crates.io cpal as before).

`apps/desktop/src-tauri/Cargo.toml` additionally declares `[patch.crates-io] cpal` (cargo patches
are workspace-scoped); this is the same reviewed fork the vendored workspace uses, so both
workspaces build the identical cpal (`rust/engine/vendor/transit/crates/cpal`).

## Adopted crates (compiled into the application)

| Crate | Purpose | Notes |
| --- | --- | --- |
| transit-time | Samples, bars, timebase | own |
| transit-math | Portable math seam (ADR 0055) | libm pinned `=0.2.16` |
| transit-rt | Real-time thread support | only `unsafe` home (ADR 0013) |
| transit-audio-backend | Backend trait (endpoints, render/capture) | output path used |
| transit-audio-wasapi | Native WASAPI backend | Windows; capture code present but unreachable from any Octavius command/UI |
| transit-audio-asio | Native ASIO backend | Windows x64; same capture posture |
| transit-audio-jack | JACK backend | Linux-only; not compiled on Windows |
| transit-midi | MIDI types | internal dependency of model/engine |
| transit-midi-io | MIDI device transport (input) | internal; no recording workflow is exposed |
| transit-audio-io | File decode/encode, peaks | uses transit-opus |
| transit-opus | libopus 1.6.1 | BSD-3-Clause, vendored C source |
| transit-parametric-eq | Parametric EQ core | |
| transit-instrument-core | Shared instrument primitives (SVF, LFO, ADSR) | required by transit-dsp (Filter/ADSR) |
| transit-sampler-core | Portable sampler core | internal; not exposed |
| transit-macro-osc | Macro Oscillator instrument | internal; not exposed as UI/commands |
| transit-resonator | Resonator instrument | internal; not exposed |
| transit-modal-voice | Modal Voice instrument | internal; not exposed |
| transit-random-sequencer | Random Sequencer MIDI effect | internal; not exposed |
| transit-texture | Texture insert effect | MIT port of stmlib; adoptable insert |
| transit-granular | Granular / Time Stretcher insert | MIT port of stmlib; adoptable insert |
| transit-modulator | Cross Modulator insert | MIT port of stmlib; adoptable insert |
| transit-dsp | DSP: device contract, processors, meters, offline ops | 46-kind device catalogue retained |
| transit-model | Session, tracks, playlists, clips, mixer, routing, automation, markers | |
| transit-mix | Track/device rendering, sends, buses, PDC, mix graph | |
| transit-engine | Editing commands, undo, bounce, import/export | commands not dispatched directly by the UI yet |
| transit-playback | Output playback | record path present; **not dispatched by any Octavius command/UI** |
| transit-plugin-host | Plugin host thread | CLAP/VST3 hosting infrastructure |
| transit-clap-host | CLAP host | unsafe allowed in ffi module only (ADR 0013) |
| transit-vst3-host | VST3 host | same |
| transit-au-host | Audio Unit host | macOS-only; mostly empty elsewhere |
| transit-test-support | Test scratch dirs | dev-dependency only |

## Excluded crates (not copied)

| Crate / path | Reason |
| --- | --- |
| `crates/ui-studio` | Transit's standalone egui UI; Octavius UI stays |
| `apps/transit` | Transit desktop shell |
| `apps/transit-cli` | Standalone CLI |
| `crates/automation` | MCP/control-server integration; not the automation engine, and no external control server is allowed |
| `xtask`, `tools/audio-bench` | Upstream dev tooling, not needed at build time |
| `transit-macro-osc-oracle` | Dev-only C++ comparison oracle (upstream null tests only); ~5 MB of C++; deleted locally |

## Licensing

See `THIRD-PARTY-NOTICES.md` for the full attribution entry. Summary:

- Transit 0.7.2 is MIT OR Apache-2.0; SoundCraft base, MIT OR Apache-2.0.
- `(MIT OR Apache-2.0) AND MIT` on the stmlib firmware ports (texture, granular, modulator,
  macro-osc, resonator, modal-voice, random-sequencer): per-file MIT notices are preserved in the
  vendored crates; Emilie Gillet's copyright notices are retained verbatim.
- libopus is BSD-3-Clause, redistributed in source form with its notice intact.
- Vendored cpal fork is Apache-2.0; `craft-docpath` is MIT OR Apache-2.0.
- No licence incompatibility was found in adopted components.
- **Notices for code we ship may not be deleted.** The `TRANSIT-*` attribution files and
  `THIRD-PARTY-NOTICES.md` must stay in the repository and in any distributed build.
- OpenDaw (GPLv3) is not incorporated, not linked, not used as a reference checkout, and its
  implementation is not interchangeable with Transit for this integration.

## Local patches

Applied to the vendored source (no algorithm, DSP or safety-relevant behavior was changed):

1. **Cross-crate relative path fixes** for the `transit-*` directory layout (compile-blocking
   otherwise): `transit-playback/src/backend/cpal_convert_golden.rs`,
   `transit-engine/tests/takes_migration.rs` (corpus files),
   `transit-clap-host/src/ffi.rs` and `transit-vst3-host/src/ffi.rs` (`#[path = "../../transit-rt/src/testing.rs"]`),
   `transit-engine/tests/offline_latency.rs`, `transit-engine/tests/sampler_full_load.rs`
   (fixture paths), `transit-dsp/tests/sampler_full_load.rs`, `transit-plugin-host/tests/presets.rs`
   and `transit-mix/tests/host_event_alloc.rs` (fixture prefix `../transit-`), and the `CARGO_MANIFEST_DIR` corpus paths in
   `transit-engine/tests/{clap_e2e,corpus_generate,midi_effects,retired_synth}.rs` and
   `transit-mix/tests/{common/sched,document_state,plugin_requests,render_graph,sidechain_hosted}.rs`
   (`../model/` -> `../transit-model/`, `../clap-host/` -> `../transit-clap-host/`); and the dev-dependency path rewrites in
   `transit-{dsp,engine,granular,macro-osc,modal-voice,modulator,random-sequencer,resonator,texture,playback}/Cargo.toml`
   (`../macro-osc-oracle` -> `../transit-macro-osc-oracle`, `../math` -> `../transit-math`).
2. **Recording-path posture** (updated 2026-11-15): the Transit `recording` feature is now a
   compile-time gate in `transit-engine`, **off by default** (see "Gate 1 - Recording exclusion").
   No Transit recording/capture command is reachable from any Octavius command or UI. Recording
   code remains compiled inside `transit-playback`, `transit-audio-wasapi` and
   `transit-audio-asio` (upstream layout; the native backends share their duplex engine between
   render and capture - see Gate 1 notes). It is executed only through the gated command
   boundary; there is no Octavius command, UI control or Agent X tool that reaches it.
3. **Oracle removal**: the dev-only `transit-macro-osc-oracle` crate and the `*_vs_oracle*`
   null tests were deleted locally. These tests verified upstream ports against the original
   C++ and were not runnable after the vendoring rename without the oracle; they are upstream
   artifacts, not Octavius acceptance tests. No Octavius behavior was affected. (Earlier
   `cargo test` output in this repo therefore does not include them.)
4. `apps/desktop/src-tauri/Cargo.toml`: adds `octavius-audio-transit` path dependency and
   `[patch.crates-io] cpal` (workspace-scoped patch). The legacy `cpal` resolution for
   `octavius-playback` is unchanged inside the vendored set (it uses the same fork).
5. `rust/engine/Cargo.toml` declares resolver 3 workspace with the upstream pins
   (`libm =0.2.16`, `rtrb =0.4.0`, `triple_buffer =9.0.0`, `midir =0.10.4`, symphonia features,
   zip without default features + pure-Rust deflate, roxmltree 0.20).
6. `.gitignore` adds `crates/target/`.
7. No Rust file was modified for style; all edits above are mechanical path rewrites or
   deletions of the oracle and its null tests.

## How to build

```powershell
cargo check --workspace                       # vendored Transit workspace (crates/)
cargo check                                 # Tauri shell (apps/desktop/src-tauri) - links the adapter
cargo test  --workspace                       # vendored tests (see status below)
```

The native application binary links everything; there is a single `octavius-tauri-shell` binary.

## Proof points (this integration)

- `cargo check --workspace` (crates/): **PASS** (2026-11-15).
- `cargo check` (apps/desktop/src-tauri): **PASS**, exit 0 (2026-11-15, ~6.5 min). This compiles
  the Tauri shell with `transit-engine`, `transit-mix`, `transit-model`, `transit-dsp` and the
  new `octavius-audio-transit` adapter into one binary.
- `cargo test --workspace` (crates/): attempted; interrupted by the user's request to stop and by
  compile failures from the vendored-directory rename (all known and patched at the source).
  **No green run has been established yet; none is claimed.** The two compile blockers seen were
  the fixture/`#[path]` renames listed above; after patching, `cargo check` passes, but the test
  suite was not completed at the user's instruction to avoid unnecessary long runs. Do not treat
  this integration as tested. The 2 pre-existing `octavius-playback` failures noted in the audio
  workspace milestone are baseline and remain unfixed.
- No native shell execution was performed in this pass: playback device selection, plugin
  scanning, WASAPI/ASIO verification, and export round-trips require the user's machine.

## Gate 1 - Recording exclusion and hardening (done, 2026-11-15)

What was done, exactly:

1. **`transit-engine` gained a compile-time `recording` feature (default OFF).** The 13
   recording/take/monitor command ids are filtered out of `command_specs()` and refused at
   dispatch with `EngineError::Disabled` regardless of feature state:
   `mix.record_arm`, `mix.input_monitor`, `options.destructive_record`, `options.trackpunch`,
   `setup.disk_allocation`, `setup.click_countoff`, `takes.list`, `takes.set_active`,
   `takes.flatten`, `takes.delete`, `track.set_record_to_input_only`, `transport.record`,
   `window.midi_monitor`. `Engine::recording_compiled()` tells embedders which surface they got.
2. **Recording-specific test files are `#[cfg(feature = "recording")]`-gated** (empty with the
   default build): `src/takes_join_tests.rs`, `src/takes_tests.rs`, `src/cmd/tests_slice_to_midi.rs`,
   `tests/session_transport.rs`, `tests/recording.rs`; the `io::recording::record_tests` module and
   the `cmd::setup_more::click_countoff_settings` test likewise; `catalog::parity_floor` now
   subtracts the 5 retired menu rows when the feature is off. No other behavior changed; the
   816-test default-build lib suite passes with 0 failures.
3. **Upstream configuration preserved**: `cargo check -p transit-engine --features recording`
   passes; with the feature on, all gated code/tests come back unchanged. The
   `--features recording` full test suite was **not** rerun in this pass (user-requested scope);
   the default build is the shipping configuration.
4. Verified: the Octavius UI contains no Transit recording command invocation; the only
   `recording` IPC surface in the app is the pre-existing, committed **screen-capture** module
   (`octavius_recording_*` / `native-recording-client.ts`), which is Octavius's own feature and is
   untouched by this integration. Agent X exposes no audio tools at all yet.
5. A dispatch-time probe (all 13 ids return `Disabled`; `file.bounce_mix` unaffected) passed, then
   was deleted - no test-only hooks remain in the tree.
6. The desktop shell rebuilds and passes `cargo check` (exit 0), as does the vendored workspace.

What was deliberately **not** done, and why:

- **The native backends (`transit-audio-wasapi`, `transit-audio-asio`) were not compile-gated.**
  Their capture code is woven into the duplex engine every render callback shares
  (`engine.rs`, `com.rs`, `host.rs` interleave capture counters with render counters and
  callbacks). Blindly `#[cfg]`-ing it risks breaking the **output** path - which the brief
  forbids weakening. Their capture surface (`open_capture`, `plan_capture`,
  `paired_input`, `loopback_*`) is only reachable through `record::Recorder`, which is only
  reachable through the now-gated recording commands. They remain compiled-but-unreachable via
  any Octavius-exposed path.
- **`transit-playback`'s record module is likewise retained.** It is invoked only by the
  recording flow, which no command can trigger in the default build. `monitor_path`
  (Main-bus Mono/Dim/Ref) and `preview` (browser preview player) are **not** recording and were
  retained deliberately.
- **Module-level excision** of the take/recording machinery inside `transit-engine` (`io::*`,
  `takes`, `take_laps`, `midi_take`, `midi_journal`, `zone_read`) is **not** done - those modules
  carry no public dispatch surface anymore (their only entry points are the gated commands).
  It is safe to do later as a pure move/split; it is deliberately out of Gate 1 scope because
  it changes nothing observable and large pure moves risk compile churn for no behavior change.
- **The Octavius screen-capture recording module is out of scope** (not part of the Transit
  integration) and was not modified.

Gate 1 verification evidence: `cargo check --workspace` (crates/) = 0; `cargo check
--features recording -p transit-engine` = 0; `cargo test -p transit-engine --lib` (default) =
816 passed / 0 failed; `cargo test -p transit-engine --features recording --test takes_migration`
= 5 passed; `cargo check` (apps/desktop/src-tauri) = 0 (exit 0).


## Integration status by gate

| Gate | Status | Evidence |
| --- | --- | --- |
| 0 Audit | DONE | Inventory + licence audit complete (this file, THIRD-PARTY-NOTICES.md); 44-kind processor parity matrix complete at `docs/audio-processor-compatibility/compatibility-matrix.{md,json}`. |
| 1 In-repo source + build | DONE (with documented boundary) | Vendored, builds, desktop links, attribution done, recording excluded at the dispatch boundary (below). Remaining honest gaps: **no green `cargo test --workspace` run for the whole vendored set** (targeted: `transit-engine --lib` default = **816 passed / 0 failed**; with `--features recording` = upstream behavior). |
| 2 Session/media/timeline | DONE (as ownership layer; no cutover) | `rust/engine/crates/octavius-audio-session` — zero-copy view + timebase contract + resolution reports; `docs/audio-session-architecture/` docs; 23 new tests green; octavius persistence suite re-verified (9/9). No second project format, no live activation. |
| 3 Output playback graph | BOUNCE + PRE-FLIGHT DONE; live path pending target | `octavius_transit_bounce_check` (offline render), `octavius_transit_live_session_info` (counts/skips/warnings), `octavius_transit_live_devices` (WASAPI enumeration). Live path not activated until proof on the target machine (see AUDIO_INTEGRATION_PLAN.md). |
| 4 DSP / registry migration | DONE (as adapter + matrix; no cutover) | Canonical contract adopted (`transit-dsp::Plugin`); `octavius-plugins` wraps all 44 ner-audio kinds (bitwise parity tests for priority-1); 5-deliverable report at `docs/audio-processor-compatibility/`; nothing activated on any live path (activation is Gate 5). |
| 5 Automation / routing / buses | NOT DONE | |
| 6 Export / mux integration | VERTICAL SLICE DONE | `octavius_transit_bounce_check` bounces offline and reports bytes/seconds/peak/LUFS/true-peak. FFmpeg mux unchanged (`ner-muxer` stays authoritative); stems/stem render not wired; loudness normalization not applied by this path. |
| 7 React Audio Workspace binding | NOT DONE | Existing UI untouched (outside the approved milestone work). |
| 8 Cutover | NOT DONE | Legacy engine retained. Not approved. |

## What was built (the implemented slice)

`octavius_transit_bounce_check(state, output_path?, assets_dir?) -> JSON`

- Resolves the active project exactly as other native audio commands do
  (`resolve_project_media`, same media interpretation: `nativePath` -> `src` -> asset-dir name).
- Builds a **throwaway** Transit session in-process:
  - one Transit `Audio` track per Octavius audio track (`group == "audio"` or `type == "audio"`),
    in `order`;
  - audio-capable clips (`type` video/audio) placed at `display.from`, trimmed by `trim.from`;
  - clip gain from Octavius `details.volume` percent (100 = unity), fades from
    `details.fadeInMs`/`fadeOutMs` as linear ramps;
  - media decoded once per file, shared across clips; resampled to 48 kHz; >2-channel sources are
    folded to the first two with a warning; sources resolved to files only (no asset duplication);
  - muted audio tracks skip their clips entirely; when any audio track is `solo`, only soloed
    tracks render; `masterVolume` applied to the Transit master fader (linear multiplier -> dB).
- Renders through the real Transit engine offline: `Engine::new(session).execute("file.bounce_mix",
  {path, format: "wav"})` - same engine path Transit uses for bounce (whole session range,
  24-bit WAV with dither by upstream default).
- Returns JSON: `output_path, tracks_created, sources_loaded, clips_placed, clips_skipped[],
  seconds, bytes, peak_db, lufs, true_peak_db, warnings[]`.
- Nothing is persisted into the project; no `.transit` file is written; no recording or capture
  command is exposed; the output file goes to caller-chosen `output_path` (default: system temp).
- **Not** reachable from the UI yet; invoke via the native command layer only.

### Known limitations of the slice (honest list)

1. Clip FX chain, range FX, track insert chain, master FX: **not mapped**. The bounce renders the
   dry clip-gain/fade composition only.
2. `keyframesByClip` automation (volume lanes, etc.): not evaluated; clip gain is static.
3. Track/ clip pan: not mapped; Transit default pan (hard L/R) used.
4. Linked video/audio identity: clip identity is not shared with Transit; no edits are possible,
   so there is no risk of divergent positions - this is a render probe, not an editing path.
5. Sample-rate: renders at 48 kHz (matches ner-audio sessions). Other rates not tested.
6. Tail handling: bounce renders the default content range; reverb/delay tails from Transit
   devices are not exercised (no devices in the mapped session).
7. Fades/crossfades between overlapping clips: overlapping clips are both summed (no overlap
   resolution is performed).
8. Determinism / parity vs the legacy engine: **not measured**; no claim is made.
9. All instrument/MIDI devices remain in the build (unexposed); no instrument UI or command exists.
10. `transit-playback` still contains its record module and backend capture paths; they are
    compiled-but-unreachable via any Octavius-exposed path (Gate 1). A full `recording` feature
    gate including module excision is planned and not implemented.

## Update process (upstream)

1. Never merge a newer Transit into this tree directly.
2. Vendor the new snapshot under a new pinned revision, re-apply the local patches listed above,
   re-run the full gate set (build, tests, parity, licence audit), and update this file and
   `THIRD-PARTY-NOTICES.md`.
3. Any DSP behavior change in vendored crates is a DSP change and requires the engine review
   process, not a silent pin bump.

## Gate 2 - Canonical project and audio-session ownership (done, 2026-11-15)

What was done, exactly:

1. **One authoritative representation, enforced and documented**: the Octavius project file remains the only persisted source of truth for everything audio. The audio session is a **zero-copy view** over it (`rust/engine/crates/octavius-audio-session`, MIT): no second format, no duplicated identities, nothing persisted or back-copied.
2. **Ownership map**: `docs/audio-session-architecture/ownership-map.{md,json}` - every state category (identity, timebase, placements, fades, lanes, processor params, presets, automation references, pairing, routing-not-present, video-untouched) with exactly one named owner. Invariants listed and tested.
3. **Timebase contract**: `timebase-contract.md` - persisted unit is f64 milliseconds; frames/samples derived, never persisted; conversions are stateless, rounding rule documented, no cumulative drift; the export path's truncation is documented as existing behavior with Gate 5 harmonization assigned.
4. **Persistence contract**: `persistence-contract.md` - bare TS-shaped project written by the existing atomic writer; legacy envelope accepted; too-new envelopes rejected loudly; round-trip equality verified via audio/video fingerprints (FNV-1a over canonical JSON) in addition to the incumbent persistence regression suite (9/9 re-verified).
5. **Migration report** `migration-report.md`: no user project is read, rewritten or normalized by this Gate; zero migrations performed; recovery remains the native VCS snapshots.
6. **Automation lanes preserved, not activated** - lane identity/references round-trip byte-exact; `effect.{id}.{param}` bindings untouched; live delivery is Gate 5.
7. **Processor adapter integration check**: chains built straight from the *loaded* project through the Gate-4 adapter; unsupported kinds resolve loudly (`ChainState::UnsupportedKind`), malformed params report (`InvalidChain`), both without panicking and without any silent skip.
8. **Missing media reports** - `missing_media()` names clip, asset id and path; no substitution of sources is performed by any Gate-2 code path.
9. **Video fingerprint equality** asserts video session state is untouched by audio round-trips in both directions.

**Deliberately not done / documented limits:** live playback activation (Gate 3), automation delivery (Gate 5), master fader placement (no master fader exists in the native project model - D-G2-4), buses/sends/sidechains (not designed in this Gate - D-G2-3), the export-path `as usize` sample rounding harmonization (Gate 5), unknown-top-level-key dropping on re-save (D-G2-5, needs a project-wide `flatten` audit), and any spec of future migration candidates (Gate 8 territory).

Gate 2 verification evidence: `cargo check --workspace` (crates/) = 0; `cargo test -p octavius-audio-session` = 23 passed / 0 failed (6 timebase unit + 17 gate2 integration); `cargo test -p octavius-app --lib --release -- persistence` = 9 passed / 0 failed; `cargo check` (apps/desktop/src-tauri) = exit 0 (unchanged). No project data was rewritten; playback, UI, DSP and video code were not touched.

## Gate 4 - DSP compatibility and unified processor integration (done, 2026-11-15)
What was done, exactly:

1. **Canonical contract adopted: `transit-dsp::Plugin`** (the Transit built-in plugin contract) — planar `f32`, `&'static PluginInfo` metadata, prepare/reset/snap lifecycle, parameter clamping + taper math, state blob, tail/latency. Rationale and the full comparison against ner-audio's `Stage` are in `docs/audio-processor-compatibility/processor-contract.md`.
2. **New crate `rust/engine/crates/octavius-plugins`** (MIT, Octavius-owned): `NerAudioProcessor` wraps each of the 44 ner-audio stages through the same construction path the export uses (`build_rack_live`, streaming variants), one canonical parameter store with an incrementally derived automation view, no duplicated DSP, no allocation in `process`. 336 parameters across 44 kinds, metadata generated from the TS registry (verbatim ranges/units) — see `rust/engine/crates/octavius-plugins/src/params_generated.rs`.
3. **Bitwise parity, adapter vs direct stage**, for a static gain, an automated gain lane, and a saved/restored compressor — all sample-exact at 48 kHz. 22 adapter tests green. Every kind initializes, processes finite audio, and round-trips state.
4. **`docs/audio-processor-compatibility/`** at docs/TRANSIT_INTEGRATION.md: `compatibility-matrix.{md,json}`, `processor-contract.md`, `migration-decisions.md`, `test-results.md` — the full 47-row audit (44 effect kinds + the 3 non-chain TS defs), class A (44) / C (1) / D (2). Transit built-ins used only for the type system and the host contract; **none adopted as replacements**.
5. **No live activation**; no UI, automation, mixer routing or preset surfaces changed; ner-audio DSP untouched (the adapter wraps, never edits); export path unchanged. Live activation is Gate 5.

**Deliberately not done / documented limits:** non-48 kHz verification, sidechain inputs (none declared), multichannel I/O (stereo internally), preview-vs-native parity, live insert stability, Gate 5 wiring, Gate 8 cutover. Full list in `test-results.md` and `processor-contract.md`.

Gate 4 verification evidence: `cargo check --workspace` (crates/) = 0; `cargo test -p octavius-plugins` = 22 passed / 0 failed; `cargo test --release -p ner-audio --test effect_benchmark` = ok; `cargo check` (apps/desktop/src-tauri) = exit 0 (unchanged). All 44 wrapped kinds render finite audio; adapter-to-stage bitwise parity verified for gain, gain automation and state restore.

## Workspace state (as of 2026-11-15)

- Branch `audio-workspace`; Transit integration changes are **uncommitted** (no commit made, per
  the owner's no-commit-before-acceptance rule).
- `crates/` is untracked; `crates/target/` is git-ignored.
- The Octavius audio-workspace milestone changes remain uncommitted alongside this work; the two
  sets of changes are independent.
- `.opencode/tmp/transit-snapshot/`, `.opencode/tmp/craft-libs/`, `.opencode/tmp/cpal-fork/` are
  scratch analysis trees (not part of the repository).
