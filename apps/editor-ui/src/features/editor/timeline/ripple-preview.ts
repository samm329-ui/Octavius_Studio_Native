import type { Clip } from "../engine/engine-core";
import { invokeNative } from "../bridge/native-event-bridge";
import type { RevisionFence } from "../bridge/native-content-driver";

export interface RipplePlan {
  fence: RevisionFence;
  regions: { from: number; to: number }[];
  scope: { explicitTrackIds: string[]; implicitLinkedTrackIds: string[]; blockedTrackIds: string[]; effectiveTrackIds: string[]; warnings: string[] };
  deletes: string[];
  updates: Map<string, { newDisplay: { from: number; to: number }; newTrim: { from: number; to: number } }>;
  creates: Clip[];
  splitNewIdsByOriginal: Map<string, string[]>;
  moves: Map<string, number>;
  blocked: { message: string; trackId?: string; clipId?: string }[];
  warnings: { message: string }[];
  summary: { removedMs: number; affectedTracks: number; clipsRemoved: number; clipsSplit: number; clipsTrimmed: number; clipsMoved: number; emptyRange: boolean };
  valid: boolean;
  validationErrors: string[];
}

type WirePlan = Omit<RipplePlan, "updates" | "splitNewIdsByOriginal" | "moves"> & {
  updates: Record<string, RipplePlan["updates"] extends Map<string, infer V> ? V : never>;
  splitNewIdsByOriginal: Record<string, string[]>;
  moves: Record<string, number>;
};

/** Convert native preview data for the timeline display. */
export async function getRipplePreview(regions: { from: number; to: number }[]): Promise<RipplePlan | null> {
  const result = await invokeNative<WirePlan>("octavius_ripple_preview", {
    regions, scope: { mode: "all-unlocked" }, preserveLinkedSync: true,
  });
  if (!result) return null;
  return { ...result, updates: new Map(Object.entries(result.updates)),
    splitNewIdsByOriginal: new Map(Object.entries(result.splitNewIdsByOriginal)),
    moves: new Map(Object.entries(result.moves)) };
}
