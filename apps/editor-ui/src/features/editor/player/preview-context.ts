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
} as const;

export function isKnownContextKind(value: number): boolean {
  return (
    value === PreviewContextKind.Live ||
    value === PreviewContextKind.PausedStill ||
    value === PreviewContextKind.CachedPreview ||
    value === PreviewContextKind.HistoricalVcs
  );
}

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

interface Observed {
  generation: number;
  revision: number;
  last_sequence: number;
}

let active: ActiveContext | null = null;
let observed: Observed | null = null;
/** Kept across a historical preview so Exit Preview can restore authority. */
let liveBinding: PreviewStreamBinding | null = null;
let liveObserved: Observed | null = null;

/** Install the authority returned by a successful stream attachment. */
export function setActiveBinding(binding: PreviewStreamBinding): void {
  if (binding.version !== ORPV_VERSION || !isKnownContextKind(binding.context_kind)) {
    active = null;
    observed = null;
    return;
  }
  active = {
    kind: binding.context_kind,
    id: binding.context_id,
    binding,
    allowedKinds: LIVE_PRODUCERS,
  };
  if (binding.context_kind === PreviewContextKind.Live) {
    liveBinding = binding;
    liveObserved = null;
  }
  observed = {
    generation: binding.generation,
    revision: binding.revision,
    last_sequence: 0,
  };
}

/** Switch authority to a historical VCS session (used by the next change). */
export function setHistoricalPreviewContext(contextId: number): void {
  // Preserve the live gate state so Exit cannot admit queued pre-history frames.
  if (active?.binding) liveObserved = observed;
  active = {
    kind: PreviewContextKind.HistoricalVcs,
    id: contextId,
    binding: null,
    allowedKinds: HISTORICAL_PRODUCERS,
  };
  // A fresh session starts its own generation/revision/sequence domains.
  observed = { generation: 0, revision: 0, last_sequence: 0 };
}

/** Restore the live context after a historical preview exits. */
/** Detach invalidates all frame authority until a new attach binding arrives. */
export function clearPreviewAuthority(): void {
  active = null;
  observed = null;
  liveBinding = null;
  liveObserved = null;
}

export function exitHistoricalPreviewContext(): void {
  if (liveBinding) {
    // `setActiveBinding` resets liveObserved, so capture it first.
    const saved = liveObserved;
    setActiveBinding(liveBinding);
    // Restore the last admitted live sequence, not zero: queued frames from
    // before the preview are older than that sequence and stay rejected.
    if (saved) observed = { ...saved };
  } else {
    active = null;
    observed = null;
  }
}

export function activePreviewContext(): Readonly<ActiveContext> | null {
  return active;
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
export function evaluateFrame(identity: FrameIdentity): boolean {
  if (!active || !observed) return false;
  if (!isKnownContextKind(identity.kind)) return false;
  if (!active.allowedKinds.has(identity.kind) || identity.context_id !== active.id) return false;
  if (identity.revision < observed.revision) return false;
  if (identity.generation < observed.generation) return false;
  if (identity.sequence <= observed.last_sequence) return false;
  return true;
}

/** Called only after a successful canvas upload. */
/** Current admitted identity for identity-aware diagnostics and analysis. */
export function getObservedPreviewIdentity(): {
  contextId: number;
  kind: number;
  generation: number;
  revision: number;
  sequence: number;
} | null {
  if (!active || !observed) return null;
  return {
    contextId: active.id,
    kind: active.kind,
    generation: observed.generation,
    revision: observed.revision,
    sequence: observed.last_sequence,
  };
}

export function noteFramePresented(identity: FrameIdentity): void {
  if (!observed) return;
  observed.generation = Math.max(observed.generation, identity.generation);
  observed.revision = Math.max(observed.revision, identity.revision);
  observed.last_sequence = identity.sequence;
}
