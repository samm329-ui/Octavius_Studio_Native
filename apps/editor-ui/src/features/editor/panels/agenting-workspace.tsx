"use client";

/**
 * agenting-workspace.tsx — Dedicated AI-driven Agenting Workspace for Octavius Studio
 *
 * Layout Structure:
 * - Left: Agent X panel (full vertical height) with header, instruction area,
 *         action cards, quick action pills, activity stream, and persistent composer.
 * - Center-Top: Preview Monitor (video canvas, aspect ratio dropdown, playback transport).
 * - Top-Right: Effect Control Panel (vertically aligned with Preview Monitor ONLY,
 *              independently scrollable, exact existing EffectControlsPanel).
 * - Bottom: Existing Editing Timeline (toolbar + timeline, spanning the full width
 *           underneath Preview Monitor and Effect Control Panel).
 *
 * All state, selection, timeline, preview, commands, and effect systems are shared
 * with Edit, Color, and Audio workspaces. No separate engines are created.
 */

import React, { useState, useCallback, useRef, useEffect } from "react";
import {
  ResizableHandle,
  ResizablePanel,
  ResizablePanelGroup,
} from "@/components/ui/resizable";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
} from "@/components/ui/dropdown-menu";
import { ScrollArea } from "@/components/ui/scroll-area";
import { MarkdownRenderer } from "@/components/ui/markdown-renderer";
import { cn } from "@/lib/utils";
import {
  ChevronRight,
  ChevronDown,
  Loader2,
  SlidersHorizontal,
  Sparkles,
  Scissors,
  Volume2,
  Captions,
  Palette,
  Wand2,
  ArrowUp,
  Square,
  MoreVertical,
  RotateCcw,
  Smartphone,
  Monitor,
  SquareDashed,
  Layers,
  Settings,
} from "lucide-react";

import { useEngineDispatch, useEngineSelector } from "../engine/engine-provider";
import {
  selectActiveClip,
  selectSelection,
  selectCanvasSize,
} from "../engine/selectors";
import { setCanvas } from "../engine/commands";
import { dispatchEditorCommand } from "../bridge/dispatch-facade";
import type { SceneRef } from "../scene/scene.types";
import Scene from "../scene";
import CropModal from "../crop-modal/crop-modal";
import MediaToolbar from "../media-toolbar";
import EditingToolbar from "../editing-toolbar";
import Timeline from "../timeline";
import {
  EffectControlsEmptyState,
  VerticalTimelineMeter,
} from "../layout/sidebar-panels";
import EffectControlsPanel from "./effect-controls-panel";

// Agent X runtime & UI components
import { useAgentChat } from "../ai/hooks/use-agent-chat";
import { useAIStore } from "../ai/store/ai-store";
import { AISettingsDialog } from "../ai/ui/ai-settings-dialog";
import { ToolApprovalCard } from "../ai/ui/tool-approval-card";
import { describePendingAction } from "../ai/tools/approval-describe";
import { extractApprovals, toLegacyMessages } from "../ai/ui/message-mapper";
import { isAgentBusy } from "../ai/ui/agent-busy";
import {
  AgentXMarkIcon,
  CheckIcon,
  CloseXIcon,
} from "../ai/ui/agent-icons";
import { MediaSearchPanel } from "@/features/media-search/components/MediaSearchPanel";
import { WebSearchPanel } from "../ai/ui/web-search-panel";
import { parseSlashCommand, SLASH_COMMAND_NAMES } from "../ai/slash-commands";
import { executeEditorTool, getEditorTool, isToolApprovalRequired } from "../ai/tools/run-tool";
import { performUndo, performRedo } from "../bridge/native-history-actions";

// ── Aspect Ratio Presets ───────────────────────────────────────────────────
interface AspectPreset {
  label: string;
  sub: string;
  width: number;
  height: number;
  icon: React.ComponentType<{ className?: string }>;
}

const ASPECT_PRESETS: AspectPreset[] = [
  { label: "9:16", sub: "TikTok, Reels, Shorts", width: 1080, height: 1920, icon: Smartphone },
  { label: "16:9", sub: "YouTube, Landscape", width: 1920, height: 1080, icon: Monitor },
  { label: "1:1", sub: "Instagram Square", width: 1080, height: 1080, icon: SquareDashed },
  { label: "4:5", sub: "Instagram Portrait", width: 1080, height: 1350, icon: Smartphone },
  { label: "21:9", sub: "Cinematic Ultrawide", width: 2560, height: 1080, icon: Monitor },
];

function getClosestAspectLabel(width: number, height: number): string {
  if (!width || !height) return "16:9";
  const ratio = width / height;
  if (Math.abs(ratio - 9 / 16) < 0.05) return "9:16";
  if (Math.abs(ratio - 16 / 9) < 0.05) return "16:9";
  if (Math.abs(ratio - 1) < 0.05) return "1:1";
  if (Math.abs(ratio - 4 / 5) < 0.05) return "4:5";
  if (Math.abs(ratio - 21 / 9) < 0.05) return "21:9";
  return `${width}:${height}`;
}

// ── Agent Actions Configuration (from reference image) ─────────────────────
interface AgentActionDef {
  id: string;
  title: string;
  subtitle: string;
  icon: React.ComponentType<{ className?: string }>;
  prompt: string;
}

const AGENT_ACTIONS: AgentActionDef[] = [
  {
    id: "edit-video",
    title: "Edit My Video",
    subtitle: "Trim, cut, and enhance automatically",
    icon: Scissors,
    prompt: "Trim, cut, and enhance the video automatically based on the timeline content.",
  },
  {
    id: "improve-audio",
    title: "Improve Audio",
    subtitle: "Remove noise, balance, and make it clear",
    icon: Volume2,
    prompt: "Clean up audio, remove background noise, balance levels, and improve dialogue clarity.",
  },
  {
    id: "add-captions",
    title: "Add Captions",
    subtitle: "Generate accurate subtitles",
    icon: Captions,
    prompt: "Generate and add accurate subtitle captions to the timeline.",
  },
  {
    id: "color-looks",
    title: "Color & Looks",
    subtitle: "Apply a cinematic look",
    icon: Palette,
    prompt: "Apply a cinematic color grade with balanced contrast, saturation, and rich tones.",
  },
  {
    id: "enhance-quality",
    title: "Enhance Quality",
    subtitle: "Upscale, stabilize, and improve clarity",
    icon: Wand2,
    prompt: "Enhance video quality, stabilize footage, and optimize visual clarity.",
  },
];

// Quick Action Pills
const QUICK_ACTIONS = [
  { label: "Remove silence", prompt: "Analyze the audio and remove silence from the timeline." },
  { label: "Make it shorter", prompt: "Make the video shorter by trimming dead space and pauses." },
  { label: "Add background music", prompt: "Find and add suitable background music to the timeline." },
  { label: "Cinematic look", prompt: "Apply a cinematic color grade and contrast to the video." },
];

const TOOL_LABELS: Record<string, string> = {
  get_project_summary: "Reading project",
  get_media_assets: "Reading media",
  search_clips: "Searching clips",
  get_clip: "Reading clip",
  get_track: "Reading track",
  create_folder: "Creating folder",
  rename_folder: "Renaming folder",
  move_media_to_folder: "Organizing media",
  import_media: "Importing media",
  remove_media: "Removing media",
  add_to_timeline: "Adding clip",
  trim_clip: "Trimming clip",
  split_clip: "Splitting clip",
  move_clip: "Moving clip",
  delete_clip: "Deleting clip",
  transcribe_media: "Transcribing audio",
  analyze_silence: "Analyzing silence",
  remove_silence: "Removing silence",
  apply_effect: "Applying effect",
  get_available_effects: "Listing effects",
  remove_effect: "Removing effect",
  add_text: "Adding text",
  update_text: "Editing text",
  update_clip_properties: "Updating clip",
  add_marker: "Adding marker",
  remove_marker: "Removing marker",
  list_markers: "Listing markers",
  apply_transition: "Applying transition",
  update_transition: "Updating transition",
  remove_transition: "Removing transition",
  list_transitions: "Listing transitions",
  search_media: "Searching media",
  get_media_details: "Reading media details",
  preview_media: "Checking preview",
  download_and_import: "Importing media",
};

function humanTool(tool: string): string {
  return (
    TOOL_LABELS[tool] ??
    tool
      .replace(/_/g, " ")
      .replace(/^(get|set|do|run)\s+/i, "")
      .replace(/\b\w/g, (c) => c.toUpperCase())
  );
}

// ============================================================================
// MAIN AGENTING WORKSPACE COMPONENT
// ============================================================================

export default function AgentingWorkspace({
  sceneRef,
}: {
  sceneRef: React.RefObject<SceneRef | null>;
}) {
  const canvasSize = useEngineSelector(selectCanvasSize);
  const currentAspect = getClosestAspectLabel(canvasSize.width, canvasSize.height);

  const selection = useEngineSelector(selectSelection);
  const clip = useEngineSelector(selectActiveClip);
  const allClips = useEngineSelector((s: any) => s.clips ?? {});
  const activeClip = clip ?? (selection.length > 0 ? allClips[selection[0]] ?? null : null);
  const hasClipSelected = Boolean(activeClip);

  // Meter listener for timeline
  const [waveformMeterVisible, setWaveformMeterVisible] = useState(false);
  useEffect(() => {
    const h = (e: CustomEvent) => setWaveformMeterVisible(Boolean(e.detail));
    window.addEventListener("timeline-waveform-toggle", h as EventListener);
    return () => window.removeEventListener("timeline-waveform-toggle", h as EventListener);
  }, []);

  const handleSelectAspect = useCallback((w: number, h: number) => {
    void dispatchEditorCommand(setCanvas(w, h));
  }, []);

  return (
    <div className="flex-1 min-h-0 w-full h-full flex flex-col bg-background select-none overflow-hidden">
      <ResizablePanelGroup
        direction="horizontal"
        className="flex-1 min-h-0 w-full"
        onLayout={() => window.dispatchEvent(new Event("editor-panel-layout"))}
      >
        {/* ── LEFT SECTION: Agent X (spans full workspace height) ────────── */}
        <ResizablePanel
          id="agenting-left-agentx"
          order={1}
          defaultSize={27}
          minSize={22}
          maxSize={38}
          className="min-w-[320px] max-w-[540px] flex flex-col min-h-0"
        >
          <AgentXLeftSection />
        </ResizablePanel>

        <ResizableHandle className="w-1.5 bg-border/40 hover:bg-primary/50 transition-colors" />

        {/* ── CENTER & RIGHT SECTIONS: Top Row (Preview + Effects) & Bottom Row (Timeline) ── */}
        <ResizablePanel
          id="agenting-main-area"
          order={2}
          defaultSize={73}
          minSize={50}
          className="flex-1 min-h-0 flex flex-col min-w-0"
        >
          <ResizablePanelGroup
            direction="vertical"
            className="flex-1 min-h-0 w-full"
            onLayout={() => window.dispatchEvent(new Event("editor-panel-layout"))}
          >
            {/* ── UPPER ROW: Preview Monitor (Center) + Effect Control (Right) ── */}
            <ResizablePanel
              id="agenting-top-row"
              order={1}
              defaultSize={58}
              minSize={30}
              maxSize={80}
              className="min-h-0 min-w-0"
            >
              <ResizablePanelGroup
                direction="horizontal"
                className="h-full min-h-0 w-full"
                onLayout={() => window.dispatchEvent(new Event("editor-panel-layout"))}
              >
                {/* Center-Top: Preview Monitor */}
                <ResizablePanel
                  id="agenting-preview-panel"
                  order={1}
                  defaultSize={70}
                  minSize={35}
                  className="min-h-0 min-w-0 p-1"
                >
                  <div className="studio-panel relative flex flex-col w-full h-full min-h-0 overflow-hidden rounded-2xl bg-[#090A0F] border border-border/40 shadow-inner">
                    {/* Preview Monitor Header */}
                    <div className="flex items-center justify-between px-3.5 py-2 border-b border-border/40 bg-[#0E1017]/80 backdrop-blur z-20 shrink-0">
                      <div className="flex items-center gap-2">
                        <span className="text-[12px] font-semibold text-foreground/90 tracking-wide">
                          Preview
                        </span>
                        <span className="text-[10px] font-mono text-muted-foreground/60 px-1.5 py-0.5 rounded bg-white/[0.04]">
                          {canvasSize.width} × {canvasSize.height}
                        </span>
                      </div>

                      {/* Aspect Ratio Selector Dropdown */}
                      <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                          <button
                            type="button"
                            className="flex items-center gap-1.5 px-2.5 py-1 rounded-md text-[11px] font-medium text-foreground/90 bg-white/[0.04] hover:bg-white/[0.08] border border-white/[0.08] transition-colors"
                            title="Change Canvas Aspect Ratio"
                          >
                            <Smartphone className="w-3 h-3 text-primary" />
                            <span>{currentAspect}</span>
                            <ChevronDown className="w-3 h-3 opacity-60 ml-0.5" />
                          </button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent
                          align="end"
                          className="w-56 bg-[#12131C] border-border/70 text-foreground z-50 p-1 shadow-2xl rounded-xl"
                        >
                          <div className="px-2.5 py-1.5 text-[11px] font-semibold text-muted-foreground">
                            Canvas Aspect Ratio
                          </div>
                          <DropdownMenuSeparator className="bg-border/40" />
                          {ASPECT_PRESETS.map((preset) => {
                            const isMatch =
                              preset.width === canvasSize.width &&
                              preset.height === canvasSize.height;
                            const IconComp = preset.icon;
                            return (
                              <DropdownMenuItem
                                key={preset.label}
                                onClick={() => handleSelectAspect(preset.width, preset.height)}
                                className={cn(
                                  "flex items-center justify-between px-2.5 py-1.5 text-xs rounded-lg cursor-pointer",
                                  isMatch
                                    ? "bg-primary/20 text-primary font-medium"
                                    : "hover:bg-white/[0.06] text-foreground/80"
                                )}
                              >
                                <div className="flex items-center gap-2">
                                  <IconComp className="w-3.5 h-3.5 text-muted-foreground" />
                                  <div>
                                    <div className="leading-tight">{preset.label}</div>
                                    <div className="text-[10px] text-muted-foreground leading-tight">
                                      {preset.sub}
                                    </div>
                                  </div>
                                </div>
                                <span className="text-[10px] font-mono text-muted-foreground/60">
                                  {preset.width}x{preset.height}
                                </span>
                              </DropdownMenuItem>
                            );
                          })}
                        </DropdownMenuContent>
                      </DropdownMenu>
                    </div>

                    {/* Preview Surface Stage */}
                    <div className="flex-1 relative overflow-hidden w-full h-full min-h-0">
                      <CropModal />
                      <Scene ref={sceneRef} />
                    </div>
                  </div>
                </ResizablePanel>

                <ResizableHandle className="w-1.5 bg-border/40 hover:bg-primary/50 transition-colors" />

                {/* Right: Effect Control Panel (Vertically aligned with Preview ONLY) */}
                <ResizablePanel
                  id="agenting-effects-panel"
                  order={2}
                  defaultSize={30}
                  minSize={20}
                  maxSize={50}
                  className="min-h-0 min-w-0 p-1"
                >
                  <div className="studio-panel flex flex-col w-full h-full min-h-0 overflow-hidden rounded-2xl bg-[#0B0C11] border border-border/40 shadow-inner">
                    {/* Header */}
                    <div className="flex items-center justify-between px-3.5 py-2.5 border-b border-border/40 bg-[#0E1017]/90 shrink-0">
                      <div className="flex items-center gap-2">
                        <SlidersHorizontal className="w-3.5 h-3.5 text-primary" />
                        <span className="text-[12px] font-semibold text-foreground/90 tracking-wide">
                          Effect Control
                        </span>
                      </div>
                      {hasClipSelected && (
                        <span className="text-[10px] font-medium px-2 py-0.5 rounded-full bg-primary/15 text-primary border border-primary/25 truncate max-w-[140px]">
                          {activeClip?.name ?? (activeClip?.type ? `${activeClip.type} clip` : "Selected")}
                        </span>
                      )}
                    </div>

                    {/* Independently Scrollable Inspector */}
                    <div className="flex-1 min-h-0 overflow-y-auto">
                      {hasClipSelected ? (
                        <EffectControlsPanel />
                      ) : (
                        <EffectControlsEmptyState />
                      )}
                    </div>
                  </div>
                </ResizablePanel>
              </ResizablePanelGroup>
            </ResizablePanel>

            <ResizableHandle className="h-1.5 bg-border/40 hover:bg-primary/50 transition-colors" />

            {/* ── LOWER ROW: Editing Timeline (spans full width under Preview & Effects) ── */}
            <ResizablePanel
              id="agenting-timeline-panel"
              order={2}
              defaultSize={42}
              minSize={20}
              className="min-h-0 min-w-0 p-1 pt-0"
            >
              <div className="w-full h-full flex flex-col overflow-hidden min-h-0 rounded-2xl studio-panel-muted border border-border/40 bg-[#090A0F]">
                {/* Timeline Media Toolbar */}
                <MediaToolbar />

                {/* Timeline Editing Canvas */}
                <div className="flex-1 min-h-0 flex overflow-hidden">
                  <EditingToolbar className="flex-none" />
                  {waveformMeterVisible && <VerticalTimelineMeter />}
                  <div className="flex-1 min-h-0 border-r border-border/40 relative overflow-hidden">
                    <Timeline />
                    <div className="absolute right-0 top-0 bottom-0 w-1.5 bg-border/60 cursor-col-resize hover:bg-primary/50 transition-colors z-50" />
                  </div>
                </div>
              </div>
            </ResizablePanel>
          </ResizablePanelGroup>
        </ResizablePanel>
      </ResizablePanelGroup>
    </div>
  );
}

// ============================================================================
// AGENT X LEFT PANEL COMPONENT
// ============================================================================

function AgentXLeftSection() {
  const {
    messages,
    sendMessage,
    addToolApprovalResponse,
    status,
    hasConnection,
    stop,
    stopRun,
    setMessages,
  } = useAgentChat() as ReturnType<typeof useAgentChat> & {
    stopRun?: () => void;
    setMessages?: (fn: any) => void;
  };

  const connection = useAIStore((s) => s.connection);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [inputText, setInputText] = useState("");
  const [forceCardsView, setForceCardsView] = useState(false);
  const bottomRef = useRef<HTMLDivElement>(null);

  const isBusy = isAgentBusy({ run: null, status });
  const approvals = extractApprovals(messages ?? []);
  const legacyMessages = toLegacyMessages(messages ?? []);
  const hasMessages = legacyMessages.length > 0;

  // Auto-scroll to bottom of conversation
  useEffect(() => {
    if (hasMessages && !forceCardsView) {
      bottomRef.current?.scrollIntoView({ behavior: "smooth" });
    }
  }, [hasMessages, legacyMessages, forceCardsView]);

  const handleSendPrompt = (textToSend?: string) => {
    const text = (textToSend ?? inputText).trim();
    if (!text) return;

    if (!hasConnection) {
      setSettingsOpen(true);
      return;
    }

    setForceCardsView(false);
    if (!textToSend) setInputText("");

    // Check for slash commands
    const slash = parseSlashCommand(text);
    if (slash) {
      if (slash.kind === "engine") {
        if (slash.op === "undo") void performUndo();
        else void performRedo();
        return;
      }
      if (slash.kind === "tool") {
        const tool = getEditorTool(slash.name);
        if (tool) {
          void executeEditorTool(slash.name, slash.args, { managed: true });
          return;
        }
      }
    }

    sendMessage({ text });
  };

  const handleResetChat = () => {
    try {
      if (typeof setMessages === "function") {
        setMessages(() => []);
      }
    } catch {
      // fallback
    }
    setForceCardsView(true);
  };

  return (
    <div className="flex flex-col h-full w-full min-h-0 bg-[#0E0F16] border-r border-border/40 select-none">
      {/* ── A. Header ──────────────────────────────────────────────────────── */}
      <div className="flex items-center justify-between px-4 py-3.5 border-b border-border/40 shrink-0 bg-[#12131C]/60 backdrop-blur">
        <div className="flex items-center gap-2.5">
          <div className="w-8 h-8 rounded-lg bg-gradient-to-br from-primary/30 to-primary/10 border border-primary/40 flex items-center justify-center text-primary">
            <AgentXMarkIcon size={18} className="text-[#C4B5FD]" />
          </div>
          <div>
            <div className="flex items-center gap-1.5">
              <span className="text-[13px] font-bold text-foreground tracking-tight">
                Agent X
              </span>
              <span className="text-[9px] font-bold uppercase tracking-wider px-1.5 py-0.5 rounded-full bg-primary/20 text-[#D4BEFF] border border-primary/30 leading-none">
                Beta
              </span>
            </div>
            <div className="text-[10px] text-muted-foreground/80 leading-none mt-0.5">
              AI video editing assistant
            </div>
          </div>
        </div>

        {/* Top Header Actions */}
        <div className="flex items-center gap-1">
          {hasMessages && (
            <button
              type="button"
              onClick={() => setForceCardsView((v) => !v)}
              className="px-2 py-1 text-[11px] font-medium rounded-md text-muted-foreground hover:text-foreground hover:bg-white/[0.06] transition-colors"
              title={forceCardsView ? "View Conversation" : "View Quick Action Cards"}
            >
              {forceCardsView ? "Chat" : "Actions"}
            </button>
          )}

          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <button
                type="button"
                className="w-7 h-7 flex items-center justify-center rounded-lg text-muted-foreground hover:text-foreground hover:bg-white/[0.06] transition-colors"
              >
                <MoreVertical className="w-4 h-4" />
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent
              align="end"
              className="w-48 bg-[#141520] border-border/70 text-foreground z-50 p-1 rounded-xl shadow-xl"
            >
              <DropdownMenuItem
                onClick={() => setSettingsOpen(true)}
                className="flex items-center gap-2 text-xs py-1.5 px-2.5 cursor-pointer rounded-lg"
              >
                <Settings className="w-3.5 h-3.5 text-muted-foreground" />
                <span>Configure AI Provider</span>
              </DropdownMenuItem>
              {hasMessages && (
                <>
                  <DropdownMenuSeparator className="bg-border/40" />
                  <DropdownMenuItem
                    onClick={handleResetChat}
                    className="flex items-center gap-2 text-xs py-1.5 px-2.5 cursor-pointer rounded-lg text-destructive focus:text-destructive"
                  >
                    <RotateCcw className="w-3.5 h-3.5" />
                    <span>Start New Task</span>
                  </DropdownMenuItem>
                </>
              )}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>

      {/* Provider notice banner if not connected */}
      {!hasConnection && (
        <div className="mx-3 mt-2.5 p-2.5 rounded-xl border border-amber-500/25 bg-amber-500/10 flex items-center justify-between gap-2 shrink-0">
          <div className="text-[11px] text-amber-200 leading-tight">
            Configure an AI provider to enable Agent X
          </div>
          <button
            type="button"
            onClick={() => setSettingsOpen(true)}
            className="px-2 py-1 text-[10px] font-semibold rounded-md bg-primary text-primary-foreground hover:bg-primary/90 shrink-0"
          >
            Connect
          </button>
        </div>
      )}

      {/* ── B, C, D: Main Scrollable Content Area ─────────────────────────── */}
      <ScrollArea className="flex-1 min-h-0 px-3.5 py-3">
        {!hasMessages || forceCardsView ? (
          <div className="space-y-4 pb-2">
            {/* Instruction Area Heading */}
            <div className="pt-1">
              <h2 className="text-[20px] font-bold text-foreground leading-[1.25] tracking-tight">
                What would you like to do with{" "}
                <span className="text-[#C4B5FD] underline decoration-primary/40 decoration-wavy decoration-1 underline-offset-4">
                  your video?
                </span>
              </h2>
              <p className="text-[11.5px] text-muted-foreground/90 mt-1 leading-relaxed">
                Describe your changes or choose a quick action to get started.
              </p>
            </div>

            {/* C. Existing Agent Action Cards */}
            <div className="space-y-2">
              {AGENT_ACTIONS.map((action) => {
                const IconComp = action.icon;
                return (
                  <button
                    key={action.id}
                    type="button"
                    onClick={() => handleSendPrompt(action.prompt)}
                    className="w-full flex items-center justify-between p-3 rounded-xl bg-[#13141E]/90 hover:bg-[#1A1C2A] border border-white/[0.06] hover:border-primary/45 transition-colors duration-150 group text-left cursor-pointer"
                  >
                    <div className="flex items-center gap-3 min-w-0 pr-2">
                      <div className="w-8 h-8 rounded-lg bg-white/[0.04] group-hover:bg-primary/15 border border-white/[0.06] group-hover:border-primary/30 flex items-center justify-center shrink-0 transition-colors">
                        <IconComp className="w-4 h-4 text-muted-foreground group-hover:text-primary transition-colors" />
                      </div>
                      <div className="min-w-0">
                        <div className="text-[12.5px] font-semibold text-foreground/90 group-hover:text-foreground transition-colors leading-snug">
                          {action.title}
                        </div>
                        <div className="text-[11px] text-muted-foreground leading-tight truncate">
                          {action.subtitle}
                        </div>
                      </div>
                    </div>
                    <ChevronRight className="w-4 h-4 text-muted-foreground/50 group-hover:text-primary group-hover:translate-x-0.5 transition-transform shrink-0" />
                  </button>
                );
              })}
            </div>

            {/* D. Quick Action Pills */}
            <div className="pt-1">
              <div className="text-[11.5px] font-semibold text-foreground/80 mb-2 tracking-tight">
                Quick Actions
              </div>
              <div className="grid grid-cols-2 gap-2">
                {QUICK_ACTIONS.map((item) => (
                  <button
                    key={item.label}
                    type="button"
                    onClick={() => handleSendPrompt(item.prompt)}
                    className="px-3 py-2 text-[11px] font-medium text-foreground/80 hover:text-foreground rounded-xl border border-white/[0.08] bg-[#13141E]/60 hover:bg-white/[0.06] hover:border-primary/40 transition-colors text-center truncate cursor-pointer shadow-sm"
                  >
                    {item.label}
                  </button>
                ))}
              </div>
            </div>
          </div>
        ) : (
          /* F. Agent Activity and Results Stream */
          <div className="space-y-3.5 pb-2">
            {legacyMessages.map((m) =>
              m.role === "user" ? (
                <div key={m.id} className="space-y-1">
                  <div className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
                    You
                  </div>
                  <div className="text-[12.5px] leading-relaxed text-[#F4F2FA] bg-white/[0.04] border border-white/[0.06] p-2.5 rounded-xl whitespace-pre-wrap">
                    {m.content}
                  </div>
                </div>
              ) : (
                <div key={m.id} className="space-y-2">
                  <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-wider text-primary">
                    <Sparkles className="w-3 h-3" />
                    <span>Agent X</span>
                  </div>
                  <div className="text-[12px] leading-relaxed text-[#D7D7DD] space-y-2 bg-[#12131C] border border-white/[0.06] p-3 rounded-xl shadow-sm">
                    {m.parts?.map((p: any, idx: number) => {
                      if (p.type === "text" && p.text?.trim()) {
                        return (
                          <div key={idx} className="prose prose-invert max-w-none text-[12px]">
                            <MarkdownRenderer>{p.text}</MarkdownRenderer>
                          </div>
                        );
                      }
                      if (p.type === "reasoning" && p.reasoning?.trim()) {
                        return (
                          <details
                            key={idx}
                            className="rounded-lg border border-white/[0.08] bg-white/[0.02] px-2.5 py-1 text-[11px] text-muted-foreground"
                          >
                            <summary className="cursor-pointer font-medium hover:text-foreground">
                              Thinking Process
                            </summary>
                            <div className="mt-1 text-[10.5px] text-[#A5A1B5] whitespace-pre-wrap">
                              {p.reasoning}
                            </div>
                          </details>
                        );
                      }
                      if (p.type === "tool-invocation") {
                        const inv = p.toolInvocation;
                        if (inv?.toolName === "search_media") {
                          return <MediaSearchPanel key={idx} runId={inv?.toolCallId ?? `media-${idx}`} />;
                        }
                        if (inv?.toolName === "web_search") {
                          return <WebSearchPanel key={idx} invocation={inv} />;
                        }
                        return <ToolActivityItem key={idx} invocation={inv} />;
                      }
                      return null;
                    })}
                  </div>
                </div>
              )
            )}

            {isBusy && (
              <div className="flex items-center gap-2 px-3 py-2 text-[11px] text-muted-foreground rounded-xl bg-white/[0.02] border border-white/[0.04]">
                <Loader2 className="h-3.5 w-3.5 animate-spin text-primary" />
                <span>Agent X is processing edits…</span>
              </div>
            )}

            <div ref={bottomRef} />
          </div>
        )}
      </ScrollArea>

      {/* Tool Approvals Bar (if required) */}
      {approvals.length > 0 && (
        <div className="p-3 border-t border-border/40 bg-[#10111A] shrink-0 space-y-2">
          {approvals.map((a) => (
            <ToolApprovalCard
              key={a.toolCallId}
              toolName={a.toolName}
              args={a.args}
              description={describePendingAction(a.toolName, a.args)}
              onApprove={() => addToolApprovalResponse({ id: a.approvalId, approved: true })}
              onDeny={() => addToolApprovalResponse({ id: a.approvalId, approved: false })}
            />
          ))}
        </div>
      )}

      {/* ── E. Persistent Prompt Composer (Reference image bottom composer) ── */}
      <div className="p-3 border-t border-border/40 bg-[#0C0D14] shrink-0">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            handleSendPrompt();
          }}
          className="relative flex items-end rounded-2xl bg-[#141520] border border-white/[0.08] focus-within:border-primary/50 transition-colors p-2 gap-2 shadow-inner"
        >
          <textarea
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                handleSendPrompt();
              }
            }}
            placeholder={'Tell Agent X what to do...\ne.g., "Clean up audio and add captions"'}
            rows={2}
            className="w-full bg-transparent text-[12px] text-foreground placeholder:text-muted-foreground/60 resize-none outline-none leading-relaxed py-0.5 px-1"
          />

          {isBusy ? (
            <button
              type="button"
              onClick={() => {
                try {
                  const fn = stopRun ?? stop;
                  fn?.();
                } catch {
                  // ignored
                }
              }}
              title="Stop Agent X"
              className="w-8 h-8 rounded-xl bg-red-500/20 text-red-400 hover:bg-red-500/30 border border-red-500/30 flex items-center justify-center shrink-0 transition-colors cursor-pointer"
            >
              <Square className="w-3.5 h-3.5 fill-current" />
            </button>
          ) : (
            <button
              type="submit"
              disabled={!inputText.trim()}
              title="Send to Agent X"
              className={cn(
                "w-8 h-8 rounded-xl flex items-center justify-center shrink-0 transition-colors duration-150 cursor-pointer",
                inputText.trim()
                  ? "bg-[#A78BFA] hover:bg-[#B4A0FB] text-[#1B1430]"
                  : "bg-white/[0.06] text-muted-foreground/40 cursor-not-allowed"
              )}
            >
              <ArrowUp className="w-4 h-4 stroke-[2.5]" />
            </button>
          )}
        </form>
      </div>

      <AISettingsDialog open={settingsOpen} onOpenChange={setSettingsOpen} />
    </div>
  );
}

// ── Tool Activity Subcomponent ─────────────────────────────────────────────
function ToolActivityItem({ invocation }: { invocation: any }) {
  const name = humanTool(invocation?.toolName ?? "");
  const done = invocation?.state === "result";
  const cancelled = done && invocation?.result?.__cancelled;

  return (
    <div className="flex items-center gap-2 py-1 text-[11px] text-muted-foreground border-t border-white/[0.04] first:border-none">
      {cancelled ? (
        <>
          <CloseXIcon size={12} className="text-red-400 shrink-0" />
          <span className="line-through text-muted-foreground/60">{name} cancelled</span>
        </>
      ) : done ? (
        <>
          <CheckIcon size={13} className="text-emerald-400 shrink-0" />
          <span className="text-foreground/80">{name} complete</span>
        </>
      ) : (
        <>
          <Loader2 className="w-3 h-3 animate-spin text-primary shrink-0" />
          <span className="text-foreground/90 font-medium">{name}…</span>
        </>
      )}
    </div>
  );
}
