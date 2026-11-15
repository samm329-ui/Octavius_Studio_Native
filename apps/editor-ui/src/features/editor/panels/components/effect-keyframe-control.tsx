"use client";

/**
 * Generic effect-parameter keyframing (spec Phase 10 + UX bug fixes).
 *
 * Semantics (Premiere-style, per user spec):
 *  - Stopwatch diamond FILLED  ⇔ a keyframe exists AT the current playhead.
 *  - Single click  → ADD a keyframe at the playhead (current value).
 *  - Double click  → REMOVE the keyframe at the playhead.
 *  - Sliders/inputs DISPLAY the evaluated value at the playhead while the
 *    param is animated, and stay in sync across every panel because the hook
 *    subscribes to the playhead (re-renders on scrub).
 *
 * There is NO per-effect keyframe logic: property identity is
 * `effect.{effectInstanceId}.{paramPath}`, timestamps are canonical
 * clip-local milliseconds, value domains come from the property registry.
 */

import React, { useCallback, useRef, useEffect } from "react";
import { Diamond } from "lucide-react";
import { cn } from "@/lib/utils";
import {
  useKeyframeStore,
  makeEffectPropertyId,
  beginKeyframeEdit,
  endKeyframeEdit,
} from "../../store/use-keyframe-store";
import type { KeyValue } from "../../engine/keyframe-engine";
import type { AppliedEffect, EffectControl } from "../../data/video-effects";
import { getClipLocalTimeMs } from "../../engine/clip-time";
import { requestKeyframePanelFocus } from "../../store/use-keyframe-selection";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectFps } from "../../engine/selectors";
import { engineStore } from "../../engine/engine-core";
import { isAudioEffectKind } from "../../data/audio-effects";

export function isControlAnimatable(control: EffectControl): boolean {
  return control.animatable !== false;
}

/**
 * Audio effects applied to a video clip whose window is shadowed by a
 * standalone audio clip (video+audio split) would store keyframes under
 * the video clip id, but the native audio session and export renderer only
 * look under the audio clip id → silent keyframes while the panel animates.
 * Resolve to the sibling audio clip id so writes and reads share one id.
 */
function resolveAudioEffectClipId(
  clipId: string | null | undefined,
  effectKind: string | undefined
): string | null | undefined {
  if (!clipId || !effectKind) return clipId;
  if (!isAudioEffectKind(effectKind)) return clipId;
  try {
    const state = engineStore.getState() as {
      clips?: Record<string, { id: string; type: string; display?: { from: number; to: number }; details?: { src?: string } }>;
    };
    const clip = state.clips?.[clipId];
    if (!clip || clip.type !== "video" || !clip.details?.src) return clipId;
    for (const other of Object.values(state.clips ?? {})) {
      if (!other || other.id === clipId) continue;
      if (other.type !== "audio") continue;
      if (other.details?.src !== clip.details.src) continue;
      // Prefer exact window match (the split case), otherwise any same-src audio
      if (other.display?.from === clip.display?.from && other.display?.to === clip.display?.to) {
        return other.id;
      }
    }
    // Fallback: any audio sibling with same src
    for (const other of Object.values(state.clips ?? {})) {
      if (!other || other.id === clipId) continue;
      if (other.type === "audio" && other.details?.src === clip.details?.src) return other.id;
    }
  } catch { /* ignore */ }
  return clipId;
}

/** Tolerance for "keyframe at playhead" — half a frame. */
function kfEpsilon(fps: number): number {
  return Math.max(8, 1000 / Math.max(1, fps) / 2);
}

interface EffectParamKeyframeApi {
  propertyId(paramKey: string): string;
  /** Canonical clip-local playhead time (updates on every scrub). */
  localTimeMs(): number;
  /** True when ANY keyframes exist for the param (animation enabled). */
  isAnimated(paramKey: string): boolean;
  /** The keyframe AT the playhead, if any (± half frame). */
  keyframeAtPlayhead(paramKey: string): { id: string; value: KeyValue } | null;
  /** Evaluated value at the playhead — for slider/input DISPLAY. */
  displayValue(paramKey: string, staticFallback: number | string | boolean): number | string | boolean;
  /**
   * Stopwatch CLICK behavior: add a keyframe at the playhead with the given
   * value (replaces one already exactly there — deterministic rule).
   */
  addAtPlayhead(paramKey: string, value: number | string | boolean): void;
  /** Stopwatch DOUBLE-CLICK behavior: remove the keyframe at the playhead. */
  removeAtPlayhead(paramKey: string): void;
  /**
   * LEGACY toggle (enable/disable whole animation). Still used for
   * "remove animation" affordances; enables animation + focuses panel when
   * turning on.
   */
  toggleAnimation(paramKey: string, currentValue: number | string | boolean): void;
  /** Remove ALL keyframes for the param. */
  removeAllKeyframes(paramKey: string): void;
  /** Auto-keyframe policy: when animated, write/update a KF at the playhead. */
  autoKeyframeIfAnimated(paramKey: string, value: number | string | boolean): void;
}

export function useEffectParamKeyframes(
  clipId: string | null | undefined,
  effect: AppliedEffect
): EffectParamKeyframeApi {
  const fps = useEngineSelector(selectFps);
  // Subscribe to the playhead so EVERY panel using this hook re-renders on
  // scrub — this is what keeps sliders synchronized across panels.
  useEngineSelector((s) => s.ui?.playheadTime ?? 0);
  const clipFrom = useEngineSelector(
    (s) => (s.clips?.[clipId ?? ""]?.display?.from ?? 0) as number
  );

  const {
    hasKeyframes,
    addKeyframe,
    removeKeyframe,
    getTrack,
    getValue,
  } = useKeyframeStore();

  // For audio effects on a video clip that is shadowed by an audio sibling,
  // all keyframe I/O shares the sibling audio id so preview == export.
  const effectiveClipId = React.useMemo(
    () => resolveAudioEffectClipId(clipId, (effect as unknown as { kind?: string })?.kind) ?? clipId,
    [clipId, (effect as unknown as { kind?: string })?.kind]
  );

  const propertyId = useCallback(
    (paramKey: string) => makeEffectPropertyId(effect.id, paramKey),
    [effect.id]
  );

  const localTimeMs = useCallback(
    () => (effectiveClipId ? getClipLocalTimeMs(effectiveClipId) : 0),
    [effectiveClipId]
  );

  const isAnimated = useCallback(
    (paramKey: string) => (effectiveClipId ? hasKeyframes(effectiveClipId, propertyId(paramKey)) : false),
    [effectiveClipId, hasKeyframes, propertyId]
  );

  const keyframeAtPlayhead = useCallback(
    (paramKey: string) => {
      if (!effectiveClipId) return null;
      const track = getTrack(effectiveClipId, propertyId(paramKey));
      if (!track || track.keyframes.length === 0) return null;
      const local = getClipLocalTimeMs(effectiveClipId);
      const eps = kfEpsilon(fps);
      const hit = track.keyframes.find((k) => Math.abs(k.time - local) <= eps);
      return hit ? { id: hit.id, value: hit.value } : null;
    },
    [effectiveClipId, fps, getTrack, propertyId]
  );

  const displayValue = useCallback(
    (paramKey: string, staticFallback: number | string | boolean) => {
      if (!effectiveClipId || !hasKeyframes(effectiveClipId, propertyId(paramKey))) return staticFallback;
      return getValue(effectiveClipId, propertyId(paramKey), getClipLocalTimeMs(effectiveClipId));
    },
    [effectiveClipId, getValue, hasKeyframes, propertyId]
  );

  const addAtPlayhead = useCallback(
    (paramKey: string, value: number | string | boolean) => {
      if (!effectiveClipId) return;
      addKeyframe(effectiveClipId, propertyId(paramKey), getClipLocalTimeMs(effectiveClipId), value);
    },
    [effectiveClipId, addKeyframe, propertyId]
  );

  const removeAtPlayhead = useCallback(
    (paramKey: string) => {
      if (!effectiveClipId) return;
      beginKeyframeEdit();
      try {
        const pid = propertyId(paramKey);
        const track = getTrack(effectiveClipId, pid);
        if (!track) return;
        const local = getClipLocalTimeMs(effectiveClipId);
        const eps = kfEpsilon(fps);
        const hit = track.keyframes.find((k) => Math.abs(k.time - local) <= eps);
        if (hit) removeKeyframe(effectiveClipId, pid, hit.id);
      } finally {
        endKeyframeEdit(`remove keyframe ${effect.id}.${paramKey}`);
      }
    },
    [effectiveClipId, effect.id, fps, getTrack, propertyId, removeKeyframe]
  );

  const toggleAnimation = useCallback(
    (paramKey: string, currentValue: number | string | boolean) => {
      if (!effectiveClipId) return;
      const pid = propertyId(paramKey);
      const wasAnimated = hasKeyframes(effectiveClipId, pid);
      beginKeyframeEdit();
      try {
        if (wasAnimated) {
          const track = getTrack(effectiveClipId, pid);
          for (const k of track?.keyframes ?? []) removeKeyframe(effectiveClipId, pid, k.id);
        } else {
          addKeyframe(effectiveClipId, pid, getClipLocalTimeMs(effectiveClipId), currentValue);
          requestKeyframePanelFocus(effectiveClipId, pid);
        }
      } finally {
        endKeyframeEdit(`toggle ${effect.id}.${paramKey} animation`);
      }
    },
    [effectiveClipId, effect.id, hasKeyframes, getTrack, removeKeyframe, addKeyframe, propertyId]
  );

  const removeAllKeyframes = useCallback(
    (paramKey: string) => {
      if (!effectiveClipId) return;
      beginKeyframeEdit();
      try {
        const pid = propertyId(paramKey);
        const track = getTrack(effectiveClipId, pid);
        for (const k of track?.keyframes ?? []) removeKeyframe(effectiveClipId, pid, k.id);
      } finally {
        endKeyframeEdit(`clear keyframes ${effect.id}.${paramKey}`);
      }
    },
    [effectiveClipId, propertyId, removeKeyframe]
  );

  const autoKeyframeIfAnimated = useCallback(
    (paramKey: string, value: number | string | boolean) => {
      if (!effectiveClipId || !isAnimated(paramKey)) return;
      addKeyframe(effectiveClipId, propertyId(paramKey), getClipLocalTimeMs(effectiveClipId), value);
    },
    [effectiveClipId, isAnimated, addKeyframe, propertyId]
  );

  return {
    propertyId,
    localTimeMs,
    isAnimated,
    keyframeAtPlayhead,
    displayValue,
    addAtPlayhead,
    removeAtPlayhead,
    toggleAnimation,
    removeAllKeyframes,
    autoKeyframeIfAnimated,
  };
}

/**
 * Premiere-style stopwatch diamond.
 *  - filled  ⇔ keyframe at playhead
 *  - click   → TOGGLE: add a keyframe at playhead, or remove the one there
 *              (debounced so the second click of a double-click can't re-add)
 *  - dblclick→ remove the keyframe at the playhead
 *
 *  All events stopPropagation: double-clicking the stopwatch must never
 *  bubble to ancestor containers (e.g. ResizablePanelWrapper's
 *  double-click-to-fullscreen) — panel expansion is NEVER wanted from
 *  keyframe interactions.
 */
export const ParamStopwatch: React.FC<{
  /** Keyframe exists at the current playhead. */
  atPlayhead: boolean;
  /** Animation enabled (any keyframes) — subtle visual difference. */
  animated?: boolean;
  disabled?: boolean;
  onAdd: () => void;
  onRemove: () => void;
}> = ({ atPlayhead, animated, disabled, onAdd, onRemove }) => {
  const timer = React.useRef<ReturnType<typeof setTimeout> | null>(null);

  const handleClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (timer.current) {
      clearTimeout(timer.current);
      timer.current = null;
      return; // second click of a double-click — let onDoubleClick handle it
    }
    timer.current = setTimeout(() => {
      timer.current = null;
      // Toggle: keyframe at playhead → remove it; otherwise add one.
      if (atPlayhead) onRemove();
      else onAdd();
    }, 220);
  };

  const handleDoubleClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (timer.current) {
      clearTimeout(timer.current);
      timer.current = null;
    }
    if (atPlayhead) onRemove();
  };

  React.useEffect(() => () => { if (timer.current) clearTimeout(timer.current); }, []);

  return (
    <button
      onClick={handleClick}
      onDoubleClick={handleDoubleClick}
      disabled={disabled}
      className={cn(
        "w-[18px] h-[18px] flex-none flex items-center justify-center rounded-[4px] transition-colors shrink-0",
        atPlayhead
          ? "text-[#A78BFA] hover:text-[#C4B2FF] bg-[#A78BFA]/10 hover:bg-[#A78BFA]/15"
          : animated
            ? "text-[#A78BFA]/60 hover:text-[#A78BFA] hover:bg-white/[0.04]"
            : "text-white/25 hover:text-white/45 hover:bg-white/[0.04]",
        disabled && "opacity-40 pointer-events-none"
      )}
      title={
        atPlayhead
          ? "Keyframe at playhead — click to remove"
          : animated
            ? "Animated — click to add keyframe at playhead"
            : "Enable keyframing — click to add first keyframe"
      }
    >
      <Diamond
        className="w-[9px] h-[9px]"
        fill={atPlayhead ? "currentColor" : "none"}
        strokeWidth={atPlayhead ? 1.6 : animated ? 1.8 : 1.6}
      />
    </button>
  );
};
