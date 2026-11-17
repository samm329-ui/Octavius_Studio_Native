# Canonical Project and Audio-Session Ownership Map

**Date:** 2026-11-15 . **Scope:** Gate 2 . **Machine-readable companion:** [`ownership-map.json`](./ownership-map.json)

## The one rule

**Octavius owns the project. The audio session is a zero-copy view over the same document -- never a second structure, file, or store.** There is exactly one persisted representation of every audio state: the project file.

## Ownership table (normative)

| State | Owner | How represented |
| --- | --- | --- |
| Project identity | Octavius Project JSON. `project.id` (nanoid), `name` | Same file; same VCS lineage |
| Format version | `Project.version` (TS constant 1) for bare projects; `schemaVersion` for the legacy envelope | Writers unchanged (no mass migration) |
| Timeline timebase | Octavius Project (`f64` **milliseconds**) | `display/trim TimeRange` (ms), `duration_ms` (ms), keyframe `time` (ms) |
| Sequence identity | Project `sequences` map | fps, duration, trackIds order |
| Audio track identity | Project `tracks` | `Track{type: audio, group: audio, order, pairedTrackId, format, appliedEffects, clip_ids}` |
| Audio clip identity | Project `clips` | `Clip{type: audio, track_id, asset_id, display/trim, details{volume, fadeInMs, fadeOutMs}, applied_effects, keyframe_ids, link_group_id}` |
| Media identity | Project `assets` registry (+`media_assets`) | registry row keyed by asset id; `{nativePath, src, kind, durationMs}`; clips reference by `clip.asset_id` |
| Clip placement | Project | `display.from/to` (project-global ms), `trim.from/to` (source ms) |
| Track order | Project | `Track.order` ASC is the mix order |
| Clip gain | Project clip `details.volume` (percent, 100 = unity) | export/block read |
| Clip fades | Project clip `details.fadeInMs/FadeOutMs` (ms) | clamped to clip length; ms derived bounds |
| Mute / solo / locks | Project tracks | Only mixer consumed; no duplicated latch |
| Master output | **Gap (D-G2-4): no master fader in the native project model** | Master volume is a render input today; Gate 5 decides its home. Not invented here |
| Effect chain (order + which effects) | Project `AppliedEffect[]` on clips (+ track-level) | Order of the array is the processing order |
| Processor identity | Octavius registry kind string + ner-audio implementation (the 44 kinds) | unknown kinds resolve loudly as unsupported |
| Static processor params | Project `AppliedEffect.params` | free-form JSON; Gate 4 `octavius-plugins` adapter clamps and round-trips |
| Presets | project content | preset == static params JSON; no new container |
| Automation lanes | Project (`project.keyframes` registry) -- document-owned | clip refs `keyframe_ids[]`; `property` = `effect.{id}.{param}` |
| Buses / sends / routing | **Not implemented** (D-G2-3) | Gate 5's design; explicitly not invented in Gate 2 |
| Video session | Octavius (unchanged) | Video fingerprint equality asserts this stays true |
| Export snapshot | **Derived**, never persisted | ner-protocol `ExportSnapshot` (v1/e2, f64 fps, ms duration) |
| Transit session | **Derived and disposable** | built on demand for offline bounce (`file.bounce_mix`); no back-write; Gate 3 live path keeps the same rule |
| Audio mix (lanes, filters, inserts, outputs) | Derived; owned by the engine in use | rebuilt never merged back |

## Duplication invariants (enforced by tests, not policy)

1. One persisted copy: the project file.
2. Identity values (track/clip/asset ids) are never re-allocated by derived views.
3. `clip.effect_ids[]` is an order-identical mirror of `applied_effects[].id`; round-trip tests assert both.
4. Automation lives in the document's keyframe registry; the adapter's state blob carries no lanes.
5. Sample and frame domains are never persisted.
6. The Transit session is rebuilt; it never merges back nor shares identifiers with the project.

## Decision records

- **D-G2-1 -- Zero-copy view, not model duplication.** `rust/engine/crates/octavius-audio-session` holds views + diagnostics; it never persists. The Octavius project remains the only master.
- **D-G2-2 -- Fingerprint-based conformance.** Save/load equality is asserted on **audio/video fingerprints** (FNV-1a over canonical JSON of the relevant subset), not byte equality of the file -- nonties (map order, whitespace) aside.
- **D-G2-3 -- No buses/sends/sidechains invented.** The native project model carries no routing graph today; it lands in Gate 5 alongside the engine.
- **D-G2-4 -- No master fader invented.** Same reasoning; master volume is a render input; its persistent home (project vs shell config) is a Gate 5 decision. This document records the gap explicitly -- nothing was fabricated.
- **D-G2-5 -- Unknown future envelope versions fail loudly** (`TooNew`); bare unknown *fields* load but are dropped on re-save; full forward compatibility would require every model struct to be flatten-transparent -- that is a project-wide change deliberately **not** performed in Gate 2 (see migration-report.md).
- **D-G2-6 -- Legacy envelope loads forever.** `{schemaVersion, project}` keeps working; never written by the current writer.
- **D-G2-7 -- The legacy playback path (octavius-playback)** owns today's live playback session (derived from Project) and remains untouched until Gate 8 with measured parity.

## What a future engine consumes (Gate 3 contract, recorded pre-implementation)

When Gate 3 arrives, the intended wiring is:

1. `AudioSessionView` (zero-copy) -> build the Transit session once per play session, per take -- as the bounce path does today.
2. For each audio clip: construct the insert chain through the **Gate-4 adapter** (`build_rack_live`-constructed stages, the streaming variants); loudness-parameterize from measured analysis if the document carries it (never re-measured implicitly at load).
3. Automation lanes stay document-owned; the insert reads lanes via the adapter's lane overlay; the document remains the master.
4. Samples/frames are derived with the timebase contract; no position is ever persisted.
5. Solo/mute/order/gain/fades as documented here -- the same rules, already tested.

Nothing in Gate 2 activates this list; it is the shape Gate 3 will implement.
