//! Typed, versioned configuration. Every threshold comes from data, never code.

use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};

use crate::types::Intensity;

const CONFIG_JSON: &str = include_str!("../assets/pipeline-config.json");
const POWER_WORDS_JSON: &str = include_str!("../assets/power_words.json");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IntensityLevel {
    pub max_per_segment: usize,
    pub divisor: usize,
    #[serde(default)]
    pub prompt_strength: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PowerWordRules {
    pub schema_version: String,
    pub priority_weights: BTreeMap<String, i32>,
    pub categories: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    pub fillers: Vec<String>,
    pub intensity: BTreeMap<String, IntensityLevel>,
    pub short_segment_threshold: usize,
    pub number_detection: NumberDetection,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NumberDetection {
    pub pattern: String,
    #[serde(default)]
    pub notes: String,
}

impl PowerWordRules {
    pub fn get() -> &'static PowerWordRules {
        static RULES: std::sync::OnceLock<PowerWordRules> = std::sync::OnceLock::new();
        RULES.get_or_init(|| serde_json::from_str(POWER_WORDS_JSON).expect("embedded power words are valid"))
    }

    pub fn fillers(&self) -> std::collections::BTreeSet<&str> {
        self.fillers.iter().map(String::as_str).collect()
    }

    pub fn level(&self, intensity: Intensity) -> &IntensityLevel {
        let key = match intensity {
            Intensity::None => "none",
            Intensity::Light => "light",
            Intensity::Medium => "medium",
            Intensity::Aggressive => "aggressive",
        };
        self.intensity.get(key).expect("all intensity levels present")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegacyValues {
    #[serde(flatten)]
    pub rest: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ConfigValues {
    pub dual_score_threshold: f64,
    pub align_avg_threshold: f64,
    pub confidence_reprocess: f64,
    pub confidence_dim: f64,
    pub confidence_micro_realign: f64,
    pub noisy_snr_threshold: f64,
    pub noisy_dual_delta: f64,
    pub noisy_align_delta: f64,
    pub fast_speech_threshold: f64,
    pub fast_speech_align_delta: f64,
    pub semantic_weight: f64,
    pub keyword_weight: f64,
    pub align_low_ratio_max: f64,
    pub align_word_threshold: f64,
    pub chunk_size_normal: f64,
    pub chunk_overlap_normal: f64,
    pub chunk_size_strict: f64,
    pub chunk_overlap_strict: f64,
    pub sentence_max_words: usize,
    pub sentence_max_words_strict: usize,
    pub prosody_pause_threshold: f64,
    pub retry_groq: usize,
    pub retry_llm: usize,
    pub retry_align: usize,
    pub overlap_tolerance: f64,
    pub drift_min_gap: f64,
    pub micro_realign_window: f64,
    pub embed_batch_size: usize,
    pub lm_check_min_score: f64,
    pub min_score_fallback: f64,
    pub confidence_hindi: f64,
    pub confidence_english: f64,
    pub confidence_hinglish: f64,
    pub max_word_diff_ratio: f64,
    pub short_segment_threshold: usize,
    pub default_intensity: String,
    pub confidence_language_bug_compat: bool,
    pub intensity_levels: BTreeMap<String, IntensityLevel>,
    pub priority_weights: BTreeMap<String, i32>,
    #[serde(default)]
    pub legacy: Option<LegacyValues>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PipelineConfig {
    pub schema_version: String,
    pub values: ConfigValues,
    /// O-07: exact source heuristic by default; priority ranking is opt-in.
    #[serde(default)]
    pub enable_priority_ranking: bool,
    /// O-03: fix the confidence language bug only when explicitly enabled.
    #[serde(default = "default_true")]
    pub fix_confidence_language_bug: bool,
}

fn default_true() -> bool { true }

impl Default for PipelineConfig {
    fn default() -> Self {
        let mut cfg: PipelineConfig = serde_json::from_str(CONFIG_JSON).expect("embedded config is valid");
        cfg.enable_priority_ranking = false;
        cfg.fix_confidence_language_bug = false;
        cfg
    }
}

impl PipelineConfig {
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("config is serializable")
    }

    pub fn is_compat_confidence(&self) -> bool {
        self.values.confidence_language_bug_compat && !self.fix_confidence_language_bug
    }

    pub fn level(&self, intensity: Intensity) -> &IntensityLevel {
        let key = intensity.as_str();
        self.values.intensity_levels.get(key).expect("all intensity levels present")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T-001 — defaults equal the authoritative dataset.
    #[test]
    fn t001_config_defaults_match_source() {
        let doc = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../docs/20_SUBSYSTEM_SPECS/CAPTION_ENGINE_OFFLINE_PORT/02_DATASETS/pipeline-config.json"
        )).expect("doc dataset readable");
        let expected: PipelineConfig = serde_json::from_str(&doc).unwrap();
        assert_eq!(PipelineConfig::default().values, expected.values);
        assert_eq!(PipelineConfig::default().schema_version, crate::types::SCHEMA_VERSION);
    }

    /// T-002 — serialize/deserialize round trip is stable.
    #[test]
    fn t002_config_roundtrip() {
        let cfg = PipelineConfig::default();
        let again: PipelineConfig = serde_json::from_str(&cfg.to_json()).unwrap();
        assert_eq!(cfg, again);
        assert_eq!(cfg.to_json(), again.to_json());
    }

    /// T-003 — schema version present.
    #[test]
    fn t003_config_version_present() {
        assert_eq!(PipelineConfig::default().schema_version, "1.0.0");
    }

    /// T-004 — intensity levels exact.
    #[test]
    fn t004_intensity_levels_exact() {
        let c = PipelineConfig::default();
        assert_eq!(c.level(Intensity::Light).max_per_segment, 1);
        assert_eq!(c.level(Intensity::Light).divisor, 3);
        assert_eq!(c.level(Intensity::Medium).max_per_segment, 2);
        assert_eq!(c.level(Intensity::Medium).divisor, 2);
        assert_eq!(c.level(Intensity::Aggressive).max_per_segment, 3);
        assert_eq!(c.level(Intensity::Aggressive).divisor, 1);
    }

    /// T-005 — priority weight ordering.
    #[test]
    fn t005_priority_weights_order() {
        let w = &PipelineConfig::default().values.priority_weights;
        assert_eq!(w["number"], 100);
        assert_eq!(w["contrast"], 95);
        assert_eq!(w["problem"], 90);
        assert_eq!(w["adjective"], 85);
        assert_eq!(w["cta_verb"], 80);
        assert_eq!(w["business_noun"], 75);
        assert_eq!(w["urgency"], 70);
        assert_eq!(w["other"], 1);
    }

    #[test]
    fn t081_t082_t083_intensity_enums() {
        assert_eq!(Intensity::Light.max_per_segment(), 1);
        assert_eq!(Intensity::Medium.max_per_segment(), 2);
        assert_eq!(Intensity::Aggressive.max_per_segment(), 3);
    }
}
