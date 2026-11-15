"use client";
// Part 1 of the split module (mechanical; logic unchanged).
import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { computeFrameBasedStyle, resolveGalleryAnimation } from "../../player/animated/css-keyframes";

export type AnimKind = {
  key: string;
  label: string;
  category: "slide" | "pop" | "zoom" | "type" | "spin" | "flip" | "rotate";
  keyframe: string;
  direction?: "normal" | "reverse";
  loop?: boolean;
  defaultDurationMs: number;
  defaultStaggerMs: number;
};

export const ANIMATIONS: AnimKind[] = [
  { key: "slideUp", label: "Slide Up", category: "slide", keyframe: "anim-slide-bottom", defaultDurationMs: 250, defaultStaggerMs: 40 },
  { key: "slideDown", label: "Slide Down", category: "slide", keyframe: "anim-slide-top", defaultDurationMs: 250, defaultStaggerMs: 40, direction: "reverse" },
  { key: "slideLeft", label: "Slide Left", category: "slide", keyframe: "anim-slide-right", defaultDurationMs: 250, defaultStaggerMs: 40 },
  { key: "slideRight", label: "Slide Right", category: "slide", keyframe: "anim-slide-left", defaultDurationMs: 250, defaultStaggerMs: 40 },
  { key: "popUp", label: "Pop Up", category: "pop", keyframe: "anim-pop-bounce", defaultDurationMs: 250, defaultStaggerMs: 35 },
  { key: "popDown", label: "Pop Down", category: "pop", keyframe: "anim-pop-bounce", defaultDurationMs: 250, defaultStaggerMs: 35, direction: "reverse" },
  { key: "zoomIn", label: "Zoom In", category: "zoom", keyframe: "anim-pop", defaultDurationMs: 220, defaultStaggerMs: 35 },
  { key: "zoomOut", label: "Zoom Out", category: "zoom", keyframe: "anim-pop", defaultDurationMs: 220, defaultStaggerMs: 35, direction: "reverse" },
  { key: "typewriter", label: "Typewriter", category: "type", keyframe: "anim-typewriter", defaultDurationMs: 400, defaultStaggerMs: 0 },
  { key: "spin", label: "Spin", category: "spin", keyframe: "anim-spin-loop", loop: true, defaultDurationMs: 1000, defaultStaggerMs: 0 },
  { key: "flip", label: "Flip", category: "flip", keyframe: "anim-flip-loop", loop: true, defaultDurationMs: 1000, defaultStaggerMs: 0 },
  { key: "rotation", label: "Rotation", category: "rotate", keyframe: "anim-rotate", defaultDurationMs: 300, defaultStaggerMs: 50 },
];

export const WORDS = ["Your", "Text", "Here"];

// â”€â”€ Slider â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
export interface SliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  onChange: (v: number) => void;
}

export const Slider: React.FC<SliderProps> = ({ label, value, min, max, step = 1, unit = "", onChange }) => {
  const pct = ((value - min) / (max - min)) * 100;
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between">
        <span className="text-[9px] text-muted-foreground">{label}</span>
        <span className="text-[9px] text-white/70 font-medium tabular-nums">
          {value}{unit}
        </span>
      </div>
      <div className="relative h-4 flex items-center group">
        <div className="absolute h-[3px] w-full rounded-full bg-white/10" />
        <div
          className="absolute h-[3px] rounded-full bg-[rgba(167,139,250,0.7)]"
          style={{ width: `${pct}%` }}
        />
        <input
          type="range"
          min={min}
          max={max}
          step={step}
          value={value}
          onChange={(e) => onChange(Number(e.target.value))}
          className="absolute w-full h-4 opacity-0 cursor-pointer z-10"
        />
        <div
          className="absolute w-3 h-3 rounded-full bg-white shadow-md border border-white/20 pointer-events-none transition-transform group-hover:scale-110"
          style={{ left: `calc(${pct}% - 6px)` }}
        />
      </div>
    </div>
  );
};

// â”€â”€ Word Selector Panel â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
export interface WordSelectorPanelProps {
  words: string[];
  selectedIndices: number[];
  onSelectionChange: (indices: number[]) => void;
}

export const WordSelectorPanel: React.FC<WordSelectorPanelProps> = ({
  words,
  selectedIndices,
  onSelectionChange,
}) => {
  const lastClickedIndex = useRef<number | null>(null);

  const handleWordClick = (index: number, e: React.MouseEvent) => {
    e.stopPropagation();
    if (e.shiftKey && lastClickedIndex.current !== null) {
      const start = Math.min(lastClickedIndex.current, index);
      const end = Math.max(lastClickedIndex.current, index);
      const rangeIndices = Array.from({ length: end - start + 1 }, (_, i) => start + i);
      const newSelection = [...new Set([...selectedIndices, ...rangeIndices])];
      onSelectionChange(newSelection);
    } else if (e.ctrlKey || e.metaKey) {
      const has = selectedIndices.includes(index);
      const next = has
        ? selectedIndices.filter((x) => x !== index)
        : [...selectedIndices, index];
      onSelectionChange(next);
    } else {
      const has = selectedIndices.includes(index);
      if (has) {
        onSelectionChange(selectedIndices.filter((x) => x !== index));
      } else {
        onSelectionChange([...selectedIndices, index]);
      }
    }
    lastClickedIndex.current = index;
  };

  return (
    <div
      className="relative w-full rounded overflow-hidden"
      style={{
        minHeight: 64,
        backgroundColor: "#171a21",
      }}
    >
      <div
        className="absolute inset-0 flex items-center justify-center"
        style={{ padding: "8px" }}
      >
        {words.length > 0 ? (
          <div
            style={{
              display: "flex",
              flexWrap: "wrap",
              gap: "4px",
              justifyContent: "center",
              alignItems: "center",
              width: "100%",
            }}
          >
            {words.map((w, i) => {
              const isSelected = selectedIndices.includes(i);
              return (
                <button
                  key={i}
                  type="button"
                  style={{
                    display: "inline-block",
                    padding: "2px 4px",
                    fontSize: 12,
                    fontWeight: 600,
                    color: "#ffffff",
                    cursor: "pointer",
                    border: isSelected ? "1px solid #4ea1ff" : "1px solid transparent",
                    borderRadius: "4px",
                    background: isSelected ? "rgba(78, 161, 255, 0.15)" : "transparent",
                    transition: "border-color 0.1s ease, box-shadow 0.1s ease, background-color 0.1s ease",
                    userSelect: "none",
                    lineHeight: "normal",
                  }}
                  onClick={(e) => handleWordClick(i, e)}
                >
                  {w}
                </button>
              );
            })}
          </div>
        ) : (
          <p className="text-[9px] text-muted-foreground text-center">
            No text
          </p>
        )}
      </div>
    </div>
  );
};

// â”€â”€ AnimCard â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
export interface AnimCardProps {
  item: AnimKind;
  isActive: boolean;
  clipDurationMs: number;
  clipStaggerMs: number;
  clipImpact: number;
  clipVariable: number;
  words: string[];
  animatedWordIndices: number[];
  onApply: () => void;
  onDurationChange: (ms: number) => void;
  onStaggerChange: (ms: number) => void;
  onImpactChange: (v: number) => void;
  onVariableChange: (v: number) => void;
  onWordSelectionChange: (indices: number[]) => void;
}

export const AnimCard: React.FC<AnimCardProps> = ({
  item, isActive, clipDurationMs, clipStaggerMs, clipImpact, clipVariable,
  words, animatedWordIndices,
  onApply, onDurationChange, onStaggerChange, onImpactChange, onVariableChange,
  onWordSelectionChange,
}) => {
  const [expanded, setExpanded] = useState(false);
  const [playing, setPlaying] = useState(false);
  const rafRef = useRef<number>(0);
  const startRef = useRef<number>(0);
  const [wordStyles, setWordStyles] = useState<React.CSSProperties[]>([]);

  const dur = clipDurationMs;
  const stagger = clipStaggerMs;
  const resolved = resolveGalleryAnimation(item.key);
  const isReverse = item.direction === "reverse";

  const animate = useCallback((timestamp: number) => {
    if (!startRef.current) startRef.current = timestamp;
    const elapsed = timestamp - startRef.current;

    const styles = WORDS.map((_, i) => {
      const wordDelay = i * stagger;
      const wordElapsed = Math.max(0, elapsed - wordDelay);

      if (item.loop) {
        const progress = (wordElapsed % dur) / dur;
        return computeFrameBasedStyle(resolved ?? item.key, progress, false, clipImpact, clipVariable);
      }

      const progress = Math.min(1, wordElapsed / dur);
      return computeFrameBasedStyle(resolved ?? item.key, progress, isReverse, clipImpact, clipVariable);
    });

    setWordStyles(styles);

    const totalMs = WORDS.length * stagger + dur;
    if (!item.loop && elapsed >= totalMs + 300) {
      setPlaying(false);
      return;
    }
    rafRef.current = requestAnimationFrame(animate);
  }, [dur, stagger, resolved, item.key, item.loop, isReverse, clipImpact, clipVariable]);

  useEffect(() => {
    if (!playing) {
      if (rafRef.current) cancelAnimationFrame(rafRef.current);
      return;
    }
    startRef.current = 0;
    rafRef.current = requestAnimationFrame(animate);
    return () => {
      if (rafRef.current) cancelAnimationFrame(rafRef.current);
    };
  }, [playing, animate]);

  useEffect(() => {
    const t = setTimeout(() => setPlaying(true), 100);
    return () => clearTimeout(t);
  }, []);

  useEffect(() => {
    if (!playing && !item.loop) {
      const t = setTimeout(() => setPlaying(true), 800);
      return () => clearTimeout(t);
    }
  }, [playing, item.loop]);

  // Replay when any param changes
  useEffect(() => {
    setPlaying(false);
    const t = setTimeout(() => setPlaying(true), 50);
    return () => clearTimeout(t);
  }, [dur, stagger, clipImpact, clipVariable]);

  const handleCardClick = () => {
    if (!isActive) {
      onApply();
    }
    setExpanded((prev) => !prev);
  };

  return (
    <div
      className={`flex flex-col rounded-lg overflow-hidden border transition-[border-color,background-color,box-shadow] ${
        isActive
          ? "border-[rgba(167,139,250,0.85)] ring-1 ring-[rgba(167,139,250,0.35)]"
          : "border-[rgba(255,255,255,0.06)] hover:border-[rgba(255,255,255,0.12)]"
      }`}
      style={{ background: "#1D1D23" }}
    >
      {/* Preview + label row */}
      <div
        onClick={handleCardClick}
        className="cursor-pointer"
      >
        <div
          className="w-full"
          style={{
            height: 84,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            background: "#0E0E12",
          }}
        >
          <div
            style={{
              display: "flex",
              gap: 6,
              fontSize: 15,
              fontWeight: 600,
              color: "white",
              fontFamily: "system-ui, -apple-system, sans-serif",
            }}
          >
            {WORDS.map((w, i) => (
              <span
                key={i}
                style={{
                  display: "inline-block",
                  padding: "2px 4px",
                  willChange: "transform, opacity",
                  ...wordStyles[i],
                }}
              >
                {w}
              </span>
            ))}
          </div>
        </div>
        <div className="px-2 py-1.5 flex items-center justify-between" style={{ background: "#1D1D23" }}>
          <div>
            <p className="text-[10px] font-medium truncate">{item.label}</p>
            <p className="text-[8px] text-muted-foreground capitalize">{item.category}</p>
          </div>
          <svg
            className={`w-3 h-3 text-muted-foreground transition-transform ${expanded ? "rotate-180" : ""}`}
            fill="none"
            viewBox="0 0 24 24"
            stroke="currentColor"
            strokeWidth={2}
          >
            <path strokeLinecap="round" strokeLinejoin="round" d="M19 9l-7 7-7-7" />
          </svg>
        </div>
      </div>

      {/* Expanded controls */}
      {expanded && isActive && (
        <div
          className="px-3 py-2.5 flex flex-col gap-3 border-t border-white/5"
          style={{ background: "#16161B" }}
        >
          <Slider
            label="Duration"
            value={dur}
            min={80}
            max={1500}
            step={10}
            unit=""
            onChange={onDurationChange}
          />
          {!item.loop && (
            <Slider
              label="Word Delay"
              value={stagger}
              min={0}
              max={200}
              step={5}
              unit=""
              onChange={onStaggerChange}
            />
          )}
          <Slider
            label="Impact"
            value={Math.round(clipImpact * 100)}
            min={0}
            max={100}
            step={1}
            unit="%"
            onChange={(v) => onImpactChange(v / 100)}
          />
          <Slider
            label="Motion"
            value={Math.round(clipVariable * 100)}
            min={0}
            max={100}
            step={1}
            unit="%"
            onChange={(v) => onVariableChange(v / 100)}
          />

          {/* Word selector panel */}
          {words.length > 0 && (
            <WordSelectorPanel
              words={words}
              selectedIndices={animatedWordIndices}
              onSelectionChange={onWordSelectionChange}
            />
          )}
        </div>
      )}
    </div>
  );
};
