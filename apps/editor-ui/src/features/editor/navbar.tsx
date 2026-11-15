import { useCallback, useEffect, useState, useRef } from "react";
import { Button } from "@/components/ui/button";
import { MEDIA_ACCEPT } from "@/features/editor/media/detect/accept";
import { Icons } from "@/components/shared/icons";
import {
  Popover,
  PopoverContent,
  PopoverTrigger
} from "@/components/ui/popover";
import {
  ChevronDown,
  Download,
  Pencil,
  Palette,
  AudioWaveform,
  Sparkles,
  ProportionsIcon,
  ShareIcon
} from "lucide-react";
import { Label } from "@/components/ui/label";

import { useDownloadState } from "./store/use-download-state";
import { setExportRunner } from "@/features/editor/ai/export-bridge";
import { useNativeRuntime } from "./hooks/use-native-runtime";
import { nativeExportConfig } from "./native-export/config";
import { NativeExportSetupModal } from "./native-export-setup-modal";
import DownloadProgressModal from "./download-progress-modal";
import { ConnectorExportModal } from "./connector-export-modal";
import AutosizeInput from "@/components/ui/autosize-input";
import { debounce } from "lodash";
import {
  useIsLargeScreen,
  useIsMediumScreen,
  useIsSmallScreen
} from "@/hooks/use-media-query";

import { LogoIcons } from "@/components/shared/logos";
import Link from "next/link";
import MenuBar from "./menu-bar";
import { usePanelVisibility } from "./panel-visibility-context";
import { handleFileUpload } from "@/store/upload-store";
import { dispatchEditorCommand } from "./bridge/dispatch-facade";
import { setCanvas, setRotoscopePanelOpen, setShowVideoScopes, setWorkspace } from "./engine/commands";
import { useEngineSelector } from "./engine/engine-provider";
import { useCanUndo, useCanRedo } from "./engine/engine-hooks";
import { showEditorNotice } from "./editor-notice";
import { nativePersistenceClient } from "./bridge/native-persistence-client";
import { hydrateFromNativeProject } from "./bridge/native-authority-hydrate";
import { performUndo, performRedo } from "./bridge/native-history-actions";
import { cn } from "@/lib/utils";
import { GitBranch, History as HistoryIcon, Plus as PlusIcon, Circle as CircleIcon } from "lucide-react";
import { nativeVcsClient, VcsStateReport } from "./bridge/native-vcs-client";
import HistoryWorkspaceModal from "./history/history-workspace-modal";
import SaveVersionDialog from "./history/save-version-dialog";
// Engine is single source of truth for project state


export default function Navbar({
  user,
  setProjectName,
  projectName
}: {
  user: any | null;
  setProjectName: (name: string) => void;
  projectName: string;
}) {
  const [title, setTitle] = useState(projectName);
  const isLargeScreen = useIsLargeScreen();
  const isMediumScreen = useIsMediumScreen();
  const isSmallScreen = useIsSmallScreen();
  const [connectorOpen, setConnectorOpen] = useState(false);
  const [connectorDest, setConnectorDest] = useState<"premiere" | "resolve">("premiere");
  const importFileRef = useRef<HTMLInputElement>(null);

  const { actions: downloadActions } = useDownloadState();
  const exportActionsRef = useRef(downloadActions);
  exportActionsRef.current = downloadActions;

  // VCS and Version Control State
  const [vcsState, setVcsState] = useState<VcsStateReport | null>(null);
  const [historyModalOpen, setHistoryModalOpen] = useState(false);
  const [saveVersionDialogOpen, setSaveVersionDialogOpen] = useState(false);

  const fetchVcsState = useCallback(async () => {
    try {
      const state = await nativeVcsClient.getCurrentState();
      setVcsState(state);
    } catch (e) {
      // Ignored if off-shell
    }
  }, []);

  useEffect(() => {
    void fetchVcsState();
    const interval = setInterval(() => {
      void fetchVcsState();
      void nativeVcsClient.triggerRecoverySnapshot();
    }, 5000);

    const onVcsChange = () => void fetchVcsState();
    window.addEventListener("octavius-vcs-changed", onVcsChange);

    // Ctrl+S shortcut handler for auto-save version
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "s") {
        e.preventDefault();
        void (async () => {
          try {
            const canvas =
              document.querySelector<HTMLCanvasElement>('canvas[data-scope-source="gpu"]') ??
              document.querySelector<HTMLCanvasElement>('canvas');
            let thumbnailBase64: string | undefined = undefined;
            if (canvas && canvas.width > 0 && canvas.height > 0) {
              try {
                const dataUrl = canvas.toDataURL("image/jpeg", 0.7);
                const prefix = "data:image/jpeg;base64,";
                if (dataUrl.startsWith(prefix)) thumbnailBase64 = dataUrl.slice(prefix.length);
              } catch {}
            }
            const res = await nativeVcsClient.saveVersion({ thumbnailBase64 });
            if (res) {
              showEditorNotice(
                res.is_new
                  ? `Version ${res.summary.sequence_number} saved permanently.`
                  : `Project unchanged (already at Version ${res.summary.sequence_number}).`
              );
              void fetchVcsState();
            }
          } catch (err) {
            console.error("Ctrl+S save failed:", err);
          }
        })();
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      clearInterval(interval);
      window.removeEventListener("octavius-vcs-changed", onVcsChange);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [fetchVcsState]);

  // Phase 3 cutover: in the shell Rust owns history (120 entries). Native
  // undo → hydrate Rust truth locally (LOAD_PROJECT skipHistory +
  // resetHistory + keyframe mirror + clock/audio/history refresh). A `false`
  // is an empty stack (decline — never also pop the TS stack, that would
  // double-undo); null is off-shell (web keeps engineStore). Shared with the
  // keyboard shortcuts so both entry points cannot drift apart.
  const handleUndo = useCallback(async () => {
    await performUndo();
  }, []);

  const handleRedo = useCallback(async () => {
    await performRedo();
  }, []);

  // ── Native persistence (plan V2 Phase 8) ──────────────────────────────
  // Save persists the NATIVE store (the migration authority) via the
  // persistence client. Unmirrored TS-only edits are tracked migration debt,
  // never silently merged. Off-shell the client resolves null: fall back to
  // the web behavior (localStorage autosave keeps running untouched).
  const lastSavePathRef = useRef<string | null>(null);

  const handleSaveAs = useCallback(async () => {
    try {
      const path = await nativePersistenceClient.pickProjectPath("save");
      if (!path) return; // cancelled (or off-shell: null)
      const saved = await nativePersistenceClient.saveProject(path);
      if (!saved) {
        showEditorNotice("Save is unavailable outside the desktop app.");
        return;
      }
      lastSavePathRef.current = saved.path;
      showEditorNotice(`Project saved (${saved.bytes} bytes).`);
    } catch (error) {
      console.error("[navbar] project save failed", error);
      showEditorNotice(`Save failed: ${error instanceof Error ? error.message : error}`);
    }
  }, []);

  const handleSave = useCallback(async () => {
    try {
      const path = lastSavePathRef.current ?? (await nativePersistenceClient.pickProjectPath("save"));
      if (!path) return;
      const saved = await nativePersistenceClient.saveProject(path);
      if (!saved) {
        showEditorNotice("Save is unavailable outside the desktop app.");
        return;
      }
      lastSavePathRef.current = saved.path;
      showEditorNotice(`Project saved (${saved.bytes} bytes).`);
    } catch (error) {
      console.error("[navbar] project save failed", error);
      showEditorNotice(`Save failed: ${error instanceof Error ? error.message : error}`);
    }
  }, []);

  const handleOpen = useCallback(async () => {
    try {
      const path = await nativePersistenceClient.pickProjectPath("open");
      if (!path) return;
      const project = await nativePersistenceClient.loadProject(path);
      if (!project) {
        showEditorNotice("Open is unavailable outside the desktop app.");
        return;
      }
      // Hydration is TS-LOCAL by design: octavius_project_load already swapped
      // the native store (history dropped with the previous file), and the
      // Rust reducer rejects LoadProject — a facade round-trip would be a
      // pointless IPC returning false. Shared helper: skipHistory (Open is
      // not undoable) + resetHistory + keyframe mirror + clock/audio/history.
      await hydrateFromNativeProject(project);
      lastSavePathRef.current = path;
      showEditorNotice("Project opened.");
    } catch (error) {
      console.error("[navbar] project open failed", error);
      showEditorNotice(`Open failed: ${error instanceof Error ? error.message : error}`);
    }
  }, []);

  const canUndo = useCanUndo();
  const canRedo = useCanRedo();

  const workspace = useEngineSelector((s) => s.ui?.workspace ?? "edit");
  const { panelVisibility, togglePanel, togglePanelAnimated, setPanelVisible } = usePanelVisibility();

  const handleShowScopes = () => {
    setPanelVisible("videoScopes", true);
  };

  const handleShowColor = () => {
    void dispatchEditorCommand(setWorkspace("color"));
  };

  const handleShowEdit = () => {
    void dispatchEditorCommand(setWorkspace("edit"));
  };

  const handleShowAudio = () => {
    void dispatchEditorCommand(setWorkspace("audio"));
  };

  const handleShowAgenting = () => {
    void dispatchEditorCommand(setWorkspace("agenting"));
  };

  const handleImport = useCallback(() => {
    importFileRef.current?.click();
  }, []);

  const handleExport = useCallback(async () => {
    try {
      const { routeExport } = await import("./hooks/use-native-runtime");
      await routeExport((opts: { backend: "native" }) => exportActionsRef.current.startExport(opts));
    } catch (error) {
      console.error("Export failed:", error instanceof Error ? error.message : "Unknown error");
      const { setExportState: setExportStateCmd } = await import("./engine/commands");
      void dispatchEditorCommand(setExportStateCmd({ exporting: false, exportStage: "error" }));
    }
  }, []);

  const handleConnectorExport = useCallback((dest: "premiere" | "resolve") => {
    setConnectorDest(dest);
    setConnectorOpen(true);
  }, []);

  // AI agent route to the same connector export dialog (export_connector_package tool).
  useEffect(() => {
    const onAgentConnector = (e: Event) => {
      const dest = (e as CustomEvent).detail?.destination;
      if (dest === "premiere" || dest === "resolve") handleConnectorExport(dest);
    };
    window.addEventListener("opentconnectorexport", onAgentConnector);
    return () => window.removeEventListener("opentconnectorexport", onAgentConnector);
  }, [handleConnectorExport]);

  useEffect(() => {
    setExportRunner(async (opts) => {
      try {
        const { routeExport } = await import("./hooks/use-native-runtime");
        await routeExport((o) => exportActionsRef.current.startExport(o));
        return { ok: true };
      } catch (e) {
        return { ok: false, error: String(e instanceof Error ? e.message : e) };
      }
    });
    return () => setExportRunner(null);
  }, []);

  const handleFileSelect = useCallback(
    async (e: React.ChangeEvent<HTMLInputElement>) => {
      const files = e.target.files ? Array.from(e.target.files) : [];
      if (files.length > 0) {
        await handleFileUpload(files);
      }
      if (importFileRef.current) importFileRef.current.value = "";
    },
    []
  );

  const handleCreateProject = async () => {};

  // Create a debounced function for setting the project name
  const debouncedSetProjectName = useCallback(
    debounce((name: string) => {
      console.log("Debounced setProjectName:", name);
      setProjectName(name);
    }, 2000), // 2 seconds delay
    []
  );

  // Update the debounced function whenever the title changes
  useEffect(() => {
    debouncedSetProjectName(title);
  }, [title, debouncedSetProjectName]);

  const handleTitleChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    setTitle(e.target.value);
  };

  return (
    <div
      style={{
        display: "grid",
        gridTemplateColumns: isLargeScreen ? "320px 1fr 320px" : "1fr 1fr 1fr"
      }}
      className="studio-panel pointer-events-none relative z-[200] flex h-12 items-center border-b border-[rgba(255,255,255,0.05)] px-3"
    >
      <DownloadProgressModal />

      {/* Hidden file input for Import */}
      <input
        type="file"
        ref={importFileRef}
        multiple
        accept={MEDIA_ACCEPT}
        onChange={handleFileSelect}
        className="hidden"
      />

      <div className="flex items-center gap-2">
        <div className="pointer-events-auto flex h-10 w-8 items-center justify-center rounded-md invert dark:invert-0">
          <LogoIcons.editor />
        </div>
        <div className="pointer-events-auto min-w-0 text-[14px] font-semibold tracking-[-0.01em] text-foreground">
          Octavius Studio
        </div>

        <div className=" pointer-events-auto hidden h-10 items-center px-1.5 opacity-70 2xl:flex">
          <Button
            onClick={handleUndo}
            disabled={!canUndo}
            className={cn("text-muted-foreground", !canUndo && "opacity-40 cursor-not-allowed")}
            variant="ghost"
            size="icon"
          >
            <Icons.undo width={16} />
          </Button>
          <Button
            onClick={handleRedo}
            disabled={!canRedo}
            className={cn("text-muted-foreground", !canRedo && "opacity-40 cursor-not-allowed")}
            variant="ghost"
            size="icon"
          >
            <Icons.redo width={16} />
          </Button>
        </div>
      </div>

      <div className="flex h-12 items-center gap-0 pointer-events-auto">
        <MenuBar
          onImport={handleImport}
          onUndo={handleUndo}
          onRedo={handleRedo}
          onSave={handleSave}
          onSaveAs={handleSaveAs}
          onOpen={handleOpen}
          onShowScopes={handleShowScopes}
          onShowColor={handleShowColor}
          onShowEdit={handleShowEdit}
          onShowAudio={handleShowAudio}
          onShowAgenting={handleShowAgenting}
          fileInputRef={importFileRef}
          panelVisibility={panelVisibility}
          togglePanel={togglePanelAnimated}
          activeWorkspace={workspace}
          onCreateTrack={() => {
            window.dispatchEvent(new CustomEvent("opentrackmodal"));
          }}
          onOpenRotoscope={() => {
            togglePanelAnimated("rotoscopePanel");
          }}
          onExport={handleExport}
          onConnectorExport={handleConnectorExport}
        />
        <div className="mx-2 h-5 w-px bg-border/60" />
        <div className="flex items-center rounded-md bg-card border border-border/60 p-0.5 gap-0.5">
          <button
            aria-label="Edit workspace"
            onClick={handleShowEdit}
            className={cn(
              "flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium rounded-md transition-colors",
              workspace === "edit"
                ? "bg-primary/15 text-primary"
                : "text-muted-foreground hover:text-foreground"
            )}
          >
            <Pencil className="w-3.5 h-3.5" />
            Edit
          </button>
          <button
            aria-label="Agenting workspace"
            onClick={handleShowAgenting}
            className={cn(
              "flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium rounded-md transition-colors",
              workspace === "agenting"
                ? "bg-primary/15 text-primary"
                : "text-muted-foreground hover:text-foreground"
            )}
          >
            <Sparkles className="w-3.5 h-3.5" />
            Agenting
          </button>
          <button
            aria-label="Color workspace"
            onClick={handleShowColor}
            className={cn(
              "flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium rounded-md transition-colors",
              workspace === "color"
                ? "bg-primary/15 text-primary"
                : "text-muted-foreground hover:text-foreground"
            )}
          >
            <Palette className="w-3.5 h-3.5" />
            Color
          </button>
          <button
            aria-label="Audio workspace"
            onClick={handleShowAudio}
            className={cn(
              "flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium rounded-md transition-colors",
              workspace === "audio"
                ? "bg-primary/15 text-primary"
                : "text-muted-foreground hover:text-foreground"
            )}
          >
            <AudioWaveform className="w-3.5 h-3.5" />
            Audio
          </button>
        </div>
      </div>

      <style>{`.agentx-btn{transition: background-color 150ms ease, color 150ms ease}`}</style>
      <div className="flex h-12 items-center justify-end gap-2">
        {/* VCS Status & Toolbar Controls */}
        {vcsState && (
          <div className="pointer-events-auto flex items-center gap-1.5 bg-[#17171C] border border-[#34343E] rounded-md px-2 py-1 text-xs">
            {/* Version Line Badge */}
            <div
              className="flex items-center gap-1 font-medium px-1.5 py-0.5 rounded text-[11px]"
              style={{
                color: vcsState.current_branch.color || "#4ECDC4",
                backgroundColor: `${vcsState.current_branch.color || "#4ECDC4"}15`,
              }}
            >
              <GitBranch className="h-3 w-3" />
              <span>{vcsState.current_branch.name}</span>
            </div>

            {/* Current Version Pill */}
            {vcsState.head_commit && (
              <span className="text-[11px] font-mono text-[#A0A0B0] bg-white/5 px-1.5 py-0.5 rounded">
                v{vcsState.head_commit.sequence_number}
              </span>
            )}

            {/* Saved / Unsaved Indicator */}
            <div
              className="flex items-center gap-1 text-[11px] px-1 font-medium"
              title={vcsState.is_dirty ? "Unsaved changes in timeline" : "All changes saved to version control"}
            >
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  vcsState.is_dirty ? "bg-amber-400 animate-pulse" : "bg-emerald-400"
                }`}
              />
              <span className={vcsState.is_dirty ? "text-amber-400" : "text-[#757582]"}>
                {vcsState.is_dirty ? "Unsaved" : "Saved"}
              </span>
            </div>

            <div className="h-4 w-px bg-border/60" />

            {/* Save Version CTA Button */}
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setSaveVersionDialogOpen(true)}
              className="h-6 px-2 text-[11px] text-[#C4B5FD] hover:bg-[#A78BFA]/15 hover:text-white"
            >
              <PlusIcon className="h-3 w-3 mr-1" />
              Save Version
            </Button>

            {/* History Workspace Modal Button */}
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setHistoryModalOpen(true)}
              className="h-6 px-2 text-[11px] text-white hover:bg-white/10"
            >
              <HistoryIcon className="h-3 w-3 mr-1 text-primary" />
              History
            </Button>
          </div>
        )}

        {vcsState && <div className="h-5 w-px bg-border/60" />}
        <div className=" pointer-events-auto flex h-10 items-center gap-2 rounded-md px-2">
          <Button
            variant="ghost"
            className="agentx-btn h-8 px-3.5 text-xs font-medium text-muted-foreground hover:text-foreground hover:bg-white/5 border border-border/60 rounded-md"
            onClick={() => togglePanel("aiChat")}
            title="Toggle Agent X"
          >
            Agent X
          </Button>

          <DownloadPopover />
        </div>
      </div>
      <ConnectorExportModal
        open={connectorOpen}
        onOpenChange={setConnectorOpen}
        destination={connectorDest}
      />

      {/* History Workspace Modal & Crash Recovery */}
      <HistoryWorkspaceModal
        open={historyModalOpen}
        onClose={() => setHistoryModalOpen(false)}
        onVersionSaved={fetchVcsState}
        projectName={projectName || "cartesia_audio_2026-03-23"}
      />
      <SaveVersionDialog
        open={saveVersionDialogOpen}
        onClose={() => setSaveVersionDialogOpen(false)}
        onSaved={fetchVcsState}
      />
    </div>
  );
}

const DownloadPopover = () => {
  const isMediumScreen = useIsMediumScreen();
  const { actions, exportType, exporting } = useDownloadState();
  const { state: runtimeState, check: checkRuntime } = useNativeRuntime();
  const [isExportTypeOpen, setIsExportTypeOpen] = useState(false);
  const [open, setOpen] = useState(false);
  const [showSetupModal, setShowSetupModal] = useState(false);
  const exportLockRef = useRef(false);

  const handleExport = async () => {
    if (exportLockRef.current || exporting) return;
    exportLockRef.current = true;

    try {
      const { routeExport } = await import("./hooks/use-native-runtime");
      await routeExport(
        (opts: { backend: "native" }) => actions.startExport(opts),
        () => setShowSetupModal(true),
      );
    } finally {
      exportLockRef.current = false;
    }
  };

  const handleNativeReady = () => {
    setShowSetupModal(false);
    actions.startExport({ backend: "native" });
  };

  return (
    <>
      <DownloadProgressModal />
      <NativeExportSetupModal
        open={showSetupModal}
        onOpenChange={setShowSetupModal}
        state={runtimeState}
        onDetect={checkRuntime}
        onReady={handleNativeReady}
      />
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger asChild>
          <Button
            disabled={exporting}
            className="flex h-8 gap-1.5 rounded-md border border-[rgba(27,20,48,0.4)] bg-[#A78BFA] px-4 font-semibold text-[#1B1430] hover:bg-[#B4A0FB] transition-[background-color] duration-150 disabled:opacity-50 disabled:cursor-not-allowed"
            size={isMediumScreen ? "sm" : "default"}
          >
            <span className="hidden md:block text-[13px] tracking-wide">Export</span>
          </Button>
        </PopoverTrigger>
        <PopoverContent
          align="end"
          className="bg-sidebar z-[250] flex w-60 flex-col gap-4"
        >
          <Label>Export settings</Label>

          <Popover open={isExportTypeOpen} onOpenChange={setIsExportTypeOpen}>
            <PopoverTrigger asChild>
              <Button className="w-full justify-between" variant="outline">
                <div>{exportType.toUpperCase()}</div>
                <ChevronDown width={16} />
              </Button>
            </PopoverTrigger>
            <PopoverContent className="bg-background z-[251] w-[--radix-popover-trigger-width] px-2 py-2">
              <div
                className="flex h-7 items-center rounded-sm px-3 text-sm hover:cursor-pointer hover:bg-zinc-800"
                onClick={() => {
                  actions.setExportType("mp4");
                  setIsExportTypeOpen(false);
                }}
              >
                MP4
              </div>
              <div
                className="flex h-7 items-center rounded-sm px-3 text-sm hover:cursor-pointer hover:bg-zinc-800"
                onClick={() => {
                  actions.setExportType("json");
                  setIsExportTypeOpen(false);
                }}
              >
                JSON
              </div>
            </PopoverContent>
          </Popover>

          <div>
            <Button onClick={handleExport} disabled={exporting} className="w-full">
              Export
            </Button>
          </div>
        </PopoverContent>
      </Popover>
    </>
  );
};

interface ResizeOptionProps {
  label: string;
  icon: string;
  value: ResizeValue;
  description: string;
}

interface ResizeValue {
  width: number;
  height: number;
  name: string;
}

const RESIZE_OPTIONS: ResizeOptionProps[] = [
  {
    label: "16:9",
    icon: "landscape",
    description: "YouTube ads",
    value: {
      width: 1920,
      height: 1080,
      name: "16:9"
    }
  },
  {
    label: "9:16",
    icon: "portrait",
    description: "TikTok, YouTube Shorts",
    value: {
      width: 1080,
      height: 1920,
      name: "9:16"
    }
  },
  {
    label: "1:1",
    icon: "square",
    description: "Instagram, Facebook posts",
    value: {
      width: 1080,
      height: 1080,
      name: "1:1"
    }
  }
];

const ResizeVideo = () => {
  const handleResize = (options: ResizeValue) => {
    void dispatchEditorCommand(setCanvas(options.width, options.height));
  };
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button className="z-10 h-7 gap-2" variant="outline" size={"sm"}>
          <ProportionsIcon className="h-4 w-4" />
          <div>Resize</div>
        </Button>
      </PopoverTrigger>
      <PopoverContent className="z-[250] w-60 px-2.5 py-3">
        <div className="text-sm">
          {RESIZE_OPTIONS.map((option, index) => (
            <ResizeOption
              key={index}
              label={option.label}
              icon={option.icon}
              value={option.value}
              handleResize={handleResize}
              description={option.description}
            />
          ))}
        </div>
      </PopoverContent>
    </Popover>
  );
};

const ResizeOption = ({
  label,
  icon,
  value,
  description,
  handleResize
}: ResizeOptionProps & { handleResize: (payload: ResizeValue) => void }) => {
  const Icon = Icons[icon as "text"];
  return (
    <div
      onClick={() => handleResize(value)}
      className="flex cursor-pointer items-center rounded-md p-2 hover:bg-zinc-50/10"
    >
      <div className="w-8 text-muted-foreground">
        <Icon size={20} />
      </div>
      <div>
        <div>{label}</div>
        <div className="text-xs text-muted-foreground">{description}</div>
      </div>
    </div>
  );
};


