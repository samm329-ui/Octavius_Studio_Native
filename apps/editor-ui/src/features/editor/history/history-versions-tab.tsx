"use client";

import React, { useState } from "react";
import {
  CommitSummary,
  nativeVcsClient,
} from "../bridge/native-vcs-client";
import {
  Clock,
  RotateCcw,
  Layers,
  Search,
  Bookmark,
  Check,
  Copy,
  Plus,
  Filter,
  Download,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { showEditorNotice } from "../editor-notice";

interface HistoryVersionsTabProps {
  versions: CommitSummary[];
  currentCommitId?: string;
  onRestore: (commitId: string) => Promise<void>;
  onCompare: (commitId: string) => void;
  onRefresh: () => Promise<void>;
}

export default function HistoryVersionsTab({
  versions,
  currentCommitId,
  onRestore,
  onCompare,
  onRefresh,
}: HistoryVersionsTabProps) {
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [filterMilestonesOnly, setFilterMilestonesOnly] = useState<boolean>(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const handleCopyId = (id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    navigator.clipboard.writeText(id);
    setCopiedId(id);
    setTimeout(() => setCopiedId(null), 1500);
  };

  const handleExport = async (commitId: string) => {
    try {
      const job = await nativeVcsClient.historicalExport({
        commitId,
        outputPath: `export_vcs_${commitId.slice(0, 8)}.mp4`,
      });
      if (job) {
        showEditorNotice(`Queued isolated export for version (${commitId.slice(0, 8)}). Job: ${job}`);
      }
    } catch (err) {
      showEditorNotice(`Export failed: ${err instanceof Error ? err.message : err}`);
    }
  };

  const filteredVersions = versions.filter((v) => {
    const matchesSearch =
      !searchQuery.trim() ||
      (v.message && v.message.toLowerCase().includes(searchQuery.toLowerCase())) ||
      v.commit_id.toLowerCase().includes(searchQuery.toLowerCase()) ||
      `v${v.sequence_number}`.includes(searchQuery.toLowerCase());

    return matchesSearch;
  });

  return (
    <div className="flex h-full flex-col bg-[#0E0E10]">
      {/* Search & Filter Bar */}
      <div className="flex items-center justify-between border-b border-[#2A2A32] bg-[#141418] px-6 py-3 gap-4">
        <div className="relative flex-1 max-w-md">
          <Search className="absolute left-3 top-1/2 -translate-y-1/2 h-4 w-4 text-[#757582]" />
          <input
            type="text"
            placeholder="Search by version name, message, or commit ID..."
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            className="w-full rounded-lg border border-[#2A2A32] bg-[#1A1A22] pl-9 pr-4 py-1.5 text-xs text-white placeholder-[#757582] outline-none focus:border-[#A78BFA]"
          />
        </div>

        <div className="text-xs text-[#8A8A96]">
          Showing {filteredVersions.length} of {versions.length} versions
        </div>
      </div>

      {/* Version List */}
      <div className="flex-1 overflow-y-auto p-6 space-y-3">
        {filteredVersions.length === 0 ? (
          <div className="flex h-48 flex-col items-center justify-center text-center text-[#8A8A96]">
            <p className="text-sm font-medium">No versions match your search</p>
            <p className="text-xs mt-1">Try searching for a different keyword or commit ID.</p>
          </div>
        ) : (
          filteredVersions.map((v) => {
            const isHead = currentCommitId === v.commit_id;

            return (
              <div
                key={v.commit_id}
                className={`flex items-center justify-between rounded-xl border p-4 transition-colors duration-150 ${
                  isHead
                    ? "border-[#A78BFA]/40 bg-[#14141E] shadow-none"
                    : "border-[#25252D] bg-[#141418] hover:border-[#353540] hover:bg-[#181820]"
                }`}
              >
                {/* Left meta info */}
                <div className="flex items-start gap-4 min-w-0">
                  <div
                    className={`flex h-10 w-10 shrink-0 items-center justify-center rounded-lg font-bold text-xs ${
                      isHead
                        ? "bg-[#A78BFA] text-[#1B1430]"
                        : "bg-[#25252F] text-[#A0A0B0]"
                    }`}
                  >
                    v{v.sequence_number}
                  </div>

                  <div className="min-w-0">
                    <div className="flex items-center gap-2.5">
                      <h4 className="text-sm font-semibold text-white truncate">
                        {v.message || `Version ${v.sequence_number}`}
                      </h4>
                      {isHead && (
                        <span className="text-[10px] font-semibold uppercase tracking-wider text-[#4ECDC4] bg-[#4ECDC4]/10 px-2 py-0.5 rounded border border-[#4ECDC4]/20">
                          Current
                        </span>
                      )}
                    </div>

                    <div className="flex items-center gap-3 mt-1.5 text-xs text-[#8A8A96]">
                      <div className="flex items-center gap-1">
                        <Clock className="h-3 w-3" />
                        <span>{new Date(v.created_at).toLocaleString()}</span>
                      </div>

                      <span>&bull;</span>

                      <button
                        onClick={(e) => handleCopyId(v.commit_id, e)}
                        className="font-mono text-[11px] text-[#A78BFA] hover:underline flex items-center gap-1"
                      >
                        {copiedId === v.commit_id ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
                        {v.commit_id.slice(0, 8)}
                      </button>
                    </div>

                    {/* Diff tags */}
                    <div className="flex flex-wrap gap-1.5 mt-2.5">
                      {v.diff_summary.clips_added > 0 && (
                        <span className="px-2 py-0.5 rounded bg-emerald-500/10 text-emerald-400 border border-emerald-500/20 text-[11px] font-medium">
                          +{v.diff_summary.clips_added} clips
                        </span>
                      )}
                      {v.diff_summary.clips_removed > 0 && (
                        <span className="px-2 py-0.5 rounded bg-rose-500/10 text-rose-400 border border-rose-500/20 text-[11px] font-medium">
                          -{v.diff_summary.clips_removed} clips
                        </span>
                      )}
                      {v.diff_summary.clips_modified > 0 && (
                        <span className="px-2 py-0.5 rounded bg-amber-500/10 text-amber-400 border border-amber-500/20 text-[11px] font-medium">
                          ~{v.diff_summary.clips_modified} edited
                        </span>
                      )}
                      {v.diff_summary.tracks_changed > 0 && (
                        <span className="px-2 py-0.5 rounded bg-blue-500/10 text-blue-400 border border-blue-500/20 text-[11px] font-medium">
                          {v.diff_summary.tracks_changed} tracks
                        </span>
                      )}
                    </div>
                  </div>
                </div>

                {/* Right Action buttons */}
                <div className="flex items-center gap-2 ml-4 shrink-0">
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => handleExport(v.commit_id)}
                    className="h-8 border-[#2A2A32] bg-[#1A1A22] hover:bg-[#252530] text-xs text-[#D0D0DC]"
                  >
                    <Download className="h-3.5 w-3.5 mr-1.5" />
                    Export
                  </Button>

                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => onCompare(v.commit_id)}
                    className="h-8 border-[#2A2A32] bg-[#1A1A22] hover:bg-[#252530] text-xs text-[#D0D0DC]"
                  >
                    <Layers className="h-3.5 w-3.5 mr-1.5" />
                    Compare
                  </Button>

                  <Button
                    size="sm"
                    onClick={() => onRestore(v.commit_id)}
                    className="h-8 bg-[#A78BFA] hover:bg-[#B4A0FB] text-xs text-[#1B1430] font-semibold"
                  >
                    <RotateCcw className="h-3.5 w-3.5 mr-1.5" />
                    Restore
                  </Button>
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
