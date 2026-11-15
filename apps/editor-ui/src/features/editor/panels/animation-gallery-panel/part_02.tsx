// Part 2 of the split module (mechanical; logic unchanged).
import { ANIMATIONS, AnimCard } from "./part_01";
import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ScrollArea } from "@/components/ui/scroll-area";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectActiveClip, selectSelection } from "../../engine/selectors";
import { engineStore, updateDetails } from "../../engine";
import { dispatchEditorCommands } from "../../bridge/dispatch-facade";


// â”€â”€ Panel â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
export const AnimationGalleryPanel: React.FC = () => {
  const clip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector((p: any) => p.clips || {});

  const captionClipIds = useMemo(() => {
    const ids: string[] = [];
    if (selection.length > 0) {
      for (const id of selection) {
        if (allClips[id]?.type === "caption") ids.push(id);
      }
    }
    if (ids.length === 0 && clip && clip.type === "caption") {
      ids.push(clip.id);
    }
    if (ids.length === 0) {
      for (const [id, c] of Object.entries(allClips)) {
        if ((c as any)?.type === "caption") ids.push(id);
      }
    }
    return ids;
  }, [selection, clip, allClips]);

  const activeKey = useMemo(() => {
    if (captionClipIds.length === 0) return null;
    const firstClip = allClips[captionClipIds[0]] as any;
    return (firstClip?.details?.animations?.in?.name as string) ?? null;
  }, [captionClipIds, allClips]);

  // Read current values from clip details
  const currentValues = useMemo(() => {
    if (captionClipIds.length === 0) return { duration: 250, stagger: 40, impact: 0.5, variable: 0.5 };
    const firstClip = allClips[captionClipIds[0]] as any;
    const animName = firstClip?.details?.animations?.in?.name as string | undefined;
    const animDef = animName ? ANIMATIONS.find((a) => a.key === animName) : null;
    return {
      duration: firstClip?.details?.animDurationMs ?? animDef?.defaultDurationMs ?? 250,
      stagger: firstClip?.details?.perWordStaggerMs ?? animDef?.defaultStaggerMs ?? 40,
      impact: firstClip?.details?.impactIntensity ?? 0.5,
      variable: firstClip?.details?.motionVariability ?? 0.5,
    };
  }, [captionClipIds, allClips]);

  // Words from the active clip for the word selector
  const clipWords = useMemo(() => {
    if (captionClipIds.length === 0) return [];
    const firstClip = allClips[captionClipIds[0]] as any;
    const text = (firstClip?.details?.text as string) ?? "";
    return text.split(/\s+/).filter(Boolean);
  }, [captionClipIds, allClips]);

  // Which word indices are targeted by the animation
  const animatedWordIndices = useMemo(() => {
    if (captionClipIds.length === 0) return [];
    const firstClip = allClips[captionClipIds[0]] as any;
    return (firstClip?.details?.animatedWordIndices as number[]) ?? [];
  }, [captionClipIds, allClips]);

  const handleApply = (key: string) => {
    if (captionClipIds.length === 0) return;
    const item = ANIMATIONS.find((a) => a.key === key);
    void dispatchEditorCommands(captionClipIds.map((id) => {
      const animations = item?.loop
        ? { in: null, out: null, loop: { name: key } }
        : {
            in: { name: key, direction: item?.direction ?? "normal" },
            out: null,
            loop: null,
          };
      return updateDetails(id, {
        animations,
        perWordStaggerMs: item?.defaultStaggerMs ?? 40,
        animDurationMs: item?.defaultDurationMs ?? 250,
      });
    }));
  };

  const handleDurationChange = (ms: number) => {
    void dispatchEditorCommands(captionClipIds.map((id) => updateDetails(id, { animDurationMs: ms })));
  };

  const handleStaggerChange = (ms: number) => {
    void dispatchEditorCommands(captionClipIds.map((id) => updateDetails(id, { perWordStaggerMs: ms })));
  };

  const handleImpactChange = (v: number) => {
    void dispatchEditorCommands(captionClipIds.map((id) => updateDetails(id, { impactIntensity: v })));
  };

  const handleVariableChange = (v: number) => {
    void dispatchEditorCommands(captionClipIds.map((id) => updateDetails(id, { motionVariability: v })));
  };

  const handleWordSelectionChange = (indices: number[]) => {
    void dispatchEditorCommands(captionClipIds.map((id) => updateDetails(id, { animatedWordIndices: indices })));
  };

  const handleClearAnimation = () => {
    void dispatchEditorCommands(captionClipIds.map((id) => updateDetails(id, {
      animations: { in: null, out: null, loop: null },
    })));
  };

  if (captionClipIds.length === 0) {
    return (
      <div className="flex flex-col items-center justify-center h-full text-muted-foreground text-[10px] gap-1 px-2 text-center">
        <p>Select a caption clip to apply animations</p>
      </div>
    );
  }

  return (
    <div
      className="flex flex-col h-full min-h-0"
      onKeyDown={(e) => {
        if (e.key === " " || e.key === "Spacebar") {
          e.preventDefault();
        }
      }}
    >
      <ScrollArea className="h-full">
        <div className="p-2 flex flex-col gap-2">
          {/* None card */}
          <div
            className={`flex flex-col rounded-lg overflow-hidden border transition-[border-color,background-color,box-shadow] cursor-pointer ${
              activeKey === null
                ? "border-[rgba(167,139,250,0.85)] ring-1 ring-[rgba(167,139,250,0.35)]"
                : "border-dashed border-[rgba(255,255,255,0.12)] hover:border-[rgba(255,255,255,0.2)]"
            }`}
            style={{ background: "#1D1D23" }}
            onClick={handleClearAnimation}
          >
            <div
              className="w-full flex items-center justify-center"
              style={{ height: 84, background: "#0E0E12" }}
            >
              <div className="text-[13px] text-muted-foreground/60 font-medium">None</div>
            </div>
            <div className="px-2 py-1.5 flex items-center justify-between" style={{ background: "#1D1D23" }}>
              <div>
                <p className="text-[10px] font-medium truncate">None</p>
                <p className="text-[8px] text-muted-foreground capitalize">No animation</p>
              </div>
            </div>
          </div>

          {ANIMATIONS.map((a) => (
            <AnimCard
              key={a.key}
              item={a}
              isActive={activeKey === a.key}
              clipDurationMs={activeKey === a.key ? currentValues.duration : a.defaultDurationMs}
              clipStaggerMs={activeKey === a.key ? currentValues.stagger : a.defaultStaggerMs}
              clipImpact={activeKey === a.key ? currentValues.impact : 0.5}
              clipVariable={activeKey === a.key ? currentValues.variable : 0.5}
              words={clipWords}
              animatedWordIndices={activeKey === a.key ? animatedWordIndices : []}
              onApply={() => handleApply(a.key)}
              onDurationChange={handleDurationChange}
              onStaggerChange={handleStaggerChange}
              onImpactChange={handleImpactChange}
              onVariableChange={handleVariableChange}
              onWordSelectionChange={handleWordSelectionChange}
            />
          ))}
        </div>
      </ScrollArea>
    </div>
  );
};

export default AnimationGalleryPanel;
