import { useMemo } from "react";
import { ASPECT_PRESETS, SAFE_ZONE_PRESETS } from "./guide-constants";
import { aspectMaskPath, compositionLines, computeActiveFrame } from "./guide-geometry";
import type { PreviewGuideState, Rect, SafeZoneKind, CompositionSpace } from "./types";

function resolveTargetRatio(aspect: PreviewGuideState["aspectRatio"]): number | null {
  if (!aspect.enabled) return null;
  if (aspect.preset === "custom") return aspect.customRatio ?? aspect.ratio ?? null;
  if (aspect.ratio != null) return aspect.ratio;
  if (aspect.preset) {
    const def = ASPECT_PRESETS.find((p) => p.id === aspect.preset);
    if (def) return def.ratio;
  }
  return null;
}

// ── Safe zone color/style per kind ─────────────────────────────────────────

export const SAFE_ZONE_STYLES: Record<SafeZoneKind, { stroke: string; dash: string; label: string }> = {
  action: { stroke: "rgba(255,255,255,0.65)", dash: "6 4", label: "Action Safe" },
  title: { stroke: "rgba(255,220,90,0.9)", dash: "4 4", label: "Title Safe" },
  subtitle: { stroke: "rgba(120,200,255,0.85)", dash: "2 3", label: "Subtitle" },
  platform: { stroke: "rgba(255,120,120,0.7)", dash: "8 4", label: "Platform" },
};

// ── Component ────────────────────────────────────────────────────────────────

export function deriveGuideGeometry(canvasSize: CompositionSpace, guides: PreviewGuideState | null) {
  if (!guides || !guides.visible) return null;

  const targetRatio = resolveTargetRatio(guides.aspectRatio);
  const activeFrame = computeActiveFrame(canvasSize, targetRatio);

  // Aspect mask
  const maskPath = guides.aspectRatio.enabled ? aspectMaskPath(canvasSize, activeFrame) : null;
  const maskOpacity = guides.aspectRatio.maskOpacity;

  // Composition lines (operate on activeFrame per §5)
  let compLines: ReturnType<typeof compositionLines> = [];
  let showCenterDot = false;
  if (guides.composition.enabled && guides.composition.type !== "none") {
    compLines = compositionLines(guides.composition.type, activeFrame);
    showCenterDot = guides.composition.type === "center";
  }

  // Safe zones
  let safeRects: Array<{ kind: SafeZoneKind; rect: Rect }> = [];
  if (guides.safeZone.enabled && guides.safeZone.presetId) {
    const preset = SAFE_ZONE_PRESETS.find((p) => p.id === guides.safeZone.presetId);
    if (preset) {
      for (const [kind, rect] of Object.entries(preset.zones) as Array<[SafeZoneKind, Rect | undefined]>) {
        if (!rect) continue;
        if (!guides.safeZone.visibleKinds[kind]) continue;
        // Rect is normalized 0–1 in activeFrame space; convert to canvas space
        safeRects.push({
          kind,
          rect: {
            x: activeFrame.x + rect.x * activeFrame.width,
            y: activeFrame.y + rect.y * activeFrame.height,
            w: rect.w * activeFrame.width,
            h: rect.h * activeFrame.height,
          },
        });
      }
    }
  }

  // Center point for center cross
  const centerDot = showCenterDot
    ? { x: activeFrame.x + activeFrame.width / 2, y: activeFrame.y + activeFrame.height / 2 }
    : null;

  return {
    activeFrame,
    maskPath,
    maskOpacity,
    compLines,
    centerDot,
    safeRects,
    composition: guides.composition,
    safeOpacity: guides.safeZone.opacity,
    aspectBorder: guides.aspectRatio.borderEnabled,
    targetRatio,
  };
}

export function useGuideGeometry(canvasSize: CompositionSpace, guides: PreviewGuideState | null) {
  return useMemo(() => deriveGuideGeometry({ width: canvasSize.width, height: canvasSize.height }, guides),
    [canvasSize.width, canvasSize.height, guides]);
}
