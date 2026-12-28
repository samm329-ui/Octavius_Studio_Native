import { useSyncExternalStore, type PointerEvent as ReactPointerEvent } from "react";
import type { MediaDragPayload } from "@/components/shared/media-drop-contract";
import { PREVIEW_TRACK_ID, PUSH_ZONE_HALF_PX } from "../timeline/new-track-drop-resolver";
import { isNativeShell } from "../bridge/native-event-bridge";

export type { MediaDragPayload };

export const MEDIA_POINTER_ACTIVATION_PX = 6;
export const TIMELINE_DROP_SELECTOR = "[data-timeline]";
export const TRACK_LANE_SELECTOR = "[data-track-id]";

export type MediaPointerStatus = "idle" | "pending" | "active";
export type MediaPointerSource = "project" | "menu" | "unknown";
export type MediaPointerZone = "timeline" | null;

export interface MediaPointerDropHit {
  zone: MediaPointerZone;
  trackId: string | null;
  x: number;
  y: number;
}

export interface MediaPointerSnapshot {
  status: MediaPointerStatus;
  payload: MediaDragPayload | null;
  source: MediaPointerSource;
  pointerId: number | null;
  startX: number;
  startY: number;
  x: number;
  y: number;
}

export interface MediaPointerDropTarget {
  id: string;
  kind: Exclude<MediaPointerZone, null>;
  canAccept: (payload: MediaDragPayload) => boolean;
  onHover: (hit: MediaPointerDropHit, payload: MediaDragPayload) => void;
  onLeave: (payload: MediaDragPayload) => void;
  onDrop: (hit: MediaPointerDropHit, payload: MediaDragPayload) => void;
}

type Listener = () => void;
type FromPoint = (x: number, y: number) => Element | null;

const IDLE_SNAPSHOT: MediaPointerSnapshot = {
  status: "idle",
  payload: null,
  source: "unknown",
  pointerId: null,
  startX: 0,
  startY: 0,
  x: 0,
  y: 0,
};

function dragDistance(startX: number, startY: number, x: number, y: number): number {
  return Math.hypot(x - startX, y - startY);
}

class PointerMediaDragSession {
  private snapshot: MediaPointerSnapshot = IDLE_SNAPSHOT;
  private listeners = new Set<Listener>();
  private targets = new Map<string, MediaPointerDropTarget>();
  private activeTargetId: string | null = null;
  private fromPoint: FromPoint | null = null;

  subscribe = (listener: Listener): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getSnapshot = (): MediaPointerSnapshot => this.snapshot;

  setFromPointResolver(resolver: FromPoint | null): void {
    this.fromPoint = resolver;
  }

  registerTarget(target: MediaPointerDropTarget): () => void {
    this.targets.set(target.id, target);
    return () => {
      if (this.activeTargetId === target.id) {
        this.activeTargetId = null;
      }
      this.targets.delete(target.id);
    };
  }

  begin(
    payload: MediaDragPayload,
    options: { source?: MediaPointerSource; pointerId?: number | null; x?: number; y?: number } = {},
  ): void {
    const x = options.x ?? 0;
    const y = options.y ?? 0;
    this.activeTargetId = null;
    // Desktop companions reference the original native asset. Pre-decoding
    // the whole file in Web Audio here wastes memory and competes with playback.
    if (!isNativeShell()) void (async () => {
      try {
        const { prewarmSplit } = await import("@/features/editor/utils/media-extraction");
        const { preferredMediaSrc } = await import("@/features/editor/bridge/native-asset-url");
        const fileType = String(payload.type ?? payload.fileType ?? payload.mediaType ?? "");
        if (fileType.toLowerCase() !== "video") return;
        const rawNative = payload.nativePath ?? payload.details?.nativePath ?? null;
        const rawSrc = payload.src ?? payload.details?.src ?? "";
        const url = preferredMediaSrc({
          nativePath: typeof rawNative === "string" ? rawNative : null,
          objectUrl: String(rawSrc ?? ""),
        });
        if (url) prewarmSplit(url);
      } catch {
        // best-effort only
      }
    })();
    this.snapshot = {
      status: "pending",
      payload,
      source: options.source ?? "unknown",
      pointerId: options.pointerId ?? null,
      startX: x,
      startY: y,
      x,
      y,
    };
    this.notify();
  }

  move(x: number, y: number): void {
    if (this.snapshot.status === "idle" || !this.snapshot.payload) {
      return;
    }
    if (this.snapshot.status === "pending") {
      if (dragDistance(this.snapshot.startX, this.snapshot.startY, x, y) < MEDIA_POINTER_ACTIVATION_PX) {
        return;
      }
      this.snapshot = { ...this.snapshot, status: "active", x, y };
    } else {
      this.snapshot = { ...this.snapshot, x, y };
    }
    this.notify();
    this.updateHover(x, y);
  }

  complete(x: number, y: number): void {
    const session = this.snapshot;
    if (session.status !== "active" || !session.payload) {
      this.reset();
      return;
    }
    this.snapshot = { ...session, x, y };
    const hit = this.resolveHit(x, y);
    const target = hit.zone === "timeline" ? this.targetForZone(hit.zone) : undefined;
    if (target && target.canAccept(session.payload)) {
      target.onDrop(hit, session.payload);
    }
    this.reset();
  }

  cancel(): void {
    if (this.snapshot.status === "idle") {
      return;
    }
    const payload = this.snapshot.payload;
    const activeTarget = this.activeTargetId ? this.targets.get(this.activeTargetId) : undefined;
    if (payload && activeTarget) {
      activeTarget.onLeave(payload);
    }
    this.reset();
  }

  private reset(): void {
    this.snapshot = IDLE_SNAPSHOT;
    this.activeTargetId = null;
    this.notify();
  }

  private notify(): void {
    for (const listener of this.listeners) {
      listener();
    }
  }

  private targetForZone(zone: Exclude<MediaPointerZone, null>): MediaPointerDropTarget | undefined {
    for (const target of this.targets.values()) {
      if (target.kind === zone) {
        return target;
      }
    }
    return undefined;
  }

  private updateHover(x: number, y: number): void {
    const payload = this.snapshot.payload;
    if (!payload) {
      return;
    }
    const hit = this.resolveHit(x, y);
    const target = hit.zone === "timeline" ? this.targetForZone(hit.zone) : undefined;
    const targetId = target && target.canAccept(payload) ? target.id : null;
    const previous = this.activeTargetId ? this.targets.get(this.activeTargetId) : undefined;
    if (previous && previous.id !== targetId && payload) {
      previous.onLeave(payload);
    }
    this.activeTargetId = targetId;
    if (target && targetId) {
      target.onHover(hit, payload);
    }
  }

  resolveHit(x: number, y: number): MediaPointerDropHit {
    const element = this.elementFromPoint(x, y);
    const timeline = element?.closest?.(TIMELINE_DROP_SELECTOR) ?? null;
    if (!timeline) {
      // PRA-05 D1: the intentional new-video-track band lies strictly
      // ABOVE the lane stack — for a topmost video group that is the
      // ruler row above the scrollport (`relativeY ∈ [top − 28, top)`).
      // Extend the timeline zone over that external band (same width as
      // PUSH_ZONE_HALF_PX) so the gesture can arm AND commit through the
      // one authoritative resolver; no lane is involved, so no existing
      // lane interior can be captured by this extension.
      if (typeof document !== "undefined" && typeof document.querySelector === "function") {
        const timelineEl = document.querySelector(TIMELINE_DROP_SELECTOR) as HTMLElement | null;
        const rect = timelineEl?.getBoundingClientRect?.();
        if (
          rect &&
          x >= rect.left &&
          x <= rect.right &&
          y >= rect.top - PUSH_ZONE_HALF_PX &&
          y < rect.top
        ) {
          return { zone: "timeline", trackId: null, x, y };
        }
      }
      return { zone: null, trackId: null, x, y };
    }
    const lane = element?.closest?.(TRACK_LANE_SELECTOR) ?? null;
    if (lane) {
      return {
        zone: "timeline",
        trackId: lane?.getAttribute?.("data-track-id") ?? null,
        x,
        y,
      };
    }
    // The new-track ghost lane has no data-track-id (it is not a real track
    // until committed). Dropping onto it must commit the preview lane — it
    // is the only drop interpretation that produces the track. Without
    // this, pointer drags can never land on the ghost.
    const ghost = element?.closest?.("[data-preview-track]") ?? null;
    if (ghost) {
      return { zone: "timeline", trackId: PREVIEW_TRACK_ID, x, y };
    }
    return { zone: "timeline", trackId: null, x, y };
  }

  private elementFromPoint(x: number, y: number): Element | null {
    if (this.fromPoint) {
      return this.fromPoint(x, y);
    }
    if (typeof document === "undefined" || typeof document.elementFromPoint !== "function") {
      return null;
    }
    return document.elementFromPoint(x, y);
  }
}

export const pointerMediaDragSession = new PointerMediaDragSession();

export function usePointerMediaDrag(): MediaPointerSnapshot {
  return useSyncExternalStore(
    pointerMediaDragSession.subscribe,
    pointerMediaDragSession.getSnapshot,
    pointerMediaDragSession.getSnapshot,
  );
}

export function beginPointerMediaDrag(
  event: ReactPointerEvent,
  payload: MediaDragPayload | null,
  source: MediaPointerSource = "unknown",
): boolean {
  if (!payload) {
    return false;
  }
  if (event.pointerType === "mouse" && event.button !== 0) {
    return false;
  }
  if (isInteractiveDragOrigin(event.target)) {
    return false;
  }
  pointerMediaDragSession.begin(payload, {
    source,
    pointerId: event.pointerId,
    x: event.clientX,
    y: event.clientY,
  });
  try {
    event.currentTarget.setPointerCapture(event.pointerId);
  } catch {
    pointerMediaDragSession.cancel();
    return false;
  }
  return true;
}

export function isInteractiveDragOrigin(target: EventTarget | null): boolean {
  const element = target as HTMLElement | null;
  return Boolean(
    element?.closest?.('button, a, input, textarea, select, [contenteditable="true"], [data-no-media-drag]'),
  );
}
