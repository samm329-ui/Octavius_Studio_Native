"use client";

import React, { useCallback, useEffect } from "react";
import { cn } from "@/lib/utils";
import {
  MousePointer2,
  Scissors,
  ArrowRightLeft,
  List,
  Pen,
  Square,
  Hand,
  Type,
  Trash2,
} from "lucide-react";
import { useEngineDispatch, useEngineSelector } from "./engine/engine-provider";
import { getToolCursor } from "./utils/cursors";
import { deleteClips, removeTransition, setTool as setToolCommand } from "./engine/commands";
import { firstSelectedClipId, guardedSplitClip } from "./engine/split-guard";
import { createTrack, type Clip } from "./engine/engine-core";
import { addTrack, addClip, selectClip } from "./engine/commands";
import { selectOrderedTracks, selectAllClips, selectTrackClips, selectPlayheadTime, selectScroll, selectClipAtPlayhead } from "./engine/selectors";
import { engineStore } from "./engine/engine-core";
import { nanoid } from "./engine/engine-core";

export type EditorTool =
  | "select"
  | "trackSelect"
  | "rippleEdit"
  | "razor"
  | "pen"
  | "rectangle"
  | "hand"
  | "text";

interface ToolButtonProps {
  id: EditorTool;
  icon: React.ReactNode;
  label: string;
  shortcut: string;
  cursor: string;
}

const tools: ToolButtonProps[] = [
  { id: "select", icon: <MousePointer2 className="w-4 h-4" />, label: "Selection Tool", shortcut: "V", cursor: getToolCursor("select") },
  { id: "trackSelect", icon: <List className="w-4 h-4" />, label: "Track Select Forward", shortcut: "A", cursor: getToolCursor("trackSelect") },
  { id: "rippleEdit", icon: <ArrowRightLeft className="w-4 h-4" />, label: "Ripple Edit Tool", shortcut: "B", cursor: getToolCursor("rippleEdit") },
  { id: "razor", icon: <Scissors className="w-4 h-4" />, label: "Razor Tool", shortcut: "C", cursor: getToolCursor("razor") },
  { id: "pen", icon: <Pen className="w-4 h-4" />, label: "Pen Tool", shortcut: "P", cursor: getToolCursor("pen") },
  { id: "rectangle", icon: <Square className="w-4 h-4" />, label: "Rectangle Tool", shortcut: "R", cursor: getToolCursor("rectangle") },
  { id: "hand", icon: <Hand className="w-4 h-4" />, label: "Hand Tool", shortcut: "H", cursor: getToolCursor("hand") },
  { id: "text", icon: <Type className="w-4 h-4" />, label: "Text Tool", shortcut: "T", cursor: getToolCursor("text") },
];

const toolRows = [
  tools.slice(0, 4),
  tools.slice(4, 8),
];

interface EditingToolbarProps {
  className?: string;
}

export function EditingToolbar({ className }: EditingToolbarProps) {
  const engineDispatch = useEngineDispatch();
  const activeTool = useEngineSelector((state) => state.ui?.activeTool ?? "select");
  const selection = useEngineSelector((state) => state.ui?.selection ?? []);
  const playheadTime = useEngineSelector((state) => state.ui?.playheadTime ?? 0);

  const setTool = useCallback((tool: EditorTool) => {
    engineDispatch(setToolCommand(tool));
  }, [engineDispatch]);

  const selectionLength = selection.length;

  const doSplit = useCallback(() => {
    const state = engineStore.getState();
    const clipId = firstSelectedClipId(selection, state.clips) ?? selectClipAtPlayhead(state)?.id;
    const cmd = guardedSplitClip(state.clips, clipId, playheadTime);
    if (cmd) engineDispatch(cmd);
  }, [selection, playheadTime, engineDispatch]);

  const doSplitAtPlayhead = useCallback(() => {
    const state = engineStore.getState();
    const clipId =
      firstSelectedClipId(state.ui?.selection, state.clips) ?? selectClipAtPlayhead(state)?.id;
    const cmd = guardedSplitClip(state.clips, clipId, playheadTime);
    if (cmd) engineDispatch(cmd);
  }, [playheadTime, engineDispatch]);

  const doDelete = useCallback(() => {
    if (selectionLength === 0) return;
    // Split selection into clip IDs and transition IDs.
    const transitions = engineStore.getState().transitions;
    const clipIds: string[] = [];
    for (const id of selection) {
      if (transitions[id]) {
        const removeCmd = removeTransition(id);
        // Lock 1: engineDispatch IS the facade — native routing included.
        engineDispatch(removeCmd);
      } else {
        clipIds.push(id);
      }
    }
    if (clipIds.length > 0) {
      engineDispatch(deleteClips(clipIds));
    }
  }, [selectionLength, selection, engineDispatch]);

  const doAddText = useCallback(() => {
    const state = engineStore.getState();
    const ordered = selectOrderedTracks(state);
    const textTracks = ordered.filter(t => t.type === "text");

    let track;
    let startMs = 0;

    if (textTracks.length > 0) {
      let bestTrack = textTracks[0];
      let maxEndMs = 0;

      for (const t of textTracks) {
        const trackClips = Object.values(state.clips).filter(c => c?.trackId === t.id);
        if (trackClips.length > 0) {
          const lastEnd = Math.max(...trackClips.map(c => c.display.to));
          if (lastEnd > maxEndMs) {
            maxEndMs = lastEnd;
            bestTrack = t;
          }
        } else if (maxEndMs === 0) {
          bestTrack = t;
        }
      }

      track = bestTrack;
      const trackClips = Object.values(state.clips).filter(c => c?.trackId === track!.id);
      startMs = trackClips.length > 0 ? Math.max(...trackClips.map(c => c.display.to)) : 0;
    } else {
      track = createTrack("text", { name: "T1", order: ordered.length });
      engineDispatch(addTrack(track));
    }

    const clipId = nanoid();
    const clip: Clip = {
      id: clipId, trackId: track.id, type: "text", name: "Text",
      display: { from: startMs, to: startMs + 5000 },
      trim: { from: 0, to: 5000 },
      transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
      details: { text: "New Text", fontSize: 80, color: "#ffffff", fontFamily: "Inter", textAlign: "center" },
      appliedEffects: [], effectIds: [], keyframeIds: [],
    };
    engineDispatch(addClip(clip, track.id));
    engineDispatch(selectClip(clipId));
  }, [engineDispatch]);

  const handleToolClick = useCallback((toolId: EditorTool) => {
    setTool(toolId);

    if (toolId === "text") {
      doAddText();
    }
  }, [setTool, doAddText]);

  // Apply cursor to the document body based on the active tool.
  // data-tool is also set on <body> so CSS can scope styles/overrides.
  useEffect(() => {
    const tool = tools.find(t => t.id === activeTool);
    const cursorValue = tool?.cursor ?? "default";
    document.body.style.cursor = cursorValue;
    document.body.setAttribute("data-tool", activeTool);
    return () => {
      document.body.style.cursor = "";
      document.body.removeAttribute("data-tool");
    };
  }, [activeTool]);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;

      const key = e.key.toLowerCase();
      const ctrlOrCmd = e.ctrlKey || e.metaKey;

      if (!ctrlOrCmd) {
        switch (key) {
          case "v": setTool("select"); break;
          case "a": setTool("trackSelect"); break;
          case "b": setTool("rippleEdit"); break;
          case "c":
            if (activeTool === "razor") {
              doSplitAtPlayhead();
            } else {
              setTool("razor");
            }
            break;
          case "p": setTool("pen"); break;
          case "r": setTool("rectangle"); break;
          case "h": setTool("hand"); break;
          case "t": doAddText(); break;
          case "delete":
          case "backspace":
            if (selectionLength > 0) doDelete();
            break;
        }
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [setTool, selectionLength, doSplitAtPlayhead, doDelete, doAddText, activeTool]);

return (
    <div className={cn("flex flex-col py-2 px-0.5 bg-[#141419] border-r border-[#2E2E37] w-11 flex-none", className)}>
      <div className="flex flex-col gap-1 h-full items-center">
        {tools.map((tool, i) => (
          <React.Fragment key={tool.id}>
            {(i === 4 || i === 6) && <div aria-hidden="true" className="h-px w-5 bg-white/10 my-0.5" />}
            <button
              onClick={() => handleToolClick(tool.id)}
              aria-label={`${tool.label} (${tool.shortcut})`}
              className={cn(
                "w-8 h-8 flex items-center justify-center rounded-lg transition-[color,background-color,border-color] duration-150",
              activeTool === tool.id
                ? "bg-[#292932] text-foreground ring-1 ring-[rgba(167,139,250,0.4)]"
                : "text-[#9A9AA3] hover:text-foreground hover:bg-[rgba(255,255,255,0.04)]"
            )}
            title={`${tool.label} (${tool.shortcut})`}
          >
            {tool.icon}
          </button>
          </React.Fragment>
        ))}
      </div>
    </div>
  );
}

export default EditingToolbar;
