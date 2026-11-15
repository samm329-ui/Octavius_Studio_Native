"use client";

import { useEffect, useRef, useState, useLayoutEffect } from "react";
import { createPortal } from "react-dom";
import { cn } from "@/lib/utils";
import { 
  Scissors, Copy, Clipboard, Trash2, Play, Film, 
  Clock, Link2, Layers, Unlink, Merge, FolderOpen,
  Eye, EyeOff, Lock, Unlock, Volume2, VolumeX,
  Move, FastForward, Layers2, Plus, Check
} from "lucide-react";

export const LABEL_COLORS: Record<string, string> = {
  aqua: "#7CD9C5",
  blue: "#5B8FF9",
  cyan: "#22D3EE",
  green: "#34D399",
  magenta: "#D946EF",
  merged: "#FF6B9D",
  olive: "#A3B565",
  orange: "#F59E0B",
  purple: "#A78BFA",
  red: "#EF4444",
  rose: "#FB7185",
  sky: "#38BDF8",
  tan: "#D6B58D",
  yellow: "#FACC15",
};

// Maps the display name shown in the menu ("Sky Blue", "Aqua", etc.) to the
// canonical key stored on the clip ("sky", "aqua", ...). The clip payload
// keeps the lowercase key so existing data continues to render correctly.
export const LABEL_NAME_TO_KEY: Record<string, string> = {
  "Aqua": "aqua",
  "Blue": "blue",
  "Cyan": "cyan",
  "Green": "green",
  "Magenta": "magenta",
  "Olive": "olive",
  "Orange": "orange",
  "Purple": "purple",
  "Red": "red",
  "Rose": "rose",
  "Sky Blue": "sky",
  "Tan": "tan",
  "Yellow": "yellow",
};

interface ClipContextMenuProps {
  x: number;
  y: number;
  clipId: string;
  clipName: string;
  clipType: string;
  isEnabled: boolean;
  isLocked: boolean;
  isLinked: boolean;
  onClose: () => void;
  onCut: () => void;
  onCopy: () => void;
  onPaste: () => void;
  onClear: () => void;
  onRippleDelete: () => void;
  onToggleEnable: () => void;
  onToggleLink: () => void;
  onMerge: () => void;
  onUnmerge: () => void;
  isMergeable: boolean;
  isUnmergeable: boolean;
  onRename: () => void;
  onSpeedDuration: () => void;
  onNest: () => void;
  onLabel: (color: string) => void;
  // Phase 5: `onRender` / `onRestoreUnrendered` are gone with the WebM segment
  // cache — see the note at the menu item list below.
  onAutoCutSilence: () => void;
  onScaleToFrame: () => void;
  onFitToFrame: () => void;
  onSelectTrackClips: () => void;
  onAddTrack?: () => void;
  onRotoscope?: () => void;
  onGroup?: () => void;
  onUngroup?: () => void;
  isGrouped?: boolean;
  onRenderInToOut?: () => void;
}

interface MenuItem {
  label?: string;
  icon?: any;
  onClick?: () => void;
  disabled?: boolean;
  checked?: boolean;
  separator?: boolean;
  submenu?: MenuItem[];
}

export default function ClipContextMenu({
  x,
  y,
  clipId,
  clipName,
  clipType,
  isEnabled,
  isLocked,
  isLinked,
  onClose,
  onCut,
  onCopy,
  onPaste,
  onClear,
  onRippleDelete,
  onToggleEnable,
  onToggleLink,
  onMerge,
  onUnmerge,
  isMergeable,
  isUnmergeable,
  onRename,
  onSpeedDuration,
  onNest,
  onLabel,
  onAutoCutSilence,
  onScaleToFrame,
  onFitToFrame,
  onSelectTrackClips,
  onAddTrack,
  onRotoscope,
  onGroup,
  onUngroup,
  isGrouped,
  onRenderInToOut,
}: ClipContextMenuProps) {
  const menuRef = useRef<HTMLDivElement>(null);
  const submenuRef = useRef<HTMLDivElement>(null);
  const [activeSubmenu, setActiveSubmenu] = useState<{ label: string; rect: DOMRect; side: "right" | "left" } | null>(null);
  const submenuWidth = 140;

  useEffect(() => {
    const handlePointerDown = (e: PointerEvent) => {
      if (menuRef.current && menuRef.current.contains(e.target as Node)) return;
      if (submenuRef.current && submenuRef.current.contains(e.target as Node)) return;
      onClose();
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onClose();
      }
    };

    document.addEventListener("pointerdown", handlePointerDown, true);
    document.addEventListener("keydown", handleKeyDown);

    return () => {
      document.removeEventListener("pointerdown", handlePointerDown, true);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [onClose]);

  // Viewport-clamped position — measured after mount so both X and Y stay on-screen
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

  const menuItems: MenuItem[] = [
    { label: "Cut", icon: Scissors, onClick: onCut },
    { label: "Copy", icon: Copy, onClick: onCopy },
    { label: "Paste", icon: Clipboard, onClick: onPaste },
    { label: "Paste Attributes...", icon: Clipboard, disabled: true },
    { separator: true },
    { label: "Remove Attributes...", disabled: true },
    { label: "Clear", icon: Trash2, onClick: onClear },
    { label: "Ripple Delete", icon: Move, onClick: onRippleDelete },
    { separator: true },
    { label: "Render Previews In-to-Out", onClick: onRenderInToOut },
    { separator: true },
    { label: "Auto Cut Silence", icon: Scissors, onClick: onAutoCutSilence, disabled: clipType === "text" || clipType === "image" || clipType === "caption" },
    { label: "Rotoscope Subject...", icon: Scissors, onClick: onRotoscope, disabled: clipType !== "video" },
    { separator: true },
    { 
      label: "Enable", 
      icon: isEnabled ? Eye : EyeOff, 
      checked: isEnabled,
      onClick: onToggleEnable 
    },
    { label: "Link", icon: isLinked ? Link2 : Unlink, checked: isLinked, onClick: onToggleLink },
    { label: "Group", icon: Layers, onClick: onGroup, disabled: !onGroup },
    { label: "Ungroup", icon: Unlink, onClick: onUngroup, disabled: !onUngroup },
    { separator: true },
    { label: "Select Track Clips", icon: Layers, onClick: onSelectTrackClips },
    { label: "Add Track...", icon: Plus, onClick: onAddTrack },
    { separator: true },
    { label: "Synchronize", disabled: true },
    { label: "Merge Clips...", icon: Merge, onClick: onMerge, disabled: !isMergeable },
    { label: "Unmerge", icon: Merge, onClick: onUnmerge, disabled: !isUnmergeable },
    { label: "Nest...", icon: Layers2, onClick: onNest },
    { label: "Make Subsequence", disabled: true },
    { separator: true },
    { 
      label: "Label", 
      submenu: [
        { label: "Aqua", onClick: () => onLabel("aqua") },
        { label: "Blue", onClick: () => onLabel("blue") },
        { label: "Cyan", onClick: () => onLabel("cyan") },
        { label: "Green", onClick: () => onLabel("green") },
        { label: "Magenta", onClick: () => onLabel("magenta") },
        { label: "Olive", onClick: () => onLabel("olive") },
        { label: "Orange", onClick: () => onLabel("orange") },
        { label: "Purple", onClick: () => onLabel("purple") },
        { label: "Red", onClick: () => onLabel("red") },
        { label: "Rose", onClick: () => onLabel("rose") },
        { label: "Sky Blue", onClick: () => onLabel("sky") },
        { label: "Tan", onClick: () => onLabel("tan") },
        { label: "Yellow", onClick: () => onLabel("yellow") },
        { separator: true },
        { label: "None", onClick: () => onLabel("") },
      ] 
    },
    { separator: true },
    { label: "Speed/Duration...", icon: Clock, onClick: onSpeedDuration },
    { separator: true },
    { label: "Scale to Frame Size", onClick: onScaleToFrame },
    { label: "Fit to Frame", onClick: onFitToFrame },
    { label: "Fill Frame", disabled: true },
    { label: "Adjustment Layer", disabled: true },
    { separator: true },
    { label: "Rename...", onClick: onRename },
  ];

  const renderMenuItem = (item: MenuItem, index: number) => {
    if (item.separator) {
      return <div key={index} className="h-px bg-border/50 my-1" />;
    }

    const Icon = item.icon;
    const hasSubmenu = item.submenu && item.submenu.length > 0;
    const isActive = activeSubmenu?.label === item.label;

    return (
      <div key={item.label ?? `item-${index}`} className="relative">
        <button
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            e.nativeEvent.stopImmediatePropagation();
            if (!item.disabled && item.onClick) {
              item.onClick();
              onClose();
            }
          }}
          onMouseEnter={(e) => {
            if (!hasSubmenu) return;
            const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
            const wouldOverflow = rect.right + submenuWidth > window.innerWidth;
            setActiveSubmenu({ label: item.label ?? "", rect, side: wouldOverflow ? "left" : "right" });
          }}
          className={cn(
            "w-full px-2 py-1 flex items-center justify-between text-xs transition-colors",
            item.disabled 
              ? "opacity-40 cursor-not-allowed" 
              : "hover:bg-white/5"
          )}
        >
          <div className="flex items-center gap-2">
            <span className="flex w-4 items-center">{item.checked !== undefined && item.checked && <Check className="h-3 w-3 text-[#A78BFA]" strokeWidth={2.2} aria-hidden />}</span>
            {Icon && <Icon className="w-3 h-3 text-muted-foreground" />}
            <span className={item.checked ? "font-medium" : ""}>{item.label}</span>
          </div>
          {hasSubmenu && <span className="text-muted-foreground">▶</span>}
        </button>
        {hasSubmenu && isActive && activeSubmenu && (
          <div
            ref={submenuRef}
            onMouseEnter={() => setActiveSubmenu((prev) => prev && { ...prev })}
            onMouseLeave={() => setActiveSubmenu(null)}
            className="fixed z-[110] bg-sidebar border border-border rounded-md shadow-2xl py-1 min-w-[140px]"
            style={{
              top: Math.max(8, activeSubmenu.rect.top),
              ...(activeSubmenu.side === "right"
                ? { left: activeSubmenu.rect.right + 4 }
                : { left: Math.max(8, activeSubmenu.rect.left - 4 - submenuWidth) }),
            }}
          >
            {item.submenu!.map((subItem, i) => {
              if (subItem.separator) {
                return <div key={i} className="h-px bg-border/50 my-1" />;
              }
              const subLabel = subItem.label ?? "";
              const swatchColor = LABEL_COLORS[LABEL_NAME_TO_KEY[subLabel] ?? subLabel.toLowerCase()];
              return (
                <button
                  key={subItem.label}
                  onClick={(e) => {
                    e.stopPropagation();
                    subItem.onClick?.();
                    onClose();
                  }}
                  className="w-full px-2 py-1 flex items-center gap-2 text-xs hover:bg-white/5"
                >
                  {swatchColor && (
                    <span
                      className="w-3 h-3 rounded-sm border border-white/20 shrink-0"
                      style={{ backgroundColor: swatchColor }}
                    />
                  )}
                  <span>{subItem.label}</span>
                </button>
              );
            })}
          </div>
        )}
      </div>
    );
  };

  return createPortal(
    <div
      ref={menuRef}
      onMouseDown={(e) => e.stopPropagation()}
      className={cn(
        "fixed z-[10001] min-w-[220px] max-h-[70vh] bg-sidebar border border-border rounded-md shadow-xl",
        "py-1 overflow-y-auto scrollbar-thin animate-in fade-in slide-in-from-top-1 duration-100"
      )}
      style={{ left: pos.x, top: pos.y }}
    >
      <style>{`
        .scrollbar-thin::-webkit-scrollbar { width: 4px; }
        .scrollbar-thin::-webkit-scrollbar-track { background: transparent; }
        .scrollbar-thin::-webkit-scrollbar-thumb { background: #333; border-radius: 2px; }
      `}</style>
      {menuItems.map((item, index) => renderMenuItem(item, index))}
    </div>,
    document.body
  );
}

