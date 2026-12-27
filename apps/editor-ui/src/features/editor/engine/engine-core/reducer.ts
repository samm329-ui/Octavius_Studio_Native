import type {
  Project, Track, Clip, Sequence, Transition, Transform, AppliedEffect, Mask, ClipMasks,
  TimelineMarker, UIState, UploadedFile, MediaAsset, FontData, GlobalGradingState,
  CustomMaskSegment, KeyframeTrack, ProjectFolder, TransitionPlacement
} from "./types";
import type { EditorCommand } from "./commands";
import {
  clampPlayheadToContent, getTrackGroup, validateClipMoveToTrack,
  getLinkedClipIds, createEmptySequence
} from "./factories";
import { nanoid, newEffectId, isVisualTransitionTarget, transitionIntervalMs } from "./types";
import { lockedContentTarget } from "./locked-content";
import { splitKeyframeTracks } from "./split-keyframes";
import {
  isAudioEffectKind,
  isAudioEffectChainable,
  getAudioEffectDef,
} from "../../data/audio-effects";
import { getEffectDef as getVideoEffectDef } from "../../data/video-effects";
import {
  computeAvailableOutgoingHandle, computeAvailableIncomingHandle,
  clampTransitionDuration, MIN_TRANSITION_DURATION_MS
} from "../transition-overlap";
import type { PreviewGuideState } from "../../scene/guides/types";
import { computeTrimEdge, clipSourceRate, clipIsReversed } from "../trim-logic";
import { sourceTimeForDisplay } from "../keyframe-engine/source-time";
import { planRippleDelete, applyRippleDeletePlan } from "../ripple-delete";
import {
  MAX_CANVAS_PIXELS, MAX_CANVAS_SIDE, MAX_FPS, canonicalRational, rationalFromFpsInput,
  validateSequenceSettings,
} from "../../settings/sequence-settings-model";
import { normalizeSequenceSettingsOnLoad } from "../../settings/load-sequence-repair";
import { planOverwriteCommands } from "../../timeline/timeline-overwrite";

// ─── Reducer ──────────────────────────────────────────────────────────────────
// Every case in EditorCommand must appear here. TypeScript's never check
// at the bottom enforces exhaustiveness.

/** Structural equality for JSON-shaped effect params (F5 no-op detection). */
function splitFadeSupported(clip: Clip, timeMs: number): boolean {
  const fade = (camel: string, snake: string) => {
    const n = clip.details?.[camel] ?? clip.details?.[snake];
    return typeof n === "number" && Number.isFinite(n) ? Math.max(0, n) : 0;
  };
  const local = timeMs - clip.display.from;
  return local >= fade("fadeInMs", "fade_in_ms") &&
    local <= clip.display.to - clip.display.from - fade("fadeOutMs", "fade_out_ms");
}

function clearSplitFade(clip: Clip, names: string[]): Clip {
  const details = { ...clip.details };
  for (const name of names) if (name in details) details[name] = 0;
  return { ...clip, details };
}

function deepEqualValue(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    return a.every((v, i) => deepEqualValue(v, b[i]));
  }
  const ar = a as Record<string, unknown>;
  const br = b as Record<string, unknown>;
  const keys = Object.keys(ar);
  if (keys.length !== Object.keys(br).length) return false;
  return keys.every((k) => k in br && deepEqualValue(ar[k], br[k]));
}

/**
 * Phase 4 D5: grow-only maintenance of the persisted root duration.
 * `stored >= contentEnd` invariant — candidates outside the root
 * sequence's tracks never grow it; deletion paths never call this.
 */
function growRootDuration(
  next: Project,
  candidates: ReadonlyArray<{ trackId: string; end: number }>,
): Project {
  const seq = next.sequences[next.rootSequenceId];
  if (!seq) return next;
  const rootTracks = new Set(seq.trackIds ?? []);
  let target = seq.duration;
  for (const c of candidates) {
    if (!rootTracks.has(c.trackId) || !Number.isFinite(c.end)) continue;
    target = Math.max(target, Math.ceil(c.end));
  }
  if (!(target > seq.duration)) return next;
  return {
    ...next,
    sequences: {
      ...next.sequences,
      [next.rootSequenceId]: { ...seq, duration: target },
    },
  };
}

/** Phase 4 D5 load normalization (explicit): raise stored root duration to
 * at least the ceiled content end. Never shrinks; empty timelines keep
 * their stored value (10000 floor applies in effective-duration reads). */
function normalizeLoadedDuration(project: Project): Project {
  const seq = project.sequences[project.rootSequenceId];
  if (!seq) return project;
  const rootTracks = new Set(seq.trackIds ?? []);
  let max = 0;
  for (const c of Object.values(project.clips ?? {})) {
    if (!rootTracks.has(c?.trackId)) continue;
    const to = c?.display?.to;
    if (typeof to === "number" && to > max) max = to;
  }
  const contentEnd = max > 0 ? Math.ceil(max) : 0;
  const stored = typeof seq.duration === "number" && Number.isFinite(seq.duration) ? seq.duration : 0;
  if (!(contentEnd > stored)) return project;
  return {
    ...project,
    sequences: {
      ...project.sequences,
      [project.rootSequenceId]: { ...seq, duration: contentEnd },
    },
  };
}

/**
 * Keyframe policy for clones (spec §13): duplicate ALL tracks under the new
 * clip id. Times are clip-local and the clone has an identical display span,
 * so timestamps are preserved verbatim; keyframe ids are regenerated.
 */
function cloneClipKeyframes(
  keyframesByClip: Project["keyframesByClip"],
  sourceClipId: string,
  cloneClipId: string,
): Project["keyframesByClip"] {
  const source = keyframesByClip[sourceClipId];
  if (!source || Object.keys(source).length === 0) return keyframesByClip;
  const copied: Project["keyframesByClip"][string] = {};
  for (const [prop, kt] of Object.entries(source)) {
    if (!kt) continue;
    copied[prop] = {
      ...kt,
      keyframes: kt.keyframes.map((k) => ({ ...k, id: nanoid() })),
    };
  }
  return { ...keyframesByClip, [cloneClipId]: copied };
}

// ─── F6 parity helpers: transition retargeting + keyframe-bag transfer ────────
//
// The native reducer treats a transition endpoint as having one of two roles
// relative to a clip: its ENTRANCE (the clip is starting) or its EXIT (the clip
// is ending). Whole-project commands move those roles onto whichever clip
// inherits the boundary. These helpers mirror `plan_transition_actions` and
// `cascade_transitions_delete` in `octavius-core/src/reducer/`.

type TransitionRole = "entrance" | "exit";

/**
 * Role of `clipId` in `tr`, or null if the transition does not touch it.
 *
 * `IN` and `OUT` both carry `incomingClipId === null` (see ADD_TRANSITION), so
 * placement — not a null check — distinguishes an entrance from an exit.
 */
function transitionRoleFor(tr: Transition, clipId: string): TransitionRole | null {
  if (tr.outgoingClipId === clipId) return tr.placement === "IN" ? "entrance" : "exit";
  if (tr.incomingClipId === clipId) return "entrance";
  return null;
}

/** Point whichever endpoint currently references `clipId` at `newClipId`. */
function retargetTransition(tr: Transition, clipId: string, newClipId: string): Transition {
  if (tr.outgoingClipId === clipId) return { ...tr, outgoingClipId: newClipId };
  if (tr.incomingClipId === clipId) return { ...tr, incomingClipId: newClipId };
  return tr;
}

/**
 * SPLIT: the left piece inherits the clip's entrance, the right piece its exit.
 * A `BETWEEN` junction whose cut was the clip's end moves to the right piece,
 * because the cut now sits at the right piece's end.
 */
function remapTransitionsOnSplit(
  transitions: Project["transitions"],
  splitClipId: string,
  leftId: string,
  rightId: string,
): Project["transitions"] {
  let changed = false;
  const next: Project["transitions"] = { ...transitions };
  for (const [tid, tr] of Object.entries(transitions)) {
    const role = transitionRoleFor(tr, splitClipId);
    if (!role) continue;
    const target = role === "entrance" ? leftId : rightId;
    const updated = retargetTransition(tr, splitClipId, target);
    if (updated !== tr) {
      next[tid] = updated;
      changed = true;
    }
  }
  return changed ? next : transitions;
}

/**
 * MERGE: the compound clip inherits the first clip's entrance and the second
 * clip's exit. The internal cut (first's exit, second's entrance) disappears
 * inside the compound, so those transitions are dropped — mirroring
 * `EndpointMap::Lost`.
 */
function remapTransitionsOnMerge(
  transitions: Project["transitions"],
  firstId: string,
  secondId: string,
  mergedId: string,
): Project["transitions"] {
  const next: Project["transitions"] = {};
  for (const [tid, tr] of Object.entries(transitions)) {
    const firstRole = transitionRoleFor(tr, firstId);
    const secondRole = transitionRoleFor(tr, secondId);

    if (firstRole === "exit" || secondRole === "entrance") continue; // lost
    if (firstRole === "entrance") {
      next[tid] = retargetTransition(tr, firstId, mergedId);
    } else if (secondRole === "exit") {
      next[tid] = retargetTransition(tr, secondId, mergedId);
    } else {
      next[tid] = tr;
    }
  }
  return next;
}

/** UNMERGE: the compound's entrance goes to the first child, its exit to the last. */
function remapTransitionsOnUnmerge(
  transitions: Project["transitions"],
  mergedId: string,
  firstChildId: string,
  lastChildId: string,
): Project["transitions"] {
  let changed = false;
  const next: Project["transitions"] = { ...transitions };
  for (const [tid, tr] of Object.entries(transitions)) {
    const role = transitionRoleFor(tr, mergedId);
    if (!role) continue;
    const target = role === "entrance" ? firstChildId : lastChildId;
    const updated = retargetTransition(tr, mergedId, target);
    if (updated !== tr) {
      next[tid] = updated;
      changed = true;
    }
  }
  return changed ? next : transitions;
}

/**
 * MERGE: fold both clips' keyframe bags into the compound clip. The second
 * bag's times shift by the gap between the two clips' starts, then the two
 * keyframe lists are concatenated per property and re-sorted. Mirrors
 * `merge_keyframe_values`.
 */
function mergeClipKeyframes(
  bags: Project["keyframesByClip"],
  firstId: string,
  secondId: string,
  mergedId: string,
  shiftMs: number,
): Project["keyframesByClip"] {
  const a = bags[firstId] ?? {};
  const b = bags[secondId] ?? {};
  const next = { ...bags };
  delete next[firstId];
  delete next[secondId];

  const aProps = Object.keys(a);
  const bOnly = Object.keys(b).filter((p) => !aProps.includes(p));
  if (aProps.length === 0 && bOnly.length === 0) return next;

  const merged: Record<string, KeyframeTrack> = {};
  for (const prop of [...aProps, ...bOnly]) {
    const at = a[prop];
    const bt = b[prop];
    if (at && bt) {
      const shifted = bt.keyframes.map((k) => ({ ...k, time: k.time + shiftMs }));
      merged[prop] = {
        ...at,
        keyframes: [...at.keyframes, ...shifted].sort((x, y) => x.time - y.time),
      };
    } else if (at) {
      merged[prop] = at;
    } else if (bt) {
      merged[prop] = { ...bt, keyframes: bt.keyframes.map((k) => ({ ...k, time: k.time + shiftMs })) };
    }
  }
  if (Object.keys(merged).length > 0) next[mergedId] = merged;
  return next;
}

/**
 * UNMERGE: hand the compound clip's keyframe bag back to the children. The
 * merged bag's time base is the first child's origin; assignment is
 * left-biased so a keyframe exactly on a boundary lands in the earlier child.
 * Mirrors `partition_keyframe_values_multi`.
 */
function partitionClipKeyframes(
  source: Record<string, KeyframeTrack> | undefined,
  children: Clip[],
): Array<[string, Record<string, KeyframeTrack>]> {
  if (!source || children.length === 0) return [];

  const offsets: number[] = [];
  let acc = 0;
  for (const c of children) {
    offsets.push(acc);
    acc += c.display.to - c.display.from;
  }

  const bags: Array<Record<string, KeyframeTrack>> = children.map(() => ({}));
  for (const [prop, kt] of Object.entries(source)) {
    if (!kt) continue;
    const perChild: Array<typeof kt.keyframes> = children.map(() => []);
    for (const k of kt.keyframes) {
      const u = k.time;
      let target = children.length - 1;
      for (let i = 0; i < children.length; i++) {
        const end = offsets[i] + (children[i].display.to - children[i].display.from);
        if (u <= end || i + 1 === children.length) {
          target = i;
          break;
        }
      }
      perChild[target].push({ ...k, time: u - offsets[target] });
    }
    perChild.forEach((list, i) => {
      if (list.length === 0) return;
      bags[i][prop] = { ...kt, keyframes: list };
    });
  }

  const out: Array<[string, Record<string, KeyframeTrack>]> = [];
  children.forEach((c, i) => {
    if (Object.keys(bags[i]).length > 0) out.push([c.id, bags[i]]);
  });
  return out;
}

// ── Effect-kind migration: audio saturation rename ──────────────────────────
// The audio "Distortion / Saturation" effect kind was renamed from the
// colliding "saturation" to "audio-saturation" (the plain kind belongs to the
// VIDEO Saturation effect; the collision made the audio pipeline compile a
// waveshaper for video clips that only wanted the color effect). Old projects
// carrying the audio effect — recognizable by its audio-shaped params — are
// migrated on load. Video saturation ({saturation: number}) is left alone.
const AUDIO_SATURATION_PARAM_KEYS = ["mode", "drive", "toneHz", "mixPct", "outputGainDb", "bias"] as const;

function isLegacyAudioSaturation(
  e: { kind: string; params?: Record<string, unknown> | null }
): boolean {
  return (
    e.kind === "saturation" &&
    !!e.params &&
    AUDIO_SATURATION_PARAM_KEYS.some((k) => k in e.params!)
  );
}

export function migrateAudioSaturationKinds(project: Project): Project {
  let changed = false;
  const clips: Project["clips"] = {};
  for (const [id, clip] of Object.entries(project.clips)) {
    const effects = clip.appliedEffects;
    if (effects?.some(isLegacyAudioSaturation)) {
      changed = true;
      clips[id] = {
        ...clip,
        appliedEffects: effects.map((e) =>
          isLegacyAudioSaturation(e) ? { ...e, kind: "audio-saturation" } : e
        ),
      };
    } else {
      clips[id] = clip;
    }
  }
  return changed ? { ...project, clips } : project;
}

// ── Effect-kind quarantine (data-integrity / export safety) ────────────────
// Any applied-effect kind that can never legally run in the chain gets
// DISABLED (never deleted) on project load, so existing projects stay
// recoverable and export refuses to render a silently broken chain:
//   - audio kinds that are not chain-insertable (analysis tools, the
//     time-stretch clip transform, non-production stubs), or
//   - kinds unknown to BOTH the audio and the video registry.
// Quarantined instances keep their params and id — presets/undo/UI can
// inspect them — but `enabled: false` makes the rack skip them and surfaces
// them visibly in the UI as bypassed.
// Resolve native quick-adjustment aliases for catalog lookup only.
// Preserve authored kinds, instance IDs and keyframe paths.
function getSupportedVideoEffectDef(kind: string) {
  const catalogKind = kind === "saturate" ? "saturation" : kind === "blur" ? "gaussian-blur" : kind;
  return getVideoEffectDef(catalogKind);
}

function isQuarantineKind(kind: string): boolean {
  if (isAudioEffectKind(kind)) return !isAudioEffectChainable(kind);
  return !getSupportedVideoEffectDef(kind);
}

export function quarantineUnsupportedEffectKinds(project: Project): Project {
  let changed = false;
  const clips: Project["clips"] = {};
  for (const [id, clip] of Object.entries(project.clips)) {
    const effects = clip.appliedEffects;
    if (!effects?.some((e) => isQuarantineKind(e.kind))) {
      clips[id] = clip;
      continue;
    }
    changed = true;
    clips[id] = {
      ...clip,
      appliedEffects: effects.map((e) => {
        if (e.enabled === false || !isQuarantineKind(e.kind)) return e;
        return {
          ...e,
          enabled: false,
          params: { ...(e.params ?? {}), __quarantine: "unsupported-kind" },
        };
      }),
    };
  }
  return changed ? { ...project, clips } : project;
}

/**
 * Is the track a clip lives on locked?
 *
 * A locked track is the editor's promise that its contents do not move.
 * The lock used to be honoured by exactly ONE code path (the ripple-delete
 * scope), so a drag, a trim, a paste or a drop could rewrite a locked track
 * anyway. The guard lives in the REDUCER, not in the interaction layer,
 * because the interaction layer is not the only writer: the AI tools, the
 * clipboard and the native mirror all dispatch the same commands.
 */
function trackIsLocked(state: Project, trackId: string | undefined): boolean {
	if (!trackId) return false;
	return state.tracks[trackId]?.locked === true;
}

/** Refuse a clip mutation whose clip sits on a locked track. */
function clipIsLocked(state: Project, clipId: string | null | undefined): boolean {
	if (!clipId) return false;
	const clip = state.clips[clipId];
	if (!clip) return false;
	return trackIsLocked(state, clip.trackId);
}

export function reducer(state: Project, command: EditorCommand): Project {
  // TL-D4/B9: a locked track is a promise its contents do not move. Reject
  // the whole command before any mutation; the Rust reducer enforces the same
  // mapping at the authoritative boundary.
  if (lockedContentTarget(state, command)) return state;
  switch (command.type) {

    // ── Bulk load ──────────────────────────────────────────────────────────
    case "LOAD_PROJECT": {
      const migrated = quarantineUnsupportedEffectKinds(migrateAudioSaturationKinds(command.payload.project));
      // Batch 4 (D6+D10): one load policy for canvas/fps/timebase/PAR —
      // repair with ledger (the caller surfaces the notice) or reject the
      // whole load fail-closed, preserving the live project untouched.
      const normalized = normalizeSequenceSettingsOnLoad(migrated);
      if ("error" in normalized) return state;
      const project = normalizeLoadedDuration(normalized.project);
      const rawPlayhead = project.ui?.playheadTime ?? 0;
      const clamped = clampPlayheadToContent(project, rawPlayhead);
      if (clamped === rawPlayhead) return project;
      return {
        ...project,
        ui: { ...project.ui, playheadTime: clamped },
      };
    }

    // ── Track commands ───────────────────────────────────────────────────────
    case "ADD_TRACK": {
      const { track } = command.payload;
      const seq = state.sequences[state.rootSequenceId];
      if (!seq) return state;
      return {
        ...state,
        tracks: { ...state.tracks, [track.id]: track },
        sequences: {
          ...state.sequences,
          [state.rootSequenceId]: { ...seq, trackIds: [...seq.trackIds, track.id] },
        },
      };
    }

    case "REMOVE_TRACK": {
      const { trackId } = command.payload;
      const track = state.tracks[trackId];
      if (!track) return state;
      const newTracks = { ...state.tracks };
      delete newTracks[trackId];
      // TRK-PAIR: clear the surviving partner's back-reference so no stale
      // pairedTrackId dangles at a deleted track.
      for (const [tid, t] of Object.entries(newTracks)) {
        if (t.pairedTrackId === trackId) newTracks[tid] = { ...t, pairedTrackId: undefined };
      }
      const newClips = { ...state.clips };
      const doomed = new Set(track.clipIds);
      for (const cid of track.clipIds) delete newClips[cid];
      // F6 parity: the native reducer cascades keyframes and transitions for the
      // deleted clips (reduce.rs:42-43). Without this the project keeps
      // keyframe tracks and transitions that address clips which no longer
      // exist — and a later merge/unmerge partitions a bag for a dead id.
      const newKeyframesByClip = { ...state.keyframesByClip };
      for (const cid of doomed) delete newKeyframesByClip[cid];
      const newTransitions = { ...state.transitions };
      for (const [tid, tr] of Object.entries(state.transitions)) {
        const endpointDead =
          doomed.has(tr.outgoingClipId) ||
          (!!tr.incomingClipId && doomed.has(tr.incomingClipId));
        if (endpointDead) delete newTransitions[tid];
      }
      const seq = state.sequences[state.rootSequenceId];
      return {
        ...state,
        tracks: newTracks,
        clips: newClips,
        keyframesByClip: newKeyframesByClip,
        transitions: newTransitions,
        sequences: {
          ...state.sequences,
          [state.rootSequenceId]: { ...seq, trackIds: seq.trackIds.filter((id) => id !== trackId) },
        },
      };
    }

    case "UPDATE_TRACK": {
      const { trackId, ...patch } = command.payload;
      const track = state.tracks[trackId];
      if (!track) return state;
      return { ...state, tracks: { ...state.tracks, [trackId]: { ...track, ...patch } } };
    }

    case "SET_TRACK_EFFECTS": {
      const { trackId, effects } = command.payload;
      const track = state.tracks[trackId];
      if (!track) return state;
      return { ...state, tracks: { ...state.tracks, [trackId]: { ...track, appliedEffects: effects } } };
    }

    case "INSERT_TRACK_ABOVE": {
      const { sourceTrackId } = command.payload;
      const sourceTrack = state.tracks[sourceTrackId];
      if (!sourceTrack) return state;

      const seq = state.sequences[state.rootSequenceId];
      if (!seq) return state;

      const sourceIndex = seq.trackIds.indexOf(sourceTrack.id);
      const newOrder = sourceTrack.order - 1;

      const newTrack: Track = {
        id: nanoid(),
        type: sourceTrack.type,
        group: sourceTrack.group,
        name: sourceTrack.type === "video" || sourceTrack.type === "overlay"
          ? `V${newOrder}`
          : sourceTrack.type === "text"
          ? `T${newOrder}`
          : sourceTrack.type === "caption"
          ? `S${newOrder}`
          : `A${newOrder}`,
        order: newOrder,
        locked: false,
        muted: false,
        hidden: false,
        clipIds: [],
      };
      
      return {
        ...state,
        tracks: {
          ...state.tracks,
          [newTrack.id]: newTrack,
        },
        sequences: {
          ...state.sequences,
          [state.rootSequenceId]: {
            ...seq,
            trackIds: [
              ...seq.trackIds.slice(0, sourceIndex),
              newTrack.id,
              ...seq.trackIds.slice(sourceIndex),
            ],
          },
        },
      };
    }

    case "INSERT_TRACK_BELOW": {
      const { sourceTrackId } = command.payload;
      const sourceTrack = state.tracks[sourceTrackId];
      if (!sourceTrack) return state;

      const seq = state.sequences[state.rootSequenceId];
      if (!seq) return state;

      const sourceIndex = seq.trackIds.indexOf(sourceTrack.id);
      const insertIndex = sourceIndex + 1;
      const newOrder = sourceTrack.order + 1;

      const newTrack: Track = {
        id: nanoid(),
        type: sourceTrack.type,
        group: sourceTrack.group,
        name: sourceTrack.type === "video" || sourceTrack.type === "overlay"
          ? `V${newOrder}`
          : sourceTrack.type === "text"
          ? `T${newOrder}`
          : sourceTrack.type === "caption"
          ? `S${newOrder}`
          : `A${newOrder}`,
        order: newOrder,
        locked: false,
        muted: false,
        hidden: false,
        clipIds: [],
      };
      
      return {
        ...state,
        tracks: {
          ...state.tracks,
          [newTrack.id]: newTrack,
        },
        sequences: {
          ...state.sequences,
          [state.rootSequenceId]: {
            ...seq,
            trackIds: [
              ...seq.trackIds.slice(0, insertIndex),
              newTrack.id,
              ...seq.trackIds.slice(insertIndex),
            ],
          },
        },
      };
    }

    case "CLONE_CLIP_TO_NEW_LANE": {
      const { clipId, position } = command.payload;
      const clip = state.clips[clipId];
      if (!clip) return state;
      
      const sourceTrack = state.tracks[clip.trackId];
      if (!sourceTrack) return state;
      
      const seq = state.sequences[state.rootSequenceId];
      if (!seq) return state;
      
      // Find the highest track number of the same type
      const prefix = sourceTrack.type === "video" || sourceTrack.type === "overlay" ? "V"
        : sourceTrack.type === "text" ? "T"
        : sourceTrack.type === "caption" ? "S" : "A";
      let maxNum = 0;
      for (const t of Object.values(state.tracks)) {
        if (t && t.name && t.name.startsWith(prefix)) {
          const n = parseInt(t.name.slice(prefix.length), 10);
          if (!isNaN(n) && n > maxNum) maxNum = n;
        }
      }
      
      const sourceIndex = seq.trackIds.indexOf(sourceTrack.id);
      const insertIndex = position === "above" ? sourceIndex : sourceIndex + 1;
      
      const newTrack: Track = {
        id: nanoid(),
        type: sourceTrack.type,
        group: sourceTrack.group,
        name: `${prefix}${maxNum + 1}`,
        order: position === "above" ? sourceTrack.order - 1 : sourceTrack.order + 1,
        locked: false,
        muted: false,
        hidden: false,
        clipIds: [],
      };
      
      const clonedClip: Clip = {
        ...clip,
        id: nanoid(),
        name: `${clip.name} (copy)`,
        trackId: newTrack.id,
        display: { 
          from: clip.display.from, 
          to: clip.display.to 
        },
      };
      
      newTrack.clipIds.push(clonedClip.id);

      return growRootDuration(
        {
          ...state,
          clips: {
            ...state.clips,
            [clonedClip.id]: clonedClip,
          },
          tracks: {
            ...state.tracks,
            [newTrack.id]: newTrack,
          },
          sequences: {
            ...state.sequences,
            [state.rootSequenceId]: {
              ...seq,
              trackIds: [
                ...seq.trackIds.slice(0, insertIndex),
                newTrack.id,
                ...seq.trackIds.slice(insertIndex),
              ],
            },
          },
          keyframesByClip: cloneClipKeyframes(state.keyframesByClip, clip.id, clonedClip.id),
          ui: { ...state.ui, selection: [clonedClip.id] },
        },
        [{ trackId: newTrack.id, end: clonedClip.display.to }],
      );
    }

    // ── Clip CRUD ────────────────────────────────────────────────────────────
    case "ADD_CLIP": {
      const { clip, trackId } = command.payload;
      const tid = trackId ?? clip.trackId;
      const track = state.tracks[tid];
      if (!tid || !track) return state;
      // A paste or a drop may not add to a locked track.
      if (trackIsLocked(state, tid)) return state;
      const newClip: Clip = {
        ...clip,
        appliedEffects: clip.appliedEffects ?? [],
        trackId: tid,
      };
      return growRootDuration(
        {
          ...state,
          clips: { ...state.clips, [newClip.id]: newClip },
          tracks: { ...state.tracks, [tid]: { ...track, clipIds: [...track.clipIds, newClip.id] } },
        },
        [{ trackId: tid, end: newClip.display.to }],
      );
    }

    case "DELETE_CLIP": {
      // Linked editing: deleting a linked clip also deletes its companions
      // (unless the group was unlinked, in which case each clip stands alone).
      const requested = new Set(command.payload.clipIds);
      if (requested.size === 0) return state;
      for (const id of requested) {
        if (!state.clips[id]) return state;
      }
      const idSet = new Set<string>();
      for (const id of requested) {
        for (const linkedId of getLinkedClipIds(state, id)) idSet.add(linkedId);
      }
      // A delete is atomic: if ANY clip it would remove (including a linked
      // companion) sits on a locked track, the whole delete is refused. A
      // partial delete would leave the link group half-alive.
      for (const id of idSet) {
        if (clipIsLocked(state, id)) return state;
      }
      const newClips = { ...state.clips };
      const affectedTracks = new Set<string>();
      for (const id of idSet) {
        const c = state.clips[id];
        if (c) affectedTracks.add(c.trackId);
        delete newClips[id];
      }
      const newTracks = { ...state.tracks };
      for (const tid of affectedTracks) {
        const t = state.tracks[tid];
        if (t) newTracks[tid] = { ...t, clipIds: t.clipIds.filter((id) => !idSet.has(id)) };
      }

      // Clean up orphaned transitions
      const newTransitions = { ...state.transitions };
      for (const [tId, t] of Object.entries(newTransitions)) {
        if (idSet.has(t.outgoingClipId) || (t.incomingClipId && idSet.has(t.incomingClipId))) {
          delete newTransitions[tId];
        }
      }

      // Clean up orphaned keyframe tracks. Undo restores them atomically —
      // UNDO reverts to the previous immutable state object.
      let newKeyframesByClip = state.keyframesByClip;
      for (const id of idSet) {
        if (newKeyframesByClip[id]) {
          const { [id]: _, ...rest } = newKeyframesByClip;
          newKeyframesByClip = rest;
        }
      }

      return {
        ...state,
        clips: newClips,
        tracks: newTracks,
        transitions: newTransitions,
        keyframesByClip: newKeyframesByClip,
        ui: { ...state.ui, selection: state.ui.selection.filter((id) => !idSet.has(id)) },
      };
    }

    case "CLEAR_ALL": {
      // The root sequence is project STRUCTURE, not content. Emptying
      // `sequences` left `rootSequenceId` dangling: ADD_TRACK then bailed,
      // SET_CANVAS/SET_FPS silently did nothing (a New Project could not be
      // configured), and the invalid project was autosaved over the last
      // good session. Keep the root sequence (its canvas/fps/name survive)
      // and only drop its tracks.
      const rootSequence = state.sequences[state.rootSequenceId];
      const keptSequence = rootSequence
        ? { ...rootSequence, trackIds: [] }
        : createEmptySequence(state.rootSequenceId);
      return {
        ...state,
        clips: {},
        tracks: {},
        sequences: { [state.rootSequenceId]: keptSequence },
        transitions: {},
        markers: {},
        // F6 parity: the native reducer clears every dependent collection too
        // (reduce.rs:172-188 — "every clip dies"). `timelineMarkers` is the
        // live marker array; `markers` is the legacy map.
        keyframesByClip: {},
        timelineMarkers: [],
        ui: {
          ...state.ui,
          selection: [],
          playheadTime: 0,
          isPlaying: false,
        },
      };
    }

    // ── Split clip — creates two clips from one ──────────────────────────────
    case "SPLIT_CLIP": {
      const { clipId, splitTimeMs, temporaryIds } = command.payload;
      const clip = state.clips[clipId];
      if (!clip) return state;
      if (clipIsLocked(state, clipId)) return state;

      const splitPoint = splitTimeMs;
      if (splitPoint <= clip.display.from || splitPoint >= clip.display.to) {
        return state;
      }

      // Linked editing: split the whole link group (e.g. a video clip with
      // its extracted audio companion) at the same point. Left halves are
      // re-linked together and right halves are re-linked together.
      const groupIds = getLinkedClipIds(state, clipId);
      const groupClips = groupIds
        .map((id) => state.clips[id])
        .filter((c): c is Clip => !!c && splitPoint > c.display.from && splitPoint < c.display.to);

      if (groupClips.length === 0 || groupClips.some(c => !splitFadeSupported(c, splitPoint))) return state;

      const splitTracks = new Map<string, NonNullable<ReturnType<typeof splitKeyframeTracks>>>();
      for (const c of groupClips) {
        const plan = splitKeyframeTracks(state.keyframesByClip[c.id], splitPoint - c.display.from, c.display.to - c.display.from);
        if (!plan) return state;
        splitTracks.set(c.id, plan);
      }
      const isMultiGroup = groupClips.length > 1;
      const leftGroupId = isMultiGroup ? nanoid() : undefined;
      const rightGroupId = isMultiGroup ? nanoid() : undefined;

      const newClips: Record<string, Clip> = { ...state.clips };
      const newTracks: Record<string, Track> = { ...state.tracks };
      const selection: string[] = [];

      // Keyframe policy for splits (spec §13): tracks are CLIP-LOCAL.
      // Left half keeps keyframes at t <= splitPoint; right half receives
      // keyframes at t > splitPoint shifted by -splitPoint. Empty halves get
      // no track. The original clip's tracks are removed.
      let newKeyframesByClip = state.keyframesByClip;

      // Every split clip's (source, left, right) so transitions can be remapped
      // once the pieces exist. Mirrors the native plan-then-mutate ordering.
      const splitPairs: Array<[string, string, string]> = [];

      for (const c of groupClips) {
        delete newClips[c.id];

        // F-01: split boundary is a SOURCE time - one shared mapping
        // (source-time.ts, the Rust `source_time_for_display` contract).
        // The split partition invariant ([from,boundary]+[boundary,to]) is
        // tested separately from reverse-seek semantics.
        const sourceDelta = splitTracks.get(c.id)?.sourceDelta;
        const rawBoundary = sourceDelta === undefined ? sourceTimeForDisplay({
          displayMs: splitPoint,
          clipStartMs: c.display.from,
          trimFrom: c.trim.from,
          trimTo: c.trim.to,
          speed: clipSourceRate(c),
          reverse: clipIsReversed(c),
        }) : Math.max(c.trim.from, Math.min(c.trim.to,
          clipIsReversed(c) ? c.trim.to - sourceDelta : c.trim.from + sourceDelta));
        const boundary = Math.max(c.trim.from, Math.min(c.trim.to, rawBoundary));
        const firstTrim = clipIsReversed(c)
          ? { from: boundary, to: c.trim.to }
          : { from: c.trim.from, to: boundary };
        const secondTrim = clipIsReversed(c)
          ? { from: c.trim.from, to: boundary }
          : { from: boundary, to: c.trim.to };

        const useTemp = c.id === clipId && temporaryIds && temporaryIds.left && temporaryIds.right && temporaryIds.left !== temporaryIds.right && !state.clips[temporaryIds.left] && !state.clips[temporaryIds.right];
        const firstClip: Clip = {
          ...c,
          id: useTemp ? temporaryIds.left : nanoid(),
          display: { from: c.display.from, to: splitPoint },
          trim: firstTrim,
          name: `${c.name} (1)`,
          linkGroupId: isMultiGroup ? leftGroupId : c.linkGroupId,
        };

        const secondClip: Clip = {
          ...c,
          id: useTemp ? temporaryIds.right : nanoid(),
          display: { from: splitPoint, to: c.display.to },
          trim: secondTrim,
          name: `${c.name} (2)`,
          linkGroupId: isMultiGroup ? rightGroupId : c.linkGroupId,
        };

        const plan = splitTracks.get(c.id);
        const ids = (bag: Record<string, KeyframeTrack>) =>
          Object.values(bag).flatMap(track => track.keyframes.map(key => key.id));
        newClips[firstClip.id] = {
          ...clearSplitFade(firstClip, ["fadeOutMs", "fade_out_ms"]),
          ...(state.keyframesByClip[c.id] && plan ? { keyframeIds: ids(plan.left) } : {}),
        };
        newClips[secondClip.id] = {
          ...clearSplitFade(secondClip, ["fadeInMs", "fade_in_ms"]),
          ...(state.keyframesByClip[c.id] && plan ? { keyframeIds: ids(plan.right) } : {}),
        };
        splitPairs.push([c.id, firstClip.id, secondClip.id]);

        if (state.keyframesByClip[c.id] && plan) {
          newKeyframesByClip = { ...newKeyframesByClip };
          delete newKeyframesByClip[c.id];
          if (Object.keys(plan.left).length) newKeyframesByClip[firstClip.id] = plan.left;
          if (Object.keys(plan.right).length) newKeyframesByClip[secondClip.id] = plan.right;
        }

        const track = newTracks[c.trackId];
        if (track) {
          newTracks[c.trackId] = {
            ...track,
            clipIds: [...track.clipIds.filter((id) => id !== c.id), firstClip.id, secondClip.id],
          };
        }
        selection.push(firstClip.id, secondClip.id);
      }

      // Retarget transitions onto the pieces: entrance -> left, exit -> right.
      // Without this a transition kept addressing the deleted original clip.
      let newTransitions = state.transitions;
      for (const [sourceId, leftId, rightId] of splitPairs) {
        newTransitions = remapTransitionsOnSplit(newTransitions, sourceId, leftId, rightId);
      }

      return {
        ...state,
        clips: newClips,
        tracks: newTracks,
        keyframesByClip: newKeyframesByClip,
        transitions: newTransitions,
        ui: { ...state.ui, selection },
      };
    }

    // ── Clone clip — creates a copy in a NEW track below original ──────────────
    case "CLONE_CLIP": {
      const { clipId } = command.payload;
      const clip = state.clips[clipId];
      if (!clip) return state;
      
      const sourceTrack = state.tracks[clip.trackId];
      if (!sourceTrack) return state;
      
      const seq = state.sequences[state.rootSequenceId];
      if (!seq) return state;
      
      // Find the highest track number of the same type
      const prefix = sourceTrack.type === "video" || sourceTrack.type === "overlay" ? "V"
        : sourceTrack.type === "text" ? "T"
        : sourceTrack.type === "caption" ? "S" : "A";
      let maxNum = 0;
      for (const t of Object.values(state.tracks)) {
        if (t && t.name && t.name.startsWith(prefix)) {
          const n = parseInt(t.name.slice(prefix.length), 10);
          if (!isNaN(n) && n > maxNum) maxNum = n;
        }
      }
      
      const sourceIndex = seq.trackIds.indexOf(sourceTrack.id);
      const insertIndex = sourceIndex + 1;
      
      const newTrack: Track = {
        id: nanoid(),
        type: sourceTrack.type,
        group: sourceTrack.group,
        name: `${prefix}${maxNum + 1}`,
        order: sourceTrack.order + 1,
        locked: false,
        muted: false,
        hidden: false,
        clipIds: [],
      };
      
      const clonedClip: Clip = {
        ...clip,
        id: nanoid(),
        name: `${clip.name} (copy)`,
        trackId: newTrack.id,
        display: { 
          from: clip.display.from, 
          to: clip.display.to 
        },
      };
      
      newTrack.clipIds.push(clonedClip.id);

      return growRootDuration(
        {
          ...state,
          clips: {
            ...state.clips,
            [clonedClip.id]: clonedClip,
          },
          tracks: {
            ...state.tracks,
            [newTrack.id]: newTrack,
          },
          sequences: {
            ...state.sequences,
            [state.rootSequenceId]: {
              ...seq,
              trackIds: [
                ...seq.trackIds.slice(0, insertIndex),
                newTrack.id,
                ...seq.trackIds.slice(insertIndex),
              ],
            },
          },
          keyframesByClip: cloneClipKeyframes(state.keyframesByClip, clip.id, clonedClip.id),
          ui: { ...state.ui, selection: [clonedClip.id] },
        },
        [{ trackId: newTrack.id, end: clonedClip.display.to }],
      );
    }

    // ── Link clips into a group — all clips share a linkGroupId ───────────────
    case "LINK_CLIPS": {
      const { clipIds } = command.payload;
      if (clipIds.length < 2) return state;
      const groupId = nanoid();
      const newClips = { ...state.clips };
      for (const cid of clipIds) {
        const c = newClips[cid];
        if (c) {
          newClips[cid] = { ...c, linkGroupId: groupId };
        }
      }
      return { ...state, clips: newClips };
    }

    // ── Unlink clips — remove linkGroupId from selected clips ────────────────
    case "UNLINK_CLIPS": {
      const { clipIds } = command.payload;
      const newClips = { ...state.clips };
      for (const cid of clipIds) {
        const c = newClips[cid];
        if (c && c.linkGroupId) {
          newClips[cid] = { ...c, linkGroupId: undefined };
        }
      }
      return { ...state, clips: newClips };
    }

    // ─── Merge clips into a compound clip ──────────────────────────────────────
    case "MERGE_CLIPS": {
      const { clipIds } = command.payload;
      if (clipIds.length !== 2) return state;

      const clipA = state.clips[clipIds[0]];
      const clipB = state.clips[clipIds[1]];
      if (!clipA || !clipB) return state;

      // Must be same track, same type
      if (clipA.trackId !== clipB.trackId || clipA.type !== clipB.type) return state;

      // Must be adjacent (no gap): first.display.to === second.display.from
      const [first, second] = clipA.display.from <= clipB.display.from ? [clipA, clipB] : [clipB, clipA];
      // (F6) A former guard here read
      //   first.display.to !== first.display.from + (first.display.to - first.display.from)
      // which reduces to `x !== x` and could never reject. Removed rather than
      // left as false evidence of a boundary check.
      if (first.display.to !== second.display.from) return state;

      // For video/audio: neither clip can have effects
      if ((clipA.type === "video" || clipA.type === "audio") &&
          (clipA.appliedEffects.length > 0 || clipB.appliedEffects.length > 0)) {
        return state;
      }

      const track = state.tracks[first.trackId];
      if (!track) return state;

      // Collect original clips (flatten if either is already merged)
      const originalsA: Clip[] = first.isMerged && first.mergedClipData ? first.mergedClipData : [first];
      const originalsB: Clip[] = second.isMerged && second.mergedClipData ? second.mergedClipData : [second];
      const allOriginals = [...originalsA, ...originalsB].sort((a, b) => a.display.from - b.display.from);

      // Deep copy originals for storage
      const deepCopy = (c: Clip): Clip => JSON.parse(JSON.stringify(c));

      const mergedClip: Clip = {
        id: nanoid(),
        type: first.type,
        trackId: first.trackId,
        name: `${first.name} + ${second.name}`,
        display: { from: first.display.from, to: second.display.to },
        trim: { from: first.trim.from, to: second.trim.to },
        transform: { ...first.transform },
        details: { ...first.details },
        appliedEffects: [],
        effectIds: [],
        keyframeIds: [],
        isMerged: true,
        mergedClipData: allOriginals.map(deepCopy),
        label: "merged",
      };

      // Remove originals from state and track
      const newClips = { ...state.clips };
      delete newClips[first.id];
      delete newClips[second.id];

      const newClipIds = track.clipIds.filter(id => id !== first.id && id !== second.id);
      // Insert merged clip at correct sorted position
      let insertIdx = newClipIds.length;
      for (let i = 0; i < newClipIds.length; i++) {
        const c = state.clips[newClipIds[i]];
        if (c && c.display.from > mergedClip.display.from) {
          insertIdx = i;
          break;
        }
      }
      newClipIds.splice(insertIdx, 0, mergedClip.id);

      // F6 parity: the compound clip inherits the outer boundaries and takes
      // over both clips' keyframes; the internal cut's transitions are dropped.
      const mergedTransitions = remapTransitionsOnMerge(
        state.transitions,
        first.id,
        second.id,
        mergedClip.id,
      );
      const mergedKeyframes = mergeClipKeyframes(
        state.keyframesByClip,
        first.id,
        second.id,
        mergedClip.id,
        second.display.from - first.display.from,
      );

      return {
        ...state,
        clips: { ...newClips, [mergedClip.id]: mergedClip },
        tracks: { ...state.tracks, [first.trackId]: { ...track, clipIds: newClipIds } },
        keyframesByClip: mergedKeyframes,
        transitions: mergedTransitions,
        ui: { ...state.ui, selection: [mergedClip.id] },
      };
    }

    // ─── Unmerge a compound clip back to its children ──────────────────────────
    case "UNMERGE_CLIP": {
      const { clipId } = command.payload;
      const clip = state.clips[clipId];
      if (!clip || !clip.isMerged || !clip.mergedClipData) return state;

      // Cannot unmerge if effects are applied
      if (clip.appliedEffects.length > 0) return state;

      const track = state.tracks[clip.trackId];
      if (!track) return state;

      // Restore children
      const newClips = { ...state.clips };
      delete newClips[clipId];

      const childIds: string[] = [];
      for (const child of clip.mergedClipData) {
        newClips[child.id] = { ...child };
        childIds.push(child.id);
      }

      // Replace merged clip in track with children, sorted by display.from
      const newClipIds = track.clipIds.filter(id => id !== clipId);
      // Find insertion point based on first child's position
      const firstChild = clip.mergedClipData[0];
      let insertIdx = newClipIds.length;
      for (let i = 0; i < newClipIds.length; i++) {
        const c = state.clips[newClipIds[i]];
        if (c && c.display.from > firstChild.display.from) {
          insertIdx = i;
          break;
        }
      }
      newClipIds.splice(insertIdx, 0, ...childIds);

      // F6 parity: hand the compound's keyframes back to the children and give
      // the outer boundaries to the first / last child. The internal cuts are
      // restored implicitly by the children themselves.
      const orderedChildren = [...clip.mergedClipData].sort(
        (a, b) => a.display.from - b.display.from,
      );
      const unmergedTransitions = remapTransitionsOnUnmerge(
        state.transitions,
        clipId,
        orderedChildren[0].id,
        orderedChildren[orderedChildren.length - 1].id,
      );
      const unmergedKeyframes = { ...state.keyframesByClip };
      delete unmergedKeyframes[clipId];
      for (const [childId, bag] of partitionClipKeyframes(
        state.keyframesByClip[clipId],
        orderedChildren,
      )) {
        unmergedKeyframes[childId] = bag;
      }

      return {
        ...state,
        clips: newClips,
        tracks: { ...state.tracks, [clip.trackId]: { ...track, clipIds: newClipIds } },
        keyframesByClip: unmergedKeyframes,
        transitions: unmergedTransitions,
        ui: { ...state.ui, selection: childIds },
      };
    }

    case "MOVE_CLIP": {
      const { clipId, newStart, newTrackId } = command.payload;
      const clip = state.clips[clipId];
      if (!clip) return state;
      // A locked track does not move — neither the clip on it, nor the clip
      // onto a locked target track.
      if (clipIsLocked(state, clipId)) return state;
      if (newTrackId && trackIsLocked(state, newTrackId)) return state;
      
      // Validate track change - prevent moving clips to incompatible track types
      if (newTrackId && newTrackId !== clip.trackId) {
        const targetTrack = state.tracks[newTrackId];
        // A missing target track must be refused: the update below appends to
        // that lane's clip list, so trusting the id used to throw (or orphan
        // the clip) instead of leaving state intact. Rust now rejects it too.
        if (!targetTrack) return state;
        const targetGroup = getTrackGroup(targetTrack);
        if (!validateClipMoveToTrack(clip.type, targetGroup)) {
          console.warn(`Cannot move ${clip.type} clip to ${targetGroup} track`);
          return state;
        }
      }
      
      const dur = clip.display.to - clip.display.from;
      const updated: Clip = {
        ...clip,
        display: { from: newStart, to: newStart + dur },
        trackId: newTrackId ?? clip.trackId,
      };
      let tracks = state.tracks;
      if (newTrackId && newTrackId !== clip.trackId) {
        const oldT = state.tracks[clip.trackId];
        const newT = state.tracks[newTrackId];
        if (oldT && newT) {
          tracks = {
            ...tracks,
            [clip.trackId]: { ...oldT, clipIds: oldT.clipIds.filter((id) => id !== clipId) },
            [newTrackId]:   { ...newT, clipIds: [...newT.clipIds, clipId] },
          };
        }
      }
      return growRootDuration(
        { ...state, clips: { ...state.clips, [clipId]: updated }, tracks },
        [{ trackId: updated.trackId, end: updated.display.to }],
      );
    }

    // ── Clip property update — plain deep merge, no markers ──────────────────
    case "UPDATE_CLIP": {
      const { clipId, details, transform, display, trim, name, appliedEffects, keyframeIds, assetId } = command.payload;
      const clip = state.clips[clipId];
      if (!clip) return state;

      // Never mutate the previous state's details object: undo snapshots share
      // it (F1). Copy before stripping the misplaced key.
      let newDetails = details ? { ...clip.details, ...details } : clip.details;
      if (newDetails && "appliedEffects" in newDetails) {
        newDetails = { ...newDetails };
        delete newDetails.appliedEffects;
      }

      const mergedDisplay = display ? { ...clip.display, ...display } : clip.display;
      return growRootDuration(
        {
          ...state,
          clips: {
            ...state.clips,
            [clipId]: {
              ...clip,
              ...(name !== undefined ? { name } : {}),
              ...(assetId !== undefined ? { assetId } : {}),
              appliedEffects: appliedEffects !== undefined ? appliedEffects : clip.appliedEffects,
              display: mergedDisplay,
              trim:      trim      ? { ...clip.trim,      ...trim      } : clip.trim,
              transform: transform ? { ...clip.transform, ...transform } : clip.transform,
              details:   newDetails,
              keyframeIds: keyframeIds !== undefined ? keyframeIds : clip.keyframeIds,
            },
          },
        },
        [{ trackId: clip.trackId, end: mergedDisplay.to }],
      );
    }

    // ── Explicit trim (timeline drag) ────────────────────────────────────────
    case "TRIM_CLIP": {
      const { clipId, display, trim } = command.payload;
      const clip = state.clips[clipId];
      if (!clip) return state;
      if (clipIsLocked(state, clipId)) return state;
      return growRootDuration(
        {
          ...state,
          clips: {
            ...state.clips,
            [clipId]: { ...clip, display, trim: trim ?? clip.trim },
          },
        },
        [{ trackId: clip.trackId, end: display.to }],
      );
    }

    // ── Edge-trim: non-destructive recovery + ripple ──
    case "TRIM_CLIP_EDGE": {
      const { clips: nextClips, transitions: nextTransitions, removedTransitionIds } =
        computeTrimEdge(state.clips, state.transitions, command.payload);
      // The edge trim ripples to every clip it reaches, so the lock check
      // covers the whole affected set, not just the dragged clip.
      for (const id of Object.keys(nextClips)) {
        if (clipIsLocked(state, id)) return state;
      }
      if (Object.keys(nextClips).length === 0 && removedTransitionIds.length === 0) {
        return state;
      }
      const clips = { ...state.clips };
      for (const [id, c] of Object.entries(nextClips)) clips[id] = c;
      const transitions = { ...state.transitions };
      for (const [id, t] of Object.entries(nextTransitions)) transitions[id] = t;
      for (const id of removedTransitionIds) delete transitions[id];
      return growRootDuration(
        { ...state, clips, transitions },
        Object.values(nextClips).map((c) => ({ trackId: c.trackId, end: c.display.to })),
      );
    }

    // ── Effect commands ──────────────────────────────────────────────────────
    case "APPLY_EFFECT": {
      const { clipId, effect } = command.payload;
      const kind = effect?.kind;
      if (typeof kind !== "string" || kind.length === 0) {
        console.error("[engine] APPLY_EFFECT rejected: missing or invalid kind");
        return state;
      }
      // Export-safety backstop: an unsupported kind must never enter a chain —
      // the native rack hard-fails the export on unknown kinds. Audio kinds
      // must also be chain-insertable (analysis tools and the time-stretch
      // clip transform are not). Video kinds must at least be registered.
      if (isAudioEffectKind(kind)) {
        if (!isAudioEffectChainable(kind)) {
          console.error(`[engine] APPLY_EFFECT rejected non-chainable audio kind "${kind}"`);
          return state;
        }
      } else if (!getSupportedVideoEffectDef(kind)) {
        console.error(`[engine] APPLY_EFFECT rejected unsupported kind "${kind}"`);
        return state;
      }
      const clip = state.clips[clipId];
      if (!clip) return state;
      const already = clip.appliedEffects.some((e) => e.id === effect.id);
      if (already) return state;
      const newAppliedEffects = [...clip.appliedEffects, effect];
      return {
        ...state,
        clips: {
          ...state.clips,
          [clipId]: { 
            ...clip, 
            appliedEffects: newAppliedEffects,
          },
        },
      };
    }

    case "REMOVE_EFFECT": {
      const { clipId, effectId } = command.payload;
      const clip = state.clips[clipId];
      if (!clip) return state;
      // Missing instance: no new state, so no undo entry (F5). Rust declines too.
      if (!clip.appliedEffects.some((e) => e.id === effectId)) return state;
      const newAppliedEffects = clip.appliedEffects.filter((e) => e.id !== effectId);
      return {
        ...state,
        clips: {
          ...state.clips,
          [clipId]: {
            ...clip,
            appliedEffects: newAppliedEffects,
          },
        },
      };
    }

    case "UPDATE_EFFECT": {
      const { clipId, effectId, params } = command.payload;
      const clip = state.clips[clipId];
      if (!clip) return state;
      const deepMerge = (target: any, source: any): any => {
        if (Array.isArray(source)) {
          return source;
        }
        const result = { ...target };
        for (const key in source) {
          if (source[key] && typeof source[key] === 'object' && !Array.isArray(source[key])) {
            result[key] = deepMerge(target[key] || {}, source[key]);
          } else {
            result[key] = source[key];
          }
        }
        return result;
      };
      const updatedAppliedEffects = clip.appliedEffects.map((e) =>
        e.id === effectId ? { ...e, params: deepMerge(e.params || {}, params) } : e
      );
      // Missing instance or unchanged params: no new state, no undo entry (F5).
      const target = clip.appliedEffects.find((e) => e.id === effectId);
      if (!target || deepEqualValue(updatedAppliedEffects, clip.appliedEffects)) return state;
      return {
        ...state,
        clips: {
          ...state.clips,
          [clipId]: {
            ...clip,
            appliedEffects: updatedAppliedEffects,
          },
        },
      };
    }

    case "TOGGLE_EFFECT": {
      const { clipId, effectId, enabled } = command.payload;
      const clip = state.clips[clipId];
      if (!clip) return state;
      const target = clip.appliedEffects.find((e) => e.id === effectId);
      // Missing instance or already in the requested state: no undo entry (F5).
      if (!target || target.enabled === enabled) return state;
      const updatedAppliedEffects = clip.appliedEffects.map((e) =>
        e.id === effectId ? { ...e, enabled } : e
      );
      return {
        ...state,
        clips: {
          ...state.clips,
          [clipId]: {
            ...clip,
            appliedEffects: updatedAppliedEffects,
          },
        },
      };
    }

    // ── Transitions ───────────────────────────────────────────────────────────
    case "APPLY_TRANSITION": {
      const { outgoingClipId, incomingClipId, kind, durationMs, transitionId: requestedTransitionId, alignment, easing, params, reverse, placement } = command.payload;
      const outgoing = state.clips[outgoingClipId];
      if (!outgoing) return state;

      // For edge transitions (fade in/out), incomingClipId can be null
      const incoming = incomingClipId ? state.clips[incomingClipId] : null;

      // PREVIEW_FIX Phase 6 — video transitions attach to visual clips only.
      // Panel validation alone is insufficient (commands arrive from other
      // entry points), so the reducer rejects audio/non-visual targets here.
      if (!isVisualTransitionTarget(outgoing)) return state;
      if (incomingClipId && (!incoming || !isVisualTransitionTarget(incoming))) return state;

      // Normal two-clip transition: both clips must exist and be on same track.
      // We do NOT enforce adjacency here - the panel and timeline drag handlers
      // are responsible for picking a sensible "adjacent" pair, and the visual
      // renderer will handle the overlap correctly.  Enforcing a hard 10ms
      // gap cap here used to silently drop transitions the user explicitly
      // chose to apply (e.g. dragging a transition onto a non-adjacent
      // junction), which made the panel feel like "clicks do nothing".
      if (incomingClipId && incoming) {
        if (outgoing.trackId !== incoming.trackId) return state;
      }

      // Explicit placement — the command is the authority. Never infer.
      const effectivePlacement: TransitionPlacement =
        placement ?? (incomingClipId ? "BETWEEN" : "OUT");

      // Check if a transition already exists for this exact pair + placement.
      // Placement matters: Clip A can have both an IN and an OUT transition
      // (both have incomingClipId === null) — those must not collide.
      const existingTransition = Object.values(state.transitions).find(
        (t) =>
          t.outgoingClipId === outgoingClipId &&
          t.incomingClipId === incomingClipId &&
          t.placement === effectivePlacement
      );
      if (existingTransition) return state;

      // Reject overlapping transitions that control the same clip/time interval.
      const newInterval = transitionIntervalMs(
        effectivePlacement,
        alignment ?? "center",
        durationMs,
        outgoing,
        incoming,
      );
      const hasOverlappingTransition = Object.values(state.transitions).some(
        (t) => {
          const sharesClip =
            t.outgoingClipId === outgoingClipId ||
            t.incomingClipId === outgoingClipId ||
            (incomingClipId != null &&
              (t.outgoingClipId === incomingClipId ||
                t.incomingClipId === incomingClipId));
          if (!sharesClip) return false;
          const otherOutgoing = state.clips[t.outgoingClipId];
          if (!otherOutgoing) return false;
          const otherIncoming = t.incomingClipId ? state.clips[t.incomingClipId] : null;
          const otherInterval = transitionIntervalMs(
            t.placement,
            t.alignment,
            t.durationMs,
            otherOutgoing,
            otherIncoming,
          );
          return newInterval.start < otherInterval.end && otherInterval.start < newInterval.end;
        }
      );
      if (hasOverlappingTransition) return state;

      // Compute intrinsic handle availability — independent of requested duration.
      const leftHandleMs = computeAvailableOutgoingHandle(outgoing);
      const rightHandleMs = incoming ? computeAvailableIncomingHandle(incoming) : 0;
      const clipDisplayDurationMs = outgoing.display.to - outgoing.display.from;

      // Clamp requested duration to the maximum representable duration.
      const align = alignment ?? "center";
      const effectiveDuration = clampTransitionDuration(
        durationMs,
        effectivePlacement,
        align,
        leftHandleMs,
        rightHandleMs,
        clipDisplayDurationMs,
      );

      // Reject if there is no valid duration (e.g. zero-duration clip, no handles).
      // Sub-millisecond durations are float dust, not transitions: 0.004 ms
      // formats as duration_ms=0.00 in native logs while taking the nonzero
      // path (Shortened, zero-width window). One 60 fps frame is 16.7 ms, so
      // nothing below half a millisecond can ever play as a transition.
      if (effectiveDuration < MIN_TRANSITION_DURATION_MS) return state;

      // The transition id is minted by the COMMAND, not here.
      //
      // The reducer used to mint `nanoid()` itself while the native reducer
      // minted `uuid::Uuid::new_v4()` for the same transition, so the two
      // stores never agreed on an id: a later REMOVE_TRANSITION was declined
      // natively, the transition survived in the native project, and the
      // facade's decline reconcile brought it back in the UI. The id now
      // rides the wire and BOTH sides adopt it.
      const transitionId = requestedTransitionId ?? nanoid();
      const handleWarning = durationMs > effectiveDuration;

      // Do NOT modify clip display ranges — clips keep their original positions.
      // The overlap window is computed at render time from alignment + cut point.

      const transition: Transition = {
        id: transitionId,
        kind,
        outgoingClipId,
        incomingClipId,
        placement: effectivePlacement,
        durationMs: effectiveDuration,
        alignment: align,
        easing: easing ?? "ease-in-out",
        params: params ?? {},
        reverse: reverse ?? false,
        handles: {
          leftAvailableMs: leftHandleMs,
          rightAvailableMs: rightHandleMs,
          warning: handleWarning,
        },
      };

      return {
        ...state,
        transitions: { ...state.transitions, [transitionId]: transition },
      };
    }

    case "REMOVE_TRANSITION": {
      const { transitionId } = command.payload;
      const transition = state.transitions[transitionId];
      if (!transition) return state;

      const outgoing = state.clips[transition.outgoingClipId];

      // Clean up details.transition on outgoing clip
      const newClips = { ...state.clips };
      if (outgoing && outgoing.details?.transition) {
        newClips[transition.outgoingClipId] = {
          ...newClips[transition.outgoingClipId],
          details: { ...newClips[transition.outgoingClipId].details, transition: undefined },
        };
      }

      const newTransitions = { ...state.transitions };
      delete newTransitions[transitionId];

      return {
        ...state,
        clips: newClips,
        transitions: newTransitions,
      };
    }

    case "UPDATE_TRANSITION": {
      const { transitionId, changes } = command.payload;
      const existing = state.transitions[transitionId];
      if (!existing) return state;
      // A transition belongs to the tracks of the clips it joins; editing it
      // on a locked track would change that track's content.
      if (
        clipIsLocked(state, existing.outgoingClipId) ||
        clipIsLocked(state, existing.incomingClipId)
      ) {
        return state;
      }

      let updated = { ...existing, ...changes };

      // Duration changes go through the same clamp as APPLY_TRANSITION.
      // Without this, resize/drag/AI paths can store durationMs: 0 (or more
      // than the handles allow) verbatim, and the native evaluator then
      // reports a zero-duration transition with zero handles. A duration
      // that clamps to <= 0 is rejected — never stored.
      if (changes.durationMs !== undefined) {
        const outgoing = state.clips[existing.outgoingClipId];
        if (!outgoing) return state;
        const incoming = existing.incomingClipId
          ? (state.clips[existing.incomingClipId] ?? null)
          : null;
        const leftHandleMs = computeAvailableOutgoingHandle(outgoing);
        const rightHandleMs = incoming ? computeAvailableIncomingHandle(incoming) : 0;
        const clipDisplayDurationMs = outgoing.display.to - outgoing.display.from;
        const effectiveDuration = clampTransitionDuration(
          changes.durationMs,
          existing.placement,
          changes.alignment ?? existing.alignment,
          leftHandleMs,
          rightHandleMs,
          clipDisplayDurationMs,
        );
        if (effectiveDuration < MIN_TRANSITION_DURATION_MS) return state;
        updated = {
          ...updated,
          durationMs: effectiveDuration,
          handles: {
            leftAvailableMs: leftHandleMs,
            rightAvailableMs: rightHandleMs,
            warning: changes.durationMs > effectiveDuration,
          },
        };
      }

      // Do NOT modify clip display ranges — clips keep their original positions.
      // The overlap window is computed at render time from alignment + cut point.

      return {
        ...state,
        transitions: { ...state.transitions, [transitionId]: updated },
      };
    }

    // ── UI state ─────────────────────────────────────────────────────────────
    case "SET_SELECTION":
      return { ...state, ui: { ...state.ui, selection: command.payload.clipIds } };

    case "SET_PLAYHEAD": {
      const clamped = clampPlayheadToContent(state, command.payload.timeMs);
      // Intentionally NOT writing to _tick here. The playhead is a high
      // frequency value and forcing a fresh object reference here would
      // re-render every ui-subscriber 60x/sec. Components that need to
      // track the playhead should read it through PlayheadProvider (a
      // ref-based context) or use _tick readers explicitly.
      return { ...state, ui: { ...state.ui, playheadTime: clamped } };
    }

    case "SET_PLAYING": {
      // Pause resets to false when the playhead is set manually. This
      // mirrors Premiere Pro: any user scrub stops playback.
      return { ...state, ui: { ...state.ui, isPlaying: command.payload.playing } };
    }

    case "SET_MARK_IN": {
      const t = command.payload.timeMs;
      const v = t == null ? null : Math.max(0, t);
      const nextOut =
        v != null && state.ui.markOut != null && v > state.ui.markOut
          ? null
          : state.ui.markOut;
      return { ...state, ui: { ...state.ui, markIn: v, markOut: nextOut } };
    }

    case "SET_MARK_OUT": {
      const t = command.payload.timeMs;
      const v = t == null ? null : Math.max(0, t);
      const nextIn =
        v != null && state.ui.markIn != null && v < state.ui.markIn
          ? null
          : state.ui.markIn;
      return { ...state, ui: { ...state.ui, markIn: nextIn, markOut: v } };
    }

    case "CLEAR_MARKS": {
      return { ...state, ui: { ...state.ui, markIn: null, markOut: null } };
    }

    case "SET_PLAYBACK_RATE": {
      const rate = Math.max(0.1, Math.min(4, command.payload.rate));
      return { ...state, ui: { ...state.ui, playbackRate: rate } };
    }

    case "SET_ZOOM":
      return { ...state, ui: { ...state.ui, zoom: Math.max(0.00005, command.payload.zoom) } };

    case "SET_SCROLL":
      return {
        ...state,
        ui: {
          ...state.ui,
          scrollX: command.payload.scrollX ?? state.ui.scrollX,
          scrollY: command.payload.scrollY ?? state.ui.scrollY,
        },
      };

    case "SET_TOOL":
      return { ...state, ui: { ...state.ui, activeTool: command.payload.tool } };

    // ── Canvas ─────────────────────────────────────────────────────────────────
    case "SET_CANVAS": {
      const seq = state.sequences[state.rootSequenceId];
      if (!seq) return state;
      const { width, height } = command.payload;
      // Phase 4 D2: validate before mutation; invalid dims leave state untouched.
      if (
        !Number.isInteger(width) || !Number.isInteger(height) ||
        width <= 0 || height <= 0 ||
        width > MAX_CANVAS_SIDE || height > MAX_CANVAS_SIDE ||
        width * height > MAX_CANVAS_PIXELS
      ) return state;
      return {
        ...state,
        sequences: {
          ...state.sequences,
          [state.rootSequenceId]: {
            ...seq,
            canvas: { width, height },
          },
        },
      };
    }

    case "SET_FPS": {
      const seq = state.sequences[state.rootSequenceId];
      if (!seq) return state;
      const fps = command.payload.fps;
      // Phase 4 D1/D2/D11: joint boundary — validate, derive the exact
      // rational, and write fps+timebase atomically. Invalid input is
      // rejected (state untouched), never clamped.
      if (!Number.isFinite(fps) || fps <= 0 || fps > MAX_FPS) return state;
      const timebase = rationalFromFpsInput(String(fps));
      if (!timebase) return state;
      return {
        ...state,
        sequences: {
          ...state.sequences,
          [state.rootSequenceId]: {
            ...seq,
            fps: timebase.num / timebase.den,
            timebase,
          },
        },
      };
    }

    case "SET_SEQUENCE_SETTINGS": {
      const seq = state.sequences[state.rootSequenceId];
      if (!seq) return state;
      const { width, height, fpsNum, fpsDen, parNum, parDen } = command.payload;
      // Phase 4 D2/D8: validate first (fail closed), then gcd-canonicalize.
      if (validateSequenceSettings({
        width, height,
        fps: { num: fpsNum, den: fpsDen },
        pixelAspect: { num: parNum, den: parDen },
      }).length > 0) return state;
      const fps = canonicalRational(fpsNum, fpsDen);
      const pixelAspect = canonicalRational(parNum, parDen);
      return {
        ...state,
        sequences: {
          ...state.sequences,
          [state.rootSequenceId]: {
            ...seq,
            canvas: { width, height },
            fps: fps.num / fps.den,
            timebase: fps,
            pixelAspect,
          },
        },
      };
    }

    case "SET_PROJECT_NAME": {
      const name = command.payload.name.trim();
      if (!name) return state;
      return { ...state, name };
    }

    // ── History (handled by store, not reducer) ─────────────────────────────────
    case "UNDO":
    case "REDO":
      return state;

    // ── Clip Label ──────────────────────────────────────────────────────────────
    case "SET_CLIP_LABEL": {
      const { clipId, label } = command.payload;
      const clip = state.clips[clipId];
      if (!clip) return state;
      return {
        ...state,
        clips: {
          ...state.clips,
          [clipId]: { ...clip, label: label || undefined },
        },
      };
    }

    // ── Layout State ───────────────────────────────────────────────────────────
    case "SET_LAYOUT": {
      const { payload } = command;
      return {
        ...state,
        ui: {
          ...state.ui,
          activeMenuItem: payload.activeMenuItem ?? state.ui.activeMenuItem,
          showMenuItem: payload.showMenuItem ?? state.ui.showMenuItem,
          showControlItem: payload.showControlItem ?? state.ui.showControlItem,
          showToolboxItem: payload.showToolboxItem ?? state.ui.showToolboxItem,
          activeToolboxItem: payload.activeToolboxItem ?? state.ui.activeToolboxItem,
          floatingControl: payload.floatingControl ?? state.ui.floatingControl,
          drawerOpen: payload.drawerOpen ?? state.ui.drawerOpen,
          controItemDrawerOpen: payload.controItemDrawerOpen ?? state.ui.controItemDrawerOpen,
          typeControlItem: payload.typeControlItem ?? state.ui.typeControlItem,
          labelControlItem: payload.labelControlItem ?? state.ui.labelControlItem,
          showVideoScopes: payload.showVideoScopes ?? state.ui.showVideoScopes,
          workspace: payload.workspace ?? state.ui.workspace,
        },
      };
    }

    // ── Preview Guide Overlays ───────────────────────────────────────────
    case "SET_GUIDES": {
      const p = command.payload as Partial<PreviewGuideState> & {
        composition?: Partial<PreviewGuideState["composition"]>;
        aspectRatio?: Partial<PreviewGuideState["aspectRatio"]>;
        safeZone?: Partial<PreviewGuideState["safeZone"]> & { visibleKinds?: Partial<PreviewGuideState["safeZone"]["visibleKinds"]> };
        customOverlay?: Partial<PreviewGuideState["customOverlay"]>;
      };
      return {
        ...state,
        ui: {
          ...state.ui,
          guides: {
            visible: p.visible ?? state.ui.guides.visible,
            snapToGuides: p.snapToGuides ?? state.ui.guides.snapToGuides ?? false,
            composition: { ...state.ui.guides.composition, ...(p.composition ?? {}) },
            aspectRatio: { ...state.ui.guides.aspectRatio, ...(p.aspectRatio ?? {}) },
            safeZone: {
              ...state.ui.guides.safeZone,
              ...(p.safeZone ? { ...p.safeZone, visibleKinds: { ...state.ui.guides.safeZone.visibleKinds, ...(p.safeZone.visibleKinds ?? {}) } } : {}),
            },
            customOverlay: { ...state.ui.guides.customOverlay, ...(p.customOverlay ?? {}) },
          },
        },
      };
    }

    // --- Rotoscope reducer cases ---
    case "SET_ROTOSCOPE_PANEL_OPEN": {
      return { ...state, ui: { ...state.ui, rotoscopePanelOpen: command.payload.open } };
    }
    case "SET_AUDIO_GRAPH_PANEL_OPEN": {
      return { ...state, ui: { ...state.ui, audioGraphPanelOpen: command.payload.open } };
    }
    case "SET_AUDIO_GRAPH_PANEL_POSITION": {
      return { ...state, ui: { ...state.ui, audioGraphPanelPosition: { x: command.payload.x, y: command.payload.y } } };
    }
    case "SET_ROTOSCOPE_PANEL_POSITION": {
      return { ...state, ui: { ...state.ui, rotoscopePanelPosition: { x: command.payload.x, y: command.payload.y } } };
    }
    case "SET_TEXT_BEHIND_ROTOSCOPE": {
      return { ...state, ui: { ...state.ui, sendTextBehindRotoscopeSubject: command.payload.enabled } };
    }
    case "SET_CLIP_ROTOSCOPE_FLAGS": {
      const patch = command.payload;
      const clip = state.clips[patch.clipId];
      if (!clip) return state;
      const next: Clip = { ...clip };
      if ("isRotoscopeSubject" in patch) next.isRotoscopeSubject = patch.isRotoscopeSubject;
      if ("rotoscopeSourceTrackId" in patch) next.rotoscopeSourceTrackId = patch.rotoscopeSourceTrackId ?? undefined;
      if ("rotoscopeMatteSetId" in patch) next.rotoscopeMatteSetId = patch.rotoscopeMatteSetId ?? undefined;
      if ("rotoscopeMatteVersion" in patch) next.rotoscopeMatteVersion = patch.rotoscopeMatteVersion ?? undefined;
      if ("rotoscopeMatteQuality" in patch) next.rotoscopeMatteQuality = patch.rotoscopeMatteQuality ?? undefined;
      return { ...state, clips: { ...state.clips, [clip.id]: next } };
    }

    // ── Global Grading ───────────────────────────────────────────────────────
    case "SET_GLOBAL_GRADING": {
      const { enabled, params } = command.payload;
      const current = state.globalGrading ?? { enabled: true, params: {} };
      const deepMerge = (target: Record<string, unknown>, source: Record<string, unknown>): Record<string, unknown> => {
        if (Array.isArray(source)) return source;
        const result = { ...target };
        for (const key in source) {
          if (source[key] && typeof source[key] === "object" && !Array.isArray(source[key])) {
            result[key] = deepMerge((target[key] || {}) as Record<string, unknown>, source[key] as Record<string, unknown>);
          } else {
            result[key] = source[key];
          }
        }
        return result;
      };
      return {
        ...state,
        globalGrading: {
          enabled: enabled !== undefined ? enabled : current.enabled,
          params: params ? deepMerge((current.params ?? {}) as Record<string, unknown>, params) : current.params,
        },
      };
    }

    case "SET_PROJECT_MASTER_VOLUME": {
      const volume = Math.max(0, Math.min(4, command.payload.volume));
      return { ...state, masterVolume: volume };
    }

    // ── Crop State ─────────────────────────────────────────────────────────────
    case "SET_CROP_TARGET":
      return { ...state, ui: { ...state.ui, cropTarget: command.payload.target } };

    case "SET_CROP_AREA":
      return { ...state, ui: { ...state.ui, cropArea: command.payload.area } };

    case "SET_CROP_SRC":
      return { ...state, ui: { ...state.ui, cropSrc: command.payload.src } };

    case "SET_CROP_ELEMENT":
      return { ...state, ui: { ...state.ui, cropElement: command.payload.element } };

    case "SET_CROP_STATE": {
      const { payload } = command;
      return {
        ...state,
        ui: {
          ...state.ui,
          cropFileLoading: payload.fileLoading ?? state.ui.cropFileLoading,
          cropStep: payload.step ?? state.ui.cropStep,
          cropScale: payload.scale ?? state.ui.cropScale,
          cropSize: payload.size ?? state.ui.cropSize,
        },
      };
    }

    case "CLEAR_CROP":
      return {
        ...state,
        ui: {
          ...state.ui,
          cropTarget: null,
          cropArea: [0, 0, 0, 0],
          cropSrc: "",
          cropElement: null,
          cropFileLoading: false,
          cropStep: 0,
          cropScale: 1,
          cropSize: { width: 0, height: 0 },
        },
      };

    // ── Download State ───────────────────────────────────────────────────────
    case "SET_EXPORT_STATE": {
      const { payload } = command;
      const mergedUi = {
          ...state.ui,
          projectId: payload.projectId ?? state.ui.projectId,
          exporting: payload.exporting ?? state.ui.exporting,
          exportType: payload.exportType ?? state.ui.exportType,
          exportProgress: payload.exportProgress ?? state.ui.exportProgress,
          exportOutput: payload.exportOutput !== undefined ? payload.exportOutput : state.ui.exportOutput,
          displayProgressModal: payload.displayProgressModal ?? state.ui.displayProgressModal,
          exportStage: payload.exportStage ?? state.ui.exportStage,
          exportDetail: payload.exportDetail ?? state.ui.exportDetail,
          exportElapsedMs: payload.exportElapsedMs ?? state.ui.exportElapsedMs,
          exportEstimatedMs: payload.exportEstimatedMs ?? state.ui.exportEstimatedMs,
          exportTotalFrames: payload.exportTotalFrames ?? state.ui.exportTotalFrames,
          exportCurrentFrame: payload.exportCurrentFrame ?? state.ui.exportCurrentFrame,
      };
      // Fail-explicit cross-field invariants instead of blind merging — a
      // terminal stage can never coexist with `exporting: true`; otherwise the
      // UI lies about an export that no longer exists.
      const terminalStage =
        mergedUi.exportStage === "done" ||
        mergedUi.exportStage === "cancelled" ||
        mergedUi.exportStage === "error";
      if (terminalStage && mergedUi.exporting) {
        if (typeof console !== "undefined") {
          console.warn(
            `[SET_EXPORT_STATE] forcing exporting=false; terminal stage "${mergedUi.exportStage}" with exporting=true is incoherent`,
          );
        }
        mergedUi.exporting = false;
      }
      return {
        ...state,
        ui: mergedUi,
      };
    }

    // ── Folder State ───────────────────────────────────────────────────────────
    case "SET_FOLDER_STATE": {
      const { payload } = command;
      return {
        ...state,
        ui: {
          ...state.ui,
          valueFolder: payload.valueFolder ?? state.ui.valueFolder,
          folderVideos: payload.folderVideos ?? state.ui.folderVideos,
        },
      };
    }

    // ── Upload/Files State ────────────────────────────────────────────────────
    case "ADD_UPLOAD":
      return { ...state, uploads: [command.payload.upload, ...(state.uploads ?? [])] };

    case "UPDATE_UPLOAD": {
      const { id, patch } = command.payload;
      return {
        ...state,
        uploads: (state.uploads ?? []).map((u) => (u.id === id ? { ...u, ...patch } : u)),
      };
    }

    case "REMOVE_UPLOAD":
      return { ...state, uploads: (state.uploads ?? []).filter((u) => u.id !== command.payload.id) };

    case "CLEAR_UPLOADS":
      return { ...state, uploads: [], folders: [], mediaAssets: [] };

    case "ADD_FOLDER":
      return { ...state, folders: [...(state.folders ?? []), command.payload.folder] };

    case "REMOVE_FOLDER": {
      const { id } = command.payload;
      return {
        ...state,
        folders: (state.folders ?? []).filter((f) => f.id !== id),
        uploads: (state.uploads ?? []).map((u) => (u.folderId === id ? { ...u, folderId: undefined } : u)),
      };
    }

    case "RENAME_FOLDER": {
      const { id, name } = command.payload;
      return {
        ...state,
        folders: (state.folders ?? []).map((f) => (f.id === id ? { ...f, name } : f)),
      };
    }

    case "MOVE_FILE_TO_FOLDER": {
      const { fileId, folderId } = command.payload;
      return {
        ...state,
        uploads: (state.uploads ?? []).map((u) => (u.id === fileId ? { ...u, folderId } : u)),
      };
    }

    case "ADD_MEDIA_ASSET":
      // Idempotent by id: the native import registers the asset in the
      // authoritative store, then this mirror dispatch re-registers the
      // identical row so the TS store can render it. Blindly prepending
      // produced two rows per import. Replace-in-place keeps newest-first for a
      // genuinely new asset and makes a re-registration a no-op.
      return {
        ...state,
        mediaAssets: [
          command.payload.asset,
          ...(state.mediaAssets ?? []).filter(
            (existing) => existing.id !== command.payload.asset.id,
          ),
        ],
      };

    case "UPDATE_MEDIA_ASSET_SOURCE_REVIEW": {
      // Phase 2 review checkpoint: whole-object replace on the asset row.
      // Unknown asset is a no-op (never invent an asset record).
      const { assetId, sourceReview } = command.payload;
      return {
        ...state,
        mediaAssets: (state.mediaAssets ?? []).map((a) =>
          a.id === assetId ? { ...a, sourceReview } : a
        ),
      };
    }

    case "SET_UPLOAD_MODAL":
      return { ...state, showUploadModal: command.payload.show };

    // ── Data State (Fonts) ────────────────────────────────────────────────────
    case "SET_FONTS":
      return { ...state, fonts: command.payload.fonts };

    // ── Keyframe State ─────────────────────────────────────────────────────────
    case "SET_KEYFRAME_TRACK": {
      const { clipId, property, track } = command.payload;
      // Never mint keyframe data for a clip that does not exist: it can never
      // be read or deleted with the clip, and the native mirror now refuses it
      // too (a fix honoured by only one side is not a fix).
      if (!state.clips[clipId]) return state;
      const existing = state.keyframesByClip[clipId]?.[property];
      // A no-op write must not cost a history entry (same value, new object).
      if (existing !== undefined && JSON.stringify(existing) === JSON.stringify(track)) {
        return state;
      }
      return {
        ...state,
        keyframesByClip: {
          ...state.keyframesByClip,
          [clipId]: {
            ...(state.keyframesByClip[clipId] || {}),
            [property]: track,
          },
        },
      };
    }

    case "REMOVE_KEYFRAME_TRACK": {
      const { clipId, property } = command.payload;
      const clipKeyframes = state.keyframesByClip[clipId];
      if (!clipKeyframes) return state;
      const { [property]: _, ...rest } = clipKeyframes;
      return {
        ...state,
        keyframesByClip: {
          ...state.keyframesByClip,
          [clipId]: rest,
        },
      };
    }

    // Atomic multi-channel write (Rust `SetKeyframeTracks`): a mask tracking
    // run's six affine channels land as ONE state change so ONE undo reverts
    // the whole affine rather than leaving a half-rewound one.
    case "SET_KEYFRAME_TRACKS": {
      const { clipId, tracks } = command.payload;
      const names = Object.keys(tracks ?? {});
      // Matches the Rust reducer reporting "nothing applied" for an empty or
      // non-object batch — a no-op must not burn a history entry.
      if (names.length === 0) return state;
      const next: Record<string, KeyframeTrack> = {
        ...(state.keyframesByClip[clipId] || {}),
      };
      for (const name of names) next[name] = tracks[name];
      return {
        ...state,
        keyframesByClip: { ...state.keyframesByClip, [clipId]: next },
      };
    }

    case "REMOVE_KEYFRAME_TRACKS": {
      const { clipId, properties } = command.payload;
      const clipKeyframes = state.keyframesByClip[clipId];
      if (!clipKeyframes) return state;
      const present = properties.filter((property) => property in clipKeyframes);
      if (present.length === 0) return state;
      const rest = { ...clipKeyframes };
      for (const property of present) delete rest[property];
      return {
        ...state,
        keyframesByClip: { ...state.keyframesByClip, [clipId]: rest },
      };
    }

    case "CLEAR_KEYFRAMES_FOR_CLIP": {
      const { clipId } = command.payload;
      const { [clipId]: _, ...rest } = state.keyframesByClip;
      return { ...state, keyframesByClip: rest };
    }

    // ── Runtime Refs ──────────────────────────────────────────────────────────
    // Phase 3: SET_PLAYER_REF removed with the Remotion player. `playerRef`
    // stays on state (always null) until Phase 4 migrates its readers.

    case "SET_SCENE_MOVEABLE_REF":
      return { ...state, sceneMoveableRef: command.payload.ref };

    case "SET_BACKGROUND":
      return { ...state, background: command.payload.background };

    case "SET_VIEW_TIMELINE":
      return { ...state, viewTimeline: command.payload.visible };

    // ── Markers ────────────────────────────────────────────────────────────────
    case "ADD_MARKER":
      return { ...state, timelineMarkers: [...(state.timelineMarkers ?? []), command.payload.marker] };

    case "REMOVE_MARKER":
      return { ...state, timelineMarkers: (state.timelineMarkers ?? []).filter((m) => m.id !== command.payload.id) };

    case "UPDATE_MARKER": {
      const { id, updates } = command.payload;
      return {
        ...state,
        timelineMarkers: (state.timelineMarkers ?? []).map((m) =>
          m.id === id ? { ...m, ...updates } : m
        ),
      };
    }

    case "MOVE_MARKER": {
      const { id, timeMs } = command.payload;
      return {
        ...state,
        timelineMarkers: (state.timelineMarkers ?? []).map((m) =>
          m.id === id ? { ...m, timeMs } : m
        ),
      };
    }

    case "CLEAR_MARKERS":
      return { ...state, timelineMarkers: [] };

    // ── Source Markers (Phase 2, asset-scoped) ─────────────────────────────
    case "ADD_SOURCE_MARKER":
      return { ...state, sourceMarkers: [...(state.sourceMarkers ?? []), command.payload.marker] };

    case "UPDATE_SOURCE_MARKER": {
      const { id, updates } = command.payload;
      return {
        ...state,
        sourceMarkers: (state.sourceMarkers ?? []).map((m) =>
          m.id === id ? { ...m, ...updates } : m
        ),
      };
    }

    case "REMOVE_SOURCE_MARKER":
      return { ...state, sourceMarkers: (state.sourceMarkers ?? []).filter((m) => m.id !== command.payload.id) };

    // ── Preview Cache ────────────────────────────────────────────────────────
    case "APPLY_SEGMENT_CACHE": {
      const { clipIds, cacheId, compositionHash } = command.payload;
      const newClips = { ...state.clips };
      for (const cid of clipIds) {
        const clip = newClips[cid];
        if (!clip) continue;
        newClips[cid] = {
          ...clip,
          details: {
            ...clip.details,
            previewCacheId: cacheId,
            segmentHash: compositionHash,
          },
        };
      }
      return { ...state, clips: newClips };
    }

    case "INVALIDATE_SEGMENT_CACHE": {
      const { clipIds } = command.payload;
      const newClips = { ...state.clips };
      for (const cid of clipIds) {
        const clip = newClips[cid];
        if (!clip) continue;
        newClips[cid] = {
          ...clip,
          details: {
            ...clip.details,
            previewCacheId: null,
            segmentHash: null,
          },
        };
      }
      return { ...state, clips: newClips };
    }

    case "RESOLVE_OVERWRITE": {
      // Drop-overwrite after a drag release. Resolve neighbours the moved
      // link group landed on: fully covered -> delete; partial head/tail
      // coverage -> trim; inside -> split in two. The Rust reducer applies
      // the same algorithm natively (`resolve_overwrite_clips`), so both
      // stores converge on the identical resolution.
      const { clipIds } = command.payload;
      const sub = planOverwriteCommands(state, clipIds);
      if (sub.length === 0) return state;
      return sub.reduce((acc, cmd) => reducer(acc, cmd), state);
    }

    case "RIPPLE_DELETE": {
      const plan = planRippleDelete(state, command.payload);
      if (!plan.valid) {
        console.warn("[RIPPLE_DELETE] Invalid plan", plan.validationErrors);
        return state;
      }
      // If nothing to do (no effective change), return state to avoid spurious history entry
      const hasChange =
        plan.deletes.length > 0 ||
        plan.updates.size > 0 ||
        plan.creates.length > 0 ||
        plan.moves.size > 0 ||
        plan.transitionRemovedIds.length > 0 ||
        Object.keys(plan.transitionUpdated).length > 0 ||
        plan.markerDeltas.length > 0 ||
        plan.playheadTo !== state.ui.playheadTime ||
        JSON.stringify(plan.selectionTo) !== JSON.stringify(state.ui.selection);
      if (!hasChange && plan.blocked.length === 0) return state;
      if (!hasChange && plan.blocked.length > 0) {
        // Still return state but caller can inspect plan for warnings; no history entry needed
        return state;
      }
      return applyRippleDeletePlan(state, plan);
    }

    default: {
      const _exhaustive: never = command;
      return state;
    }
  }
}
