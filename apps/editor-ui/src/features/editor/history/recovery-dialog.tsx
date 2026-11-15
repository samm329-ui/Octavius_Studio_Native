"use client";

import React, { useState, useEffect, useCallback } from "react";
import { AlertTriangle, Clock, RefreshCw, X, ShieldAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  RecoveryCandidate,
  nativeVcsClient,
} from "../bridge/native-vcs-client";
import { hydrateFromNativeProject } from "../bridge/native-authority-hydrate";
import { showEditorNotice } from "../editor-notice";

// Module-level set of session IDs dismissed by the user in this application session
const sessionDismissedIds = new Set<string>();

export default function RecoveryDialog() {
  const [candidates, setCandidates] = useState<RecoveryCandidate[]>([]);
  const [open, setOpen] = useState<boolean>(false);
  // Single source of truth for "a destructive action is in flight"; the old
  // recovering/discarding booleans plus an isActionInProgressRef mirrored the
  // same fact in three places.
  const [op, setOp] = useState<"idle" | "recovering" | "discarding">("idle");
  const recovering = op === "recovering";
  const discarding = op === "discarding";

  const scanForCandidates = useCallback(async () => {
    try {
      console.log("[RecoveryDialog] Scanning for recovery candidates...");
      const found = await nativeVcsClient.scanRecovery();
      console.log("[RecoveryDialog] Raw candidates found on disk:", found?.length ?? 0, found);
      if (found && found.length > 0) {
        // Filter out candidates previously dismissed during this application session
        const pending = found.filter((c) => !sessionDismissedIds.has(c.sessionId));
        console.log("[RecoveryDialog] Candidates pending after session filter:", pending.length);
        if (pending.length > 0) {
          setCandidates(pending);
          setOpen(true);
        } else {
          setCandidates([]);
          setOpen(false);
        }
      } else {
        setCandidates([]);
        setOpen(false);
      }
    } catch (err) {
      console.warn("[RecoveryDialog] Scan failed (likely off-shell):", err);
    }
  }, []);

  useEffect(() => {
    let isMounted = true;
    void scanForCandidates();

    // Listen for VCS state change events to re-scan if a crash recovery candidate was added
    const onVcsChanged = () => {
      if (isMounted) void scanForCandidates();
    };
    window.addEventListener("octavius-vcs-changed", onVcsChanged);

    return () => {
      isMounted = false;
      window.removeEventListener("octavius-vcs-changed", onVcsChanged);
    };
  }, [scanForCandidates]);

  // Handle Escape key to safely dismiss/defer the current candidate without deleting
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        console.log("[RecoveryDialog] Escape pressed, deferring candidate prompt");
        e.preventDefault();
        e.stopPropagation();
        handleDismiss();
      }
    };
    window.addEventListener("keydown", onKey, { capture: true });
    return () => window.removeEventListener("keydown", onKey, { capture: true });
  }, [open, candidates]);

  if (!open || candidates.length === 0) return null;

  const candidate = candidates[0];

  // Dismiss (X) or Escape: Defers prompt for current session without deleting recovery file on disk
  const handleDismiss = (e?: React.MouseEvent) => {
    if (e) {
      e.stopPropagation();
      e.preventDefault();
    }
    console.log(`[RecoveryDialog] Dismissing prompt for candidate session: ${candidate.sessionId} (file preserved on disk)`);
    sessionDismissedIds.add(candidate.sessionId);

    const remaining = candidates.slice(1);
    setCandidates(remaining);
    if (remaining.length === 0) {
      setOpen(false);
    }
  };

  const handleRecover = async (e: React.MouseEvent) => {
    e.stopPropagation();
    e.preventDefault();
    if (op !== "idle") return;

    setOp("recovering");
    console.log(`[RecoveryDialog] Recover button clicked for: ${candidate.sessionId} path=${candidate.path}`);

    try {
      const restored = await nativeVcsClient.recoverCandidate(candidate.path);
      console.log("[RecoveryDialog] Native recovery outcome:", restored ? "SUCCESS" : "NULL");

      if (restored) {
        await hydrateFromNativeProject(restored);
        sessionDismissedIds.add(candidate.sessionId);
        showEditorNotice(`Interrupted session (${candidate.projectName || "Untitled Project"}) recovered successfully.`);

        const next = candidates.slice(1);
        setCandidates(next);
        if (next.length === 0) {
          setOpen(false);
        }
      } else {
        throw new Error("Native recovery returned empty project payload.");
      }
    } catch (err) {
      console.error("[RecoveryDialog] Recovery failed:", err);
      showEditorNotice(`Recovery failed: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setOp("idle");
    }
  };

  const handleDiscard = async (e: React.MouseEvent) => {
    e.stopPropagation();
    e.preventDefault();
    if (op !== "idle") return;

    setOp("discarding");
    console.log(`[RecoveryDialog] Discard button clicked for: ${candidate.sessionId} path=${candidate.path}`);

    try {
      const ok = await nativeVcsClient.discardCandidate(candidate.path);
      console.log("[RecoveryDialog] Native discard outcome:", ok);

      sessionDismissedIds.add(candidate.sessionId);
      showEditorNotice(`Recovery snapshot for "${candidate.projectName || "Untitled Project"}" discarded.`);

      const next = candidates.slice(1);
      setCandidates(next);
      if (next.length === 0) {
        setOpen(false);
      }
    } catch (err) {
      console.error("[RecoveryDialog] Discard failed:", err);
      showEditorNotice(`Discard failed: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setOp("idle");
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="recovery-dialog-title"
      className="fixed inset-0 z-[10080] pointer-events-auto flex items-center justify-center bg-black/85 backdrop-blur-md animate-in fade-in duration-150"
      onClick={(e) => {
        // Prevent backdrop clicks from bubbling into underlying editor controls
        e.stopPropagation();
      }}
    >
      <div
        className="relative pointer-events-auto w-full max-w-md rounded-2xl border border-amber-500/40 bg-[#141418] p-6 text-white shadow-2xl shadow-amber-500/10"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-start justify-between pb-4 border-b border-[#2A2A32]">
          <div className="flex items-start gap-3.5">
            <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-amber-500/15 text-amber-400">
              <ShieldAlert className="h-5 w-5" />
            </div>
            <div>
              <h3 id="recovery-dialog-title" className="text-base font-semibold text-white">
                Unsaved Work Detected
              </h3>
              <p className="text-xs text-[#8A8A96] mt-0.5">
                Octavius detected a recovery snapshot from an interrupted session.
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={handleDismiss}
            className="pointer-events-auto rounded-lg p-1 text-gray-400 hover:text-white hover:bg-white/10 transition-colors"
            title="Dismiss prompt (preserves snapshot on disk)"
            aria-label="Close dialog"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Details Card */}
        <div className="my-5 rounded-xl border border-[#25252D] bg-[#101014] p-4 text-xs space-y-2.5">
          <div className="flex justify-between text-[#8A8A96]">
            <span>Project Name:</span>
            <span className="font-semibold text-white">{candidate.projectName || "Untitled Project"}</span>
          </div>
          <div className="flex justify-between text-[#8A8A96]">
            <span>Last Modified:</span>
            <span className="font-medium text-white">
              {new Date(candidate.updatedUnixMs).toLocaleString()}
            </span>
          </div>
          <div className="flex justify-between text-[#8A8A96]">
            <span>Unsaved Changes:</span>
            <span className="font-semibold text-amber-400">{candidate.revision} edits</span>
          </div>
          {candidates.length > 1 && (
            <div className="pt-1 text-[11px] text-gray-400">
              +{candidates.length - 1} other recovery snapshot(s) found
            </div>
          )}
        </div>

        {/* Action Buttons */}
        <div className="flex items-center justify-end gap-2.5 pt-2">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={handleDiscard}
            disabled={recovering || discarding}
            className="pointer-events-auto text-xs text-[#8A8A96] hover:text-white hover:bg-white/5 cursor-pointer"
          >
            {discarding ? "Discarding..." : "Discard"}
          </Button>

          <Button
            type="button"
            size="sm"
            onClick={handleRecover}
            disabled={recovering || discarding}
            className="pointer-events-auto h-8 bg-amber-500 hover:bg-amber-600 active:bg-amber-700 text-xs font-semibold text-black shadow-sm cursor-pointer"
          >
            {recovering ? "Recovering..." : "Recover Project"}
          </Button>
        </div>
      </div>
    </div>
  );
}
