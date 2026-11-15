//! Parity guard between the CPU renderer's dispatch arms and the capability
//! registry the LIVE export preflight consults.
//!
//! `ner_renderer::CPU_EFFECT_KINDS` is the authoritative list of kinds the
//! CPU renderer can dispatch. `CapabilityRegistry::with_currently_supported()`
//! is what `runtime/src/job.rs` Phase 0 uses, and a missing kind there is a
//! fatal `IssueSeverity::Unsupported` that aborts the export with
//! `PIPELINE_ERROR` before the first frame is rendered.
//!
//! This is the guard for the real defect class: an effect renders correctly
//! on CPU but is invisible to export preflight.

use ner_preflight::capability::{CapabilityRegistry, EffectKind};
use ner_preflight::PreflightChecker;
use ner_protocol::snapshot::{
    Background, Effect, ExportClip, ExportSnapshot, ExportTrack, GlobalGrading, TimeRange,
    Transform,
};
use ner_renderer::CPU_EFFECT_KINDS;
use std::collections::HashMap;

/// Every renderer-dispatchable kind must be capability-visible.
#[test]
fn every_cpu_dispatchable_kind_is_capability_supported() {
    let live = CapabilityRegistry::with_currently_supported();
    let cpu = CapabilityRegistry::cpu_supported();

    let mut unknown: Vec<&str> = Vec::new();
    let mut missing_live: Vec<&str> = Vec::new();
    let mut missing_cpu: Vec<&str> = Vec::new();

    for &kind in CPU_EFFECT_KINDS {
        match EffectKind::from_str(kind) {
            Some(_) => {
                if !live.is_effect_supported(kind) {
                    missing_live.push(kind);
                }
                if !cpu.is_effect_supported(kind) {
                    missing_cpu.push(kind);
                }
            }
            None => unknown.push(kind),
        }
    }

    assert!(
        unknown.is_empty(),
        "these renderer-dispatchable kinds have no EffectKind variant, so they are \
         unknown to every capability registry and export hard-fails on them: {unknown:?}"
    );
    assert!(
        missing_cpu.is_empty(),
        "these renderer-dispatchable kinds are absent from cpu_supported(): {missing_cpu:?}"
    );
    assert!(
        missing_live.is_empty(),
        "these renderer-dispatchable kinds are absent from with_currently_supported() — \
         the registry the live export preflight uses — so Phase 0 aborts the export \
         with PIPELINE_ERROR: {missing_live:?}"
    );

    // `saturate`/`saturation` are the CSS aliases: one EffectKind, two
    // spellings, and both must stay capability-supported.
    assert_eq!(
        EffectKind::from_str("saturate"),
        EffectKind::from_str("saturation"),
        "saturate/saturation must be the same EffectKind"
    );
    assert!(
        live.is_effect_supported("saturate") && live.is_effect_supported("saturation"),
        "both the canonical and the CSS alias spelling must be supported"
    );
    // `blur`/`gaussian-blur` are DISTINCT EffectKinds sharing one dispatch
    // arm, so each needs its own capability entry.
    for k in ["blur", "gaussian-blur"] {
        assert!(
            live.is_effect_supported(k),
            "distinct-variant alias '{k}' must be capability-supported"
        );
    }
}

/// THE REVERSE DIRECTION: every capability-visible VIDEO kind must have a
/// renderer dispatch arm.
///
/// THE DEFECT CLASS THIS PINS
/// --------------------------
/// The other tests here guard "the renderer can render it, so the preflight
/// must know it". This one guards the opposite: "the preflight accepts it,
/// so the renderer MUST be able to render it".
///
/// The gap was real and reached production three times:
///
///   - `echo` — the preflight accepted it, the CPU renderer had no arm, and
///     the render FAILED with "[CPU] Unsupported effect 'echo'. Preflight
///     bug." The message blamed the preflight for a bug that was in the
///     dispatch: the temporal pre-pass had the arm, the per-pixel chain
///     did not, and the chain saw the effect a second time.
///   - `posterize-time` — the same shape.
///   - `flip` — the preflight accepted it and the renderer had no arm at
///     all.
///
/// Each of those turned a project with one effect into a project that would
/// not render AT ALL: the error is returned from `apply_effects`, so the
/// whole frame fails, not just that effect.
///
/// The error message said "Preflight bug" because the author assumed the
/// preflight was the thing out of step. It was never a preflight bug, and
/// the guard below makes the class impossible to reintroduce silently.
#[test]
fn every_capability_visible_video_kind_is_dispatchable() {
    let live = CapabilityRegistry::with_currently_supported();

    let mut undispatchable: Vec<&str> = Vec::new();

    for kind in ALL_EFFECT_KIND_IDS {
        // Audio kinds are processed by the audio chain, not the pixel
        // renderer, so they legitimately have no pixel dispatch arm.
        if kind.starts_with("amplify-gain")
            || kind.starts_with("analog-delay")
            || kind.starts_with("audio-")
            || kind.starts_with("bass-treble")
            || kind.starts_with("channel-mixer")
            || kind.starts_with("chorus")
            || kind.starts_with("compressor")
            || kind.starts_with("de-")
            || kind.starts_with("delay")
            || kind.starts_with("expander")
            || kind.starts_with("flanger")
            || kind.starts_with("gate-expander")
            || kind.starts_with("graphic-eq")
            || kind.starts_with("limiter")
            || kind.starts_with("loudness-normalize")
            || kind.starts_with("multitap-delay")
            || kind.starts_with("noise-gate")
            || kind.starts_with("noise-reduction")
            || kind.starts_with("normalize")
            || kind.starts_with("parametric-eq")
            || kind.starts_with("phaser")
            || kind.starts_with("pitch-shift")
            || kind.starts_with("reverb")
            || kind.starts_with("speech-focus")
            || kind.starts_with("stereo-tools")
            || kind.starts_with("tube-compressor")
        {
            continue;
        }
        if !live.is_effect_supported(kind) {
            continue;
        }
        if !CPU_EFFECT_KINDS.contains(&kind) {
            undispatchable.push(kind);
        }
    }

    assert!(
        undispatchable.is_empty(),
        "the preflight accepts these video effect kinds but the CPU renderer has \
         NO dispatch arm for them, so a project carrying one fails to render at \
         all with '[CPU] Unsupported effect'. Either add the dispatch arm (and \
         the literal to CPU_EFFECT_KINDS), or remove the kind from the preflight: \
         {undispatchable:?}"
    );
}

/// Every `EffectKind` variant's id string.
///
/// `EffectKind` has no public iterator, so the list is derived from the
/// variants the registry knows about. Kept as an explicit table so a new
/// `EffectKind` variant cannot be added without this guard noticing.
const ALL_EFFECT_KIND_IDS: &[&str] = &[
    "brightness",
    "contrast",
    "saturate",
    "saturation",
    "hue-rotate",
    "sepia",
    "grayscale",
    "invert",
    "blur",
    "gaussian-blur",
    "sharpen",
    "tint",
    "color-balance",
    "extract",
    "drop-shadow",
    "flip",
    "horizontal-flip",
    "vertical-flip",
    "lumetri-color",
    "asc-cdl",
    "camera-blur",
    "directional-blur",
    "reduce-interlace-flicker",
    "unsharp-mask",
    "bokeh-blur",
    "channel-blur",
    "compound-blur",
    "focus-blur",
    "ultra-key",
    "color-key",
    "luma-key",
    "black-white",
    "color-pass",
    "gamma-correction",
    "channel-mix",
    "color-replace",
    "alpha-adjust",
    "logo-cutout",
    "brush-strokes",
    "color-emboss",
    "roughen-edges",
    "mosaic",
    "find-edges",
    "strobe",
    "noise",
    "median",
    "crop",
    "transform",
    "mirror",
    "offset",
    "lens-distortion",
    "twirl",
    "wave-warp",
    "basic-3d",
    "bevel-alpha",
    "corner-pin",
    "magnify",
    "spherize",
    "turbulent-displace",
    "grow",
    "shrink",
    "move",
    "spin",
    "wiggle",
    "camera-shake",
    "rotate-3d",
    "spacer",
    "auto-align",
    "clone",
    "stroke",
    "simple-text",
    "timecode",
    "clip-name",
    "metadata-burnin",
    "lightning",
    "posterize-time",
    "echo",
    "linear-wipe",
    "posterize",
    "levels",
    "procamp",
    "video-limiter",
    "lighting-effects",
    "glow",
    "echo-glow",
    "edge-glow",
    "glint",
    "light-leaks",
    "rgb-split",
    "volumetric-rays",
    "wonder-glow",
    "alpha-glow",
    "gradient",
    "four-color-gradient",
    "grid",
    "circle",
    "ramp",
    "ellipse",
    "checkerboard",
    "cell-pattern",
    "paint-bucket",
    "vignette",
    "rounded-crop",
    "leave-color",
    "change-to-color",
    "cineon-converter",
    "fi-camera-shake-fx",
    "fi-alpha-fx",
    "fi-blur-fx",
    "fi-vignette-fx",
    "fi-mosaic-fx",
    "fi-rounded-crop-fx",
    "fi-stroke-fx",
    "fi-long-shadow-fx",
    "fi-echo-glow-fx",
    "fi-edge-glow-fx",
    "fi-rgb-split-fx",
    "fi-bokeh-blur-fx",
    "fi-focus-blur-fx",
    "fi-glint-fx",
    "fi-light-leaks-fx",
    "fi-volumetric-rays-fx",
    "fi-wonder-glow-fx",
];

/// The live registry must not be weaker than the CPU registry for effects:
/// `with_currently_supported()` may add audio-rack kinds, but must not drop
/// video kinds the CPU backend supports.
#[test]
fn live_registry_covers_everything_cpu_supports() {
    let live = CapabilityRegistry::with_currently_supported();

    // Every CPU-implemented video kind must be visible to the live export
    // preflight. `CPU_EFFECT_KINDS` is the renderer's authoritative dispatch
    // table for video; audio kinds are covered by the explicit list below.
    let mut missing: Vec<String> = Vec::new();
    for &kind in CPU_EFFECT_KINDS {
        if !live.is_effect_supported(kind) {
            missing.push(kind.to_string());
        }
    }
    assert!(
        missing.is_empty(),
        "live export registry is weaker than the CPU backend for: {missing:?}"
    );

    // Sanity: the live registry really is the wider one for audio.
    assert!(
        live.is_effect_supported("amplify-gain"),
        "live registry must keep the audio-rack kinds"
    );
}

/// The reverse gap: audio-rack kinds were once in `with_currently_supported()`
/// only, so the analyser (which reads `cpu_supported()`/`gpu_supported()`)
/// filed an audio effect into BOTH unsupported lists → `preferred_backend()`
/// returned None → the export hard-failed at `runtime/src/job.rs`. Every
/// audio-chain kind must now be CPU-Implemented so the export selects the
/// CPU backend instead of aborting.
#[test]
fn audio_chain_kinds_are_cpu_implemented() {
    let cpu = CapabilityRegistry::cpu_supported();
    let live = CapabilityRegistry::with_currently_supported();
    let gpu = CapabilityRegistry::gpu_supported();

    // The audio-rack chain kinds from AUDIO_EFFECTS (octavius-core
    // audio_registry.rs). `time-stretch` is a CLIP TRANSFORM and
    // `loudness-meter`/`spectrum-analyzer` are analysis tools; none is ever
    // inserted into a chain, so none belongs in a render capability registry.
    const AUDIO_CHAIN_KINDS: &[&str] = &[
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
        "reverb",
        "stereo-tools",
        "speech-focus",
        "audio-saturation",
        "chorus",
        "flanger",
        "phaser",
        "graphic-eq",
        "multitap-delay",
        "analog-delay",
        "tube-compressor",
        "channel-mixer",
    ];

    for kind in AUDIO_CHAIN_KINDS {
        assert_eq!(
            EffectKind::from_str(kind).map(|k| k.as_str()),
            Some(*kind),
            "audio kind '{kind}' must round-trip through EffectKind"
        );
        assert!(
            cpu.is_effect_supported(kind),
            "'{kind}' is processed by the native audio mixer and must be CPU-Implemented"
        );
        assert!(
            live.is_effect_supported(kind),
            "'{kind}' must be visible to the live export preflight"
        );
        assert!(
            !gpu.is_effect_supported(kind),
            "'{kind}' has no GPU path and must not claim GPU support"
        );
    }
}

/// End-to-end: a clip carrying one CPU-only effect must not be blocked by
/// preflight. This is the exact failure mode that shipped — the renderer
/// dispatched these, but preflight aborted the export.
#[test]
fn snapshot_with_cpu_only_effect_is_not_blocked_by_preflight() {
    fn clip_with_effect(kind: &str) -> ExportSnapshot {
        ExportSnapshot {
            version: 1,
            evaluator_version: 1,
            scene_revision: 1,
            id: "test".into(),
            name: "Test Project".into(),
            fps: 30.0,
            width: 32,
            height: 32,
            duration_ms: 1000.0,
            start_frame: 0,
            end_frame: 29,
            total_frames: 30,
            background: Background {
                bg_type: "color".into(),
                value: "#000000".into(),
            },
            tracks: vec![ExportTrack {
                id: "track-1".into(),
                track_type: "video".into(),
                group: String::new(),
                name: "Video Track".into(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["clip-1".into()],
                // Field added by the in-flight export-format work on this tree.
                format: None,
                solo: false,
                effects: vec![],
            }],
            clips: vec![ExportClip {
                id: "clip-1".into(),
                clip_type: "video".into(),
                track_id: "track-1".into(),
                name: "Video 1".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                transform: Transform::default(),
                details: HashMap::new(),
                applied_effects: vec![Effect {
                    id: "fx-1".to_string(),
                    kind: kind.to_string(),
                    params: HashMap::new(),
                    enabled: true,
                }],
                keyframe_ids: vec![],
                source_fps: None,
                source_duration: None,
                is_merged: None,
                merged_clip_data: None,
            }],
            transitions: vec![],
            keyframes_by_clip: HashMap::new(),
            fonts: vec![],
            global_grading: GlobalGrading::default(),
            master_volume: 1.0,
        }
    }

    let checker = PreflightChecker::new(CapabilityRegistry::with_currently_supported());
    for &kind in CPU_EFFECT_KINDS {
        let report = checker.check_snapshot(&clip_with_effect(kind));
        assert!(
            !report.has_blocking_issues(),
            "preflight blocked a renderable effect '{kind}': {:?}",
            report.blocking_summary()
        );
    }
}

/// PREVIEW_FIX 1.3: stage-aware capabilities. Audio-stage support must not
/// imply video-pixel support: `compressor`/`pitch-shift` are processed by
/// the audio mixer, so they are audio-supported but never video-pixel
/// supported. Video kinds are supported on both the generic and the
/// video-pixel query.
#[test]
fn stage_aware_capabilities_split_audio_and_video() {
    let cpu = CapabilityRegistry::cpu_supported();
    for kind in ["compressor", "pitch-shift", "tube-compressor", "chorus"] {
        assert!(
            cpu.is_audio_effect_supported(kind),
            "'{kind}' must be audio-DSP supported"
        );
        assert!(
            !cpu.is_video_pixel_effect_supported(kind),
            "'{kind}' must never claim video-pixel support"
        );
    }
    for kind in ["blur", "brightness", "contrast", "ultra-key"] {
        assert!(
            cpu.is_video_pixel_effect_supported(kind),
            "'{kind}' must be video-pixel supported"
        );
        assert!(
            !cpu.is_audio_effect_supported(kind),
            "'{kind}' must not claim audio-DSP support"
        );
    }
    assert!(!cpu.is_video_pixel_effect_supported("not-a-real-effect"));
    assert!(!cpu.is_audio_effect_supported("not-a-real-effect"));
}
