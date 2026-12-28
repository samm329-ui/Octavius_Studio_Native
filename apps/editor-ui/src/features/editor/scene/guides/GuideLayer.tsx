"use client";

import React, { useEffect, useMemo, useState } from "react";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectCanvasSize } from "../../engine/selectors";
import { nativeFileUrl } from "../../bridge/native-asset-url";
import { ASPECT_PRESETS } from "./guide-constants";
import { customOverlayRect } from "./guide-geometry";
import { useGuideGeometry, SAFE_ZONE_STYLES } from "./use-guide-geometry";
import type { PreviewGuideState } from "./types";

// ── Resolve target ratio from guide state ──────────────────────────────────

const GuideLayer: React.FC = () => {
  // Subscribe ONLY to canvasSize + guides. Never to playhead/timeline.
  const canvasSize = useEngineSelector(selectCanvasSize);
  const guides = useEngineSelector((s) => (s as unknown as { ui: { guides: PreviewGuideState } }).ui?.guides ?? null);

  // Custom overlay object URL resolution (async, cached per assetId)
  const [customUrl, setCustomUrl] = useState<string | null>(null);

  const assetId = guides?.customOverlay.assetId ?? null;
  const enabled = guides?.customOverlay.enabled ?? false;

  useEffect(() => {
    if (!enabled || !assetId) {
      setCustomUrl(null);
      return;
    }
    let cancelled = false;
    // Try asset resolver first; fall back to entry.objectUrl / uploads
    (async () => {
      try {
        // Check if assetId is already a URL (data: or blob: or http)
        if (assetId.startsWith("data:") || assetId.startsWith("blob:") || assetId.startsWith("http")) {
          if (!cancelled) setCustomUrl(assetId);
          return;
        }
        // Try resolve via the media rows (upload / library)
        const { engineStore } = await import("../../engine/engine-core");
        const state = engineStore.getState() as unknown as {
          uploads?: Array<{ id: string; nativePath?: string; objectUrl?: string }>;
          assets?: Record<string, { url?: string }>;
        };
        const upload = state.uploads?.find((u) => u.id === assetId);
        if (upload?.objectUrl && !cancelled) {
          setCustomUrl(upload.objectUrl);
          return;
        }
        // A stored file with no URL yet: derive the asset-protocol URL from its
        // real path. The retired OPFS resolver is gone — `nativePath` already
        // names a real file, so there is nothing else to try.
        if (upload?.nativePath && !cancelled) {
          setCustomUrl(nativeFileUrl(upload.nativePath));
          return;
        }
        const asset = state.assets?.[assetId];
        if (asset?.url && !cancelled) {
          setCustomUrl(asset.url);
          return;
        }
        if (!cancelled) setCustomUrl(null);
      } catch {
        if (!cancelled) setCustomUrl(null);
      }
    })();
    return () => { cancelled = true; };
  }, [assetId, enabled]);

  const derived = useGuideGeometry(canvasSize, guides);

  if (!guides || !guides.visible || !derived) return null;

  const hasAnyVisible =
    (guides.composition.enabled && guides.composition.type !== "none") ||
    (guides.aspectRatio.enabled && derived.maskPath != null) ||
    (guides.aspectRatio.enabled && derived.aspectBorder && derived.activeFrame.width < canvasSize.width - 0.5) ||
    (guides.safeZone.enabled && derived.safeRects.length > 0) ||
    (guides.customOverlay.enabled && customUrl);

  if (!hasAnyVisible && !guides.aspectRatio.enabled) return null;
  // Even if only aspect ratio frame border needs showing, render:
  const showAspectBorder =
    guides.aspectRatio.enabled &&
    derived.aspectBorder &&
    (derived.activeFrame.width < canvasSize.width - 0.5 || derived.activeFrame.height < canvasSize.height - 0.5);

  // If nothing to draw at all, bail
  if (!hasAnyVisible && !showAspectBorder) return null;

  const vb = `0 0 ${canvasSize.width} ${canvasSize.height}`;

  return (
    <svg
      data-guide-layer="true"
      data-ai-exclude="true"
      className="pointer-events-none absolute inset-0"
      style={{
        width: "100%",
        height: "100%",
        overflow: "visible",
        zIndex: 110,
      }}
      viewBox={vb}
      preserveAspectRatio="none"
      aria-hidden
    >
      {/* Aspect ratio mask — dimmed outside active frame */}
      {derived.maskPath && (
        <path d={derived.maskPath} fill={`rgba(0,0,0,${derived.maskOpacity})`} fillRule="evenodd" />
      )}

      {/* Aspect ratio active frame border */}
      {showAspectBorder && (
        <rect
          x={derived.activeFrame.x}
          y={derived.activeFrame.y}
          width={derived.activeFrame.width}
          height={derived.activeFrame.height}
          fill="none"
          stroke="rgba(255,255,255,0.75)"
          strokeWidth={1}
          vectorEffect="non-scaling-stroke"
        />
      )}

      {/* Safe zones */}
      {derived.safeRects.map(({ kind, rect }) => {
        const style = SAFE_ZONE_STYLES[kind];
        return (
          <rect
            key={kind}
            x={rect.x}
            y={rect.y}
            width={rect.w}
            height={rect.h}
            fill="none"
            stroke={style.stroke}
            strokeWidth={1}
            strokeDasharray={style.dash}
            opacity={derived.safeOpacity}
            vectorEffect="non-scaling-stroke"
          />
        );
      })}

      {/* Composition guides */}
      {derived.compLines.map((l, i) => (
        <line
          key={i}
          x1={l.x1}
          y1={l.y1}
          x2={l.x2}
          y2={l.y2}
          stroke={derived.composition.color}
          strokeWidth={derived.composition.lineWidth}
          opacity={derived.composition.opacity}
          vectorEffect="non-scaling-stroke"
        />
      ))}

      {/* Center dot */}
      {derived.centerDot && (
        <circle
          cx={derived.centerDot.x}
          cy={derived.centerDot.y}
          r={3}
          fill={derived.composition.color}
          opacity={derived.composition.opacity}
        />
      )}

      {/* Ratio label — tiny, low opacity, corner of active frame */}
      {guides.aspectRatio.enabled && derived.targetRatio && (
        <text
          x={derived.activeFrame.x + 6}
          y={derived.activeFrame.y + 14}
          fontSize={10}
          fontFamily="ui-monospace, monospace"
          fill="rgba(255,255,255,0.55)"
          style={{ paintOrder: "stroke", stroke: "rgba(0,0,0,0.6)", strokeWidth: 2 }}
        >
          {formatRatioLabel(derived.targetRatio)}
        </text>
      )}

      {/* Custom overlay image */}
      {guides.customOverlay.enabled && customUrl && (
        <CustomOverlayImage
          frame={derived.activeFrame}
          url={customUrl}
          opacity={guides.customOverlay.opacity}
          scale={guides.customOverlay.scale}
          position={guides.customOverlay.position}
        />
      )}
    </svg>
  );
};

function formatRatioLabel(r: number): string {
  // Try to match preset labels, else numeric
  const preset = ASPECT_PRESETS.find((p) => Math.abs(p.ratio - r) < 0.001);
  if (preset) return preset.id;
  // Format as e.g. 21:9 approx
  if (r >= 1) return `${r.toFixed(2)}:1`;
  return `1:${(1 / r).toFixed(2)}`;
}

const CustomOverlayImage: React.FC<{
  frame: { x: number; y: number; width: number; height: number };
  url: string;
  opacity: number;
  scale: number;
  position: { x: number; y: number };
}> = ({ frame, url, opacity, scale, position }) => {
  const [natural, setNatural] = useState<{ width: number; height: number } | null>(null);

  useEffect(() => {
    const img = new window.Image();
    img.onload = () => setNatural({ width: img.naturalWidth, height: img.naturalHeight });
    img.onerror = () => setNatural({ width: frame.width, height: frame.height });
    img.src = url;
  }, [url, frame.width, frame.height]);

  const rect = useMemo(() => {
    const imgSize = natural ?? { width: frame.width, height: frame.height };
    return customOverlayRect(frame, imgSize, scale, position);
  }, [frame, natural, scale, position]);

  return <image href={url} x={rect.x} y={rect.y} width={rect.width} height={rect.height} opacity={opacity} preserveAspectRatio="xMidYMid meet" />;
};

export default GuideLayer;
