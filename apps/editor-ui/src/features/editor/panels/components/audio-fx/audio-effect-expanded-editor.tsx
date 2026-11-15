/**
 * audio-effect-expanded-editor.tsx — AudioEffectModule + AudioEffectExpandedEditor.
 *
 * The detailed editor for ONE selected audio effect. Consumes the existing
 * registry metadata (def.controls) and the existing keyframe API — no
 * duplicate parameter store, no duplicate DSP, no parallel automation path.
 *
 * Layout: graph (when the kind has one) → primary rotary groups → Advanced
 * disclosure → spectrum/time readout footer for params that require it.
 */

import React, { useMemo } from "react";
import {
  ProfessionalRotaryControl,
  type RotarySize,
} from "./rotary-control";
import { scalingForControl, isBipolarControl } from "./rotary-scaling";
import { RotaryParameterGroup } from "./rotary-parameter-group";
import { AudioParameterMeter } from "./audio-parameter-meter";
import { AudioParameterGraph } from "./audio-parameter-graph";
import { useEffectParamKeyframes } from "../effect-keyframe-control";
import type { AppliedEffect } from "../../../data/video-effects";
import type { AudioEffectDef, AudioEffectControl } from "../../../data/audio-effects";

export interface AudioEffectModuleProps {
  effect: AppliedEffect;
  def: AudioEffectDef;
  clipId: string;
  size?: RotarySize;
  /** Bypassed (card disabled). */
  disabled?: boolean;
  onParamChange: (key: string, value: number | string | boolean) => void;
  onGestureBegin?: () => void;
  onGestureEnd?: () => void;
  onReset?: (key: string) => void;
  /** Which control keys to show, in order. Defaults to all range controls. */
  controlKeys?: string[];
  showGraph?: boolean;
}

export function AudioEffectModule({
  effect,
  def,
  clipId,
  size = "regular",
  disabled,
  onParamChange,
  onGestureBegin,
  onGestureEnd,
  onReset,
  controlKeys,
  showGraph = true,
}: AudioEffectModuleProps) {
  const kf = useEffectParamKeyframes(clipId, effect);
  const params = (effect.params ?? {}) as Record<string, number | string | boolean>;

  const rangeControls = useMemo(
    () =>
      def.controls.filter(
        (c) =>
          c.type === "range" &&
          (!controlKeys || controlKeys.includes(c.key)),
      ),
    [def.controls, controlKeys],
  );

  const primaryGroups = useMemo(() => {
    const groups = new Map<string, AudioEffectControl[]>();
    for (const ctrl of rangeControls) {
      const group = ctrl.advanced ? "Advanced" : "Parameters";
      const list = groups.get(group) ?? [];
      list.push(ctrl);
      groups.set(group, list);
    }
    return groups;
  }, [rangeControls]);

  return (
    <div className="flex flex-col gap-2">
      {showGraph && (
        <AudioParameterGraph clipId={clipId} effectId={effect.id} kind={def.kind} params={params} />
      )}
      {[...primaryGroups.entries()].map(([group, controls]) => (
        <RotaryParameterGroup key={group} title={group}>
          {controls.map((ctrl) => {
            const staticValue = Number(params[ctrl.key] ?? ctrl.default ?? 0);
            const displayValue = Number(kf.displayValue(ctrl.key, staticValue) as number);
            const animated = kf.isAnimated(ctrl.key);
            const min = ctrl.min ?? 0;
            const max = ctrl.max ?? 100;
            return (
              <ProfessionalRotaryControl
                key={ctrl.key}
                label={ctrl.label}
                value={Number.isFinite(displayValue) ? displayValue : staticValue}
                defaultValue={Number(ctrl.default ?? 0)}
                min={min}
                max={max}
                step={ctrl.step ?? (max - min) / 100}
                unit={ctrl.unit}
                scaling={scalingForControl(ctrl)}
                bipolar={isBipolarControl(ctrl)}
                size={size}
                disabled={disabled}
                animated={animated}
                onChange={(v) => onParamChange(ctrl.key, v)}
                onGestureBegin={onGestureBegin}
                onGestureEnd={onGestureEnd}
                onReset={() => onReset?.(ctrl.key)}
              />
            );
          })}
          {group === "Parameters" && controls.length > 0 && (
            <div className="flex flex-col justify-end pb-0.5">
              <AudioParameterMeter
                value={Number(kf.displayValue(controls[0].key, Number(params[controls[0].key] ?? 0)) as number) || 0}
                min={controls[0].min ?? 0}
                max={controls[0].max ?? 100}
                label={`${controls[0].label} level`}
                unit={controls[0].unit}
              />
            </div>
          )}
        </RotaryParameterGroup>
      ))}
    </div>
  );
}

export interface AudioEffectExpandedEditorProps extends AudioEffectModuleProps {
  title?: string;
}

/** Full-width detailed editor (used in the inspector Effect tab). */
export function AudioEffectExpandedEditor(props: AudioEffectExpandedEditorProps) {
  return (
    <div className="flex flex-col gap-2 p-1">
      <AudioEffectModule {...props} size="expanded" />
    </div>
  );
}
