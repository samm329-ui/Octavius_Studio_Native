"use client";

/**
 * inspector-effect-tab.tsx — Effect tab of the inspector.
 *
 * The selected chain effect is rendered through the SAME `AudioFxCard` the
 * Edit workspace uses (name + Fx badge, expand/collapse, bypass, per-row
 * reset, preset field, parameter rows, one undo entry per gesture) for all
 * three scopes — clip FX, range FX (attachment) and track FX (chain slot).
 * The detail binds the SAME instance the rack and console bind — one
 * canonical parameter identity, no shadow state.
 *
 * Keyframe owner: clip FX → the clip (clip-local ms, exactly like the Edit
 * workspace); track FX → `track:{trackId}` (absolute timeline ms, the same
 * lanes the native track chain plays); range FX → automation is hidden
 * because the engine applies range attachments statically (showing a
 * stopwatch there would fake a record path that does not exist).
 *
 * Context menu: clip scope reuses the Edit workspace's EffectContextMenu
 * (cut/copy/paste via the shared effect clipboard). Track/range scope
 * offer only operations the engine actually implements for that scope
 * (Reset to defaults, Remove) — no cross-scope cut/paste that would leak
 * or mutate another scope.
 */

import React, { useCallback } from "react";
import { Trash2, RotateCcw } from "lucide-react";
import type { AppliedEffect } from "../../data/video-effects";
import {
  getAudioEffectDef,
  getAvailableChainableAudioEffects,
} from "../../data/audio-effects";
import { getAudioPresets } from "../../data/audio-presets";
import { toggleEffect, removeEffect } from "../../engine/commands";
import {
  removeRangeEffect,
  toggleRangeEffect,
  updateRangeEffectParams,
  getClipRangeEffects,
} from "../../engine/range-effects";
import { syncAudioEffectParam, syncTrackEffectParam } from "../../bridge/audio-param-sync";
import {
  setTrackEffectParam,
  setTrackEffectParams,
  toggleTrackEffect,
} from "../../engine/audio-track-ops";
import {
  applyPreset,
  clearPreset,
  type PresetApplyScope,
} from "../../engine/apply-audio-preset";
import { useEffectParamKeyframes } from "../components/effect-keyframe-control";
import AudioFxCard from "../components/audio-fx/AudioFxCard";
import { useEffectParamCoalescedGesture } from "../effect-controls-panel";
import { EffectContextMenu } from "../components/effect-context-menu";
import { useEffectClipboard } from "../../hooks/use-effect-clipboard";
import type { Clip, EditorCommand } from "../../engine/engine-core";

export type InspectorEffectTarget =
  | { kind: "clip"; effect: AppliedEffect }
  | { kind: "range"; effect: ReturnType<typeof getClipRangeEffects>[number] }
  | { kind: "track"; effect: AppliedEffect; trackId: string };

const fmtSecs = (ms: number) => `${(ms / 1000).toFixed(3)}s`;

/** Minimal scope-honest context menu for scopes the effect clipboard does
 *  not target (track chain, range attachments): Reset to defaults, Remove. */
function ScopeContextMenu({
  onReset,
  onRemove,
  children,
}: {
  onReset: () => void;
  onRemove: () => void;
  children: React.ReactNode;
}) {
  const [pos, setPos] = React.useState<{ x: number; y: number } | null>(null);
  const [clamped, setClamped] = React.useState<{ x: number; y: number } | null>(null);
  const menuRef = React.useRef<HTMLDivElement | null>(null);

  React.useLayoutEffect(() => {
    if (!pos || !menuRef.current) return;
    const rect = menuRef.current.getBoundingClientRect();
    const gutter = 8;
    setClamped({
      x: Math.max(gutter, Math.min(pos.x, window.innerWidth - rect.width - gutter)),
      y: Math.max(gutter, Math.min(pos.y, window.innerHeight - rect.height - gutter)),
    });
  }, [pos]);

  React.useEffect(() => {
    if (!pos) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setPos(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pos]);

  return (
    <div
      className="relative"
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        setPos({ x: e.clientX, y: e.clientY });
        setClamped(null);
      }}
    >
      {children}
      {pos && (
        <>
          <div className="fixed inset-0 z-[10001]" onClick={() => setPos(null)} />
          <div
            ref={menuRef}
            role="menu"
            className="fixed z-[10002] min-w-[140px] rounded-md border bg-popover p-1 shadow-md"
            style={{ left: clamped ? clamped.x : pos.x, top: clamped ? clamped.y : pos.y }}
          >
            <button
              className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-sm hover:bg-accent"
              onClick={() => {
                onReset();
                setPos(null);
              }}
            >
              <RotateCcw className="h-4 w-4" />
              Reset to defaults
            </button>
            <button
              className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-sm text-[#F06C72] hover:bg-[#F06C72]/20"
              onClick={() => {
                onRemove();
                setPos(null);
              }}
            >
              <Trash2 className="h-4 w-4" />
              Remove from chain
            </button>
          </div>
        </>
      )}
    </div>
  );
}

export function EffectInspector({
  clip,
  target,
  dispatch,
  onRemove,
}: {
  /** May be null — track-scope effects need no clip context. */
  clip: Clip | null;
  target: InspectorEffectTarget;
  dispatch: (cmd: EditorCommand) => void;
  onRemove: () => void;
}) {
  const available = getAvailableChainableAudioEffects();
  const def = getAudioEffectDef(target.effect.kind);
  const { hasClipboard, clipboardCount, cutEffect, copyEffect, copyAllEffects, pasteEffects } =
    useEffectClipboard();

  // Keyframe owner: clip effects live on the clip; track effects live under
  // `track:{trackId}` in absolute timeline ms. Range effects do NOT run
  // through the keyframe engine at all (static windowed params), so the
  // card hides its stopwatches rather than fake a binding.
  const isRange = target.kind === "range";
  const isTrack = target.kind === "track";
  const trackTarget = isTrack ? target : null;
  const trackId = trackTarget?.trackId ?? null;
  const rangeEffect = isRange ? target.effect : null;
  const clipEffect = !isRange && !isTrack ? target.effect : null;
  const ownerId: string | null = trackId ? `track:${trackId}` : clip?.id ?? null;

  const pseudoEffect: AppliedEffect = {
    id: target.effect.id,
    kind: target.effect.kind,
    params: (target.effect.params ?? {}) as AppliedEffect["params"],
    enabled: target.effect.enabled !== false,
  };
  const automationScope = !isRange;
  const kf = useEffectParamKeyframes(automationScope ? ownerId : null, pseudoEffect);

  // One dispatch path for every control, scope-aware, coalesced for drags.
  const applyParamChanges = useCallback(
    (entries: Array<{ key: string; value: unknown }>) => {
      if (entries.length === 0) return;
      if (isTrack && trackId) {
        for (const entry of entries) {
          setTrackEffectParam(
            trackId,
            pseudoEffect.id,
            entry.key,
            entry.value as string | number | boolean,
          );
        }
        return;
      }
      // Merge entries onto the current params from ONE source of truth.
      const base = { ...((target.effect.params ?? {}) as Record<string, unknown>) };
      const { __preset: _stalePreset, ...restParams } = base;
      void _stalePreset;
      let next = restParams;
      for (const entry of entries) {
        next = { ...next, [entry.key]: entry.value };
      }
      if (isRange && rangeEffect && clip) {
        updateRangeEffectParams(
          (cmd) => dispatch(cmd),
          clip,
          rangeEffect.id,
          next as Record<string, string | number | boolean>,
        );
        return;
      }
      if (clipEffect && clip) {
        dispatch({
          type: "UPDATE_EFFECT",
          payload: { clipId: clip.id, effectId: clipEffect.id, params: next },
        });
        for (const entry of entries) {
          if (typeof entry.value === "number") {
            syncAudioEffectParam(clip.id, clipEffect.id, entry.key, entry.value);
          }
          if (
            typeof entry.value === "number" ||
            typeof entry.value === "string" ||
            typeof entry.value === "boolean"
          ) {
            kf.autoKeyframeIfAnimated(entry.key, entry.value);
          }
        }
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [isTrack, trackId, isRange, rangeEffect, clipEffect, clip, dispatch, target.effect.params, kf],
  );

  const { gesture, handleChange: handleGestureChange, handleCommit: handleGestureCommit } =
    useEffectParamCoalescedGesture(ownerId ?? "", pseudoEffect.id, applyParamChanges);

  const handleParamChange = useCallback(
    (key: string, value: number | string | boolean) => {
      if (typeof value === "number") {
        handleGestureChange(key, value);
      } else {
        applyParamChanges([{ key, value }]);
      }
    },
    [applyParamChanges, handleGestureChange],
  );

  // Reset = registry defaults for every control + drop the preset stamp,
  // applied as ONE batched write per scope (one undo entry).
  const handleResetAll = useCallback(() => {
    if (!def) return;
    const defaults: Record<string, string | number | boolean> = { __preset: "" };
    for (const ctrl of def.controls) {
      if (typeof ctrl.default === "number" || typeof ctrl.default === "string" || typeof ctrl.default === "boolean") {
        defaults[ctrl.key] = ctrl.default;
      }
    }
    if (isTrack && trackId) {
      setTrackEffectParams(trackId, pseudoEffect.id, defaults);
      return;
    }
    if (isRange && rangeEffect && clip) {
      updateRangeEffectParams((cmd) => dispatch(cmd), clip, rangeEffect.id, defaults);
      return;
    }
    if (clipEffect && clip) {
      dispatch({
        type: "UPDATE_EFFECT",
        payload: { clipId: clip.id, effectId: clipEffect.id, params: defaults },
      });
      for (const [key, value] of Object.entries(defaults)) {
        if (typeof value === "number") syncAudioEffectParam(clip.id, clipEffect.id, key, value);
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [def, isTrack, trackId, isRange, rangeEffect, clipEffect, clip, dispatch, pseudoEffect.id]);

  const enabled = target.effect.enabled !== false;

  const toggleEnabled = useCallback(() => {
    if (isTrack && trackId) {
      toggleTrackEffect(trackId, target.effect.id, !enabled);
      return;
    }
    if (isRange && rangeEffect && clip) {
      toggleRangeEffect((cmd) => dispatch(cmd), clip, rangeEffect.id);
      return;
    }
    if (clipEffect && clip) {
      dispatch(toggleEffect(clip.id, clipEffect.id, clipEffect.enabled === false));
    }
  }, [isTrack, trackId, isRange, rangeEffect, clipEffect, clip, dispatch, enabled, target.effect.id]);

  // Shared preset path — one binding for all scopes.
  const presetScope: PresetApplyScope | null = isTrack && trackId
    ? { scope: "track", trackId, effect: pseudoEffect }
    : isRange && rangeEffect && clip
      ? { scope: "range", clip, attachment: rangeEffect, effect: pseudoEffect }
      : clipEffect && clip
        ? { scope: "clip", clip, effect: pseudoEffect }
        : null;
  const presets = def ? getAudioPresets(def.kind) : [];
  const appliedPresetId =
    typeof pseudoEffect.params?.__preset === "string" ? (pseudoEffect.params.__preset as string) : "";
  const appliedPreset = presets.find((p) => p.id === appliedPresetId);

  const scopeLine = isTrack
    ? "TRACK FX · post-mix insert · every clip on the track"
    : isRange && rangeEffect
      ? `RANGE FX · ${fmtSecs(rangeEffect.startMs)}–${fmtSecs(rangeEffect.endMs)}`
      : "CLIP FX · whole clip";

  if (!def) {
    return <p className="p-3 text-[10px] text-[#858A99]">Effect definition unavailable.</p>;
  }

  const handleCopy = () => {
    if (clipEffect && clip) copyEffect(pseudoEffect, clip.id);
  };

  const card = (
    <AudioFxCard
      effect={pseudoEffect}
      def={def}
      // clip FX → clip (all live wiring identical to Edit workspace);
      // range FX → clip (params are windowed; same mix overlay as Edit);
      // track FX → "" (falsy → live overlays off; the curve drawn from the
      // effect_curve probe remains the honest full-strength curve).
      clipId={isTrack ? "" : ownerId ?? ""}
      isMuted={!enabled}
      bypassAll={false}
      kf={kf}
      automation={automationScope}
      onToggleMute={toggleEnabled}
      onReset={handleResetAll}
      onParamChange={handleParamChange}
      onGestureBegin={() => gesture.begin()}
      onGestureEnd={() => handleGestureCommit(`${def.name} parameter edit`)}
      onApplyPreset={(presetId) => presetScope && applyPreset(dispatch, presetScope, presetId)}
      onClearPreset={() => presetScope && clearPreset(dispatch, presetScope)}
      onRemove={onRemove}
      onCopy={clipEffect && clip ? handleCopy : undefined}
      presentation="sliders"
    />
  );

  const contextMenu =
    clipEffect && clip ? (
      <EffectContextMenu
        effect={pseudoEffect}
        clipId={clip.id}
        hasClipboard={hasClipboard}
        clipboardCount={clipboardCount}
        onCutEffect={() => {
          cutEffect(pseudoEffect, clip.id);
          dispatch(removeEffect(clip.id, clipEffect.id));
        }}
        onCopyEffect={() => copyEffect(pseudoEffect, clip.id)}
        onCopyAllEffects={() => {
          const effects =
            (clip.appliedEffects ??
              (clip.details as { appliedEffects?: AppliedEffect[] } | undefined)?.appliedEffects ??
              []) as AppliedEffect[];
          if (effects.length > 0) copyAllEffects(effects, clip.id);
        }}
        onPasteEffects={() => {
          const newEffects = pasteEffects(clip.id);
          if (!newEffects) return;
          const current =
            (clip.appliedEffects ??
              (clip.details as { appliedEffects?: AppliedEffect[] } | undefined)?.appliedEffects ??
              []) as AppliedEffect[];
          const merged = [
            ...current,
            ...newEffects.map((e) => ({ ...e, enabled: e.enabled !== false })),
          ];
          dispatch({
            type: "UPDATE_CLIP",
            payload: {
              clipId: clip.id,
              appliedEffects: merged.map((e) => ({
                id: e.id,
                kind: e.kind,
                params: e.params ?? {},
                enabled: e.enabled !== false,
              })),
            },
          });
        }}
        onRemoveEffect={onRemove}
      >
        {card}
      </EffectContextMenu>
    ) : (
      <ScopeContextMenu onReset={handleResetAll} onRemove={onRemove}>
        {card}
      </ScopeContextMenu>
    );

  return (
    <div className="space-y-1.5">
      <div className="flex items-center justify-between gap-2 pb-1 border-b border-[#20222D]">
        <div className="min-w-0">
          <div className="text-[11px] font-semibold text-foreground truncate">{def.name}</div>
          <div className="text-[8px] text-[#A78BFA]/80 font-mono">
            {scopeLine}
          </div>
        </div>
        <label className="flex flex-none items-center gap-1 text-[8px] text-[#858A99] cursor-pointer select-none">
          <input type="checkbox" className="accent-[#A78BFA]" checked={enabled} onChange={toggleEnabled} />
          On
        </label>
      </div>

      {contextMenu}

      {!available.some((d) => d.kind === def.kind) && (
        <p className="text-[7.5px] text-[#5C606E] px-1">
          This effect is retained for existing projects but is hidden from the new-effects library.
        </p>
      )}
    </div>
  );
}
