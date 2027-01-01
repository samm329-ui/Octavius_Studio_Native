// Part 2 of the split module (mechanical; logic unchanged).
import type { SemanticWarning, StructuralError, ValidationResult } from "./part_01";
import { NON_RENDERABLE_CLIP_TYPES, PARTIAL_CLIP_TYPES, classifyKeyframeName, validateMasks, validateShape, validateTypography } from "./part_01";
import type { ExportSnapshot } from "../../export/types";
import { SNAPSHOT_VERSION, CANONICAL_KEYFRAME_PROPERTIES, EFFECT_PARAM_KEY_PREFIX, MASK_TRACK_KEY_PREFIX } from "../../export/types";


// ─── Validation ─────────────────────────────────────────────────────────────

export function validateSnapshot(snapshot: ExportSnapshot): ValidationResult {
  const structural: StructuralError[] = [];
  const semantic: SemanticWarning[] = [];

  // ── Version compatibility ──────────────────────────────────────────────
  if (snapshot.version !== SNAPSHOT_VERSION) {
    structural.push({
      type: "version_mismatch",
      message: `Snapshot version ${snapshot.version} does not match expected ${SNAPSHOT_VERSION}`,
    });
  }

  // Structural checks (abort on these)
  if (!snapshot.fps || snapshot.fps <= 0) {
    structural.push({ type: "missing_fps", message: "Invalid FPS" });
  }

  if (!snapshot.width || !snapshot.height) {
    structural.push({ type: "missing_canvas", message: "Missing canvas dimensions" });
  }

  if (!snapshot.clips || snapshot.clips.length === 0) {
    structural.push({ type: "missing_clip", message: "No clips to export" });
  }

  // Check for duplicate IDs
  const clipIds = new Set<string>();
  for (const clip of snapshot.clips) {
    if (clipIds.has(clip.id)) {
      structural.push({ type: "duplicate_id", message: `Duplicate clip ID: ${clip.id}` });
    }
    clipIds.add(clip.id);
  }

  // ── Keyframe track canonical-name validation ───────────────────────────
  // Every track must have a known canonical name (or effect.{id}.{param}).
  if (snapshot.keyframesByClip) {
    for (const [clipId, propMap] of Object.entries(snapshot.keyframesByClip)) {
      if (!clipIds.has(clipId)) {
        structural.push({
          type: "missing_clip",
          message: `Keyframes reference non-existent clip: ${clipId}`,
        });
      }
      for (const propName of Object.keys(propMap)) {
        const verdict = classifyKeyframeName(propName);
        if (verdict === "unknown") {
          structural.push({
            type: "unknown_keyframe_property",
            message: `Unknown keyframe property "${propName}" for clip "${clipId}" — not a canonical name`,
            clipId,
          });
        } else if (verdict === "deferred") {
          // Accepted (Phase 1A deferral) but never silent — see DEFERRED_KEYFRAME_NAMES.
          semantic.push({
            type: "deferred_keyframe_property",
            message: `Keyframe track "${propName}" for clip "${clipId}" is a deferred audio/timing property — accepted, but not yet canonicalized (Phase 1A)`,
            clipId,
          });
        }
      }
    }
  }

  // ── Transition validation ──────────────────────────────────────────────
  if (snapshot.transitions) {
    for (const transition of snapshot.transitions) {
      // Outgoing clip must exist
      if (!clipIds.has(transition.outgoingClipId)) {
        structural.push({
          type: "invalid_transition_reference",
          message: `Transition "${transition.id}" references non-existent outgoing clip: ${transition.outgoingClipId}`,
          transitionId: transition.id,
        });
      }
      // Incoming clip must exist if specified (null = edge transition)
      if (transition.incomingClipId && !clipIds.has(transition.incomingClipId)) {
        structural.push({
          type: "invalid_transition_reference",
          message: `Transition "${transition.id}" references non-existent incoming clip: ${transition.incomingClipId}`,
          transitionId: transition.id,
        });
      }
      // Duration must be positive — and not float dust: below half a
      // millisecond (see the native transition duration validation,
      // kept literal here to avoid an engine→render import) the native
      // evaluator takes a zero-width Shortened window that formats as
      // duration_ms=0.00.
      if (transition.durationMs < 0.5) {
        semantic.push({
          type: "unknown_transition_kind",
          message: `Transition "${transition.id}" has unplayable duration (${transition.durationMs}ms < 0.5ms) — delete it and re-create with a real duration`,
          transitionId: transition.id,
        });
      }
    }
  }

  // Semantic checks (warn but continue)
  for (const clip of snapshot.clips) {
    // Export guard: never silently drop content the native runtime cannot render.
    if (NON_RENDERABLE_CLIP_TYPES.has(clip.type)) {
      const hidden = isClipHidden(snapshot, clip.id);
      const inExportRange = isClipInExportRange(snapshot, clip);
      if (!hidden && inExportRange) {
        structural.push({
          type: "unsupported_clip_type",
          message:
            `Clip type "${clip.type}" (${clip.id}) cannot be rendered by the native export ` +
            `runtime. Remove it or disable the clip before exporting — the export would ` +
            `otherwise silently drop this content.`,
        });
      } else if (!hidden) {
        semantic.push({
          type: "unsupported_clip_type",
          message:
            `Clip type "${clip.type}" (${clip.id}) is outside the export range and was skipped.`,
          clipId: clip.id,
        });
      }
      continue;
    }

    // Partially supported clip types — warn but continue.
    if (PARTIAL_CLIP_TYPES.has(clip.type)) {
      semantic.push({
        type: "unsupported_clip_type",
        message: `Clip type "${clip.type}" is not fully supported in export`,
        clipId: clip.id,
      });
    }

    // Check for GPU-only effects
    if (clip.appliedEffects?.some(e => e.kind === "extract" || e.kind === "sharpen")) {
      semantic.push({
        type: "unsupported_effect",
        message: "GPU-only effects may not render correctly in Canvas backend",
        clipId: clip.id,
      });
    }

    // Check for missing media
    if ((clip.type === "video" || clip.type === "image") && !clip.details.src) {
      semantic.push({
        type: "missing_font",
        message: `Clip missing source media`,
        clipId: clip.id,
      });
    }

    // ── Legacy field migration verification ─────────────────────────────
    // The snapshot writer (snapshot-canonicalize.ts) must have migrated the
    // legacy details.crop object to cropTop/Right/Bottom/Left fractions.
    if (clip.details.crop && typeof clip.details.crop === "object") {
      structural.push({
        type: "unmigrated_legacy_field",
        message: `Clip "${clip.id}" still has legacy details.crop object — writer migration incomplete`,
        clipId: clip.id,
      });
    }

    // ── Typography validation (Phase 6/7) ───────────────────────────────
    if (clip.type === "text" || clip.type === "caption") {
      validateTypography(clip, structural, semantic);
    }

    // ── Mask validation (Phase 8) ──────────────────────────────────────
    validateMasks(clip, structural, semantic);

    // ── Shape validation (Phase 8) ─────────────────────────────────────
    if (clip.type === "shape") {
      validateShape(clip, structural, semantic);
    }

    // ── Effect parameter validation ─────────────────────────────────────
    if (clip.appliedEffects) {
      for (const effect of clip.appliedEffects) {
        if (!effect.kind || typeof effect.kind !== "string") {
          semantic.push({
            type: "invalid_effect_params",
            message: `Clip "${clip.id}" has an effect with missing or invalid kind`,
            clipId: clip.id,
          });
        }
        if (!effect.params || typeof effect.params !== "object") {
          semantic.push({
            type: "invalid_effect_params",
            message: `Clip "${clip.id}" effect "${effect.kind}" has missing params object`,
            clipId: clip.id,
          });
        }
      }
    }
  }

  return {
    structural,
    semantic,
    valid: structural.length === 0,
  };
}

/** True when the clip's track is hidden or the track itself is not exported. */
export function isClipHidden(snapshot: ExportSnapshot, clipId: string): boolean {
  const clip = snapshot.clips.find((c) => c.id === clipId);
  if (!clip) return true;
  const track = snapshot.tracks.find((t) => t.id === clip.trackId);
  if (!track) return true;
  return track.hidden || track.type === "motion-graphic";
}

/** True when the clip's display range intersects the exported frame range. */
export function isClipInExportRange(snapshot: ExportSnapshot, clip: ExportSnapshot["clips"][number]): boolean {
  const exportStartMs = (snapshot.startFrame / snapshot.fps) * 1000;
  const exportEndMs = (snapshot.endFrame / snapshot.fps) * 1000;
  return clip.display.to > exportStartMs && clip.display.from < exportEndMs;
}

export function logValidationResult(result: ValidationResult): void {
  if (result.structural.length > 0) {
    console.error(`[SnapshotValidator] Structural errors (export will be aborted):`);
    for (const err of result.structural) {
      console.error(`  - ${err.type}: ${err.message}`);
    }
  }

  if (result.semantic.length > 0) {
    console.warn(`[SnapshotValidator] Semantic warnings (export will continue):`);
    for (const warn of result.semantic) {
      console.warn(`  - ${warn.type}: ${warn.message}${warn.clipId ? ` (clip: ${warn.clipId})` : ""}`);
    }
  }

  if (result.valid) {
    console.log(`[SnapshotValidator] Snapshot is valid`);
  }
}
