import React, { useState, useCallback, useRef } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { cn } from "@/lib/utils";
import type { AppliedEffect } from "../../data/video-effects";
import { getEffectDef, isGpuCapable } from "../../data/video-effects";
import { getAudioEffectDef, type AudioEffectControl } from "../../data/audio-effects";
import { getAudioPresets } from "../../data/audio-presets";
import { bindingRequirementsMet } from "../../audio/automation/types";
import { setEffectParamValue } from "../../engine/property-registry";
import { isNativeShell } from "../../bridge/native-event-bridge";
import { pvLog } from "../../bridge/preview-diag";
import { tickEffectDrag } from "../../player/effect-drag";
import { syncAudioEffectParam } from "../../bridge/audio-param-sync";
import { dispatchEditorCommand } from "../../bridge/dispatch-facade";
import { useEngineDispatch, useEngineSelector } from "../../engine/engine-provider";
import { selectCanvasSize } from "../../engine/selectors";
import AudioFxCard from "../components/audio-fx/AudioFxCard";
import { AudioEffectGraph, hasAudioEffectGraph } from "../components/audio-effect-graph";
import EffectMaskEditor from "../components/effect-mask-editor";
import { EffectColorControl } from "../components/effect-color-control";
import { AdvancedSection } from "../components/effect-section";
import {
  useEffectParamKeyframes,
  ParamStopwatch,
  isControlAnimatable,
} from "../components/effect-keyframe-control";
import { StudioEffectCard, StudioIconButton } from "@/components/ui/studio";
import { renderCustomEffectPanel } from "./custom-effect-panels";
import {
  EffectParamRangeControl,
  useEffectParamCoalescedGesture,
} from "../effect-controls-panel";

export interface AppliedEffectRowProps {
  effect: AppliedEffect;
  clipId: string;
  onRemove: () => void;
  onCopy?: () => void;
  bypassAll?: boolean;
}

export const AppliedEffectRow: React.FC<AppliedEffectRowProps> = ({
  effect,
  clipId,
  onRemove,
  onCopy,
  bypassAll,
}) => {
  const engineDispatch = useEngineDispatch();
  const videoDef = getEffectDef(effect.kind);
  const audioDef = videoDef ? undefined : getAudioEffectDef(effect.kind);

  const effectDef: { name: string; controls: AudioEffectControl[] } | undefined =
    videoDef
      ? { name: videoDef.name, controls: videoDef.controls as AudioEffectControl[] }
      : audioDef
      ? { name: audioDef.name, controls: audioDef.controls }
      : undefined;

  const kf = useEffectParamKeyframes(clipId, effect);
  const canvasSize = useEngineSelector(selectCanvasSize);
  const isMuted = bypassAll || !!effect.params?.__muted;
  const [collapsed, setCollapsed] = useState(false);

  const applyParamChanges = useCallback(
    (entries: Array<{ key: string; value: unknown }>) => {
      if (entries.length === 0) return;
      let params: Record<string, unknown> = { __preset: "" };
      for (const entry of entries) {
        params = setEffectParamValue(params, entry.key, entry.value);
        if (isNativeShell()) {
          pvLog(
            `fx-param clip=${clipId} kind=${effect.kind} id=${effect.id} ${entry.key}=${
              typeof entry.value === "number" ? Math.round(entry.value * 1000) / 1000 : typeof entry.value
            }`
          );
        }
      }
      const keyframes = entries.flatMap(({ key, value }) =>
        kf.keyframeClipId && kf.isAnimated(key) &&
        (typeof value === "number" || typeof value === "string" || typeof value === "boolean")
          ? [{ clipId: kf.keyframeClipId, property: kf.propertyId(key), timeMs: kf.localTimeMs(), value }]
          : []);
      void dispatchEditorCommand({
        type: "UPDATE_EFFECT_AT",
        payload: { clipId, effectId: effect.id, params, keyframes },
      }).then((applied) => {
        if (applied !== true || !audioDef) return;
        for (const entry of entries) {
          if (typeof entry.value === "number") syncAudioEffectParam(clipId, effect.id, entry.key, entry.value);
        }
      });
      tickEffectDrag();
    },
    [clipId, effect, kf, audioDef]
  );

  const { gesture, handleChange: handleGestureChange, handleCommit: handleGestureCommit } =
    useEffectParamCoalescedGesture(clipId, effect.id, applyParamChanges);

  const handleParamChange = useCallback(
    (key: string, value: unknown) => {
      // Numbers ride the coalescer (≤1 dispatch per frame, one undo entry per
      // drag). Bools/strings/colors/selects are discrete actions — dispatch
      // directly.
      if (typeof value === "number") {
        handleGestureChange(key, value as number);
      } else {
        applyParamChanges([{ key, value }]);
      }
    },
    [applyParamChanges, handleGestureChange]
  );

  const handleToggleMute = useCallback(() => {
    handleParamChange("__muted", !isMuted);
  }, [handleParamChange, isMuted]);

  const handleApplyAudioPreset = useCallback(
    (presetId: string) => {
      const p = getAudioPresets(effect.kind).find((x) => x.id === presetId);
      if (!p) return;
      engineDispatch({
        type: "UPDATE_EFFECT",
        payload: { clipId, effectId: effect.id, params: { ...(effect.params ?? {}), ...p.params, __preset: p.id } },
      });
      if (audioDef) {
        for (const [key, val] of Object.entries(p.params)) {
          if (typeof val === "number") {
            syncAudioEffectParam(clipId, effect.id, key, val);
          }
        }
      }
    },
    [clipId, effect, engineDispatch, audioDef]
  );

  const handleClearAudioPreset = useCallback(() => {
    engineDispatch({
      type: "UPDATE_EFFECT",
      payload: { clipId, effectId: effect.id, params: { ...(effect.params ?? {}), __preset: "" } },
    });
  }, [clipId, effect, engineDispatch]);

  const handleReset = useCallback(() => {
    if (!effectDef) return;
    const defaultParams: Record<string, number | string | boolean> = {};
    for (const ctrl of effectDef.controls) {
      defaultParams[ctrl.key] = ctrl.default;
    }
    defaultParams.__preset = "";
    engineDispatch({
      type: "UPDATE_EFFECT",
      payload: { clipId, effectId: effect.id, params: defaultParams },
    });
    if (audioDef) {
      for (const [key, val] of Object.entries(defaultParams)) {
        if (typeof val === "number") {
          syncAudioEffectParam(clipId, effect.id, key, val);
        }
      }
    }
  }, [clipId, effect, effectDef, engineDispatch, audioDef]);

  if (!effectDef) return null;

  if (audioDef) {
    return (
      <AudioFxCard
        effect={effect}
        def={audioDef}
        clipId={clipId}
        isMuted={isMuted}
        bypassAll={!!bypassAll}
        kf={kf}
        onToggleMute={handleToggleMute}
        onReset={handleReset}
        onParamChange={handleParamChange}
        onGestureBegin={() => gesture.begin()}
        onGestureEnd={() => handleGestureCommit(`${audioDef.name} parameter edit`)}
        onApplyPreset={handleApplyAudioPreset}
        onClearPreset={handleClearAudioPreset}
        onRemove={onRemove}
        onCopy={onCopy}
      />
    );
  }

  const customPanel = renderCustomEffectPanel({ effect, clipId, onRemove, isMuted });
  if (customPanel) return customPanel;

  return (
    <StudioEffectCard
      title={effectDef.name}
      enabled={!isMuted}
      onToggleEnabled={handleToggleMute}
      onReset={handleReset}
      headerActions={
        <StudioIconButton
          label={collapsed ? "Expand effect" : "Collapse effect"}
          size="sm"
          onClick={() => setCollapsed(!collapsed)}
        >
          {collapsed ? (
            <ChevronRight className="h-3.5 w-3.5" strokeWidth={1.8} />
          ) : (
            <ChevronDown className="h-3.5 w-3.5" strokeWidth={1.8} />
          )}
        </StudioIconButton>
      }
      className={cn(isMuted && "opacity-60")}
    >
      {!collapsed && hasAudioEffectGraph(effect.kind) && (
        <AudioEffectGraph clipId={clipId} effectId={effect.id} kind={effect.kind} params={effect.params as Record<string, any>} />
      )}

      {!collapsed && (
        <div className="space-y-0.5 pl-1">
          {(() => {
            const visible = effectDef.controls.filter((ctrl) =>
              bindingRequirementsMet(ctrl.requires, effect.params ?? {})
            );
            const renderRow = (ctrl: AudioEffectControl) => {
              const value = effect.params?.[ctrl.key] ?? ctrl.default;
              const isDisabled = isMuted;
              const animatable = ctrl.type === "range" && isControlAnimatable(ctrl);
              const animated = animatable ? kf.isAnimated(ctrl.key) : false;
              const shownValue = animated
                ? kf.displayValue(ctrl.key, typeof value === "number" || typeof value === "string" ? value : ctrl.default)
                : value;

              return (
                <div key={ctrl.key} className={cn("flex items-center gap-1 group", isDisabled && "opacity-50")}>
                  {animatable ? (
                    <ParamStopwatch
                      atPlayhead={!!kf.keyframeAtPlayhead(ctrl.key)}
                      animated={animated}
                      disabled={isDisabled}
                      onAdd={() =>
                        kf.addAtPlayhead(
                          ctrl.key,
                          typeof value === "number" || typeof value === "string" ? value : ctrl.default
                        )
                      }
                      onRemove={() => kf.removeAtPlayhead(ctrl.key)}
                    />
                  ) : (
                    <span className="w-3 h-3 flex-none shrink-0" />
                  )}
                  <span className="text-[9px] text-muted-foreground/70 w-14 shrink-0">{ctrl.label}</span>
                  {ctrl.type === "range" && (
                    <EffectParamRangeControl
                      value={typeof shownValue === "number" ? shownValue : Number(shownValue) || 0}
                      min={ctrl.min ?? 0}
                      max={ctrl.max ?? 100}
                      step={ctrl.step ?? 1}
                      disabled={isDisabled}
                      label={ctrl.label}
                      onChange={(v) => {
                        if (isDisabled) return;
                        handleGestureChange(ctrl.key, v);
                      }}
                      onGestureBegin={() => gesture.begin()}
                      onGestureEnd={(label) => handleGestureCommit(label)}
                      onReset={() => {
                        if (isDisabled) return;
                        gesture.flushPending();
                        handleParamChange(ctrl.key, ctrl.default);
                      }}
                    />
                  )}
                  {ctrl.type === "color" && (
                    <EffectColorControl
                      value={String(shownValue ?? ctrl.default ?? "#ffffff")}
                      disabled={isDisabled}
                      onCommit={(hex) => handleParamChange(ctrl.key, hex)}
                    />
                  )}
                  {ctrl.type === "select" && ctrl.options && (
                    <select
                      value={String(shownValue)}
                      onChange={(e) => !isDisabled && handleParamChange(ctrl.key, e.target.value)}
                      disabled={isDisabled}
                      className="text-[9px] bg-transparent border border-border/40 rounded px-1 py-0.5 flex-1 disabled:opacity-50"
                    >
                      {ctrl.options.map((opt) => (
                        <option key={opt.value} value={opt.value}>
                          {opt.label}
                        </option>
                      ))}
                    </select>
                  )}
                  {ctrl.type === "toggle" && (
                    <button
                      onClick={() => !isDisabled && handleParamChange(ctrl.key, !shownValue)}
                      disabled={isDisabled}
                      className={cn("w-8 h-4 rounded-full transition-colors", shownValue ? "bg-primary" : "bg-muted", isDisabled && "opacity-50")}
                    >
                      <div className={cn("w-3 h-3 rounded-full bg-white transition-transform", shownValue && "translate-x-4")} />
                    </button>
                  )}
                  {ctrl.type === "text" && (
                    <input
                      type="text"
                      value={typeof shownValue === "string" ? shownValue : String(ctrl.default ?? "")}
                      onChange={(e) => !isDisabled && handleParamChange(ctrl.key, e.target.value)}
                      disabled={isDisabled}
                      className="flex-1 h-5 text-[10px] px-1.5 py-0 bg-zinc-900/60 border border-border/40 rounded shrink-0 disabled:opacity-50"
                    />
                  )}
                </div>
              );
            };

            const primary = visible.filter((c) => !c.advanced);
            const secondary = visible.filter((c) => c.advanced);
            const presets = getAudioPresets(effect.kind);
            const appliedPresetId = typeof effect.params?.__preset === "string" ? (effect.params.__preset as string) : "";
            const appliedPreset = presets.find((p) => p.id === appliedPresetId);
            const applyPreset = (p: (typeof presets)[number]) => {
              if (isMuted) return;
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: { clipId, effectId: effect.id, params: { ...effect.params, ...p.params, __preset: p.id } },
              });
            };

            return (
              <>
                {presets.length > 0 && (
                  <div className="flex items-center gap-1.5 text-[9px] px-1 py-0.5 rounded group/preset hover:bg-white/5">
                    <span className="text-muted-foreground/70 w-14 shrink-0">Preset</span>
                    <select
                      value={appliedPresetId}
                      onChange={(e) => {
                        const p = presets.find((x) => x.id === e.target.value);
                        if (p) applyPreset(p);
                      }}
                      disabled={isMuted}
                      title={appliedPreset ? `Applied: ${appliedPreset.name}` : "Choose a starting point"}
                      className="flex-1 min-w-0 text-[10px] text-foreground bg-zinc-900/80 border border-border/50 rounded px-1.5 py-1 disabled:opacity-50 focus:outline-none focus:border-amber-400/50 cursor-pointer"
                    >
                      <option value="">Select...</option>
                      {presets.map((p) => (
                        <option key={p.id} value={p.id}>{p.name}</option>
                      ))}
                    </select>
                    {appliedPreset && (
                      <button
                        type="button"
                        title="Clear applied preset (keeps current values)"
                        onClick={() =>
                          engineDispatch({
                            type: "UPDATE_EFFECT",
                            payload: { clipId, effectId: effect.id, params: { ...effect.params, __preset: "" } },
                          })
                        }
                        className="shrink-0 w-4 h-4 flex items-center justify-center text-muted-foreground/50 hover:text-white opacity-0 group-hover/preset:opacity-100 transition-opacity"
                      >
                        ×
                      </button>
                    )}
                  </div>
                )}
                {primary.map(renderRow)}
                {secondary.length > 0 && (
                  <AdvancedSection label={`Advanced (${secondary.length})`}>
                    {secondary.map(renderRow)}
                  </AdvancedSection>
                )}
              </>
            );
          })()}

          {isGpuCapable(effect.kind) && canvasSize && (
            <EffectMaskEditor
              effect={effect}
              clipId={clipId}
              canvasWidth={canvasSize.width}
              canvasHeight={canvasSize.height}
              onUpdate={handleParamChange}
              disabled={isMuted}
            />
          )}
        </div>
      )}
    </StudioEffectCard>
  );
};
