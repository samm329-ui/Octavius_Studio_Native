import React from "react";
import { EffectSection } from "../../components/effect-section";
import { PropertyRow } from "../../effect-controls-panel";
import MaskEditor from "../../../control-item/common/mask-editor";
import { engineStore } from "../../../engine/engine-core";
import { planClipSpeedEdit } from "../../../engine/clip-speed-edit";
import { dispatchEditorCommands } from "../../../bridge/dispatch-facade";
import type { Clip, ClipMasks } from "../../../engine/engine-core";

import {
  DEFAULT_TIME_INTERPOLATION,
  TIME_INTERPOLATION_OPTIONS,
  isKnownTimeInterpolation,
} from "./time-interpolation";

interface OpacityTimeSectionProps {
  activeClip: Clip;
  clipId: string;
  clipLocalTime: number;
  details: Record<string, any>;
  canvasSize: { width: number; height: number };
  selectedClipIds: string[];
  dispatchEdit: (property: string, value: any) => void;
  dispatchEditRaf: (property: string, value: any) => void;
  dispatchTransformRaf: (transformUpdate: Record<string, any>) => void;
  enterDrawingMode: () => void;
  engineDispatch: (action: any) => void;
}

export const OpacitySection: React.FC<OpacityTimeSectionProps> = ({
  activeClip,
  clipId,
  clipLocalTime,
  details,
  canvasSize,
  selectedClipIds,
  dispatchEdit,
  dispatchEditRaf,
  dispatchTransformRaf,
  enterDrawingMode,
}) => (
  <EffectSection title="Opacity" defaultOpen>
    <PropertyRow
      clipId={clipId}
      property="opacity"
      label="Opacity"
      value={
        activeClip.transform?.opacity !== undefined
          ? Math.min(100, Math.max(0, activeClip.transform.opacity * 100))
          : details.opacity !== undefined
          ? Math.min(100, Math.max(0, Number(details.opacity) * 100))
          : 100
      }
      min={0}
      max={100}
      step={1}
      unit="%"
      currentTimeMs={clipLocalTime}
      onChange={(v) => {
        const normalized = Math.min(1, Math.max(0, v / 100));
        dispatchTransformRaf({ opacity: normalized });
        dispatchEditRaf("opacity", normalized);
      }}
    />

    {(activeClip.type === "video" || activeClip.type === "image" || activeClip.type === "colormatte") && (
      <div className="mt-2 pt-2 border-t border-border/30">
        <MaskEditor
          masks={(details.masks as ClipMasks) || null}
          blendMode={(details.blendMode as string) || "normal"}
          canvasWidth={canvasSize.width}
          canvasHeight={canvasSize.height}
          clipId={clipId}
          onMaskChange={(newMasks) => {
            dispatchEdit("masks", newMasks);
          }}
          onBlendModeChange={(mode) => {
            dispatchEdit("blendMode", mode);
          }}
          onEnterDrawingMode={enterDrawingMode}
        />
      </div>
    )}

    {(activeClip.type === "video" || activeClip.type === "image" || activeClip.type === "audio") && (
      <EffectSection title="Time Remapping" defaultOpen={false}>
        <PropertyRow
          clipId={clipId}
          property="timeRemap"
          label="Speed"
          value={details.timeRemap ?? 100}
          min={0}
          max={1000}
          step={1}
          unit="%"
          currentTimeMs={clipLocalTime}
          onChange={(v) => {
            const commands = planClipSpeedEdit(engineStore.getState(), selectedClipIds, v);
            if (commands.length) void dispatchEditorCommands(commands);
          }}
        />
        <div className="mt-2 pt-2 border-t border-border/30">
          <span className="text-xs font-medium text-muted-foreground">Time Interpolation</span>
          <div className="flex flex-col">
            {TIME_INTERPOLATION_OPTIONS.map((option) => (
              <label key={option.value} className="flex items-center justify-between px-2 py-1 text-xs">
                <span>{option.label}</span>
                <input
                  type="radio"
                  name={`time-interpolation-${clipId}`}
                  checked={isKnownTimeInterpolation(details.timeInterpolation)
                    ? details.timeInterpolation === option.value
                    : DEFAULT_TIME_INTERPOLATION === option.value}
                  onChange={() => dispatchEdit("timeInterpolation", option.value)}
                />
              </label>
            ))}
          </div>
        </div>
        <PropertyRow
          clipId={clipId}
          property="frameBlend"
          label="Frame Blend"
          value={details.frameBlend ?? 0}
          min={0}
          max={100}
          step={1}
          unit="%"
          currentTimeMs={clipLocalTime}
          onChange={(v) => dispatchEdit("frameBlend", Math.max(0, Math.min(100, v)))}
        />
        <label className="flex items-center justify-between px-2 py-1 text-xs">
          <span>Reverse Playback</span>
          <input
            type="checkbox"
            checked={(details.reverse as boolean) || false}
            onChange={(e) => dispatchEdit("reverse", e.target.checked)}
          />
        </label>
      </EffectSection>
    )}
  </EffectSection>
);
