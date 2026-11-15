"use client";

/**
 * transition-panel.tsx
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Side Panel with two tabs:
 *   1. Transition â€” edit the selected transition or browse transitions
 *   2. Keyframes  â€” placeholder (to be implemented later)
 *
 * Matches the RightSidebar's Tabs pattern for visual consistency.
 */

import React, { useState, useCallback, useMemo, useSyncExternalStore } from "react";
import { ChevronLeft, ChevronDown, Blend, ArrowRight, Check, Trash2, Film, MoreHorizontal, Undo2 } from "lucide-react";

import { toast } from "sonner";
import { cn } from "@/lib/utils";
import { Tabs, TabsList, TabsTrigger, TabsContent } from "@/components/ui/tabs";
import {
  StudioSlider,
  StudioNumericInput,
  StudioToggle,
  StudioDropdown,
  StudioDropdownItem,
  StudioIconButton,
  StudioSegmentedControl,
  StudioSegmentedItem,
  StudioSection,
} from "@/components/ui/studio";
import {
  useEngineSelector,
  useEngineDispatch,
} from "../engine/engine-provider";
import { selectSelectedTransition } from "../engine/selectors";
import { updateTransition, removeTransition, setSelection } from "../engine/commands";
import { type Clip, type Transition, type TransitionPlacement } from "../engine/engine-core";
import {
  getTransitionDef,
  TRANSITION_CATEGORY_LABELS,
  type VideoTransitionDef,
} from "../data/video-transitions";
import {
  ADOPTED_TRANSITIONS,
} from "../data/adopted-transitions";
import { AdoptedTransitionBrowser } from "./adopted-transition-panel";
import {
  defaultTransitionParams,
  readBoolParam,
  readNumberParam,
  readStringParam,
  type TransitionParamValue,
} from "../transitions/params";

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Shared styles
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

const controlLabel = "text-muted-foreground text-[10px]";
const sectionBorder = "border-b border-white/[0.04]";

/**
 * Transition context display.
 * Shows the ACTUAL placement from the engine model: junction between two
 * clips, clip entrance, or clip exit. Every row is resolved from the live
 * project state; clip identities are never fabricated.
 */

const TransitionContextDisplay: React.FC<{ transition: Transition }> = ({
  transition,
}) => {
  const outgoingClip = useEngineSelector<Clip | null>(
    (p) => (p.clips[transition.outgoingClipId] as Clip) ?? null
  );
  const incomingClip = useEngineSelector<Clip | null>(
    (p) =>
      transition.incomingClipId
        ? (p.clips[transition.incomingClipId] as Clip) ?? null
        : null
  );

  const placementLabel =
    transition.placement === "BETWEEN"
      ? "Between clips"
      : transition.placement === "IN"
        ? "At clip head"
        : "At clip tail";

  if (transition.placement !== "BETWEEN") {
    // Edge transition: the whole duration window renders inside the clip;
    // the other side is the sequence background.
    return (
      <div className="flex items-center gap-2 px-2.5 py-2">
        <Film className="h-3 w-3 flex-none text-muted-foreground/60" />
        <div className="min-w-0 flex-1">
          <div
            className="truncate text-[10px] text-foreground/85"
            title={outgoingClip?.name ?? undefined}
          >
            {outgoingClip?.name ?? "Unknown clip"}
          </div>
          <div className="text-[8px] uppercase tracking-[0.08em] text-muted-foreground/55">
            {transition.placement === "IN" ? "Starts with this clip" : "Ends this clip"}
          </div>
        </div>
        <span className="flex-none rounded border border-[#A78BFA]/25 bg-[#A78BFA]/10 px-1.5 py-0.5 text-[8px] font-medium uppercase tracking-[0.08em] text-[#A78BFA]">
          {placementLabel}
        </span>
      </div>
    );
  }

  return (
    <div className="flex items-center gap-2 px-2.5 py-2">
      <Film className="h-3 w-3 flex-none text-muted-foreground/60" />
      <div className="flex min-w-0 flex-1 items-center gap-1.5">
        <span
          className="min-w-0 truncate text-[9px] text-foreground/85"
          title={outgoingClip?.name ?? undefined}
        >
          {outgoingClip?.name ?? "Unknown"}
        </span>
        <ArrowRight className="h-2.5 w-2.5 flex-none text-[#A78BFA]" />
        <span
          className="min-w-0 truncate text-[9px] text-foreground/85"
          title={incomingClip?.name ?? undefined}
        >
          {incomingClip?.name ?? "Unknown"}
        </span>
      </div>
      <span className="flex-none rounded border border-[#A78BFA]/25 bg-[#A78BFA]/10 px-1.5 py-0.5 text-[8px] font-medium uppercase tracking-[0.08em] text-[#A78BFA]">
        {placementLabel}
      </span>
    </div>
  );
};

/**
 * Transition-specific controls ("Advanced").
 *
 * Structural keys (duration/easing/alignment/reverse/placement) are NOT
 * rendered here: they are first-class transition fields surfaced by the main
 * sections (Duration / Motion / Placement). They are also inert as params —
 * the Rust encoder filters the same set from shader uniforms — so a
 * catch-all params dump would display dead controls. The old panel did
 * exactly that, showing a permanent "Duration 0.50" row nothing consumed.
 *
 * Everything else renders through the shared component system.
 */
const STRUCTURAL_PARAM_KEYS = new Set(["duration", "easing", "alignment", "reverse", "placement"]);

export function advanceControlsFor(def: VideoTransitionDef | null | undefined) {
  if (!def) return [];
  return def.controls.filter((c) => !STRUCTURAL_PARAM_KEYS.has(c.key));
}

const AdvancedControls: React.FC<{
  transition: Transition;
  def: VideoTransitionDef;
}> = ({ transition, def }) => {
  const engineDispatch = useEngineDispatch();

  // Lock 1: engineDispatch IS the facade — it already routes to the native
  // store in-shell. A second mirrorCommandToNative here would dispatch twice.
  const dispatch = (command: ReturnType<typeof updateTransition>) => {
    engineDispatch(command);
  };

  // The project-state bag is TYPED (number | string | boolean) and is only
  // narrowed to shader uniforms at the render bridge
  // (`encodeTransitionParams`). No cast: a color/toggle/select value stays
  // the type its control authored, so `gl.uniform1f` can never receive a
  // string and silently become NaN.
  const updateParam = useCallback(
    (key: string, value: TransitionParamValue) => {
      dispatch(
        updateTransition(transition.id, {
          params: { ...transition.params, [key]: value },
        })
      );
    },
    [transition.id, transition.params, dispatch]
  );

  const controls = advanceControlsFor(def);
  if (controls.length === 0) return null;

  return (
    <div className="space-y-2 px-2.5 py-1">
      {controls.map((ctrl) => (
        <div key={ctrl.key}>
          <div className="flex items-center justify-between gap-2">
            <span className={controlLabel}>{ctrl.label}</span>
          </div>

          {ctrl.type === "range" && (
            <div className="mt-1.5 flex items-center gap-2">
              <StudioSlider
                min={ctrl.min ?? 0}
                max={ctrl.max ?? 1}
                step={ctrl.step ?? 0.01}
                value={[readNumberParam(transition.params, ctrl)]}
                onValueChange={([v]) => updateParam(ctrl.key, v)}
                aria-label={ctrl.label}
                className="min-w-0 flex-1"
              />
              <StudioNumericInput
                value={readNumberParam(transition.params, ctrl)}
                min={ctrl.min ?? 0}
                max={ctrl.max ?? 1}
                step={ctrl.step ?? 0.01}
                unit={typeof ctrl.unit === "string" ? ctrl.unit : undefined}
                ariaLabel={ctrl.label}
                onChange={(v) => updateParam(ctrl.key, v)}
                className="w-[64px] flex-none"
              />
            </div>
          )}

          {ctrl.type === "select" && ctrl.options && (() => {
            // Selects store the option VALUE in the typed bag; the shader
            // uniform is the option index (see encodeTransitionParams).
            const currentValue = readStringParam(transition.params, ctrl);
            const currentIdx = Math.max(0, ctrl.options.findIndex((o) => o.value === currentValue));
            const current = ctrl.options[currentIdx];
            return (
              <StudioDropdown>
                <StudioDropdown.Trigger asChild>
                  <button
                    type="button"
                    className="mt-1.5 flex h-7 w-full min-w-0 items-center gap-1 rounded border border-border/40 bg-transparent px-1.5 text-[10px] text-foreground/85 outline-none transition-colors hover:border-border/70 focus:border-[#A78BFA]/50"
                  >
                    <span className="min-w-0 flex-1 truncate text-left">{current?.label ?? "Select…"}</span>
                    <ChevronDown className="h-3 w-3 flex-none text-muted-foreground/60" />
                  </button>
                </StudioDropdown.Trigger>
                <StudioDropdown.Content>
                  {ctrl.options.map((opt, idx) => (
                    <StudioDropdownItem
                      key={idx}
                      label={opt.label}
                      icon={idx === currentIdx ? <Check className="h-3 w-3 text-[#A78BFA]" /> : <span className="h-3 w-3" />}
                      onSelect={() => updateParam(ctrl.key, opt.value)}
                    />
                  ))}
                </StudioDropdown.Content>
              </StudioDropdown>
            );
          })()}

          {ctrl.type === "color" && (
            <div className="mt-1.5 flex items-center gap-2">
              <input
                type="color"
                value={readStringParam(transition.params, ctrl) || "#000000"}
                onChange={(e) => updateParam(ctrl.key, e.target.value)}
                aria-label={ctrl.label}
                className="h-6 w-10 flex-none cursor-pointer rounded border border-border/40 bg-transparent"
              />
              <span className="font-mono text-[9px] uppercase text-muted-foreground">
                {(readStringParam(transition.params, ctrl) || "#000000").toUpperCase()}
              </span>
            </div>
          )}

          {ctrl.type === "toggle" && (
            <div className="mt-1.5 flex items-center justify-between gap-2">
              <span className="text-[10px] text-foreground/75">
                {readBoolParam(transition.params, ctrl) ? "Enabled" : "Disabled"}
              </span>
              <StudioToggle
                checked={readBoolParam(transition.params, ctrl)}
                onCheckedChange={(checked) => updateParam(ctrl.key, checked === true)}
                aria-label={ctrl.label}
              />
            </div>
          )}
        </div>
      ))}
    </div>
  );
};

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Transition Edit View (when a transition is selected)
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

const EASING_OPTIONS: Array<{ id: Transition["easing"]; label: string }> = [
  { id: "linear", label: "Linear" },
  { id: "ease-in", label: "Ease In" },
  { id: "ease-out", label: "Ease Out" },
  { id: "ease-in-out", label: "Ease In Out" },
  { id: "ease-in-out-cubic", label: "Ease In Out Cubic" },
];

const TransitionEditView: React.FC<{ transition: Transition }> = ({
  transition,
}) => {
  const engineDispatch = useEngineDispatch();
  const adoptedDef = useMemo(() => {
    return ADOPTED_TRANSITIONS.find(
      (a) => a.hostKind === transition.kind || a.donorId === transition.kind
    );
  }, [transition.kind]);
  const def = getTransitionDef(transition.kind);
  const displayName = adoptedDef?.name ?? def?.name ?? transition.kind;
  const displayGroup =
    adoptedDef?.group ??
    (def?.category ? TRANSITION_CATEGORY_LABELS[def.category] ?? def.category : undefined);
  const advanced = def ? advanceControlsFor(def) : [];
  const placementCaption =
    transition.placement === "BETWEEN"
      ? "Start: the window begins at the cut (inside the incoming clip)  ·  Center: straddles the cut  ·  End: completes at the cut"
      : transition.placement === "IN"
        ? "Clip-head edge transition — cut alignment applies at two-clip junctions."
        : "Clip-tail edge transition — cut alignment applies at two-clip junctions.";
  const easingLabel =
    EASING_OPTIONS.find((o) => o.id === transition.easing)?.label ?? transition.easing;

  // Lock 1: engineDispatch IS the facade.
  const dispatch = (
    command: ReturnType<typeof updateTransition> | ReturnType<typeof removeTransition> | ReturnType<typeof setSelection>
  ) => {
    engineDispatch(command);
  };

  const handleDurationChange = useCallback(
    (ms: number) => {
      dispatch(updateTransition(transition.id, { durationMs: ms }));
    },
    [transition.id, dispatch]
  );

  const handleAlignmentChange = useCallback(
    (alignment: "center" | "start" | "end") => {
      dispatch(updateTransition(transition.id, { alignment }));
    },
    [transition.id, dispatch]
  );

  const handleEasingChange = useCallback(
    (easing: Transition["easing"]) => {
      dispatch(updateTransition(transition.id, { easing }));
    },
    [transition.id, dispatch]
  );

  const handleReverseChange = useCallback(
    (reverse: boolean) => {
      dispatch(updateTransition(transition.id, { reverse }));
    },
    [transition.id, dispatch]
  );

  const handleRemove = useCallback(() => {
    dispatch(removeTransition(transition.id));
    dispatch(setSelection([]));
  }, [transition.id, dispatch]);

  const handleResetParams = useCallback(() => {
    if (!def) return;
    dispatch(updateTransition(transition.id, { params: defaultTransitionParams(def) }));
    toast.success("Parameters reset", { description: "Transition parameters restored to defaults." });
  }, [def, transition.id, dispatch]);

  return (
    <div className="flex h-full min-h-0 flex-col overflow-hidden">
      {/* Identity header — name, category, options, remove */}
      <div className="flex h-12 flex-none items-center gap-1.5 border-b border-white/[0.04] px-1.5">
        <StudioIconButton label="Back to transitions list" size="sm" onClick={() => dispatch(setSelection([]))}>
          <ChevronLeft className="h-3.5 w-3.5" strokeWidth={1.8} />
        </StudioIconButton>
        <span
          aria-hidden="true"
          className="flex h-8 w-8 flex-none items-center justify-center rounded-md border border-[#A78BFA]/25 bg-[#A78BFA]/10"
        >
          <Blend className="h-4 w-4 text-[#A78BFA]" strokeWidth={1.8} />
        </span>
        <div className="min-w-0 flex-1">
          <div className="truncate text-[11px] font-medium leading-tight text-foreground" title={displayName}>
            {displayName}
          </div>
          <div className="text-[8px] uppercase tracking-[0.08em] text-muted-foreground/60">
            {displayGroup ?? "Transition"}
          </div>
        </div>
        <StudioDropdown>
          <StudioDropdown.Trigger asChild>
            <StudioIconButton label="Transition options" size="sm">
              <MoreHorizontal className="h-3.5 w-3.5" strokeWidth={1.8} />
            </StudioIconButton>
          </StudioDropdown.Trigger>
          <StudioDropdown.Content align="end">
            {def && (
              <StudioDropdownItem
                label="Reset parameters to defaults"
                icon={<Undo2 className="h-3.5 w-3.5" />}
                onSelect={handleResetParams}
              />
            )}
            <StudioDropdownItem
              label="Remove transition"
              danger
              icon={<Trash2 className="h-3.5 w-3.5" />}
              onSelect={handleRemove}
            />
          </StudioDropdown.Content>
        </StudioDropdown>
        <StudioIconButton label="Remove transition" size="sm" danger onClick={handleRemove}>
          <Trash2 className="h-3.5 w-3.5" strokeWidth={1.8} />
        </StudioIconButton>
      </div>

      {/* Scrollable body */}
      <div className="min-h-0 flex-1 overflow-y-auto">
        {/* Transition context — actual placement from the engine model */}
        <div className={sectionBorder}>
          <TransitionContextDisplay transition={transition} />
        </div>

        {/* Handle warning */}
        {transition.handles?.warning && (
          <div className={cn("px-2.5 py-1.5", sectionBorder)}>
            <div className="rounded border border-amber-400/20 bg-amber-400/10 px-2 py-1.5 text-[9px] leading-snug text-amber-300/90">
              Clips don't have enough unused media for the full transition duration — the window will clamp to available handles.
            </div>
          </div>
        )}

        {/* Placement */}
        <div className={cn("px-2.5 py-2", sectionBorder)}>
          <span className={controlLabel}>Cut alignment</span>
          <StudioSegmentedControl
            type="single"
            variant="outline"
            value={transition.alignment}
            onValueChange={(v) => {
              if (v === "start" || v === "center" || v === "end") handleAlignmentChange(v);
            }}
            className="mt-1.5 grid w-full grid-cols-3"
          >
            <StudioSegmentedItem value="start" className="h-7 text-[10px]" title="Window begins at the cut">
              Start
            </StudioSegmentedItem>
            <StudioSegmentedItem value="center" className="h-7 text-[10px]" title="Window straddles the cut">
              Center
            </StudioSegmentedItem>
            <StudioSegmentedItem value="end" className="h-7 text-[10px]" title="Window completes at the cut">
              End
            </StudioSegmentedItem>
          </StudioSegmentedControl>
          {/* Placement indicator: 50% window relative to the cut marker */}
          <div className="relative mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-muted/30" aria-hidden="true">
            <div
              className="absolute top-0 h-full rounded-full bg-[#A78BFA]/60 transition-[left] duration-150"
              style={{
                left:
                  transition.alignment === "start"
                    ? "0%"
                    : transition.alignment === "end"
                      ? "50%"
                      : "25%",
                width: "50%",
              }}
            />
            <div className="absolute left-1/2 top-0 h-full w-px bg-foreground/30" />
          </div>
          <p className="mt-1 text-[8px] leading-snug text-muted-foreground/60">{placementCaption}</p>
        </div>

        {/* Duration — the one authoritative control */}
        <div className={cn("px-2.5 py-2", sectionBorder)}>
          <div className="flex items-center justify-between">
            <span className={controlLabel}>Duration</span>
            <div className="flex items-center gap-1.5">
              <StudioNumericInput
                value={transition.durationMs}
                min={100}
                max={5000}
                step={50}
                unit="ms"
                ariaLabel="Duration"
                onChange={(v) => handleDurationChange(v)}
                className="w-[76px]"
              />
              <span className="w-[38px] text-right text-[9px] tabular-nums text-muted-foreground/60">
                {(transition.durationMs / 1000).toFixed(2)}s
              </span>
            </div>
          </div>
          <StudioSlider
            className="mt-2"
            min={100}
            max={5000}
            step={50}
            value={[Math.min(5000, Math.max(100, transition.durationMs))]}
            onValueChange={([v]) => handleDurationChange(v)}
            aria-label="Duration"
          />
        </div>

        {/* Motion — easing + reverse */}
        <div className={cn("px-2.5 py-2", sectionBorder)}>
          <span className={controlLabel}>Motion</span>
          <div className="mt-1.5">
            <span className="text-[9px] text-muted-foreground/70">Easing</span>
            <StudioDropdown>
              <StudioDropdown.Trigger asChild>
                <button
                  type="button"
                  className="mt-1 flex h-7 w-full min-w-0 items-center gap-1 rounded border border-border/40 bg-transparent px-1.5 text-[10px] text-foreground/85 outline-none transition-colors hover:border-border/70 focus:border-[#A78BFA]/50"
                  aria-label="Easing"
                >
                  <span className="min-w-0 flex-1 truncate text-left">{easingLabel}</span>
                  <ChevronDown className="h-3 w-3 flex-none text-muted-foreground/60" />
                </button>
              </StudioDropdown.Trigger>
              <StudioDropdown.Content>
                {EASING_OPTIONS.map((opt) => (
                  <StudioDropdownItem
                    key={opt.id}
                    label={opt.label}
                    icon={
                      transition.easing === opt.id ? (
                        <Check className="h-3.5 w-3.5 text-[#A78BFA]" />
                      ) : (
                        <span className="h-3.5 w-3.5" />
                      )
                    }
                    onSelect={() => handleEasingChange(opt.id)}
                  />
                ))}
              </StudioDropdown.Content>
            </StudioDropdown>
          </div>
          <div className="mt-2 flex items-center justify-between gap-2" title="Invert motion or sweep direction for directional transitions">
            <div className="min-w-0">
              <span className="text-[10px] text-foreground/80">Reverse direction</span>
              <p className="text-[8px] leading-snug text-muted-foreground/55">
                Inverts the sweep direction. Granular angle or direction lives in the advanced parameters.
              </p>
            </div>
            <StudioToggle
              checked={transition.reverse}
              onCheckedChange={(checked) => handleReverseChange(checked === true)}
              aria-label="Reverse direction"
            />
          </div>
        </div>

        {/* Advanced — transition-specific parameters only (structural keys excluded) */}
        {def && advanced.length > 0 && (
          <StudioSection title={`Advanced controls (${advanced.length})`} defaultOpen={false}>
            <AdvancedControls transition={transition} def={def} />
          </StudioSection>
        )}
      </div>
    </div>
  );
};

/**
 * Canonical transition placement resolver.
 * "Start" maps to IN (fade-in at cut head), a neighbor maps to BETWEEN (junction),
 * and trailing edge maps to OUT (fade-out at cut tail).
 */
export function resolveEffectivePlacement(
  incomingClipId: string | null | undefined,
  place: "auto" | "start" | "end" | "between" = "auto",
): TransitionPlacement {
  return incomingClipId ? "BETWEEN" : place === "start" ? "IN" : "OUT";
}

/* ─────────────────────────────────────────────────────────────────────────────
 * Transitions Tab Content (Adopted catalogue or Selected Transition Editor)
 * ─────────────────────────────────────────────────────────────────────────── */

const TransitionsTabContent: React.FC = () => {
  const selectedTransition = useEngineSelector(selectSelectedTransition);

  if (selectedTransition) {
    return <TransitionEditView transition={selectedTransition} />;
  }

  return <AdoptedTransitionBrowser />;
};

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Keyframes Tab Content
 * â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€ */

import KeyframePanel from "./keyframe-panel";
import { useKeyframePanelFocus } from "../store/use-keyframe-selection";
import CurveTab from "../curves/graph/curve-tab";

const KeyframesTabContent: React.FC = () => {
  return <KeyframePanel />;
};

const CurveTabContent: React.FC = () => {
  return <CurveTab />;
};

/* â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 * Main Transition Panel (with tabs)
 */

/* Side-panel tab store — module singleton + useSyncExternalStore.
 *
 * WHY: expanding the panel portals the subtree into the floating layer
 * (ResizablePanelWrapper), which unmounts/remounts it — a local useState
 * would reset to "transition" on every expand. The active tab must persist
 * so double-click-expanding from Curve or Keyframes re-opens THAT tab.
 */

let _sidePanelTab = "transitions";
const _tabListeners = new Set<() => void>();

function subscribeSidePanelTab(l: () => void): () => void {
  _tabListeners.add(l);
  return () => { _tabListeners.delete(l); };
}

function setSidePanelTab(tab: string) {
  const target = tab === "transition" || tab === "adopted" ? "transitions" : tab;
  if (target === _sidePanelTab) return;
  _sidePanelTab = target;
  for (const l of _tabListeners) l();
}

function useSidePanelTab(): [string, (t: string) => void] {
  const tab = useSyncExternalStore(subscribeSidePanelTab, () => _sidePanelTab, () => _sidePanelTab);
  const setTab = useCallback((t: string) => setSidePanelTab(t), []);
  return [tab, setTab];
}

const TransitionPanel: React.FC = () => {
  // Tab persists across expand/collapse remounts (module store above) so
  // double-click-expanding always opens the tab the user is actually in.
  // The floating-expand portal unmounts/remounts this subtree, which would
  // reset local useState back to default — hence the module singleton.
  const [tab, setTab] = useSidePanelTab();
  const focus = useKeyframePanelFocus();
  const selectedTransition = useEngineSelector(selectSelectedTransition);
  const lastHandledSeq = React.useRef<number>(0);

  React.useEffect(() => {
    if (focus && focus.seq !== lastHandledSeq.current) {
      lastHandledSeq.current = focus.seq;
      setTab("keyframes");
    }
  }, [focus, setTab]);

  React.useEffect(() => {
    if (selectedTransition) {
      setTab("transitions");
    }
  }, [selectedTransition, setTab]);

  return (
    <div className="flex flex-col h-full min-h-0 overflow-hidden @container">
      <Tabs value={tab} onValueChange={setTab} className="flex h-full min-h-0 flex-col gap-0">
        {/* Tab bar — Transitions, Keyframes, and Curve.
            Dedicated fixed-height header above the scrollable content:
            flex-none + its own overflow; never clipped by the body. */}
        <TabsList className="studio-tabbar relative z-10 flex h-9 w-full flex-none shrink-0 justify-start gap-0.5 overflow-x-auto overflow-y-hidden whitespace-nowrap border-b rounded-none px-1.5 no-scrollbar panel-expand-group" style={{ ["--peg-delay" as string]: "0ms" }}>
          <TabsTrigger value="transitions" className="text-[10px] h-full px-2 rounded-none font-medium shrink-0 whitespace-nowrap">
            Transitions
          </TabsTrigger>
          <TabsTrigger value="keyframes" className="text-[10px] h-full px-2 rounded-none font-medium shrink-0 whitespace-nowrap">
            Keyframes
          </TabsTrigger>
          <TabsTrigger value="curve" className="text-[10px] h-full px-2 rounded-none font-medium shrink-0 whitespace-nowrap">
            Curve
          </TabsTrigger>
        </TabsList>
        <TabsContent value="transitions" className="mt-0 min-h-0 flex-1 overflow-hidden">
          <TransitionsTabContent />
        </TabsContent>
        <TabsContent value="keyframes" className="mt-0 min-h-0 flex-1 overflow-hidden">
          <KeyframesTabContent />
        </TabsContent>
        <TabsContent value="curve" className="mt-0 min-h-0 flex-1 overflow-hidden">
          <CurveTabContent />
        </TabsContent>
      </Tabs>
    </div>
  );
};

export default TransitionPanel;
