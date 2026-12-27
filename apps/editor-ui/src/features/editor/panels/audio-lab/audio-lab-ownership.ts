import type { Project } from "../../engine/engine-core";
import type { ProjectEnvelope } from "../../bridge/native-content-driver";
import { stableEditJson } from "../../bridge/dispatch-facade";

/** Resolve a clip window in the selected file's coordinates. */
export function audioLabSourceRange(from: number, to: number, offset = 0):
  { inMs: number; outMs: number } | null {
  const inMs = from + offset;
  const outMs = to + offset;
  return Number.isFinite(inMs) && Number.isFinite(outMs) &&
    inMs >= 0 && outMs > inMs ? { inMs, outMs } : null;
}

/** A bake may survive unrelated edits, but never a source or lifecycle change. */
export function isAudioLabBakeCurrent(
  start: ProjectEnvelope, latest: ProjectEnvelope, clipId: string,
  assetIds: readonly (string | null)[],
): boolean {
  if (start.fence.epoch !== latest.fence.epoch) return false;
  const signature = (envelope: ProjectEnvelope) => {
    const project = envelope.project as unknown as Project;
    return stableEditJson({
      clip: project.clips?.[clipId],
      assets: (project.mediaAssets ?? []).filter(a => assetIds.includes(a.id)),
    });
  };
  return signature(start) === signature(latest);
}
