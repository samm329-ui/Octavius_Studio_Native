"use client";

import React, { useState, useCallback, useEffect, useRef } from "react";
import { Slider } from "@/components/ui/slider";
import { NumericField } from "@/components/ui/numeric-field";
import { RotateCcw } from "lucide-react";
import {
  useKeyframeStore,
  AnimatableProperty,
  PROPERTY_DEFAULTS,
  beginKeyframeEdit,
  endKeyframeEdit,
} from "../store/use-keyframe-store";
import { getClipLocalTimeMs } from "../engine/clip-time";
import { useEngineSelector } from "../engine/engine-provider";
import { selectFps } from "../engine/selectors";
import { beginEffectDrag, endEffectDrag, tickEffectDrag } from "../player/effect-drag";
import { EffectParamGesture } from "../engine/effect-param-coalescer";
import { finiteControlValue } from "./components/finite-control";
import { ParamStopwatch } from "./components/effect-keyframe-control";
import { requestKeyframePanelFocus } from "../store/use-keyframe-selection";
import { EffectControlsInner } from "./effect-controls/effect-controls-inner";

export { finiteControlValue };

const kfEpsilon = (fps: number) => Math.max(8, 1000 / Math.max(1, fps) / 2);

export interface PropertyRowProps {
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
  onGestureBegin?: () => void;
  onGestureEnd?: (label: string) => void;
}

export const PropertyRow: React.FC<PropertyRowProps> = ({
  clipId,
  property,
  label,
  value,
  min,
  max,
  step = 1,
  unit = "",
  onChange,
  onGestureBegin = () => beginEffectDrag(),
  onGestureEnd = (rowLabel: string) => endEffectDrag(rowLabel),
}) => {
  const fps = useEngineSelector(selectFps);
  useEngineSelector((s) => s.ui?.playheadTime ?? 0);
  const playheadLocalMs = getClipLocalTimeMs(clipId);
  const { hasKeyframes, addKeyframe, removeKeyframe, getTrack, getValue } = useKeyframeStore();
  const isAnimated = hasKeyframes(clipId, property);
  const rawKfValue = isAnimated ? getValue(clipId, property, playheadLocalMs) : value;
  const safeKfValue = finiteControlValue({
    raw: rawKfValue,
    defaultValue: PROPERTY_DEFAULTS[property] ?? value,
    min,
    max,
  });
  const eps = kfEpsilon(fps);
  const keyframeAtPlayhead = (() => {
    if (!isAnimated) return null;
    const track = getTrack(clipId, property);
    return track?.keyframes.find((k) => Math.abs(k.time - playheadLocalMs) <= eps) ?? null;
  })();

  const [localValue, setLocalValue] = useState(safeKfValue);
  const rafRef = useRef<number | null>(null);
  const pendingRef = useRef<number | null>(null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  useEffect(() => {
    setLocalValue(safeKfValue);
  }, [safeKfValue]);

  useEffect(() => {
    return () => {
      if (rafRef.current) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
      if (pendingRef.current !== null) {
        const pending = pendingRef.current;
        pendingRef.current = null;
        onChangeRef.current(pending);
      }
    };
  }, []);

  const handleAddAtPlayhead = useCallback(() => {
    if (!isAnimated) requestKeyframePanelFocus(clipId, property);
    addKeyframe(clipId, property, playheadLocalMs, localValue);
  }, [clipId, property, playheadLocalMs, localValue, addKeyframe, isAnimated]);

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

  const autoKeyframe = useCallback(
    (v: number) => {
      if (!hasKeyframes(clipId, property)) return;
      addKeyframe(clipId, property, playheadLocalMs, v);
    },
    [clipId, property, playheadLocalMs, hasKeyframes, addKeyframe]
  );

  const handleReset = useCallback(() => {
    const def = PROPERTY_DEFAULTS[property];
    setLocalValue(def);
    onChange(def);
  }, [property, onChange]);

  return (
    <div className="flex items-center gap-1.5 px-2 py-1 hover:bg-[rgba(255,255,255,0.025)] rounded-md group transition-colors">
      <ParamStopwatch
        atPlayhead={!!keyframeAtPlayhead}
        animated={isAnimated}
        onAdd={handleAddAtPlayhead}
        onRemove={handleRemoveAtPlayhead}
      />
      <span className="text-[10px] font-normal tracking-wide text-muted-foreground/80 w-[72px] flex-none truncate">{label}</span>
      <div className="flex-1 min-w-0">
        <Slider
          value={[localValue]}
          min={min}
          max={max}
          step={step}
          onValueChange={([v]) => {
            setLocalValue(v);
            if (rafRef.current) cancelAnimationFrame(rafRef.current);
            rafRef.current = requestAnimationFrame(() => {
              onChange(v);
              tickEffectDrag();
              autoKeyframe(v);
            });
          }}
          onPointerDown={() => onGestureBegin?.()}
          onValueCommit={() => onGestureEnd?.(label)}
          className="h-0.5"
        />
      </div>
      <NumericField
        className="w-[52px] flex-none justify-end"
        value={finiteControlValue({ raw: localValue, defaultValue: PROPERTY_DEFAULTS[property] ?? value, min, max })}
        min={min}
        max={max}
        step={step}
        ariaLabel={label}
        onChange={(v) => {
          setLocalValue(v);
          if (rafRef.current) cancelAnimationFrame(rafRef.current);
          rafRef.current = requestAnimationFrame(() => {
            onChange(v);
            tickEffectDrag();
            autoKeyframe(v);
          });
        }}
      />
      {unit && <span className="text-[9px] text-muted-foreground/80 w-6 shrink-0">{unit}</span>}
      <button onClick={handleReset} className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground hover:text-white shrink-0" title="Reset to default">
        <RotateCcw className="w-2 h-2" />
      </button>
    </div>
  );
};

export const EffectParamRangeControl: React.FC<{
  value: number;
  min: number;
  max: number;
  step?: number;
  disabled?: boolean;
  label: string;
  onChange: (value: number) => void;
  onGestureBegin: () => void;
  onGestureEnd: (label: string) => void;
  onReset: () => void;
}> = ({ value, min, max, step = 1, disabled, label, onChange, onGestureBegin, onGestureEnd, onReset }) => {
  const [draft, setDraft] = useState<number | null>(null);
  const lastEmittedRef = useRef<number | null>(null);

  useEffect(() => {
    if (lastEmittedRef.current === null) return;
    if (value === lastEmittedRef.current) return;
    lastEmittedRef.current = null;
    setDraft(null);
  }, [value]);

  const shown = draft ?? value;
  const emit = useCallback((v: number) => {
    lastEmittedRef.current = v;
    setDraft(v);
    onChange(v);
  }, [onChange]);

  return (
    <>
      <Slider
        value={[shown]}
        min={min}
        max={max}
        step={step}
        onValueChange={([v]) => emit(v)}
        onPointerDown={() => onGestureBegin()}
        onValueCommit={() => onGestureEnd(label)}
        disabled={disabled}
        className="flex-1 h-1"
      />
      <NumericField
        className="w-[52px] flex-none justify-end"
        value={shown}
        min={min}
        max={max}
        step={step}
        ariaLabel={label}
        disabled={disabled}
        onChange={(v) => emit(v)}
      />
      <button onClick={onReset} title={`Reset ${label}`} className="text-muted-foreground/50 hover:text-white opacity-0 group-hover:opacity-100 transition-opacity w-4 shrink-0">
        <RotateCcw className="w-2 h-2" />
      </button>
    </>
  );
};

export function useEffectParamCoalescedGesture(
  clipId: string | null,
  effectId: string,
  applyParamChanges: (entries: Array<{ key: string; value: unknown }>) => void,
) {
  const applyParamChangesRef = useRef(applyParamChanges);
  applyParamChangesRef.current = applyParamChanges;
  const gestureRef = useRef<EffectParamGesture | null>(null);
  if (!gestureRef.current) {
    gestureRef.current = new EffectParamGesture({
      onUpdate: (updates) => {
        applyParamChangesRef.current(
          updates.map((u) => ({ key: u.paramKey, value: u.value })),
        );
      },
      beginGesture: () => beginEffectDrag(),
      endGesture: (label) => endEffectDrag(label),
    });
  }
  const gesture = gestureRef.current;

  useEffect(() => {
    const owned = gestureRef.current;
    return () => {
      owned?.dispose("interrupted effect parameter gesture");
    };
  }, []);

  const handleChange = useCallback(
    (key: string, value: number) => {
      gesture.change({
        clipId: clipId ?? "",
        effectId,
        paramKey: key,
        value,
      });
    },
    [clipId, effectId, gesture]
  );

  const handleCommit = useCallback(
    (label: string) => {
      gesture.commit(label);
    },
    [gesture]
  );

  return { gesture, handleChange, handleCommit };
}

export const EffectControlsPanel: React.FC = EffectControlsInner;
export default EffectControlsPanel;
