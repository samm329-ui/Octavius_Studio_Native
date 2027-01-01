"use client";

/** Dialog host for the menu-adoption batch (kept out of the hook for line limits). */

import React from "react";
import { clearAll, setCanvas, setFps, setPlaybackRate } from "../engine/commands";
import { confirmEditor, showEditorNotice } from "../editor-notice";
import { getClipboard } from "../timeline/clip-clipboard";
import { isNativeShell } from "../bridge/native-event-bridge";
import { attributeCommands, audioGainCommand, interpolationCommand, type AttributeFlags } from "./actions";
import type { AdoptionContext } from "./plan";
import type { NewProjectDraft } from "./dialogs";
import {
  AttributesDialog,
  AudioGainDialog,
  NewProjectDialog,
  PropertiesDialog,
  SimpleInfoDialog,
  SpeedDialog,
  TransitionPickerDialog,
} from "./dialogs";
import { nanoid } from "nanoid";
import { transitionCommand } from "./actions";

export type DialogState =
  | null
  | { kind: "new"; variant: "project" | "sequence" }
  | { kind: "attributes"; title: "Paste Attributes" | "Remove Attributes"; remove: boolean }
  | { kind: "transition" }
  | { kind: "gain"; clipId: string; initial: number }
  | { kind: "speed"; clipId: string }
  | { kind: "properties"; clipId: string }
  | { kind: "info"; title: string; variant: "about" | "requirements" | "guide" };

export function AdoptionDialogs({ dialog, setDialog, ctx, dispatch, projectName, onProjectNameChange }: {
  dialog: DialogState;
  setDialog: (d: DialogState) => void;
  ctx: AdoptionContext;
  dispatch: (cmd: any) => void;
  projectName?: string;
  onProjectNameChange?: (name: string) => void;
}) {
  const close = () => setDialog(null);
  return (
    <>
      {dialog?.kind === "new" && (
        <NewProjectDialog
          onClose={close}
          onConfirm={async (draft: NewProjectDraft) => {
            const ok = await confirmEditor("Clear the current timeline and create a new one?");
            close();
            if (!ok) return;
            dispatch(clearAll());
            dispatch(setCanvas(draft.width, draft.height));
            dispatch(setFps(draft.fps));
            onProjectNameChange?.(draft.name);
            showEditorNotice(`Project created: ${draft.name}`);
          }}
        />
      )}
      {dialog?.kind === "attributes" && (
        <AttributesDialog
          title={dialog.title}
          onClose={close}
          onConfirm={(flags: AttributeFlags) => {
            const source = getClipboard()?.[0] ?? {};
            const cmds = attributeCommands(ctx, source as any, flags, dialog.remove);
            cmds.forEach((cmd) => dispatch(cmd));
            close();
            showEditorNotice(cmds.length ? `${cmds.length} attribute edit${cmds.length === 1 ? "" : "s"} applied.` : "No matching attributes to apply.");
          }}
        />
      )}
      {dialog?.kind === "transition" && (
        <TransitionPickerDialog
          onClose={close}
          onSelect={(hostKind, name) => {
            const cmd = transitionCommand(ctx, hostKind, nanoid());
            close();
            if (cmd) {
              dispatch(cmd);
              showEditorNotice(`Applied ${name}.`);
            } else showEditorNotice("Select a video or image clip with a valid edit point first.");
          }}
        />
      )}
      {dialog?.kind === "gain" && (
        <AudioGainDialog
          initial={dialog.initial}
          onClose={close}
          onConfirm={(percent) => {
            const audioClip = ctx.clips[dialog.clipId];
            if (audioClip) dispatch(audioGainCommand(audioClip, percent));
            close();
          }}
        />
      )}
      {dialog?.kind === "speed" && (() => {
        const c = ctx.clips[dialog.clipId];
        if (!c) return null;
        const rate = Number(c.details?.playbackRate) || 1;
        return (
          <SpeedDialog
            initialRate={rate}
            durationMs={(c.to - c.from) * rate}
            interpolation={String(c.details?.timeInterpolation ?? "frameSampling")}
            onClose={close}
            onConfirm={(draft) => {
              dispatch({ type: "SET_CLIP_SPEED", payload: { clipIds: [c.id], speed: draft.rate * 100 } });
              dispatch(interpolationCommand(c, draft.interpolation));
              close();
              showEditorNotice(`Speed ${Math.round(draft.rate * 100)}%.`);
            }}
          />
        );
      })()}
      {dialog?.kind === "properties" && (() => {
        const c = ctx.clips[dialog.clipId];
        if (!c) return null;
        const asset = c.assetId ? (ctx.project as any)?.mediaAssets?.[c.assetId] : undefined;
        return <PropertiesDialog clip={c} trackName={ctx.tracks.find((t) => t.id === c.trackId)?.name} asset={asset} onClose={close} />;
      })()}
      {dialog?.kind === "info" && (
        <SimpleInfoDialog title={dialog.title} kind={dialog.variant} native={isNativeShell()} onClose={close} />
      )}
    </>
  );
}
