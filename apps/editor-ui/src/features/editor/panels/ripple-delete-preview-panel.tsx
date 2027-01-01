"use client";

/**
 * ripple-delete-preview-panel — Ripple Delete Preview modal
 *
 * Design contract (spec §§1-49):
 * - Centered editor modal over a dimmed/blurred (not black) backdrop
 * - Same design system as the Curve panel: dark surfaces #111116/#15151B/#0D0D11,
 *   thin borders rgba(255,255,255,.06), radii 14/8/7, purple #8B78D6 ONLY for
 *   selection/primary action, neutral typography hierarchy
 * - Cause → impact → confirmation reading order:
 *   header → description → stats (neutral, NOT color-coded) → tabs →
 *   Before → After comparison (identical dimensions + shared time scale) →
 *   status pills → preview-only banner → fixed footer
 * - Timeline clips keep the REAL editor clip colors (§18) — UI chrome stays
 *   restrained; only the deletion region gets a muted warning treatment (§20)
 * - Exactly ONE content scroll region; footer never moves (§40-41)
 */

import React, { useState, useEffect, useMemo } from "react";
import { createPortal } from "react-dom";
import { X, Scissors, Layers, Film, Clock, Info, Link2, Lock, ArrowRight } from "lucide-react";
import { cn } from "@/lib/utils";
import type { RipplePlan } from "../timeline/ripple-preview";
import type { Clip, Track, Project } from "../engine/engine-core";
import { LABEL_COLORS } from "../timeline/clip-context-menu";

// ─── Design tokens (shared with Curve panel) ────────────────────────────────
const T = {
  shell: "#111116",
  section: "#15151B",
  timelineBg: "#0D0D11",
  control: "#18181E",
  hover: "#1D1C24",
  border: "rgba(255,255,255,0.06)",
  borderStrong: "rgba(255,255,255,0.09)",
  textPrimary: "#F2F0F5",
  textSecondary: "#96929F",
  textMuted: "#85818D",
  accent: "#8B78D6",
  accentHover: "#9B89E5",
};

// ─── Mini timeline — authentic miniature of the real editor timeline ────────
type MiniClip = { id: string; trackId: string; display: { from: number; to: number }; type: Clip["type"]; label?: string; labelColor?: string };

function getTypeColorClasses(type: string): string {
  switch (type) {
    case "video": return "bg-[#8B6FE8]/85 border-[#8B78D6]";
    case "audio": return "bg-[#54B989]/70 border-[#6FD3A4]";
    case "text": return "bg-[#6C6198]/70 border-[#a18cff]";
    case "caption": return "bg-[#a3a3a3]/80 border-[#d4d4d4]";
    case "image": return "bg-[#6C6198]/65 border-[#cabeff]";
    default: return "bg-[#353437]/80 border-[#4f4538]";
  }
}

function getClipStyle(c: MiniClip): { className: string; style: React.CSSProperties } {
  if (c.labelColor) {
    return {
      className: "border text-white",
      style: { backgroundColor: c.labelColor + "D0", borderColor: c.labelColor, borderWidth: "1px" },
    };
  }
  if (c.type === "audio") {
    return {
      className: "border-[#6FD3A4] text-white",
      style: { backgroundColor: "rgba(20, 20, 24, 0.85)", borderWidth: "1px" },
    };
  }
  return { className: getTypeColorClasses(c.type) + " text-white", style: { borderWidth: "1px" } };
}

function formatClock(ms: number): string {
  const s = ms / 1000;
  if (s >= 60) {
    const m = Math.floor(s / 60);
    return `${m}:${(s - m * 60).toFixed(0).padStart(2, "0")}`;
  }
  return `${s.toFixed(1)}s`;
}

function MiniTimeline({
  tracks,
  clips,
  regions,
  highlight = false,
  view,
}: {
  tracks: Track[];
  clips: MiniClip[];
  regions: { from: number; to: number }[];
  highlight?: boolean;
  /** Shared view window so Before/After share one identical time scale (§13). */
  view: { start: number; end: number; width: number };
}) {
  const { start: viewStart, end: viewEnd, width: W } = view;
  const pxPerMs = W / Math.max(1, viewEnd - viewStart);

  // Ruler ticks — 5 evenly spaced labels (§16: 10-11px muted, no bold)
  const ticks = useMemo(() => {
    return [0, 0.25, 0.5, 0.75, 1].map((f) => {
      const t = viewStart + f * (viewEnd - viewStart);
      return { pct: f * 100, label: formatClock(t) };
    });
  }, [viewStart, viewEnd]);

  return (
    <div className="relative w-full overflow-hidden rounded-[6px] border bg-[#0D0D11]" style={{ borderColor: T.border }}>
      {/* Ruler */}
      <div className="relative h-[22px] border-b" style={{ borderColor: T.border }}>
        {ticks.map((t, i) => (
          <div
            key={i}
            className="absolute top-0 flex h-full flex-col items-center"
            style={{ left: `${t.pct}%`, transform: i === 0 ? "none" : i === ticks.length - 1 ? "translateX(-100%)" : "translateX(-50%)" }}
          >
            <div className="w-px h-[4px]" style={{ background: "rgba(255,255,255,0.14)" }} />
            <span className="mt-[2px] text-[10px] leading-none tabular-nums tracking-wide" style={{ color: T.textMuted }}>{t.label}</span>
          </div>
        ))}
      </div>

      {/* Track rows */}
      <div className="flex flex-col gap-[5px] p-2">
        {tracks.slice(0, 6).map((trk) => {
          const tClips = clips.filter((c) => c.trackId === trk.id).sort((a, b) => a.display.from - b.display.from);
          if (tClips.length === 0) return null;
          return (
            <div key={trk.id} className="flex items-center gap-1.5">
              <span className="w-[26px] shrink-0 text-[9px] font-medium uppercase tracking-widest" style={{ color: T.textMuted }}>{trk.name}</span>
              <div className="relative h-[16px] flex-1 overflow-hidden rounded-[3px] bg-[#0F0F14] border" style={{ borderColor: "rgba(255,255,255,0.04)" }}>
                {tClips.map((c) => {
                  const left = (c.display.from - viewStart) * pxPerMs;
                  const w = Math.max(3, (c.display.to - c.display.from) * pxPerMs);
                  const cs = getClipStyle(c);
                  return (
                    <div
                      key={c.id}
                      className={cn("absolute top-[1px] bottom-[1px] rounded-[2px] border overflow-hidden", cs.className)}
                      style={{ left, width: w, ...cs.style }}
                      title={`${c.display.from}→${c.display.to} ms`}
                    />
                  );
                })}
                {/* Deleted region — muted warning tint + dashed boundary (§19-20) */}
                {highlight &&
                  regions.map((r, i) => {
                    const l = (r.from - viewStart) * pxPerMs;
                    const w = Math.max(2, (r.to - r.from) * pxPerMs);
                    return (
                      <div
                        key={i}
                        className="absolute top-0 bottom-0 bg-[rgba(255,70,80,0.10)] border-x border-dashed border-[rgba(255,70,80,0.40)] pointer-events-none"
                        style={{ left: l, width: w }}
                      />
                    );
                  })}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

// ─── Stat card — neutral, identical hierarchy (§8-9: NO color coding) ───────

function StatCard({ icon, value, label }: { icon: React.ReactNode; value: string; label: string }) {
  return (
    <div className="flex h-[64px] flex-col justify-center rounded-[6px] border px-3" style={{ borderColor: T.border, background: T.section }}>
      <div className="flex items-center gap-2">
        <span className="shrink-0" style={{ color: T.textMuted }}>{icon}</span>
        <span className="text-[22px] font-semibold leading-none tracking-tight" style={{ color: T.textPrimary }}>{value}</span>
      </div>
      <span className="mt-1.5 text-[11px] leading-none" style={{ color: T.textMuted }}>{label}</span>
    </div>
  );
}

// ─── Status pill — compact, semantic tint only where necessary (§25-26) ─────

function StatusPill({ children, tone = "neutral", icon }: { children: React.ReactNode; tone?: "neutral" | "warning"; icon?: React.ReactNode }) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 rounded-[6px] border px-2 py-1 text-[11px] font-medium leading-none",
        tone === "warning"
          ? "border-[rgba(255,70,80,0.22)] bg-[rgba(255,70,80,0.07)] text-[#E98A90]"
          : "bg-[#15151B] text-[#A8A5AE]",
      )}
      style={tone === "neutral" ? { borderColor: T.border } : undefined}
    >
      {icon}
      {children}
    </span>
  );
}

// ─── Floating panel — compact native editor utility ──────────────────────────

export interface RippleDeletePreviewPanelProps {
  plan: RipplePlan;
  project: Project;
  onClose: () => void;
  onConfirm: () => void;
}

export default function RippleDeletePreviewPanel({ plan, project, onClose, onConfirm }: RippleDeletePreviewPanelProps) {
  const [activeTab, setActiveTab] = useState<"preview" | "items">("preview");

  // Keyboard: Escape → cancel, Enter → confirm (unchanged behavior)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
      if (e.key === "Enter" && (e.metaKey || e.ctrlKey || !e.shiftKey)) {
        const tag = (document.activeElement?.tagName ?? "").toLowerCase();
        if (tag === "input" || tag === "textarea") return;
        e.preventDefault();
        onConfirm();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose, onConfirm]);

  const secs = (plan.summary.removedMs / 1000).toFixed(1);
  const totalAffected = plan.summary.clipsRemoved + plan.summary.clipsSplit + plan.summary.clipsTrimmed + plan.summary.clipsMoved;
  const tracksAffected = plan.summary.affectedTracks;
  const linkedCount = plan.scope.implicitLinkedTrackIds.length;

  const allTracks = useMemo(() => Object.values(project.tracks).filter(Boolean).sort((a, b) => a.order - b.order) as Track[], [project.tracks]);
  const beforeClips: MiniClip[] = useMemo(() => {
    const effective = new Set(plan.scope.effectiveTrackIds);
    return (Object.values(project.clips) as Clip[])
      .filter((c) => effective.has(c.trackId))
      .map((c) => ({
        id: c.id,
        trackId: c.trackId,
        display: { ...c.display },
        type: c.type,
        label: (c as Clip).label,
        labelColor: (c as Clip).label ? LABEL_COLORS[(c as Clip).label as string] : undefined,
      }));
  }, [project.clips, plan.scope.effectiveTrackIds]);

  const afterClips: MiniClip[] = useMemo(() => {
    const deleted = new Set(plan.deletes);
    const out: MiniClip[] = [];
    for (const c of beforeClips) {
      if (deleted.has(c.id)) continue;
      const upd = plan.updates.get(c.id);
      if (upd) {
        out.push({ id: c.id, trackId: c.trackId, display: { ...upd.newDisplay }, type: c.type, label: c.label, labelColor: c.labelColor });
        continue;
      }
      const mv = plan.moves.get(c.id);
      if (mv != null) {
        const dur = c.display.to - c.display.from;
        out.push({ id: c.id, trackId: c.trackId, display: { from: mv, to: mv + dur }, type: c.type, label: c.label, labelColor: c.labelColor });
        continue;
      }
      if (plan.splitNewIdsByOriginal.has(c.id)) continue;
      out.push(c);
    }
    for (const nc of plan.creates) {
      const lbl = (nc as Clip).label ? LABEL_COLORS[(nc as Clip).label as string] : undefined;
      out.push({ id: nc.id, trackId: nc.trackId, display: { ...nc.display }, type: nc.type, label: (nc as Clip).label, labelColor: lbl });
    }
    return out.sort((a, b) => a.display.from - b.display.from);
  }, [beforeClips, plan]);

  // ONE shared view window computed from BEFORE state (clips + regions) —
  // After clips only shift left, so both canvases share the identical scale (§13)
  const view = useMemo(() => {
    const allTimes = [
      ...beforeClips.flatMap((c) => [c.display.from, c.display.to]),
      ...plan.regions.flatMap((r) => [r.from, r.to]),
    ];
    const minT = Math.min(...allTimes, 0);
    const maxT = Math.max(...allTimes, 10000);
    const pad = Math.max(600, (maxT - minT) * 0.08);
    return { start: Math.max(0, minT - pad), end: maxT + pad, width: 300 };
  }, [beforeClips, plan.regions]);

  const modalNode = (
    <div className="fixed inset-0 z-[9999] flex items-center justify-center p-4">
      {/* Backdrop — dimmed + blurred, editor stays faintly recognizable (§2) */}
      <div
        aria-hidden
        className="absolute inset-0 bg-black/45 backdrop-blur-[4px] transition-opacity"
        onClick={onClose}
      />

      {/* Modal — centered editor surface (§5) */}
      <div
        role="dialog"
        aria-label="Ripple Delete Preview"
        aria-modal="true"
        className="relative flex w-[760px] max-w-full flex-col overflow-hidden rounded-[14px] border shadow-[0_24px_60px_rgba(0,0,0,0.5)]"
        style={{ background: T.shell, borderColor: T.borderStrong, maxHeight: "calc(100vh - 48px)" }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header (§6) */}
        <div className="flex h-[48px] shrink-0 items-center justify-between border-b px-4" style={{ borderColor: T.border }}>
          <div className="flex items-center gap-2.5 min-w-0">
            <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[6px] border" style={{ background: "#191820", borderColor: "rgba(255,255,255,0.07)" }}>
              <Scissors className="h-[14px] w-[14px]" strokeWidth={1.75} style={{ color: T.textSecondary }} aria-hidden />
            </div>
            <h2 className="text-[15px] font-semibold tracking-tight truncate" style={{ color: T.textPrimary }}>Ripple Delete Preview</h2>
          </div>
          <button
            type="button"
            aria-label="Close preview"
            onClick={onClose}
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[6px] border transition-colors cursor-pointer hover:bg-[#1D1C24] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#8B78D6]/50"
            style={{ background: "transparent", borderColor: T.border, color: T.textMuted }}
          >
            <X className="h-[14px] w-[14px]" strokeWidth={1.75} />
          </button>
        </div>

        {/* ONE content scroll region — footer stays fixed (§40-41) */}
        <div className="flex-1 min-h-0 overflow-y-auto overflow-x-hidden">
          {/* Description (§7) — left-aligned, muted */}
          <p className="px-4 pt-3 text-[12px] leading-[18px]" style={{ color: T.textMuted }}>
            Review the changes before applying them to your timeline.
          </p>

          {/* Impact summary — three neutral stat cards (§8-9) */}
          <div className="grid grid-cols-3 gap-2 px-4 pt-3">
            <StatCard icon={<Clock className="h-4 w-4" strokeWidth={1.75} aria-hidden />} value={`${secs}s`} label="will be removed" />
            <StatCard icon={<Layers className="h-4 w-4" strokeWidth={1.75} aria-hidden />} value={String(tracksAffected)} label="tracks affected" />
            <StatCard icon={<Film className="h-4 w-4" strokeWidth={1.75} aria-hidden />} value={String(totalAffected)} label="clips affected" />
          </div>

          {/* Tabs (§10) — active = bright + 2px purple underline */}
          <div className="mt-3 flex h-[34px] items-center gap-5 border-b px-4" style={{ borderColor: T.border }}>
            {([
              { id: "preview" as const, label: "Timeline Preview" },
              { id: "items" as const, label: `Affected Items (${totalAffected})` },
            ]).map((t) => (
              <button
                key={t.id}
                type="button"
                onClick={() => setActiveTab(t.id)}
                className={cn(
                  "relative h-full text-[12px] font-medium transition-colors cursor-pointer",
                )}
                style={{ color: activeTab === t.id ? T.textPrimary : "#777480" }}
              >
                {t.label}
                {activeTab === t.id && <span className="absolute inset-x-0 -bottom-[1px] h-[2px] rounded-full" style={{ background: T.accent }} />}
              </button>
            ))}
          </div>

          <div className="px-4 py-3">
            {activeTab === "preview" ? (
              <div className="space-y-3">
                {/* Column headings — left-aligned over each canvas (§12) */}
                <div className="grid grid-cols-[1fr_32px_1fr] items-center gap-2">
                  <span className="text-[11px] font-semibold tracking-wide" style={{ color: T.textSecondary }}>Before</span>
                  <span />
                  <span className="text-[11px] font-semibold tracking-wide" style={{ color: T.textSecondary }}>After (Preview)</span>
                </div>

                {/* Side-by-side comparison — identical size, shared time scale (§13-14) */}
                <div className="grid grid-cols-[1fr_32px_1fr] items-stretch gap-2">
                  <div className="min-w-0">
                    <MiniTimeline tracks={allTracks} clips={beforeClips} regions={plan.regions} highlight view={view} />
                  </div>
                  <div className="flex items-center justify-center">
                    <ArrowRight className="h-5 w-5" strokeWidth={1.75} style={{ color: T.textMuted }} aria-hidden />
                  </div>
                  <div className="min-w-0">
                    <MiniTimeline tracks={allTracks} clips={afterClips} regions={[]} view={view} />
                  </div>
                </div>

                {/* Result summary pills (§25-26) — warning tint only for removed > 0 */}
                <div className="flex flex-wrap gap-1.5">
                  <StatusPill tone={plan.summary.clipsRemoved > 0 ? "warning" : "neutral"}>{plan.summary.clipsRemoved} removed</StatusPill>
                  <StatusPill>{plan.summary.clipsSplit} split</StatusPill>
                  <StatusPill>{plan.summary.clipsTrimmed} trimmed</StatusPill>
                  <StatusPill>{plan.summary.clipsMoved} moved</StatusPill>
                  {linkedCount > 0 && (
                    <StatusPill icon={<Link2 className="h-3 w-3" strokeWidth={1.75} aria-hidden />}>{linkedCount} linked</StatusPill>
                  )}
                  {plan.blocked.length > 0 && (
                    <StatusPill icon={<Lock className="h-3 w-3" strokeWidth={1.75} aria-hidden />}>{plan.blocked.length} protected</StatusPill>
                  )}
                </div>

                {/* Preview-only banner (§27) — neutral blue-gray, part of the modal */}
                <div className="flex items-center gap-2 rounded-[6px] border px-3 py-2" style={{ background: "#14171C", borderColor: "rgba(255,255,255,0.07)" }}>
                  <Info className="h-3.5 w-3.5 shrink-0" strokeWidth={1.75} style={{ color: "#8FA6BF" }} aria-hidden />
                  <p className="text-[11px] leading-none" style={{ color: T.textSecondary }}>This is a preview only. No changes have been made to your timeline.</p>
                </div>
              </div>
            ) : (
              /* Affected Items (§28) — structured list, no colorful cards */
              <div className="space-y-3">
                <div className="text-[11px]" style={{ color: T.textMuted }}>{tracksAffected} tracks · {totalAffected} clips</div>
                {allTracks
                  .filter((t) => plan.scope.effectiveTrackIds.includes(t.id))
                  .map((trk) => {
                    const tBefore = beforeClips.filter((c) => c.trackId === trk.id);
                    if (tBefore.length === 0) return null;
                    return (
                      <div key={trk.id}>
                        <div className="mb-1 flex items-center gap-1.5">
                          <span className="text-[10px] font-semibold uppercase tracking-widest" style={{ color: T.textMuted }}>{trk.name}</span>
                          <span className="text-[9px]" style={{ color: "#555560" }}>{trk.type}</span>
                        </div>
                        <div className="space-y-1">
                          {tBefore.map((c) => {
                            let status: string;
                            let isRemoved = false;
                            if (plan.deletes.includes(c.id)) { status = "Removed"; isRemoved = true; }
                            else if (plan.splitNewIdsByOriginal.has(c.id)) status = "Split";
                            else if (plan.updates.has(c.id)) status = "Trimmed";
                            else if (plan.moves.has(c.id)) status = "Moved";
                            else status = "Unchanged";
                            const orig = project.clips[c.id] as Clip | undefined;
                            const label = orig?.name ?? c.id;
                            return (
                              <div key={c.id} className="flex items-center justify-between rounded-[7px] border px-2.5 py-1.5 text-[11px]" style={{ background: T.section, borderColor: T.border }}>
                                <div className="min-w-0 flex-1">
                                  <div className="truncate" style={{ color: T.textPrimary }}>{label}</div>
                                  <div className="text-[9px] font-mono tabular-nums" style={{ color: T.textMuted }}>
                                    {(c.display.from / 1000).toFixed(1)}s → {(c.display.to / 1000).toFixed(1)}s
                                  </div>
                                </div>
                                <span
                                  className={cn("ml-2 shrink-0 rounded-[5px] border px-1.5 py-0.5 text-[9px] font-medium leading-none", isRemoved && "border-[rgba(255,70,80,0.22)] bg-[rgba(255,70,80,0.07)] text-[#E98A90]")}
                                  style={!isRemoved ? { borderColor: T.border, background: "#111116", color: T.textSecondary } : undefined}
                                >
                                  {status}
                                </span>
                              </div>
                            );
                          })}
                        </div>
                      </div>
                    );
                  })}
                {plan.blocked.length > 0 && (
                  <div className="space-y-1">
                    <div className="text-[10px] font-semibold uppercase tracking-widest" style={{ color: T.textMuted }}>Protected</div>
                    {plan.blocked.map((b, i) => (
                      <div key={i} className="flex items-center gap-1.5 rounded-[7px] border px-2.5 py-1.5 text-[11px]" style={{ background: T.section, borderColor: T.border, color: T.textSecondary }}>
                        <Lock className="h-3 w-3 shrink-0" strokeWidth={1.75} aria-hidden />
                        <span className="truncate">{b.message}</span>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>

        {/* Footer (§29-33) — fixed, divider, Cancel secondary / Ripple Delete primary */}
        <div className="flex shrink-0 items-center justify-between border-t px-4 py-3" style={{ borderColor: T.border, background: T.shell }}>
          <button
            type="button"
            onClick={onClose}
            className="h-[34px] min-w-[88px] rounded-[7px] border px-4 text-[12px] font-medium transition-colors cursor-pointer hover:bg-[#1D1C24] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#8B78D6]/50"
            style={{ background: T.control, borderColor: T.borderStrong, color: "#D0CDD7" }}
          >
            Cancel
          </button>
          <div className="flex flex-col items-end gap-1">
            <button
              type="button"
              onClick={onConfirm}
              className="flex h-[34px] min-w-[152px] items-center justify-center gap-1.5 rounded-[7px] px-5 text-[12px] font-semibold text-[#171321] transition-colors cursor-pointer hover:bg-[#9B89E5] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#8B78D6]/60"
              style={{ background: T.accent }}
            >
              <Scissors className="h-3.5 w-3.5" strokeWidth={1.75} aria-hidden />
              Ripple Delete
            </button>
            <span className="text-[9px] tracking-wide" style={{ color: "#706C77" }}>Shift + Delete</span>
          </div>
        </div>
      </div>
    </div>
  );

  if (typeof document === "undefined") return modalNode;
  return createPortal(modalNode, document.body);
}
