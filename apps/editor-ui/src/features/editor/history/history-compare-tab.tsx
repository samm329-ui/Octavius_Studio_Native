"use client";

import React, { useState, useEffect } from "react";
import {
  CommitSummary,
  SemanticDiffReport,
  nativeVcsClient,
} from "../bridge/native-vcs-client";
import {
  Layers,
  ArrowRight,
  Clock,
  RotateCcw,
  Film,
  Music,
  Sliders,
  Sparkles,
  ChevronDown,
  ChevronRight,
  CheckCircle2,
} from "lucide-react";
import { Button } from "@/components/ui/button";

interface HistoryCompareTabProps {
  versions: CommitSummary[];
  defaultTargetId?: string | null;
  onRestore: (commitId: string) => Promise<void>;
}

export default function HistoryCompareTab({
  versions,
  defaultTargetId,
  onRestore,
}: HistoryCompareTabProps) {
  const [baseId, setBaseId] = useState<string>(
    versions.length > 1 ? versions[versions.length - 1].commit_id : "CURRENT"
  );
  const [targetId, setTargetId] = useState<string>(
    defaultTargetId || (versions.length > 0 ? versions[0].commit_id : "")
  );
  const [diffReport, setDiffReport] = useState<SemanticDiffReport | null>(null);
  const [loading, setLoading] = useState<boolean>(false);

  // Accordion section states
  const [clipsExpanded, setClipsExpanded] = useState<boolean>(true);
  const [tracksExpanded, setTracksExpanded] = useState<boolean>(true);
  const [transitionsExpanded, setTransitionsExpanded] = useState<boolean>(true);

  useEffect(() => {
    if (defaultTargetId) {
      setTargetId(defaultTargetId);
    }
  }, [defaultTargetId]);

  useEffect(() => {
    if (!targetId) return;

    let isMounted = true;
    setLoading(true);

    const loadDiff = async () => {
      try {
        const report = await nativeVcsClient.compareVersions(
          baseId === "CURRENT" ? null : baseId,
          targetId
        );
        if (isMounted) {
          setDiffReport(report);
        }
      } catch (err) {
        console.error("[Compare] Failed to load diff:", err);
      } finally {
        if (isMounted) setLoading(false);
      }
    };

    void loadDiff();
    return () => {
      isMounted = false;
    };
  }, [baseId, targetId]);

  return (
    <div className="flex h-full flex-col bg-[#0E0E10] overflow-y-auto">
      {/* Version Pickers Header */}
      <div className="border-b border-[#2A2A32] bg-[#141418] p-6">
        <div className="flex items-center gap-4 max-w-4xl">
          {/* Base Version */}
          <div className="flex-1">
            <label className="text-xs font-medium text-[#8A8A96] mb-1.5 block">
              Base (Comparing from)
            </label>
            <select
              value={baseId}
              onChange={(e) => setBaseId(e.target.value)}
              className="w-full rounded-lg border border-[#2A2A32] bg-[#1A1A22] px-3 py-2 text-xs text-white outline-none focus:border-[#A78BFA]"
            >
              <option value="CURRENT">Current In-Memory Project (Unsaved + HEAD)</option>
              {versions.map((v) => (
                <option key={`base-${v.commit_id}`} value={v.commit_id}>
                  v{v.sequence_number} &bull; {v.message || "Unnamed"} ({v.commit_id.slice(0, 8)})
                </option>
              ))}
            </select>
          </div>

          <div className="pt-5 text-[#A78BFA]">
            <ArrowRight className="h-5 w-5" />
          </div>

          {/* Target Version */}
          <div className="flex-1">
            <label className="text-xs font-medium text-[#8A8A96] mb-1.5 block">
              Target (Comparing to)
            </label>
            <select
              value={targetId}
              onChange={(e) => setTargetId(e.target.value)}
              className="w-full rounded-lg border border-[#2A2A32] bg-[#1A1A22] px-3 py-2 text-xs text-white outline-none focus:border-[#A78BFA]"
            >
              {versions.map((v) => (
                <option key={`target-${v.commit_id}`} value={v.commit_id}>
                  v{v.sequence_number} &bull; {v.message || "Unnamed"} ({v.commit_id.slice(0, 8)})
                </option>
              ))}
            </select>
          </div>

          <div className="pt-5">
            <Button
              size="sm"
              onClick={() => onRestore(targetId)}
              className="h-9 bg-[#A78BFA] hover:bg-[#B4A0FB] text-xs text-[#1B1430] font-semibold"
            >
              <RotateCcw className="h-3.5 w-3.5 mr-1.5" />
              Restore Target
            </Button>
          </div>
        </div>
      </div>

      {/* Diff Content Body */}
      <div className="p-6 space-y-6 max-w-5xl">
        {loading ? (
          <div className="flex h-48 items-center justify-center text-xs text-[#8A8A96]">
            Computing semantic project differences...
          </div>
        ) : diffReport ? (
          <>
            {/* Summary Metrics Bar */}
            <div className="grid grid-cols-4 gap-4">
              <div className="rounded-xl border border-[#25252D] bg-[#141418] p-4">
                <span className="text-xs text-[#8A8A96] font-medium">Clips Added</span>
                <div className="text-xl font-bold text-emerald-400 mt-1">
                  +{diffReport.summary.clips_added}
                </div>
              </div>

              <div className="rounded-xl border border-[#25252D] bg-[#141418] p-4">
                <span className="text-xs text-[#8A8A96] font-medium">Clips Removed</span>
                <div className="text-xl font-bold text-rose-400 mt-1">
                  -{diffReport.summary.clips_removed}
                </div>
              </div>

              <div className="rounded-xl border border-[#25252D] bg-[#141418] p-4">
                <span className="text-xs text-[#8A8A96] font-medium">Clips Modified</span>
                <div className="text-xl font-bold text-amber-400 mt-1">
                  ~{diffReport.summary.clips_modified}
                </div>
              </div>

              <div className="rounded-xl border border-[#25252D] bg-[#141418] p-4">
                <span className="text-xs text-[#8A8A96] font-medium">Tracks Changed</span>
                <div className="text-xl font-bold text-blue-400 mt-1">
                  {diffReport.summary.tracks_changed}
                </div>
              </div>
            </div>

            {/* Clips Section */}
            <div className="rounded-xl border border-[#25252D] bg-[#141418] overflow-hidden">
              <button
                onClick={() => setClipsExpanded(!clipsExpanded)}
                className="flex w-full items-center justify-between p-4 text-left font-medium text-white hover:bg-white/5 transition-colors"
              >
                <div className="flex items-center gap-2 text-sm">
                  <Film className="h-4 w-4 text-[#A78BFA]" />
                  <span>Timeline Clips ({diffReport.clip_diffs.length})</span>
                </div>
                {clipsExpanded ? <ChevronDown className="h-4 w-4" /> : <ChevronRight className="h-4 w-4" />}
              </button>

              {clipsExpanded && (
                <div className="border-t border-[#25252D] p-4 space-y-2">
                  {diffReport.clip_diffs.length === 0 ? (
                    <p className="text-xs text-[#757582]">No clip differences between these versions.</p>
                  ) : (
                    diffReport.clip_diffs.map((clip) => (
                      <div
                        key={clip.clip_id}
                        className="flex items-center justify-between rounded-lg border border-[#22222A] bg-[#101014] p-3 text-xs"
                      >
                        <div>
                          <div className="flex items-center gap-2">
                            <span className="font-semibold text-white">{clip.clip_name || clip.clip_id}</span>
                            <span
                              className={`px-2 py-0.5 rounded text-[10px] font-semibold uppercase ${
                                clip.change_type === "added"
                                  ? "bg-emerald-500/10 text-emerald-400"
                                  : clip.change_type === "deleted"
                                  ? "bg-rose-500/10 text-rose-400"
                                  : "bg-amber-500/10 text-amber-400"
                              }`}
                            >
                              {clip.change_type}
                            </span>
                          </div>

                          {clip.changes.length > 0 && (
                            <div className="flex flex-wrap gap-2 mt-2">
                              {clip.changes.map((c, i) => (
                                <span
                                  key={i}
                                  className="text-[11px] text-[#A0A0B0] bg-white/5 px-2 py-0.5 rounded"
                                >
                                  {c.kind}
                                </span>
                              ))}
                            </div>
                          )}
                        </div>
                      </div>
                    ))
                  )}
                </div>
              )}
            </div>

            {/* Tracks Section */}
            <div className="rounded-xl border border-[#25252D] bg-[#141418] overflow-hidden">
              <button
                onClick={() => setTracksExpanded(!tracksExpanded)}
                className="flex w-full items-center justify-between p-4 text-left font-medium text-white hover:bg-white/5 transition-colors"
              >
                <div className="flex items-center gap-2 text-sm">
                  <Sliders className="h-4 w-4 text-[#4ECDC4]" />
                  <span>Tracks ({diffReport.track_diffs.length})</span>
                </div>
                {tracksExpanded ? <ChevronDown className="h-4 w-4" /> : <ChevronRight className="h-4 w-4" />}
              </button>

              {tracksExpanded && (
                <div className="border-t border-[#25252D] p-4 space-y-2">
                  {diffReport.track_diffs.length === 0 ? (
                    <p className="text-xs text-[#757582]">No track configuration differences.</p>
                  ) : (
                    diffReport.track_diffs.map((t) => (
                      <div
                        key={t.track_id}
                        className="flex items-center justify-between rounded-lg border border-[#22222A] bg-[#101014] p-3 text-xs"
                      >
                        <span className="font-semibold text-white">{t.track_name}</span>
                        <span className="text-[#8A8A96]">
                          {t.modified_properties.join(", ") || t.change_type}
                        </span>
                      </div>
                    ))
                  )}
                </div>
              )}
            </div>
          </>
        ) : null}
      </div>
    </div>
  );
}
