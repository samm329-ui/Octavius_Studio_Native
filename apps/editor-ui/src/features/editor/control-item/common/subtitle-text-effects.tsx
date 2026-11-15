/**
 * common/subtitle-text-effects.tsx — Stroke, Shadow layers, Glow layers
 */

import React, { useState } from "react";
import { X } from "lucide-react";
import { Switch } from "@/components/ui/switch";
import { Slider } from "@/components/ui/slider";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";

interface IShadowLayer {
  color: string;
  x: number;
  y: number;
  blur: number;
  opacity: number;
}

interface IGlowLayer {
  color: string;
  blur: number;
  opacity: number;
  spread: number;
}

interface IStroke {
  enabled: boolean;
  color: string;
  width: number;
  opacity: number;
}

interface SubtitleTextEffectsProps {
  clipId: string;
  details: Record<string, unknown>;
  onPropertyChange: (key: string, value: unknown) => void;
}

const SubtitleTextEffects: React.FC<SubtitleTextEffectsProps> = ({
  clipId,
  details,
  onPropertyChange,
}) => {
  // Stroke
  const stroke = (details.stroke as IStroke) || {
    enabled: false,
    color: "#000000",
    width: 2,
    opacity: 1,
  };

  // Shadow layers
  const shadowLayers = (details.shadowLayers as IShadowLayer[]) || [];
  const boxShadow = details.boxShadow as IShadowLayer | undefined;
  // Convert legacy single shadow to layers if needed
  const effectiveShadowLayers =
    shadowLayers.length > 0
      ? shadowLayers
      : boxShadow
      ? [{ ...boxShadow, opacity: (boxShadow as any).opacity ?? 1 }]
      : [];

  // Glow layers
  const glowLayers = (details.glowLayers as IGlowLayer[]) || [];
  const glow = details.glow as { enabled?: boolean; color?: string; blur?: number; opacity?: number } | undefined;
  const effectiveGlowLayers =
    glowLayers.length > 0
      ? glowLayers
      : glow?.enabled
      ? [{ color: glow.color || "#ffffff", blur: glow.blur || 14, opacity: glow.opacity || 1, spread: 0 }]
      : [];

  const [strokeOpen, setStrokeOpen] = useState(true);
  const [shadowOpen, setShadowOpen] = useState(true);
  const [glowOpen, setGlowOpen] = useState(true);

  return (
    <div className="flex flex-col gap-3">
      {/* === STROKE === */}
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between">
          <span className="text-[10px] text-muted-foreground uppercase tracking-wider">
            Stroke
          </span>
          <div className="flex items-center gap-2">
            <Switch
              checked={stroke.enabled}
              onCheckedChange={(checked) =>
                onPropertyChange("stroke", { ...stroke, enabled: checked })
              }
              className="scale-75"
            />
            <button
              onClick={() => setStrokeOpen(!strokeOpen)}
              className="text-[9px] text-zinc-500 hover:text-zinc-300"
            >
              {strokeOpen ? "−" : "+"}
            </button>
          </div>
        </div>
        {stroke.enabled && strokeOpen && (
          <div className="flex flex-col gap-2 pl-2 border-l border-white/10">
            {/* Stroke Color */}
            <div className="flex items-center gap-2">
              <span className="text-[10px] text-zinc-500 w-10">Color</span>
              <Popover>
                <PopoverTrigger asChild>
                  <button
                    className="w-5 h-5 rounded border border-white/20 flex-none"
                    style={{ backgroundColor: stroke.color }}
                  />
                </PopoverTrigger>
                <PopoverContent className="w-56 p-2" side="left">
                  <input
                    type="color"
                    value={stroke.color}
                    onChange={(e) =>
                      onPropertyChange("stroke", { ...stroke, color: e.target.value })
                    }
                    className="w-full h-24 cursor-pointer rounded"
                  />
                </PopoverContent>
              </Popover>
              <input
                type="text"
                value={stroke.color}
                onChange={(e) => {
                  if (/^#[0-9A-Fa-f]{6}$/.test(e.target.value)) {
                    onPropertyChange("stroke", { ...stroke, color: e.target.value });
                  }
                }}
                className="flex-1 bg-white/5 border border-white/10 rounded px-1.5 py-0.5 text-[9px] text-zinc-400 font-mono focus:outline-none"
                maxLength={7}
              />
            </div>
            {/* Stroke Width */}
            <div className="flex items-center gap-2">
              <span className="text-[10px] text-zinc-500 w-10">Width</span>
              <Slider
                value={[stroke.width]}
                onValueChange={([v]) =>
                  onPropertyChange("stroke", { ...stroke, width: v })
                }
                min={0}
                max={20}
                step={0.5}
                className="flex-1"
              />
              <span className="text-[9px] text-zinc-400 font-mono w-6 text-right">
                {stroke.width}
              </span>
            </div>
            {/* Stroke Opacity */}
            <div className="flex items-center gap-2">
              <span className="text-[10px] text-zinc-500 w-10">Opacity</span>
              <Slider
                value={[stroke.opacity * 100]}
                onValueChange={([v]) =>
                  onPropertyChange("stroke", { ...stroke, opacity: v / 100 })
                }
                min={0}
                max={100}
                step={1}
                className="flex-1"
              />
              <span className="text-[9px] text-zinc-400 font-mono w-6 text-right">
                {Math.round(stroke.opacity * 100)}%
              </span>
            </div>
          </div>
        )}
      </div>

      {/* === SHADOW === */}
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between">
          <span className="text-[10px] text-muted-foreground uppercase tracking-wider">
            Shadow
          </span>
          <div className="flex items-center gap-2">
            <button
              onClick={() => {
                const newLayers = [
                  ...effectiveShadowLayers,
                  { color: "#000000", x: 2, y: 2, blur: 4, opacity: 0.5 },
              ];
              onPropertyChange("shadowLayers", newLayers);
            }}
              className="text-[9px] text-emerald-400 hover:text-emerald-300"
            >
              + Add
            </button>
            <button
              onClick={() => setShadowOpen(!shadowOpen)}
              className="text-[9px] text-zinc-500 hover:text-zinc-300"
            >
              {shadowOpen ? "−" : "+"}
            </button>
          </div>
        </div>
        {shadowOpen && effectiveShadowLayers.length > 0 && (
          <div className="flex flex-col gap-2 pl-2 border-l border-white/10">
            {effectiveShadowLayers.map((layer, idx) => (
              <ShadowLayer
                key={idx}
                layer={layer}
                index={idx}
                onChange={(updated) => {
                  const newLayers = [...effectiveShadowLayers];
                  newLayers[idx] = updated;
                  onPropertyChange("shadowLayers", newLayers);
                }}
                onRemove={() => {
                  const newLayers = effectiveShadowLayers.filter((_, i) => i !== idx);
                  onPropertyChange("shadowLayers", newLayers);
                }}
              />
            ))}
          </div>
        )}
        {shadowOpen && effectiveShadowLayers.length === 0 && (
          <div className="text-[9px] text-zinc-600 pl-2">
            No shadow layers. Click + Add to create one.
          </div>
        )}
      </div>

      {/* === GLOW === */}
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between">
          <span className="text-[10px] text-muted-foreground uppercase tracking-wider">
            Glow
          </span>
          <div className="flex items-center gap-2">
            <button
              onClick={() => {
                const newLayers = [
                  ...effectiveGlowLayers,
                  { color: "#ffffff", blur: 14, opacity: 0.8, spread: 0 },
              ];
              onPropertyChange("glowLayers", newLayers);
            }}
              className="text-[9px] text-emerald-400 hover:text-emerald-300"
          >
              + Add
            </button>
            <button
              onClick={() => setGlowOpen(!glowOpen)}
              className="text-[9px] text-zinc-500 hover:text-zinc-300"
            >
              {glowOpen ? "−" : "+"}
            </button>
          </div>
        </div>
        {glowOpen && effectiveGlowLayers.length > 0 && (
          <div className="flex flex-col gap-2 pl-2 border-l border-white/10">
            {effectiveGlowLayers.map((layer, idx) => (
              <GlowLayer
                key={idx}
                layer={layer}
                index={idx}
                onChange={(updated) => {
                  const newLayers = [...effectiveGlowLayers];
                  newLayers[idx] = updated;
                  onPropertyChange("glowLayers", newLayers);
                }}
                onRemove={() => {
                  const newLayers = effectiveGlowLayers.filter((_, i) => i !== idx);
                  onPropertyChange("glowLayers", newLayers);
                }}
              />
            ))}
          </div>
        )}
        {glowOpen && effectiveGlowLayers.length === 0 && (
          <div className="text-[9px] text-zinc-600 pl-2">
            No glow layers. Click + Add to create one.
          </div>
        )}
      </div>
    </div>
  );
};

/* --- Shadow Layer Sub-component --- */
const ShadowLayer: React.FC<{
  layer: IShadowLayer;
  index: number;
  onChange: (l: IShadowLayer) => void;
  onRemove: () => void;
}> = ({ layer, index, onChange, onRemove }) => (
  <div className="flex flex-col gap-1.5 pb-2 border-b border-white/5 last:border-0">
    <div className="flex items-center justify-between">
      <span className="text-[9px] text-zinc-500">Layer {index + 1}</span>
      <button
        onClick={onRemove}
        className="text-[9px] text-red-400/60 hover:text-red-400"
      ><X className="h-2.5 w-2.5" strokeWidth={2} aria-hidden /></button>
    </div>
    {/* Color */}
    <div className="flex items-center gap-2">
      <span className="text-[9px] text-zinc-500 w-8">Color</span>
      <Popover>
        <PopoverTrigger asChild>
          <button
            className="w-4 h-4 rounded border border-white/20 flex-none"
            style={{ backgroundColor: layer.color }}
          />
        </PopoverTrigger>
        <PopoverContent className="w-56 p-2" side="left">
          <input
            type="color"
            value={layer.color}
            onChange={(e) => onChange({ ...layer, color: e.target.value })}
            className="w-full h-20 cursor-pointer rounded"
          />
        </PopoverContent>
      </Popover>
      <input
        type="text"
        value={layer.color}
        onChange={(e) => {
          if (/^#[0-9A-Fa-f]{6}$/.test(e.target.value)) {
            onChange({ ...layer, color: e.target.value });
          }
        }}
        className="flex-1 bg-white/5 border border-white/10 rounded px-1 py-0.5 text-[8px] text-zinc-400 font-mono focus:outline-none"
        maxLength={7}
      />
    </div>
    {/* X */}
    <div className="flex items-center gap-2">
      <span className="text-[9px] text-zinc-500 w-8">X</span>
      <Slider
        value={[layer.x]}
        onValueChange={([v]) => onChange({ ...layer, x: v })}
        min={-50}
        max={50}
        step={0.5}
        className="flex-1"
      />
      <span className="text-[8px] text-zinc-400 font-mono w-6 text-right">{layer.x}</span>
    </div>
    {/* Y */}
    <div className="flex items-center gap-2">
      <span className="text-[9px] text-zinc-500 w-8">Y</span>
      <Slider
        value={[layer.y]}
        onValueChange={([v]) => onChange({ ...layer, y: v })}
        min={-50}
        max={50}
        step={0.5}
        className="flex-1"
      />
      <span className="text-[8px] text-zinc-400 font-mono w-6 text-right">{layer.y}</span>
    </div>
    {/* Blur */}
    <div className="flex items-center gap-2">
      <span className="text-[9px] text-zinc-500 w-8">Blur</span>
      <Slider
        value={[layer.blur]}
        onValueChange={([v]) => onChange({ ...layer, blur: v })}
        min={0}
        max={100}
        step={1}
        className="flex-1"
      />
      <span className="text-[8px] text-zinc-400 font-mono w-6 text-right">{layer.blur}</span>
    </div>
    {/* Opacity */}
    <div className="flex items-center gap-2">
      <span className="text-[9px] text-zinc-500 w-8">Alpha</span>
      <Slider
        value={[layer.opacity * 100]}
        onValueChange={([v]) => onChange({ ...layer, opacity: v / 100 })}
        min={0}
        max={100}
        step={1}
        className="flex-1"
      />
      <span className="text-[8px] text-zinc-400 font-mono w-6 text-right">
        {Math.round(layer.opacity * 100)}%
      </span>
    </div>
  </div>
);

/* --- Glow Layer Sub-component --- */
const GlowLayer: React.FC<{
  layer: IGlowLayer;
  index: number;
  onChange: (l: IGlowLayer) => void;
  onRemove: () => void;
}> = ({ layer, index, onChange, onRemove }) => (
  <div className="flex flex-col gap-1.5 pb-2 border-b border-white/5 last:border-0">
    <div className="flex items-center justify-between">
      <span className="text-[9px] text-zinc-500">Layer {index + 1}</span>
      <button
        onClick={onRemove}
        className="text-[9px] text-red-400/60 hover:text-red-400"
      ><X className="h-2.5 w-2.5" strokeWidth={2} aria-hidden /></button>
    </div>
    {/* Color */}
    <div className="flex items-center gap-2">
      <span className="text-[9px] text-zinc-500 w-8">Color</span>
      <Popover>
        <PopoverTrigger asChild>
          <button
            className="w-4 h-4 rounded border border-white/20 flex-none"
            style={{ backgroundColor: layer.color }}
          />
        </PopoverTrigger>
        <PopoverContent className="w-56 p-2" side="left">
          <input
            type="color"
            value={layer.color}
            onChange={(e) => onChange({ ...layer, color: e.target.value })}
            className="w-full h-20 cursor-pointer rounded"
          />
        </PopoverContent>
      </Popover>
      <input
        type="text"
        value={layer.color}
        onChange={(e) => {
          if (/^#[0-9A-Fa-f]{6}$/.test(e.target.value)) {
            onChange({ ...layer, color: e.target.value });
          }
        }}
        className="flex-1 bg-white/5 border border-white/10 rounded px-1 py-0.5 text-[8px] text-zinc-400 font-mono focus:outline-none"
        maxLength={7}
      />
    </div>
    {/* Blur / Size */}
    <div className="flex items-center gap-2">
      <span className="text-[9px] text-zinc-500 w-8">Size</span>
      <Slider
        value={[layer.blur]}
        onValueChange={([v]) => onChange({ ...layer, blur: v })}
        min={0}
        max={50}
        step={1}
        className="flex-1"
      />
      <span className="text-[8px] text-zinc-400 font-mono w-6 text-right">{layer.blur}</span>
    </div>
    {/* Opacity */}
    <div className="flex items-center gap-2">
      <span className="text-[9px] text-zinc-500 w-8">Alpha</span>
      <Slider
        value={[layer.opacity * 100]}
        onValueChange={([v]) => onChange({ ...layer, opacity: v / 100 })}
        min={0}
        max={100}
        step={1}
        className="flex-1"
      />
      <span className="text-[8px] text-zinc-400 font-mono w-6 text-right">
        {Math.round(layer.opacity * 100)}%
      </span>
    </div>
    {/* Spread */}
    <div className="flex items-center gap-2">
      <span className="text-[9px] text-zinc-500 w-8">Spread</span>
      <Slider
        value={[layer.spread]}
        onValueChange={([v]) => onChange({ ...layer, spread: v })}
        min={0}
        max={50}
        step={1}
        className="flex-1"
      />
      <span className="text-[8px] text-zinc-400 font-mono w-6 text-right">{layer.spread}</span>
    </div>
  </div>
);

export default SubtitleTextEffects;
