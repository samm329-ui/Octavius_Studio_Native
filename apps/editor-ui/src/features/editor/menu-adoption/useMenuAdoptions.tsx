"use client";

/**
 * Connects the declarative adoption catalogue to the live editor:
 * snapshot → gates → click handlers → real engine commands → dialogs.
 */

import { useCallback, useEffect, useState } from "react";
import { nanoid } from "nanoid";
import { engineStore } from "../engine/engine-core";
import { useEngineDispatch } from "../engine/engine-provider";
import { setGuides, setPlaybackRate, setWorkspace } from "../engine/commands";
import { useSeekToTime } from "../player/native-seek";
import { getTimelineSnap, setTimelineSnap, subscribeTimelineSnap } from "./timeline-snap";
import { clearStorageError, deleteWorkspace, getWorkspace, hadStorageError, listWorkspaces, saveWorkspace } from "./workspace-storage";
import { buildEdl, buildFcpXml, downloadInterchange } from "./interchange";
import { promptEditorText, showEditorNotice } from "../editor-notice";
import { getClipboard, subscribeClipboard } from "../timeline/clip-clipboard";
import { nativePersistenceClient } from "../bridge/native-persistence-client";
import { dispatchEditorCommands } from "../bridge/dispatch-facade";
import { setPlaybackResolution } from "../player/preview-quality";
import {
  addTextClipCommands,
  clearInCommand,
  clearMarksCommands,
  clearOutCommand,
  extractCommands,
  goToGapCommand,
  interpolationCommand,
  markCommands,
  markerDraft,
  rangeFrom,
  scaleCommand,
} from "./actions";
import {
  buildAdoptionSections,
  type AdoptionContext,
  type AdoptedMenuItem,
} from "./plan";
import { AdoptionDialogs, type DialogState } from "./adoption-dialogs";

export interface AdoptedMenuItemView {
  label: string;
  shortcut?: string;
  tooltip?: string;
  disabled?: boolean;
  checked?: boolean;
  onClick?: () => void;
  submenu?: AdoptedMenuItemView[];
  separator?: boolean;
}

function readContext(): AdoptionContext {
  const s = engineStore.getState();
  const anyState = s as any;
  const seq = anyState.rootSequenceId ? anyState.sequences?.[anyState.rootSequenceId] : undefined;
  return {
    playheadMs: s.ui?.playheadTime ?? 0,
    markIn: s.ui?.markIn ?? null,
    markOut: s.ui?.markOut ?? null,
    selectedIds: [...(s.ui?.selection ?? [])],
    clips: Object.fromEntries(Object.entries(s.clips ?? {}).map(([id, c]) => [id, {
      id,
      type: c.type,
      trackId: c.trackId,
      name: c.name,
      from: c.display.from,
      to: c.display.to,
      assetId: c.assetId,
      details: c.details,
      trim: { ...c.trim },
      transform: { ...(c.transform as any) },
      appliedEffects: c.appliedEffects,
      effectIds: c.effectIds,
      keyframeIds: c.keyframeIds,
    }])),
    tracks: Object.values(s.tracks ?? {}).map((t) => ({ id: t.id, name: t.name, type: t.type, group: t.group, order: t.order, locked: t.locked })),
    hasClipboard: getClipboard() !== null,
    hasMarkers: (s.timelineMarkers?.length ?? 0) > 0,
    canvas: { width: seq?.canvas?.width ?? 1920, height: seq?.canvas?.height ?? 1080 },
    // D28: fps lives on the ROOT SEQUENCE, not on Project - reading s.fps
    // always fell back to 30 and misreported (and then wrote back) the wrong
    // frame rate in Project Settings.
    fps: seq?.fps ?? 30,
    snapEnabled: getTimelineSnap(),
    guidesSnap: !!s.ui?.guides?.snapToGuides,
    workspaceId: (s.ui as any)?.workspace ?? "edit",
    savedWorkspaces: listWorkspaces().map((w) => w.name),
    project: s,
  };
}

export interface UseMenuAdoptionsOptions {
  onSave?: () => void;
  onFind?: () => void;
  onCreateTrack?: () => void;
  onSequenceSettings?: () => void;
  /** Opens the full categorized Preferences dialog (settings/preferences-dialog). */
  onPreferences?: (category?: string) => void;
  projectName?: string;
  onProjectNameChange?: (name: string) => void;
  panelVisibility?: Record<string, boolean>;
  setPanelVisible?: (panel: string, visible: boolean) => void;
}

export function useMenuAdoptions(options: UseMenuAdoptionsOptions) {
  const dispatch = useEngineDispatch();
  const seekToTime = useSeekToTime();
  const [ctx, setCtx] = useState<AdoptionContext>(() => readContext());
  const [dialog, setDialog] = useState<DialogState>(null);

  useEffect(() => {
    const refresh = () => setCtx(readContext());
    const unsub = engineStore.subscribe(refresh);
    const unsubSnap = subscribeTimelineSnap(refresh);
    const unsubClipboard = subscribeClipboard(refresh);
    window.addEventListener("octavius-vcs-changed", refresh);
    return () => { unsub(); unsubSnap(); unsubClipboard(); window.removeEventListener("octavius-vcs-changed", refresh); };
  }, []);

  const run = useCallback(async (id: string) => {
    const clip = ctx.selectedIds[0] ? ctx.clips[ctx.selectedIds[0]] : null;
    const commands = (list: Parameters<typeof dispatch>[0][]) => list.forEach((cmd) => dispatch(cmd));
    switch (id) {
      case "file.newProject":
        setDialog({ kind: "new", variant: "project" });
        return;
      case "file.saveCopy": {
        try {
          const begun = await nativePersistenceClient.beginProjectIo("saveCopy");
          if (!begun) return;
          const saved = await nativePersistenceClient.saveCopyProject(begun.token);
          showEditorNotice(saved ? `Copy saved (${saved.bytes} bytes).` : "Save is unavailable outside the desktop app.");
        } catch (error) {
          showEditorNotice(`Save a Copy failed: ${error instanceof Error ? error.message : error}`);
        }
        return;
      }
      case "file.properties":
        if (!clip) return;
        setDialog({ kind: "properties", clipId: clip.id });
        return;
      case "export.edl":
        downloadInterchange(buildEdl(engineStore.getState()), `${(engineStore.getState() as any).name || "project"}.edl`, "text/plain");
        showEditorNotice("EDL downloaded.");
        return;
      case "export.fcpxml":
        downloadInterchange(buildFcpXml(engineStore.getState()), `${(engineStore.getState() as any).name || "project"}.fcpxml`, "application/xml");
        showEditorNotice("Final Cut Pro XML downloaded.");
        return;
      case "edit.preferences":
        options.onPreferences?.();
        return;
      case "edit.pasteInsert": {
        if (getClipboard()) dispatch({ type: "PASTE_INSERT", payload: { playheadMs: ctx.playheadMs } });
        return;
      }
      case "edit.pasteAttributes":
      case "edit.removeAttributes":
        setDialog({ kind: "attributes", title: id === "edit.pasteAttributes" ? "Paste Attributes" : "Remove Attributes", remove: id === "edit.removeAttributes" });
        return;
      case "edit.rippleDelete": {
        const range = rangeFrom(ctx);
        if (!range) return;
        const { rippleDelete } = await import("../engine/commands");
        dispatch(rippleDelete([range], { mode: "all-unlocked" }));
        return;
      }
      case "edit.selectAllMatching": {
        if (!clip) return;
        const ids = Object.values(ctx.clips).filter((c) => c.type === clip.type).map((c) => c.id);
        const { setSelection } = await import("../engine/commands");
        dispatch(setSelection(ids));
        return;
      }
      case "clip.rename": {
        if (!clip) return;
        const name = await promptEditorText("Rename clip", clip.name);
        if (name && name.trim()) dispatch({ type: "UPDATE_CLIP", payload: { clipId: clip.id, name: name.trim() } } as any);
        return;
      }
      case "clip.makeSubclip": {
        if (!clip) return;
        const name = await promptEditorText("Subclip name", `${clip.name} (Subclip)`);
        if (!name || !name.trim()) return;
        const range = rangeFrom(ctx);
        if (range) dispatch({ type: "MAKE_SUBCLIP", payload: {
          clipId: clip.id, fromMs: range.from, toMs: range.to, name: name.trim(),
        } });
        else showEditorNotice("Subclip requires a marked range inside the clip.");
        return;
      }
      case "clip.speedDuration": {
        if (!clip) return;
        setDialog({ kind: "speed", clipId: clip.id });
        return;
      }
      case "clip.interp.frameSampling":
      case "clip.interp.frameBlending":
      case "clip.interp.opticalFlow":
        if (clip) dispatch(interpolationCommand(clip, id.split(".")[2]));
        return;
      case "clip.audioGain":
        if (clip) setDialog({ kind: "gain", clipId: clip.id, initial: Number(clip.details?.volume) || 100 });
        return;
      case "clip.extractAudio": {
        if (!clip) return;
        dispatch({ type: "EXTRACT_AUDIO", payload: { clipId: clip.id } });
        return;
      }
      case "clip.scaleToFrame":
      case "clip.fitToFrame":
      case "clip.fillFrame": {
        if (!clip) return;
        const mode = id === "clip.scaleToFrame" ? "scale" : id === "clip.fitToFrame" ? "fit" : "fill";
        const cmd = scaleCommand(ctx, clip, mode);
        if (cmd) dispatch(cmd);
        return;
      }
      case "sequence.settings":
        options.onSequenceSettings?.();
        return;
      case "sequence.addEdit":
      case "sequence.addEditAll":
        if (id === "sequence.addEditAll") dispatch({ type: "ADD_EDIT_ALL", payload: { timeMs: ctx.playheadMs } });
        else if (clip) dispatch({ type: "SPLIT_CLIP", payload: { clipId: clip.id, splitTimeMs: ctx.playheadMs } });
        return;
      case "sequence.extract":
        commands(extractCommands(ctx));
        return;
      case "sequence.closeGap":
        dispatch({ type: "CLOSE_GAPS" });
        return;
      case "sequence.snap": {
        setTimelineSnap((prev) => !prev);
        showEditorNotice(getTimelineSnap() ? "Timeline snapping on." : "Timeline snapping off.");
        return;
      }
      case "sequence.applyVideoTransition":
        setDialog({ kind: "transition" });
        return;
      case "sequence.nextGap":
      case "sequence.prevGap": {
        const cmd = goToGapCommand(ctx, id === "sequence.nextGap" ? "next" : "previous");
        // PLAY-001A: gap navigation is a seek — route SET_PLAYHEAD through
        // the authoritative pathway so the paused monitor follows.
        if (cmd && cmd.type === "SET_PLAYHEAD") seekToTime(cmd.payload.timeMs);
        else if (cmd) dispatch(cmd); else showEditorNotice("There are no gaps in that direction.");
        return;
      }
      case "markers.markClip":
      case "markers.markSelection":
        commands(markCommands(ctx, id === "markers.markClip" ? "clip" : "selection"));
        return;
      case "markers.clearIn": {
        const cmd = clearInCommand(ctx); if (cmd) dispatch(cmd); return;
      }
      case "markers.clearOut": {
        const cmd = clearOutCommand(ctx); if (cmd) dispatch(cmd); return;
      }
      case "markers.gotoIn":
      case "markers.gotoOut": {
        const t = id === "markers.gotoIn" ? ctx.markIn : ctx.markOut;
        if (t != null) seekToTime(t);
        return;
      }
      case "markers.addRange": {
        const draft = markerDraft(ctx, "range", nanoid(), "Range");
        if (draft) dispatch({ type: "ADD_MARKER", payload: { marker: draft } });
        return;
      }
      case "markers.addChapter": {
        const existing = ((ctx.project as any)?.timelineMarkers ?? []).filter((m: any) => m.type === "chapter").length;
        const name = await promptEditorText("Chapter name", `Chapter ${existing + 1}`);
        if (!name || !name.trim()) return;
        const draft = markerDraft(ctx, "chapter", nanoid(), name.trim());
        if (draft) dispatch({ type: "ADD_MARKER", payload: { marker: draft } });
        return;
      }
      case "markers.clearAll":
        commands(clearMarksCommands(ctx));
        return;
      case "gfx.text":
        commands(addTextClipCommands(ctx, "text", nanoid()));
        return;
      case "gfx.captions":
        commands(addTextClipCommands(ctx, "caption", nanoid()));
        return;
      case "view.guides": {
        const guides = (engineStore.getState() as any).ui?.guides?.visible ?? false;
        dispatch(setGuides({ visible: !guides }));
        return;
      }
      case "view.snapGuides":
        dispatch(setGuides({ snapToGuides: !ctx.guidesSnap }));
        showEditorNotice(ctx.guidesSnap ? "Guide snapping off." : "Guide snapping on.");
        return;
      case "view.res.full":
      case "view.res.half":
      case "view.res.quarter":
        setPlaybackResolution(id === "view.res.full" ? "full" : id === "view.res.half" ? "half" : "quarter");
        showEditorNotice(`Playback resolution: ${id === "view.res.full" ? "Full" : id === "view.res.half" ? "1/2" : "1/4"}`);
        return;
      case "help.guide":
      case "help.requirements":
      case "help.about":
        setDialog({
          kind: "info",
          title: id === "help.guide" ? "User Guide" : id === "help.requirements" ? "System Requirements" : "About Octavius Studio",
          variant: id === "help.guide" ? "guide" : id === "help.requirements" ? "requirements" : "about",
        });
        return;
      case "workspace.save": {
        const name = await promptEditorText("Save workspace", `Workspace ${listWorkspaces().length + 1}`);
        if (!name?.trim() || !options.panelVisibility) return;
        clearStorageError();
        saveWorkspace(name.trim(), ctx.workspaceId, options.panelVisibility);
        setCtx(readContext());
        showEditorNotice(hadStorageError() ? "Workspace could not be saved (storage unavailable)." : `Workspace "${name.trim()}" saved.`);
        return;
      }
      case "workspace.reset": {
        const saved = getWorkspace(ctx.workspaceId) ?? listWorkspaces().slice(-1)[0];
        if (!saved) { showEditorNotice("No saved layout for the current workspace."); return; }
        for (const [panel, visible] of Object.entries(saved.panelVisibility)) options.setPanelVisible?.(panel, !!visible);
        dispatch(setWorkspace(saved.workspace as "edit" | "color" | "audio" | "agenting"));
        showEditorNotice(`Workspace "${saved.name}" restored.`);
        return;
      }
      default: {
        if (id.startsWith("workspace.load:")) {
          const saved = getWorkspace(id.slice("workspace.load:".length));
          if (!saved) return;
          for (const [panel, visible] of Object.entries(saved.panelVisibility)) options.setPanelVisible?.(panel, !!visible);
          dispatch(setWorkspace(saved.workspace as "edit" | "color" | "audio" | "agenting"));
          showEditorNotice(`Workspace "${saved.name}" loaded.`);
          return;
        }
        if (id.startsWith("workspace.delete:")) {
          const name = id.slice("workspace.delete:".length);
          clearStorageError();
          deleteWorkspace(name);
          setCtx(readContext());
          showEditorNotice(hadStorageError() ? "Workspace could not be deleted (storage unavailable)." : `Workspace "${name}" deleted.`);
          return;
        }
        return;
      }
    }
  }, [ctx, dispatch, options.onFind, options.onSave, options.onSequenceSettings, options.onPreferences, options.panelVisibility, options.setPanelVisible]);

  const toView = useCallback((item: AdoptedMenuItem): AdoptedMenuItemView => ({
    label: item.label,
    shortcut: item.shortcut,
    tooltip: item.tooltip,
    disabled: item.disabled,
    checked: item.checked,
    separator: item.separator,
    onClick: item.separator ? undefined : () => { void run(item.id); },
    submenu: item.submenu?.map(toView),
  }), [run]);

  const sections = buildAdoptionSections(ctx);

  const dialogs = (
    <AdoptionDialogs
      dialog={dialog}
      setDialog={setDialog}
      ctx={ctx}
      dispatch={dispatch}
      projectName={options.projectName}
      onProjectNameChange={options.onProjectNameChange}
    />
  );

  return { sections, toView, dialogs };
}

