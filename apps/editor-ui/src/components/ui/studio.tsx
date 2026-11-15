"use client";

/**
 * studio.tsx — Studio Design System primitives.
 *
 * One canonical implementation per control, shared by the Inspector,
 * Keyframes, Curve, Effects, Media Browser, Timeline and every other surface.
 * Tokens: accent #A78BFA (active), surfaces #101014/#141419/#17171C/#202027,
 * borders #34343E/#2E2E37, Inter 10-11px for controls, tabular numerals.
 *
 * Existing primitives are re-exported rather than duplicated:
 *   StudioNumericInput → NumericField
 *   StudioToggle       → Switch (accent-tokened Radix switch)
 *   StudioTooltip      → studio-styled wrapper around ui/tooltip
 */

import * as React from "react";
import { cn } from "@/lib/utils";
import { Slider } from "./slider";
import { NumericField } from "./numeric-field";
import { Switch } from "./switch";
import { Tooltip, TooltipTrigger, TooltipContent, TooltipProvider } from "./tooltip";
import { Popover, PopoverTrigger, PopoverContent } from "./popover";
import { ToggleGroup, ToggleGroupItem } from "./toggle-group";
import { ChevronDown, ChevronRight } from "lucide-react";

/* ── StudioSlider ──────────────────────────────────────────────────────
 * The one slider. 3px track, 9px thumb, accent range. */
export const STUDIO_SLIDER_CLASS =
  "h-0.5 [&_[data-slot=slider-track]]:h-[3px] [&_[data-slot=slider-range]]:bg-[#A78BFA] " +
  "[&_[data-slot=slider-thumb]]:size-[9px] [&_[data-slot=slider-thumb]]:border-[#A78BFA] " +
  "[&_[data-slot=slider-thumb]]:bg-[#1B1430]";

export type StudioSliderProps = React.ComponentProps<typeof Slider>;

export const StudioSlider: React.FC<StudioSliderProps> = ({ className, ...props }) => (
  <Slider className={cn(STUDIO_SLIDER_CLASS, className)} {...props} />
);

/* ── StudioNumericInput ────────────────────────────────────────────── */
export const StudioNumericInput = NumericField;
export type StudioNumericInputProps = React.ComponentProps<typeof NumericField>;

/* ── StudioToggle ───────────────────────────────────────────────────── */
export const StudioToggle = Switch;

/* ── StudioTooltip ──────────────────────────────────────────────────── */
export const StudioTooltip: React.FC<{
  label: React.ReactNode;
  side?: "top" | "bottom" | "left" | "right";
  children: React.ReactNode;
}> = ({ label, side = "top", children }) => (
  <TooltipProvider delayDuration={250}>
    <Tooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent
        side={side}
        className="rounded-md border border-white/[0.08] bg-[#1E1E24] px-2 py-1 text-[10px] font-medium text-zinc-200 shadow-md"
      >
        {label}
      </TooltipContent>
    </Tooltip>
  </TooltipProvider>
);

/* ── StudioDropdown ───────────────────────────────────────────────────
 * Trigger + content with studio chrome. Caller renders the trigger as a
 * plain child (PopoverTrigger asChild). */
export const StudioDropdownContent: React.FC<
  React.ComponentProps<typeof PopoverContent> & { align?: "start" | "center" | "end" }
> = ({ className, align = "start", ...props }) => (
  <PopoverContent
    align={align}
    className={cn(
      "z-[300] w-56 p-1 rounded-md border border-white/[0.08] bg-[#1E1E24] text-zinc-200 shadow-xl",
      className,
    )}
    {...props}
  />
);
export const StudioDropdown = Object.assign(Popover, {
  Trigger: PopoverTrigger,
  Content: StudioDropdownContent,
});

/* Studio dropdown row — menu item used inside StudioDropdownContent. */
export const StudioDropdownItem: React.FC<{
  icon?: React.ReactNode;
  label: React.ReactNode;
  shortcut?: string;
  danger?: boolean;
  onSelect?: () => void;
  className?: string;
}> = ({ icon, label, shortcut, danger, onSelect, className }) => (
  <button
    type="button"
    onClick={onSelect}
    className={cn(
      "flex h-7 w-full items-center gap-2 rounded px-1.5 text-left text-[11px] transition-colors",
      danger ? "text-red-400 hover:bg-red-500/10" : "text-zinc-200 hover:bg-white/[0.06]",
      className,
    )}
  >
    {icon ? <span className="flex h-4 w-4 flex-none items-center justify-center text-muted-foreground">{icon}</span> : null}
    <span className="min-w-0 flex-1 truncate">{label}</span>
    {shortcut ? (
      <kbd className="flex-none text-[9px] font-mono text-muted-foreground/70">{shortcut}</kbd>
    ) : null}
  </button>
);

/* ── StudioIconButton ─────────────────────────────────────────────────
 * Icon-only button: fixed geometry, required accessible name, optional
 * active (accent) and danger states. */
export const StudioIconButton: React.FC<
  React.ButtonHTMLAttributes<HTMLButtonElement> & {
    label: string;
    isActive?: boolean;
    danger?: boolean;
    size?: "sm" | "md";
  }
> = ({ label, isActive, danger, size = "md", className, children, type = "button", ...props }) => (
  <button
    type={type}
    aria-label={label}
    aria-pressed={isActive}
    title={label}
    className={cn(
      "flex flex-none items-center justify-center rounded-md transition-colors",
      size === "sm" ? "h-6 w-6" : "h-7 w-7",
      isActive
        ? "bg-[rgba(167,139,250,0.14)] text-[#A78BFA]"
        : danger
          ? "text-muted-foreground/70 hover:bg-red-500/10 hover:text-red-400"
          : "text-muted-foreground/70 hover:bg-white/[0.05] hover:text-foreground",
      "disabled:pointer-events-none disabled:opacity-25",
      className,
    )}
    {...props}
  >
    {children}
  </button>
);

/* ── StudioSegmentedControl ─────────────────────────────────────────── */
export const StudioSegmentedControl = ToggleGroup;
export const StudioSegmentedItem = ToggleGroupItem;

/* ── StudioSection ───────────────────────────────────────────────────
 * Collapsible section header, uppercase label + chevron. The canonical
 * accordion header for every panel section.
 *
 * `actions` renders as a sibling of the toggle button (never inside it) so
 * sections can put interactive controls in the header without nesting
 * <button> in <button>. */
export const StudioSection: React.FC<{
  title: React.ReactNode;
  defaultOpen?: boolean;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  className?: string;
  children: React.ReactNode;
  actions?: React.ReactNode;
}> = ({ title, defaultOpen = true, open, onOpenChange, className, children, actions }) => {
  const [internalOpen, setInternalOpen] = React.useState(defaultOpen);
  const controlled = open !== undefined;
  const isOpen = controlled ? open : internalOpen;
  const toggle = () => {
    if (controlled) onOpenChange?.(!open);
    else setInternalOpen((v) => !v);
  };
  return (
    <div className={cn("border-b border-white/[0.04]", className)}>
      <div className="flex h-7 w-full items-center">
        <button
          type="button"
          onClick={toggle}
          aria-expanded={isOpen}
          className="flex h-7 min-w-0 flex-1 items-center gap-1.5 px-2 text-[9px] font-medium uppercase tracking-[0.08em] text-white/40 transition-colors hover:text-white/70"
        >
          {isOpen ? <ChevronDown className="h-3 w-3 shrink-0 opacity-60" /> : <ChevronRight className="h-3 w-3 shrink-0 opacity-60" />}
          <span className="min-w-0 flex-1 truncate text-left">{title}</span>
        </button>
        {actions ? <div className="flex h-7 flex-none items-center gap-1 pr-1.5">{actions}</div> : null}
      </div>
      {isOpen ? <div className="pb-1.5 pt-0.5">{children}</div> : null}
    </div>
  );
};

/* ── StudioEffectCard ─────────────────────────────────────────────────
 * Card shell for one applied effect: header (icon + name + bypass + reset)
 * over a parameter body. Caller owns behavior; the card owns geometry. */
export const StudioEffectCard: React.FC<{
  icon?: React.ReactNode;
  title: React.ReactNode;
  enabled: boolean;
  onToggleEnabled: () => void;
  onReset?: () => void;
  headerActions?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
}> = ({ icon, title, enabled, onToggleEnabled, onReset, headerActions, children, className }) => (
  <div
    className={cn(
      "mx-1 my-1 overflow-hidden rounded-md border border-white/[0.05] bg-white/[0.02]",
      !enabled && "opacity-50",
      className,
    )}
  >
    <div className="flex h-8 items-center gap-1 border-b border-white/[0.04] pr-1">
      <StudioIconButton
        label={enabled ? "Bypass effect" : "Enable effect"}
        isActive={enabled}
        size="sm"
        className="ml-1"
        onClick={onToggleEnabled}
      >
        {icon ?? (
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" className="h-3.5 w-3.5" aria-hidden="true">
            <path d="M13 2L3 14h7l-1 8 11-13h-7l1-7z" />
          </svg>
        )}
      </StudioIconButton>
      <span className="min-w-0 flex-1 truncate text-[10px] font-medium text-white/80">{title}</span>
      {headerActions}
      {onReset ? (
        <StudioIconButton label="Reset parameters" size="sm" onClick={onReset}>
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" className="h-3.5 w-3.5" aria-hidden="true">
            <path d="M3 12a9 9 0 1 0 3-6.7L3 8" />
            <path d="M3 3v5h5" />
          </svg>
        </StudioIconButton>
      ) : null}
    </div>
    <div className="px-1.5 py-1">{children}</div>
  </div>
);

/* ── StudioAssetRow ──────────────────────────────────────────────────
 * One asset row: icon + name + fixed-width metadata column + actions. */
export const StudioAssetRow: React.FC<{
  icon?: React.ReactNode;
  name: string;
  meta?: React.ReactNode;
  selected?: boolean;
  actions?: React.ReactNode;
  onClick?: () => void;
  onDoubleClick?: () => void;
  onContextMenu?: (e: React.MouseEvent) => void;
  className?: string;
  children?: React.ReactNode;
}> = ({ icon, name, meta, selected, actions, onClick, onDoubleClick, onContextMenu, className, children }) => (
  <div
    role="option"
    aria-selected={selected}
    onClick={onClick}
    onDoubleClick={onDoubleClick}
    onContextMenu={onContextMenu}
    className={cn(
      "flex h-8 cursor-pointer items-center gap-2 border-l-2 px-3 text-[11px] transition-colors",
      selected
        ? "border-[#A78BFA] bg-[rgba(167,139,250,0.10)]"
        : "border-transparent hover:bg-white/[0.03]",
      className,
    )}
  >
    {icon ? <span className="flex h-4 w-4 flex-none items-center justify-center text-muted-foreground">{icon}</span> : null}
    <span className="min-w-0 flex-1 truncate text-foreground">{name}</span>
    {children}
    {meta ? <span className="w-[112px] flex-none text-right text-[10px] tabular-nums text-muted-foreground/80">{meta}</span> : null}
    {actions ? <span className="flex flex-none items-center">{actions}</span> : null}
  </div>
);
