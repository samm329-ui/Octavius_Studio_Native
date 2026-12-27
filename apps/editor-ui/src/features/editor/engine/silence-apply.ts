import { type Clip, type EditorCommand, type Project } from "./engine-core";
import { rippleDelete } from "./commands";
import type { CutPlan } from "./silence-types";
import {
  captureOwnedEditSnapshot, dispatchEditorCommands, isOwnedEditCurrent,
  stableEditJson, submitOwnedNativeBatch,
} from "../bridge/dispatch-facade";
import { isNativeShell } from "../bridge/native-event-bridge";
import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "../bridge/project-switch";
import { nativeProjectionTransactions } from "../bridge/native-projection-transactions";

/** Use the existing ripple planner to preserve linked clips and their metadata.
 * Regions are display-local to the analyzed clip. Reject ambiguous overlaps
 * before issuing a destructive edit.
 */
export function planAutoCutSilence(clip: Clip, plan: CutPlan, state: Pick<Project, "clips" | "tracks">): EditorCommand[] {
  const duration = clip.display.to - clip.display.from;
  const regions = plan.regions.filter(r => r.action === "remove" && !r.excluded)
    .map(r => ({
      from: clip.display.from + Math.max(0, r.startMs),
      to: clip.display.from + Math.min(duration, r.endMs),
    })).filter(r => Number.isFinite(r.from) && Number.isFinite(r.to) && r.to > r.from)
    .sort((a, b) => a.from - b.from);
  if (!regions.length) return [];
  const clips = Object.values(state.clips);
  const group = clips.filter(c => c.id === clip.id ||
    (!!clip.linkGroupId && c.linkGroupId === clip.linkGroupId));
  const groupIds = new Set(group.map(c => c.id));
  const tracks = new Set(group.map(c => c.trackId));
  if ([...tracks].some(id => !state.tracks[id] || state.tracks[id].locked))
    throw new Error("A linked track is missing or locked.");
  const first = regions[0].from;
  for (const other of clips) {
    if (!tracks.has(other.trackId) || groupIds.has(other.id) || other.display.to <= first) continue;
    if (regions.some(r => other.display.from < r.to && other.display.to > r.from))
      throw new Error("A cut overlaps another clip on the affected track.");
    if (other.linkGroupId && clips.some(c => c.linkGroupId === other.linkGroupId && !tracks.has(c.trackId)))
      throw new Error("A later linked clip extends beyond the affected tracks.");
  }
  return [rippleDelete(regions, { mode: "selected-tracks", trackIds: [...tracks] }, { preserveLinkedSync: false })];
}

/** Apply only to the project and clip that were analyzed. */
export async function applyAutoCutSilence(
  clip: Clip, plan: CutPlan, store: { getState: () => Project }, generation = getProjectSwitchGeneration(),
): Promise<boolean | null> {
  if (isProjectSwitchInProgress() || generation !== getProjectSwitchGeneration() ||
      stableEditJson(store.getState().clips[clip.id]) !== stableEditJson(clip)) return false;
  const owner = await captureOwnedEditSnapshot();
  if (!owner || !isOwnedEditCurrent(owner) || owner.generation !== generation) return false;
  const commands = planAutoCutSilence(clip, plan, store.getState());
  if (!commands.length) return null;
  if (!isNativeShell()) {
    await dispatchEditorCommands(commands);
    return true;
  }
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
