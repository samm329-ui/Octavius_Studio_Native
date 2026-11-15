/**
 * bridge/audio-range-effect-reconciler.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * Undo/redo coherence for range effects.
 *
 * Range-effect edits flow: reducer (UPDATE_CLIP) → engine store → this watcher
 * → native session lane-b re-render. The watcher compares the serialized
 * rangeEffects of every audio clip after each notification; when anything
 * moved (including undo/redo hydration), the touched clip is re-pushed so the
 * session re-renders exactly that clip. One native call per changed clip per
 * store notification — no polling, no full-session rebuild.
 */

import { engineStore } from "../engine/engine-core";
import { getClipRangeEffects } from "../engine/range-effects";
import { syncAudioClipRangeEffects } from "./audio-param-sync";

const lastPushed = new Map<string, string>();
let installed = false;

export function installRangeEffectReconciler(): void {
  if (installed) return;
  installed = true;
  engineStore.subscribe(() => {
    const state = engineStore.getState() as {
      clips?: Record<string, { id: string; type: string; details?: Record<string, unknown> }>;
    } | null;
    if (!state?.clips) return;
    for (const clip of Object.values(state.clips)) {
      if (clip.type !== "audio" && !(clip.details as Record<string, unknown> | undefined)?.hasAudio) {
        continue;
      }
      const attachments = getClipRangeEffects(clip as never);
      const json = JSON.stringify(attachments);
      if (lastPushed.get(clip.id) === json) continue;
      lastPushed.set(clip.id, json);
      syncAudioClipRangeEffects(
        clip.id,
        attachments as unknown as Record<string, unknown>[],
      );
    }
  });
}
