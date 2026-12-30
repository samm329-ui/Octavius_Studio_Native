"use client";

import { useEffect, useSyncExternalStore, useState, type ReactNode } from "react";
import {
  ChevronRight,
  Folder,
  Keyboard,
  Layers,
  MemoryStick,
  Monitor,
  Palette,
  Play,
  RotateCcw,
  Ruler,
  Settings,
  Tag,
  Volume2,
  X,
  type LucideIcon,
} from "lucide-react";
import { useTheme } from "next-themes";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  PREVIEW_QUALITY_MODES,
  RENDERING_PROFILES,
  getPreviewQuality,
  subscribePreviewQuality,
} from "../player/preview-quality";
import { setNativePreviewRenderingProfile } from "../player/native-preview-driver";
import {
  listAudioOutputDevices,
  selectAudioOutputDevice,
  type AudioOutputDeviceView,
} from "../bridge/native-audio-output";
import { perfModeEnabled, setPerfMode } from "../utils/perf-mode";
import {
  getAppPreferences,
  getRenderingProfile,
  resetAppPreferences,
  setPlaybackQuality,
  setRenderingProfile,
  setSnapByDefault,
  subscribeAppPreferences,
} from "./app-preferences";
import { cn } from "@/lib/utils";

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onOpenShortcuts: () => void;
  initialCategory?: string;
  /** Opens the existing Project Settings dialog (mounted beside this one). */
  onOpenProjectSettings?: () => void;
}

const CATEGORIES = [
  { id: "General", icon: Settings },
  { id: "Appearance", icon: Palette },
  { id: "Audio", icon: Volume2 },
  { id: "Playback", icon: Play },
  { id: "Timeline", icon: Ruler },
  { id: "Media", icon: Folder },
  { id: "Memory", icon: MemoryStick },
  { id: "Graphics", icon: Monitor },
  { id: "Keyboard", icon: Keyboard },
  { id: "Labels", icon: Tag },
] as const;

type Category = (typeof CATEGORIES)[number]["id"];

const CATEGORY_IDS: Category[] = CATEGORIES.map((c) => c.id);

const UNAVAILABLE: Partial<Record<Category, string>> = {
  Media: "Import behaviour is not configurable in this build.",
  Memory: "Memory limits are managed by the native preview budget, not a user preference.",
  Graphics: "GPU selection is not implemented in this build.",
  Labels: "Clip and track label colours are not configurable in this build.",
};

const rowCls =
  "flex w-full items-center gap-3 rounded-[6px] border border-[#272B31] bg-[#1C1F24] px-3 py-2.5";
const rowInteractiveCls = "transition-colors hover:border-[#30343B] focus-visible:ring-1 focus-visible:ring-[#7771A8] focus-visible:outline-none";
const rowIconCls = "size-4 shrink-0 text-[#A1A6B0]";
const rowLabelCls = "flex-1 text-left text-[12px] font-medium text-[#E6E8ED]";
const rowStateCls = "text-[12px] text-[#777E89]";
const checkboxCls = "size-4 shrink-0 cursor-pointer accent-[#8B78D6]";

function NavRow({
  icon: Icon,
  label,
  onClick,
}: {
  icon: LucideIcon;
  label: string;
  onClick: () => void;
}) {
  return (
    <button type="button" onClick={onClick} className={cn(rowCls, rowInteractiveCls)}>
      <Icon className={rowIconCls} />
      <span className={rowLabelCls}>{label}</span>
      <ChevronRight className="size-5 shrink-0 text-[#777E89]" />
    </button>
  );
}

function ToggleRow({
  icon: Icon,
  label,
  checked,
  onCheckedChange,
  showState = true,
}: {
  icon: LucideIcon;
  label: string;
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  showState?: boolean;
}) {
  return (
    <label className={cn(rowCls, "cursor-pointer")}>
      <Icon className={rowIconCls} />
      <span className={rowLabelCls}>{label}</span>
      {showState && <span className={rowStateCls}>{checked ? "On" : "Off"}</span>}
      <input type="checkbox" checked={checked} onChange={(e) => onCheckedChange(e.target.checked)} className={checkboxCls} />
    </label>
  );
}

function SectionNote({ children }: { children: ReactNode }) {
  return <p className="text-sm leading-relaxed text-[#777E89]">{children}</p>;
}

/** Global preferences only — never reads or writes project/sequence state. */
export function PreferencesDialog({ open, onOpenChange, onOpenShortcuts, initialCategory, onOpenProjectSettings }: Props) {
  const [category, setCategory] = useState<Category>("General");

  const [autoKeyframe, setAutoKeyframe] = useState(
    () => typeof localStorage === "undefined" || localStorage.getItem("octavius.autoKeyframe") !== "0",
  );
  const [perfMode, setPerfModeState] = useState(() => perfModeEnabled());
  const [audioDevices, setAudioDevices] = useState<AudioOutputDeviceView[]>([]);
  const [audioLoading, setAudioLoading] = useState(false);
  const [audioError, setAudioError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setCategory(
      CATEGORY_IDS.find((c) => c === initialCategory) ?? "General",
    );
    setAutoKeyframe(typeof localStorage === "undefined" || localStorage.getItem("octavius.autoKeyframe") !== "0");
    setPerfModeState(perfModeEnabled());
  }, [open, initialCategory]);

  useEffect(() => {
    if (!open || category !== "Audio") return;
    let cancelled = false;
    setAudioLoading(true);
    setAudioError(null);
    void listAudioOutputDevices()
      .then((devices) => {
        if (!cancelled) setAudioDevices(devices);
      })
      .finally(() => {
        if (!cancelled) setAudioLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open, category]);
  const { theme, setTheme } = useTheme();
  const prefs = useSyncExternalStore(subscribeAppPreferences, getAppPreferences, getAppPreferences);
  const qualitySnapshot = useSyncExternalStore(
    subscribePreviewQuality,
    getPreviewQuality,
    getPreviewQuality,
  );

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        showCloseButton={false}
        className="flex h-[min(680px,92vh)] w-full max-w-[min(1000px,calc(100%-2rem))] flex-col gap-0 overflow-hidden rounded-[7px] border-[#272B31] bg-[#17191E] p-0 shadow-2xl sm:max-w-[min(1000px,calc(100%-2rem))]"
      >
        <div className="flex shrink-0 items-center gap-3 border-b border-[#272B31] px-5 py-4">
          <div className="flex size-8 shrink-0 items-center justify-center rounded-[6px] border border-[#272B31] bg-[#1C1F24] shadow-[inset_0_1px_0_rgba(255,255,255,0.05)]">
            <Settings className="size-4 text-[#A1A6B0]" />
          </div>
          <div className="min-w-0">
            <DialogTitle className="text-[15px] leading-tight font-semibold text-[#E6E8ED]">
              Preferences
            </DialogTitle>
            <DialogDescription className="mt-0.5 text-[12px] text-[#A1A6B0]">
              Settings that this build actually persists. Project-level settings live in Project Settings.
            </DialogDescription>
          </div>
          <DialogClose asChild>
            <button
              type="button"
              aria-label="Close"
              className="ml-auto flex size-7 shrink-0 items-center justify-center rounded-[5px] border border-[#272B31] bg-[#1C1F24] text-[#A1A6B0] transition-colors hover:text-white focus-visible:ring-1 focus-visible:ring-[#7771A8] focus-visible:outline-none"
            >
              <X className="size-4" />
            </button>
          </DialogClose>
        </div>

        <div className="flex min-h-0 flex-1 flex-col md:flex-row">
          <nav
            aria-label="Preference categories"
            className="flex shrink-0 flex-row flex-wrap gap-1.5 border-b border-[#272B31]/80 px-3 py-3 md:w-[220px] md:flex-col md:flex-nowrap md:border-r md:border-b-0 md:px-3 md:py-5"
          >
            {CATEGORIES.map(({ id, icon: Icon }) => {
              const selected = category === id;
              return (
                <button
                  key={id}
                  type="button"
                  aria-current={selected ? "page" : undefined}
                  onClick={() => setCategory(id)}
                  className={cn(
                    "relative flex items-center gap-2.5 rounded-[5px] px-3 py-2 text-left text-[12px] transition-colors focus-visible:ring-1 focus-visible:ring-[#7771A8] focus-visible:outline-none",
                    selected
                      ? "bg-[#292438] font-medium text-[#E6E8ED] shadow-[inset_0_0_0_1px_#51466F]"
                      : "text-[#A1A6B0] hover:bg-white/[0.04] hover:text-[#E6E8ED]",
                  )}
                >
                  {selected && <span className="absolute inset-y-2 left-0 w-[3px] rounded-full bg-[#8B78D6]" />}
                  <Icon className={cn("size-4 shrink-0", selected ? "text-[#B7A9E8]" : "text-[#777E89]")} />
                  {id}
                </button>
              );
            })}
          </nav>

          <div className="min-w-0 flex-1 space-y-3 overflow-y-auto px-7 py-6">
            {category === "General" && (
              <>
                <SectionNote>
                  Application preferences are stored globally and survive project changes and restarts.
                </SectionNote>
                {onOpenProjectSettings && (
                  <NavRow
                    icon={Settings}
                    label="Project Settings (canvas, frame rate, project name)"
                    onClick={onOpenProjectSettings}
                  />
                )}
                <ToggleRow
                  icon={Layers}
                  label={`Auto keyframe: ${autoKeyframe ? "On" : "Off"}`}
                  showState={false}
                  checked={autoKeyframe}
                  onCheckedChange={(checked) => {
                    setAutoKeyframe(checked);
                    try { localStorage.setItem("octavius.autoKeyframe", checked ? "1" : "0"); } catch { /* storage unavailable */ }
                  }}
                />
                <ToggleRow
                  icon={Play}
                  label={`Quiet perf mode: ${perfMode ? "On" : "Off"} (takes effect on next load)`}
                  showState={false}
                  checked={perfMode}
                  onCheckedChange={(checked) => {
                    setPerfModeState(checked);
                    setPerfMode(checked);
                  }}
                />
                <button
                  type="button"
                  onClick={() => {
                    resetAppPreferences();
                    setNativePreviewRenderingProfile(getRenderingProfile());
                    setTheme("system");
                  }}
                  className={cn(rowCls, rowInteractiveCls)}
                >
                  <RotateCcw className={rowIconCls} />
                  <span className={rowLabelCls}>Restore preference defaults</span>
                </button>
              </>
            )}

            {category === "Appearance" && (
              <div className={rowCls}>
                <Palette className={rowIconCls} />
                <span className={rowLabelCls}>Color theme</span>
                <Select value={theme ?? "system"} onValueChange={setTheme}>
                  <SelectTrigger className="w-40 rounded-[5px] border-[#272B31] bg-[#202329] px-2.5 text-[12px] text-[#E6E8ED] shadow-[inset_0_1px_3px_rgba(0,0,0,0.45)] focus-visible:border-[#7771A8] focus-visible:ring-[#7771A8]/35 data-[size=default]:h-[28px] dark:bg-[#202329] dark:hover:bg-[#252930]">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="system">System</SelectItem>
                    <SelectItem value="dark">Dark</SelectItem>
                    <SelectItem value="light">Light</SelectItem>
                  </SelectContent>
                </Select>
              </div>
            )}

            {category === "Playback" && (
              <>
                <div className="text-[12px] font-medium text-[#A1A6B0]">Playback resolution</div>
                <div className="flex flex-wrap gap-2" role="group" aria-label="Playback resolution">
                  {PREVIEW_QUALITY_MODES.map((mode) => {
                    const selected = qualitySnapshot === mode.id;
                    return (
                      <button
                        key={mode.id}
                        type="button"
                        aria-pressed={selected}
                        onClick={() => setPlaybackQuality(mode.id)}
                        className={cn(
                          "h-[28px] flex-1 rounded-[5px] border px-3 text-[12px] transition-colors focus-visible:ring-1 focus-visible:ring-[#7771A8] focus-visible:outline-none",
                          selected
                            ? "border-[#51466F] bg-[#292438] font-medium text-[#E6E8ED]"
                            : "border-[#272B31] bg-[#1C1F24] text-[#A1A6B0] hover:border-[#30343B] hover:text-[#E6E8ED]",
                        )}
                      >
                        {mode.id}
                      </button>
                    );
                  })}
                </div>
                <div className="text-[12px] font-medium text-[#A1A6B0]">Rendering precision</div>
                <div className="flex flex-wrap gap-2" role="group" aria-label="Rendering precision">
                  {RENDERING_PROFILES.map((profile) => {
                    const selected = prefs.rendering.profile === profile.id;
                    return (
                      <button
                        key={profile.id}
                        type="button"
                        aria-pressed={selected}
                        title={profile.title}
                        onClick={() => {
                          setRenderingProfile(profile.id);
                          setNativePreviewRenderingProfile(profile.id);
                        }}
                        className={cn(
                          "h-[28px] flex-1 rounded-[5px] border px-3 text-[12px] transition-colors focus-visible:ring-1 focus-visible:ring-[#7771A8] focus-visible:outline-none",
                          selected
                            ? "border-[#51466F] bg-[#292438] font-medium text-[#E6E8ED]"
                            : "border-[#272B31] bg-[#1C1F24] text-[#A1A6B0] hover:border-[#30343B] hover:text-[#E6E8ED]",
                        )}
                      >
                        {profile.label}
                      </button>
                    );
                  })}
                </div>
                <SectionNote>
                  FP16 quality selects linear-light RGBA16F working pixels. Unsupported operations fail
                  explicitly; it does not recover precision from 8-bit sources.
                </SectionNote>
              </>
            )}

            {category === "Audio" && (
              <>
                <div className={rowCls}>
                  <Volume2 className={rowIconCls} />
                  <span className={rowLabelCls}>Monitor output device</span>
                  <Select
                    value={audioDevices.find((device) => device.selected)?.name ?? "__default__"}
                    disabled={audioLoading}
                    onValueChange={(value) => {
                      setAudioLoading(true);
                      setAudioError(null);
                      void selectAudioOutputDevice(value === "__default__" ? null : value)
                        .then((devices) => setAudioDevices(devices))
                        .catch((error: unknown) => {
                          setAudioError(error instanceof Error ? error.message : String(error));
                        })
                        .finally(() => setAudioLoading(false));
                    }}
                  >
                    <SelectTrigger className="w-64 rounded-[5px] border-[#272B31] bg-[#202329] px-2.5 text-[12px] text-[#E6E8ED] shadow-[inset_0_1px_3px_rgba(0,0,0,0.45)] focus-visible:border-[#7771A8] focus-visible:ring-[#7771A8]/35 data-[size=default]:h-[28px] dark:bg-[#202329] dark:hover:bg-[#252930]">
                      <SelectValue placeholder={audioLoading ? "Enumerating…" : "Choose a device"} />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="__default__">System default</SelectItem>
                      {audioDevices.map((device) => (
                        <SelectItem key={device.name} value={device.name}>
                          {device.name}
                          {device.isDefault ? " (system default)" : ""}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
                <SectionNote>
                  Changes switch the live transport immediately. If a device is unplugged, the session
                  falls back to the system default on its next open.
                </SectionNote>
                {audioError && (
                  <p role="alert" className="text-sm text-[#E88B8B]">{audioError}</p>
                )}
              </>
            )}

            {category === "Timeline" && (
              <ToggleRow
                icon={Ruler}
                label="Snap enabled by default"
                checked={prefs.timeline.snapByDefault}
                onCheckedChange={setSnapByDefault}
              />
            )}

            {category === "Keyboard" && (
              <>
                <SectionNote>Keyboard shortcut overrides are stored globally.</SectionNote>
                <NavRow icon={Keyboard} label="Edit shortcuts…" onClick={onOpenShortcuts} />
              </>
            )}

            {UNAVAILABLE[category] && <SectionNote>{UNAVAILABLE[category]}</SectionNote>}
          </div>
        </div>

        <div className="flex shrink-0 items-center justify-end border-t border-[#272B31] bg-[#131519] px-5 py-3">
          <Button
            onClick={() => onOpenChange(false)}
            className="h-[32px] w-[110px] rounded-[5px] border border-[#272B31] bg-[#1C1F24] text-[12px] text-[#E6E8ED] hover:bg-[#252930] hover:text-white max-sm:w-auto max-sm:flex-1"
          >
            Close
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
