//! N12 persistence: save/load a `Project` to disk via `serde_json`.
//!
//! Source authority (frozen):
//! - `engine/engine-core.ts` — the `Project` shape the native model mirrors
//!   one-for-one (camelCase field alias is set on each model field).
//! - `editor.tsx:215-236` — the actual persistence contract:
//!   ```ts
//!   const PROJECT_STORAGE_KEY = "acs_project_v1";
//!   function saveProjectToStorage(project: Project): void {
//!     localStorage.setItem(PROJECT_STORAGE_KEY, JSON.stringify(project));
//!   }
//!   ```
//!   i.e. the frozen editor persists the **bare `Project` object** — there is
//!   no wrapper envelope. The native file format therefore also writes the
//!   bare project so a project saved by either editor is readable by the other
//!   (an explicit campaign goal: "scripted edits → TS-identical project JSON").
//!
//! NOTE: an earlier revision of this module wrapped the project in an invented
//! `{schemaVersion, project}` envelope and cited `engine/persistence/*` — a
//! directory that does not exist in the frozen repo. That envelope broke JSON
//! interchange; it is still *accepted* on load for backwards compatibility but
//! is no longer written.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use octavius_core::model::Project;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// TS `PROJECT_STORAGE_KEY` (editor.tsx:217). Native files use the same logical
/// key so tooling can map storage↔file without translation.
pub const PROJECT_STORAGE_KEY: &str = "acs_project_v1";

/// Legacy envelope schema version. Retained ONLY so files written by the
/// previous native revision still load. New saves are bare projects.
pub const SCHEMA_VERSION: u32 = 1;

/// Legacy wrapper. Accepted on load, never produced by `save_project_to_file`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectFile {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    #[serde(default)]
    pub octave_version: Option<String>,
    pub project: Project,
}


/// Serialize the project to JSON and write it to `path` using atomic durability.
///
/// Writes the **bare `Project`**, byte-shaped like TS `JSON.stringify(project)`
/// (editor.tsx:228), guaranteeing full compatibility with TypeScript readers.
pub fn save_project_to_file(project: &Project, path: &Path) -> Result<()> {
    save_project_atomic(project, path).map(|_| ())
}

/// Atomically persists the project and returns the written payload bytes.
pub fn save_project_atomic(project: &Project, path: &Path) -> Result<Vec<u8>> {
    let bytes = octavius_format::encode_project_file(project)
        .context("serialize bare project JSON")?;
    octavius_format::atomic_write(path, &bytes)
        .with_context(|| format!("atomic write {}", path.display()))?;
    Ok(bytes)
}

/// Load a project from disk, accepting both the TS-shaped bare project and the
/// legacy `{schemaVersion, project}` envelope.
///
/// The returned `ProjectFile` is a *view* over whatever was read: for a bare
/// project the metadata fields are synthesised so existing callers keep
/// working.
pub fn load_project_from_file(path: &Path) -> Result<(Project, ProjectFile)> {
    let raw = fs::read(path).with_context(|| format!("open {}", path.display()))?;
    let loaded = octavius_format::decode(&raw)
        .with_context(|| format!("decode project file {}", path.display()))?;
    let meta = ProjectFile {
        schema_version: loaded.schema_version,
        octave_version: loaded.generator,
        project: loaded.project.clone(),
    };
    Ok((loaded.project, meta))
}

/// Load a project from an already-deserialized JSON value (in-memory hydrate).
///
/// Same acceptance rules as [`load_project_from_file`]: a bare TS-shaped
/// project or the legacy envelope. Rejects LOUDLY on shape mismatch — a
/// hydrate that silently kept the old project while the UI showed the new one
/// is exactly the "native preview is black after reload" divergence: the
/// shell boots with an empty store while the webview restores localStorage.
///
/// The boot path (`octavius_project_hydrate`) is the primary caller: the
/// editor restores `acs_project_v1` locally and pushes the identical object
/// here so both stores start from the same project.
pub fn load_project_from_value(value: &Value) -> Result<(Project, ProjectFile)> {
    let raw = serde_json::to_vec(value).context("serialize value to JSON bytes")?;
    let loaded = octavius_format::decode(&raw).context("decode project value")?;
    let meta = ProjectFile {
        schema_version: loaded.schema_version,
        octave_version: loaded.generator,
        project: loaded.project.clone(),
    };
    Ok((loaded.project, meta))
}

/// Convenience: like `load_project_from_file` but returns just the project,
/// losing the wrapper metadata. Most callers (e.g. round-trip tests) only
/// care about the deserialized `Project`.
pub fn load_project_only(path: &Path) -> Result<Project> {
    load_project_from_file(path).map(|(p, _)| p)
}

/// Inspect the file's wrapper without deserializing the project. Used by the
/// media-pipeline loader to surface version + path cheaply.
pub fn peek_project_file(path: &Path) -> Result<Value> {
    let raw = fs::read_to_string(path).with_context(|| format!("open {}", path.display()))?;
    serde_json::from_str(&raw).with_context(|| "parse project file")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::Store as _StoreAlias;
    use octavius_core::commands::{add_clip, add_track};
    use octavius_core::model::{
        create_empty_project, ClipType, TimeRange, TrackGroup, TrackType, Transform,
    };
    use serde_json::json;

    #[test]
    fn round_trip_through_json_preserves_project() {
        let mut project = create_empty_project("n12-roundtrip");
        project.tracks.insert(
            "v1".into(),
            octavius_core::model::Track {
                id: "v1".into(),
                track_type: TrackType::Video,
                group: TrackGroup::Video,
                name: "V1".into(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["c1".into()],
                paired_track_id: None, format: None,
            solo: false,
            applied_effects: vec![],
            },
        );
        project.tracks.insert(
            "a1".into(),
            octavius_core::model::Track {
                id: "a1".into(),
                track_type: TrackType::Audio,
                group: TrackGroup::Audio,
                name: "A1".into(),
                order: 1,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                paired_track_id: None, format: None,
            solo: false,
            applied_effects: vec![],
            },
        );
        let mut store = _StoreAlias::new("test");
        // `create_empty_project` now cold-opens with the TS V1/A1 pair (uuid
        // ids); clear it so this test's explicit v1/a1 tracks are the only ones.
        store.project.tracks.clear();
        for seq in store.project.sequences.values_mut() {
            seq.track_ids.clear();
        }
        store.dispatch(add_track(project.tracks["v1"].clone()));
        store.dispatch(add_track(project.tracks["a1"].clone()));
        store.dispatch(add_clip(
            octavius_core::model::Clip {
                id: "c1".into(),
                clip_type: ClipType::ColorMatte,
                track_id: "v1".into(),
                asset_id: None,
                name: "c1".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 1500.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 1500.0,
                },
                transform: Transform::default(),
                details: json!({"color": "#aabbcc", "cropTop": 25.0}),
                applied_effects: vec![],
                effect_ids: vec![],
                keyframe_ids: vec![],
                metadata: None,
                link_group_id: None,
                is_rotoscope_subject: false,
                rotoscope_source_track_id: None,
                rotoscope_matte_set_id: None,
                rotoscope_matte_version: None,
                rotoscope_matte_quality: None,
                label: None,
                is_merged: false,
                merged_clip_data: None,
                source_fps: None,
                source_duration: None,
                insertion_in: None,
                insertion_out: None,
            },
            None,
        ));

        let dir = std::env::temp_dir().join("octavius-n12-persistence");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("project.json");
        save_project_to_file(&store.project, &path).expect("save");
        let loaded = load_project_only(&path).expect("load");

        // Project round-trip: same tracks + clip + canonicalize-on-load.
        assert_eq!(2, loaded.tracks.len());
        assert!(loaded.tracks.contains_key("v1"));
        assert!(loaded.tracks.contains_key("a1"));
        let clip = loaded.clips.get("c1").expect("c1");
        assert_eq!(clip.details["color"], json!("#aabbcc"));
        // Crop canonicalization lives in scene `canonical_details` — at the
        // persistence boundary the legacy percent form passes through
        // unchanged (the snapshot boundary does the /100 conversion).
        assert_eq!(clip.details["cropTop"], json!(25.0));
    }

    #[test]
    fn missing_file_returns_useful_error() {
        let res = load_project_only(&Path::new("does-not-exist.json"));
        let err = format!("{:?}", res.unwrap_err());
        assert!(err.contains("open") || err.contains("does-not-exist"));
    }

    #[test]
    fn schema_mismatch_rejects_load() {
        // Save a valid file via the writer, then bump the schema_version
        // in-place so the parser succeeds on `Project` but our schema check
        // rejects the file.
        let dir = std::env::temp_dir().join("octavius-n12-schema");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.json");
        let mut write_store = _StoreAlias::new("schema-mismatch");
        write_store.dispatch(add_track(octavius_core::model::Track {
            id: "v1".into(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        }));
        // Legacy envelope with an unsupported version must still be rejected.
        let envelope = serde_json::json!({
            "schemaVersion": 999,
            "project": write_store.project,
        });
        std::fs::write(&path, serde_json::to_string_pretty(&envelope).unwrap()).unwrap();

        let res = load_project_only(&path);
        let err = format!("{:?}", res.unwrap_err());
        assert!(
            err.contains("schema version 999") || err.contains("Schema version 999"),
            "expected a schema-version-999 error, got {err}"
        );
    }

    /// The saved file must be the BARE project, exactly like TS
    /// `localStorage.setItem(PROJECT_STORAGE_KEY, JSON.stringify(project))`
    /// (editor.tsx:228) — no `schemaVersion`, no `project` wrapper.
    #[test]
    fn saved_file_is_a_bare_ts_shaped_project() {
        let store = _StoreAlias::new("n12-bare");
        let dir = std::env::temp_dir().join("octavius-n12-bare");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("project.json");
        save_project_to_file(&store.project, &path).expect("save");

        let raw = std::fs::read_to_string(&path).unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let obj = value.as_object().expect("project must be a JSON object");

        // Top level must be the project itself.
        assert!(
            obj.contains_key("clips"),
            "bare project must expose `clips`"
        );
        assert!(
            obj.contains_key("tracks"),
            "bare project must expose `tracks`"
        );
        assert!(
            obj.contains_key("sequences"),
            "bare project must expose `sequences`"
        );
        assert!(obj.contains_key("rootSequenceId"));
        // ...and must NOT be wrapped.
        assert!(
            !obj.contains_key("schemaVersion"),
            "bare project must not carry a schemaVersion envelope key"
        );
        assert!(
            !obj.contains_key("project"),
            "bare project must not be nested under `project`"
        );
    }

    /// In-memory hydrate accepts the same bare TS-shaped value the file loader
    /// does — this is the boot contract: the editor restores `acs_project_v1`
    /// from localStorage and pushes the identical object here so the native
    /// store starts from the same project instead of an empty one (which is
    /// exactly the "native preview is black after reload" divergence).
    #[test]
    fn value_hydrate_accepts_a_bare_ts_shaped_project() {
        let store = _StoreAlias::new("hydrate-bare");
        let value = serde_json::to_value(&store.project).expect("serialize");
        let (loaded, _meta) = load_project_from_value(&value).expect("hydrate");
        assert_eq!(loaded.name, store.project.name);
        assert_eq!(loaded.tracks.len(), store.project.tracks.len());
        assert_eq!(loaded.clips.len(), store.project.clips.len());
    }

    /// The legacy envelope is accepted in-memory too, matching the file path.
    #[test]
    fn value_hydrate_accepts_the_legacy_envelope() {
        let store = _StoreAlias::new("hydrate-legacy");
        let envelope = serde_json::json!({
            "schemaVersion": SCHEMA_VERSION,
            "project": store.project,
        });
        let (loaded, _) = load_project_from_value(&envelope).expect("hydrate");
        assert_eq!(loaded.name, store.project.name);
    }

    /// A shape mismatch must FAIL LOUDLY: a hydrate that silently kept the old
    /// (empty) project while the UI showed clips would reproduce the black
    /// preview with no diagnostic anywhere.
    #[test]
    fn value_hydrate_rejects_garbage_loudly() {
        for bad in [
            serde_json::json!({}),
            serde_json::json!({"clips": [], "tracks": []}),
            serde_json::json!("not a project"),
            serde_json::json!({"schemaVersion": 999, "project": {}}),
        ] {
            let res = load_project_from_value(&bad);
            assert!(res.is_err(), "must reject {bad}");
        }
    }

    /// Files written by the previous native revision (envelope) must still load.
    #[test]
    fn legacy_envelope_still_loads() {
        let store = _StoreAlias::new("n12-legacy");
        let dir = std::env::temp_dir().join("octavius-n12-legacy");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("project.json");

        let envelope = serde_json::json!({
            "schemaVersion": SCHEMA_VERSION,
            "octaveVersion": "0.1.0",
            "project": store.project,
        });
        std::fs::write(&path, serde_json::to_string_pretty(&envelope).unwrap()).unwrap();

        let loaded = load_project_only(&path).expect("legacy envelope must load");
        assert_eq!(loaded.name, store.project.name);
        assert_eq!(loaded.tracks.len(), store.project.tracks.len());
    }

    #[test]
    fn round_trip_preserves_audio_effects_with_full_parameters_and_bypass() {
        use octavius_core::model::AppliedEffect;

        let mut store = _StoreAlias::new("audio-fx-persistence");
        store.dispatch(add_track(octavius_core::model::Track {
            id: "a1".into(),
            track_type: TrackType::Audio,
            group: TrackGroup::Audio,
            name: "A1".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        }));

        let effects = vec![
            AppliedEffect {
                id: "mb1".into(),
                kind: "multiband-compressor".into(),
                params: json!({
                    "crossoverLowHz": 150.0,
                    "crossoverMidLowHz": 1200.0,
                    "crossoverHighHz": 6000.0,
                    "threshold1Db": -18.0,
                    "ratio1": 3.5,
                    "gain1Db": 1.5,
                    "bypass1": false,
                    "solo1": false,
                    "threshold2Db": -15.0,
                    "ratio2": 2.5,
                    "gain2Db": 0.0,
                    "bypass2": false,
                    "solo2": false,
                    "threshold3Db": -20.0,
                    "ratio3": 4.0,
                    "gain3Db": -1.0,
                    "bypass3": false,
                    "solo3": false,
                    "threshold4Db": -24.0,
                    "ratio4": 5.0,
                    "gain4Db": 2.0,
                    "bypass4": false,
                    "solo4": false,
                    "outputGainDb": 1.0,
                    "mix": 90.0,
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "sc1".into(),
                kind: "scientific-filter".into(),
                params: json!({
                    "family": "chebyshev1",
                    "mode": "lowpass",
                    "order": 6,
                    "cutoffHz": 3200.0,
                    "rippleDb": 1.5,
                    "gainDb": -0.5,
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "sf1".into(),
                kind: "standalone-filter".into(),
                params: json!({
                    "mode": "2",
                    "cutoffHz": 1400.0,
                    "q": 3.2,
                    "slopeDb": "24",
                    "gainDb": 2.0,
                    "mix": 100.0,
                }),
                enabled: false, // Bypassed effect
            },
            AppliedEffect {
                id: "dr1".into(),
                kind: "dereverb".into(),
                params: json!({
                    "decayMs": 1800.0,
                    "suppressionDb": 14.5,
                    "profile": "hall",
                    "dryWet": 85.0,
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "fft1".into(),
                kind: "fft-filter".into(),
                params: json!({
                    "lowGainDb": 2.5,
                    "midGainDb": -3.0,
                    "highGainDb": 1.5,
                    "mix": 80.0,
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "dc1".into(),
                kind: "de-click".into(),
                params: json!({
                    "threshold": 0.75,
                    "sensitivity": 65.0,
                    "maxBurstMs": 4.0,
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "geq1".into(),
                kind: "graphic-eq".into(),
                params: json!({
                    "b0": 3.0,
                    "b1": -2.0,
                    "b17": 4.5,
                    "b30": 1.0,
                    "masterGainDb": -1.5,
                }),
                enabled: true,
            },
        ];

        store.dispatch(add_clip(
            octavius_core::model::Clip {
                id: "ac1".into(),
                clip_type: ClipType::Audio,
                track_id: "a1".into(),
                asset_id: Some("asset-audio-1".into()),
                name: "Dialogue.wav".into(),
                display: TimeRange { from: 0.0, to: 10000.0 },
                trim: TimeRange { from: 0.0, to: 10000.0 },
                transform: Transform::default(),
                details: json!({"volume": 100.0}),
                applied_effects: effects.clone(),
                effect_ids: effects.iter().map(|e| e.id.clone()).collect(),
                keyframe_ids: vec![],
                metadata: None,
                link_group_id: None,
                is_rotoscope_subject: false,
                rotoscope_source_track_id: None,
                rotoscope_matte_set_id: None,
                rotoscope_matte_version: None,
                rotoscope_matte_quality: None,
                label: None,
                is_merged: false,
                merged_clip_data: None,
                source_fps: None,
                source_duration: Some(10000.0),
                insertion_in: None,
                insertion_out: None,
            },
            None,
        ));

        let dir = std::env::temp_dir().join("octavius-audio-fx-persistence");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("audio_effects_project.json");

        // 1. Save project to disk
        save_project_to_file(&store.project, &path).expect("save audio effects project");

        // 2. Load project from disk
        let loaded = load_project_only(&path).expect("load audio effects project");
        let clip = loaded.clips.get("ac1").expect("ac1 must exist in loaded project");

        // 3. Verify exact count, ordering, IDs, kinds, enabled/bypass flags
        assert_eq!(clip.applied_effects.len(), effects.len(), "All effects must survive save/load");
        for (i, expected) in effects.iter().enumerate() {
            let actual = &clip.applied_effects[i];
            assert_eq!(actual.id, expected.id, "Effect index {i} id mismatch");
            assert_eq!(actual.kind, expected.kind, "Effect index {i} kind mismatch");
            assert_eq!(actual.enabled, expected.enabled, "Effect index {i} enabled state must match");

            // Compare parameters
            let exp_obj = expected.params.as_object().unwrap();
            let act_obj = actual.params.as_object().expect("params must be object");
            for (key, exp_val) in exp_obj {
                let act_val = act_obj.get(key).unwrap_or_else(|| panic!("Missing param {key} in effect {i}"));
                assert_eq!(act_val, exp_val, "Param {key} in effect {i} ({}) must match", expected.kind);
            }
        }

        // 4. Verify effect_ids matches applied_effects order
        assert_eq!(clip.effect_ids, clip.applied_effects.iter().map(|e| e.id.clone()).collect::<Vec<_>>());
    }
}
