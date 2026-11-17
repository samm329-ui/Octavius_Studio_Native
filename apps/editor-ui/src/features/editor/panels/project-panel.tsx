"use client";

/**
 * Project Panel
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Media asset browser with folders, adjustment layers, and color mattes.
 * Single create button with context menu. Right-click context menus on all items.
 */

import React, { useState, useCallback, useRef,
useEffect, useLayoutEffect, useMemo } from "react";
import { createPortal } from "react-dom";
import { MEDIA_ACCEPT } from "@/features/editor/media/detect/accept";
import { cn } from "@/lib/utils";
import {
  Video,
  Image,
  Search,
  List,
  Grid3X3,
  Upload,
  Trash2,
  Plus,
  Film,
  FileAudio,
  FolderPlus,
  Layers,
  Palette,
  FolderOpen,
  ChevronRight,
  ChevronDown,
  Pencil,
  FolderInput,
  Folder,
  Monitor,
} from "lucide-react";
import { Input } from "@/components/ui/input";
import { StudioAssetRow } from "@/components/ui/studio";
import { useUploadStoreWithActions, addFileToTimeline, addVideoWithAudioExtraction, UploadedFile, handleFileUpload, ProjectFolder } from "@/store/upload-store";
import { parseMediaDragPayload } from "@/components/shared/media-drop-contract";
import { beginPointerMediaDrag, pointerMediaDragSession } from "../drag/pointer-media-drag";
import EffectsTab from "./effects-tab";
import { preferredMediaSrc } from "../bridge/native-asset-url";
import { isNativeShell } from "../bridge/native-event-bridge";
import { RecordScreenDialog } from "../recordly/ui/record-screen-dialog";

const ADD_VIDEO = "ADD_VIDEO";
const ADD_IMAGE = "ADD_IMAGE";
const ADD_AUDIO = "ADD_AUDIO";

const dispatch = (key: string, payload: { payload?: unknown; options?: unknown }) => {
  console.log("dispatch", key, payload);
};

const generateId = () => {
  return Math.random().toString(36).substring(2, 15) + Math.random().toString(36).substring(2, 15);
};

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes}B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)}KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)}MB`;
}

/** Compact, honest metadata line for list rows: duration · resolution · fps.
 *  Falls back to file size when no timing/dimension metadata exists. */
function formatAssetMeta(file: UploadedFile): string {
  const parts: string[] = [];
  if (typeof file.duration === "number" && Number.isFinite(file.duration)) {
    const s = Math.max(0, Math.floor(file.duration));
    parts.push(`${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`);
  }
  if (file.width && file.height) parts.push(`${file.width}×${file.height}`);
  if (file.fps && Number.isFinite(file.fps)) parts.push(`${Math.round(file.fps)}fps`);
  if (parts.length === 0) return formatFileSize(file.fileSize);
  return parts.join(" · ");
}

const TYPE_ICONS: Record<string, React.ReactNode> = {
  video: <Video className="w-3.5 h-3.5 text-blue-400" />,
  image: <Image className="w-3.5 h-3.5 text-green-400" />,
  audio: <FileAudio className="w-3.5 h-3.5 text-purple-400" />,
  adjustment: <Layers className="w-3.5 h-3.5 text-gray-400" />,
  colormatte: <Palette className="w-3.5 h-3.5" />,
};

// â”€â”€â”€ Context Menu â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

interface ContextMenuProps {
  x: number;
  y: number;
  onClose: () => void;
  items: ContextMenuItem[];
}

interface ContextMenuItem {
  label: string;
  icon?: React.ReactNode;
  danger?: boolean;
  onClick: () => void;
}

const ContextMenu: React.FC<ContextMenuProps> = ({ x, y, onClose, items }) => {
  const menuRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ x, y });

  useLayoutEffect(() => {
    const el = menuRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const gutter = 8;
    const maxX = window.innerWidth - rect.width - gutter;
    const maxY = window.innerHeight - rect.height - gutter;
    setPos({
      x: Math.max(gutter, Math.min(x, maxX)),
      y: Math.max(gutter, Math.min(y, maxY)),
    });
  }, [x, y]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    // Defer so the opening click doesn't immediately close it.
    const id = window.setTimeout(() => {
      document.addEventListener("click", onClose);
    }, 0);
    return () => {
      window.clearTimeout(id);
      document.removeEventListener("click", onClose);
      window.removeEventListener("keydown", onKey);
    };
  }, [onClose]);

  return createPortal(
    <div
      ref={menuRef}
      className="fixed z-[10001] bg-card border border-border rounded-md shadow-xl py-1 min-w-[160px] animate-in fade-in slide-in-from-top-1 duration-100"
      style={{ left: pos.x, top: pos.y }}
      onClick={(e) => e.stopPropagation()}
      role="menu"
    >
      {items.map((item, i) => (
        <button
          key={i}
          onClick={(e) => {
            e.stopPropagation();
            item.onClick();
            onClose();
          }}
          className={cn(
            "flex items-center gap-2 w-full px-3 py-1.5 text-xs hover:bg-white/5 text-left transition-colors",
            item.danger && "text-red-400",
          )}
        >
          {item.icon && <span className="w-3.5 h-3.5 shrink-0">{item.icon}</span>}
          {item.label}
        </button>
      ))}
    </div>,
    document.body,
  );
};

// â”€â”€â”€ Color Picker Modal â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

interface ColorPickerModalProps {
  onSelect: (color: string) => void;
  onClose: () => void;
}

const ColorPickerModal: React.FC<ColorPickerModalProps> = ({ onSelect, onClose }) => {
  const [color, setColor] = useState("#3b82f6");
  const pickerRef = useRef<HTMLDivElement>(null);

  const hsl = hexToHSL(color);

  return createPortal(
    <div
      className="fixed inset-0 z-[10050] bg-black/50 flex items-center justify-center"
      onClick={onClose}
    >
      <div
        className="bg-card border border-border rounded-lg p-4 w-72 shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <h3 className="text-xs font-semibold text-foreground mb-3">Color Matte</h3>

        <div
          ref={pickerRef}
          className="w-full rounded-md mb-3 cursor-crosshair relative select-none"
          style={{
            height: 180,
            background: `linear-gradient(to bottom, rgba(0,0,0,0) 0%, #000 100%),
              linear-gradient(to right, #fff 0%, hsl(${hsl.h}, 100%, 50%) 100%)`,
          }}
          onMouseDown={(e) => {
            e.preventDefault();
            const rect = e.currentTarget.getBoundingClientRect();
            // Hue is read through a ref: closing over render-time hsl.h would
            // go stale the moment the hue slider below moves mid-drag.
            const hueAtDragStart = hsl.h;
            const update = (clientX: number, clientY: number) => {
              const px = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
              const py = Math.max(0, Math.min(1, (clientY - rect.top) / rect.height));
              const sat = Math.round(px * 100);
              const light = Math.round((1 - py) * 50 + 10);
              setColor(hslToHex(hueAtDragStart, sat, light));
            };
            update(e.clientX, e.clientY);
            const onMove = (ev: MouseEvent) => { ev.preventDefault(); update(ev.clientX, ev.clientY); };
            const onUp = () => { document.removeEventListener("mousemove", onMove); document.removeEventListener("mouseup", onUp); };
            document.addEventListener("mousemove", onMove);
            document.addEventListener("mouseup", onUp);
          }}
        >
          <div
            className="absolute w-4 h-4 rounded-full border-2 border-white shadow-md pointer-events-none -translate-x-1/2 -translate-y-1/2"
            style={{
              left: `${hsl.s}%`,
              top: `${(1 - (hsl.l - 10) / 50) * 100}%`,
            }}
          />
        </div>

        <input
          type="range"
          min="0"
          max="360"
          value={hsl.h}
          onChange={(e) => setColor(hslToHex(Number(e.target.value), hsl.s, hsl.l))}
          className="w-full h-3 rounded-full mb-3 cursor-pointer"
          style={{
            background: "linear-gradient(to right, #f00 0%, #ff0 17%, #0f0 33%, #0ff 50%, #00f 67%, #f0f 83%, #f00 100%)",
            appearance: "none",
          }}
        />

        <div className="flex items-center gap-2 mb-4">
          <div
            className="w-10 h-10 rounded border border-border shrink-0"
            style={{ backgroundColor: color }}
          />
          <Input
            type="text"
            value={color.toUpperCase()}
            onChange={(e) => {
              const v = e.target.value;
              if (/^#[0-9a-fA-F]{0,6}$/.test(v)) setColor(v);
            }}
            className="h-8 text-sm font-mono"
            placeholder="#000000"
          />
        </div>

        <div className="flex gap-2">
          <button
            onClick={() => onSelect(color)}
            className="flex-1 h-8 text-xs bg-primary text-primary-foreground rounded font-medium hover:bg-primary/90"
          >
            Create
          </button>
          <button
            onClick={onClose}
            className="flex-1 h-8 text-xs bg-white/5 text-muted-foreground rounded hover:bg-white/10"
          >
            Cancel
          </button>
        </div>
      </div>
    </div>,
    document.body
  );
};

function hexToHSL(hex: string) {
  let r = 0, g = 0, b = 0;
  if (hex.length === 4) {
    r = parseInt(hex[1] + hex[1], 16) / 255;
    g = parseInt(hex[2] + hex[2], 16) / 255;
    b = parseInt(hex[3] + hex[3], 16) / 255;
  } else if (hex.length === 7) {
    r = parseInt(hex.slice(1, 3), 16) / 255;
    g = parseInt(hex.slice(3, 5), 16) / 255;
    b = parseInt(hex.slice(5, 7), 16) / 255;
  }
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  let h = 0, s = 0, l = (max + min) / 2;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    switch (max) {
      case r: h = ((g - b) / d + (g < b ? 6 : 0)) / 6; break;
      case g: h = ((b - r) / d + 2) / 6; break;
      case b: h = ((r - g) / d + 4) / 6; break;
    }
  }
  return { h: Math.round(h * 360), s: Math.round(s * 100), l: Math.round(l * 100) };
}

function hslToHex(h: number, s: number, l: number): string {
  s /= 100; l /= 100;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const color = l - a * Math.max(Math.min(k - 3, 9 - k, 1), -1);
    return Math.round(255 * color).toString(16).padStart(2, "0");
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}

// â”€â”€â”€ Drag payload builder â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

function buildDragPayload(file: UploadedFile) {
  if (!file || typeof file !== "object") {
    console.error("Invalid file object:", file);
    return JSON.stringify({ type: "video", src: "", name: "Unknown" });
  }
  const fileTypeForTimeline = file.type;

  // file.duration is in SECONDS from UploadedFile, so use it directly
  // Default to 5 seconds (not 5000ms!)
  const durationSec = file.duration ?? 5;

  // Native-preview fixation: the drag payload is the boundary where a
  // native import's Rust-resolvable reference is most easily lost. A row
  // imported natively carries `nativePath` plus an asset-protocol
  // `objectUrl`; the payload must forward the native reference (and use
  // the asset URL as `src`) so `octavius_drop_media` receives a
  // `details.src` that `octavius_media::resolve_media_source` can decode.
  // A bare `blob:` src would make Rust skip the clip and render black.
  const playableSrc =
    preferredMediaSrc({ nativePath: (file as UploadedFile).nativePath, objectUrl: file.objectUrl }) ||
    file.objectUrl ||
    "";

  // [media-debug] source-panel diagnosis: the exact row dragged from the library.
  console.debug("[media-debug] library drag payload", {
    id: file.id,
    fileName: file.fileName,
    type: file.type,
    filePath: (file as UploadedFile).filePath ?? null,
    objectUrl: file.objectUrl,
    nativePath: (file as UploadedFile).nativePath ?? null,
    duration: file.duration ?? null,
    width: (file as { width?: unknown }).width ?? null,
    height: (file as { height?: unknown }).height ?? null,
    fps: (file as { fps?: unknown }).fps ?? null,
    playableSrc,
    playableSrcScheme: playableSrc ? playableSrc.split(":")[0] : null,
  });

  return JSON.stringify({
    id: file.id,
    kind: "media",
    mediaType: fileTypeForTimeline,
    type: fileTypeForTimeline,
    src: playableSrc,
    name: file.fileName || "Untitled",
    fileType: fileTypeForTimeline,
    duration: durationSec,
    durationMs: durationSec * 1000,
    sourceInMs: 0,
    sourceOutMs: durationSec * 1000,
    width: file.width || 1920,
    height: file.height || 1080,
    color: file.color,
    isAdjustment: file.type === "adjustment",
    isColorMatte: file.type === "colormatte",
    originalType: file.type,
    nativePath: (file as UploadedFile).nativePath ?? undefined,
    details: {
      src: playableSrc,
      width: file.width || 1920,
      height: file.height || 1080,
      ...(file.type === "colormatte" ? { color: file.color } : {}),
    },
    metadata: {
      previewUrl: file.type === "video" ? playableSrc : undefined,
      duration: file.duration,
      width: file.width,
      height: file.height,
      fps: file.fps,
    },
    display: { from: 0, to: durationSec },
  });
}

// â”€â”€â”€ List Item â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

const AssetListItem: React.FC<{
  file: UploadedFile;
  onAdd: (file: UploadedFile) => void;
  onDelete: (id: string) => void;
  onMoveToFolder: (fileId: string, folderId: string | null) => void;
  selected: boolean;
  onSelect: () => void;
  folders: ProjectFolder[];
  onShowFolderPicker: (x: number, y: number, fileId: string) => void;
}> = ({ file, onAdd, onDelete, onMoveToFolder, selected, onSelect, folders, onShowFolderPicker }) => {
  const [showMenu, setShowMenu] = useState(false);
  const [menuPos, setMenuPos] = useState({ x: 0, y: 0 });

  const handleContextMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setMenuPos({ x: e.clientX, y: e.clientY });
    setShowMenu(true);
  }, []);

  const handlePointerDown = useCallback((e: React.PointerEvent) => {
    const payload = parseMediaDragPayload(JSON.parse(buildDragPayload(file)));
    beginPointerMediaDrag(e, payload, "project");
  }, [file]);

  const handlePointerCancel = useCallback(() => {
    pointerMediaDragSession.cancel();
  }, []);

  const handleDoubleClick = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    onAdd(file);
  }, [onAdd, file]);

  return (
    <>
      <div
        data-no-panel-toggle
        onClick={onSelect}
        onDoubleClick={handleDoubleClick}
        onContextMenu={handleContextMenu}
        onPointerDown={handlePointerDown}
        onPointerCancel={handlePointerCancel}
        style={{ touchAction: "none" }}
        className={cn(
          "flex items-center gap-2 px-3 py-[7px] cursor-grab text-[11px] group transition-colors active:cursor-grabbing border-l-2",
          selected ? "bg-[rgba(167,139,250,0.10)] border-[#A78BFA]" : "border-transparent hover:bg-white/[0.03]"
        )}
      >
        <div className="flex-none">
          {file.type === "colormatte" ? (
            <div className="w-3.5 h-3.5 rounded-sm border border-border/50" style={{ backgroundColor: file.color || "#3b82f6" }} />
          ) : (
            TYPE_ICONS[file.type] ?? <Film className="w-3.5 h-3.5" />
          )}
        </div>
        <span className="flex-1 truncate text-foreground">{file.fileName}</span>
        {file.type === "colormatte" && (
          <span className="text-[9px] text-muted-foreground font-mono">{file.color?.toUpperCase()}</span>
        )}
        {file.type !== "colormatte" && file.type !== "adjustment" && (
          <span className="w-[112px] shrink-0 text-right tabular-nums text-[10px] text-muted-foreground/80" title={`${file.fileName} - ${formatFileSize(file.fileSize)}`}>
            {formatAssetMeta(file)}
          </span>
        )}
        <div className="relative flex-none">
          <button
            onClick={(e) => { e.stopPropagation(); setMenuPos({ x: e.clientX, y: e.clientY }); setShowMenu(true); }}
            className="opacity-0 group-hover:opacity-100 p-0.5 rounded hover:bg-white/10 transition"
          >
            <Plus className="w-3 h-3" />
          </button>
        </div>
      </div>

      {showMenu && (
        <ContextMenu
          x={menuPos.x}
          y={menuPos.y}
          onClose={() => setShowMenu(false)}
          items={[
            { label: "Add to timeline", icon: <Plus className="w-3 h-3" />, onClick: () => onAdd(file) },
            { label: "Move to folder", icon: <FolderInput className="w-3 h-3" />, onClick: () => onShowFolderPicker(menuPos.x, menuPos.y, file.id) },
            ...(file.folderId ? [{ label: "Remove from folder", icon: <Folder className="w-3 h-3" />, onClick: () => onMoveToFolder(file.id, null) }] : []),
            { label: "Remove", icon: <Trash2 className="w-3 h-3" />, danger: true, onClick: () => onDelete(file.id) },
          ]}
        />
      )}
    </>
  );
};

// â”€â”€â”€ Grid Item â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

const AssetGridItem: React.FC<{
  file: UploadedFile;
  onAdd: (file: UploadedFile) => void;
  onDelete: (id: string) => void;
  onMoveToFolder: (fileId: string, folderId: string | null) => void;
  selected: boolean;
  onSelect: () => void;
  folders: ProjectFolder[];
  onShowFolderPicker: (x: number, y: number, fileId: string) => void;
}> = ({ file, onAdd, onDelete, onMoveToFolder, selected, onSelect, folders, onShowFolderPicker }) => {
  const [showMenu, setShowMenu] = useState(false);
  const [menuPos, setMenuPos] = useState({ x: 0, y: 0 });

  const handleContextMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setMenuPos({ x: e.clientX, y: e.clientY });
    setShowMenu(true);
  }, []);

  const handlePointerDown = useCallback((e: React.PointerEvent) => {
    const payload = parseMediaDragPayload(JSON.parse(buildDragPayload(file)));
    beginPointerMediaDrag(e, payload, "project");
  }, [file]);

  const handlePointerCancel = useCallback(() => {
    pointerMediaDragSession.cancel();
  }, []);

  const handleDoubleClick = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    onAdd(file);
  }, [onAdd, file]);

  return (
    <>
      <div
        data-no-panel-toggle
        onClick={onSelect}
        onDoubleClick={handleDoubleClick}
        onContextMenu={handleContextMenu}
        onPointerDown={handlePointerDown}
        onPointerCancel={handlePointerCancel}
        style={{ touchAction: "none" }}
        className={cn(
          "rounded-md overflow-hidden cursor-grab group relative border transition-[border-color,box-shadow] active:cursor-grabbing",
          selected ? "border-primary ring-1 ring-primary" : "border-border/40 hover:border-border"
        )}
      >
        <div className="aspect-video flex items-center justify-center relative overflow-hidden">
          {file.type === "video" && (
            <video src={file.objectUrl} className="w-full h-full object-cover" muted preload="metadata" />
          )}
          {file.type === "image" && (
            <img src={file.objectUrl} alt={file.fileName} className="w-full h-full object-cover" />
          )}
          {file.type === "audio" && (
            <div className="flex flex-col items-center gap-1 text-purple-400">
              <FileAudio className="w-8 h-8" />
            </div>
          )}
          {file.type === "adjustment" && (
            <div className="w-full h-full bg-transparent border-2 border-dashed border-gray-400/40 flex items-center justify-center">
              <Layers className="w-8 h-8 text-gray-400/60" />
            </div>
          )}
          {file.type === "colormatte" && (
            <div className="w-full h-full" style={{ backgroundColor: file.color || "#3b82f6" }} />
          )}
          <div className="absolute inset-0 bg-black/40 opacity-0 group-hover:opacity-100 transition-opacity flex items-center justify-center">
            <button
              onClick={(e) => { e.stopPropagation(); onAdd(file); }}
              className="bg-primary text-primary-foreground text-[10px] px-2 py-1 rounded font-medium"
            >
              + Add
            </button>
          </div>
          <div className="absolute bottom-1 left-1">
            {file.type === "colormatte" ? (
              <div className="w-4 h-4 rounded-sm border border-white/30" style={{ backgroundColor: file.color }} />
            ) : (
              TYPE_ICONS[file.type]
            )}
          </div>
        </div>
        <div className="px-1.5 py-1 text-[10px] truncate text-muted-foreground bg-card">
          {file.fileName}
        </div>
      </div>

      {showMenu && (
        <ContextMenu
          x={menuPos.x}
          y={menuPos.y}
          onClose={() => setShowMenu(false)}
          items={[
            { label: "Add to timeline", icon: <Plus className="w-3 h-3" />, onClick: () => onAdd(file) },
            { label: "Move to folder", icon: <FolderInput className="w-3 h-3" />, onClick: () => onShowFolderPicker(menuPos.x, menuPos.y, file.id) },
            ...(file.folderId ? [{ label: "Remove from folder", icon: <Folder className="w-3 h-3" />, onClick: () => onMoveToFolder(file.id, null) }] : []),
            { label: "Remove", icon: <Trash2 className="w-3 h-3" />, danger: true, onClick: () => onDelete(file.id) },
          ]}
        />
      )}
    </>
  );
};

// â”€â”€â”€ Folder Item â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

const FolderItem: React.FC<{
  folder: ProjectFolder;
  files: UploadedFile[];
  onAdd: (file: UploadedFile) => void;
  onDelete: (id: string) => void;
  onMoveToFolder: (fileId: string, folderId: string | null) => void;
  onRename: (id: string, name: string) => void;
  onDeleteFolder: (id: string) => void;
  selectedId: string | null;
  onSelect: (id: string) => void;
  view: "list" | "grid";
  folders: ProjectFolder[];
  onShowFolderPicker: (x: number, y: number, fileId: string) => void;
}> = ({ folder, files, onAdd, onDelete, onMoveToFolder, onRename, onDeleteFolder, selectedId, onSelect, view, folders, onShowFolderPicker }) => {
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(folder.name);
  const [showMenu, setShowMenu] = useState(false);
  const [menuPos, setMenuPos] = useState({ x: 0, y: 0 });

  const handleContextMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setMenuPos({ x: e.clientX, y: e.clientY });
    setShowMenu(true);
  }, []);

  const handleRename = () => {
    if (name.trim()) onRename(folder.id, name.trim());
    setEditing(false);
  };

  return (
    <div className="mb-1">
      {editing ? (
        <div
          onContextMenu={handleContextMenu}
          className="flex items-center gap-1.5 px-3 py-1.5 cursor-pointer text-xs group hover:bg-white/[0.03] transition-colors"
          onClick={() => setOpen(!open)}
        >
          {open ? <ChevronDown className="w-3 h-3 text-muted-foreground" /> : <ChevronRight className="w-3 h-3 text-muted-foreground" />}
          {open ? <FolderOpen className="w-3.5 h-3.5 text-gray-400" /> : <Folder className="w-3.5 h-3.5 text-gray-400" />}
          <input
            autoFocus
            value={name}
            onChange={(e) => setName(e.target.value)}
            onBlur={handleRename}
            onKeyDown={(e) => { if (e.key === "Enter") handleRename(); if (e.key === "Escape") { setEditing(false); setName(folder.name); } }}
            className="bg-transparent text-foreground text-xs border-b border-primary outline-none flex-1"
            onClick={(e) => e.stopPropagation()}
          />
          <span className="text-[9px] text-muted-foreground">{files.length}</span>
        </div>
      ) : (
        <StudioAssetRow
          icon={
            <>
              {open ? <ChevronDown className="h-3 w-3 text-muted-foreground" /> : <ChevronRight className="h-3 w-3 text-muted-foreground" />}
              {open ? <FolderOpen className="h-3.5 w-3.5 text-gray-400" /> : <Folder className="h-3.5 w-3.5 text-gray-400" />}
            </>
          }
          name={folder.name}
          meta={<span className="text-[9px] text-muted-foreground">{files.length}</span>}
          onClick={() => setOpen(!open)}
          onContextMenu={handleContextMenu}
          className="h-7 text-[11px]"
        />
      )}

      {open && (
        <div className="ml-4 border-l border-border/30 pl-1">
          {files.length === 0 ? (
            <div className="px-3 py-2 text-[10px] text-muted-foreground">Empty folder</div>
          ) : view === "list" ? (
            files.map((f) => (
              <AssetListItem
                key={f.id}
                file={f}
                onAdd={onAdd}
                onDelete={onDelete}
                onMoveToFolder={onMoveToFolder}
                selected={selectedId === f.id}
                onSelect={() => onSelect(f.id)}
                folders={folders}
                onShowFolderPicker={onShowFolderPicker}
              />
            ))
          ) : (
            <div className="grid grid-cols-2 gap-2 px-2 pb-2">
              {files.map((f) => (
                <AssetGridItem
                  key={f.id}
                  file={f}
                  onAdd={onAdd}
                  onDelete={onDelete}
                  onMoveToFolder={onMoveToFolder}
                  selected={selectedId === f.id}
                  onSelect={() => onSelect(f.id)}
                  folders={folders}
                  onShowFolderPicker={onShowFolderPicker}
                />
              ))}
            </div>
          )}
        </div>
      )}

      {showMenu && (
        <ContextMenu
          x={menuPos.x}
          y={menuPos.y}
          onClose={() => setShowMenu(false)}
          items={[
            { label: "Rename", icon: <Pencil className="w-3 h-3" />, onClick: () => setEditing(true) },
            { label: "Delete folder", icon: <Trash2 className="w-3 h-3" />, danger: true, onClick: () => onDeleteFolder(folder.id) },
          ]}
        />
      )}
    </div>
  );
};

// â”€â”€â”€ Main Panel â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

const ProjectPanel: React.FC = () => {
  const { uploads, folders, removeUpload, removeFolder, renameFolder, addFolder, moveFileToFolder, addUpload } = useUploadStoreWithActions();
  const [view, setView] = useState<"list" | "grid">("list");
  const [search, setSearch] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [showColorPicker, setShowColorPicker] = useState(false);
  const [folderPicker, setFolderPicker] = useState<{ x: number; y: number; fileId: string } | null>(null);
  const [createMenu, setCreateMenu] = useState<{ x: number; y: number } | null>(null);
  const [panelTab, setPanelTab] = useState<"media" | "effects">("media");
  const [recorderOpen, setRecorderOpen] = useState(false);

  // ── M1 one-surface opt-in (plan V2 Phase 7) ──────────────────────────
  // Native pick → probe → import behind an explicit toggle. Shell-only UI;
  // the web build keeps the blob+OPFS pipeline with no trace of this.
  //
  // The row is a COMPLETE asset record: real fileSize and contentType from the
  // native probe/import, and `objectUrl` set to the asset-protocol URL for the
  const filtered = uploads.filter((f) =>
    f.fileName.toLowerCase().includes(search.toLowerCase())
  );

  const unfiled = filtered.filter((f) => !f.folderId);
  const videos = unfiled.filter((f) => f.type === "video");
  const images = unfiled.filter((f) => f.type === "image");
  const audios = unfiled.filter((f) => f.type === "audio");
  const adjustments = unfiled.filter((f) => f.type === "adjustment");
  const colorMattes = unfiled.filter((f) => f.type === "colormatte");

  const handleFileSelect = useCallback(
    async (e: React.ChangeEvent<HTMLInputElement>) => {
      const files = e.target.files ? Array.from(e.target.files) : [];
      if (files.length > 0) await handleFileUpload(files);
      if (fileInputRef.current) fileInputRef.current.value = "";
    },
    []
  );

  const handleImportClick = useCallback(async () => {
    if (isNativeShell()) {
      try {
        const { nativeMediaClient } = await import(
          "@/features/editor/bridge/native-media-client"
        );
        const pickedPath = await nativeMediaClient.pickMedia();
        if (pickedPath) {
          const fileName = pickedPath.split(/[/\\]/).pop() || "media";
          await handleFileUpload([
            { path: pickedPath, name: fileName } as unknown as File,
          ]);
          return;
        }
        return;
      } catch (err) {
        console.warn(
          "[project-panel] Native file pick failed, falling back to browser picker:",
          err
        );
      }
    }
    fileInputRef.current?.click();
  }, []);

  const handleAddToTimeline = useCallback(async (file: UploadedFile) => {
    // Guaranteed feedback: import toast inside the try, show a loading toast
    // immediately so the button never looks dead while extraction resolves.
    const toastId = `add-${file.id}`;
    console.log("[project-panel] + add â†’", file.fileName, "type:", file.type, "objectUrl:", (file.objectUrl || "").slice(0, 60), "assetRef:", (file.assetRef || "").slice(0, 32));
    let toast: any;
    try {
      ({ toast } = await import("sonner"));
      toast.loading(`Adding ${file.fileName}â€¦`, { id: toastId });
      let result: { success: boolean; error: string | null } | undefined;
      if (file.type === "video") {
        const r = await addVideoWithAudioExtraction(file);
        result = { success: !r?.error, error: r?.error ?? null } as any;
        if ((r as any)?.error) {
          toast.error((r as any).error, { id: toastId });
          return;
        }
        toast.success(`Added ${file.fileName} to timeline`, { id: toastId });
        return;
      } else {
        result = await addFileToTimeline(file);
      }
      if (!result?.success) {
        toast.error(result?.error ?? "Could not add to timeline", { id: toastId });
      } else {
        toast.success(`Added ${file.fileName} to timeline`, { id: toastId });
      }
    } catch (e) {
      try {
        const mod = await import("sonner");
        const t2 = (toast as any) ?? mod.toast;
        t2.error(e instanceof Error ? e.message : String(e), { id: toastId });
      } catch {
        console.error("[project-panel] add failed and toast unavailable:", e);
      }
    }
  }, []);

  const handleRemove = useCallback(async (id: string) => {
    const { toast } = await import("sonner");
    try {
      removeUpload(id);
      toast.success("Removed from media bin");
    } catch (e) {
      toast.error(e instanceof Error ? e.message : String(e));
    }
  }, [removeUpload]);

  const handleCreateFolder = useCallback(() => {
    const name = prompt("Folder name:");
    if (name?.trim()) {
      addFolder({ id: generateId(), name: name.trim(), createdAt: Date.now() });
    }
    setCreateMenu(null);
  }, [addFolder]);

  const handleCreateAdjustment = useCallback(() => {
    const dur = 5;
    const canvas = document.createElement("canvas");
    canvas.width = 1920;
    canvas.height = 1080;
    const ctx = canvas.getContext("2d")!;
    ctx.fillStyle = "rgba(255, 255, 255, 0)";
    ctx.fillRect(0, 0, 1920, 1080);
    ctx.strokeStyle = "rgba(255, 255, 0, 0.3)";
    ctx.lineWidth = 2;
    ctx.setLineDash([10, 10]);
    ctx.strokeRect(20, 20, 1880, 1040);

    const blobUrl = canvas.toDataURL("image/png");
    const id = generateId();
    const count = uploads.filter((u) => u.type === "adjustment").length + 1;
    const upload: UploadedFile = {
      id,
      fileName: `Adjustment Layer ${count}`,
      filePath: `adjustment/${id}`,
      fileSize: 0,
      contentType: "image/png",
      type: "adjustment",
      objectUrl: blobUrl,
      status: "completed",
      progress: 100,
      createdAt: Date.now(),
      duration: dur,
      width: 1920,
      height: 1080,
    };
    addUpload(upload);
    setCreateMenu(null);
  }, [uploads]);

  const handleCreateColorMatte = useCallback((color: string) => {
    const dur = 5;
    const canvas = document.createElement("canvas");
    canvas.width = 1920;
    canvas.height = 1080;
    const ctx = canvas.getContext("2d")!;
    ctx.fillStyle = color;
    ctx.fillRect(0, 0, 1920, 1080);

    const blobUrl = canvas.toDataURL("image/png");
    const id = generateId();
    const count = uploads.filter((u) => u.type === "colormatte").length + 1;
    const upload: UploadedFile = {
      id,
      fileName: `Color Matte ${count}`,
      filePath: `colormatte/${id}`,
      fileSize: 0,
      contentType: "image/png",
      type: "colormatte",
      objectUrl: blobUrl,
      color,
      status: "completed",
      progress: 100,
      createdAt: Date.now(),
      duration: dur,
      width: 1920,
      height: 1080,
    };
    addUpload(upload);
    setShowColorPicker(false);
    setCreateMenu(null);
  }, [uploads]);

  const handleShowFolderPicker = useCallback((x: number, y: number, fileId: string) => {
    setFolderPicker({ x, y, fileId });
  }, []);

  const handleMoveToFolder = useCallback((fileId: string, folderId: string | null) => {
    moveFileToFolder(fileId, folderId);
  }, [moveFileToFolder]);

  const renderGroup = (label: string, items: UploadedFile[], icon: React.ReactNode) => {
    if (items.length === 0) return null;
    return (
      <div className="mb-1">
        <div className="flex items-center gap-1.5 px-3 py-1 text-[10px] font-medium text-muted-foreground uppercase tracking-wider">
          {icon}
          {label} ({items.length})
        </div>
        {view === "list" ? (
          <div>
            {items.map((f) => (
              <AssetListItem
                key={f.id}
                file={f}
                onAdd={handleAddToTimeline}
                onDelete={handleRemove}
                onMoveToFolder={handleMoveToFolder}
                selected={selectedId === f.id}
                onSelect={() => setSelectedId(f.id)}
                folders={folders}
                onShowFolderPicker={handleShowFolderPicker}
              />
            ))}
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-2 px-3 pb-2">
            {items.map((f) => (
              <AssetGridItem
                key={f.id}
                file={f}
                onAdd={handleAddToTimeline}
                onDelete={handleRemove}
                onMoveToFolder={handleMoveToFolder}
                selected={selectedId === f.id}
                onSelect={() => setSelectedId(f.id)}
                folders={folders}
                onShowFolderPicker={handleShowFolderPicker}
              />
            ))}
          </div>
        )}
      </div>
    );
  };

  return (
    <div className="studio-panel flex flex-col h-full overflow-hidden">
      {/* Top tab bar â€” width-safe: never overlap at narrow widths */}
      <div className="studio-tabbar flex border-b border-[#34343E] shrink-0 bg-transparent overflow-hidden">
        <button
          onClick={() => setPanelTab("media")}
          className={cn(
            "flex-1 min-w-0 py-2 text-[11px] font-medium border-b-2 transition-colors truncate",
            panelTab === "media"
              ? "text-foreground border-primary"
              : "text-muted-foreground border-transparent hover:text-foreground/80"
          )}
        >
          Media
        </button>
        <button
          onClick={() => setPanelTab("effects")}
          className={cn(
            "flex-1 min-w-0 py-2 text-[11px] font-medium border-b-2 transition-colors truncate",
            panelTab === "effects"
              ? "text-foreground border-primary"
              : "text-muted-foreground border-transparent hover:text-foreground/80"
          )}
        >
          Effects
        </button>
      </div>

      {/* Tab content */}
      {panelTab === "media" ? (
        <>
          <input type="file" ref={fileInputRef} multiple accept={MEDIA_ACCEPT} onChange={handleFileSelect} className="hidden" />

          {/* Toolbar â€” width-safe */}
          <div className="flex items-center gap-1.5 px-2 py-2 border-b border-border/30 min-w-0">
            <div className="relative flex-1 min-w-0">
              <Search className="absolute left-3 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-[#6E6E79]" />
              <Input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search assets..."
                className="h-8 pl-8 text-[12px] bg-[#202027] border-[#34343E] rounded-md focus:border-[rgba(167,139,250,0.55)]"
              />
            </div>
            <button
              onClick={handleImportClick}
              className="shrink-0 flex items-center gap-1 px-2.5 py-1.5 rounded-md text-[11px] font-medium bg-[#202027] text-foreground border border-[#34343E] hover:border-[#3F3F4B] hover:bg-[#292932] transition-[background-color,border-color,color] whitespace-nowrap"
              title="Import media"
            >
              <Upload className="w-3 h-3 shrink-0" />
              <span className="hidden xl:inline">Import</span>
            </button>
            <button
              onClick={() => setRecorderOpen(true)}
              className="shrink-0 flex items-center gap-1 px-2.5 py-1.5 rounded-md text-[11px] font-medium bg-[#202027] text-foreground border border-[#34343E] hover:border-[#3F3F4B] hover:bg-[#292932] transition-[background-color,border-color,color] whitespace-nowrap"
              title="Record your screen"
            >
              <Monitor className="w-3 h-3 shrink-0" />
              <span className="hidden xl:inline">Record</span>
            </button>
            <div className="shrink-0 flex rounded-md overflow-hidden border border-border/40 bg-black/20">
              <button onClick={() => setView("list")} className={cn("w-8 h-7 flex items-center justify-center transition-colors", view === "list" ? "bg-white/10 text-foreground" : "text-muted-foreground/60 hover:text-foreground hover:bg-white/5")} title="List view">
                <List className="w-3.5 h-3.5" />
              </button>
              <button onClick={() => setView("grid")} className={cn("w-8 h-7 flex items-center justify-center border-l border-border/40 transition-colors", view === "grid" ? "bg-white/10 text-foreground" : "text-muted-foreground/60 hover:text-foreground hover:bg-white/5")} title="Grid view">
                <Grid3X3 className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>

          {/* Asset list */}
          <div className="flex-1 overflow-y-auto no-scrollbar">
            {uploads.length === 0 ? (
              <div className="flex flex-col items-center justify-center h-full gap-2 px-6 text-center">
                <Upload className="w-6 h-6 text-muted-foreground/40" strokeWidth={1.5} />
                <p className="text-[12px] font-medium text-foreground/85">Import media to get started</p>
                <p className="text-[11px] leading-[1.5] text-muted-foreground max-w-[220px]">
                  Videos, images and audio — or drag files anywhere in this panel.
                </p>
                <button
                  onClick={handleImportClick}
                  className="mt-1 h-7 px-3 rounded-md text-[11px] font-medium bg-[#A78BFA] text-[#1B1430] hover:bg-[#B4A0FB] transition-colors"
                >
                  Import media
                </button>
              </div>
            ) : filtered.length === 0 ? (
              <div className="flex items-center justify-center h-24 text-xs text-muted-foreground">
                No assets match "{search}"
              </div>
            ) : (
              <div className="py-1">
                {folders.map((folder) => {
                  const folderFiles = filtered.filter((f) => f.folderId === folder.id);
                  return (
                    <FolderItem
                      key={folder.id}
                      folder={folder}
                      files={folderFiles}
                      onAdd={handleAddToTimeline}
                      onDelete={handleRemove}
                      onMoveToFolder={handleMoveToFolder}
                      onRename={renameFolder}
                      onDeleteFolder={removeFolder}
                      selectedId={selectedId}
                      onSelect={setSelectedId}
                      view={view}
                      folders={folders}
                      onShowFolderPicker={handleShowFolderPicker}
                    />
                  );
                })}
                {renderGroup("Videos", videos, <Video className="w-3 h-3" />)}
                {renderGroup("Images", images, <Image className="w-3 h-3" />)}
                {renderGroup("Audio", audios, <FileAudio className="w-3 h-3" />)}
                {renderGroup("Adjustment Layers", adjustments, <Layers className="w-3 h-3" />)}
                {renderGroup("Color Mattes", colorMattes, <Palette className="w-3 h-3" />)}
              </div>
            )}
          </div>

          {/* Footer: single create button */}
          <div className="flex items-center gap-1 px-2 py-2 border-t border-border/30">
            <button
              onClick={(e) => {
                e.stopPropagation();
                setCreateMenu({ x: e.clientX, y: e.clientY - 140 });
              }}
              className="flex items-center gap-1.5 px-3 py-2 rounded-md text-[11px] font-medium bg-[#202027] hover:bg-[#292932] text-foreground transition-[background-color,border-color,color] w-full justify-center border border-[#34343E] hover:border-[#3F3F4B]"
              title="Create new item"
            >
              <Plus className="w-3.5 h-3.5" />
              Create New
            </button>
          </div>

          {/* Create context menu */}
          {createMenu && (
            <ContextMenu
              x={createMenu.x}
              y={createMenu.y}
              onClose={() => setCreateMenu(null)}
              items={[
                { label: "Folder", icon: <FolderPlus className="w-3.5 h-3.5" />, onClick: handleCreateFolder },
                { label: "Adjustment Layer", icon: <Layers className="w-3.5 h-3.5 text-gray-400" />, onClick: handleCreateAdjustment },
                { label: "Color Matte", icon: <Palette className="w-3.5 h-3.5" />, onClick: () => { setCreateMenu(null); setShowColorPicker(true); } },
              ]}
            />
          )}

          {/* Color picker modal */}
          {showColorPicker && <ColorPickerModal onSelect={handleCreateColorMatte} onClose={() => setShowColorPicker(false)} />}

          {/* Folder picker context menu */}
          {folderPicker && (
            <ContextMenu
              x={folderPicker.x}
              y={folderPicker.y}
              onClose={() => setFolderPicker(null)}
              items={[
                { label: "None (root)", icon: <Folder className="w-3 h-3" />, onClick: () => { moveFileToFolder(folderPicker.fileId, null); setFolderPicker(null); } },
                ...folders.map((f) => ({
                  label: f.name,
                  icon: <FolderOpen className="w-3 h-3" />,
                  onClick: () => { moveFileToFolder(folderPicker.fileId, f.id); setFolderPicker(null); },
                })),
              ]}
            />
          )}
        </>
      ) : (
        <EffectsTab />
      )}

      <RecordScreenDialog
        open={recorderOpen}
        onOpenChange={setRecorderOpen}
        onIngested={(result) => {
          if (!result.ok) return;
          void import("sonner").then(({ toast }) =>
            toast.success("Screen recording added to the timeline"),
          );
        }}
      />
    </div>
  );
};

export default ProjectPanel;



