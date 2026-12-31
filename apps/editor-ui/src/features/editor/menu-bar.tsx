"use client";

/**
 * Premiere Pro-style Menu Bar
 * ───────────────────────────
 * File · Edit · Clip · Sequence · Markers · Graphics & Titles · View · Window · Help
 * Each menu shows all features; unavailable ones are greyed out with tooltip.
 * Right-click on any menu header opens its dropdown.
 */

import { useState, useRef, useEffect, useCallback } from "react";
import { usePreviewOcclusion } from "./player/native-preview-occlusion";
import { createPortal } from "react-dom";
import { cn } from "@/lib/utils";
import { ChevronRight, ZoomIn, ZoomOut, Check } from "lucide-react";
import { engineStore } from "./engine/engine-core";
import { EditorNoticeHost, showEditorNotice, promptEditorText } from "./editor-notice";
import { useShortcut } from "./hooks/use-shortcuts";
import { KeyboardShortcutsDialog } from "./layout/keyboard-shortcuts-dialog";
import {
  PreferencesDialog,
  ProjectSettingsDialog,
  SequenceSettingsDialog,
} from "./settings";
import {
  closeBrowserWorkspace,
  isBrowserWorkspaceVisible,
  restoreBrowserWorkspace,
  useBrowserWorkspaceMinimized,
  useBrowserWorkspaceOpen,
  useBrowserWorkspaceVisible,
} from "@/features/browser-agent/workspace-visibility";
import type { PanelVisibility } from "./panel-visibility-context";
import {
  useEngineDispatch,
} from "./engine/engine-provider";
import {
  setClipLabel,
  linkClips,
  unlinkClips,
  setRotoscopePanelOpen,
  splitClip,
  cloneClip,
  setSelection,
  clearSelection,
  setMarkIn,
  setMarkOut,
  clearMarks,
  setZoom,
  removeTrack,
  deleteClips,
  removeTransition,
} from "./engine/commands";
import { setClipboard, getClipboard, hasClipboard } from "./timeline/clip-clipboard";
import { nanoid } from "./engine/engine-core";
import type { Clip, EditorCommand } from "./engine/engine-core";
import { nativeContentRouter } from "./bridge/native-content-driver";
import { driveNativeTransport } from "./player/native-transport-driver";
import { driveNativeAudio } from "./player/native-audio-driver";
import { nativePersistenceClient } from "./bridge/native-persistence-client";
import { hydrateFromNativeProject } from "./bridge/native-authority-hydrate";
import { isNativeShell } from "./bridge/native-event-bridge";
import { LABEL_NAME_TO_KEY } from "./timeline/clip-context-menu";
import {
  goToNextMarker,
  goToPreviousMarker,
  deleteSelectedMarker,
} from "./panels/timeline-markers";
import { selectDuration, selectSelection, selectAllClips, selectPlayheadTime } from "./engine/selectors";
import { mergeAdoptedMenus } from "./menu-adoption/plan";
import { useMenuAdoptions } from "./menu-adoption/useMenuAdoptions";

interface MenuItem {
  label?: string;
  icon?: React.ReactNode;
  shortcut?: string;
  disabled?: boolean;
  tooltip?: string;
  onClick?: () => void;
  submenu?: MenuItem[];
  separator?: boolean;
  checked?: boolean;
}

interface MenuDropdownProps {
  label: string;
  items: MenuItem[];
  isOpen: boolean;
  /** True when any menu is currently open — hover only switches between menus then. */
  anyMenuOpen?: boolean;
  onToggle: () => void;
  onClose: () => void;
  onRightClick?: (e: React.MouseEvent) => void;
}

const MenuDropdown: React.FC<MenuDropdownProps> = ({ label, items, isOpen, anyMenuOpen, onToggle, onClose, onRightClick }) => {
  const ref = useRef<HTMLDivElement>(null);
  const menuSurface = usePreviewOcclusion<HTMLDivElement>(isOpen);

  useEffect(() => {
    if (!isOpen) return;
    const handler = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, [isOpen, onClose]);

  const handleContextMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    onRightClick?.(e);
  }, [onRightClick]);

  return (
    <div ref={ref} className="relative">
      <button
        data-genie-dock={label === "Window" ? "window" : undefined}
        onClick={onToggle}
        onContextMenu={handleContextMenu}
        onMouseEnter={() => {
          if (!isOpen && anyMenuOpen) onToggle();
        }}
        className={cn(
          "flex h-8 items-center px-3 text-[13px] whitespace-nowrap rounded-md transition-colors select-none pointer-events-auto focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/25",
          isOpen ? "bg-white/10 text-white" : "text-muted-foreground hover:bg-white/5 hover:text-foreground"
        )}
      >
        {label}
      </button>
      {isOpen && (
        <div ref={menuSurface} className="absolute left-0 top-full z-[10000] mt-0.5 min-w-[260px] bg-popover border border-border rounded-md shadow-2xl py-1 animate-in fade-in duration-100 pointer-events-auto">
          {items.map((item, i) => (
            <div key={i}>
              {item.separator && <div className="my-1 border-t border-border/40" />}
              <MenuItemRow item={item} onClose={onClose} />
            </div>
          ))}
        </div>
      )}
    </div>
  );
};

const MenuItemRow: React.FC<{ item: MenuItem; onClose?: () => void }> = ({ item, onClose }) => {
  const [subOpen, setSubOpen] = useState(false);
  const submenuSurface = usePreviewOcclusion<HTMLDivElement>(subOpen);
  const hasSub = item.submenu && item.submenu.length > 0;
  const ref = useRef<HTMLDivElement>(null);

  const handleClick = useCallback(() => {
    if (item.disabled) return;
    if (hasSub) {
      setSubOpen((v) => !v);
      return;
    }
    if (item.onClick) item.onClick();
    // Keep toggle items (checked) open so you can flip multiple panels without reopening
    if (onClose && item.checked === undefined) queueMicrotask(() => onClose());
  }, [item, hasSub, onClose]);

  if (item.disabled) {
    return (
      <div
        className="flex items-center justify-between px-3 py-1.5 text-xs text-muted-foreground/40 cursor-not-allowed select-none group relative"
        title={item.tooltip || "Currently not available"}
      >
        <div className="flex items-center gap-2">
          {item.icon && <span className="w-3.5 h-3.5 flex-shrink-0">{item.icon}</span>}
          <span>{item.label}</span>
        </div>
        <div className="flex items-center gap-3">
          {item.checked !== undefined && (
            <span className="flex w-3 items-center justify-center">{item.checked ? <Check className="h-3 w-3 text-primary" strokeWidth={2.2} aria-hidden /> : null}</span>
          )}
          {item.shortcut && <span className="text-[10px] font-mono">{item.shortcut}</span>}
        </div>
        <div className="absolute left-full top-0 ml-1 hidden group-hover:block z-[10001] bg-popover border border-border rounded px-2 py-1 text-[10px] text-muted-foreground whitespace-nowrap shadow-lg pointer-events-auto">
          {item.tooltip || "Currently not available"}
        </div>
      </div>
    );
  }

  return (
    <div
      ref={ref}
      title={item.tooltip}
      className={cn(
        "flex items-center justify-between px-3 py-1.5 text-xs cursor-pointer select-none transition-colors relative",
        subOpen ? "bg-primary text-primary-foreground" : "text-foreground hover:bg-white/10 hover:text-white"
      )}
      onClick={handleClick}
      onMouseEnter={() => hasSub && setSubOpen(true)}
      onMouseLeave={() => setSubOpen(false)}
    >
      <div className="flex items-center gap-2">
        {item.icon && <span className="w-3.5 h-3.5 flex-shrink-0">{item.icon}</span>}
        <span>{item.label}</span>
      </div>
      <div className="flex items-center gap-3">
        {item.checked !== undefined && (
          <span className="flex w-3 items-center justify-center">{item.checked ? <Check className="h-3 w-3 text-primary" strokeWidth={2.2} aria-hidden /> : null}</span>
        )}
        {item.shortcut && <span className="text-[10px] font-mono opacity-60">{item.shortcut}</span>}
        {hasSub && (
          <>
            <ChevronRight className="w-3 h-3 opacity-60" />
            {subOpen && (
              <div ref={submenuSurface} className="absolute left-full top-0 z-[10000] min-w-[220px] bg-popover border border-border rounded-md shadow-2xl py-1 animate-in fade-in duration-100 pointer-events-auto">
                {item.submenu!.map((sub, j) => (
                  <div key={j}>
                    {sub.separator && <div className="my-1 border-t border-border/40" />}
                    <MenuItemRow item={sub} onClose={onClose} />
                  </div>
                ))}
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
};

// ─── Menu Definitions ─────────────────────────────────────────────────────────

const na = "Currently not available";

export function getMenuItems(
  onImport?: () => void,
  onUndo?: () => void,
  onRedo?: () => void,
  onShowScopes?: () => void,
  onShowColor?: () => void,
  onShowEdit?: () => void,
  panelVisibility?: PanelVisibility,
  togglePanel?: (panel: any) => void,
  activeWorkspace?: string,
  onCreateTrack?: () => void,
  onOpenRotoscope?: () => void,
  onExport?: () => void,
  onConnectorExport?: (dest: "premiere" | "resolve") => void,
  onSave?: () => void,
  onSaveAs?: () => void,
  onOpen?: () => void,
  clipActions?: {
    activeClipId: string | null;
    selectedIds: string[];
    isClipEnabled: boolean;
    isClipLinked: boolean;
    canLink: boolean;
    onRename: () => void;
    onUnlink: () => void;
    onLink: () => void;
    onSpeedDuration: () => void;
    // Phase 5: `onRestoreUnrendered` is gone with the WebM segment cache.
    onToggleEnable: () => void;
    onLabel: (color: string) => void;
    onRotoscope: () => void;
  },
  editActions?: {
    hasActiveClip: boolean;
    hasSelection: boolean;
    hasClipboard: boolean;
    onCut: () => void;
    onCopy: () => void;
    onPaste: () => void;
    onClear: () => void;
    onDuplicate: () => void;
    onSelectAll: () => void;
    onDeselectAll: () => void;
    onFind: () => void;
    onMarkIn: () => void;
    onMarkOut: () => void;
    onClearMarks: () => void;
  },
  markerActions?: {
    onAddMarker: () => void;
    onClearSelected: () => void;
    onClearAll: () => void;
    onNextMarker: () => void;
    onPreviousMarker: () => void;
    onEditMarker: () => void;
    hasSelectedMarker: boolean;
    hasAnyMarkers: boolean;
  },
  viewActions?: {
    onZoomIn: () => void;
    onZoomOut: () => void;
    onZoomFit: () => void;
    onZoom100: () => void;
    showRulers: boolean;
    showGuides?: boolean;
    snapToGuides?: boolean;
    onToggleRulers: () => void;
    onToggleGuides?: () => void;
    onToggleSnapGuides?: () => void;
    onFullScreen: () => void;
  },
  sequenceActions?: {
    onAddTrack: () => void;
    onDeleteTrack: () => void;
    /**
     * Add Edit / Add Edit to All Tracks rows live in the adopted Sequence
     * section, so these two have no base producer. Declared optional so the
     * real `sequenceActions` object (which intentionally omits them) still
     * satisfies the contract.
     */
    onAddEdit?: () => void;
    onAddAllEdits?: () => void;
    hasSelection?: boolean;
    hasAnyClips: boolean;
    hasAnyTracks: boolean;
  },
  openShortcutsDialog?: () => void,
  onShowAudio?: () => void,
  onShowAgenting?: () => void,
  onSequenceSettings?: () => void,
  onProjectSettings?: () => void,
  onPreferences?: (category?: string) => void,
  canUndo?: boolean,
  canRedo?: boolean,
): Record<string, MenuItem[]> {
  return {
    File: [
      // Anchor row only: the adopted New submenu (Project…/Sequence…) replaces this at merge time.
      { label: "New", submenu: [] },
      { separator: true },
      { label: "Open Project…", shortcut: "Ctrl+O", onClick: onOpen },
      { separator: true },
      { label: "Save", shortcut: "Ctrl+S", onClick: onSave },
      { label: "Save As…", onClick: onSaveAs },
      { separator: true },
      { label: "Import…", shortcut: "Ctrl+I", onClick: onImport },
      { label: "Export", submenu: [
        { label: "Media…", shortcut: "Ctrl+M", onClick: onExport },
        // The full export workspace lives at its own route so the inspector,
        // preview and queue fit a post-production layout instead of a popover.
        { label: "Export Workspace…", onClick: () => window.location.assign("/export") },
        { separator: true },
        { label: "Octavius → Premiere Pro…", onClick: () => onConnectorExport?.("premiere") },
        { label: "Octavius → DaVinci Resolve…", onClick: () => onConnectorExport?.("resolve") },
      ]},
      { separator: true },
      { label: "Get Media File Properties", disabled: true, tooltip: na },
      { label: "Project Settings…", onClick: onProjectSettings },
    ],
    Edit: [
      { label: "Undo", shortcut: "Ctrl+Z", onClick: onUndo, disabled: canUndo === false, tooltip: canUndo === false ? "Nothing to undo" : undefined },
      { label: "Redo", shortcut: "Ctrl+Shift+Z", onClick: onRedo, disabled: canRedo === false, tooltip: canRedo === false ? "Nothing to redo" : undefined },
      { separator: true },
      {
        label: "Cut",
        shortcut: "Ctrl+X",
        onClick: editActions?.onCut,
        disabled: !editActions?.hasActiveClip,
        tooltip: !editActions?.hasActiveClip ? na : undefined,
      },
      {
        label: "Copy",
        shortcut: "Ctrl+C",
        onClick: editActions?.onCopy,
        disabled: !editActions?.hasActiveClip,
        tooltip: !editActions?.hasActiveClip ? na : undefined,
      },
      {
        label: "Paste",
        shortcut: "Ctrl+V",
        onClick: editActions?.onPaste,
        disabled: !editActions?.hasClipboard,
        tooltip: !editActions?.hasClipboard ? "Copy or cut a clip first" : undefined,
      },
      {
        label: "Clear",
        shortcut: "Delete",
        onClick: editActions?.onClear,
        disabled: !editActions?.hasSelection,
        tooltip: !editActions?.hasSelection ? na : undefined,
      },
      { separator: true },
      {
        label: "Duplicate",
        shortcut: "Ctrl+Shift+/",
        onClick: editActions?.onDuplicate,
        disabled: !editActions?.hasActiveClip,
        tooltip: !editActions?.hasActiveClip ? na : undefined,
      },
      {
        label: "Select All",
        shortcut: "Ctrl+A",
        onClick: editActions?.onSelectAll,
        disabled: !editActions,
        tooltip: !editActions ? na : undefined,
      },
      {
        label: "Deselect All",
        shortcut: "Ctrl+Shift+A",
        onClick: editActions?.onDeselectAll,
        disabled: !editActions?.hasSelection,
        tooltip: !editActions?.hasSelection ? na : undefined,
      },
      { separator: true },
      {
        label: "Mark In",
        shortcut: "Shift+I",
        onClick: editActions?.onMarkIn,
        disabled: !editActions,
        tooltip: !editActions ? na : undefined,
      },
      {
        label: "Mark Out",
        shortcut: "Shift+O",
        onClick: editActions?.onMarkOut,
        disabled: !editActions,
        tooltip: !editActions ? na : undefined,
      },
      {
        label: "Clear In and Out",
        shortcut: "Shift+P",
        onClick: editActions?.onClearMarks,
        disabled: !editActions,
        tooltip: !editActions ? na : undefined,
      },
      { separator: true },
      { label: "Find", shortcut: "Ctrl+F", onClick: editActions?.onFind },
      { label: "Preferences", submenu: [
        { label: "General…", onClick: () => onPreferences?.("General") },
        { label: "Appearance…", onClick: () => onPreferences?.("Appearance") },
        { label: "Audio…", onClick: () => onPreferences?.("Audio") },
        { label: "Playback…", onClick: () => onPreferences?.("Playback") },
        { label: "Timeline…", onClick: () => onPreferences?.("Timeline") },
        { label: "Media…", onClick: () => onPreferences?.("Media") },
        { label: "Memory…", onClick: () => onPreferences?.("Memory") },
        { label: "Graphics…", onClick: () => onPreferences?.("Graphics") },
        { label: "Keyboard…", onClick: () => onPreferences?.("Keyboard") },
        { label: "Labels…", onClick: () => onPreferences?.("Labels") },
      ]},
    ],
    Clip: [
      {
        label: "Unlink",
        shortcut: "Ctrl+Shift+L",
        onClick: clipActions?.onUnlink,
        disabled: !clipActions?.isClipLinked || !clipActions?.activeClipId,
        tooltip: !clipActions?.activeClipId ? na : (!clipActions?.isClipLinked ? "Clip is not linked" : undefined),
      },
      {
        label: "Link",
        shortcut: "Ctrl+L",
        onClick: clipActions?.onLink,
        disabled: !clipActions?.canLink,
        tooltip: !clipActions?.canLink ? na : undefined,
      },
      { separator: true },
      {
        label: "Speed/Duration…",
        shortcut: "Ctrl+R",
        onClick: clipActions?.onSpeedDuration,
        disabled: !clipActions?.activeClipId,
        tooltip: !clipActions?.activeClipId ? na : undefined,
      },
      { separator: true },
      {
        label: "Enable",
        onClick: clipActions?.onToggleEnable,
        checked: clipActions?.isClipEnabled,
        disabled: !clipActions?.activeClipId,
        tooltip: !clipActions?.activeClipId ? na : undefined,
      },
      {
        label: "Label",
        disabled: !clipActions?.activeClipId,
        tooltip: !clipActions?.activeClipId ? "Select a clip in the timeline first" : undefined,
        submenu: ["Aqua", "Blue", "Cyan", "Green", "Magenta", "Olive", "Orange", "Purple", "Red", "Rose", "Sky Blue", "Tan", "Yellow", "None"]
          .map((label) => ({
            label,
            onClick: () => clipActions?.onLabel(LABEL_NAME_TO_KEY[label] ?? label.toLowerCase()),
          })),
      },
      {
        label: "Rotoscope Subject…",
        onClick: clipActions?.onRotoscope,
        disabled: !clipActions?.activeClipId,
        tooltip: !clipActions?.activeClipId ? na : undefined,
      },
    ],
    Sequence: [
      { label: "Sequence Settings…", onClick: onSequenceSettings },
      { separator: true },
      {
        label: "Add Tracks…",
        onClick: sequenceActions?.onAddTrack,
      },
      {
        label: "Delete Tracks…",
        onClick: sequenceActions?.onDeleteTrack,
        disabled: !sequenceActions?.hasAnyTracks,
        tooltip: !sequenceActions?.hasAnyTracks ? "No tracks to delete" : undefined,
      },
      { separator: true },
      {
        label: "Render Previews In-to-Out",
        shortcut: "Enter",
        onClick: () => window.dispatchEvent(new CustomEvent("preview-render-in-to-out")),
        disabled: !isNativeShell(),
        tooltip: !isNativeShell()
          ? "Desktop app only"
          : "Render preview segments over the mark range (or the whole sequence)",
      },
      {
        label: "Cancel Preview Render",
        onClick: () => window.dispatchEvent(new CustomEvent("preview-render-cancel")),
        disabled: !isNativeShell(),
        tooltip: !isNativeShell() ? "Desktop app only" : undefined,
      },
    ],
    Markers: [
      {
        label: "Add Marker",
        shortcut: "M",
        onClick: markerActions?.onAddMarker,
      },
      {
        label: "Clear Selected Marker",
        shortcut: "Alt+M",
        onClick: markerActions?.onClearSelected,
        disabled: !markerActions?.hasSelectedMarker,
        tooltip: !markerActions?.hasSelectedMarker ? "No marker selected" : undefined,
      },
      {
        label: "Clear All Markers",
        onClick: markerActions?.onClearAll,
        disabled: !markerActions?.hasAnyMarkers,
        tooltip: !markerActions?.hasAnyMarkers ? "No markers to clear" : undefined,
      },
      { separator: true },
      {
        label: "Go To Next Marker",
        shortcut: "Shift+M",
        onClick: markerActions?.onNextMarker,
        disabled: !markerActions?.hasAnyMarkers,
      },
      {
        label: "Go To Previous Marker",
        shortcut: "Ctrl+Shift+M",
        onClick: markerActions?.onPreviousMarker,
        disabled: !markerActions?.hasAnyMarkers,
      },
      { separator: true },
      {
        label: "Edit Marker",
        onClick: markerActions?.onEditMarker,
        disabled: !markerActions?.hasSelectedMarker,
        tooltip: !markerActions?.hasSelectedMarker ? "No marker selected" : undefined,
      },
    ],
    "Graphics & Titles": [
      // Anchor row only: the adopted New Layer submenu (Text only) replaces this at merge time.
      { label: "New Layer", submenu: [] },
      { separator: true },
      { label: "Captions", disabled: true, tooltip: na },
    ],
    View: [
      {
        label: "Zoom In",
        icon: <ZoomIn size={13} />,
        onClick: viewActions?.onZoomIn,
      },
      {
        label: "Zoom Out",
        icon: <ZoomOut size={13} />,
        onClick: viewActions?.onZoomOut,
      },
      {
        label: "Fit in View",
        onClick: viewActions?.onZoomFit,
      },
      {
        label: "100%",
        onClick: viewActions?.onZoom100,
      },
      { separator: true },
      {
        label: "Show/Hide Rulers",
        onClick: viewActions?.onToggleRulers,
        checked: viewActions?.showRulers,
      },
      { separator: true },
      {
        label: "Full Screen",
        onClick: viewActions?.onFullScreen,
      },
    ],
    Window: [
      { label: "Project Panel", checked: !!panelVisibility?.projectPanel, onClick: () => togglePanel?.("projectPanel") },
      { label: "Preview", checked: !!panelVisibility?.preview, onClick: () => togglePanel?.("preview") },
      { label: "Source Monitor", checked: !!panelVisibility?.sourceMonitor, onClick: () => togglePanel?.("sourceMonitor") },
      { label: "Effect Controls", checked: !!panelVisibility?.effectControls, onClick: () => togglePanel?.("effectControls") },
      { label: "Keyframe Panel", checked: !!panelVisibility?.keyframePanel, onClick: () => togglePanel?.("keyframePanel") },
      { label: "Timeline", checked: !!panelVisibility?.timeline, onClick: () => togglePanel?.("timeline") },
      { separator: true },
			{ label: "Video Scopes", checked: !!panelVisibility?.videoScopes, onClick: () => togglePanel?.("videoScopes") },
      { separator: true },
      { label: "Rotoscope Panel", checked: !!panelVisibility?.rotoscopePanel, onClick: () => togglePanel?.("rotoscopePanel") },
      { separator: true },
      { label: "Browser", checked: isBrowserWorkspaceVisible(), onClick: () => (isBrowserWorkspaceVisible() ? closeBrowserWorkspace() : restoreBrowserWorkspace()) },
    ],
    Help: [
      { label: "Keyboard Shortcuts", shortcut: "Ctrl+Alt+K", onClick: openShortcutsDialog },
    ],
  };
}

export default function MenuBar({
  onImport,
  onUndo,
  onRedo,
  onShowScopes,
  onShowColor,
  onShowEdit,
  onShowAudio,
  onShowAgenting,
  fileInputRef,
  panelVisibility,
  togglePanel,
  setPanelVisible,
  activeWorkspace,
  onCreateTrack,
  onOpenRotoscope,
  onExport,
  onConnectorExport,
  onSave,
  onSaveAs,
  onOpen,
  onSequenceSettings,
  onProjectSettings,
  onPreferences,
  projectName,
  onProjectNameChange,
  canUndo,
  canRedo,
}: {
  onImport?: () => void;
  onUndo?: () => void;
  onRedo?: () => void;
  onShowScopes?: () => void;
  onShowColor?: () => void;
  onShowEdit?: () => void;
  onShowAudio?: () => void;
  onShowAgenting?: () => void;
  onSave?: () => void;
  onSaveAs?: () => void;
  onOpen?: () => void;
  onSequenceSettings?: () => void;
  onProjectSettings?: () => void;
  onPreferences?: (category?: string) => void;
  projectName?: string;
  onProjectNameChange?: (name: string) => void;
  canUndo?: boolean;
  canRedo?: boolean;
  fileInputRef?: React.RefObject<HTMLInputElement | null>;
  panelVisibility?: PanelVisibility;
  togglePanel?: (panel: any) => void;
  setPanelVisible?: (panel: string, visible: boolean) => void;
  activeWorkspace?: string;
  onCreateTrack?: () => void;
  onOpenRotoscope?: () => void;
  onExport?: () => void;
  onConnectorExport?: (dest: "premiere" | "resolve") => void;
}) {
  const [openMenu, setOpenMenu] = useState<string | null>(null);
  const [showRulers, setShowRulers] = useState(true);
  const [findOpen, setFindOpen] = useState(false);
  const [findQuery, setFindQuery] = useState("");
  const [findIndex, setFindIndex] = useState(0);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [, setShortcutsTick] = useState(0);
  const [sequenceSettingsOpen, setSequenceSettingsOpen] = useState(false);
  const [projectSettingsOpen, setProjectSettingsOpen] = useState(false);
  const [preferencesOpen, setPreferencesOpen] = useState(false);
  const [preferencesCategory, setPreferencesCategory] = useState<string | undefined>();
  // Store-wide tick so gates derived from getState() (e.g. Delete Tracks)
  // cannot stay stale after an edit that does not change the selection.
  const [, tickStore] = useState(0);
  const dispatch = useEngineDispatch();

  useShortcut("mod+alt+k", () => setShortcutsOpen(true), {
    description: "Show keyboard shortcuts",
  });

  const doFind = useCallback((query: string, cycle = false) => {
    const q = query.trim().toLowerCase();
    if (!q) return;
    const s = engineStore.getState();
    const clips = Object.values(s.clips ?? {}).filter(Boolean) as Clip[];
    const matches = clips.filter(c => (c.name ?? "").toLowerCase().includes(q));
    if (matches.length === 0) { showEditorNotice(`No clips found for "${query}"`); return; }
    const idx = cycle ? (findIndex + 1) % matches.length : 0;
    setFindIndex(idx);
    const target = matches[idx];
    dispatch(setSelection([target.id]));
    dispatch({ type: "SET_PLAYHEAD", payload: { timeMs: target.display.from } });
    void driveNativeTransport({ type: "seek", timeMs: target.display.from });
    driveNativeAudio({ type: "seek", timeMs: target.display.from });
  }, [findIndex]);
  // Refresh menu gates on edits and selection changes. Playhead-only ticks
  // do not change these gates; seek-sensitive actions read the store when
  // invoked. Avoid rebuilding the entire menu for every playback tick.
  const [{ activeClipId, activeClip, selectedIds }, setSelectionState] = useState(() => {
    const s = engineStore.getState();
    const sel = s.ui?.selection ?? [];
    const firstId = sel.length > 0 ? sel[0] : null;
    const clip = firstId ? s.clips?.[firstId] ?? null : null;
    return { activeClipId: firstId, activeClip: clip, selectedIds: sel };
  });
  useEffect(() => {
    return engineStore.subscribe(() => {
      tickStore((t) => t + 1);
      const s = engineStore.getState();
      const sel = s.ui?.selection ?? [];
      const firstId = sel.length > 0 ? sel[0] : null;
      const clip = firstId ? s.clips?.[firstId] ?? null : null;
      setSelectionState((prev) => {
        if (
          prev.activeClipId === firstId &&
          prev.activeClip === clip &&
          prev.selectedIds === sel
        ) {
          return prev;
        }
        return { activeClipId: firstId, activeClip: clip, selectedIds: sel };
      });
    }, { skipPlayhead: true });
  }, []);

  // Ctrl+F opens Find — registered in the central shortcut registry.
  useShortcut("mod+f", () => setFindOpen(true), { description: "Find clips" });

  const clipActions = activeClipId && activeClip
    ? {
        activeClipId,
        selectedIds,
        isClipEnabled: activeClip.details?.enabled !== false,
        isClipLinked: !!activeClip.linkGroupId,
        canLink: selectedIds.length >= 2,
        onRename: () => {
          void promptEditorText("Rename clip", activeClip.name || "").then((next) => {
            if (next !== null && next !== undefined) {
              dispatch({ type: "UPDATE_CLIP", payload: { clipId: activeClipId, name: next } });
            }
          });
        },
        onUnlink: () => {
          if (selectedIds.length > 0) {
            dispatch(unlinkClips(selectedIds));
          }
        },
        onLink: () => {
          if (selectedIds.length >= 2) {
            dispatch(linkClips(selectedIds));
          }
        },
        onSpeedDuration: () => {
          showEditorNotice("Speed/Duration: open a clip in the timeline to adjust speed.");
        },
        onToggleEnable: () => {
          const newEnabled = !activeClip.details?.enabled;
          const ids = activeClip.linkGroupId
            ? [activeClipId, ...selectedIds.filter((id) => id !== activeClipId)]
            : [activeClipId];
          for (const cid of ids) {
            dispatch({ type: "UPDATE_CLIP", payload: { clipId: cid, details: { enabled: newEnabled } } });
          }
        },
        onLabel: (color: string) => {
          if (selectedIds.length > 0) {
            for (const cid of selectedIds) {
              dispatch(setClipLabel(cid, color || undefined));
            }
          }
        },
        onRotoscope: () => {
          dispatch(setRotoscopePanelOpen(true));
        },
      }
    : undefined;

  // Web-only paste construction (off-shell path + shell-vanished fallback).
  // Builds clips locally with fresh ids in ONE TS batch. In the shell this
  // runs only when the native leg resolves null (no shell after all).
  const pasteLocally = () => {
    const buf = getClipboard();
    if (!buf || buf.length === 0) return;
    const s = engineStore.getState();
    const playhead = s.ui?.playheadTime ?? 0;
    const minFrom = Math.min(...buf.map(c => c.display.from));
    const newIds: string[] = [];
    // The SAME command objects feed both stores (D1): collect while applying
    // locally so the native mirror below replays byte-identical intents.
    const nativeCmds: EditorCommand[] = [];
    try { (engineStore as any).beginBatch?.(); } catch {}
    for (const src of buf) {
      const newId = nanoid();
      const offset = playhead - minFrom;
      const newFrom = Math.max(0, src.display.from + offset);
      const dur = src.display.to - src.display.from;
      const newTo = newFrom + dur;
      const clip: Clip = { ...JSON.parse(JSON.stringify(src)), id: newId, display: { from: newFrom, to: newTo }, linkGroupId: undefined as any } as Clip;
      const cmd = { type: "ADD_CLIP", payload: { clip, trackId: src.trackId } } as EditorCommand;
      // DELIBERATELY direct: this is the LOCAL half of the hand-rolled native
      // batch mirror below (one native undo entry). Routing it through the
      // facade would mirror every ADD_CLIP outside that batch, and the native
      // reducer declines an ADD_CLIP whose lane does not exist yet.
      engineStore.dispatch(cmd);
      nativeCmds.push(cmd);
      newIds.push(newId);
    }
    try { (engineStore as any).endBatch?.("Paste"); } catch {}
    const selectCmd = newIds.length ? setSelection(newIds) : null;
    if (selectCmd) engineStore.dispatch(selectCmd);
    // Native mirror in ONE undo entry (batch contract): begin → replay the
    // same ADD_CLIPs → end. Off-shell every leg resolves null (no-op).
    // On failure cancel with restore=true (native rolls back to pre-paste)
    // and report — explicit degraded per Lock 7, never silent divergence.
    void (async () => {
      try {
        await nativeContentRouter.batchBegin();
        for (const cmd of nativeCmds) await nativeContentRouter.dispatch(cmd);
        if (selectCmd) await nativeContentRouter.dispatch(selectCmd);
        await nativeContentRouter.batchEnd();
      } catch (error) {
        try { await nativeContentRouter.batchCancel(true); } catch { /* ignore */ }
        console.error("[menu-bar] native paste mirror failed; rolled back natively", error);
      }
    })();
  };

  const editActions = {
    hasActiveClip: !!activeClipId,
    hasSelection: selectedIds.length > 0,
    hasClipboard: hasClipboard(),
    onCut: () => {
      const s = engineStore.getState();
      const sel = (s.ui?.selection ?? []) as string[];
      const ids = sel.length > 0 ? sel : activeClipId ? [activeClipId] : [];
      if (ids.length === 0) return;
      const clips = ids.map(id => s.clips?.[id]).filter(Boolean) as Clip[];
      if (clips.length === 0) return;
      setClipboard(clips);
      // Clipboard truth lives natively (Phase 2): buffer the same EXISTING
      // ids in the Rust store (ids may name clips already gone locally).
      // Fire-and-forget; failures reported, never thrown into Edit.
      void nativeContentRouter.copyToClipboard(clips.map(c => c.id)).catch((error: unknown) => {
        console.error("[menu-bar] native clipboard copy failed", error);
      });
      const transIds: string[] = [];
      const clipIds: string[] = [];
      for (const id of ids) { if ((s as any).transitions?.[id]) transIds.push(id); else clipIds.push(id); }
      for (const tid of transIds) {
        const removeCmd = removeTransition(tid);
        // Lock 1: dispatch IS the facade (useEngineDispatch) — native included.
        dispatch(removeCmd);
      }
      if (clipIds.length) dispatch(deleteClips(clipIds));
    },
    onCopy: () => {
      const s = engineStore.getState();
      const sel = (s.ui?.selection ?? []) as string[];
      const ids = sel.length > 0 ? sel : activeClipId ? [activeClipId] : [];
      if (ids.length === 0) return;
      const clips = ids.map(id => s.clips?.[id]).filter(Boolean) as Clip[];
      if (clips.length) {
        setClipboard(clips);
        void nativeContentRouter.copyToClipboard(clips.map(c => c.id)).catch((error: unknown) => {
          console.error("[menu-bar] native clipboard copy failed", error);
        });
      }
    },
    onPaste: () => {
      // Phase 2 cutover: in the shell Rust performs the paste from its
      // clipboard at the explicit playhead and mints the authoritative ids
      // (fresh uuids + internal selection, one undo entry). TS hydrates that
      // truth via get_project + LOAD_PROJECT — it no longer constructs the
      // authoritative clips. `false` is an empty native clipboard (no-op);
      // null is off-shell (web keeps the local construction below).
      // Failures are explicit notices (Lock 7), never silent divergence.
      if (isNativeShell()) {
        void (async () => {
          try {
            const playhead = engineStore.getState().ui?.playheadTime ?? 0;
            const pasted = await nativeContentRouter.pasteFromClipboard(playhead);
            if (pasted === null) {
              pasteLocally();
              return;
            }
            if (!pasted) return;
            const project = await nativePersistenceClient.getProject();
            if (!project) {
              showEditorNotice("Paste applied natively but the project could not be re-read.");
              return;
            }
            await hydrateFromNativeProject(project);
          } catch (error) {
            console.error("[menu-bar] native paste failed", error);
            showEditorNotice(`Paste failed: ${error instanceof Error ? error.message : error}`);
          }
        })();
        return;
      }
      pasteLocally();
    },
    onClear: () => {
      const s = engineStore.getState();
      const sel = (s.ui?.selection ?? []) as string[];
      if (sel.length === 0) return;
      const clipIds: string[] = [];
      for (const id of sel) {
        if ((s as any).transitions?.[id]) {
          const removeCmd = removeTransition(id);
          // Lock 1: dispatch IS the facade (useEngineDispatch) — native included.
          dispatch(removeCmd);
        } else clipIds.push(id);
      }
      if (clipIds.length) dispatch(deleteClips(clipIds));
    },
    onDuplicate: () => {
      if (!activeClipId) return;
      dispatch(cloneClip(activeClipId));
    },
    onSelectAll: () => {
      const s = engineStore.getState();
      const ids = Object.keys(s.clips ?? {}).filter((id) => {
        const c = s.clips?.[id];
        return c && c.type !== "transition";
      });
      dispatch(setSelection(ids));
    },
    onDeselectAll: () => {
      dispatch(clearSelection());
    },
    onFind: () => setFindOpen(true),
    onMarkIn: () => {
      const ph = engineStore.getState().ui?.playheadTime ?? 0;
      dispatch(setMarkIn(ph));
    },
    onMarkOut: () => {
      const ph = engineStore.getState().ui?.playheadTime ?? 0;
      dispatch(setMarkOut(ph));
    },
    onClearMarks: () => {
      dispatch(clearMarks());
    },
  };

  const markerActions = {
    onAddMarker: () => {
      const ph = engineStore.getState().ui?.playheadTime ?? 0;
      const id = crypto.randomUUID();
      dispatch({
        type: "ADD_MARKER",
        payload: {
          marker: {
            id,
            timeMs: ph,
            label: "Marker",
            color: "color1",
            type: "sequence",
          },
        },
      });
    },
    onClearSelected: () => {
      deleteSelectedMarker();
    },
    onClearAll: () => {
      if (engineStore.getState().timelineMarkers?.length) {
        dispatch({ type: "CLEAR_MARKERS", payload: undefined });
      }
    },
    onNextMarker: () => {
      goToNextMarker();
    },
    onPreviousMarker: () => {
      goToPreviousMarker();
    },
    onEditMarker: () => {
      const sel = (window as any).__timelineMarkerSelectedId as string | undefined;
      if (sel) {
        const markers = engineStore.getState().timelineMarkers ?? [];
        const marker = markers.find((m) => m.id === sel);
        if (marker) {
          // Dispatch a custom event that the timeline markers layer listens to
          window.dispatchEvent(new CustomEvent("edit-marker", { detail: marker }));
        }
      }
    },
    hasSelectedMarker: !!(window as any).__timelineMarkerSelectedId,
    hasAnyMarkers: (engineStore.getState().timelineMarkers?.length ?? 0) > 0,
  };

  const zoom = engineStore.getState().ui?.zoom ?? 0.1;
  const ZOOM_MIN = 0.01;
  const ZOOM_MAX = 1;

  const viewActions = {
    onZoomIn: () => {
      const newZoom = Math.min(ZOOM_MAX, zoom * 1.5);
      dispatch(setZoom(newZoom));
    },
    onZoomOut: () => {
      const newZoom = Math.max(ZOOM_MIN, zoom * 0.75);
      dispatch(setZoom(newZoom));
    },
    onZoomFit: () => {
      const duration = selectDuration(engineStore.getState());
      const targetWidth = 2000;
      const durationSeconds = duration / 1000;
      const newZoom = targetWidth / (durationSeconds * 1000);
      dispatch(setZoom(newZoom));
    },
    onZoom100: () => {
      dispatch(setZoom(1.0));
    },
    showRulers,
    onToggleRulers: () => {
      setShowRulers((prev) => {
        const next = !prev;
        setTimeout(() => window.dispatchEvent(new CustomEvent("toggle-rulers", { detail: next })), 0);
        return next;
      });
    },
    onFullScreen: () => {
      if (document.fullscreenElement) {
        document.exitFullscreen();
      } else {
        document.documentElement.requestFullscreen();
      }
    },
  };

  const sequenceActions = {
    // Adoption W0.1: the Add Tracks modal is the single entry point for every
    // "Add Track" path; do not silently create a lone V track here.
    onAddTrack: onCreateTrack ?? (() => window.dispatchEvent(new CustomEvent("opentrackmodal"))),
    onDeleteTrack: () => {
      window.dispatchEvent(new CustomEvent("opendeletetrackmodal"));
    },
    hasAnyClips: (Object.keys(engineStore.getState().clips ?? {}).length) > 0,
    hasAnyTracks: (Object.keys(engineStore.getState().tracks ?? {}).length) > 0,
  };

  // Subscribes to the workspace's open/closed + minimized stores so the
  // Browser menu checkbox re-renders when the *workspace* toggles, not only
  // when the component's props change. getMenuItems re-reads
  // isBrowserWorkspaceVisible() on that re-render, so the tick, the panel X,
  // minimize and the restore pill can never disagree.
  useBrowserWorkspaceOpen();
  useBrowserWorkspaceMinimized();
  useBrowserWorkspaceVisible();
  const openSequenceSettings = onSequenceSettings ?? (() => setSequenceSettingsOpen(true));
  const openProjectSettings = onProjectSettings ?? (() => setProjectSettingsOpen(true));
  const openPreferences = onPreferences ?? ((category?: string) => {
    setPreferencesCategory(category);
    setPreferencesOpen(true);
  });
  const baseMenuItems = getMenuItems(
    onImport,
    onUndo,
    onRedo,
    onShowScopes,
    onShowColor,
    onShowEdit,
    panelVisibility,
    togglePanel,
    activeWorkspace,
    onCreateTrack,
    onOpenRotoscope,
    onExport,
    onConnectorExport,
    onSave,
    onSaveAs,
    onOpen,
    clipActions,
    editActions,
    markerActions,
    viewActions,
    sequenceActions,
    () => {
      setShortcutsTick((t) => t + 1); // re-read the registry when opening
      setShortcutsOpen(true);
    },
    onShowAudio,
    onShowAgenting,
    openSequenceSettings,
    openProjectSettings,
    openPreferences,
    canUndo,
    canRedo,
  );

  // FilmCraft menu adoption: typed rows replace dead labels, with real
  // commands and capability-specific tooltips. See menu-adoption/plan.ts.
  const { sections, toView, dialogs } = useMenuAdoptions({
    onSave,
    onFind: () => setFindOpen(true),
    onCreateTrack,
    onSequenceSettings: openSequenceSettings,
    onPreferences: openPreferences,
    panelVisibility: panelVisibility as any,
    setPanelVisible,
    projectName,
    onProjectNameChange,
  });
  const menuItems = mergeAdoptedMenus(baseMenuItems, sections, toView);
  const menuNames = Object.keys(menuItems);

  const openMenuByName = useCallback((name: string) => {
    setOpenMenu(name);
  }, []);

  const toggleMenu = useCallback((name: string) => {
    setOpenMenu((prev) => (prev === name ? null : name));
  }, []);

  const closeAllMenus = useCallback(() => {
    setOpenMenu(null);
  }, []);

  return (
    <>
      <div className="flex items-center gap-0.5 px-2 select-none">
        {menuNames.map((name) => (
          <MenuDropdown
            key={name}
            label={name}
            items={menuItems[name]}
            isOpen={openMenu === name}
            anyMenuOpen={openMenu !== null}
            onToggle={() => toggleMenu(name)}
            onClose={closeAllMenus}
            onRightClick={() => openMenuByName(name)}
          />
        ))}
      </div>
      {findOpen && typeof document !== "undefined" && createPortal(
        <div className="fixed inset-0 z-[10060] flex items-start justify-center pt-20 bg-black/30" onClick={() => setFindOpen(false)}>
          <div className="bg-popover border border-border rounded-md shadow-2xl w-[360px] p-3 flex flex-col gap-2" onClick={e => e.stopPropagation()}>
            <div className="text-xs font-medium">Find Clips (Ctrl+F)</div>
            <div className="flex gap-2">
              <input
                autoFocus
                value={findQuery}
                onChange={e => { setFindQuery(e.target.value); setFindIndex(0); }}
                onKeyDown={e => {
                  if (e.key === "Enter") { e.preventDefault(); const q = (e.target as HTMLInputElement).value; if (findQuery && q.toLowerCase() === findQuery.toLowerCase() && document.activeElement === e.target) doFind(q, true); else doFind(q, false); }
                  if (e.key === "Escape") setFindOpen(false);
                }}
                placeholder="Clip name…"
                className="flex-1 h-7 px-2 rounded border border-border bg-background text-xs focus:outline-none focus:ring-1 focus:ring-primary"
              />
              <button onClick={() => doFind(findQuery, false)} className="h-7 px-3 rounded bg-primary text-primary-foreground text-xs hover:bg-primary/90">Find</button>
              <button onClick={() => doFind(findQuery, true)} className="h-7 px-2 rounded border border-border text-xs hover:bg-white/10">Next</button>
            </div>
            <div className="flex justify-end">
              <button onClick={() => setFindOpen(false)} className="text-xs text-muted-foreground hover:text-foreground">Close</button>
            </div>
          </div>
        </div>,
        document.body
      )}
      <KeyboardShortcutsDialog
        open={shortcutsOpen}
        onOpenChange={setShortcutsOpen}
      />
      <SequenceSettingsDialog open={sequenceSettingsOpen} onOpenChange={setSequenceSettingsOpen} />
      <ProjectSettingsDialog
        open={projectSettingsOpen}
        onOpenChange={setProjectSettingsOpen}
        onOpenSequenceSettings={() => {
          setProjectSettingsOpen(false);
          setSequenceSettingsOpen(true);
        }}
      />
      <PreferencesDialog
        open={preferencesOpen}
        onOpenChange={setPreferencesOpen}
        initialCategory={preferencesCategory}
        onOpenShortcuts={() => {
          setShortcutsTick((t) => t + 1);
          setShortcutsOpen(true);
        }}
        onOpenProjectSettings={() => {
          setPreferencesOpen(false);
          setProjectSettingsOpen(true);
        }}
      />
      {dialogs}
      <EditorNoticeHost />
    </>
  );
}
