"use client";

import React from "react";
import { cn } from "@/lib/utils";
import {
  Pencil,
  Palette,
  AudioWaveform,
  Sparkles,
  Maximize2,
  Sliders,
} from "lucide-react";
import { dispatchEditorCommand } from "../../bridge/dispatch-facade";
import { setWorkspace } from "../../engine/commands";
import { useEngineSelector } from "../../engine/engine-provider";
import { audioEditorStore } from "./audio-editor-store";

/** Shared rail button: flat, icon-only, 2px accent edge on the active workspace. */
function RailButton({
  active,
  onClick,
  title,
  children,
}: {
  active?: boolean;
  onClick?: () => void;
  title: string;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      title={title}
      aria-pressed={active ?? undefined}
      aria-label={title}
      className={cn(
        "relative w-9 h-9 rounded-md flex items-center justify-center transition-colors duration-150 outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60",
        active
          ? "text-[#A78BFA] bg-[rgba(167,139,250,0.12)]"
          : "text-[#858A99] hover:text-[#E7E8EF] hover:bg-white/[0.04]",
      )}
    >
      {active && (
        <span
          aria-hidden
          className="absolute left-[-8px] top-1/2 -translate-y-1/2 w-[2px] h-5 rounded-full bg-[#A78BFA]"
        />
      )}
      {children}
    </button>
  );
}

export function NavRail() {
  const workspace = useEngineSelector((s: any) => s.ui?.workspace ?? "edit");

  const openEffectsLibrary = () => {
    audioEditorStore.setBrowserTab("effects");
    void dispatchEditorCommand(setWorkspace("audio"));
  };

  return (
    <div className="w-12 flex-none flex flex-col items-center justify-between py-3 border-r border-[#1F212C] bg-[#101116] select-none z-10">
      {/* Workspace switching */}
      <div className="flex flex-col items-center gap-1.5 w-full px-1.5">
        <RailButton active={workspace === "edit"} onClick={() => void dispatchEditorCommand(setWorkspace("edit"))} title="Edit workspace">
          <Pencil className="w-4 h-4" strokeWidth={1.75} />
        </RailButton>
        <RailButton active={workspace === "agenting"} onClick={() => void dispatchEditorCommand(setWorkspace("agenting"))} title="Agenting workspace">
          <Sparkles className="w-4 h-4" strokeWidth={1.75} />
        </RailButton>
        <RailButton active={workspace === "color"} onClick={() => void dispatchEditorCommand(setWorkspace("color"))} title="Color workspace">
          <Palette className="w-4 h-4" strokeWidth={1.75} />
        </RailButton>
        <RailButton active={workspace === "audio"} onClick={() => void dispatchEditorCommand(setWorkspace("audio"))} title="Audio workspace">
          <AudioWaveform className="w-4 h-4" strokeWidth={1.75} />
        </RailButton>
        <RailButton onClick={openEffectsLibrary} title="Audio effects library">
          <Sliders className="w-4 h-4" strokeWidth={1.75} />
        </RailButton>
      </div>

      {/* Global actions */}
      <div className="flex flex-col items-center gap-1.5 w-full px-1.5">
        <RailButton
          onClick={() => {
            if (!document.fullscreenElement) {
              document.documentElement.requestFullscreen?.();
            } else {
              document.exitFullscreen?.();
            }
          }}
          title="Toggle fullscreen"
        >
          <Maximize2 className="w-4 h-4" strokeWidth={1.75} />
        </RailButton>
      </div>
    </div>
  );
}
