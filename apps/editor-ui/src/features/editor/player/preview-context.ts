import { nativeSurfaceStatusSnapshot } from "./native-preview-surface-host";
/**
 * player/preview-context.ts
 *
 * The canvas's frame-admission gate. A frame is painted only when it belongs
 * to the currently authorized preview context and is still valid — never
 * merely because it arrived.
 *
 * Authority comes from the real attachment contract
 * (`octavius_preview_attach_stream`), NOT from `octavius://preview-frame`,
 * which is stale documentation and is not emitted by the native shell.
 */

export const ORPV_VERSION = 2;
export const ORPV_HEADER_LEN = 72;

export const PreviewContextKind = {
  Live: 1,
  PausedStill: 2,
  CachedPreview: 3,
  HistoricalVcs: 4,
  SourceLive: 5,
} as const;

export function isKnownContextKind(value: number): boolean {
  return (
    value === PreviewContextKind.Live ||
    value === PreviewContextKind.PausedStill ||
    value === PreviewContextKind.CachedPreview ||
    value === PreviewContextKind.HistoricalVcs ||
    value === PreviewContextKind.SourceLive
  );
}

/**
 * Which monitor a binding/frame belongs to. Admission authority is kept
 * per key, so the Source Monitor can never overwrite (or be overwritten
 * by) the Program Monitor's active context. Default "program" preserves
 * every pre-existing call site and behavior.
 */
export type MonitorBindingKey = "program" | "source";

/** Returned by `octavius_preview_attach_stream`; the only authority channel. */
export interface PreviewStreamBinding {
  version: number;
  context_kind: number;
  context_id: number;
  generation: number;
  revision: number;
  /** Immutable timebase of `frame_index` for this context revision. */
  timebase_num: number;
  timebase_den: number;
}

/** Identity parsed from an ORPV v2 header. `frame_index` stays opaque. */
export interface FrameIdentity {
  kind: number;
  context_id: number;
  generation: number;
  revision: number;
  /** Monotonic for the whole attachment, INCLUDING across generations. */
  sequence: number;
  timestamp_us: number;
  frame_index: number;
}

interface ActiveContext {
  kind: number;
  id: number;
  binding: PreviewStreamBinding | null;
  /**
   * Producer roles allowed for this attachment. A live attachment owns all
   * three live-side producers; a historical VCS session owns only its own.
   * Crucially, authorization is scoped by context_id (the attachment), so a
   * PausedStill from the live attachment is admitted while a HistoricalVcs
   * frame from a different session is not.
   */
  allowedKinds: ReadonlySet<number>;
}

const LIVE_PRODUCERS: ReadonlySet<number> = new Set([
  PreviewContextKind.Live,
  PreviewContextKind.PausedStill,
  PreviewContextKind.CachedPreview,
]);
const HISTORICAL_PRODUCERS: ReadonlySet<number> = new Set([
  PreviewContextKind.HistoricalVcs,
]);
const SOURCE_PRODUCERS: ReadonlySet<number> = new Set([
  PreviewContextKind.SourceLive,
]);

interface Observed {
  generation: number;
  revision: number;
  last_sequence: number;
}

interface BindingSlot {
  active: ActiveContext | null;
  observed: Observed | null;
  /** Kept across a historical preview so Exit Preview can restore authority. */
  liveBinding: PreviewStreamBinding | null;
  liveObserved: Observed | null;
  /**
   * Transition fence: generation captured at a pause/seek intent. Frames at
   * or below this generation are obsolete until a frame from a newer
   * generation presents. Cleared by that presentation.
   */
  fenceGeneration: number | null;
}

function freshSlot(): BindingSlot {
  return { active: null, observed: null, liveBinding: null, liveObserved: null, fenceGeneration: null };
}

const slots = new Map<MonitorBindingKey, BindingSlot>([
  ["program", freshSlot()],
]);

function slotFor(key: MonitorBindingKey): BindingSlot {
  let slot = slots.get(key);
  if (!slot) {
    slot = freshSlot();
    slots.set(key, slot);
  }
  return slot;
}

/** Install the authority returned by a successful stream attachment. */
export function setActiveBinding(
  binding: PreviewStreamBinding,
  key: MonitorBindingKey = "program",
): void {
  const slot = slotFor(key);
  if (binding.version !== ORPV_VERSION || !isKnownContextKind(binding.context_kind)) {
    slot.active = null;
    slot.observed = null;
    slot.fenceGeneration = null;
    return;
  }
  slot.active = {
    kind: binding.context_kind,
    id: binding.context_id,
    binding,
    allowedKinds:
      binding.context_kind === PreviewContextKind.SourceLive
        ? SOURCE_PRODUCERS
        : LIVE_PRODUCERS,
  };
  if (binding.context_kind === PreviewContextKind.Live) {
    slot.liveBinding = binding;
    slot.liveObserved = null;
  }
  slot.observed = {
    generation: binding.generation,
    revision: binding.revision,
    last_sequence: 0,
  };
  slot.fenceGeneration = null;
}

/** Switch authority to a historical VCS session (used by the next change). */
export function setHistoricalPreviewContext(contextId: number): void {
  // Historical preview is a Program Monitor concept: pinned to the program slot.
  const slot = slotFor("program");
  // Preserve the live gate state so Exit cannot admit queued pre-history frames.
  if (slot.active?.binding) slot.liveObserved = slot.observed;
  slot.active = {
    kind: PreviewContextKind.HistoricalVcs,
    id: contextId,
    binding: null,
    allowedKinds: HISTORICAL_PRODUCERS,
  };
  // A fresh session starts its own generation/revision/sequence domains.
  slot.observed = { generation: 0, revision: 0, last_sequence: 0 };
  slot.fenceGeneration = null;
}

/** Restore the live context after a historical preview exits. */
/** Detach invalidates all frame authority until a new attach binding arrives. */
export function clearPreviewAuthority(key: MonitorBindingKey = "program"): void {
  const slot = slotFor(key);
  slot.active = null;
  slot.observed = null;
  slot.liveBinding = null;
  slot.liveObserved = null;
  slot.fenceGeneration = null;
}

export function exitHistoricalPreviewContext(): void {
  const slot = slotFor("program");
  if (slot.liveBinding) {
    // `setActiveBinding` resets liveObserved, so capture it first.
    const saved = slot.liveObserved;
    setActiveBinding(slot.liveBinding);
    // Restore the last admitted live sequence, not zero: queued frames from
    // before the preview are older than that sequence and stay rejected.
    if (saved) slot.observed = { ...saved };
  } else {
    slot.active = null;
    slot.observed = null;
  }
}

export function activePreviewContext(
  key: MonitorBindingKey = "program",
): Readonly<ActiveContext> | null {
  return slotFor(key).active;
}

/**
 * Admission rule. Generation and revision are compared ONLY inside the
 * active context; a historical session starting at generation 1 is not stale
 * because a live session happens to be at generation 12.
 *
 * Revision changes do not reset sequence — sequence is monotonic for the
 * whole attachment. A frame from an older content revision is rejected even
 * if its sequence is newer; a frame from a newer revision is admitted only
 * once it also passes generation and sequence ordering.
 */
export function evaluateFrame(
  identity: FrameIdentity,
  key: MonitorBindingKey = "program",
): boolean {
  const slot = slotFor(key);
  const active = slot.active;
  const observed = slot.observed;
  if (!active || !observed) return false;
  if (!isKnownContextKind(identity.kind)) return false;
  if (!active.allowedKinds.has(identity.kind) || identity.context_id !== active.id) return false;
  if (identity.revision < observed.revision) return false;
  if (identity.generation < observed.generation) return false;
  if (slot.fenceGeneration !== null && identity.generation <= slot.fenceGeneration) return false;
  if (identity.sequence <= observed.last_sequence) return false;
  return true;
}

/**
 * Arm the transition fence at the currently observed generation. Called on
 * pause/seek intents: frames rendered before the transition carry generation
 * at or below the fence and must not present after it, even while the
 * observed generation still equals theirs. The first presented frame from a
 * newer generation clears the fence; consecutive frames within one
 * generation keep passing while no fence is armed.
 */
export function fenceObsoleteGeneration(key: MonitorBindingKey = "program"): void {
  const slot = slotFor(key);
  slot.fenceGeneration = slot.observed?.generation ?? null;
}

/** Called only after a successful canvas upload. */
/** Current admitted identity for identity-aware diagnostics and analysis. */
export function getObservedPreviewIdentity(
  key: MonitorBindingKey = "program",
): {
  contextId: number;
  kind: number;
  generation: number;
  revision: number;
  sequence: number;
} | null {
  const slot = slotFor(key);
  const active = slot.active;
  const observed = slot.observed;
  if (!active || !observed) return null;
  return {
    contextId: active.id,
    kind: active.kind,
    generation: observed.generation,
    revision: observed.revision,
    sequence: observed.last_sequence,
  };
}

/** Readback may come from the native surface, which has no ORPV paint event.
 * Native validates its current epoch before returning pixels. This gate also
 * rejects a retired binding and any pending transition fence.
 */
export function acceptsProgramReadback(identity: {
  context_id: number; context_kind: number; generation: number; revision: number;
}): boolean {
  // Native surface readbacks are validated against the current project and
  // generation by the shell. They have no stream attachment binding.
  if (nativeSurfaceStatusSnapshot().active) {
    return identity.context_kind === PreviewContextKind.Live
      || identity.context_kind === PreviewContextKind.PausedStill;
  }
  const slot = slotFor("program");
  if (!slot.active || !slot.observed || slot.active.kind !== PreviewContextKind.Live) return false;
  return identity.context_id === slot.active.id &&
    (identity.context_kind === PreviewContextKind.Live || identity.context_kind === PreviewContextKind.PausedStill) &&
    (identity.generation > slot.observed.generation ||
      (identity.generation === slot.observed.generation && identity.revision >= slot.observed.revision)) &&
    (slot.fenceGeneration === null || identity.generation > slot.fenceGeneration);
}

export function noteFramePresented(
  identity: FrameIdentity,
  key: MonitorBindingKey = "program",
): void {
  const slot = slotFor(key);
  const observed = slot.observed;
  if (!observed) return;
  observed.generation = Math.max(observed.generation, identity.generation);
  observed.revision = Math.max(observed.revision, identity.revision);
  observed.last_sequence = identity.sequence;
  if (slot.fenceGeneration !== null && identity.generation > slot.fenceGeneration) {
    slot.fenceGeneration = null;
  }
}
