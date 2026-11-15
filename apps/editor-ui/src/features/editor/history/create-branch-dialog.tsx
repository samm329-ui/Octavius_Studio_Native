"use client";

import React, { useState } from "react";
import { X, GitBranch, Sparkles } from "lucide-react";
import { Button } from "@/components/ui/button";
import { nativeVcsClient, CommitSummary } from "../bridge/native-vcs-client";
import { showEditorNotice } from "../editor-notice";

interface CreateBranchDialogProps {
  open: boolean;
  onClose: () => void;
  fromCommitId?: string | null;
  versions?: CommitSummary[];
  onBranchCreated: (branchName: string) => Promise<void>;
}

const PRESET_COLORS = [
  { name: "Cyan", value: "#08B8E9" },
  { name: "Purple", value: "#A78BFA" },
  { name: "Emerald", value: "#10B981" },
  { name: "Amber", value: "#F59E0B" },
  { name: "Rose", value: "#F43F5E" },
];

export default function CreateBranchDialog({
  open,
  onClose,
  fromCommitId,
  versions = [],
  onBranchCreated,
}: CreateBranchDialogProps) {
  const [branchName, setBranchName] = useState("");
  const [selectedCommitId, setSelectedCommitId] = useState(fromCommitId || "");
  const [selectedColor, setSelectedColor] = useState(PRESET_COLORS[0].value);
  const [creating, setCreating] = useState(false);

  // Fresh form on every open; `fromCommitId` still wins via the effect below.
  React.useEffect(() => {
    if (!open) return;
    setBranchName("");
    setSelectedColor(PRESET_COLORS[0].value);
    setCreating(false);
  }, [open]);

  React.useEffect(() => {
    if (fromCommitId) {
      setSelectedCommitId(fromCommitId);
    }
  }, [fromCommitId]);

  React.useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const handleCreate = async () => {
    const cleanName = branchName.trim().replace(/\s+/g, "-").toLowerCase();
    if (!cleanName) {
      showEditorNotice("Please enter a valid branch name.");
      return;
    }

    setCreating(true);
    try {
      const created = await nativeVcsClient.createBranch(
        cleanName,
        selectedCommitId || undefined,
        selectedColor
      );

      if (created) {
        showEditorNotice(`Branch "${cleanName}" created successfully.`);
        await onBranchCreated(cleanName);
        setBranchName("");
        onClose();
      }
    } catch (err) {
      console.error("[CreateBranch] Failed:", err);
      showEditorNotice(`Failed to create branch: ${err instanceof Error ? err.message : err}`);
    } finally {
      setCreating(false);
    }
  };

  return (
    <div className="fixed inset-0 z-[600] flex items-center justify-center bg-black/75 backdrop-blur-sm animate-in fade-in duration-150">
      <div className="relative w-full max-w-md rounded-2xl border border-[#2D283E] bg-[#14121B] p-6 text-white shadow-2xl">
        {/* Header */}
        <div className="flex items-center justify-between pb-4 border-b border-[#252232]">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#A78BFA]/20 text-[#A78BFA]">
              <GitBranch className="h-5 w-5" />
            </div>
            <div>
              <h3 className="text-base font-semibold text-white">Create New Branch</h3>
              <p className="text-xs text-gray-400">Fork an isolated timeline line from any commit</p>
            </div>
          </div>
          <button
            onClick={onClose}
            className="rounded-lg p-1.5 text-gray-400 hover:bg-white/5 hover:text-white transition-colors"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Form Body */}
        <div className="space-y-4 py-4">
          <div>
            <label className="block text-xs font-medium text-gray-300 mb-1.5">
              Branch Name
            </label>
            <input
              type="text"
              value={branchName}
              onChange={(e) => setBranchName(e.target.value)}
              placeholder="e.g. director-cut, color-experiments"
              autoFocus
              className="w-full rounded-xl border border-[#2D283E] bg-[#1C1A26] px-3.5 py-2.5 text-sm text-white placeholder-gray-500 focus:border-[#A78BFA] focus:outline-none focus:ring-1 focus:ring-[#A78BFA]"
            />
          </div>

          <div>
            <label className="block text-xs font-medium text-gray-300 mb-1.5">
              Starting Commit
            </label>
            <select
              value={selectedCommitId}
              onChange={(e) => setSelectedCommitId(e.target.value)}
              className="w-full rounded-xl border border-[#2D283E] bg-[#1C1A26] px-3 py-2.5 text-sm text-white focus:border-[#A78BFA] focus:outline-none focus:ring-1 focus:ring-[#A78BFA]"
            >
              <option value="">Current HEAD (latest edit)</option>
              {versions.map((v) => (
                <option key={v.commit_id} value={v.commit_id}>
                  v{v.sequence_number} &mdash; {v.message || v.commit_id.slice(0, 8)}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label className="block text-xs font-medium text-gray-300 mb-2">
              Branch Line Color
            </label>
            <div className="flex items-center gap-3">
              {PRESET_COLORS.map((col) => (
                <button
                  key={col.value}
                  type="button"
                  onClick={() => setSelectedColor(col.value)}
                  className={`h-7 w-7 rounded-full flex items-center justify-center transition-colors ${
                    selectedColor === col.value
                      ? "ring-2 ring-white ring-offset-2 ring-offset-[#14121B] scale-110"
                      : "opacity-80 hover:opacity-100"
                  }`}
                  style={{ backgroundColor: col.value }}
                />
              ))}
            </div>
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end gap-2.5 pt-4 border-t border-[#252232]">
          <Button
            variant="outline"
            size="sm"
            onClick={onClose}
            className="border-[#2D283E] bg-[#1C1A26] text-gray-300 hover:bg-[#252234] hover:text-white"
          >
            Cancel
          </Button>
          <Button
            size="sm"
            onClick={handleCreate}
            disabled={creating || !branchName.trim()}
            className="bg-[#A78BFA] text-[#1B1430] hover:bg-[#B4A0FB] shadow-none font-semibold"
          >
            {creating ? "Creating..." : "Create Branch"}
          </Button>
        </div>
      </div>
    </div>
  );
}
