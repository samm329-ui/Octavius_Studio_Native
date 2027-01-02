//! N10 audio registry API.
//!
//! TS sources (frozen, behavioral spec):
//! - `data/audio-effects.ts` — `AUDIO_EFFECTS` (24 entries, order kept),
//!   `AudioEffectDef`/`AudioEffectControl` shapes, `AUDIO_EFFECT_HIDE_LIST`
//!   (pure UI filter), `AUDIO_EFFECT_REMOVED_KINDS` (add-menu gate — the
//!   registry keeps all defs so existing projects still render/export),
//!   `AUDIO_RACK_PRESETS` (6 presets), `isAudioEffectLive`
//!   (`status === "production"`), `isAudioEffectChainable`
//!   (excludes analysis and clip time-stretch), `defaultAudioParams`
//!   (control defaults),
//!   `rackPresetAvailability` (preset applicable only when every step is
//!   production), `bandControls` (parametric-EQ band generator; the extractor
//!   expands it with a faithful port so generated controls == TS controls).
//! - `render/shared/features/audio-feature.ts` — `details.volume` is percent
//!   0–200 (100 = unity); `fadeInMs`/`fadeOutMs` default 0; evaluation input
//!   is `{ src, volume, playbackRate, fadeInMs, fadeOutMs, trimFromMs,
//!   trimToMs, startMs }` for `audio` + `video` clip types.
//! - `render/export/audio-renderer.ts` — fades are linear gain ramps:
//!   fade-in 0→volume over `[startMs, startMs+fadeInMs]`, fade-out
//!   volume→0 over `[trimToMs-fadeOutMs, trimToMs]`.
//! - Track `muted` is honored by the mixer; the frozen source has NO track
//!   solo (graft-verified: zero `solo` hits in `video-editor/src`), so native
//!   invents none.
//!
//! The generated data lives in [`crate::audio_registry`] (exact transcription
//! via `tools/migration/extract-audio-inventory.cjs`); this module owns
//! lookup, the live/chainable/menu gates, panel defaults, and the audio
//! units (percent↔linear, dBFS) shared by app ops and playback meters.
//!
//! DSP authority is the native runtime rack (`ner-audio`), the same role the
//! TS graph-compiler plays for the web build — never re-implemented here.

include!("audio_registry.rs");

/// Lookup by effect `kind` (the engine/evaluation identity).
pub fn audio_effect_by_kind(kind: &str) -> Option<&'static AudioEffectDef> {
    AUDIO_EFFECTS.iter().find(|d| d.kind == kind).copied()
}

/// Lookup by registry `id`.
pub fn audio_effect_by_id(id: &str) -> Option<&'static AudioEffectDef> {
    AUDIO_EFFECTS.iter().find(|d| d.id == id).copied()
}

/// Mirror of TS `isAudioEffectKind(kind)`.
pub fn is_audio_effect_kind(kind: &str) -> bool {
    audio_effect_by_kind(kind).is_some()
}

/// Mirror of TS `isAudioEffectLive(kind)`: ONLY production effects behave as
/// finished processing. Unknown kinds are not live.
pub fn is_audio_effect_live(kind: &str) -> bool {
    audio_effect_by_kind(kind)
        .map(|d| d.status == "production")
        .unwrap_or(false)
}

/// Chain-insertable kinds exclude analysis tools and clip time-stretch.
pub fn is_audio_effect_chainable(kind: &str) -> bool {
    audio_effect_by_kind(kind)
        .map(|d| d.status != "analysis" && d.kind != "time-stretch")
        .unwrap_or(false)
}

/// Mirror of TS `defaultAudioParams(def)`: every control key → its default.
pub fn default_audio_params(kind: &str) -> Option<Vec<(&'static str, AudioParamDefault)>> {
    audio_effect_by_kind(kind).map(|d| {
        d.controls
            .iter()
            .map(|c| {
                let v = match c.default {
                    EffectDefault::Num(n) => AudioParamDefault::Num(n),
                    EffectDefault::Str(s) => AudioParamDefault::Str(s),
                    EffectDefault::Bool(b) => AudioParamDefault::Bool(b),
                    EffectDefault::None => AudioParamDefault::None,
                };
                (c.key, v)
            })
            .collect()
    })
}

/// Panel default value (copyable; mirrors `ParamDefault` in effects.rs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AudioParamDefault {
    Num(f64),
    Str(&'static str),
    Bool(bool),
    None,
}

/// Kinds shown in the Audio add-menu: the registry minus
/// `AUDIO_EFFECT_REMOVED_KINDS` (source order preserved).
/// TS ships exactly 10 menu kinds; asserted by test, never hard-coded here.
pub fn audio_menu_kinds() -> Vec<&'static str> {
    AUDIO_EFFECTS
        .iter()
        .filter(|d| !AUDIO_EFFECT_REMOVED_KINDS.contains(&d.kind))
        .map(|d| d.kind)
        .collect()
}

/// Mirror of TS `rackPresetAvailability`: a preset is applicable ONLY when
/// every referenced effect is production status.
pub fn rack_preset_availability(
    preset_id: &str,
) -> Option<(bool, Vec<(&'static str, &'static str)>)> {
    let preset = AUDIO_RACK_PRESETS.iter().find(|p| p.id == preset_id)?;
    let mut missing = Vec::new();
    for step in preset.chain {
        match audio_effect_by_kind(step.kind) {
            Some(def) if def.status == "production" => {}
            Some(def) => missing.push((step.kind, def.status)),
            None => missing.push((step.kind, "unknown")),
        }
    }
    let available = missing.is_empty();
    Some((available, missing))
}

/// TS `details.volume` percent (0–200, 100 = unity) → linear gain.
/// Values >200 clamp (panel clamp is 0–200; the engine stores raw).
pub fn volume_percent_to_linear(percent: f64) -> f64 {
    (percent.max(0.0) / 100.0) as f64
}

/// Linear gain → editor percent.
pub fn volume_linear_to_percent(linear: f64) -> f64 {
    linear.max(0.0) * 100.0
}

/// Clamp for the volume slider (TS volume range 0–200 percent).
pub fn clamp_volume_percent(v: f64) -> f64 {
    v.clamp(0.0, 200.0)
}

/// Peak amplitude (0–1+, can exceed 1 on hot mixes) → dBFS. Silence maps to
/// -inf, mirroring the TS peak readout (`-∞ dB` display).
pub fn amplitude_to_dbfs(amp: f32) -> f64 {
    if amp <= 0.0 {
        f64::NEG_INFINITY
    } else {
        20.0 * (amp as f64).log10()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn read_json(path: &str) -> Value {
        let full = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join(path);
        serde_json::from_str(&std::fs::read_to_string(full).unwrap()).unwrap()
    }

    #[test]
    fn generated_audio_registry_matches_source_json_count_order_and_gates() {
        let inv = read_json("docs/native/AUDIO_INVENTORY.json");
        assert_eq!(inv["count"].as_u64().unwrap() as usize, AUDIO_EFFECTS.len());
        assert_eq!(29, AUDIO_EFFECTS.len());
        let source_ids: Vec<&str> = inv["effects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["id"].as_str().unwrap())
            .collect();
        let native_ids: Vec<&str> = AUDIO_EFFECTS.iter().map(|d| d.id).collect();
        assert_eq!(source_ids, native_ids);
        let source_kinds: Vec<&str> = inv["effects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["kind"].as_str().unwrap())
            .collect();
        let native_kinds: Vec<&str> = AUDIO_EFFECTS.iter().map(|d| d.kind).collect();
        assert_eq!(source_kinds, native_kinds);
        // Categories / statuses / gates transcribed verbatim.
        let mut cats: Vec<&str> = AUDIO_EFFECTS.iter().map(|d| d.category).collect();
        cats.sort();
        cats.dedup();
        let mut inv_cats: Vec<&str> = inv["categories"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        inv_cats.sort();
        assert_eq!(cats, inv_cats);
        assert_eq!(8, cats.len());
        let hide: Vec<&str> = AUDIO_EFFECT_HIDE_LIST.to_vec();
        let inv_hide: Vec<&str> = inv["hideList"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        assert_eq!(hide, inv_hide);
        assert_eq!(5, hide.len());
        let removed: Vec<&str> = AUDIO_EFFECT_REMOVED_KINDS.to_vec();
        let inv_removed: Vec<&str> = inv["removedKinds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap())
            .collect();
        assert_eq!(removed, inv_removed);
        assert_eq!(14, removed.len());
    }

    #[test]
    fn registry_control_counts_match_source_json_per_effect() {
        let inv = read_json("docs/native/AUDIO_INVENTORY.json");
        for e in inv["effects"].as_array().unwrap() {
            let id = e["id"].as_str().unwrap();
            let def = audio_effect_by_id(id).unwrap();
            assert_eq!(
                e["controls"].as_array().unwrap().len(),
                def.controls.len(),
                "control count diverged for {id}"
            );
        }
        // Parametric EQ band expansion is generator-exact (3 HPF + 6×5 bands).
        let eq = audio_effect_by_kind("parametric-eq").unwrap();
        assert_eq!(33, eq.controls.len());
        assert!(eq.controls.iter().any(|c| c.key == "band3Gain"));
        let hs_gain = eq
            .controls
            .iter()
            .find(|c| c.key == "highShelfGain")
            .unwrap();
        assert!(hs_gain
            .requires
            .iter()
            .any(|(k, v)| *k == "highShelfType" && *v == EffectDefault::Str("highshelf")));
    }

    #[test]
    fn rack_presets_match_source_json_and_availability_gate() {
        let inv = read_json("docs/native/AUDIO_INVENTORY.json");
        assert_eq!(
            inv["presets"].as_array().unwrap().len(),
            AUDIO_RACK_PRESETS.len()
        );
        assert_eq!(6, AUDIO_RACK_PRESETS.len());
        for p in inv["presets"].as_array().unwrap() {
            let id = p["id"].as_str().unwrap();
            let native = AUDIO_RACK_PRESETS.iter().find(|n| n.id == id).unwrap();
            assert_eq!(p["chain"].as_array().unwrap().len(), native.chain.len());
        }
        // Broadcast-loudness chains loudness-normalize (production) → available.
        let (available, _) = rack_preset_availability("broadcast-loudness").unwrap();
        assert!(available);
        let (voice_available, _) = rack_preset_availability("voice-cleanup").unwrap();
        assert!(voice_available);
    }

    #[test]
    fn live_chainable_and_menu_gates_match_source() {
        assert!(is_audio_effect_live("compressor"));
        assert!(!is_audio_effect_live("loudness-meter"));
        assert!(!is_audio_effect_live("no-such-kind"));
        assert!(is_audio_effect_chainable("reverb"));
        assert!(!is_audio_effect_chainable("spectrum-analyzer"));
        assert!(!is_audio_effect_chainable("time-stretch"));
        assert!(!is_audio_effect_chainable("no-such-kind"));
        assert!(is_audio_effect_kind("pitch-shift"));
        assert!(!is_audio_effect_kind("no-such-kind"));
        // Exactly the 10 TS add-menu kinds, source order.
        assert_eq!(
            vec![
                "amplify-gain",
                "normalize",
                "loudness-normalize",
                "bass-treble",
                "parametric-eq",
                "graphic-eq",
                "compressor",
                "tube-compressor",
                "limiter",
                "noise-reduction",
                "channel-mixer",
                "reverb",
                "multitap-delay",
                "analog-delay",
                "pitch-shift"
            ],
            audio_menu_kinds()
        );
    }

    #[test]
    fn default_audio_params_cover_every_control_key() {
        let params = default_audio_params("parametric-eq").unwrap();
        assert_eq!(33, params.len());
        assert!(params.iter().any(|(k, _)| *k == "hpfEnable"));
        let gain = default_audio_params("amplify-gain").unwrap();
        let linked = gain.iter().find(|(k, _)| *k == "gainDb").unwrap();
        assert_eq!(AudioParamDefault::Num(0.0), linked.1);
    }

    #[test]
    fn volume_and_meter_units_match_source() {
        assert_eq!(1.0, volume_percent_to_linear(100.0));
        assert_eq!(2.0, volume_percent_to_linear(200.0));
        assert_eq!(0.0, volume_percent_to_linear(0.0));
        assert_eq!(100.0, volume_linear_to_percent(1.0));
        assert_eq!(200.0, clamp_volume_percent(999.0));
        assert_eq!(0.0, clamp_volume_percent(-5.0));
        assert_eq!(f64::NEG_INFINITY, amplitude_to_dbfs(0.0));
        assert!((amplitude_to_dbfs(1.0) - 0.0).abs() < 1e-9);
        assert!((amplitude_to_dbfs(0.5) - (-6.0206)).abs() < 1e-3);
    }
}
