# Canonical Processor Contract -- Octavius / Transit DSP

**Status:** implemented in `rust/engine/crates/octavius-plugins/` (`octavius-plugins` crate, MIT, Octavius-owned) . 2026-11-15

## 1. The decision: adopt the Transit `Plugin` trait, don't invent a second one

The brief required *one canonical processor interface* usable by both ecosystems. The comparison was made on the two candidate surfaces:

| Candidate | Already has | Missing |
| --- | --- | --- |
| **ner-audio `Stage`** | Block processing, automation read path, latency/tail/compensation/preroll/seek reporting, GR telemetry, `StereoBuf` | planar buffer I/O natively, `&'static` metadata, param clamping rules, state blob, prepare() lifecycle, reset, choice/toggle semantics, taper math |
| **Transit `transit_dsp::Plugin`** | planar I/O, `&'static PluginInfo` metadata, `prepare/reset/snap_initial_params`, param clamping (`ParamInfo::clamp`), normalized travel + taper, state blob (`save_state`/`load_state`), host sidechain slot, `tail_samples`, `latency`, sample-rate/block negotiation, process status | nothing required beyond adoption -- and it's already the contract Transit's own strips, the mixer graph, bypass, PDC and parameter delivery all know |

**Canonical interface := `transit_dsp::Plugin`.** It is the only surface the Transit processing architecture understands end-to-end (mixer inserts, automation delivery, PDC, state restore at session load). Adopting it costs zero duplicate DSP and zero duplicate param metadata tables.

Compatibility with ner-audio is provided by adaptation, not by edits to either DSP side: `NerAudioProcessor` (this crate) **wraps one ner-audio `Stage`** behind `Plugin`, constructed by the same `build_rack_live` builder the export mixer uses (no copies).

## 2. Identity and stability (processor identity contract)

- The canonical processor identity is the **registry kind string** (`native effect kind` = TS registry `kind` = `is_supported_kind` id = the wrapped stage's builder match arm). Names are not translated anywhere in the stack.
- `PluginInfo { id, name, short_name, category, params, is_instrument, audiosuite, pages }` -- 44 static tables generated from the TS defs (`params_generated.rs`), checked in tests (id/name/short_name <= 8/params/non-instrument/audiosuite).
- Preset/serialization compatibility: kinds are not renamed (no migration plan needed); persisted `.octavius` project params keep their existing ids -- this contract adds **no new parameter namespace**.

## 3. One parameter store -- concretely

Authoritative: `params: HashMap<String, serde_json::Value>` -- the **exact** shape the native rack already reads (`pj` / `pb` / `ps`).

Derived views, maintained incrementally in exactly one place (`refresh_automation`):

- `auto: EffectAutomation` -- number -> `ParamAutomation::constant`, bool -> 0/1 constants, choice-string -> **0-based index** constants (matching both consumers, per-kind: string compares for native topology arms, integer reads for `static_value as u8` arms) -- exactly what `EffectAutomation::collect` produces for the same map.
- Lane overlay (`set_lanes`): `ParamAutomation` lanes win over static constants for `value()` reads; static reads (`value2`) keep the store. Document-owned, matching the export semantics where keyframes override constants.

Invariants enforced by tests, not by policy:

- `set_param` touches **one** path (`write_param`): normalize -> store -> flag -> refresh -> rebuild stage if structural.
- `save_state` serializes `params` minus `__`-measurement keys.
- `load_state` parses, **drops unknown ids**, re-inserts normalized values, refreshes and rebuilds once -- atomic from the host side. On parse failure the instance keeps its previous state (host contract).
- The wrapped stage's construction-captured parameters (`ALWAYS_REBUILD_KINDS` and per-kind `STRUCTURAL_PARAMS`, set from the stage constructors, not from documentation) trigger a **stage rebuild on the control thread** immediately -- never inside `process`.

Measurement injection: host-originated `__name` ids (`__measuredPeakDb`, `__measuredLufs`, ...) are written to the same store (numeric only), rebuild the consuming stages, and are **never persisted in the state blob**. They are derived data; the measuring host owns them.

## 4. Realtime and offline

- The same instance runs in realtime (Gate 5 insert in a live strip) and offline (Gate 6 stem/render); only the *construction variant* differs: live -- streaming limiter/reverb variants through the same `build_rack_live` (streaming-lookup semantics), offline export keeps its whole-buffer self-compensated variant. Both paths construct the stages from the **same** builder match arm of the same code.
- `process`: **no allocations.** Persistent work buffers sized at `prepare`; `frames <= max_block` clamped defensively; no stage rebuilds; no locks; no I/O.
- Fault containment: a stage emitting non-finite samples -- `process` zero-fills, sets `fault()`, and the host renders silence for that insertion. Never NaN to a device. (Export remains the hard-fail path; realtime cannot stop the world.)

## 5. Surfaces the future UI / automation / mixer will hold on to

| Surface | What it gets | Not what it gets |
| --- | --- | --- |
| EQ graph / knobs | one `NerAudioProcessor` instance per attachment; `param(id)` / `set_param(id, v)` | a private param copy |
| Automation lanes | `set_lanes({ "gainDb": ParamAutomation{...} })` -> per-128-frame block read at clip-local time | per-UI-event writes |
| Mixer GR meters | `gr_db()` after each block | param back-writes |
| Effect cards | `info()` -> `PluginInfo` (id, short_name, unit-tapered ranges, normalized travel) | a second metadata table |
| Presets | `load_state(blob)` -- static values only | lane serialization |

## 6. Open seams (deliberate, Gate 5-owned)

1. **Absolute position** -- `position_frames` is a monotonic clip-local counter reset in `reset()`. Gate 5 must map the engine's absolute insert time onto lane time (same mapping the export uses: shared seconds-domain buffer indices).
2. **Sidechain** -- `has_key_input() == false` for all wrapped kinds (frames no sidechain DSP exists upstream). Advertised honestly; no pseudo-sidechain is exposed.
3. **State blobs are not portable across kinds** -- a blob is meaningful only for the kind that wrote it (same as Transit built-ins).
4. **Bypass** -- host-owned slot bypass (Transit strip mute), not a processor flag. The processor contract has no `bypass` parameter (Transit does not put one on built-in inserts).
5. **Sample rates other than 48 kHz** -- unverified for the wrapped stages.
6. **Multichannel** -- stereo internally; extra channels pass through unprocessed.
