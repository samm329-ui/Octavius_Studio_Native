/**
 * Browser → native matte delivery (staging client).
 *
 * The native renderer — preview and export alike — owns its project snapshot
 * and reads mattes from `<project assets>/mattes`, never from IndexedDB. Both
 * consumers therefore stage before they ask Rust to resolve a matte frame:
 *
 *   - export (`store/use-download-state.ts`) stages the export window;
 *   - preview (`matte-preview-stager.ts`) stages the whole timeline.
 *
 * The transfer is
 *
 *   begin(expected timestamps) → append(pts_us, alpha) → finish()
 *
 * The source matte set in IndexedDB is only read — it is never rewritten,
 * moved or deleted. Published versions are immutable; a cancelled transfer
 * only discards its own temp directory.
 */

import { engineStore, type Clip } from "../../engine/engine-core";
import { updateDetails } from "../../engine/commands";
import { dispatchEditorCommand } from "../../bridge/dispatch-facade";
import { invokeNative, isNativeShell } from "../../bridge/native-event-bridge";
import { getRevisionChunkLayers, getSet, revisionExists } from "../browser/matte-store";
import type { MatteChunkRecord } from "../browser/types";
import { resolveChunkIndex } from "../render/matte-source";
import {
	bytesToBase64,
	canonicalMatteMask,
	planMatteSet,
	type MatteClipTiming,
	type MatteSetMeta,
	type MatteSetPlan,
} from "./matte-plan";
import { browserMatteReference, clipMaskBag as maskBag, matteSetIdOfMask } from "./matte-revision-plan";

export const MATTE_STAGE_FORMAT = "r8";

export interface StagedMatteSet {
  setId: string;
  version: number;
  frameCount: number;
  dir?: string;
}

export interface MatteStager {
  /** Stage every matte set the export needs. Rejects on any incomplete set. */
  stage(window: { startFrame: number; totalFrames: number; fps: number }): Promise<StagedMatteSet[]>;
  /** Discard in-flight transfers. Safe to call concurrently with `stage`. */
  abort(): Promise<void>;
}

interface MatteStageBeginResult {
  staging_id: string;
  set_id: string;
  version: number;
  frame_bytes: number;
}

interface MatteStageFinishedResult {
  set_id: string;
  version: number;
  frame_count: number;
  dir: string;
}

/** Canonical wire mask consumed by the native evaluator. */
export { canonicalMatteMask } from "./matte-plan";

/**
 * True when `clip` already carries the canonical native mask entry for `setId`
 * (a matte reference with NO `enabled` key, which the browser skips and the
 * native evaluator applies). The preview pass reports a clip without one
 * instead of rewriting the project from a background task.
 */
export function hasCanonicalMatteMask(clip: Clip, setId: string): boolean {
  const bag = maskBag(clip);
  return (bag?.masks ?? []).some(
    (mask) =>
      matteSetIdOfMask(mask) === setId &&
      (mask as { enabled?: unknown }).enabled === undefined,
  );
}

export interface MatteClipEntry {
  clip: Clip;
  setId: string;
  version: number;
}

/** Clips that name a matte set (typed rotoscope stamp or canonical mask). */
export function collectMatteClips(): MatteClipEntry[] {
  const state = engineStore.getState();
  const out: MatteClipEntry[] = [];
  for (const clip of Object.values(state.clips)) {
    if (!clip) continue;
    const typedId = clip.rotoscopeMatteSetId;
    if (typedId) {
      out.push({
        clip,
        setId: typedId,
        version: clip.rotoscopeMatteVersion ?? 0,
      });
      continue;
    }
    const bag = maskBag(clip);
    for (const mask of bag?.masks ?? []) {
      const ref = browserMatteReference(mask);
      if (!ref) continue;
      out.push({ clip, ...ref });
      break;
    }
  }
  return out;
}

/**
 * The IndexedDB set a clip reference points at, resolved to the EXACT revision
 * the clip names. The stored head may be newer (a correction was published, or
 * an undo moved the clip back) and that is fine: revisions are immutable, so
 * the requested one must exist and never be silently substituted.
 */
export async function loadMatteSetMeta(entry: MatteClipEntry): Promise<MatteSetMeta> {
  const meta = await getSet(entry.setId);
  if (!meta) {
    throw new Error(`matte set '${entry.setId}' is missing from browser storage`);
  }
  if (!(entry.version >= 1)) {
    throw new Error(
      `clip '${entry.clip.id}' references matte set '${entry.setId}' without a revision`,
    );
  }
  if (entry.version > meta.version) {
    throw new Error(
      `matte set '${entry.setId}' has published up to v${meta.version} but the clip references ` +
        `v${entry.version}`,
    );
  }
  if (!(await revisionExists(entry.setId, entry.version))) {
    throw new Error(
      `matte set '${entry.setId}' v${entry.version} was never published — re-apply the rotoscope`,
    );
  }
  return {
    setId: entry.setId,
    version: entry.version,
    fps: meta.fps,
    totalFrames: meta.totalFrames,
    width: meta.analysisWidth,
    height: meta.analysisHeight,
  };
}

/**
 * Ensure every matte clip carries the canonical native mask.
 *
 * The mask is written with NO `enabled` key: the browser treats such entries
 * as inactive (the subject canvas already applies the matte), while the native
 * evaluator processes every entry whose `enabled` is not `false`. That keeps
 * preview and export from applying the mask twice.
 */
async function ensureCanonicalMasks(entries: MatteClipEntry[], metas: Map<string, MatteSetMeta>) {
  const byClip = new Map<string, MatteClipEntry[]>();
  for (const entry of entries) {
    const list = byClip.get(entry.clip.id) ?? [];
    list.push(entry);
    byClip.set(entry.clip.id, list);
  }
  for (const [clipId, clipEntries] of byClip) {
    const clip = clipEntries[0]!.clip;
    const bag = maskBag(clip);
    let next = bag?.masks ?? [];
    let changed = false;
    for (const entry of clipEntries) {
      const meta = metas.get(entry.setId);
      if (!meta) continue;
      // The mask must name the revision THIS clip was authored against, not
      // the set's newer head — an export may legitimately stage an older one.
      const canonical = canonicalMatteMask({ ...meta, version: entry.version });
      const sameSet = next.filter((mask) => matteSetIdOfMask(mask) === entry.setId);
      const alreadyExact =
        sameSet.length === 1 &&
        (sameSet[0] as { id?: unknown }).id === canonical.id &&
        (sameSet[0] as { matteVersion?: unknown }).matteVersion === canonical.matteVersion &&
        (sameSet[0] as { matteWidth?: unknown }).matteWidth === canonical.matteWidth &&
        (sameSet[0] as { matteHeight?: unknown }).matteHeight === canonical.matteHeight;
      if (alreadyExact) continue;
      next = next.filter((mask) => matteSetIdOfMask(mask) !== entry.setId);
      next = [...next, canonical];
      changed = true;
    }
    if (!changed) continue;
    await dispatchEditorCommand(
      updateDetails(clipId, { masks: { masks: next, activeMaskId: bag?.activeMaskId ?? null } }),
    );
  }
}

/**
 * Merge a chunk across revision layers, newest first.
 *
 * A revision stores only the frames it changed, so the first layer that has a
 * frame is that revision's content for it; the base generation supplies the
 * rest. `layers` is ordered from `MatteChunkRecord[]` given by the store.
 */
function readChunkFrames(
  layers: MatteChunkRecord[],
  expectedBytes: number,
): Map<number, Uint8Array> {
  const out = new Map<number, Uint8Array>();
  for (const chunk of layers) {
    for (const frame of chunk.frames) {
      if (out.has(frame.frameIndex)) continue;
      const ok = frame.status === "ready" || frame.status === "edited";
      if (!ok || !frame.alpha || frame.alpha.length !== expectedBytes) continue;
      out.set(frame.frameIndex, frame.alpha);
    }
  }
  return out;
}

/** Discard in-flight transfers of one caller's registry. Best effort. */
async function abortStagingIds(open: Set<string>, ids: string[]): Promise<void> {
  for (const id of ids) {
    open.delete(id);
    try {
      await invokeNative<boolean>("octavius_matte_stage_abort", { stagingId: id });
    } catch {
      // Best effort: the temp directory is swept on the next begin.
    }
  }
}

/**
 * Deliver one planned set: begin(expected timestamps) → append → finish.
 *
 * `open` belongs to the CALLER, so cancelling an export never discards a
 * preview transfer and vice versa — each path drains only its own sessions.
 * Published versions stay immutable and the IndexedDB source is only read.
 */
export async function stageMatteSetPlan(
  plan: MatteSetPlan,
  open: Set<string>,
  isCancelled?: () => boolean,
): Promise<StagedMatteSet> {
  if (plan.requests.length === 0) {
    return { setId: plan.setId, version: plan.version, frameCount: 0 };
  }
  const begin = invokeNative<MatteStageBeginResult>("octavius_matte_stage_begin", {
    setId: plan.setId,
    version: plan.version,
    width: plan.width,
    height: plan.height,
    format: MATTE_STAGE_FORMAT,
    fps: plan.fps,
    totalFrames: plan.totalFrames,
    expectedPtsUs: plan.requests.map((request) => request.ptsUs),
  });
  if (!begin) throw new Error("Native matte staging is unavailable outside the desktop shell");
  const session = await begin;
  open.add(session.staging_id);

  try {
    const groups = new Map<number, typeof plan.requests>();
    for (const request of plan.requests) {
      const chunkIndex = resolveChunkIndex(plan.totalFrames, request.frameIndex);
      const list = groups.get(chunkIndex) ?? [];
      list.push(request);
      groups.set(chunkIndex, list);
    }
    for (const chunkIndex of [...groups.keys()].sort((a, b) => a - b)) {
      if (isCancelled?.()) throw new Error("Matte staging cancelled");
      const layers = await getRevisionChunkLayers(
        plan.setId,
        plan.version,
        plan.totalFrames,
        chunkIndex,
      );
      const frames = readChunkFrames(layers, session.frame_bytes);
      for (const request of groups.get(chunkIndex)!) {
        if (isCancelled?.()) throw new Error("Matte staging cancelled");
        const alpha = frames.get(request.frameIndex);
        if (!alpha) {
          throw new Error(
            `matte set '${plan.setId}' v${plan.version} frame ${request.frameIndex} ` +
              `(requested at ${request.ptsUs}us) is missing or not ready — export would be unmasked`,
          );
        }
        const append = invokeNative<number>("octavius_matte_stage_append", {
          stagingId: session.staging_id,
          ptsUs: request.ptsUs,
          dataBase64: bytesToBase64(alpha),
        });
        if (!append) throw new Error("Native matte staging is unavailable");
        await append;
      }
    }
    const finish = invokeNative<MatteStageFinishedResult>("octavius_matte_stage_finish", {
      stagingId: session.staging_id,
    });
    if (!finish) throw new Error("Native matte staging is unavailable");
    const done = await finish;
    open.delete(session.staging_id);
    return {
      setId: done.set_id,
      version: done.version,
      frameCount: done.frame_count,
      dir: done.dir,
    };
  } catch (error) {
    await abortStagingIds(open, [session.staging_id]);
    throw error;
  }
}

/**
 * Per-set clip timing, read from the live store.
 *
 * The plan needs more than the clip: the source clock comes from trim, display
 * window, `details` speed/reverse and the clip's own `timeRemap` track, exactly
 * as the player and the native evaluator resolve them.
 */
export function groupMatteClipTimings(entries: MatteClipEntry[]): Map<string, MatteClipTiming[]> {
  const state = engineStore.getState();
  const bySet = new Map<string, MatteClipTiming[]>();
  for (const entry of entries) {
    const keyframes = state.keyframesByClip?.[entry.clip.id] as
      | Record<string, MatteClipTiming["speedTrack"]>
      | undefined;
    const timing: MatteClipTiming = {
      clipId: entry.clip.id,
      setId: entry.setId,
      version: entry.version,
      display: entry.clip.display,
      trim: entry.clip.trim,
      details: entry.clip.details ?? {},
      speedTrack: keyframes?.timeRemap ?? null,
    };
    const list = bySet.get(entry.setId) ?? [];
    list.push(timing);
    bySet.set(entry.setId, list);
  }
  return bySet;
}

export function createMatteStager(options: { isCancelled?: () => boolean } = {}): MatteStager {
  const open = new Set<string>();

  async function abort(): Promise<void> {
    const ids = [...open];
    open.clear();
    await abortStagingIds(open, ids);
  }

  return {
    abort,
    async stage(window) {
      if (!isNativeShell()) return [];
      const entries = collectMatteClips();
      if (entries.length === 0) return [];

      const metas = new Map<string, MatteSetMeta>();
      for (const entry of entries) {
        if (metas.has(entry.setId)) continue;
        metas.set(entry.setId, await loadMatteSetMeta(entry));
      }
      await ensureCanonicalMasks(entries, metas);

      const bySet = groupMatteClipTimings(entries);

      const staged: StagedMatteSet[] = [];
      try {
        for (const [setId, clips] of bySet) {
          if (options.isCancelled?.()) throw new Error("Matte staging cancelled");
          const meta = metas.get(setId)!;
          staged.push(await stageMatteSetPlan(planMatteSet(clips, meta, window), open, options.isCancelled));
        }
      } catch (error) {
        await abort();
        throw error;
      }
      return staged;
    },
  };
}
