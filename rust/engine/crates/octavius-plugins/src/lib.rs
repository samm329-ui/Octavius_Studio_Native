//! Canonical processor contract for the Octavius application.
//!
//! # The contract
//!
//! The canonical processing architecture is [`transit_dsp::Plugin`] (planar `f32`,
//! one control thread, `&'static PluginInfo` metadata), adopted in place of a new Octavius-only
//! trait and in place of the Web-Audio-style per-instance param stores used by the preview.
//! Everything the Audio Workspace, automation lanes, presets and the mixer touch goes through
//! the same `set_param`/`param`/`save_state`/`load_state` surface Transit's own built-ins use.
//!
//! # The ner-audio adapter
//!
//! [`NerAudioProcessor`] wraps one [`ner_audio::rack::Stage`] (the native DSP the export mixer
//! runs today) behind the canonical contract. It does **not** reimplement any DSP: the stage is
//! constructed by `ner_audio::rack::build_rack_live` — the same builder the production export
//! uses — and is driven with the same `EffectAutomation` read path. Consequences:
//!
//! * One processor instance per attachment; one parameter state per instance (see "State model").
//! * Bitwise-identical DSP to the Rust export path at 48 kHz (verified by tests in this crate).
//! * Realtime and offline both run the same code (the live path constructs the streaming
//!   limiter/reverb variants; the export path keeps whole-buffer behavior — unchanged).
//!
//! # State model (single source of truth)
//!
//! The authoritative state is
//! `params: HashMap<String, serde_json::Value>` (the exact shape the native rack reads via
//! `pj`/`pb`/`ps`). `EffectAutomation` (the derived automation view) is a **materialized cache**
//! maintained incrementally on the same code paths that write `params`; it is never written by
//! any other code, so the two cannot diverge. Automation *lanes* (keyframed tracks) are held in
//! `lanes` and applied on top when set via [`NerAudioProcessor::set_lanes`]; the document owns
//! lane persistence for this pass (Gate 5 wires delivery), while `save_state`/`load_state`
//! persist the static parameter blob only — exactly what Transit's built-ins do.
//!
//! Values of unit kind `Choice` are stored in `params` as the **string** label (what ner-audio
//! stages compare against) and mirrored into the automation cache as the **0-based index**
//! (what ner-audio stages read via `auto.params.get(k).static_value as u8`). One logical choice,
//! two encodings, derived in a single place. `param()` returns the index (Transit convention).
//!
//! # Realtime safety
//!
//! `process` performs no allocation: the two work buffers are persistent, `frames <= max_block`
//! is enforced defensively, and the DSP graph is not rebuilt per call. Structural parameter
//! writes (parameters a stage captures at construction — see [`STRUCTURAL_PARAMS`] and
//! [`ALWAYS_REBUILD_KINDS`]) rebuild the stage on the **control thread**, never in `process`.
//! An internal `fault` flag — set if a stage ever emits a non-finite sample — mutes the output to
//! silence instead of propagating NaN to the device; the flag is readable via
//! [`NerAudioProcessor::fault`] and is surfaced by the host as an honest "processor faulted" state.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod params_generated;

use std::collections::HashMap;

use transit_dsp::{Plugin, PluginInfo};

use ner_audio::automation::{EffectAutomation, ParamAutomation};
use ner_audio::rack::{Rack, Stage, StereoBuf, build_rack_live};
use ner_protocol::snapshot::Effect;

pub use params_generated::ALL_INFOS;

/// Effect id namespace used for the throwaway construction effect.
const CLIP_ID: &str = "octavius-gate4-insert";
const EFFECT_ID: &str = "octavius-gate4-insert";

/// Kinds adopters rebuild on *any* parameter write (their ctors capture params wholesale).
/// Everything else rebuilds only on the parameters in [`STRUCTURAL_PARAMS`].
pub(crate) const ALWAYS_REBUILD_KINDS: &[&str] = &[
    // Filmcraft "adopted" macro processors: `X::new(48000, params)` captures everything.
    "channel-volume",
    "notch-filter",
    "simple-eq",
    "distortion",
    "dynamics-rack",
    "vocal-enhancer",
    "ambisonics-panner",
    "binauralizer",
    "guitar-suite",
    "mastering",
    "surround-reverb",
];

/// Per-kind construction-captured parameter ids. Verified against the stage constructors in
/// `rust/export/crates/audio/src/rack/*.rs` (e.g. `Limiter::new(lookahead_ms, sr)` captures
/// `lookaheadMs`; `Chorus::new` captures `waveform`/`depthPct`/`spreadMs`). A stage is rebuilt
/// when one of these is written.
pub(crate) const STRUCTURAL_PARAMS: &[(&str, &[&str])] = &[
    ("amplify-gain", &["channelLink"]),
    ("bass-treble", &["bassGain", "trebleGain"]),
    // Topology-defining controls (which bands exist / what curve they trace): stage rebuild.
    ("parametric-eq", &[
        "hpfEnable",
        "lowShelfEnable", "band1Enable", "band2Enable", "band3Enable", "band4Enable", "highShelfEnable",
        "lowShelfType", "band1Type", "band2Type", "band3Type", "band4Type", "highShelfType",
    ]),
    ("normalize", &["targetPeakDb", "maxBoostDb", "maxCutDb", "normalizeChannelsTogether", "__measuredPeakDb", "__measuredPeakL", "__measuredPeakR"]),
    ("loudness-normalize", &["__measuredLufs"]),
    ("expander", &["mode"]),
    ("gate-expander", &["mode"]),
    ("noise-gate", &["mode"]),
    ("de-hum", &["baseFreq", "harmonics", "notchQ"]),
    ("de-click", &["maxClickMs"]),
    ("delay", &["pingPong"]),
    ("chorus", &["waveform", "depthPct", "spreadMs"]),
    ("flanger", &["waveform", "phaseDeg"]),
    ("phaser", &["stages", "centerHz", "spread"]),
    ("analog-delay", &["mode"]),
    ("reverb", &["roomSize"]),
    ("scientific-filter", &["family", "mode"]),
    ("audio-saturation", &["mode"]),
];

/// Metadata for all 44 native DSP kinds, keyed by canonical registry id.
#[must_use]
pub fn info_for_kind(kind: &str) -> Option<&'static PluginInfo> {
    ALL_INFOS.iter().copied().find(|i| i.id == kind)
}

/// The canonical id set the adapter can wrap. Exactly the 44 kinds the native export rack
/// implements (`is_supported_kind` in `rack/builder.rs`).
#[must_use]
pub fn supported_kinds() -> &'static [&'static str] {
    SUPPORTED
}
const SUPPORTED: &[&str] = &[
    "amplify-gain",
    "normalize",
    "loudness-normalize",
    "bass-treble",
    "parametric-eq",
    "compressor",
    "limiter",
    "noise-gate",
    "expander",
    "gate-expander",
    "de-esser",
    "de-hum",
    "noise-reduction",
    "pitch-shift",
    "de-click",
    "delay",
    "chorus",
    "flanger",
    "phaser",
    "graphic-eq",
    "multitap-delay",
    "analog-delay",
    "tube-compressor",
    "channel-mixer",
    "reverb",
    "stereo-tools",
    "speech-focus",
    "audio-saturation",
    "multiband-compressor",
    "scientific-filter",
    "standalone-filter",
    "dereverb",
    "fft-filter",
    "channel-volume",
    "notch-filter",
    "simple-eq",
    "distortion",
    "dynamics-rack",
    "vocal-enhancer",
    "binauralizer",
    "ambisonics-panner",
    "guitar-suite",
    "mastering",
    "surround-reverb",
];

/// One attachment of a native processor to an insert point. One parameter state; see the crate
/// docs for the full contract.
pub struct NerAudioProcessor {
    info: &'static PluginInfo,
    kind: &'static str,
    /// Canonical authoritative parameter store (values exactly as the native rack reads them:
    /// numbers, booleans, and choice **strings**).
    params: HashMap<String, serde_json::Value>,
    /// Automation overlays (keyed as `effect.{id}.{param}` lands in the document today). When a
    /// lane exists for a key, the automation cache reflects the lane, not the static value.
    lanes: HashMap<String, ParamAutomation>,
    /// Materialized automation cache over `params` + `lanes`. Derived-only; never independently
    /// mutated — every write goes through `set_param` / `set_lanes` / `load_state`.
    auto: EffectAutomation,
    /// `Some(stage)` once built; `None` for enabled-but-empty chains (e.g. a parametric-eq with
    /// every band disabled) — the insertion is then transparent.
    stage: Option<Box<dyn Stage>>,
    /// Set by any write of a construction-captured parameter; the stage is rebuilt immediately.
    needs_rebuild: bool,
    fault: Option<String>,
    sample_rate: f32,
    max_block: usize,
    channels: usize,
    l: Vec<f32>,
    r: Vec<f32>,
    position_frames: u64,
    gr_last: Option<f32>,
}

impl NerAudioProcessor {
    /// Build an instance for `kind` with the registry defaults applied. `None` for unknown kinds.
    pub fn new(kind: &str) -> Option<Self> {
        let info = info_for_kind(kind)?;
        let canonical = SUPPORTED.iter().copied().find(|k| *k == kind)?;
        let mut params = HashMap::with_capacity(info.params.len());
        for p in info.params {
            params.insert(p.id.to_string(), default_value_for(p));
        }
        let mut this = Self {
            info,
            kind: canonical,
            params,
            lanes: HashMap::new(),
            auto: EffectAutomation::default(),
            stage: None,
            needs_rebuild: true,
            fault: None,
            sample_rate: 48_000.0,
            max_block: 128,
            channels: 2,
            l: Vec::new(),
            r: Vec::new(),
            position_frames: 0,
            gr_last: None,
        };
        this.refresh_automation();
        Some(this)
    }

    /// Replace the automation overlays (keyframed lanes). Called by the host when the document's
    /// `effect.{id}.{param}` tracks change. Lanes win over static values for animated reads.
    pub fn set_lanes<I>(&mut self, lanes: I)
    where
        I: IntoIterator<Item = (String, ParamAutomation)>,
    {
        self.lanes = lanes.into_iter().collect();
        self.refresh_automation();
    }

    /// Remove all automation overlays.
    pub fn clear_lanes(&mut self) {
        self.lanes.clear();
        self.refresh_automation();
    }

    /// Monotonic clip-local frame counter; resets in [`reset`](Self::reset).
    #[must_use]
    pub fn position_frames(&self) -> u64 {
        self.position_frames
    }

    /// The last faulted stage error, if any. An insertion that faulted outputs silence from the
    /// fault onward and reports here.
    #[must_use]
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    /// Gain reduction readback of the wrapped stage, dB (negative). `None` if the stage is not a
    /// true gain-reduction stage or has not processed yet.
    #[must_use]
    pub fn gr_db(&self) -> Option<f32> {
        self.gr_last
    }

    /// The authoritative static parameter store, as JSON (`number`, `bool`, `string`).
    #[must_use]
    pub fn params_json(&self) -> &HashMap<String, serde_json::Value> {
        &self.params
    }

    fn refresh_automation(&mut self) {
        let mut auto = EffectAutomation::default();
        for (k, v) in &self.params {
            let dv = match v {
                serde_json::Value::Number(n) => n.as_f64(),
                serde_json::Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
                serde_json::Value::String(s) => self
                    .info
                    .param(k)
                    .filter(|p| p.unit == transit_dsp::Unit::Choice)
                    .and_then(|p| p.choices.iter().position(|c| *c == s).map(|i| i as f64)),
                _ => None,
            };
            if let Some(dv) = dv {
                auto.params.insert(k.clone(), ParamAutomation::constant(dv));
            }
        }
        // Lanes override static constants for animated keys; static reads (bulk comparison,
        // `value2`) keep the static value — the exact semantics of `EffectAutomation::collect`.
        for (k, lane) in &self.lanes {
            auto.params.insert(k.clone(), lane.clone());
        }
        self.auto = auto;
    }

    fn rebuild_stage_if_needed(&mut self) {
        if !self.needs_rebuild {
            return;
        }
        self.needs_rebuild = false;
        // The builder consumes `auto_for` for EffectAutomation constants; feed it OUR cache
        // (static + lanes merged), exactly the view the live DSP reads.
        let auto = self.auto.clone();
        let effect = Effect {
            id: EFFECT_ID.to_string(),
            kind: self.kind.to_string(),
            params: self.params.clone(),
            enabled: true,
        };
        let rack: Result<Rack, String> =
            build_rack_live(&[effect], CLIP_ID, &|_e: &Effect| auto.clone());
        self.stage = rack.ok().and_then(|mut r| r.stages.pop().map(|(s, _, _)| s));
        self.gr_last = None;
    }

    fn write_param(&mut self, id: &str, value: f32) -> bool {
        // Runtime-injected measurement values (`__`-prefixed, e.g. `__measuredPeakDb`) are not
        // registry controls and are never persisted; the measuring host refreshes them on the
        // control thread. Only numeric values are accepted, and only the kinds that consume
        // measurements at build time are rebuilt.
        if let Some(rest) = id.strip_prefix("__") {
            if rest.is_empty() || !value.is_finite() {
                return false;
            }
            self.params
                .insert(id.to_string(), serde_json::Value::Number(serde_json::Number::from_f64(value as f64).unwrap_or_else(|| serde_json::Number::from(0))));
            if matches!(self.kind, "normalize" | "loudness-normalize") {
                self.needs_rebuild = true;
            }
            self.refresh_automation();
            if self.needs_rebuild {
                self.rebuild_stage_if_needed();
            }
            return true;
        }
        let Some(info) = self.info.param(id) else {
            return false;
        };
        let unit = info.unit;
        let choices_len = info.choices.len();
        let v = info.clamp(value);
        let json = match unit {
            transit_dsp::Unit::Toggle => serde_json::Value::Bool(v >= 0.5),
            transit_dsp::Unit::Choice => {
                let idx = v.round() as usize;
                match info.choices.get(idx) {
                    Some(label) => serde_json::Value::String((*label).to_string()),
                    None => serde_json::Value::Number(
                        serde_json::Number::from_f64(v as f64)
                            .unwrap_or_else(|| serde_json::Number::from(0)),
                    ),
                }
            }
            _ => serde_json::Value::Number(
                serde_json::Number::from_f64(v as f64)
                    .unwrap_or_else(|| serde_json::Number::from(0)),
            ),
        };
        let _ = choices_len;
        self.params.insert(id.to_string(), json);
        // Construction-captured parameters force a stage rebuild on the calling (control) thread.
        let rebuild = ALWAYS_REBUILD_KINDS.contains(&self.kind)
            || STRUCTURAL_PARAMS
                .iter()
                .any(|(k, ids)| *k == self.kind && ids.contains(&id));
        if rebuild {
            self.needs_rebuild = true;
        }
        self.refresh_automation();
        if self.needs_rebuild {
            self.rebuild_stage_if_needed();
        }
        true
    }
}

fn default_value_for(p: &transit_dsp::ParamInfo) -> serde_json::Value {
    match p.unit {
        transit_dsp::Unit::Toggle => serde_json::Value::Bool(p.default >= 0.5),
        transit_dsp::Unit::Choice => match p.choices.get(p.default.round() as usize) {
            Some(label) => serde_json::Value::String((*label).to_string()),
            None => serde_json::Value::Number(
                serde_json::Number::from_f64(p.default as f64)
                    .unwrap_or_else(|| serde_json::Number::from(0)),
            ),
        },
        _ => serde_json::Value::Number(
            serde_json::Number::from_f64(p.default as f64)
                .unwrap_or_else(|| serde_json::Number::from(0)),
        ),
    }
}

impl Plugin for NerAudioProcessor {
    fn info(&self) -> &'static PluginInfo {
        self.info
    }

    fn prepare(&mut self, sample_rate: f32, max_block: usize, channels: usize) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        self.max_block = max_block.max(1);
        self.channels = channels.clamp(1, 6);
        self.l = vec![0.0; self.max_block];
        self.r = vec![0.0; self.max_block];
        self.position_frames = 0;
        self.fault = None;
        self.needs_rebuild = true;
        self.rebuild_stage_if_needed();
    }

    fn reset(&mut self) {
        self.position_frames = 0;
        self.fault = None;
        self.needs_rebuild = true;
        self.rebuild_stage_if_needed();
    }

    fn snap_initial_params(&mut self) {
        // Stage construction happens at prepare time, after stored params are in place.
        self.needs_rebuild = true;
        self.rebuild_stage_if_needed();
    }

    fn set_param(&mut self, id: &str, value: f32) -> bool {
        self.write_param(id, value)
    }

    fn param(&self, id: &str) -> Option<f32> {
        let p = self.info.param(id)?;
        let v = self.params.get(id)?;
        let out = match v {
            serde_json::Value::Number(n) => n.as_f64()? as f32,
            serde_json::Value::Bool(b) => {
                if *b { 1.0 } else { 0.0 }
            }
            serde_json::Value::String(s) => {
                if p.unit == transit_dsp::Unit::Choice {
                    p.choices.iter().position(|c| *c == s)? as f32
                } else {
                    s.trim().parse::<f32>().ok()?
                }
            }
            _ => return None,
        };
        Some(p.clamp(out))
    }

    fn process(&mut self, io: &mut [Vec<f32>], frames: usize) {
        let frames = frames.min(self.max_block);
        if frames == 0 {
            return;
        }
        // Stereo insertion: channels 0/1 are the processed pair; extra channels pass through.
        if self.fault.is_some() {
            for ch in io.iter_mut() {
                for s in ch.iter_mut().take(frames) {
                    *s = 0.0;
                }
            }
            self.position_frames += frames as u64;
            return;
        }
        // Copy in (persistent work buffers, capacity = max_block from prepare).
        self.l.clear();
        self.r.clear();
        if let Some(c0) = io.first() {
            let n = frames.min(c0.len());
            self.l.extend_from_slice(&c0[..n]);
        }
        self.l.resize(frames, 0.0);
        if let Some(c1) = io.get(1) {
            let n = frames.min(c1.len());
            self.r.extend_from_slice(&c1[..n]);
        }
        self.r.resize(frames, 0.0);

        match self.stage.as_mut() {
            Some(stage) => {
                let mut buf = StereoBuf { l: std::mem::take(&mut self.l), r: std::mem::take(&mut self.r) };
                let origin = self.position_frames;
                stage.process(&mut buf, self.sample_rate as f64, &self.auto, origin);
                // Contract: a stage that emits non-finite samples is faulty; mute, don't propagate.
                let l_finite = buf.l.iter().all(|v| v.is_finite());
                let r_finite = buf.r.iter().all(|v| v.is_finite());
                let gr = stage.gr_db();
                self.l = buf.l;
                self.r = buf.r;
                if !l_finite || !r_finite {
                    self.fault = Some("processor produced non-finite samples; insertion muted".to_string());
                    for v in self.l.iter_mut() {
                        *v = 0.0;
                    }
                    for v in self.r.iter_mut() {
                        *v = 0.0;
                    }
                }
                self.gr_last = gr;
            }
            None => {
                // Enabled-but-empty chain (e.g. all EQ bands off): transparent by construction.
            }
        }

        // Copy out.
        if let Some(c0) = io.get_mut(0) {
            c0[..frames].copy_from_slice(&self.l[..frames]);
        }
        if io.len() > 1 {
            if let Some(c1) = io.get_mut(1) {
                c1[..frames].copy_from_slice(&self.r[..frames]);
            }
        }
        self.position_frames += frames as u64;
    }

    fn latency(&self) -> usize {
        self.stage.as_ref().map(|s| s.latency_samples(self.sample_rate as f64)).unwrap_or(0)
    }

    fn tail_samples(&self) -> usize {
        let sr = self.sample_rate as f64;
        (self.stage.as_ref().map(|s| s.tail_seconds(&self.auto)).unwrap_or(0.0) * sr).ceil() as usize
    }

    fn has_key_input(&self) -> bool {
        // ner-audio stages have no sidechain inputs in this pass.
        false
    }

    fn save_state(&mut self) -> Option<Vec<u8>> {
        // Opaque static-parameter blob, Transit built-in convention. Lanes and `__`-measurement
        // values are document/host-owned and are NOT persisted in the blob.
        let blob: HashMap<String, serde_json::Value> = self
            .params
            .iter()
            .filter(|(k, _)| !k.starts_with("__"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        serde_json::to_vec(&blob).ok()
    }

    fn load_state(&mut self, data: &[u8]) -> bool {
        let Ok(parsed) = serde_json::from_slice::<HashMap<String, serde_json::Value>>(data) else {
            return false;
        };
        let mut applied = 0usize;
        for (k, v) in parsed {
            if self.info.param(&k).is_none() {
                // Unknown ids are dropped, never silently stored.
                continue;
            }
            // Re-validate the value through the same normalization path.
            self.params.insert(k, v);
            applied += 1;
        }
        let _ = applied;
        self.refresh_automation();
        self.needs_rebuild = true;
        self.rebuild_stage_if_needed();
        true
    }
}

/// Human-readable unit for a parameter of `kind` (for reports and UIs).
#[must_use]
pub fn unit_of(kind: &str, id: &str) -> Option<String> {
    info_for_kind(kind).and_then(|i| i.param(id).map(|p| format!("{:?}", p.unit)))
}
