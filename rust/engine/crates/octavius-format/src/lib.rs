//! Octavius persistence format, schema management, and atomic persistence.
//!
//! Enforces the compatibility guarantee:
//! - Primary `.octavius` project files are encoded in bare Project JSON.
//! - The decoder transparently accepts bare Project JSON, legacy envelopes,
//!   and versioned format envelopes.
//! - Newer schema files are safely rejected (`FormatError::TooNew`) rather than
//!   partially parsed or corrupted.

pub mod atomic;
mod load_repair;

use load_repair::normalize_sequence_settings_on_load;
pub mod recovery;

pub use atomic::{atomic_write, cleanup_stale_temp_files, temp_path};
pub use recovery::{
    discard_candidate, recovery_root, scan_recovery_candidates, RecoveryCandidate, RecoverySession,
    SessionLock, SessionMeta, LOCK_FILE, SESSION_META_FILE, SNAPSHOT_FILE,
};

use octavius_core::model::{Project, StoredMediaProbeV1};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FORMAT_PROJECT: &str = "octavius.project";
pub const FORMAT_SNAPSHOT: &str = "octavius.snapshot";
pub const FORMAT_COMMIT: &str = "octavius.commit";
pub const FORMAT_RECOVERY: &str = "octavius.recovery";

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
pub const OLDEST_SUPPORTED_SCHEMA: u32 = 1;

/// Type definition for single-step schema migration functions.
pub type MigrationFn = fn(Value) -> Result<Value, String>;

/// Migration registry: `MIGRATIONS[i]` migrates from schema `i + 1` to `i + 2`.
pub const MIGRATIONS: &[MigrationFn] = &[];

#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error(
        "Project was created by a newer version of Octavius (schema version {found}, this version supports up to {supported}). Please update Octavius to open it."
    )]
    TooNew { found: u32, supported: u32 },

    #[error("Project schema v{found} is too old (oldest supported: v{oldest})")]
    TooOld { found: u32, oldest: u32 },

    #[error("Project schema version {found} is invalid (maximum supported: {supported}).")]
    InvalidSchemaVersion { found: u64, supported: u32 },

    #[error("File could not be parsed or is damaged: {0}")]
    Corrupt(String),

    #[error("Migration from schema v{from} failed: {reason}")]
    Migration { from: u32, reason: String },

    /// Batch 4 (D10): a sequence's persisted fps/timebase pair cannot be
    /// reconstructed safely (both invalid, or valid but contradictory).
    /// The load is refused by name — never repaired by guessing.
    #[error("Invalid sequence settings in sequence '{sequence_id}': {reason}")]
    InvalidSequenceSettings { sequence_id: String, reason: String },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// One Batch-4 (D6/D10) load repair applied by decode-time sequence
/// normalization: the sequence, field, original persisted value, repaired
/// value, and the policy reason. Carried to the UI so repairs are
/// observable (a load notice), never merely logged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadRepair {
    pub sequence_id: String,
    pub field: String,
    pub original: String,
    pub repaired: String,
    pub reason: String,
}

/// Result of loading a project file.
#[derive(Debug, Clone)]
pub struct LoadedProject {
    pub project: Project,
    pub schema_version: u32,
    pub format: Option<String>,
    pub generator: Option<String>,
    /// Decode-time sequence-settings repairs (Batch 4; empty for valid files).
    pub repairs: Vec<LoadRepair>,
}

#[derive(Serialize)]
struct EnvelopeOut<'a> {
    format: &'a str,
    schema_version: u32,
    generator: String,
    project: &'a Project,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct EnvelopeIn {
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    schema_version: Option<u32>,
    #[serde(default)]
    generator: Option<String>,
    project: Project,
}

#[derive(Deserialize)]
struct LegacyEnvelope {
    #[serde(rename = "schemaVersion")]
    schema_version: u32,
    #[serde(default)]
    octave_version: Option<String>,
    project: Project,
}

/// Writer identity string.
pub fn generator_string() -> String {
    format!("Octavius {}", env!("CARGO_PKG_VERSION"))
}

/// Encodes the main `.octavius` project file as a versioned envelope (D-29).
/// `decode` accepts both versioned envelopes and legacy bare Project JSON.
pub fn encode_project_file(project: &Project) -> Result<Vec<u8>, FormatError> {
    encode_enveloped(project, FORMAT_PROJECT, CURRENT_SCHEMA_VERSION, true)
}

/// Encodes an enveloped project payload (used for internal snapshots or recovery journals).
pub fn encode_enveloped(
    project: &Project,
    format_id: &str,
    schema_version: u32,
    pretty: bool,
) -> Result<Vec<u8>, FormatError> {
    let env = EnvelopeOut {
        format: format_id,
        schema_version,
        generator: generator_string(),
        project,
    };
    let bytes = if pretty {
        serde_json::to_vec_pretty(&env)?
    } else {
        serde_json::to_vec(&env)?
    };
    Ok(bytes)
}

/// Decodes a project payload from bytes, transparently accepting:
/// 1. Versioned envelopes (`format: "octavius.*"`)
/// 2. Legacy envelope (`schemaVersion: 1`, `project: {...}`)
/// 3. Bare TS-compatible Project JSON
pub fn decode(bytes: &[u8]) -> Result<LoadedProject, FormatError> {
    let mut raw_val: Value = serde_json::from_slice(bytes)
        .map_err(|e| FormatError::Corrupt(format!("Invalid JSON syntax: {e}")))?;

    // Case 1: Versioned envelope with format and schema_version
    if let (Some(format_val), Some(schema_val)) = (raw_val.get("format"), raw_val.get("schema_version")) {
        if let (Some(format_str), Some(found_version)) = (format_val.as_str(), schema_val.as_u64()) {
            let found = match u32::try_from(found_version) {
                Ok(version) => version,
                Err(_) => {
                    return Err(FormatError::InvalidSchemaVersion {
                        found: found_version,
                        supported: CURRENT_SCHEMA_VERSION,
                    });
                }
            };
            if found > CURRENT_SCHEMA_VERSION {
                return Err(FormatError::TooNew {
                    found,
                    supported: CURRENT_SCHEMA_VERSION,
                });
            }
            if found < OLDEST_SUPPORTED_SCHEMA {
                return Err(FormatError::TooOld {
                    found,
                    oldest: OLDEST_SUPPORTED_SCHEMA,
                });
            }

            // Run migrations if found < current
            let mut migrated_doc = raw_val.clone();
            for ver in found..CURRENT_SCHEMA_VERSION {
                let idx = (ver - 1) as usize;
                if let Some(migration) = MIGRATIONS.get(idx) {
                    migrated_doc = migration(migrated_doc)
                        .map_err(|reason| FormatError::Migration { from: ver, reason })?;
                }
            }

            let mut migrated_doc = migrated_doc;
            let repairs = normalize_sequence_settings_on_load(&mut migrated_doc)?;
            let env: EnvelopeIn = serde_json::from_value(migrated_doc)
                .map_err(|e| FormatError::Corrupt(format!("Envelope deserialization error: {e}")))?;

            let mut project = env.project;
            validate_media_probes(&mut project)?;
            normalize_duration_on_load(&mut project);
            return Ok(LoadedProject {
                project,
                schema_version: CURRENT_SCHEMA_VERSION,
                format: Some(format_str.to_string()),
                generator: env.generator,
                repairs,
            });
        }
    }

    // Case 2: Legacy envelope (`schemaVersion` + `project` without `format`)
    if raw_val.get("schemaVersion").is_some() && raw_val.get("project").is_some() && raw_val.get("clips").is_none() {
        let repairs = normalize_sequence_settings_on_load(&mut raw_val)?;
        let legacy: LegacyEnvelope = serde_json::from_value(raw_val)
            .map_err(|e| FormatError::Corrupt(format!("Legacy envelope error: {e}")))?;
        if legacy.schema_version > CURRENT_SCHEMA_VERSION {
            return Err(FormatError::TooNew {
                found: legacy.schema_version,
                supported: CURRENT_SCHEMA_VERSION,
            });
        }
        let mut project = legacy.project;
        validate_media_probes(&mut project)?;
        normalize_duration_on_load(&mut project);
        return Ok(LoadedProject {
            project,
            schema_version: legacy.schema_version,
            format: Some("legacy.octavius".to_string()),
            generator: legacy.octave_version,
            repairs,
        });
    }

    // Case 3: Bare Project JSON
    migrate_legacy_transition_placement(&mut raw_val);
    let repairs = normalize_sequence_settings_on_load(&mut raw_val)?;
    let mut project: Project = serde_json::from_value(raw_val)
        .map_err(|e| FormatError::Corrupt(format!("Bare project parse failed: {e}")))?;
    validate_media_probes(&mut project)?;
    normalize_duration_on_load(&mut project);

    Ok(LoadedProject {
        project,
        schema_version: CURRENT_SCHEMA_VERSION,
        format: None,
        generator: None,
        repairs,
    })
}

/// Validate and normalize `MediaAsset.probe` at the persistence boundary.
/// Version 1 payloads are validated against `StoredMediaProbeV1`; legacy
/// untyped probe objects are normalized to `StoredMediaProbeV1` while
/// preserving `streams`/`format`/unknown fields in `extra`; non-object
/// probes or unsupported schema versions are rejected fail-closed.
fn validate_media_probes(project: &mut Project) -> Result<(), FormatError> {
    for asset in &mut project.media_assets {
        let Some(value) = asset.probe.as_ref() else { continue };
        let Some(object) = value.as_object() else {
            return Err(FormatError::Corrupt(format!(
                "media asset '{}' has non-object probe metadata",
                asset.id
            )));
        };
        let typed: StoredMediaProbeV1 = if let Some(version) = object.get("schemaVersion") {
            if version.as_u64() != Some(1) {
                return Err(FormatError::Corrupt(format!(
                    "media asset '{}' has unsupported probe schema version {version}",
                    asset.id
                )));
            }
            serde_json::from_value(value.clone()).map_err(|error| {
                FormatError::Corrupt(format!(
                    "media asset '{}' has invalid probe metadata: {error}",
                    asset.id
                ))
            })?
        } else {
            normalize_legacy_media_probe(object).map_err(|reason| {
                FormatError::Corrupt(format!(
                    "media asset '{}' has invalid legacy probe metadata: {reason}",
                    asset.id
                ))
            })?
        };
        typed.validate().map_err(|reason| {
            FormatError::Corrupt(format!(
                "media asset '{}' has invalid probe metadata: {reason}",
                asset.id
            ))
        })?;
        asset.probe = Some(serde_json::to_value(typed).map_err(|error| {
            FormatError::Corrupt(format!(
                "media asset '{}' probe normalization failed: {error}",
                asset.id
            ))
        })?);
    }
    Ok(())
}

fn parse_ffprobe_rate(raw: &str) -> Option<f64> {
    if let Some((n, d)) = raw.split_once('/') {
        let num: f64 = n.trim().parse().ok()?;
        let den: f64 = d.trim().parse().ok()?;
        if num > 0.0 && den > 0.0 {
            let fps = num / den;
            return fps.is_finite().then_some(fps);
        }
        return None;
    }
    let fps: f64 = raw.trim().parse().ok()?;
    (fps.is_finite() && fps > 0.0).then_some(fps)
}

fn normalize_legacy_media_probe(
    object: &serde_json::Map<String, Value>,
) -> Result<StoredMediaProbeV1, &'static str> {
    let duration_ms = object
        .get("durationMs")
        .and_then(|v| v.as_f64())
        .or_else(|| {
            object
                .get("format")
                .and_then(|f| f.get("duration"))
                .and_then(|d| {
                    d.as_f64()
                        .or_else(|| d.as_str().and_then(|s| s.parse::<f64>().ok()))
                })
                .map(|secs| secs * 1000.0)
        });
    let format_name = object
        .get("formatName")
        .and_then(|v| v.as_str())
        .or_else(|| {
            object
                .get("format")
                .and_then(|f| f.get("format_name"))
                .and_then(|v| v.as_str())
        })
        .map(str::to_string);

    let streams = object.get("streams").and_then(|s| s.as_array());
    let video_stream = streams.and_then(|arr| {
        arr.iter()
            .find(|s| s.get("codec_type").and_then(|t| t.as_str()) == Some("video"))
    });
    let audio_stream = streams.and_then(|arr| {
        arr.iter()
            .find(|s| s.get("codec_type").and_then(|t| t.as_str()) == Some("audio"))
    });

    let width = video_stream
        .and_then(|s| s.get("width"))
        .and_then(|v| v.as_u64())
        .and_then(|n| u32::try_from(n).ok());
    let height = video_stream
        .and_then(|s| s.get("height"))
        .and_then(|v| v.as_u64())
        .and_then(|n| u32::try_from(n).ok());
    let video_codec = video_stream
        .and_then(|s| s.get("codec_name"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let fps = video_stream
        .and_then(|s| s.get("avg_frame_rate"))
        .and_then(|v| v.as_str())
        .and_then(parse_ffprobe_rate);

    let audio_codec = audio_stream
        .and_then(|s| s.get("codec_name"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let sample_rate = audio_stream
        .and_then(|s| s.get("sample_rate"))
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
        })
        .and_then(|n| u32::try_from(n).ok());
    let channels = audio_stream
        .and_then(|s| s.get("channels"))
        .and_then(|v| v.as_u64())
        .and_then(|n| u16::try_from(n).ok());

    let mut extra = std::collections::BTreeMap::new();
    for (k, v) in object {
        extra.insert(k.clone(), v.clone());
    }

    Ok(StoredMediaProbeV1 {
        schema_version: 1,
        duration_ms,
        width,
        height,
        fps,
        sample_rate,
        channels,
        format_name,
        video_codec,
        audio_codec,
        rotation_deg: None,
        vfr: false,
        extra,
    })
}

/// Phase 4 D5 load normalization (explicit, documented): the persisted
/// root duration is grow-only declared length. Legacy files may carry a
/// stored value below their content end (delete-shrink era) — raise it to
/// the ceiled content end on load. Never shrinks; empty timelines keep
/// their stored value. Applied only at file decode, never to VCS snapshot
/// bytes (historical snapshots stay byte-identical).
// Sequence-settings load normalization lives in `load_repair` (Batch 4).
fn normalize_duration_on_load(project: &mut Project) {
    let content_end = octavius_core::selectors::content_end_ms(project);
    let root_id = project.root_sequence_id.clone();
    if let Some(seq) = project.sequences.get_mut(&root_id) {
        if content_end > seq.duration {
            seq.duration = content_end;
        }
    }
}

/// Older projects were written before `Transition.placement` became mandatory.
/// Derive the value from the same rule the reducer uses: a transition with an
/// incoming clip is BETWEEN, otherwise OUT. This keeps old projects readable
/// without guessing a disruptive default (the enum's `Default` is IN).
fn migrate_legacy_transition_placement(value: &mut Value) {
    let Some(transitions) = value
        .get_mut("transitions")
        .and_then(|v| v.as_object_mut())
    else {
        return;
    };
    for transition in transitions.values_mut() {
        let Some(obj) = transition.as_object_mut() else {
            continue;
        };
        if obj.contains_key("placement") {
            continue;
        }
        let has_incoming = obj
            .get("incomingClipId")
            .and_then(|v| v.as_str())
            .map(|id| !id.is_empty())
            .unwrap_or(false);
        let placement = if has_incoming { "BETWEEN" } else { "OUT" };
        obj.insert("placement".to_string(), Value::String(placement.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octavius_core::fixtures::create_test_project;

    #[test]
    fn text_edits_survive_project_file_roundtrip() {
        use octavius_core::commands::{EditorCommand, TextEdit, TextWordTarget};
        use octavius_core::reducer::{reduce, semantic_text::edit_text, text};
        use serde_json::json;

        let mut project = octavius_core::model::create_empty_project("Text persistence");
        let mut track = text::make_text_track(0);
        track.track_type = octavius_core::model::TrackType::Caption;
        track.group = octavius_core::model::TrackGroup::Subtitle;
        let track_id = track.id.clone();
        assert!(reduce(&mut project, EditorCommand::AddTrack { track }));
        let mut clip = text::make_text_clip(&track_id, 0.0, true);
        clip.id = "caption".into();
        clip.details = json!({"text":"hello world", "words":[
            {"word":"hello","start":0,"end":500},
            {"word":"world","start":500,"end":1000}], "futureField":{"keep":true}});
        assert!(reduce(&mut project, EditorCommand::AddClip { clip, trackId: Some(track_id) }));
        assert!(edit_text(&mut project, "caption", TextEdit::Properties {
            patch: json!({"color":"#123456", "fontSize":42}),
            target: Some(TextWordTarget { expected_text: "hello world".into(),
                expected_words: vec!["hello".into(), "world".into()], indices: vec![1] }),
        }));
        let expected = project.clips["caption"].details.clone();
        let loaded = decode(&encode_project_file(&project).unwrap()).unwrap();
        assert_eq!(loaded.project.clips["caption"].details, expected);
        assert_eq!(expected["wordColors"]["1"], "#123456");
        assert_eq!(expected["futureField"]["keep"], true);
    }

    #[test]
    fn bare_project_round_trip() {
        let proj = create_test_project("Roundtrip Test");
        let bytes = encode_project_file(&proj).expect("encode");
        let loaded = decode(&bytes).expect("decode");

        assert_eq!(loaded.project.name, "Roundtrip Test");
        assert_eq!(loaded.project.tracks.len(), proj.tracks.len());
        assert_eq!(loaded.project.clips.len(), proj.clips.len());
        assert_eq!(loaded.project.transitions.len(), proj.transitions.len());
        assert_eq!(loaded.schema_version, CURRENT_SCHEMA_VERSION);
    }

    #[test]
    fn media_probe_v1_round_trips_and_keeps_unknown_fields() {
        let mut project = create_test_project("Probe V1");
        let probe = serde_json::json!({
            "schemaVersion": 1,
            "durationMs": 1500.0,
            "width": 640,
            "height": 360,
            "fps": 29.97,
            "formatName": "mov,mp4",
            "videoCodec": "h264",
            "futureField": { "source": "camera", "flags": [1, 2] }
        });
        project.media_assets[0].probe = Some(probe.clone());

        let bytes = encode_project_file(&project).expect("encode");
        let loaded = decode(&bytes).expect("decode");
        let stored = loaded.project.media_assets[0].probe.as_ref().expect("probe");
        assert_eq!(stored["schemaVersion"], 1);
        assert_eq!(stored["durationMs"], 1500.0);
        assert_eq!(stored["videoCodec"], "h264");
        assert_eq!(stored["futureField"], probe["futureField"]);

        let second = decode(&encode_project_file(&loaded.project).expect("re-encode"))
            .expect("decode again");
        assert_eq!(second.project.media_assets[0].probe.as_ref(), Some(stored));

        let enveloped = encode_enveloped(&project, FORMAT_SNAPSHOT, CURRENT_SCHEMA_VERSION, false)
            .expect("encode snapshot");
        let snapshot = decode(&enveloped).expect("decode snapshot");
        assert_eq!(snapshot.project.media_assets[0].probe.as_ref(), Some(stored));
    }

    #[test]
    fn legacy_untyped_media_probe_survives_project_round_trip() {
        let mut project = create_test_project("Legacy Probe");
        let probe = serde_json::json!({
            "streams": [{ "codec_type": "video", "codec_name": "h264", "width": 1280, "height": 720, "avg_frame_rate": "24000/1001" }],
            "format": { "duration": "1.5", "format_name": "mov,mp4" },
            "customLegacyTag": "keep-me"
        });
        project.media_assets[0].probe = Some(probe.clone());
        let loaded = decode(&encode_project_file(&project).expect("encode"))
            .expect("decode legacy probe");
        let normalized = loaded.project.media_assets[0].probe.as_ref().expect("normalized probe");
        assert_eq!(normalized["schemaVersion"], 1);
        assert_eq!(normalized["durationMs"], 1500.0);
        assert_eq!(normalized["videoCodec"], "h264");
        assert_eq!(normalized["width"], 1280);
        assert_eq!(normalized["height"], 720);
        assert_eq!(normalized["formatName"], "mov,mp4");
        assert_eq!(normalized["streams"], probe["streams"]);
        assert_eq!(normalized["format"], probe["format"]);
        assert_eq!(normalized["customLegacyTag"], "keep-me");

        let legacy_envelope = serde_json::json!({
            "schemaVersion": 1,
            "project": project
        });
        let legacy = decode(&serde_json::to_vec(&legacy_envelope).expect("legacy bytes"))
            .expect("decode legacy envelope");
        assert_eq!(legacy.project.media_assets[0].probe, loaded.project.media_assets[0].probe);

        // Save normalized canonical project and reload: semantic equality holds.
        let resaved = encode_project_file(&loaded.project).expect("resave");
        let reloaded = decode(&resaved).expect("reload");
        assert_eq!(reloaded.project.media_assets[0].probe, loaded.project.media_assets[0].probe);
    }

    #[test]
    fn legacy_probe_missing_streams_and_format_still_normalizes_and_preserves_unknowns() {
        let mut project = create_test_project("Missing Streams And Format");
        project.media_assets[0].probe = Some(serde_json::json!({ "customTag": "preserved" }));
        let loaded = decode(&encode_project_file(&project).expect("encode")).expect("decode");
        let norm = loaded.project.media_assets[0].probe.as_ref().unwrap();
        assert_eq!(norm["schemaVersion"], 1);
        assert_eq!(norm["customTag"], "preserved");
    }

    #[test]
    fn minimal_v1_probe_with_missing_optional_fields_is_accepted() {
        let mut project = create_test_project("Minimal V1 Probe");
        project.media_assets[0].probe = Some(serde_json::json!({ "schemaVersion": 1 }));
        let loaded = decode(&encode_project_file(&project).expect("encode"))
            .expect("decode minimal v1 probe");
        let stored = loaded.project.media_assets[0].probe.as_ref().expect("probe");
        assert_eq!(stored["schemaVersion"], 1);
        assert_eq!(stored["vfr"], false);
    }

    #[test]
    fn unsupported_or_malformed_media_probe_version_is_rejected() {
        for probe in [
            serde_json::json!(42),
            serde_json::json!(["not", "an", "object"]),
            serde_json::json!({ "schemaVersion": 2 }),
            serde_json::json!({ "schemaVersion": 1, "width": "640" }),
            serde_json::json!({ "schemaVersion": 1, "fps": 0.0 }),
            serde_json::json!({ "schemaVersion": 1, "sampleRate": 0 }),
        ] {
            let mut project = create_test_project("Invalid Probe");
            project.media_assets[0].probe = Some(probe);
            let bytes = encode_project_file(&project).expect("encode");
            assert!(matches!(decode(&bytes), Err(FormatError::Corrupt(_))));
        }
    }

    #[test]
    fn legacy_transition_without_placement_loads_and_keeps_semantics() {
        let proj = create_test_project("Legacy Placement Test");
        let mut raw = serde_json::to_value(&proj).expect("serialize");
        let transitions = raw
            .get_mut("transitions")
            .and_then(|v| v.as_object_mut())
            .expect("transitions");
        let first = transitions.values_mut().next().expect("one transition");
        first.as_object_mut().expect("object").remove("placement");

        let loaded = decode(&serde_json::to_vec(&raw).expect("bytes")).expect("decode legacy transition");
        let transition = loaded.project.transitions.values().next().expect("transition");
        assert_eq!(
            transition.placement,
            octavius_core::model::TransitionPlacement::Between
        );
    }

    #[test]
    fn enveloped_project_round_trip() {
        let proj = create_test_project("Enveloped Test");
        let bytes = encode_enveloped(&proj, FORMAT_PROJECT, CURRENT_SCHEMA_VERSION, false).expect("encode");
        let loaded = decode(&bytes).expect("decode");

        assert_eq!(loaded.project.name, "Enveloped Test");
        assert_eq!(loaded.format, Some(FORMAT_PROJECT.to_string()));
    }

    /// Phase 4 D5: decode-time normalization raises a stored root duration
    /// that is below the (ceiled, root-track-scoped) content end — the
    /// delete-shrink-era legacy shape — and never shrinks a stored value
    /// that already covers content.
    #[test]
    fn decode_normalizes_duration_up_to_content_end_d5() {
        // `create_test_project` content end is 12000 (clip2 display.to),
        // stored default is 10000.
        let mut proj = create_test_project("D5 Normalize Test");
        let root_id = proj.root_sequence_id.clone();
        proj.sequences.get_mut(&root_id).unwrap().duration = 2_000.0;
        let bytes = encode_project_file(&proj).expect("encode");
        let loaded = decode(&bytes).expect("decode");
        assert_eq!(
            loaded.project.sequences[&root_id].duration, 12_000.0,
            "stored below content end must be raised on load"
        );

        let mut proj = create_test_project("D5 Preserve Test");
        let root_id = proj.root_sequence_id.clone();
        proj.sequences.get_mut(&root_id).unwrap().duration = 42_000.0;
        let bytes = encode_project_file(&proj).expect("encode");
        let loaded = decode(&bytes).expect("decode");
        assert_eq!(
            loaded.project.sequences[&root_id].duration, 42_000.0,
            "stored above content end must be preserved verbatim"
        );
    }

    #[test]
    fn legacy_envelope_backward_compatibility() {
        let proj = create_test_project("Legacy Envelope Test");
        let legacy_json = serde_json::json!({
            "schemaVersion": 1,
            "octave_version": "0.0.9",
            "project": proj
        });
        let bytes = serde_json::to_vec(&legacy_json).unwrap();
        let loaded = decode(&bytes).expect("decode legacy");

        assert_eq!(loaded.project.name, "Legacy Envelope Test");
        assert_eq!(loaded.schema_version, 1);
    }

    #[test]
    fn newer_schema_is_safely_refused() {
        let proj = create_test_project("Future Project");
        let future_json = serde_json::json!({
            "format": FORMAT_PROJECT,
            "schema_version": 999,
            "generator": "Octavius 99.0",
            "project": proj
        });
        let bytes = serde_json::to_vec(&future_json).unwrap();
        let err = decode(&bytes).unwrap_err();

        match err {
            FormatError::TooNew { found, supported } => {
                assert_eq!(found, 999);
                assert_eq!(supported, CURRENT_SCHEMA_VERSION);
            }
            other => panic!("Expected TooNew error, got {other:?}"),
        }
    }

    /// Regression: a schema version above u32::MAX used to wrap to a small
    /// number (`found_version as u32`) and be accepted as a current file.
    #[test]
    fn overflowing_schema_version_is_safely_refused() {
        for bad in [1u64 << 32, u64::MAX] {
            let proj = create_test_project("Overflow Schema");
            let future_json = serde_json::json!({
                "format": FORMAT_PROJECT,
                "schema_version": bad,
                "generator": "Octavius 99.0",
                "project": proj
            });
            let bytes = serde_json::to_vec(&future_json).expect("bytes");
            let err = decode(&bytes).expect_err("overflowing schema must be rejected");
            match err {
                FormatError::InvalidSchemaVersion { found, supported } => {
                    assert_eq!(found, bad);
                    assert_eq!(supported, CURRENT_SCHEMA_VERSION);
                }
                other => panic!("Expected InvalidSchemaVersion for {bad}, got {other:?}"),
            }
        }
    }

    // ── Batch 4 (D6 + D10) load policy ───────────────────────────────────

    fn raw_project() -> Value {
        let proj = create_test_project("D6D10 Test");
        serde_json::to_value(&proj).expect("serialize fixture")
    }

    fn root_id(raw: &Value) -> String {
        raw["rootSequenceId"].as_str().expect("root id").to_string()
    }

    fn root_seq_mut(raw: &mut Value) -> &mut serde_json::Map<String, Value> {
        let id = root_id(raw);
        raw["sequences"][&id].as_object_mut().expect("root sequence object")
    }

    fn decode_raw(raw: &Value) -> Result<LoadedProject, FormatError> {
        decode(&serde_json::to_vec(raw).expect("bytes"))
    }

    #[test]
    fn d6d10_valid_project_preserved_with_empty_ledger() {
        let mut raw = raw_project();
        let id = root_id(&raw);
        {
            let seq = root_seq_mut(&mut raw);
            seq["canvas"] = serde_json::json!({ "width": 1920, "height": 1080 });
            seq["fps"] = serde_json::json!(24000.0 / 1001.0);
            seq["timebase"] = serde_json::json!({ "num": 24000, "den": 1001 });
        }
        let loaded = decode_raw(&raw).expect("valid project must load");
        assert!(loaded.repairs.is_empty(), "valid project needs no repairs: {:?}", loaded.repairs);
        let seq = &loaded.project.sequences[&id];
        assert_eq!((seq.canvas.width, seq.canvas.height), (1920, 1080));
        assert_eq!(seq.timebase, Some(octavius_core::model::SequenceTimebase { num: 24000, den: 1001 }));
    }

    #[test]
    fn d10_fps_valid_timebase_invalid_derives_timebase() {
        let mut raw = raw_project();
        let id = root_id(&raw);
        {
            let seq = root_seq_mut(&mut raw);
            seq["fps"] = serde_json::json!(30000.0 / 1001.0);
            seq["timebase"] = serde_json::json!({ "num": 30000, "den": 0 });
        }
        let loaded = decode_raw(&raw).expect("derivable project must load");
        let seq = &loaded.project.sequences[&id];
        assert_eq!(seq.timebase, Some(octavius_core::model::SequenceTimebase { num: 30000, den: 1001 }));
        assert_eq!(loaded.repairs.len(), 1);
        assert_eq!(loaded.repairs[0].field, "timebase");
        assert_eq!(loaded.repairs[0].repaired, "30000/1001");
        assert_eq!(loaded.repairs[0].sequence_id, id);
    }

    #[test]
    fn d10_timebase_valid_fps_invalid_derives_fps() {
        // fps = 0
        let mut raw = raw_project();
        let id = root_id(&raw);
        {
            let seq = root_seq_mut(&mut raw);
            seq["fps"] = serde_json::json!(0);
            seq["timebase"] = serde_json::json!({ "num": 24000, "den": 1001 });
        }
        let loaded = decode_raw(&raw).expect("derivable project must load");
        assert_eq!(loaded.project.sequences[&id].fps, 24000.0 / 1001.0);
        assert!(loaded.repairs.iter().any(|r| r.field == "fps" && r.original == "0"));

        // fps key entirely missing
        let mut raw = raw_project();
        let id2 = root_id(&raw);
        {
            let seq = root_seq_mut(&mut raw);
            seq.remove("fps");
            seq["timebase"] = serde_json::json!({ "num": 30, "den": 1 });
        }
        let loaded = decode_raw(&raw).expect("missing fps must derive from timebase");
        assert_eq!(loaded.project.sequences[&id2].fps, 30.0);
    }

    #[test]
    fn d10_both_invalid_and_contradictory_reject_by_name() {
        // Both invalid (fps 0 + den 0)
        let mut raw = raw_project();
        let id = root_id(&raw);
        {
            let seq = root_seq_mut(&mut raw);
            seq["fps"] = serde_json::json!(0);
            seq["timebase"] = serde_json::json!({ "num": 30, "den": 0 });
        }
        match decode_raw(&raw) {
            Err(FormatError::InvalidSequenceSettings { sequence_id, reason }) => {
                assert_eq!(sequence_id, id);
                assert!(reason.contains("both fps"), "{reason}");
                assert!(reason.contains("no silent default"), "{reason}");
            }
            other => panic!("expected InvalidSequenceSettings, got {other:?}"),
        }

        // Both missing
        let mut raw = raw_project();
        {
            let seq = root_seq_mut(&mut raw);
            seq.remove("fps");
            seq.remove("timebase");
        }
        assert!(matches!(
            decode_raw(&raw),
            Err(FormatError::InvalidSequenceSettings { .. })
        ));

        // Valid but contradictory: fps 30 vs timebase 24/1
        let mut raw = raw_project();
        {
            let seq = root_seq_mut(&mut raw);
            seq["fps"] = serde_json::json!(30);
            seq["timebase"] = serde_json::json!({ "num": 24, "den": 1 });
        }
        match decode_raw(&raw) {
            Err(FormatError::InvalidSequenceSettings { reason, .. }) => {
                assert!(reason.contains("contradicts"), "{reason}");
                assert!(reason.contains("refusing to guess"), "{reason}");
            }
            other => panic!("expected contradiction rejection, got {other:?}"),
        }
    }

    #[test]
    fn d6_canvas_pair_fallback_and_preservation() {
        // Missing canvas → canonical portrait pair
        let mut raw = raw_project();
        let id = root_id(&raw);
        root_seq_mut(&mut raw).remove("canvas");
        let loaded = decode_raw(&raw).expect("missing canvas must repair");
        let seq = &loaded.project.sequences[&id];
        assert_eq!((seq.canvas.width, seq.canvas.height), (1080, 1920));
        assert!(loaded.repairs.iter().any(|r| r.field == "canvas" && r.original == "missing"));

        // Partial / zero / over-bound sides → whole-pair fallback
        for canvas in [
            serde_json::json!({ "width": 1920 }),
            serde_json::json!({ "width": 0, "height": 1080 }),
            serde_json::json!({ "width": 20000, "height": 100 }),
            serde_json::json!({ "width": 16384, "height": 16384 }),
            serde_json::json!({ "width": 1920.5, "height": 1080 }),
        ] {
            let mut raw = raw_project();
            let id = root_id(&raw);
            root_seq_mut(&mut raw)["canvas"] = canvas.clone();
            let loaded = decode_raw(&raw).expect("invalid canvas must repair");
            let seq = &loaded.project.sequences[&id];
            assert_eq!((seq.canvas.width, seq.canvas.height), (1080, 1920), "canvas {canvas}");
        }
    }

    #[test]
    fn d10_noncanonical_timebase_canonicalizes_and_par_repairs() {
        let mut raw = raw_project();
        let id = root_id(&raw);
        {
            let seq = root_seq_mut(&mut raw);
            seq["fps"] = serde_json::json!(24);
            seq["timebase"] = serde_json::json!({ "num": 48, "den": 2 });
            seq["pixelAspect"] = serde_json::json!({ "num": 8, "den": 0 });
        }
        let loaded = decode_raw(&raw).expect("canonicalizable project must load");
        let seq = &loaded.project.sequences[&id];
        assert_eq!(seq.timebase, Some(octavius_core::model::SequenceTimebase { num: 24, den: 1 }));
        assert_eq!(
            seq.pixel_aspect,
            Some(octavius_core::model::PixelAspect { num: 1, den: 1 })
        );
        assert!(loaded.repairs.iter().any(|r| r.field == "timebase" && r.repaired == "24/1"));
        assert!(loaded.repairs.iter().any(|r| r.field == "pixelAspect" && r.repaired == "1:1"));
    }

    #[test]
    fn d10_malformed_json_and_envelope_paths() {
        // Syntactically malformed JSON is Corrupt, never a partial load.
        match decode(b"{not json") {
            Err(FormatError::Corrupt(_)) => {}
            other => panic!("expected Corrupt, got {other:?}"),
        }

        // Legacy envelope: canvas repair applies inside the envelope too.
        let mut raw = raw_project();
        let id = root_id(&raw);
        root_seq_mut(&mut raw).remove("canvas");
        let legacy = serde_json::json!({ "schemaVersion": 1, "project": raw });
        let loaded = decode(&serde_json::to_vec(&legacy).expect("bytes")).expect("legacy envelope loads");
        assert_eq!(
            (loaded.project.sequences[&id].canvas.width, loaded.project.sequences[&id].canvas.height),
            (1080, 1920)
        );

        // Versioned envelope: contradictory pair rejects by name.
        let mut raw = raw_project();
        {
            let seq = root_seq_mut(&mut raw);
            seq["fps"] = serde_json::json!(30);
            seq["timebase"] = serde_json::json!({ "num": 24, "den": 1 });
        }
        let enveloped = serde_json::json!({
            "format": FORMAT_PROJECT,
            "schema_version": CURRENT_SCHEMA_VERSION,
            "project": raw,
        });
        assert!(matches!(
            decode(&serde_json::to_vec(&enveloped).expect("bytes")),
            Err(FormatError::InvalidSequenceSettings { .. })
        ));
    }
}

