import { type Clip, type Project } from "./engine-core";
import type { CutPlan } from "./silence-types";
import {
  captureOwnedEditSnapshot, isOwnedEditCurrent,
  stableEditJson, submitOwnedNativeBatch,
} from "../bridge/dispatch-facade";
import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "../bridge/project-switch";
import { nativeProjectionTransactions } from "../bridge/native-projection-transactions";

/** Apply only to the project and clip that were analyzed. */
export async function applyAutoCutSilence(
  clip: Clip, plan: CutPlan, store: { getState: () => Project }, generation = getProjectSwitchGeneration(),
): Promise<boolean | null> {
  if (isProjectSwitchInProgress() || generation !== getProjectSwitchGeneration() ||
      stableEditJson(store.getState().clips[clip.id]) !== stableEditJson(clip)) return false;
  const owner = await captureOwnedEditSnapshot();
  if (!owner || !isOwnedEditCurrent(owner) || owner.generation !== generation) return false;
  const regions = plan.regions.filter(r => r.action === "remove" && !r.excluded)
    .map(r => ({ from: r.startMs, to: r.endMs }));
  if (!regions.length) return null;
  const commands = [{ type: "AUTO_CUT_SILENCE" as const, payload: { clipId: clip.id, regions } }];
  if (!owner.fence) return false;
  const result = await submitOwnedNativeBatch(commands, owner.fence);
  if (result.status === "committed") {
    nativeProjectionTransactions.request(generation);
    return true;
  }
  if (result.status === "unknown")
    throw new Error(`Cut outcome is unknown. Check the timeline before retrying. Transaction ${result.transactionId}.`);
  return false;
}

/** Check coverage of the resulting clip window in authoritative project state. */
export function verifyAutoCutCoverage(clip: Clip, plan: CutPlan, project: Pick<Project, "clips">): boolean {
  if (!clip.assetId || !(plan.finalDurationMs > 0)) return false;
  const from = clip.display.from;
  const to = from + plan.finalDurationMs;
  const spans = Object.values(project.clips)
    .filter(c => c.trackId === clip.trackId && c.assetId === clip.assetId)
    .map(c => ({ from: Math.max(from, c.display.from), to: Math.min(to, c.display.to) }))
    .filter(r => r.to > r.from).sort((a, b) => a.from - b.from);
  let cursor = from;
  for (const span of spans) {
    if (span.from > cursor + 0.01) return false;
    cursor = Math.max(cursor, span.to);
  }
  return cursor >= to - 0.01;
}

export { formatTimeHundredths as formatTime } from "@/lib/format/time";
