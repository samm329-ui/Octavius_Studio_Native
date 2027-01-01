/**
 * timeline-ripple-actions.ts
 *
 * Encapsulates timeline ripple delete actions and preview state.
 */

import { useState, useCallback, useEffect, useRef } from "react";
import { toast } from "sonner";
import { engineStore, type Project, type Clip } from "../engine/engine-core";
import { getRipplePreview, type RipplePlan } from "./ripple-preview";
import { rippleDelete } from "../engine/commands";
import { rippleDeleteIntent } from "./timeline-delete-ownership";
import { submitOwnedNativeBatch } from "../bridge/dispatch-facade";
import { nativeProjectionTransactions } from "../bridge/native-projection-transactions";
import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "../bridge/project-switch";

interface UseTimelineRippleActionsParams {
  dispatch: (command: any) => void;
  selection: string[];
}

export function useTimelineRippleActions({
  dispatch,
  selection,
}: UseTimelineRippleActionsParams) {
  const [ripplePreview, setRipplePreview] = useState<RipplePlan | null>(null);
  const [rippleProject, setRippleProject] = useState<Project | null>(null);
  const confirming = useRef(false);

  const previewRequest = useRef(0);
  const doRipple = useCallback(async (regions: { from: number; to: number }[]) => {
    const request = ++previewRequest.current;
    const state = engineStore.getState();
    const generation = getProjectSwitchGeneration();
    try {
      const plan = await getRipplePreview(regions);
      if (request !== previewRequest.current || generation !== getProjectSwitchGeneration() ||
          state.clips !== engineStore.getState().clips) return;
      if (!plan) { toast.error("Native editor engine unavailable"); return; }
      if (!plan.valid) { toast.error(plan.validationErrors.join("; ")); return; }
      if (!plan.deletes.length && !plan.updates.size && !plan.creates.length && !plan.moves.size) {
        if (plan.blocked.length) toast.warning(plan.blocked[0].message);
        else toast.info("Nothing to ripple delete");
        return;
      }
      setRippleProject(state);
      setRipplePreview(plan);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "Ripple preview failed");
    }
  }, []);

  const handleRippleConfirm = useCallback(async () => {
    if (!ripplePreview || !rippleProject || confirming.current) return;
    const current = engineStore.getState();
    if (isProjectSwitchInProgress() || current.clips !== rippleProject.clips ||
        current.tracks !== rippleProject.tracks || current.transitions !== rippleProject.transitions ||
        current.keyframesByClip !== rippleProject.keyframesByClip) {
      toast.warning("Timeline changed. Review the ripple delete again.");
      setRipplePreview(null);
      setRippleProject(null);
      return;
    }
    const generation = getProjectSwitchGeneration();
    confirming.current = true;
    const regions = ripplePreview.regions.map((r) => ({ from: r.from, to: r.to }));
    try {
      const command = rippleDelete(regions, { mode: "all-unlocked" }, { preserveLinkedSync: true });
      const result = await submitOwnedNativeBatch([command], ripplePreview.fence);
      const applied = result.status === "committed";
      if (applied) nativeProjectionTransactions.request(generation);
      if (generation !== getProjectSwitchGeneration()) return;
      if (applied !== true) {
        toast.error("Ripple delete could not be confirmed. Check the refreshed timeline.");
        return;
      }
      const secs = (ripplePreview.summary.removedMs / 1000).toFixed(1);
      toast.success(`Ripple delete complete — ${secs}s removed`);
      if (ripplePreview.blocked.length) toast.warning(ripplePreview.blocked[0].message);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "Ripple delete failed");
    } finally {
      confirming.current = false;
      setRipplePreview(null);
      setRippleProject(null);
    }
  }, [ripplePreview, rippleProject, dispatch]);

  const handleRippleCancel = useCallback(() => {
    ++previewRequest.current;
    setRipplePreview(null);
    setRippleProject(null);
  }, []);

  // Shift+Delete → canonical ripple delete
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!rippleDeleteIntent(e.key, e.shiftKey)) return;
      const tag = (document.activeElement?.tagName ?? "").toLowerCase();
      if (
        tag === "input" ||
        tag === "textarea" ||
        (document.activeElement as HTMLElement)?.isContentEditable
      )
        return;
      e.preventDefault();
      const state = engineStore.getState();
      const sel = state.ui.selection ?? [];
      let regions: { from: number; to: number }[] = [];
      const markIn = state.ui.markIn;
      const markOut = state.ui.markOut;
      if (markIn != null && markOut != null && markIn !== markOut) {
        regions = [{ from: Math.min(markIn, markOut), to: Math.max(markIn, markOut) }];
      } else if (sel.length > 0) {
        regions = sel
          .map((id) => state.clips[id])
          .filter(Boolean)
          .map((c) => ({ from: (c as Clip).display.from, to: (c as Clip).display.to }));
      } else {
        return;
      }
      if (regions.length === 0) return;
      doRipple(regions);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [selection, doRipple]);

  return {
    ripplePreview,
    rippleProject,
    setRipplePreview,
    setRippleProject,
    doRipple,
    handleRippleConfirm,
    handleRippleCancel,
  };
}
