import type { EditorCommand, Project } from "./engine-core";
import { updateClipProperties } from "./commands";

/** Each clip's speed and display range are one native mutation. */
export function planClipSpeedEdit(
  project: Pick<Project, "clips">, ids: readonly string[], requested: number,
): EditorCommand[] {
  if (!Number.isFinite(requested)) return [];
  const speed = Math.max(1, Math.min(1000, requested));
  const commands: EditorCommand[] = [];
  for (const id of new Set(ids)) {
    const clip = project.clips[id];
    if (!clip) continue;
    const sourceDuration = clip.trim.to - clip.trim.from;
    const playbackRate = Number(clip.details.playbackRate ?? 1);
    if (!(sourceDuration > 0) || !Number.isFinite(playbackRate)) continue;
    const rate = Math.max(0.0625, speed / 100 * Math.max(0, playbackRate));
    const duration = Math.max(1, Math.round(sourceDuration / rate));
    commands.push(updateClipProperties(id, {
      details: { timeRemap: speed },
      display: { from: clip.display.from, to: clip.display.from + duration },
      trim: { ...clip.trim },
    }));
  }
  return commands;
}
