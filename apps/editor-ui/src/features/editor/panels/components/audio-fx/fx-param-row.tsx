/**
 * fx-param-row.tsx — the ONE place every audio parameter row renderer lives.
 * Extracted from AudioFxCard so both presentations (sliders / rotary) share
 * the keyframe + preset plumbing verbatim.
 *
 * Sliders presentation: FxParamRow + Radix slider (existing behavior).
 * Rotary presentation: ProfessionalRotaryControl wrapped in a compact cell
 * with the stopwatch pinned top-left (Audio Workspace only).
 */

import React from "react";
import type { AudioEffectControl } from "../../../data/audio-effects";
import {
  ParamStopwatch,
  isControlAnimatable,
  useEffectParamKeyframes,
} from "../effect-keyframe-control";
import {
  FxParamRow,
  FxSliderValue,
  FxToggle,
} from "./primitives";
import { FX } from "./tokens";
import {
  ProfessionalRotaryControl,
  type RotarySize,
} from "./rotary-control";
import { scalingForControl, isBipolarControl } from "./rotary-scaling";

export type FxCardPresentation = "sliders" | "rotary";

interface FxParamRowRendererProps {
  ctrl: AudioEffectControl;
  params: Record<string, unknown>;
  disabled: boolean;
  presentation: FxCardPresentation;
  rotarySize?: RotarySize;
  kf: ReturnType<typeof useEffectParamKeyframes>;
  /** Hide the stopwatch entirely — for scopes whose automation lanes the
   *  engine does not honor (currently: clip FX and track FX animate; range
   *  FX does not, so range cards must not show a fake record button). */
  automation?: boolean;
  onParamChange: (key: string, value: number | string | boolean) => void;
  onGestureBegin?: () => void;
  onGestureEnd?: () => void;
}

export const FxParamRowRenderer: React.FC<FxParamRowRendererProps> = ({
  ctrl,
  params,
  disabled,
  presentation,
  rotarySize = "compact",
  kf,
  automation = true,
  onParamChange,
  onGestureBegin,
  onGestureEnd,
}) => {
  const value = params[ctrl.key] ?? ctrl.default;
  const animatable = automation && ctrl.type === "range" && isControlAnimatable(ctrl);
  const animated = animatable ? kf.isAnimated(ctrl.key) : false;
  const shownValue = animated
    ? kf.displayValue(
        ctrl.key,
        typeof value === "number" || typeof value === "string" ? value : ctrl.default,
      )
    : value;

  const keyframe = animatable ? (
    <ParamStopwatch
      atPlayhead={!!kf.keyframeAtPlayhead(ctrl.key)}
      animated={animated}
      disabled={disabled}
      onAdd={() =>
        kf.addAtPlayhead(
          ctrl.key,
          typeof value === "number" || typeof value === "string"
            ? value
            : ctrl.default,
        )
      }
      onRemove={() => kf.removeAtPlayhead(ctrl.key)}
    />
  ) : null;

  if (ctrl.type === "range") {
    const numericValue =
      typeof shownValue === "number" ? shownValue : Number(shownValue) || 0;
    const min = ctrl.min ?? 0;
    const max = ctrl.max ?? 100;

    if (presentation === "rotary") {
      return (
        <div className="relative flex flex-col items-center w-[68px]" key={ctrl.key}>
          {keyframe && <div className="absolute left-0 top-0.5 z-10">{keyframe}</div>}
          <ProfessionalRotaryControl
            label={ctrl.label}
            value={numericValue}
            defaultValue={typeof ctrl.default === "number" ? ctrl.default : 0}
            min={min}
            max={max}
            step={ctrl.step ?? (max - min) / 100}
            unit={ctrl.unit}
            scaling={scalingForControl(ctrl)}
            bipolar={isBipolarControl(ctrl)}
            size={rotarySize}
            disabled={disabled}
            animated={animated}
            onChange={(v) => onParamChange(ctrl.key, v)}
            onGestureBegin={onGestureBegin}
            onGestureEnd={onGestureEnd}
            onReset={() =>
              onParamChange(ctrl.key, typeof ctrl.default === "number" ? ctrl.default : 0)
            }
          />
        </div>
      );
    }

    return (
      <FxParamRow
        key={ctrl.key}
        label={ctrl.label}
        keyframe={keyframe}
        disabled={disabled}
      >
        <FxSliderValue
          value={numericValue}
          min={min}
          max={max}
          step={ctrl.step ?? 1}
          unit={ctrl.unit}
          disabled={disabled}
          resetValue={
            typeof ctrl.default === "number" ? ctrl.default : undefined
          }
          onChange={(v) => onParamChange(ctrl.key, v)}
          onGestureBegin={onGestureBegin}
          onGestureEnd={onGestureEnd}
        />
      </FxParamRow>
    );
  }

  if (ctrl.type === "toggle") {
    return (
      <FxParamRow key={ctrl.key} label={ctrl.label} disabled={disabled}>
        <span className="flex-1" />
        <FxToggle
          checked={!!shownValue}
          disabled={disabled}
          title={ctrl.label}
          onChange={(v) => onParamChange(ctrl.key, v)}
        />
      </FxParamRow>
    );
  }

  if (ctrl.type === "select" && ctrl.options) {
    return (
      <FxParamRow key={ctrl.key} label={ctrl.label} disabled={disabled}>
        <select
          value={String(shownValue)}
          disabled={disabled}
          onChange={(e) => onParamChange(ctrl.key, e.target.value)}
          className="flex-1 min-w-0 text-[11px] rounded-[5px] px-1.5 outline-none cursor-pointer disabled:opacity-40"
          style={{
            height: 24,
            background: FX.surface.input,
            border: `1px solid ${FX.border.field}`,
            color: FX.text.value,
          }}
        >
          {ctrl.options.map((opt) => (
            <option key={opt.value} value={opt.value}>
              {opt.label}
            </option>
          ))}
        </select>
      </FxParamRow>
    );
  }

  return (
    <FxParamRow key={ctrl.key} label={ctrl.label} disabled>
      <span className="flex-1" style={{ color: FX.text.meta, fontSize: 11 }}>
        {String(shownValue)}
      </span>
    </FxParamRow>
  );
};
