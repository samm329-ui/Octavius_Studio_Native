"use client";

import React, { useState, useEffect } from "react";
import {
  GitMerge,
  X,
  AlertTriangle,
  CheckCircle2,
  ArrowRight,
  GitBranch,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  BranchRef,
  MergeConflict,
  nativeVcsClient,
} from "../bridge/native-vcs-client";
import { hydrateFromNativeProject } from "../bridge/native-authority-hydrate";
import { exitHistoricalPreview, isHistoricalPreviewActive } from "./historical-preview";
import { showEditorNotice } from "../editor-notice";

interface CombineDialogProps {
  open: boolean;
  currentBranch?: BranchRef;
  onClose: () => void;
  onCombined: () => Promise<void>;
}

export default function CombineDialog({
  open,
  currentBranch,
  onClose,
  onCombined,
}: CombineDialogProps) {
  const [branches, setBranches] = useState<BranchRef[]>([]);
  const [selectedBranchId, setSelectedBranchId] = useState<string>("");
  const [loading, setLoading] = useState<boolean>(false);
  const [conflicts, setConflicts] = useState<MergeConflict[] | null>(null);
  const [resolutions, setResolutions] = useState<Record<string, "ours" | "theirs">>({});

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  // Fresh start every time the dialog opens. Enforces the phase machine:
  // pick-branch -> (conflicts) -> resolving; a reopen must never resume
  // a stale conflict list or half-applied resolutions.
  useEffect(() => {
    if (!open) return;
    setBranches([]);
    setSelectedBranchId("");
    setLoading(false);
    setConflicts(null);
    setResolutions({});
  }, [open]);

  useEffect(() => {
    if (!open) return;

    const loadBranches = async () => {
      try {
        const graph = await nativeVcsClient.getGraph();
        if (graph) {
          // Unique branches from nodes
          const branchMap = new Map<string, BranchRef>();
          graph.nodes.forEach((n) => {
            if (n.branch_id !== currentBranch?.id && !branchMap.has(n.branch_id)) {
              branchMap.set(n.branch_id, {
                id: n.branch_id,
                name: n.branch_name,
                color: n.branch_color,
                head_commit_id: n.commit_id,
                created_from_commit_id: null,
                created_at: n.created_at,
                updated_at: n.created_at,
                archived: false,
              });
            }
          });
          const list = Array.from(branchMap.values());
          setBranches(list);
          if (list.length > 0) {
            setSelectedBranchId(list[0].id);
          }
        }
      } catch (err) {
        console.error("[Combine] Failed to load branches:", err);
      }
    };

    void loadBranches();
  }, [open, currentBranch]);

  if (!open) return null;

  const handleExecuteCombine = async () => {
    const targetBranch = branches.find((b) => b.id === selectedBranchId);
    if (!targetBranch || !targetBranch.head_commit_id) return;

    if (isHistoricalPreviewActive()) await exitHistoricalPreview();
    setLoading(true);
    try {
      const outcome = await nativeVcsClient.combineBranches(
        targetBranch.head_commit_id,
        Object.keys(resolutions).length > 0 ? resolutions : undefined
      );

      if (outcome) {
        if (outcome.type === "Success") {
          // Clear conflict-phase state so the dialog can pick again.
          setConflicts(null);
          setResolutions({});
          await hydrateFromNativeProject(outcome.project);
          showEditorNotice(
            `Successfully combined "${targetBranch.name}" into "${currentBranch?.name}".`
          );
          await onCombined();
        } else if (outcome.type === "Conflict") {
          setConflicts(outcome.conflicts);
          // Default all resolutions to "ours"
          const initialRes: Record<string, "ours" | "theirs"> = {};
          outcome.conflicts.forEach((c) => {
            initialRes[c.conflict_id] = "ours";
          });
          setResolutions(initialRes);
        }
      }
    } catch (err) {
      console.error("[Combine] Failed:", err);
      showEditorNotice(`Combine failed: ${err instanceof Error ? err.message : err}`);
    } finally {
      setLoading(false);
    }
  };

  const setConflictChoice = (conflictId: string, choice: "ours" | "theirs") => {
    setResolutions((prev) => ({
      ...prev,
      [conflictId]: choice,
    }));
  };

  return (
    <div className="fixed inset-0 z-[600] pointer-events-auto flex items-center justify-center bg-black/75 backdrop-blur-sm animate-in fade-in duration-150">
      <div className="relative pointer-events-auto w-full max-w-lg rounded-xl border border-[#2A2A32] bg-[#141418] p-6 text-white shadow-2xl">
        {/* Header */}
        <div className="flex items-center justify-between pb-4 border-b border-[#2A2A32]">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-[#4ECDC4]/20 text-[#4ECDC4]">
              <GitMerge className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-white">Combine Version Lines</h3>
              <p className="text-xs text-[#8A8A96]">
                Bring edits from another version line into {currentBranch?.name}
              </p>
            </div>
          </div>
          <button
            onClick={onClose}
            className="rounded-lg p-1 text-[#8A8A96] hover:bg-white/5 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Body */}
        <div className="mt-4 space-y-4">
          {!conflicts ? (
            <div>
              <label className="text-xs font-medium text-[#8A8A96] block mb-1.5">
                Select Source Version Line
              </label>
              {branches.length === 0 ? (
                <p className="text-xs text-[#757582] py-4 text-center">
                  No other version lines exist in this project yet.
                </p>
              ) : (
                <div className="space-y-2">
                  {branches.map((b) => (
                    <div
                      key={b.id}
                      onClick={() => setSelectedBranchId(b.id)}
                      className={`flex items-center justify-between p-3 rounded-lg border cursor-pointer transition-colors ${
                        selectedBranchId === b.id
                          ? "border-[#4ECDC4] bg-[#4ECDC4]/10"
                          : "border-[#25252D] bg-[#1A1A22] hover:border-[#353540]"
                      }`}
                    >
                      <div className="flex items-center gap-2.5">
                        <span
                          className="h-2.5 w-2.5 rounded-full"
                          style={{ backgroundColor: b.color || "#4ECDC4" }}
                        />
                        <span className="text-xs font-semibold text-white">{b.name}</span>
                      </div>
                      <span className="text-[11px] text-[#8A8A96]">
                        HEAD: {b.head_commit_id?.slice(0, 8) || "None"}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          ) : (
            /* Conflict Resolver UI */
            <div className="space-y-3">
              <div className="flex items-center gap-2 p-3 rounded-lg bg-amber-400/10 border border-amber-400/20 text-amber-400 text-xs">
                <AlertTriangle className="h-4 w-4 shrink-0" />
                <span>
                  {conflicts.length} conflict(s) detected. Choose which version to keep for each item.
                </span>
              </div>

              <div className="max-h-60 overflow-y-auto space-y-2.5 pr-1">
                {conflicts.map((c) => {
                  const choice = resolutions[c.conflict_id] || "ours";
                  return (
                    <div
                      key={c.conflict_id}
                      className="p-3 rounded-lg border border-[#25252D] bg-[#101014] text-xs space-y-2"
                    >
                      <div className="font-semibold text-white">{c.description}</div>
                      <div className="flex items-center gap-2">
                        <button
                          onClick={() => setConflictChoice(c.conflict_id, "ours")}
                          className={`flex-1 py-1 px-2.5 rounded text-[11px] font-medium border transition-colors ${
                            choice === "ours"
                              ? "bg-[#A78BFA] text-[#1B1430] border-[#A78BFA]"
                              : "bg-[#1A1A22] text-[#A0A0B0] border-[#2A2A32] hover:text-white"
                          }`}
                        >
                          Keep Current Line
                        </button>
                        <button
                          onClick={() => setConflictChoice(c.conflict_id, "theirs")}
                          className={`flex-1 py-1 px-2.5 rounded text-[11px] font-medium border transition-colors ${
                            choice === "theirs"
                              ? "bg-[#4ECDC4] text-black font-semibold border-[#4ECDC4]"
                              : "bg-[#1A1A22] text-[#A0A0B0] border-[#2A2A32] hover:text-white"
                          }`}
                        >
                          Use Incoming Line
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="mt-6 flex items-center justify-end gap-2 pt-4 border-t border-[#2A2A32]">
          <Button
            variant="outline"
            size="sm"
            onClick={onClose}
            disabled={loading}
            className="h-8 border-[#2A2A32] bg-[#1A1A22] text-xs text-[#A0A0B0] hover:bg-[#252530]"
          >
            Cancel
          </Button>
          <Button
            size="sm"
            onClick={handleExecuteCombine}
            disabled={loading || branches.length === 0}
            className="h-8 bg-[#4ECDC4] hover:bg-[#3dbdb4] text-xs font-semibold text-black shadow-sm"
          >
            {conflicts ? "Apply Resolutions & Combine" : "Combine Lines"}
          </Button>
        </div>
      </div>
    </div>
  );
}
