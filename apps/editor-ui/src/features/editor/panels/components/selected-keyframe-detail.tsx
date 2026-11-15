"use client";

/**
 * SelectedKeyframeDetail
 * ──────────────────────
 * The animation-editing nucleus of the Keyframes panel: exact timestamp/frame,
 * exact value, unit and interpolation for the selected keyframe (or the
 * keyframe nearest the playhead). All reads and writes go through the shared
 * keyframe store and engine commands — the Inspector and this panel can never
 * disagree, because there is only one animation state.
 *
 * Interaction rules (spec):
 *   - Editing while the playhead sits ON a keyframe updates that keyframe.
 *   - Auto Keyframe ON (default): editing between keyframes of an animated
 *     property creates/updates a keyframe at the current playhead.
 *   - Auto Keyframe OFF: no silent curve modification while the playhead is
 *     between keyframes — the controls go read-only instead.
 *   - All writes are wrapped in a single begin/endKeyframeEdit pair = one
 *     undo entry per interaction.
 */

import React, { useCallback, useState } from "react";
import { NumericField } from "@/components/ui/numeric-field";
import { cn } from "@/lib/utils";
import { Diamond, RotateCcw, Zap } from "lucide-react";
import { StudioSlider, StudioNumericInput } from "@/components/ui/studio";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectPlayheadTime, selectFps } from "../../engine/selectors";
import {
  useKeyframeStore,
  getKeyframesVersion,
  beginKeyframeEdit,
  endKeyframeEdit,
  getDefaultValue,
  PROPERTY_RANGES,
  type PropertyId,
} from "../../store/use-keyframe-store";
import { useKeyframeSelection } from "../../store/use-keyframe-selection";
import { resolvePropertyDefinition } from "../../engine/property-registry";
import { formatTimecode } from "../../utils/time";
import { MOTION_PROPERTIES } from "../keyframe-panel";

const AUTO_KEYFRAME_STORAGE = "octavius.autoKeyframe";

const INTERPOLS: { id: string; label: string }[] = [
  { id: "linear", label: "Linear" },
  { id: "bezier", label: "Bezier" },
  { id: "hold", label: "Hold" },
  { id: "ease-in", label: "Ease In" },
  { id: "ease-out", label: "Ease Out" },
  { id: "ease-in-out", label: "Ease In/Out" },
];
const INTERP_LABELS: Record<string, string> = {
  ...Object.fromEntries(INTERPOLS.map((i) => [i.id, i.label])),
  preset: "Preset (Easing)",
};

interface DetailMeta {
  label: string;
  min: number;
  max: number;
  step: number;
  unit: string;
  defaultValue: number;
}

function metaFor(path: string): DetailMeta {
  const motion = MOTION_PROPERTIES.find((m) => m.key === path);
  if (motion) {
    return {
      label: motion.label,
      min: motion.min,
      max: motion.max,
      step: motion.step,
      unit: motion.unit,
      defaultValue: getDefaultValue(path as PropertyId),
    };
  }
  const def = resolvePropertyDefinition(path);
  const [min, max] = PROPERTY_RANGES[path] ?? [def.min ?? 0, def.max ?? 100];
  return {
    label: def.label,
    min,
    max,
    step: def.step ?? 1,
    unit: def.unit ?? "",
    defaultValue: Number(def.defaultValue) || 0,
  };
}

export const SelectedKeyframeDetail: React.FC<{ clipId: string; clipFromMs: number }> = ({ clipId, clipFromMs }) => {
  const fps = useEngineSelector(selectFps) || 30;
  const playheadTime = useEngineSelector(selectPlayheadTime, { skipPlayhead: false });
  const localPlayhead = Math.max(0, playheadTime - clipFromMs);
  const keyframeEps = Math.max(8, 1000 / Math.max(1, fps) / 2);

  const keyframeStore = useKeyframeStore();
  const { getTrack, getValue, addKeyframe, updateKeyframeValue, updateInterpolation } = keyframeStore;
  const keyframesVersion = getKeyframesVersion();
  const { selected, selectedProperty } = useKeyframeSelection();

  const [autoKeyframe, setAutoKeyframe] = useState<boolean>(() => {
    try {
      return typeof localStorage === "undefined" ? true : localStorage.getItem(AUTO_KEYFRAME_STORAGE) !== "0";
    } catch {
      return true;
    }
  });
  const toggleAutoKeyframe = () =>
    setAutoKeyframe((v) => {
      try {
        localStorage.setItem(AUTO_KEYFRAME_STORAGE, v ? "0" : "1");
      } catch {
        /* storage unavailable */
      }
      return !v;
    });

  // ── Resolve which property + keyframe this section is talking about ──
  const selectedRef = selected.find((r) => r.clipId === clipId) ?? null;
  const propPath = selectedRef?.property ?? selectedProperty ?? null;
  const track = propPath ? getTrack(clipId, propPath) : undefined;
  const selectedKf = selectedRef ? track?.keyframes.find((k) => k.id === selectedRef.keyframeId) ?? null : null;
  // Fallback target: the keyframe sitting under the playhead (within half a frame).
  const keyAtPlayhead = track?.keyframes.find((k) => Math.abs(k.time - localPlayhead) <= keyframeEps) ?? null;
  const target = selectedKf ?? keyAtPlayhead;
  const animated = !!track && track.keyframes.length > 0;
  const readonly = !target && !(autoKeyframe && animated);
  const meta = propPath ? metaFor(propPath) : null;
  const value = propPath ? (target ? Number(target.value) : Number(getValue(clipId, propPath, Math.round(localPlayhead))) || 0) : 0;


  const commitValue = useCallback(
    (v: number) => {
      if (!propPath || !meta) return;
      const clamped = Math.min(meta.max, Math.max(meta.min, v));
      const local = Math.max(0, Math.round(localPlayhead));
      if (target) {
        beginKeyframeEdit();
        try {
          updateKeyframeValue(clipId, propPath as PropertyId, target.id, clamped);
        } finally {
          endKeyframeEdit("edit keyframe value");
        }
      } else if (autoKeyframe && animated) {
        beginKeyframeEdit();
        try {
          addKeyframe(clipId, propPath as PropertyId, local, clamped);
        } finally {
          endKeyframeEdit("add keyframe");
        }
      }
    },
    [meta, localPlayhead, target, updateKeyframeValue, addKeyframe, clipId, propPath, autoKeyframe, animated],
  );

  const commitInterpolation = useCallback(
    (interp: string) => {
      if (!target || !propPath) return;
      beginKeyframeEdit();
      try {
        updateInterpolation(clipId, propPath as PropertyId, target.id, interp as never);
      } finally {
        endKeyframeEdit("edit keyframe interpolation");
      }
    },
    [target, propPath, clipId, updateInterpolation],
  );

  // Reset writes the registry default through the same edit path.
  const reset = useCallback(() => {
    if (!propPath || !meta || readonly) return;
    commitValue(meta.defaultValue);
  }, [propPath, meta, readonly, commitValue]);

  const frame = target ? Math.round(target.time / (1000 / Math.max(1, fps))) : Math.round(localPlayhead / (1000 / Math.max(1, fps)));
  const timeMs = clipFromMs + (target ? target.time : localPlayhead);

  return (
    <div className="flex-none border-t border-white/[0.06] bg-[#16161B] panel-expand-group" style={{ ["--peg-delay" as string]: "48ms" }}>
      {/* Row 1 — section header + Auto Keyframe toggle */}
      <div className="flex h-7 items-center gap-1.5 border-b border-white/[0.04] px-3">
        <Diamond className="h-3 w-3 shrink-0 text-primary" fill="currentColor" strokeWidth={1.6} />
        <span className="text-[9px] font-medium uppercase tracking-[0.08em] text-white/40">Selected keyframe</span>
        <div className="flex-1" />
        <button
          type="button"
          onClick={toggleAutoKeyframe}
          aria-pressed={autoKeyframe}
          title={autoKeyframe ? "Auto Keyframe on — edits create keyframes while animated" : "Auto Keyframe off — edits only modify keyframes under the playhead"}
          className={cn(
            "flex h-5 items-center gap-1 rounded px-1.5 text-[8px] font-semibold uppercase tracking-[0.08em] transition-colors",
            autoKeyframe ? "bg-primary/15 text-primary" : "text-muted-foreground/50 hover:text-foreground",
          )}
        >
          <Zap className="h-3 w-3" strokeWidth={2} fill={autoKeyframe ? "currentColor" : "none"} />
          Auto
        </button>
      </div>

      {!propPath || !meta ? (
        <div className="flex h-[86px] flex-col items-center justify-center gap-1 px-4 text-center">
          <Diamond className="h-4 w-4 text-white/12" strokeWidth={1.5} />
          <p className="text-[10px] leading-snug text-muted-foreground/60">Select a property track, then a keyframe, to edit it here.</p>
        </div>
      ) : (
        <div className="px-3 pb-2.5 pt-2" data-keyframes-version={keyframesVersion}>
          {/* Row 2 — property + timestamp */}
          <div className="flex min-w-0 items-baseline justify-between gap-2">
            <span className="min-w-0 truncate text-[11px] font-medium text-white/85" title={meta.label}>
              {meta.label}
            </span>
            <span className="shrink-0 whitespace-nowrap font-mono text-[9px] tabular-nums text-muted-foreground/70">
              {formatTimecode(timeMs, fps)} · f{frame}
            </span>
          </div>

          {/* Row 3 — value + unit + reset + interpolation */}
          <div className="mt-1.5 flex min-w-0 items-center gap-1.5">
            <StudioNumericInput
              className="min-w-[64px] flex-1"
              value={Number.isFinite(value) ? value : 0}
              min={meta.min}
              max={meta.max}
              step={meta.step}
              unit={meta.unit}
              ariaLabel="Keyframe value"
              disabled={readonly}
              onChange={(v) => commitValue(v)}
            />
            <button
              type="button"
              onClick={reset}
              disabled={readonly}
              title="Reset to default"
              aria-label="Reset to default"
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded text-muted-foreground/60 transition-colors hover:bg-white/[0.05] hover:text-foreground disabled:pointer-events-none disabled:opacity-25"
            >
              <RotateCcw className="h-3 w-3" strokeWidth={1.8} />
            </button>
            <select
              aria-label="Interpolation"
              disabled={!target}
              value={target?.interpolation ?? "linear"}
              onChange={(e) => commitInterpolation(e.target.value)}
              className="h-7 w-[92px] shrink-0 cursor-pointer appearance-none rounded border border-[#34343E] bg-[#202027] px-1.5 text-[10px] text-white/70 outline-none transition-colors focus:border-[rgba(167,139,250,0.6)] disabled:cursor-not-allowed disabled:opacity-40"
              title={target ? "Keyframe interpolation" : "Move the playhead onto a keyframe to edit interpolation"}
            >
              {!INTERPOLS.some((i) => i.id === (target?.interpolation ?? "")) && target && (
                <option value={target.interpolation}>{INTERP_LABELS[target.interpolation] ?? target.interpolation}</option>
              )}
              {INTERPOLS.map((i) => (
                <option key={i.id} value={i.id}>
                  {i.label}
                </option>
              ))}
            </select>
          </div>

          {/* Row 4 — compact slider */}
          <div className="mt-1.5 flex items-center gap-1.5">
            <StudioSlider
              aria-label="Keyframe value"
              disabled={readonly}
              min={meta.min}
              max={meta.max}
              step={meta.step}
              value={[Math.min(meta.max, Math.max(meta.min, Number.isFinite(value) ? value : 0))]}
              onValueChange={([v]) => commitValue(v)}
              className="flex-1"
            />
          </div>

          {/* State hint — only when the controls can't write */}
          {readonly && (
            <p className="mt-1 text-[8px] leading-snug text-muted-foreground/55">
              {animated
                ? "Auto Keyframe off — move the playhead onto a keyframe, or enable Auto."
                : "Not animated yet — toggle the stopwatch in the Inspector or press +."}
            </p>
          )}
        </div>
      )}
    </div>
  );
};

export default SelectedKeyframeDetail;
