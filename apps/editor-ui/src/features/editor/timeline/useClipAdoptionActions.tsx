"use client";

/** Wires the adopted clip-context rows to real editor commands. */

import React, { useCallback, useMemo, useState } from "react";
import { engineStore } from "../engine/engine-core";
import { updateDetails, updateTransform } from "../engine/commands";
import { showEditorNotice } from "../editor-notice";
import { getClipboard } from "./clip-clipboard";
import { AttributesDialog } from "../menu-adoption/dialogs";
import { attributeCommands, scaleCommand, type AttributeFlags } from "../menu-adoption/actions";
import type { AdoptionContext } from "../menu-adoption/plan";
import { adoptedClipRows, type AdoptedClipActions, type AdoptedClipMenuItem } from "./clip-context-adoption";

interface Target {
  clipId: string;
  clipName: string;
}

function contextForSelection(): AdoptionContext {
  const s = engineStore.getState() as any;
  return {
    playheadMs: s.ui?.playheadTime ?? 0,
    markIn: s.ui?.markIn ?? null,
    markOut: s.ui?.markOut ?? null,
    selectedIds: [...(s.ui?.selection ?? [])],
    clips: Object.fromEntries(Object.entries(s.clips ?? {}).map(([id, c]: [string, any]) => [id, {
      id, type: c.type, trackId: c.trackId, name: c.name,
      from: c.display.from, to: c.display.to, assetId: c.assetId, details: c.details,
      trim: { ...c.trim }, transform: { ...(c.transform as any) },
      appliedEffects: c.appliedEffects, effectIds: c.effectIds, keyframeIds: c.keyframeIds,
    }])),
    tracks: Object.values(s.tracks ?? {}).map((t: any) => ({ id: t.id, name: t.name, type: t.type, group: t.group, order: t.order })),
    hasClipboard: getClipboard() !== null,
    hasMarkers: (s.timelineMarkers?.length ?? 0) > 0,
    canvas: { width: s.sequences?.[s.rootSequenceId]?.canvas?.width ?? 1920, height: s.sequences?.[s.rootSequenceId]?.canvas?.height ?? 1080 },
    fps: s.fps ?? 30,
    snapEnabled: true,
    guidesSnap: !!s.ui?.guides?.snapToGuides,
    workspaceId: (s.ui as any)?.workspace ?? "edit",
    savedWorkspaces: [],
    project: s,
  };
}

export function useClipAdoptionActions(
  target: Target | null,
  close: () => void,
  dispatch: (cmd: any) => void,
) {
  const [attributes, setAttributes] = useState<"paste" | "remove" | null>(null);
  const ctx = useMemo(() => contextForSelection(), [target]);

  const actions: AdoptedClipActions = {
    onPasteAttributes: () => { close(); setAttributes("paste"); },
    onRemoveAttributes: () => { close(); setAttributes("remove"); },
    onFillFrame: () => {
      const clip = target ? ctx.clips[target.clipId] : null;
      if (!clip) return;
      dispatch(scaleCommand(ctx, clip, "fill"));
      close();
    },
    onTimeInterpolation: useCallback((value: "frameSampling" | "frameBlending" | "opticalFlow") => {
      if (!target) return;
      dispatch(updateDetails(target.clipId, { timeInterpolation: value }));
      close();
    }, [target, dispatch, close]),
  };

  const adopted: AdoptedClipMenuItem[] = adoptedClipRows(actions);

  const dialogs = (
    <AttributesDialog
      title={attributes === "paste" ? "Paste Attributes" : "Remove Attributes"}
      onClose={() => setAttributes(null)}
      onConfirm={(flags: AttributeFlags) => {
        const source = getClipboard()?.[0] ?? {};
        const cmds = attributeCommands(ctx, source as any, flags, attributes === "remove");
        cmds.forEach((cmd) => dispatch(cmd));
        setAttributes(null);
        showEditorNotice(cmds.length ? `${cmds.length} attribute edit${cmds.length === 1 ? "" : "s"} applied.` : "No matching attributes to apply.");
      }}
    />
  );

  return { adopted, dialogs: attributes ? dialogs : null };
}
