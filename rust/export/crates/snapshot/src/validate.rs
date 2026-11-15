use ner_protocol::snapshot::{self, ExportSnapshot};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ValidationError {
    #[error("Missing or invalid fps: {0}")]
    InvalidFps(String),

    #[error("Missing or invalid canvas dimensions: {0}x{1}")]
    InvalidDimensions(u32, u32),

    #[error("No clips in project")]
    NoClips,

    #[error("Duplicate clip ID: {0}")]
    DuplicateClipId(String),

    #[error("Keyframe references non-existent clip: {0}")]
    OrphanedKeyframe(String),

    #[error("Missing source for clip: {0}")]
    MissingSource(String),

    #[error("Clip type '{0}' (clip '{1}') cannot be rendered by the native export runtime and is in the export range; remove it or disable the clip — exporting would silently drop this content")]
    UnsupportedClipType(String, String),

    #[error("Snapshot version {0} does not match expected {1}")]
    VersionMismatch(u32, u32),

    #[error("Transition '{0}' references non-existent outgoing clip: {1}")]
    InvalidTransitionReference(String, String),

    #[error("Unknown keyframe property '{0}' for clip '{1}' — not a canonical name")]
    UnknownKeyframeProperty(String, String),

    #[error("Clip '{0}' still has legacy details.crop object — writer migration incomplete")]
    UnmigratedLegacyField(String),

    #[error("Invalid typography data in clip '{0}': {1}")]
    InvalidTypography(String, String),

    #[error("Invalid mask data in clip '{0}': {1}")]
    InvalidMask(String, String),

    #[error("Invalid shape data in clip '{0}': {1}")]
    InvalidShape(String, String),
}

#[derive(Debug)]
pub struct ValidationResult {
    pub structural_errors: Vec<ValidationError>,
    pub semantic_warnings: Vec<String>,
    pub valid: bool,
}

/// Clip types the native renderer cannot render and which must never be
/// silently dropped (Architectural Principle #6/#7 — non-goals).
const NON_RENDERABLE_CLIP_TYPES: &[&str] = &["motion-graphic", "illustration", "overlay"];

/// Clip types that are partially supported — warn but continue.
const PARTIAL_CLIP_TYPES: &[&str] = &["adjustment"];

/// Canonical keyframe property names (mirrors `ner_protocol::snapshot::canonical`).
/// Used to validate that every keyframe track has a known canonical name.
const CANONICAL_KEYFRAME_NAMES: &[&str] = &[
    "opacity",
    "x",
    "y",
    "scaleX",
    "scaleY",
    "rotate",
    "anchorX",
    "anchorY",
    "volume",
    "cropTop",
    "cropRight",
    "cropBottom",
    "cropLeft",
    "blur",
    "brightness",
    "contrast",
    "saturation",
    "timeRemap",
];

/// Deferred audio/timing properties — known but not yet canonicalized (Phase 1A).
const DEFERRED_KEYFRAME_NAMES: &[&str] = &["playbackRate"];

/// True if `name` is a canonical keyframe property, an effect-param track,
/// or a known deferred property.
fn is_known_keyframe_name(name: &str) -> bool {
    if CANONICAL_KEYFRAME_NAMES.contains(&name) {
        return true;
    }
    if DEFERRED_KEYFRAME_NAMES.contains(&name) {
        return true;
    }
    if name.starts_with(snapshot::canonical::EFFECT_PARAM_KEY_PREFIX) {
        return true;
    }
    // Mask tracking: `mask.{maskId}.{a|b|c|d|tx|ty}` numeric affine channels.
    if name.starts_with(snapshot::canonical::MASK_TRACK_KEY_PREFIX) {
        return true;
    }
    false
}

pub fn validate_snapshot(snapshot: &ExportSnapshot) -> ValidationResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    // ── Version compatibility ──────────────────────────────────────────
    if snapshot.version != snapshot::SNAPSHOT_VERSION {
        errors.push(ValidationError::VersionMismatch(
            snapshot.version,
            snapshot::SNAPSHOT_VERSION,
        ));
    }

    // Structural checks
    if snapshot.fps <= 0.0 {
        errors.push(ValidationError::InvalidFps(format!("{}", snapshot.fps)));
    }

    if snapshot.width == 0 || snapshot.height == 0 {
        errors.push(ValidationError::InvalidDimensions(
            snapshot.width,
            snapshot.height,
        ));
    }

    if snapshot.clips.is_empty() {
        errors.push(ValidationError::NoClips);
    }

    // Check for duplicate clip IDs
    let mut seen_ids = std::collections::HashSet::new();
    for clip in &snapshot.clips {
        if !seen_ids.insert(&clip.id) {
            errors.push(ValidationError::DuplicateClipId(clip.id.clone()));
        }
    }

    // ── Keyframe track canonical-name validation ──────────────────────
    let clip_ids: std::collections::HashSet<&str> =
        snapshot.clips.iter().map(|c| c.id.as_str()).collect();
    for (clip_id, prop_map) in &snapshot.keyframes_by_clip {
        if !clip_ids.contains(clip_id.as_str()) {
            errors.push(ValidationError::OrphanedKeyframe(clip_id.clone()));
        }
        for (prop_name, track) in prop_map {
            if !is_known_keyframe_name(prop_name) {
                errors.push(ValidationError::UnknownKeyframeProperty(
                    prop_name.clone(),
                    clip_id.clone(),
                ));
            }
            // Unknown easing presets degrade to linear everywhere — warn,
            // never block (forward-compat for projects authored in a newer
            // build).
            for kf in &track.keyframes {
                if kf.interpolation != "preset" {
                    continue;
                }
                match &kf.preset_id {
                    Some(id) if ner_curves::easing::is_known_preset_id(id) => {}
                    Some(id) => warnings.push(format!(
                        "Clip '{clip_id}' track '{prop_name}' keyframe at {:.1}ms uses unknown easing preset '{id}' — it will render/export as linear",
                        kf.time
                    )),
                    None => warnings.push(format!(
                        "Clip '{clip_id}' track '{prop_name}' keyframe at {:.1}ms uses interpolation=\"preset\" without a presetId — it will render/export as linear",
                        kf.time
                    )),
                }
            }
        }
    }

    // ── Transition validation ──────────────────────────────────────────
    for transition in &snapshot.transitions {
        if !clip_ids.contains(transition.outgoing_clip_id.as_str()) {
            errors.push(ValidationError::InvalidTransitionReference(
                transition.id.clone(),
                transition.outgoing_clip_id.clone(),
            ));
        }
        if let Some(ref incoming_id) = transition.incoming_clip_id {
            if !clip_ids.contains(incoming_id.as_str()) {
                errors.push(ValidationError::InvalidTransitionReference(
                    transition.id.clone(),
                    incoming_id.clone(),
                ));
            }
        }
        // Zero and float dust are both unplayable (sub-millisecond values
        // take a zero-width Shortened window downstream). Literal threshold:
        // this crate cannot import the evaluation const (dependency direction
        // is evaluation → snapshot). Keep in sync with
        // `transition_eval::MIN_TRANSITION_DURATION_MS`.
        if transition.duration_ms < 0.5 {
            warnings.push(format!(
                "Transition '{}' has unplayable duration ({}ms < 0.5ms) — delete it and re-create with a real duration",
                transition.id, transition.duration_ms
            ));
        }
    }

    // Export guard: never silently drop content the native runtime cannot render.
    for clip in &snapshot.clips {
        if NON_RENDERABLE_CLIP_TYPES.contains(&clip.clip_type.as_str()) {
            let hidden = is_clip_hidden(snapshot, &clip.id);
            let in_range = is_clip_in_export_range(snapshot, clip);
            if !hidden && in_range {
                errors.push(ValidationError::UnsupportedClipType(
                    clip.clip_type.clone(),
                    clip.id.clone(),
                ));
            } else if !hidden {
                warnings.push(format!(
                    "Clip '{}' has type '{}' outside the export range and was skipped",
                    clip.name, clip.clip_type
                ));
            }
            continue;
        }

        // ── Legacy field migration verification ─────────────────────────
        if clip.details.contains_key("crop") {
            if let Some(crop_val) = clip.details.get("crop") {
                if crop_val.is_object() {
                    errors.push(ValidationError::UnmigratedLegacyField(clip.id.clone()));
                }
            }
        }

        // ── Effect parameter validation ─────────────────────────────────
        for effect in &clip.applied_effects {
            if effect.kind.is_empty() {
                warnings.push(format!(
                    "Clip '{}' has an effect with missing or invalid kind",
                    clip.name
                ));
            }
        }

        // ── Mask validation (Phase 8) ───────────────────────────────────
        validate_masks(clip, &mut errors, &mut warnings);

        // ── Shape validation (Phase 8) ──────────────────────────────────
        if clip.clip_type == "shape" {
            validate_shape(clip, &mut errors, &mut warnings);
        }

        match clip.clip_type.as_str() {
            kind if PARTIAL_CLIP_TYPES.contains(&kind) => {
                warnings.push(format!(
                    "Clip '{}' has type '{}' which may have limited support",
                    clip.name, clip.clip_type
                ));
            }
            "video" | "image" if !clip.details.contains_key("src") => {
                warnings.push(format!("Clip '{}' is missing 'src' in details", clip.name));
            }
            "text" | "caption" => {
                validate_typography(clip, &mut errors, &mut warnings);
            }
            _ => {}
        }
    }

    let valid = errors.is_empty();

    ValidationResult {
        structural_errors: errors,
        semantic_warnings: warnings,
        valid,
    }
}

/// True when the clip's track is hidden or the track itself is not exported.
fn is_clip_hidden(snapshot: &ExportSnapshot, clip_id: &str) -> bool {
    let clip = snapshot.clips.iter().find(|c| c.id == clip_id);
    let Some(clip) = clip else { return true };
    let track = snapshot.tracks.iter().find(|t| t.id == clip.track_id);
    match track {
        None => true,
        Some(t) => t.hidden || t.track_type == "motion-graphic",
    }
}

/// True when the clip's display range intersects the exported frame range.
fn is_clip_in_export_range(
    snapshot: &ExportSnapshot,
    clip: &ner_protocol::snapshot::ExportClip,
) -> bool {
    let export_start_ms = (snapshot.start_frame as f64 / snapshot.fps) * 1000.0;
    let export_end_ms = (snapshot.end_frame as f64 / snapshot.fps) * 1000.0;
    clip.display.to > export_start_ms && clip.display.from < export_end_ms
}

/// Animation kinds the editor can emit (Phase 7). Warnings are emitted for
/// unknown kinds so the canonical evaluator can reject/ignore them deliberately.
const KNOWN_ANIMATION_KINDS: &[&str] = &[
    "none",
    "fadeIn",
    "slideUp",
    "slideUpImpact",
    "scalePop",
    "bounce",
    "pulseGlow",
    "wordReveal",
    "karaoke",
    "typeIn",
    "typewriter",
    "staggeredLineReveal",
];

/// Per-word override maps (parallel to `details.words[]`) keyed by word index.
const WORD_OVERRIDE_MAPS: &[&str] = &[
    "wordColors",
    "wordOpacities",
    "wordSizes",
    "wordWeights",
    "wordFontFamilies",
    "wordBackgrounds",
];

/// Typography fields that must be finite numbers when present.
const TYPOGRAPHY_NUMERIC_FIELDS: &[&str] = &[
    "fontSize",
    "letterSpacing",
    "lineHeight",
    "wordSpacing",
    "maxWidth",
];

/// Validate the canonical mask data of a clip (Phase 8). Mirrors the editor's
/// `engine-core.ts` Mask model and the CPU/GPU mask evaluators.
fn validate_masks(
    clip: &ner_protocol::snapshot::ExportClip,
    errors: &mut Vec<ValidationError>,
    warnings: &mut Vec<String>,
) {
    let masks_obj = match clip
        .details
        .get("masks")
        .and_then(|v| v.as_object())
        .and_then(|o| o.get("masks"))
        .and_then(|v| v.as_array())
    {
        Some(arr) => arr,
        None => return,
    };

    for (i, m) in masks_obj.iter().enumerate() {
        if m.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
            continue;
        }
        let mask_type = m.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let label = format!("{}[{}] type='{}'", clip.name, i, mask_type);
        match mask_type {
            // `matte` is the canonical rotoscope entry: coverage comes from
            // the staged matte set, not from the placeholder geometry.
            "oval" | "ellipse" | "rectangle" | "rect" | "custom" | "polygon" | "matte" => {}
            _ => {
                errors.push(ValidationError::InvalidMask(
                    clip.id.clone(),
                    format!("{} — unknown mask type", label),
                ));
                continue;
            }
        }
        if let Some(f) = m.get("feather").and_then(|v| v.as_f64()) {
            if f < 0.0 {
                warnings.push(format!(
                    "Clip '{}' mask {} has negative feather {}",
                    clip.name, i, f
                ));
            }
        }
        if let Some(o) = m.get("opacity").and_then(|v| v.as_f64()) {
            if !(0.0..=1.0).contains(&o) {
                warnings.push(format!(
                    "Clip '{}' mask {} has out-of-range opacity {}",
                    clip.name, i, o
                ));
            }
        }
        if matches!(mask_type, "custom" | "polygon") {
            let n = m
                .get("points")
                .and_then(|v| v.as_array())
                .map(|p| p.len())
                .unwrap_or(0);
            if n < 3 {
                errors.push(ValidationError::InvalidMask(
                    clip.id.clone(),
                    format!(
                        "{} — custom/polygon mask needs >=3 points, got {}",
                        label, n
                    ),
                ));
            }
        }
    }
}

/// Validate the canonical shape data of a shape clip (Phase 8). Mirrors
/// `player/items/shape.tsx` + `calculateContainerStyles`.
fn validate_shape(
    clip: &ner_protocol::snapshot::ExportClip,
    errors: &mut Vec<ValidationError>,
    warnings: &mut Vec<String>,
) {
    let details = &clip.details;

    let color = details
        .get("backgroundColor")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| details.get("shapeFill").and_then(|v| v.as_str()))
        .unwrap_or("#808080");
    if !color.starts_with('#') || (color.len() != 7 && color.len() != 9) {
        errors.push(ValidationError::InvalidShape(
            clip.id.clone(),
            format!(
                "non-canonical shape fill '{}' — expected #RRGGBB or #RRGGBBAA",
                color
            ),
        ));
    }

    if let Some(r) = details.get("borderRadius").and_then(|v| v.as_f64()) {
        if !(0.0..=100.0).contains(&r) {
            warnings.push(format!(
                "Clip '{}' has out-of-range borderRadius {} (0..100)",
                clip.name, r
            ));
        }
    }
}

/// Validate the canonical typography data of a text/caption clip (Phase 6/7).
fn validate_typography(
    clip: &ner_protocol::snapshot::ExportClip,
    errors: &mut Vec<ValidationError>,
    warnings: &mut Vec<String>,
) {
    let details = &clip.details;

    if !details.get("text").map(|v| v.is_string()).unwrap_or(false) {
        warnings.push(format!(
            "Clip '{}' (text/caption) has no string 'text' in details",
            clip.name
        ));
    }

    if let Some(words) = details.get("words").and_then(|v| v.as_array()) {
        for (i, w) in words.iter().enumerate() {
            let has_word = w.get("word").map(|v| v.is_string()).unwrap_or(false);
            if !has_word {
                errors.push(ValidationError::InvalidTypography(
                    clip.id.clone(),
                    format!("words[{}] is missing a string 'word' field", i),
                ));
            }
        }
    }

    if let Some(anim) = details.get("animation").and_then(|v| v.as_str()) {
        if !KNOWN_ANIMATION_KINDS.contains(&anim) {
            warnings.push(format!(
                "Clip '{}' has unknown animation kind '{}'",
                clip.name, anim
            ));
        }
    }

    for key in WORD_OVERRIDE_MAPS {
        if let Some(obj) = details.get(*key).and_then(|v| v.as_object()) {
            for k in obj.keys() {
                if k.parse::<usize>().is_err() {
                    errors.push(ValidationError::InvalidTypography(
                        clip.id.clone(),
                        format!("{} has non-integer key '{}'", key, k),
                    ));
                }
            }
        }
    }

    for key in TYPOGRAPHY_NUMERIC_FIELDS {
        if let Some(v) = details.get(*key) {
            if v.is_number() && !v.as_f64().map(|n| n.is_finite()).unwrap_or(false) {
                errors.push(ValidationError::InvalidTypography(
                    clip.id.clone(),
                    format!("{} is not a finite number", key),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_protocol::snapshot::{
        Background, ExportClip, ExportSnapshot, ExportTrack, GlobalGrading, TimeRange, Transform,
    };

    fn base_snapshot() -> ExportSnapshot {
        ExportSnapshot {
            version: ner_protocol::snapshot::SNAPSHOT_VERSION,
            evaluator_version: 1,
            scene_revision: 1,
            id: "test".to_string(),
            name: "Test".to_string(),
            fps: 30.0,
            width: 320,
            height: 180,
            duration_ms: 1000.0,
            start_frame: 0,
            end_frame: 30,
            total_frames: 31,
            background: Background {
                bg_type: "color".to_string(),
                value: "#000000".to_string(),
            },
            tracks: vec![ExportTrack {
                id: "track-1".to_string(),
                track_type: "video".to_string(),
                group: "video".to_string(),
                name: "Video".to_string(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["clip-1".to_string()],
                format: None,
                solo: false,
                effects: vec![],
            }],
            clips: vec![ExportClip {
                id: "clip-1".to_string(),
                clip_type: "colormatte".to_string(),
                track_id: "track-1".to_string(),
                name: "Red".to_string(),
                display: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                transform: Transform {
                    x: 0.0,
                    y: 0.0,
                    scale_x: 1.0,
                    scale_y: 1.0,
                    rotate: 0.0,
                    opacity: 1.0,
                    flip_x: false,
                    flip_y: false,
                    anchor_x: 0.5,
                    anchor_y: 0.5,
                },
                details: std::collections::HashMap::new(),
                applied_effects: vec![],
                keyframe_ids: vec![],
                source_fps: None,
                source_duration: None,
                is_merged: None,
                merged_clip_data: None,
            }],
            transitions: vec![],
            keyframes_by_clip: std::collections::HashMap::new(),
            fonts: vec![],
            global_grading: GlobalGrading {
                enabled: false,
                params: std::collections::HashMap::new(),
            },
            master_volume: 1.0,
        }
    }

    #[test]
    fn valid_snapshot_passs() {
        let result = validate_snapshot(&base_snapshot());
        assert!(result.valid, "base snapshot should be valid");
        assert!(result.structural_errors.is_empty());
    }

    #[test]
    fn version_mismatch_is_structural_error() {
        let mut snap = base_snapshot();
        snap.version = 1;
        let result = validate_snapshot(&snap);
        assert!(!result.valid);
        assert!(result
            .structural_errors
            .iter()
            .any(|e| matches!(e, ValidationError::VersionMismatch(_, _))));
    }

    #[test]
    fn unknown_keyframe_property_is_structural_error() {
        let mut snap = base_snapshot();
        let mut tracks = std::collections::HashMap::new();
        let mut prop_map = std::collections::HashMap::new();
        prop_map.insert(
            "bogusProp".to_string(),
            ner_protocol::snapshot::ExportKeyframeTrack {
                property: "bogusProp".to_string(),
                keyframes: vec![],
                default_value: 0.0,
                ..Default::default()
            },
        );
        tracks.insert("clip-1".to_string(), prop_map);
        snap.keyframes_by_clip = tracks;
        let result = validate_snapshot(&snap);
        assert!(!result.valid);
        assert!(result
            .structural_errors
            .iter()
            .any(|e| matches!(e, ValidationError::UnknownKeyframeProperty(_, _))));
    }

    #[test]
    fn unknown_preset_id_warns_but_never_blocks() {
        let mk = |preset_id: Option<&str>| ner_protocol::snapshot::Keyframe {
            id: "k".to_string(),
            time: 100.0,
            value: 0.0,
            interpolation: "preset".to_string(),
            preset_id: preset_id.map(|s| s.to_string()),
            ..Default::default()
        };
        let run = |preset_id: Option<&str>| {
            let mut snap = base_snapshot();
            let mut tracks = std::collections::HashMap::new();
            let mut prop_map = std::collections::HashMap::new();
            prop_map.insert(
                "x".to_string(),
                ner_protocol::snapshot::ExportKeyframeTrack {
                    property: "x".to_string(),
                    keyframes: vec![mk(preset_id)],
                    default_value: 0.0,
                    ..Default::default()
                },
            );
            tracks.insert("clip-1".to_string(), prop_map);
            snap.keyframes_by_clip = tracks;
            validate_snapshot(&snap)
        };

        let bad = run(Some("definitely-not-a-preset"));
        assert!(bad.valid, "unknown preset must not block publication");
        assert!(
            bad.semantic_warnings.iter().any(|w| w.contains("definitely-not-a-preset")),
            "expected an unknown-preset warning, got: {:?}",
            bad.semantic_warnings
        );

        let missing = run(None);
        assert!(missing.valid);
        assert!(
            missing.semantic_warnings.iter().any(|w| w.contains("presetId")),
            "expected a missing-presetId warning, got: {:?}",
            missing.semantic_warnings
        );

        let good = run(Some("quadIn"));
        assert!(good.valid);
        assert!(
            !good.semantic_warnings.iter().any(|w| w.contains("easing preset")),
            "known preset must not warn, got: {:?}",
            good.semantic_warnings
        );
    }

    #[test]
    fn canonical_keyframe_property_passes() {
        let mut snap = base_snapshot();
        let mut tracks = std::collections::HashMap::new();
        let mut prop_map = std::collections::HashMap::new();
        prop_map.insert(
            "x".to_string(),
            ner_protocol::snapshot::ExportKeyframeTrack {
                property: "x".to_string(),
                keyframes: vec![],
                default_value: 0.0,
                ..Default::default()
            },
        );
        tracks.insert("clip-1".to_string(), prop_map);
        snap.keyframes_by_clip = tracks;
        let result = validate_snapshot(&snap);
        assert!(result.valid);
    }

    #[test]
    fn effect_param_keyframe_track_passes() {
        let mut snap = base_snapshot();
        let mut tracks = std::collections::HashMap::new();
        let mut prop_map = std::collections::HashMap::new();
        prop_map.insert(
            "effect.fx-1.radius".to_string(),
            ner_protocol::snapshot::ExportKeyframeTrack {
                property: "effect.fx-1.radius".to_string(),
                keyframes: vec![],
                default_value: 0.0,
                ..Default::default()
            },
        );
        tracks.insert("clip-1".to_string(), prop_map);
        snap.keyframes_by_clip = tracks;
        let result = validate_snapshot(&snap);
        assert!(result.valid);
    }

    #[test]
    fn transition_with_bad_outgoing_ref_is_structural_error() {
        let mut snap = base_snapshot();
        snap.transitions = vec![ner_protocol::snapshot::ExportTransition {
            id: "trans-1".to_string(),
            kind: "cross-dissolve".to_string(),
            outgoing_clip_id: "nonexistent".to_string(),
            incoming_clip_id: Some("clip-1".to_string()),
            duration_ms: 500.0,
            alignment: "center".to_string(),
            easing: "linear".to_string(),
            params: std::collections::HashMap::new(),
            resolved_controls: std::collections::HashMap::new(),
            family: String::new(),
            shader: String::new(),
            reverse: false,
            placement: None,
        }];
        let result = validate_snapshot(&snap);
        assert!(!result.valid);
        assert!(result
            .structural_errors
            .iter()
            .any(|e| matches!(e, ValidationError::InvalidTransitionReference(_, _))));
    }

    #[test]
    fn legacy_crop_field_is_structural_error() {
        let mut snap = base_snapshot();
        let mut details = std::collections::HashMap::new();
        details.insert(
            "crop".to_string(),
            serde_json::json!({"x": 0, "y": 0, "width": 100, "height": 100}),
        );
        snap.clips[0].details = details;
        let result = validate_snapshot(&snap);
        assert!(!result.valid);
        assert!(result
            .structural_errors
            .iter()
            .any(|e| matches!(e, ValidationError::UnmigratedLegacyField(_))));
    }

    fn text_snapshot(details: serde_json::Map<String, serde_json::Value>) -> ExportSnapshot {
        let mut snap = base_snapshot();
        snap.clips[0].clip_type = "text".to_string();
        snap.clips[0].name = "Caption".to_string();
        let mut d = std::collections::HashMap::new();
        d.insert("text".to_string(), serde_json::json!("Hello"));
        for (k, v) in details {
            d.insert(k, v);
        }
        snap.clips[0].details = d;
        snap
    }

    #[test]
    fn valid_typography_passes() {
        let details = serde_json::json!({
            "fontSize": 48.0,
            "words": [{"word": "Hello", "start": 0.0, "end": 500.0}],
            "animation": "fadeIn",
            "wordColors": {"0": "#ff0000"},
        });
        let snap = text_snapshot(details.as_object().unwrap().clone());
        let result = validate_snapshot(&snap);
        assert!(
            result.valid,
            "valid typography should pass: {:?}",
            result.structural_errors
        );
    }

    #[test]
    fn malformed_word_entry_is_structural_error() {
        let details = serde_json::json!({
            "text": "Hello",
            "words": [{"start": 0.0}],
        });
        let snap = text_snapshot(details.as_object().unwrap().clone());
        let result = validate_snapshot(&snap);
        assert!(!result.valid);
        assert!(result
            .structural_errors
            .iter()
            .any(|e| matches!(e, ValidationError::InvalidTypography(_, _))));
    }

    #[test]
    fn non_integer_word_override_key_is_structural_error() {
        let details = serde_json::json!({
            "text": "Hello",
            "wordColors": {"foo": "#ffffff"},
        });
        let snap = text_snapshot(details.as_object().unwrap().clone());
        let result = validate_snapshot(&snap);
        assert!(!result.valid);
        assert!(result
            .structural_errors
            .iter()
            .any(|e| matches!(e, ValidationError::InvalidTypography(_, _))));
    }

    #[test]
    fn unknown_animation_kind_warns() {
        let details = serde_json::json!({
            "text": "Hello",
            "animation": "wiggle",
        });
        let snap = text_snapshot(details.as_object().unwrap().clone());
        let result = validate_snapshot(&snap);
        assert!(result.valid);
        assert!(result
            .semantic_warnings
            .iter()
            .any(|w| w.contains("animation")));
    }

    fn details_from(
        value: serde_json::Value,
    ) -> std::collections::HashMap<String, serde_json::Value> {
        value.as_object().unwrap().clone().into_iter().collect()
    }

    fn shape_snapshot(details: serde_json::Map<String, serde_json::Value>) -> ExportSnapshot {
        let mut snap = base_snapshot();
        snap.clips[0].clip_type = "shape".to_string();
        snap.clips[0].details = details_from(serde_json::Value::Object(details));
        snap
    }

    #[test]
    fn valid_shape_passes() {
        let details = serde_json::json!({
            "backgroundColor": "#ff0000",
            "borderRadius": 25,
        });
        let result = validate_snapshot(&shape_snapshot(details.as_object().unwrap().clone()));
        assert!(result.valid, "valid shape should pass");
    }

    #[test]
    fn shape_no_longer_partial() {
        let result = validate_snapshot(&shape_snapshot(serde_json::Map::new()));
        assert!(
            result.valid,
            "shape is fully supported — no partial warning"
        );
        assert!(!result
            .semantic_warnings
            .iter()
            .any(|w| w.contains("limited support")));
    }

    #[test]
    fn non_canonical_shape_fill_is_structural_error() {
        let details = serde_json::json!({ "backgroundColor": "red" });
        let result = validate_snapshot(&shape_snapshot(details.as_object().unwrap().clone()));
        assert!(!result.valid);
        assert!(result
            .structural_errors
            .iter()
            .any(|e| matches!(e, ValidationError::InvalidShape(_, _))));
    }

    #[test]
    fn unknown_mask_type_is_structural_error() {
        let mut snap = base_snapshot();
        snap.clips[0].details = details_from(serde_json::json!({
            "masks": { "masks": [{ "type": "heptagon", "x": 0.5, "y": 0.5 }] },
        }));
        let result = validate_snapshot(&snap);
        assert!(!result.valid);
        assert!(result
            .structural_errors
            .iter()
            .any(|e| matches!(e, ValidationError::InvalidMask(_, _))));
    }

    #[test]
    fn custom_mask_under_three_points_is_structural_error() {
        let mut snap = base_snapshot();
        snap.clips[0].details = details_from(serde_json::json!({
            "masks": { "masks": [{ "type": "custom", "points": [{ "x": 0.2, "y": 0.2 }] }] },
        }));
        let result = validate_snapshot(&snap);
        assert!(!result.valid);
        assert!(result
            .structural_errors
            .iter()
            .any(|e| matches!(e, ValidationError::InvalidMask(_, _))));
    }

    #[test]
    fn valid_masks_pass() {
        let mut snap = base_snapshot();
        snap.clips[0].details = details_from(serde_json::json!({
            "masks": { "masks": [
                { "type": "rectangle", "x": 0.5, "y": 0.5, "width": 0.5, "height": 1.0 },
                { "type": "custom", "points": [{"x": 0.2, "y": 0.2}, {"x": 0.8, "y": 0.2}, {"x": 0.5, "y": 0.8}] },
            ] },
        }));
        let result = validate_snapshot(&snap);
        assert!(result.valid, "valid masks should pass");
    }

    /// The canonical rotoscope mask the browser stages (`matte-plan.ts`) is
    /// `type: "matte"` with no geometry. Validation must accept it, or every
    /// matte-backed export dies at snapshot conversion before staging can be
    /// checked.
    #[test]
    fn canonical_matte_mask_passes() {
        let mut snap = base_snapshot();
        snap.clips[0].details = details_from(serde_json::json!({
            "masks": { "masks": [{
                "id": "matte-set-a",
                "type": "matte",
                "combine": "lighten",
                "opacity": 1,
                "inverted": false,
                "feather": 0,
                "x": 0.5,
                "y": 0.5,
                "width": 0,
                "height": 0,
                "rotation": 0,
                "cornerRadius": 0,
                "points": [],
                "matteSetId": "set-a",
                "matteVersion": 3,
                "matteTimeDomain": "source",
                "matteWidth": 64,
                "matteHeight": 36,
                "matteFormat": "r8",
                "matteAlpha": "coverage",
                "missingMatte": "fail",
            }] },
        }));
        let result = validate_snapshot(&snap);
        assert!(
            result.valid,
            "canonical matte mask must validate: {:?}",
            result.structural_errors
        );
    }

    #[test]
    fn disabled_invalid_mask_is_skipped() {
        let mut snap = base_snapshot();
        snap.clips[0].details = details_from(serde_json::json!({
            "masks": { "masks": [{ "type": "heptagon", "enabled": false }] },
        }));
        let result = validate_snapshot(&snap);
        assert!(result.valid, "disabled masks are skipped like the preview");
    }

    #[test]
    fn out_of_range_mask_opacity_warns() {
        let mut snap = base_snapshot();
        snap.clips[0].details = details_from(serde_json::json!({
            "masks": { "masks": [{ "type": "rectangle", "opacity": 1.5 }] },
        }));
        let result = validate_snapshot(&snap);
        assert!(result.valid);
        assert!(result
            .semantic_warnings
            .iter()
            .any(|w| w.contains("opacity")));
    }
}
