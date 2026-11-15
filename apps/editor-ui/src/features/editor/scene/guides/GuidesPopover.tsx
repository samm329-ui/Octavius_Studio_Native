"use client";

import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Eye, EyeOff, Grid3x3, Upload, Trash2, RotateCcw } from "lucide-react";
import React, { useCallback, useRef, useState } from "react";
import { setGuides } from "../../engine/commands";
import { useEngineDispatch, useEngineSelector } from "../../engine/engine-provider";
import { promptEditorText } from "../../editor-notice";
import { ASPECT_PRESETS, SAFE_ZONE_PRESETS } from "./guide-constants";
import type { CompositionGuideType, PreviewGuideState } from "./types";

const COMPOSITION_OPTIONS: Array<{ value: CompositionGuideType; label: string }> = [
  { value: "none", label: "None" },
  { value: "thirds", label: "Rule of Thirds" },
  { value: "golden", label: "Golden Ratio" },
  { value: "center", label: "Center Cross" },
  { value: "diagonals", label: "Diagonals" },
  { value: "grid4x4", label: "4 × 4 Grid" },
];

const GuidesPopover: React.FC<{
  triggerClassName?: string;
}> = ({ triggerClassName }) => {
  const [open, setOpen] = useState(false);
  const dispatch = useEngineDispatch();
  const guides = useEngineSelector(
    (s) => (s as unknown as { ui: { guides: PreviewGuideState } }).ui?.guides ?? null,
  );
  const fileInputRef = useRef<HTMLInputElement>(null);

  const g = guides;
  if (!g) return null;

  const anyOn = g.composition.enabled || g.aspectRatio.enabled || g.safeZone.enabled || g.customOverlay.enabled;

  const update = useCallback(
    (patch: Parameters<typeof setGuides>[0]) => dispatch(setGuides(patch)),
    [dispatch],
  );

  const handleImportPng = useCallback(() => {
    fileInputRef.current?.click();
  }, []);

  const onFilePicked = useCallback(
    async (e: React.ChangeEvent<HTMLInputElement>) => {
      const file = e.target.files?.[0];
      if (!file) return;
      e.target.value = "";
      if (!file.type.startsWith("image/")) return;

      // Revoke previous blob URL to avoid leak
      if (g.customOverlay.assetId?.startsWith("blob:")) {
        try { URL.revokeObjectURL(g.customOverlay.assetId); } catch { /* ignore */ }
      }

      // For small files (<400KB) store as data URL so it survives reload.
      // Larger files use blob URL (session-only) to avoid localStorage quota blowout.
      if (file.size < 400_000) {
        const reader = new FileReader();
        reader.onload = () => {
          const dataUrl = reader.result as string;
          update({ customOverlay: { assetId: dataUrl, enabled: true, opacity: 1, scale: 1, position: { x: 0.5, y: 0.5 } } });
        };
        reader.readAsDataURL(file);
      } else {
        const objectUrl = URL.createObjectURL(file);
        update({ customOverlay: { assetId: objectUrl, enabled: true, opacity: 1, scale: 1, position: { x: 0.5, y: 0.5 } } });
      }
    },
    [g.customOverlay.assetId, update],
  );

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          title={g.visible ? "Guides on — click to configure" : "Guides off — click to configure"}
          className={
            triggerClassName ??
            `flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-white/[0.05] focus-visible:outline focus-visible:outline-1 focus-visible:outline-[rgba(167,139,250,0.55)] ${g.visible && anyOn ? "text-[#A78BFA]" : "text-[var(--pc-text-secondary)]"}`
          }
        >
          <Grid3x3 className="h-[13px] w-[13px]" />
        </button>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        side="top"
        sideOffset={8}
        collisionPadding={12}
        avoidCollisions={true}
        className="w-[300px] max-h-[min(60vh,440px)] overflow-hidden bg-[#1A1B1F] border-white/10 p-0 text-[#E6E6EC] flex flex-col"
      >
        <div className="flex-1 overflow-auto p-3 space-y-4 min-h-0">
          {/* Master */}
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              {g.visible ? <Eye className="h-4 w-4 text-[#A78BFA]" /> : <EyeOff className="h-4 w-4 text-white/40" />}
              <span className="text-[12px] font-semibold tracking-wide">Guides</span>
            </div>
            <Switch
              checked={g.visible}
              onCheckedChange={(v) => update({ visible: v })}
              aria-label="Toggle all guides"
            />
          </div>

          <div className={g.visible ? "" : "opacity-40 pointer-events-none"}>
            {/* Composition */}
            <section className="space-y-2 rounded-md border border-white/[0.06] bg-white/[0.02] p-2.5">
              <div className="flex items-center justify-between">
                <Label className="text-[11px] font-semibold uppercase tracking-wider text-white/70">Composition</Label>
                <Switch
                  checked={g.composition.enabled}
                  onCheckedChange={(v) => update({ composition: { enabled: v } })}
                  aria-label="Toggle composition guide"
                />
              </div>

              <Select
                value={g.composition.type}
                onValueChange={(v) => update({ composition: { type: v as CompositionGuideType, enabled: v !== "none" } })}
              >
                <SelectTrigger className="h-7 text-[12px] bg-white/[0.04] border-white/10">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent className="bg-[#1E1F24] border-white/10">
                  {COMPOSITION_OPTIONS.map((o) => (
                    <SelectItem key={o.value} value={o.value} className="text-[12px]">
                      {o.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>

              <div className="space-y-1.5 pt-1">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] text-white/60">Opacity</span>
                  <span className="text-[11px] tabular-nums text-white/50">{Math.round(g.composition.opacity * 100)}%</span>
                </div>
                <Slider
                  value={[g.composition.opacity * 100]}
                  min={10}
                  max={100}
                  step={1}
                  onValueChange={([v]) => update({ composition: { opacity: v / 100 } })}
                  className="h-1"
                />
              </div>

              <div className="space-y-1.5">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] text-white/60">Line width</span>
                  <span className="text-[11px] tabular-nums text-white/50">{Number(g.composition.lineWidth).toFixed(1)}px</span>
                </div>
                <Slider
                  value={[g.composition.lineWidth]}
                  min={0.5}
                  max={4}
                  step={0.5}
                  onValueChange={([v]) => update({ composition: { lineWidth: v } })}
                  className="py-1"
                />
              </div>

              <div className="flex items-center gap-2 pt-1">
                <span className="text-[11px] text-white/60">Color</span>
                <input
                  type="color"
                  value={rgbaToHex(g.composition.color)}
                  onChange={(e) => update({ composition: { color: hexToRgba(e.target.value, g.composition.color) } })}
                  className="h-6 w-8 rounded border border-white/10 bg-transparent p-0.5"
                  aria-label="Guide color"
                />
              </div>
            </section>

            {/* Aspect Ratio */}
            <section className="space-y-2 rounded-md border border-white/[0.06] bg-white/[0.02] p-2.5">
              <div className="flex items-center justify-between">
                <Label className="text-[11px] font-semibold uppercase tracking-wider text-white/70">Aspect Ratio</Label>
                <Switch
                  checked={g.aspectRatio.enabled}
                  onCheckedChange={(v) => update({ aspectRatio: { enabled: v, preset: v ? g.aspectRatio.preset ?? "16:9" : g.aspectRatio.preset, ratio: v ? (g.aspectRatio.ratio ?? 16 / 9) : g.aspectRatio.ratio } })}
                  aria-label="Toggle aspect ratio"
                />
              </div>

              <div className="grid grid-cols-3 gap-1.5">
                {ASPECT_PRESETS.map((p) => {
                  const active = g.aspectRatio.enabled && g.aspectRatio.preset === p.id;
                  return (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() =>
                        update({
                          aspectRatio: { enabled: true, preset: p.id as PreviewGuideState["aspectRatio"]["preset"], ratio: p.ratio },
                        })
                      }
                      className={`rounded border px-2 py-1.5 text-[11px] font-medium leading-none transition-colors ${active ? "bg-[#A78BFA]/20 border-[#A78BFA]/40 text-white" : "bg-white/[0.04] border-white/10 text-white/70 hover:bg-white/[0.07]"}`}
                    >
                      {p.id}
                    </button>
                  );
                })}
                <button
                  type="button"
                  onClick={async () => {
                    const raw = await promptEditorText(
                      "Custom aspect ratio (e.g. 21:9 or 2.35)",
                      "21:9",
                    );
                    if (!raw) return;
                    const r = parseCustomRatio(raw);
                    if (!r) return;
                    update({ aspectRatio: { enabled: true, preset: "custom", customRatio: r, ratio: r } });
                  }}
                  className={`rounded border px-2 py-1.5 text-[11px] font-medium leading-none ${g.aspectRatio.preset === "custom" ? "bg-[#A78BFA]/20 border-[#A78BFA]/40 text-white" : "bg-white/[0.04] border-white/10 text-white/70 hover:bg-white/[0.07]"}`}
                >
                  Custom
                </button>
              </div>

              {g.aspectRatio.enabled && (
                <>
                  <div className="space-y-1.5 pt-1">
                    <div className="flex items-center justify-between">
                      <span className="text-[11px] text-white/60">Mask opacity</span>
                      <span className="text-[11px] tabular-nums text-white/50">{Math.round(g.aspectRatio.maskOpacity * 100)}%</span>
                    </div>
                    <Slider
                      value={[g.aspectRatio.maskOpacity * 100]}
                      min={0}
                      max={80}
                      step={1}
                      onValueChange={([v]) => update({ aspectRatio: { maskOpacity: v / 100 } })}
                      className="h-1"
                    />
                  </div>
                  <label className="flex items-center gap-2 text-[11px] text-white/70">
                    <input
                      type="checkbox"
                      checked={g.aspectRatio.borderEnabled}
                      onChange={(e) => update({ aspectRatio: { borderEnabled: e.target.checked } })}
                      className="accent-[#A78BFA]"
                    />
                    Show border
                  </label>
                </>
              )}
            </section>

            {/* Safe Zones */}
            <section className="space-y-2 rounded-md border border-white/[0.06] bg-white/[0.02] p-2.5">
              <div className="flex items-center justify-between">
                <Label className="text-[11px] font-semibold uppercase tracking-wider text-white/70">Safe Zones</Label>
                <Switch
                  checked={g.safeZone.enabled}
                  onCheckedChange={(v) => update({ safeZone: { enabled: v, presetId: v ? g.safeZone.presetId ?? "generic" : g.safeZone.presetId } })}
                  aria-label="Toggle safe zones"
                />
              </div>

              <Select
                value={g.safeZone.presetId ?? undefined}
                onValueChange={(v) => update({ safeZone: { presetId: v, enabled: true } })}
              >
                <SelectTrigger className="h-7 text-[12px] bg-white/[0.04] border-white/10">
                  <SelectValue placeholder="Select preset" />
                </SelectTrigger>
                <SelectContent className="bg-[#1E1F24] border-white/10">
                  {SAFE_ZONE_PRESETS.map((p) => (
                    <SelectItem key={p.id} value={p.id} className="text-[12px]">
                      {p.name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>

              {g.safeZone.enabled && g.safeZone.presetId && (
                <div className="grid grid-cols-2 gap-1.5 pt-1">
                  {(["action", "title", "subtitle", "platform"] as const).map((k) => (
                    <label key={k} className="flex items-center gap-1.5 text-[11px] text-white/70">
                      <input
                        type="checkbox"
                        checked={g.safeZone.visibleKinds[k]}
                        onChange={(e) => update({ safeZone: { visibleKinds: { [k]: e.target.checked } as Partial<PreviewGuideState["safeZone"]["visibleKinds"]> } })}
                        className="accent-[#A78BFA]"
                      />
                      <span className="capitalize">{k}</span>
                    </label>
                  ))}
                </div>
              )}

              <div className="space-y-1.5 pt-1">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] text-white/60">Opacity</span>
                  <span className="text-[11px] tabular-nums text-white/50">{Math.round(g.safeZone.opacity * 100)}%</span>
                </div>
                <Slider
                  value={[g.safeZone.opacity * 100]}
                  min={10}
                  max={100}
                  step={1}
                  onValueChange={([v]) => update({ safeZone: { opacity: v / 100 } })}
                  className="h-1"
                />
              </div>
            </section>

            {/* Custom Overlay */}
            <section className="space-y-2 rounded-md border border-white/[0.06] bg-white/[0.02] p-2.5">
              <div className="flex items-center justify-between">
                <Label className="text-[11px] font-semibold uppercase tracking-wider text-white/70">Custom Overlay</Label>
                <Switch
                  checked={g.customOverlay.enabled}
                  onCheckedChange={(v) => update({ customOverlay: { enabled: v } })}
                  aria-label="Toggle custom overlay"
                />
              </div>

              <input ref={fileInputRef} type="file" accept="image/png,image/svg+xml,image/webp,image/jpeg" className="hidden" onChange={onFilePicked} />

              <div className="flex gap-1.5">
                <button
                  type="button"
                  onClick={handleImportPng}
                  className="inline-flex flex-1 items-center justify-center gap-1.5 rounded border border-white/10 bg-white/[0.04] px-2 py-1.5 text-[11px] font-medium text-white/80 hover:bg-white/[0.07]"
                >
                  <Upload className="h-3 w-3" />
                  {g.customOverlay.assetId ? "Replace" : "Import PNG"}
                </button>
                {g.customOverlay.assetId && (
                  <button
                    type="button"
                    onClick={() => {
                      if (g.customOverlay.assetId?.startsWith("blob:")) {
                        try { URL.revokeObjectURL(g.customOverlay.assetId); } catch { /* ignore */ }
                      }
                      update({ customOverlay: { assetId: null, enabled: false } });
                    }}
                    className="inline-flex items-center justify-center rounded border border-white/10 bg-white/[0.04] px-2 py-1.5 text-white/60 hover:bg-white/[0.07]"
                    title="Remove overlay"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                )}
              </div>

              {g.customOverlay.assetId && (
                <p className="truncate text-[10px] text-white/40" title={g.customOverlay.assetId}>
                  {g.customOverlay.assetId.slice(0, 48)}
                </p>
              )}

              <div className="space-y-1.5">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] text-white/60">Opacity</span>
                  <span className="text-[11px] tabular-nums text-white/50">{Math.round(g.customOverlay.opacity * 100)}%</span>
                </div>
                <Slider
                  value={[g.customOverlay.opacity * 100]}
                  min={0}
                  max={100}
                  step={1}
                  onValueChange={([v]) => update({ customOverlay: { opacity: v / 100 } })}
                  className="h-1"
                />
              </div>

              <div className="space-y-1.5">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] text-white/60">Scale</span>
                  <span className="text-[11px] tabular-nums text-white/50">{g.customOverlay.scale.toFixed(2)}×</span>
                </div>
                <Slider
                  value={[g.customOverlay.scale * 100]}
                  min={25}
                  max={300}
                  step={1}
                  onValueChange={([v]) => update({ customOverlay: { scale: v / 100 } })}
                  className="h-1"
                />
              </div>

              <div className="grid grid-cols-2 gap-2">
                <div className="space-y-1">
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] text-white/60">X</span>
                    <span className="text-[11px] tabular-nums text-white/50">{Math.round(g.customOverlay.position.x * 100)}%</span>
                  </div>
                  <Slider
                    value={[g.customOverlay.position.x * 100]}
                    min={0}
                    max={100}
                    step={1}
                    onValueChange={([v]) => update({ customOverlay: { position: { x: v / 100, y: g.customOverlay.position.y } } })}
                    className="h-1"
                  />
                </div>
                <div className="space-y-1">
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] text-white/60">Y</span>
                    <span className="text-[11px] tabular-nums text-white/50">{Math.round(g.customOverlay.position.y * 100)}%</span>
                  </div>
                  <Slider
                    value={[g.customOverlay.position.y * 100]}
                    min={0}
                    max={100}
                    step={1}
                    onValueChange={([v]) => update({ customOverlay: { position: { x: g.customOverlay.position.x, y: v / 100 } } })}
                    className="h-1"
                  />
                </div>
              </div>

              <button
                type="button"
                onClick={() => update({ customOverlay: { scale: 1, position: { x: 0.5, y: 0.5 }, opacity: 1 } })}
                className="inline-flex w-full items-center justify-center gap-1 rounded border border-white/10 bg-white/[0.03] px-2 py-1 text-[11px] text-white/60 hover:bg-white/[0.06]"
              >
                <RotateCcw className="h-3 w-3" />
                Reset position & scale
              </button>
            </section>
          </div>
        </div>
        {/* Footer — Done closes the popover */}
        <div className="flex justify-end border-t border-white/[0.06] bg-[#1A1B1F] px-3 py-2.5 shrink-0">
          <button
            type="button"
            onClick={() => setOpen(false)}
            className="rounded-md bg-[#A78BFA] px-4 py-1.5 text-[12px] font-semibold text-[#1B1430] hover:bg-[#B4A0FB] transition-colors"
          >
            Done
          </button>
        </div>
      </PopoverContent>
    </Popover>
  );
};

function rgbaToHex(c: string): string {
  const m = c.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
  if (!m) return "#ffffff";
  const toHex = (n: number) => n.toString(16).padStart(2, "0");
  return `#${toHex(+m[1])}${toHex(+m[2])}${toHex(+m[3])}`;
}

function hexToRgba(hex: string, prev: string): string {
  const m = prev.match(/rgba?\(.*,\s*([\d.]+)\s*\)/);
  const a = m ? m[1] : "0.85";
  const r = parseInt(hex.slice(1, 3), 16);
  const g = parseInt(hex.slice(3, 5), 16);
  const b = parseInt(hex.slice(5, 7), 16);
  return `rgba(${r},${g},${b},${a})`;
}

function parseCustomRatio(s: string): number | null {
  const t = s.trim();
  // "21:9" or "2.39:1" or "1.85"
  if (t.includes(":")) {
    const [a, b] = t.split(":").map((x) => parseFloat(x));
    if (!Number.isFinite(a) || !Number.isFinite(b) || b === 0) return null;
    return a / b;
  }
  const v = parseFloat(t);
  if (!Number.isFinite(v) || v <= 0) return null;
  return v;
}

export default GuidesPopover;
