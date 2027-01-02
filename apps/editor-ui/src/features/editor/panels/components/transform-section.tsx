"use client";

import React, { useState, useCallback, useEffect } from "react";
import { Slider } from "@/components/ui/slider";
import { NumericField } from "@/components/ui/numeric-field";
import { ChevronDown, ChevronRight, RotateCcw } from "lucide-react";
import { cn } from "@/lib/utils";
import { kfEpsilon } from "@/lib/numeric";
import { useRafThrottle } from "../../hooks/use-raf-throttle";
import {
  useKeyframeStore,
  type AnimatableProperty,
  PROPERTY_DEFAULTS,
  beginKeyframeEdit,
  endKeyframeEdit,
} from "../../store/use-keyframe-store";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectCanvasSize, selectFps, selectPlayheadTime } from "../../engine/selectors";
import { getClipLocalTimeMs } from "../../engine/clip-time";
import { ParamStopwatch } from "./effect-keyframe-control";

interface TransformSectionProps {
  clipId: string;
  clip: any;
  onTransformChange: (property: string, value: number) => void;
  onUniformScaleChange?: (percent: number) => void;
  onPropertyChange: (property: string, value: any) => void;
}

interface PropertyRowProps {
  clipId: string;
  property: AnimatableProperty;
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  currentTimeMs: number;
  onChange: (v: number) => void;
}

const PropertyRow: React.FC<PropertyRowProps> = ({
  clipId,
  property,
  label,
  value,
  min,
  max,
  step = 1,
  unit = "",
  currentTimeMs,
  onChange,
}) => {
  const fps = useEngineSelector(selectFps);
  // Subscribe to the playhead so sliders track scrubbing reliably.
  useEngineSelector((s) => s.ui?.playheadTime ?? 0);
  const playheadLocalMs = getClipLocalTimeMs(clipId);
  const { hasKeyframes, addKeyframe, removeKeyframe, getTrack, getValue } = useKeyframeStore();
  const isAnimated = hasKeyframes(clipId, property);
  const rawKfValue = isAnimated ? getValue(clipId, property, playheadLocalMs) : value;
  const safeKfValue = Number.isFinite(rawKfValue) ? rawKfValue : (PROPERTY_DEFAULTS[property] ?? value);
  const eps = kfEpsilon(fps);
  const keyframeAtPlayhead = (() => {
    if (!isAnimated) return null;
    const track = getTrack(clipId, property);
    return track?.keyframes.find((k) => Math.abs(k.time - playheadLocalMs) <= eps) ?? null;
  })();

  const [localValue, setLocalValue] = useState(safeKfValue);

  useEffect(() => {
    setLocalValue(safeKfValue);
  }, [safeKfValue]);

  const handleAddAtPlayhead = useCallback(() => {
    addKeyframe(clipId, property, playheadLocalMs, localValue);
  }, [clipId, property, playheadLocalMs, localValue, addKeyframe]);

  const handleRemoveAtPlayhead = useCallback(() => {
    beginKeyframeEdit();
    try {
      const track = getTrack(clipId, property);
      const hit = track?.keyframes.find((k) => Math.abs(k.time - playheadLocalMs) <= eps);
      if (hit) removeKeyframe(clipId, property, hit.id);
    } finally {
      endKeyframeEdit(`remove ${property} keyframe`);
    }
  }, [clipId, property, playheadLocalMs, eps, getTrack, removeKeyframe]);

  // Auto-keyframe: when property is already animated and user changes value,
  // automatically create/update a keyframe at the current playhead time.
  const autoKeyframe = useCallback(
    (v: number) => {
      if (!hasKeyframes(clipId, property)) return;
      addKeyframe(clipId, property, playheadLocalMs, v);
    },
    [clipId, property, playheadLocalMs, hasKeyframes, addKeyframe]
  );

  // Converged on useRafThrottle (previously a hand-rolled rAF + cleanup):
  // slider drags commit onChange + autoKeyframe at most once per frame while
  // the slider thumb itself updates instantly via setLocalValue.
  const emitChange = useRafThrottle((v: number) => {
    onChange(v);
    autoKeyframe(v);
  });

  const handleReset = useCallback(() => {
    const def = PROPERTY_DEFAULTS[property];
    setLocalValue(def);
    // Clear any keyframe track for this property so the engine override
    // (the engine merges keyframe overrides on top of transform)
    // does not keep the element offscreen after reset.
    if (hasKeyframes(clipId, property)) {
      const track = getTrack(clipId, property);
      if (track) {
        beginKeyframeEdit();
        try {
          for (const kf of [...track.keyframes]) {
            removeKeyframe(clipId, property, kf.id);
          }
        } finally {
          endKeyframeEdit(`reset ${property}`);
        }
      }
    }
    onChange(def);
  }, [clipId, property, onChange, hasKeyframes, getTrack, removeKeyframe]);

  return (
    <div className="flex items-center gap-1 px-1.5 py-0.5 hover:bg-white/5 rounded group">
      <ParamStopwatch
        atPlayhead={!!keyframeAtPlayhead}
        animated={isAnimated}
        onAdd={handleAddAtPlayhead}
        onRemove={handleRemoveAtPlayhead}
      />

      <span className="text-[10px] text-muted-foreground w-12 flex-none truncate">{label}</span>

      <div className="flex-1 min-w-0">
        <Slider
          value={[localValue]}
          min={min}
          max={max}
          step={step}
          onValueChange={([v]) => {
            setLocalValue(v);
            emitChange(v);
          }}
          className="h-0.5"
        />
      </div>

      <NumericField
        className="w-[52px] flex-none justify-end"
        value={localValue}
        min={min}
        max={max}
        step={step}
        precision={1}
        ariaLabel={label}
        onChange={(v) => {
          setLocalValue(v);
          emitChange(v);
        }}
      />

      {unit && <span className="text-[9px] text-muted-foreground w-3 shrink-0">{unit}</span>}

      <button
        onClick={handleReset}
        className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground hover:text-white shrink-0"
      >
        <RotateCcw className="w-2 h-2" />
      </button>
    </div>
  );
};

export const TransformSection: React.FC<TransformSectionProps> = ({
  clipId,
  clip,
  onTransformChange,
  onUniformScaleChange,
  onPropertyChange,
}) => {
  const [isOpen, setIsOpen] = useState(false);
  const canvasSize = useEngineSelector(selectCanvasSize);
  // Live playhead (re-renders on scrub so rows stay in sync).
  const currentTimeMsValue = useEngineSelector(selectPlayheadTime, { skipPlayhead: false });

  return (
    <div className="border-b border-border/30">
      <div
        role="button"
        tabIndex={0}
        onClick={() => setIsOpen(!isOpen)}
        onKeyDown={(e) => e.key === 'Enter' && setIsOpen(!isOpen)}
        className="flex items-center gap-1 w-full px-1.5 py-1 text-[10px] font-medium text-muted-foreground hover:text-white transition-colors cursor-pointer"
      >
        {isOpen ? <ChevronDown className="w-2 h-2 shrink-0" /> : <ChevronRight className="w-2 h-2 shrink-0" />}
        <span className="truncate">Transform</span>
      </div>
      {isOpen && (
        <div className="pb-1 px-1.5">
          <div className="flex items-center gap-1 px-1.5 py-0.5 hover:bg-white/5 rounded group">
            <span className="text-[10px] text-muted-foreground w-14 flex-none truncate">Position</span>
            <div className="flex-1 min-w-0 flex items-center gap-1">
              {([
                { key: "top", label: "Top" },
                { key: "center", label: "Center" },
                { key: "bottom", label: "Bottom" },
              ] as const).map((opt) => {
				const canvasHeight = (canvasSize as { width: number; height: number })?.height ?? 1080;
				// The transform.y offset is an absolute pixel translation
				// applied by calculateContainerStyles via translateY().
				// Captions are centered at y=0 in the BaseSequence, so
				// these offsets move the text up/down from center.
				// Ratios are small enough to keep text visible in the
				// scaled preview panel (which is much smaller than canvas).
				const offsetRatio: Record<string, number> = {
					top: -0.4,
					center: 0,
					bottom: 0.3,
				};
                const targetY = Math.round(offsetRatio[opt.key] * canvasHeight);
                const isActive = Math.abs((clip.transform?.y ?? 0) - targetY) < 4;
                return (
                  <button
                    key={opt.key}
                    type="button"
                    onClick={() => onTransformChange("y", targetY)}
                    className={
                      "flex-1 h-6 px-1 rounded-sm text-[10px] transition-colors " +
                      (isActive
                        ? "bg-emerald-500/20 text-emerald-400 border border-emerald-500/30"
                        : "bg-white/5 text-zinc-400 border border-white/10 hover:bg-white/10 hover:text-white")
                    }
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>
          </div>
          <PropertyRow
            clipId={clipId}
            property="positionX"
            label="Position X"
            value={clip.transform?.x ?? 0}
            min={-4000}
            max={4000}
            step={1}
            unit="px"
            currentTimeMs={currentTimeMsValue}
            onChange={(v) => onTransformChange("x", v)}
          />
          <PropertyRow
            clipId={clipId}
            property="positionY"
            label="Position Y"
            value={clip.transform?.y ?? 0}
            min={-4000}
            max={4000}
            step={1}
            unit="px"
            currentTimeMs={currentTimeMsValue}
            onChange={(v) => onTransformChange("y", v)}
          />
          <PropertyRow
            clipId={clipId}
            property="scale"
            label="Scale"
            value={clip.transform?.scaleX !== undefined ? clip.transform.scaleX * 100 : 100}
            min={1}
            max={500}
            step={1}
            unit="%"
            currentTimeMs={currentTimeMsValue}
            onChange={(v) => {
              if (onUniformScaleChange) {
                onUniformScaleChange(v);
                return;
              }
              const scaleFactor = v / 100;
              onTransformChange("scaleX", scaleFactor);
              onTransformChange("scaleY", scaleFactor);
            }}
          />
          <PropertyRow
            clipId={clipId}
            property="rotation"
            label="Rotation"
            value={clip.transform?.rotate ?? 0}
            min={-360}
            max={360}
            step={1}
            unit="°"
            currentTimeMs={currentTimeMsValue}
            onChange={(v) => onTransformChange("rotate", v)}
          />
          <PropertyRow
            clipId={clipId}
            property="anchorX"
            label="Anchor X"
            value={clip.transform?.anchorX !== undefined ? clip.transform.anchorX * 100 : 50}
            min={0}
            max={100}
            step={1}
            unit="%"
            currentTimeMs={currentTimeMsValue}
            onChange={(v) => onTransformChange("anchorX", v / 100)}
          />
          <PropertyRow
            clipId={clipId}
            property="anchorY"
            label="Anchor Y"
            value={clip.transform?.anchorY !== undefined ? clip.transform.anchorY * 100 : 50}
            min={0}
            max={100}
            step={1}
            unit="%"
            currentTimeMs={currentTimeMsValue}
            onChange={(v) => onTransformChange("anchorY", v / 100)}
          />
        </div>
      )}
    </div>
  );
};
