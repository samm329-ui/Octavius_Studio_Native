//! Wire DTOs and parsing helpers for the caption bridge. Kept separate from
//! the command implementations for the repository's 320-line file limit.

use octavius_captions::models::manifest::ModelRole;
use octavius_captions::Profile;
use serde::Serialize;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelInfo {
    pub(crate) role: String,
    pub(crate) state: String,
    pub(crate) filename: String,
    pub(crate) bytes: u64,
    pub(crate) sha256: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Capabilities {
    pub(crate) total_ram_gb: u64,
    pub(crate) available_ram_gb: u64,
    pub(crate) available_disk_gb: u64,
    pub(crate) recommended_profile: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelEvent {
    pub(crate) profile: String,
    pub(crate) role: String,
    pub(crate) state: String,
    pub(crate) downloaded: u64,
    pub(crate) total: u64,
    pub(crate) percent: i32,
    pub(crate) message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GenerateProgress {
    pub(crate) job_id: String,
    pub(crate) stage: String,
    pub(crate) percent: i32,
    pub(crate) phase: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptionWordDto {
    pub(crate) text: String,
    pub(crate) start_ms: i64,
    pub(crate) end_ms: i64,
    pub(crate) score: f64,
    pub(crate) bold: bool,
    pub(crate) alignment: String,
    pub(crate) timing_confidence: Option<f32>,
    pub(crate) speaker: Option<u32>,
    pub(crate) speaker_overlap: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptionLayerDto {
    pub(crate) text: String,
    pub(crate) start_ms: i64,
    pub(crate) end_ms: i64,
    pub(crate) speaker: Option<u32>,
    pub(crate) words: Vec<CaptionWordDto>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateResult {
    pub(crate) job_id: String,
    pub(crate) layers: Vec<CaptionLayerDto>,
    pub(crate) audio_duration_s: f64,
    pub(crate) total_chunks: usize,
    pub(crate) accepted: usize,
    pub(crate) rejected: usize,
    pub(crate) avg_score: f64,
    pub(crate) job_id: String,
    pub(crate) requested_language: Option<String>,
    pub(crate) detected_language: Option<String>,
    pub(crate) detected_languages: Vec<String>,
    pub(crate) mixed_language: bool,
    pub(crate) warnings: Vec<String>,
    pub(crate) source_offset_s: f64,
    pub(crate) speaker_count: Option<usize>,
}

pub(crate) fn parse_profile(s: &str) -> Result<Profile, String> {
    match s {
        "quality" => Ok(Profile::Quality),
        "lite" => Ok(Profile::Lite),
        other => Err(format!("unknown caption profile: {other}")),
    }
}

pub(crate) fn parse_role(s: &str) -> Result<ModelRole, String> {
    match s {
        // Only roles with a real, verified manifest engine may cross the
        // bridge. "llm" is reserved and has no engine; accepting it used to
        // panic inside manifest::entry.
        "transcription" => Ok(ModelRole::Transcription),
        "llm" => Err("model role 'llm' is reserved and has no installed engine".to_string()),
        other => Err(format!("unknown model role: {other}")),
    }
}

pub(crate) fn err(e: octavius_captions::CaptionError) -> String {
    format!("{}: {}", e.code.as_str(), e.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_llm_role_is_a_typed_error() {
        assert!(parse_role("llm").is_err());
        assert!(parse_role("transcription").is_ok());
        assert!(parse_role("anything-else").is_err());
    }
}
