import React, { useCallback, useEffect } from "react";
import { cn } from "@/lib/utils";
import { BypassIcon } from "@/components/shared/premium-lucide";
import { EffectSection } from "../../components/effect-section";
import { AudioHealthBanner } from "../../components/audio-health-banner";
import { SimpleEffectList } from "../../components/effect-reorder-list";
import { AppliedEffectsContextMenu, EffectContextMenu } from "../../components/effect-context-menu";
import { useEffectClipboard } from "../../../hooks/use-effect-clipboard";
import { AppliedEffectRow } from "../applied-effect-row";
import { engineStore } from "../../../engine/engine-core";
import type { AppliedEffect as EngineAppliedEffect } from "../../../engine/engine-core";
import type { AppliedEffect } from "../../../data/video-effects";
import { removeEffectParamTracks } from "../../../store/use-keyframe-store";
import { syncAdjustmentEffects } from "../../../engine/adjustment-effects";
import { isNativeShell } from "../../../bridge/native-event-bridge";
import { pvLog } from "../../../bridge/preview-diag";

interface AppliedEffectsSectionProps {
  clipId: string | null;
  selectedClipIds: string[];
  appliedEffects: AppliedEffect[];
  engineDispatch: (action: any) => void;
}

export const AppliedEffectsSection: React.FC<AppliedEffectsSectionProps> = ({
  clipId,
  selectedClipIds,
  appliedEffects,
  engineDispatch,
}) => {
  // Derived, not stored: the mute truth lives in each effect's params.__muted.
  // The old local useState(false) lied after unmount/remount â€” the button read
  // "bypass off" while audio stayed silent.
  const allBypassed =
    appliedEffects.length > 0 &&
    appliedEffects.every(
      (eff: any) => eff?.params?.__muted === true
    );

  const {
    hasClipboard,
    clipboardCount,
    copyEffect,
    cutEffect,
    copyAllEffects,
    pasteEffects,
  } = useEffectClipboard();

  const handleCopyAllEffects = useCallback(() => {
    if (!clipId || appliedEffects.length === 0) return;
    copyAllEffects(appliedEffects, clipId);
  }, [clipId, appliedEffects, copyAllEffects]);

  const handlePasteEffects = useCallback(() => {
    if (selectedClipIds.length === 0) return;
    for (const id of selectedClipIds) {
      const newEffects = pasteEffects(id);
      if (newEffects) {
        const state = engineStore.getState();
        const targetClip = state.clips[id];
        const currentEffects: EngineAppliedEffect[] =
          targetClip?.appliedEffects ?? targetClip?.details?.appliedEffects ?? [];
        const pasted = newEffects.map((e: any) => ({ ...e, enabled: true }));
        const merged = syncAdjustmentEffects(targetClip?.details ?? {}, [...currentEffects, ...pasted]);
        engineDispatch({
          type: "UPDATE_CLIP",
          payload: {
            clipId: id,
            appliedEffects: merged,
          },
        });
      }
    }
  }, [selectedClipIds, pasteEffects, engineDispatch]);

  const handleRemoveAllEffects = useCallback(() => {
    if (selectedClipIds.length === 0) return;
    if (isNativeShell()) {
      pvLog(`fx-remove-all clips=[${selectedClipIds.join(",")}]`);
    }
    for (const id of selectedClipIds) {
      removeEffectParamTracks(id);
      engineDispatch({
        type: "UPDATE_CLIP",
        payload: {
          clipId: id,
          appliedEffects: [],
        },
      });
    }
  }, [selectedClipIds, engineDispatch]);

  const removeEffect = useCallback(
    (index: number) => {
      if (selectedClipIds.length === 0) return;
      for (const id of selectedClipIds) {
        const state = engineStore.getState();
        const targetClip = state.clips[id];
        const targetEffects: EngineAppliedEffect[] =
          targetClip?.appliedEffects ?? targetClip?.details?.appliedEffects ?? [];
        const removedEffect = targetEffects[index];
        const newEffects = [...targetEffects];
        newEffects.splice(index, 1);
        if (isNativeShell()) {
          pvLog(
            `fx-remove clip=${id} kind=${removedEffect?.kind ?? "?"} id=${
              removedEffect?.id ?? "?"
            } remaining=${newEffects.length}`
          );
        }
        if (removedEffect?.id) removeEffectParamTracks(id, removedEffect.id);
        engineDispatch({
          type: "UPDATE_CLIP",
          payload: {
            clipId: id,
            appliedEffects: newEffects,
          },
        });
      }
    },
    [selectedClipIds, engineDispatch]
  );

  const handleToggleBypassAll = useCallback(() => {
    if (selectedClipIds.length === 0) return;
    const newBypassState = !allBypassed;

    for (const id of selectedClipIds) {
      const state = engineStore.getState();
      const targetClip = state.clips[id];
      const targetEffects: EngineAppliedEffect[] =
        targetClip?.appliedEffects ?? targetClip?.details?.appliedEffects ?? [];
      const updatedEffects = targetEffects.map((eff) => ({
        ...eff,
        params: { ...eff.params, __muted: newBypassState },
      }));
      engineDispatch({
        type: "UPDATE_CLIP",
        payload: {
          clipId: id,
          appliedEffects: updatedEffects,
        },
      });
    }
  }, [selectedClipIds, allBypassed, engineDispatch]);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (!clipId) return;
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "c") {
        e.preventDefault();
        handleCopyAllEffects();
      }
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "v") {
        e.preventDefault();
        handlePasteEffects();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [clipId, handleCopyAllEffects, handlePasteEffects]);

  return (
    <EffectSection
      title={`Applied Effects (${appliedEffects.length})`}
      actions={
        appliedEffects.length > 0 ? (
          <button
            type="button"
            onClick={handleToggleBypassAll}
            className={cn(
              "inline-flex items-center gap-1 text-[9px] font-medium px-1.5 h-5 rounded border transition-colors cursor-pointer",
              allBypassed
                ? "bg-muted/35 text-muted-foreground/55 border-border/30 hover:bg-muted/50 hover:text-muted-foreground"
                : "bg-muted/30 text-muted-foreground border-transparent hover:bg-muted/50 hover:text-foreground"
            )}
            title={allBypassed ? "Enable all effects" : "Bypass all effects"}
            aria-pressed={allBypassed}
          >
            <BypassIcon className="w-2.5 h-2.5" />
            {allBypassed ? "BYPASSED" : "BYPASS"}
          </button>
        ) : undefined
      }
      defaultOpen
    >
      <AudioHealthBanner
        effects={appliedEffects}
        onBypass={(eid: string) => {
          if (!clipId) return;
          const current = engineStore.getState().clips[clipId]?.appliedEffects ?? [];
          engineDispatch({
            type: "UPDATE_CLIP",
            payload: {
              clipId,
              appliedEffects: current.map((f) => (f.id === eid ? { ...f, enabled: false } : f)),
            },
          });
        }}
        onReset={(eid: string) => {
          if (!clipId) return;
          const current = engineStore.getState().clips[clipId]?.appliedEffects ?? [];
          engineDispatch({
            type: "UPDATE_CLIP",
            payload: {
              clipId,
              appliedEffects: current.map((f) =>
                f.id === eid ? { ...f, params: { ...(f.params ?? {}), _resetAt: Date.now() } } : f
              ),
            },
          });
        }}
      />

      {appliedEffects.length === 0 ? (
        <div className="px-1.5 py-1 text-[8px] text-muted-foreground">
          No effects applied. Drag effects from the Effects tab or use keyboard shortcuts.
          <div className="mt-1 text-[7px] opacity-60">Ctrl+Shift+C = Copy | Ctrl+Shift+V = Paste</div>
        </div>
      ) : (
        <AppliedEffectsContextMenu
          effects={appliedEffects}
          hasClipboard={hasClipboard}
          clipboardCount={clipboardCount}
          onCopyAllEffects={handleCopyAllEffects}
          onPasteEffects={handlePasteEffects}
          onRemoveAllEffects={handleRemoveAllEffects}
        >
          <SimpleEffectList
            effects={appliedEffects}
            onReorder={(fromIndex: number, toIndex: number) => {
              if (fromIndex === toIndex) return;
              for (const id of selectedClipIds) {
                const state = engineStore.getState();
                const targetClip = state.clips[id];
                const targetEffects: EngineAppliedEffect[] =
                  targetClip?.appliedEffects ?? targetClip?.details?.appliedEffects ?? [];
                const moved = targetEffects[fromIndex];
                if (!moved || toIndex < 0 || toIndex >= targetEffects.length) continue;
                const remaining = targetEffects.filter((_, index) => index !== fromIndex);
                engineDispatch({
                  type: "MOVE_EFFECT",
                  payload: {
                    clipId: id,
                    effectId: moved.id,
                    beforeEffectId: remaining[toIndex]?.id ?? null,
                  },
                });
              }
            }}
          >
            {(effect: AppliedEffect, index: number) => (
              <EffectContextMenu
                effect={effect}
                clipId={clipId ?? ""}
                hasClipboard={hasClipboard}
                clipboardCount={clipboardCount}
                onCutEffect={() => {
                  cutEffect(effect, clipId ?? "");
                  removeEffect(index);
                }}
                onCopyEffect={() => copyEffect(effect, clipId ?? "")}
                onCopyAllEffects={handleCopyAllEffects}
                onPasteEffects={handlePasteEffects}
                onRemoveEffect={() => removeEffect(index)}
              >
                <AppliedEffectRow
                  key={`${effect.id}-${index}`}
                  effect={effect}
                  clipId={clipId ?? ""}
                  onRemove={() => removeEffect(index)}
                  onCopy={() => copyEffect(effect, clipId ?? "")}
                  bypassAll={allBypassed}
                />
              </EffectContextMenu>
            )}
          </SimpleEffectList>
        </AppliedEffectsContextMenu>
      )}
    </EffectSection>
  );
};
