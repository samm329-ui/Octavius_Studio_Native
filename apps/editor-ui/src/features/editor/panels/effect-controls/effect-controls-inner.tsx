"use client";

import React, { useCallback, useEffect } from "react";
import { Clock } from "lucide-react";
import {
  useEngineSelector,
  useEngineDispatch,
} from "../../engine/engine-provider";
import { selectActiveClip, selectSelection, selectAudibleVolumeTargets, selectCanvasSize } from "../../engine/selectors";
import { engineStore, type AppliedEffect } from "../../engine/engine-core";
import { updateTransform } from "../../engine/commands";
import { useRafThrottle } from "../../hooks/use-raf-throttle";
import { useMaskDrawing } from "../mask-drawing-context";
import { ADJUSTMENT_DEFS, ADJUSTMENT_KEYS, findOwnedAdjustment, isAdjustmentKey } from "../../engine/adjustment-effects";
import { isNativeShell } from "../../bridge/native-event-bridge";
import { pvLog } from "../../bridge/preview-diag";
import { endEffectDrag } from "../../player/effect-drag";
import { getTimelineTimeMs } from "../../engine/clip-time";
import { ClipInfoSection } from "../components/clip-info-section";
import { ColormatteSection, MotionSection } from "./sections/motion-section";
import { OpacitySection } from "./sections/time-opacity-section";
import { AdjustmentsSection, AudioSection, CropSection } from "./sections/adjustments-crop-section";
import { AppliedEffectsSection } from "./sections/applied-effects-section";

export const EffectControlsInner: React.FC = () => {
  const { enterDrawingMode } = useMaskDrawing();
  const clip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector((p: any) => p.clips || {});
  const activeClip = clip ?? (selection.length > 0 ? allClips[selection[0]] ?? null : null);
  const clipId = activeClip?.id ?? null;
  const selectedClipIds = selection.length > 0 ? selection : (clipId ? [clipId] : []);
  const engineDispatch = useEngineDispatch();
  const canvasSize = useEngineSelector(selectCanvasSize);

  const currentTimeMs = useCallback(() => getTimelineTimeMs(), []);
  const dispatchEdit = useCallback((property: string, value: any) => {
    if (selectedClipIds.length === 0) return;
    const safeValue = typeof value === "number" ? (Number.isFinite(value) ? value : 0) : value;
    for (const id of selectedClipIds) {
      engineDispatch({ type: "UPDATE_CLIP", payload: { clipId: id, details: { [property]: safeValue } } });
    }
  }, [selectedClipIds, engineDispatch]);
  const dispatchEditRaf = useRafThrottle(dispatchEdit);

  const volumeValue = useEngineSelector((p: any) => {
    const ids = selectAudibleVolumeTargets(p);
    if (ids.length === 0) return 100;
    const clips = (p?.clips ?? {}) as Record<string, { details?: Record<string, unknown> }>;
    return Math.min(200, Math.max(0, (clips[ids[0]]?.details?.volume as number) ?? 100));
  });
  const handleVolumeChange = useCallback((v: number) => {
    const state = engineStore.getState() as unknown as Parameters<typeof selectAudibleVolumeTargets>[0];
    const ids = selectAudibleVolumeTargets(state);
    const targets = ids.length > 0 ? ids : selectedClipIds;
    const clamped = Math.min(200, Math.max(0, v));
    for (const id of targets) {
      engineDispatch({ type: "UPDATE_CLIP", payload: { clipId: id, details: { volume: clamped } } });
    }
  }, [selectedClipIds, engineDispatch]);
  const handleVolumeChangeRaf = useRafThrottle(handleVolumeChange);

  const dispatchTransform = useCallback((transformUpdate: Record<string, any>) => {
    if (selectedClipIds.length === 0) return;
    for (const id of selectedClipIds) {
      engineDispatch(updateTransform(id, transformUpdate));
    }
  }, [selectedClipIds, engineDispatch]);
  const dispatchTransformRaf = useRafThrottle(dispatchTransform);

  const handleAdjustment = useCallback((key: string, value: number) => {
    if (selectedClipIds.length === 0 || !isAdjustmentKey(key)) return;
    const def = ADJUSTMENT_DEFS[key];
    const safeValue = Number.isFinite(value) ? value : def.defaultValue;
    for (const id of selectedClipIds) {
      const c = engineStore.getState().clips[id];
      if (!c) continue;
      if (isNativeShell()) {
        pvLog(`adjust clip=${id} ${key}=${safeValue} kind=${def.kind}.${def.paramKey}`);
      }
      engineDispatch({ type: "SET_ADJUSTMENT", payload: { clipId: id, key, value: safeValue } });
    }
  }, [selectedClipIds, engineDispatch]);

  const currentTimeMsValue = currentTimeMs();
  const details = (activeClip?.details ?? {}) as Record<string, any>;
  const adjustmentDetails = { ...details };
  for (const key of ADJUSTMENT_KEYS) {
    const def = ADJUSTMENT_DEFS[key];
    const owned = findOwnedAdjustment<AppliedEffect>(activeClip?.appliedEffects, def.kind);
    if (owned) adjustmentDetails[key] = owned.params?.[def.paramKey] ?? def.defaultValue;
  }
  const from = activeClip?.display?.from ?? 0;
  const clipLocalTime = Math.max(0, currentTimeMsValue - from);
  const appliedEffects = activeClip?.appliedEffects ?? activeClip?.details?.appliedEffects ?? [];
  const isAudioClip = activeClip?.type === "audio";

  useEffect(() => {
    return () => {
      endEffectDrag("interrupted slider gesture");
    };
  }, []);

  if (!activeClip) {
    return (
      <div className="flex flex-col items-center justify-center h-full text-muted-foreground text-[9px] gap-1 px-2 text-center">
        <Clock className="w-4 h-4 opacity-40" />
        <p>Select a clip to see properties</p>
      </div>
    );
  }

  return (
    <div className="flex flex-col h-full overflow-hidden" style={{ color: "var(--pc-text-secondary)", fontSize: "10px", gap: "2px", lineHeight: "12px", padding: "0px 8px" }}>
      <div className="flex items-center justify-between px-1.5 py-1.5 border-b border-border/35 shrink-0 min-w-0">
        <span className="text-[10px] font-medium truncate flex-1 min-w-0" title={activeClip.name ?? "Clip"}>{activeClip.name ?? "Clip"}</span>
        <span className="text-[9px] font-medium text-muted-foreground border border-border/40 rounded px-1.5 py-0.5 shrink-0 ml-1.5">{activeClip.type?.toUpperCase()}</span>
      </div>
      <div className="flex-1 overflow-y-auto overflow-x-hidden no-scrollbar">
        {activeClip.type === "colormatte" && <ColormatteSection details={details} dispatchEditRaf={dispatchEditRaf} />}
        {!isAudioClip && (
          <MotionSection activeClip={activeClip} clipId={clipId!} clipLocalTime={clipLocalTime} details={details} dispatchEditRaf={dispatchEditRaf} dispatchTransformRaf={dispatchTransformRaf} />
        )}
        {!isAudioClip && (
		  <OpacitySection activeClip={activeClip} clipId={clipId!} clipLocalTime={clipLocalTime} details={details} canvasSize={canvasSize} selectedClipIds={selectedClipIds} dispatchEdit={dispatchEdit} dispatchEditRaf={dispatchEditRaf} dispatchTransformRaf={dispatchTransformRaf} enterDrawingMode={() => enterDrawingMode({ clipId: clipId! })} engineDispatch={engineDispatch} />
        )}
        {(activeClip.type === "video" || activeClip.type === "image" || activeClip.type === "adjustment" || activeClip.type === "colormatte") && (
          <AdjustmentsSection clipId={clipId!} clipLocalTime={clipLocalTime} details={adjustmentDetails} handleAdjustment={handleAdjustment} />
        )}
        {(activeClip.type === "video" || activeClip.type === "audio") && (
          <AudioSection clipId={clipId!} clipLocalTime={clipLocalTime} volumeValue={volumeValue} handleVolumeChangeRaf={handleVolumeChangeRaf} />
        )}
        {(activeClip.type === "video" || activeClip.type === "image" || activeClip.type === "adjustment" || activeClip.type === "colormatte") && (
          <CropSection clipId={clipId!} clipLocalTime={clipLocalTime} details={details} dispatchEditRaf={dispatchEditRaf} />
        )}
        {(activeClip.type === "video" || activeClip.type === "image" || activeClip.type === "adjustment" || activeClip.type === "audio") && (
          <AppliedEffectsSection clipId={clipId} selectedClipIds={selectedClipIds} appliedEffects={appliedEffects} engineDispatch={engineDispatch} />
        )}
        <ClipInfoSection activeClip={activeClip} />
      </div>
    </div>
  );
};
