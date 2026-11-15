"use client";

import React from "react";
import { cn } from "@/lib/utils";
import {
  Pencil,
  Palette,
  AudioWaveform,
  Captions,
  Sparkles,
  Settings,
  HelpCircle,
  Maximize2,
} from "lucide-react";
import { dispatchEditorCommand } from "../../bridge/dispatch-facade";
import { setWorkspace } from "../../engine/commands";
import { useEngineSelector } from "../../engine/engine-provider";

export function NavRail() {
  const workspace = useEngineSelector((s: any) => s.ui?.workspace ?? "edit");

  return (
    <div className="w-12 flex-none flex flex-col items-center justify-between py-3 border-r border-border/40 bg-[#0C0E14] select-none z-10">
      {/* Top Workspace Switching Icons */}
      <div className="flex flex-col items-center gap-2 w-full">
        <button
          onClick={() => void dispatchEditorCommand(setWorkspace("edit"))}
          title="Edit Workspace"
          className={cn(
            "w-9 h-9 rounded-lg flex items-center justify-center transition-colors",
            workspace === "edit"
              ? "bg-[#A78BFA]/20 text-[#A78BFA] border border-[#A78BFA]/40 shadow-[0_0_10px_rgba(155,115,255,0.25)]"
              : "text-muted-foreground hover:text-foreground hover:bg-white/5"
          )}
        >
          <Pencil className="w-4 h-4" />
        </button>

        <button
          onClick={() => void dispatchEditorCommand(setWorkspace("agenting"))}
          title="Agenting Workspace"
          className={cn(
            "w-9 h-9 rounded-lg flex items-center justify-center transition-colors",
            workspace === "agenting"
              ? "bg-[#A78BFA]/20 text-[#A78BFA] border border-[#A78BFA]/40 shadow-[0_0_10px_rgba(155,115,255,0.25)]"
              : "text-muted-foreground hover:text-foreground hover:bg-white/5"
          )}
        >
          <Sparkles className="w-4 h-4" />
        </button>

        <button
          onClick={() => void dispatchEditorCommand(setWorkspace("color"))}
          title="Color Workspace"
          className={cn(
            "w-9 h-9 rounded-lg flex items-center justify-center transition-colors",
            workspace === "color"
              ? "bg-[#A78BFA]/20 text-[#A78BFA] border border-[#A78BFA]/40 shadow-[0_0_10px_rgba(155,115,255,0.25)]"
              : "text-muted-foreground hover:text-foreground hover:bg-white/5"
          )}
        >
          <Palette className="w-4 h-4" />
        </button>

        <button
          onClick={() => void dispatchEditorCommand(setWorkspace("audio"))}
          title="Audio Workspace"
          className={cn(
            "w-9 h-9 rounded-lg flex items-center justify-center transition-colors",
            workspace === "audio"
              ? "bg-[#A78BFA]/20 text-[#A78BFA] border border-[#A78BFA]/40 shadow-[0_0_10px_rgba(155,115,255,0.25)]"
              : "text-muted-foreground hover:text-foreground hover:bg-white/5"
          )}
        >
          <AudioWaveform className="w-4 h-4" />
        </button>

        <button
          title="Captions"
          className="w-9 h-9 rounded-lg flex items-center justify-center text-muted-foreground/60 hover:text-foreground hover:bg-white/5 transition-colors"
        >
          <Captions className="w-4 h-4" />
        </button>

        <button
          title="Effects"
          className="w-9 h-9 rounded-lg flex items-center justify-center text-muted-foreground/60 hover:text-foreground hover:bg-white/5 transition-colors"
        >
          <Sparkles className="w-4 h-4" />
        </button>
      </div>

      {/* Bottom Global Actions */}
      <div className="flex flex-col items-center gap-2 w-full">
        <button
          title="Audio Settings"
          className="w-9 h-9 rounded-lg flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5 transition-colors"
        >
          <Settings className="w-4 h-4" />
        </button>
        <button
          title="Help & Shortcuts"
          className="w-9 h-9 rounded-lg flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5 transition-colors"
        >
          <HelpCircle className="w-4 h-4" />
        </button>
        <button
          onClick={() => {
            if (!document.fullscreenElement) {
              document.documentElement.requestFullscreen?.();
            } else {
              document.exitFullscreen?.();
            }
          }}
          title="Toggle Fullscreen"
          className="w-9 h-9 rounded-lg flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5 transition-colors"
        >
          <Maximize2 className="w-4 h-4" />
        </button>
      </div>
    </div>
  );
}
