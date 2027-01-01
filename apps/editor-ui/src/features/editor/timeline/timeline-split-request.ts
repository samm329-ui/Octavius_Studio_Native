
import type { EditorCommand, Project } from "../engine/engine-core";
import { guardedSplitClip } from "../engine/split-guard";

/** Reject unsupported animation before publishing an optimistic split. */
export function requestTimelineSplit(
  project: Project, clipId: string | null | undefined, timeMs: number,
  dispatch: (command: EditorCommand) => void,
): boolean {
  const command = guardedSplitClip(project.clips, clipId, timeMs);
  if (!command || !clipId) return false;
  dispatch(command);
  return true;
}
