import {
  MouseEvent,
  TouchEvent,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useEngineFps, useEngineDispatch, useEngineSelector } from "../engine/engine-provider";
import { setPlayhead } from "../engine/commands";
import { requestTimelineSplit } from "./timeline-split-request";
import { selectClipAtPlayhead, selectNaturalEndMs, selectDuration } from "../engine/selectors";
import { msToPx, msToFrame } from "../engine/time-scale";
import { useTimelineSeekThrottle } from "./use-timeline-seek-throttle";
import { getToolCursor } from "../utils/cursors";
import { engineStore } from "../engine/engine-core";
import {
	beginNativeSeek,
	driveNativeTransport,
	finishNativeSeek,
	isNativeTransportDriving,
	noteNativeSeek,
} from "../player/native-transport-driver";
import { driveNativeAudio } from "../player/native-audio-driver";
import { noteUserSeekCommitted, livePlayheadRef } from "../player/live-playhead";
import { finishNativeSeekSession } from "../player/native-seek-session";
import { refreshNativePreviewNow } from "../player/native-preview-scrub";

interface PlayheadProps {
  scrollLeft: number;
  pixelsPerMs: number;
  overlayMode?: boolean;
}

const DRAG_THRESHOLD = 3; // pixels — radial distance before a mousedown becomes a drag
// The ruler height is CANONICAL and lives in `timeline-constants.ts`. This
// file used to carry its own copy (`RULER_H = 28`) which nothing read — a
// second declaration of one number is a second number the day one of them
// changes.
const CACHE_BAR_H = 4;

/**
 * Horizontal position of the playhead head, in px.
 *
 * The rounding matches the value the previous inline style produced, so moving
 * this to an imperative write is pixel-identical rather than a visual change.
 */
function headLeft(timeMs: number, pixelsPerMs: number): number {
  return Math.round(msToPx(timeMs, pixelsPerMs) * 100) / 100;
}

const Playhead = ({ scrollLeft, pixelsPerMs, overlayMode }: PlayheadProps) => {
  const playheadRef = useRef<HTMLDivElement>(null);
  const fps = useEngineFps();
  const engineDispatch = useEngineDispatch();
  const activeTool = useEngineSelector((state) => state.ui?.activeTool ?? "select");

  const isPlaying = useEngineSelector((state) => state.ui?.isPlaying ?? false);

  // NOTE: deliberately NO useCurrentPlayerFrame() here. The playhead's
  // position comes from the engine store; the earlier per-frame hook
  // re-rendered this element 30-60x/sec for a value it never actually used.
  //
  // The store subscription is equally deliberate, and equally NOT a
  // `useEnginePlayhead()` (Phase 2): this element's only per-tick output is a
  // `left` value, so the store now drives that style imperatively. Re-rendering
  // a React subtree 30x/sec to move one CSS property is pure reconciliation —
  // and it was one of the woken subscribers on every playback tick. The value
  // is the SAME store read the render used, so scrubbing, native clock ticks
  // and drag-release all land identically; nothing is sampled from a different
  // source.
  //
  // `pixelsPerMs` is read through a ref so the store subscription never
  // re-subscribes while the user zooms; `scrollLeft` only ever affects the
  // overlay offset, which the layout effect below re-applies.
  const pixelsPerMsRef = useRef(pixelsPerMs);
  pixelsPerMsRef.current = pixelsPerMs;

  // ── Drag state ──
  const [isDragging, setIsDragging] = useState(false);
  const [dragPosition, setDragPosition] = useState<number>(0);
  /** Set while React owns `left` (a drag in flight), so the store does not fight it. */
  const reactOwnsLeftRef = useRef(false);

	// Refs for the mousedown → mouseup lifecycle
	const dragStartRef = useRef({ x: 0, y: 0, startTimeMs: 0, startClientX: 0 });
	const hasMovedRef = useRef(false); // true once threshold is crossed
	const isMouseDownRef = useRef(false); // true only between playhead mousedown and mouseup
	const lastSeekMsRef = useRef(0); // latest drag target, for the release commit
	const activeToolRef = useRef(activeTool); // stable ref for global listeners

	// Keep ref in sync with latest render value
	useEffect(() => {
		activeToolRef.current = activeTool;
	}, [activeTool]);

	// ── Position ──
	// overlayMode lives in the right-side container (above the scroll), so its
	// left must compensate for scrollLeft to stay locked to the ruler.
	const overlayOffsetRef = useRef(overlayMode ? -scrollLeft : 0);
	overlayOffsetRef.current = overlayMode ? -scrollLeft : 0;

	/** Write `left` imperatively. Single owner of the property. */
	const applyLeft = useCallback((px: number) => {
		const el = playheadRef.current;
		if (el) el.style.left = `${px}px`;
	}, []);

	// Store → style. One direct subscription, no React commit per tick.
	useEffect(() => {
		const paint = () => {
			if (reactOwnsLeftRef.current) return;
			const ms = engineStore.getState().ui?.playheadTime ?? 0;
			applyLeft(headLeft(ms, pixelsPerMsRef.current) + overlayOffsetRef.current);
		};
		paint();
		return engineStore.subscribe(paint, {
			skipPlayhead: false,
			name: "Playhead.position",
		});
	}, [applyLeft]);

	// U1: while playing, sample the frame-accurate `livePlayheadRef` on every
	// animation frame instead of waiting for the ~10 Hz store mirror. This is
	// the same value the store eventually reflects, so the two agree; the rAF
	// loop just stops the playhead from visibly stepping.
	useEffect(() => {
		if (!isPlaying) return;
		let raf = 0;
		const loop = () => {
			if (!reactOwnsLeftRef.current) {
				const ms = livePlayheadRef.current;
				applyLeft(headLeft(ms, pixelsPerMsRef.current) + overlayOffsetRef.current);
			}
			raf = requestAnimationFrame(loop);
		};
		raf = requestAnimationFrame(loop);
		return () => cancelAnimationFrame(raf);
	}, [isPlaying, applyLeft]);

	// React → style, for everything the store does not own: a drag in flight and
	// a scroll/zoom change (the overlay offset moves the head without the
	// playhead changing).
	useLayoutEffect(() => {
		if (isDragging) {
			applyLeft(dragPosition + (overlayMode ? -scrollLeft : 0));
			return;
		}
		if (!reactOwnsLeftRef.current) {
			const ms = engineStore.getState().ui?.playheadTime ?? 0;
			applyLeft(headLeft(ms, pixelsPerMs) + (overlayMode ? -scrollLeft : 0));
		}
	}, [isDragging, dragPosition, overlayMode, scrollLeft, pixelsPerMs, applyLeft]);

	// ── Cursor ──
	const cursor = isDragging ? "grabbing" : "col-resize";

  const color = "#EF4444";

  // ── RAF-throttled store dispatch + video seek ──
  //
  // Native drag parity (P3): a playhead drag is a seek like any other, so it
  // drives BOTH native legs alongside the web player. Before this, dragging
  // moved only the web playhead: `timeline.transport` stayed `unreached`,
  // the native clock kept stale truth, and — with Native Preview ON — the
  // monitor kept showing the frame from the pre-drag position (or black)
  // because no native frame was ever requested for the new position.
  // Fire-and-forget: the drivers report failures themselves (Lock 7) and the
  // RAF callback must stay void. Off-shell both resolve null (no-ops).
	const throttledSeek = useTimelineSeekThrottle((newTimeMs: number) => {
		// The release commits synchronously and clears the mouse-down latch
		// first: a queued callback firing after release is stale and must not
		// issue a second seek that re-pauses a just-resumed transport.
		if (!isMouseDownRef.current) return;
		engineDispatch(setPlayhead(newTimeMs));
		void driveNativeTransport({ type: "seek", timeMs: newTimeMs, origin: "playheadDrag" })
			.catch((err) => console.warn("[playhead-drag] native transport seek failed", err));
		void driveNativeAudio({ type: "seek", timeMs: newTimeMs })
			.catch((err) => console.warn("[playhead-drag] native audio seek failed", err));
		noteNativeSeek();
	});

  // ── Tool-aware click action ──
  // Called on mouseup when the user clicked (didn't drag) on the playhead.
  const handlePlayheadClick = () => {
    const tool = activeToolRef.current;
    if (tool === "razor") {
      // Razor click at playhead → split the clip underneath
      const state = engineStore.getState();
      const clip = selectClipAtPlayhead(state);
      if (clip) {
        const playheadMs = state.ui?.playheadTime ?? 0;
        requestTimelineSplit(state, clip.id, playheadMs, engineDispatch);
      }
    } else {
      // Default tools: seek to the playhead's current position (already there)
      // No additional action needed — the playhead stays where it was mousedown'd.
    }
  };

  // ── Mouse down — start potential interaction ──
  const handleMouseDown = (
    e: MouseEvent<HTMLDivElement> | TouchEvent<HTMLDivElement>
  ) => {
    e.preventDefault();
    e.stopPropagation();
    e.nativeEvent.stopImmediatePropagation();

    const clientX = "touches" in e ? e.touches[0].clientX : e.clientX;
    const clientY = "touches" in e ? e.touches[0].clientY : e.clientY;
    // Read the same store value the style writer reads. A direct read (rather
    // than a render-scoped prop) is what lets this component drop its
    // per-tick React subscription: interaction reads happen on demand, not on
    // a 30Hz render.
    const currentTimeMs = engineStore.getState().ui?.playheadTime ?? 0;

    dragStartRef.current = {
      x: clientX,
      y: clientY,
      startTimeMs: currentTimeMs,
      startClientX: clientX,
    };
    hasMovedRef.current = false;
    isMouseDownRef.current = true;
    setDragPosition(msToPx(currentTimeMs, pixelsPerMs));
    // Don't set isDragging yet — wait for threshold to be crossed
  };

  // ── Global mouse/touch move + up listeners ──
  useEffect(() => {
    const handleMouseMove = (e: MouseEvent) => {
      if (!isMouseDownRef.current) return;
      const dx = e.clientX - dragStartRef.current.x;
      const dy = e.clientY - dragStartRef.current.y;

		// Check threshold (only before drag starts)
		if (!hasMovedRef.current) {
			if (Math.hypot(dx, dy) < DRAG_THRESHOLD) return;
			// Threshold crossed — start drag and capture whether playback
			// was active, so the release can resume exactly that state.
			hasMovedRef.current = true;
			// React owns `left` for the rest of the drag: the pointer is the
			// authority, and the store writer must not yank the head back to the
			// throttled playhead the drag is also dispatching.
			reactOwnsLeftRef.current = true;
			setIsDragging(true);
			beginNativeSeek();
			// Change body cursor to grabbing
			document.body.style.cursor = "grabbing";
		}

		// During drag: update position
		const deltaX = e.clientX - dragStartRef.current.startClientX;
		const newTimeMs = Math.min(Math.max(selectNaturalEndMs(engineStore.getState()), selectDuration(engineStore.getState())), Math.max(0, dragStartRef.current.startTimeMs + (deltaX / pixelsPerMs)));
		lastSeekMsRef.current = newTimeMs;
		setDragPosition(msToPx(newTimeMs, pixelsPerMs));
		throttledSeek(newTimeMs);
	};

    const handleTouchMove = (e: TouchEvent) => {
      if (!isMouseDownRef.current) return;
      const dx = e.touches[0].clientX - dragStartRef.current.x;
      const dy = e.touches[0].clientY - dragStartRef.current.y;

		if (!hasMovedRef.current) {
			if (Math.hypot(dx, dy) < DRAG_THRESHOLD) return;
			hasMovedRef.current = true;
			reactOwnsLeftRef.current = true;
			setIsDragging(true);
			beginNativeSeek();
			document.body.style.cursor = "grabbing";
		}

		const deltaX = e.touches[0].clientX - dragStartRef.current.startClientX;
		const newTimeMs = Math.min(Math.max(selectNaturalEndMs(engineStore.getState()), selectDuration(engineStore.getState())), Math.max(0, dragStartRef.current.startTimeMs + (deltaX / pixelsPerMs)));
		lastSeekMsRef.current = newTimeMs;
		setDragPosition(msToPx(newTimeMs, pixelsPerMs));
		throttledSeek(newTimeMs);
	};

		const handleUp = () => {
			const wasInteracting = isMouseDownRef.current;
			isMouseDownRef.current = false;
			if (hasMovedRef.current) {
				// Drag ended — restore body cursor based on active tool
				const tool = activeToolRef.current;
				document.body.style.cursor = getToolCursor(tool);
				// Land the exact final position: the RAF throttle may have
				// dropped the last move, so commit synchronously on every leg
				// (web player, store, native transport, native audio).
			const finalMs = lastSeekMsRef.current;
			// The user commit wins for a settle window: stale native clock writes
			// flushed in the next moments cannot pull the playhead back.
			noteUserSeekCommitted();
			engineDispatch(setPlayhead(finalMs));
			void driveNativeTransport({ type: "seek", timeMs: finalMs, origin: "playheadDrag" });
			void driveNativeAudio({ type: "seek", timeMs: finalMs });
				const { resume } = finishNativeSeek();
				if (resume && isNativeTransportDriving()) {
					// The drag began during playback: the seeks above paused
					// the native transport by design, so resume it (and the
					// sink) from the drop position. The web player never
					// stopped, so only the native legs need the resume.
					void driveNativeTransport({ type: "play" });
					void driveNativeAudio({ type: "play" });
				} else {
					// Paused drag: request the exact drop frame. No-op unless
					// Native Preview is on and installed. PLAY-001: pass the
					// committed drop position explicitly — the live playhead
					// ref still lags until the seek response above lands.
					refreshNativePreviewNow({ timeMs: finalMs });
				}
		} else if (wasInteracting) {
			// Click (no drag) on the playhead — route to tool-aware action
			handlePlayheadClick();
		}
		// Hand `left` back to the store writer. The release above dispatched
		// `setPlayhead(finalMs)`, so the store already holds the final position
		// and the imperative writer repaints from it on the next tick.
		reactOwnsLeftRef.current = false;
		setIsDragging(false);
		hasMovedRef.current = false;
		};

    // Always attach listeners so we can detect threshold crossing and handle mouseup
    document.addEventListener("mousemove", handleMouseMove as any);
    document.addEventListener("mouseup", handleUp);
    document.addEventListener("touchmove", handleTouchMove as any);
    document.addEventListener("touchend", handleUp);
    document.addEventListener("touchcancel", handleUp);

    return () => {
      document.removeEventListener("mousemove", handleMouseMove as any);
      document.removeEventListener("mouseup", handleUp);
      document.removeEventListener("touchmove", handleTouchMove as any);
      document.removeEventListener("touchend", handleUp);
      document.removeEventListener("touchcancel", handleUp);
      // An unmount mid-drag must release the module-global seek session,
      // otherwise the transport stays suppressed app-wide forever (the
      // monitor freezes with no recovery short of a reload).
      isMouseDownRef.current = false;
      if (hasMovedRef.current) {
        const tool = activeToolRef.current;
        document.body.style.cursor = getToolCursor(tool);
        finishNativeSeekSession();
      }
      // Also release when a session exists but the component never got a
      // move event (e.g. pointercancel between begin and first move).
      finishNativeSeekSession();
      hasMovedRef.current = false;
      reactOwnsLeftRef.current = false;
      setIsDragging(false);
    };
  }, [pixelsPerMs, engineDispatch, throttledSeek]);

  // overlayMode: single continuous playhead — head sits on the time scale,
  // line runs through the entire track canvas (ruler boundary → bottom).
  //
  // `left` is NOT in the style object. It is owned by `applyLeft` (the store
  // writer, plus the drag/scroll layout effect). Declaring it here would make
  // React re-assert a stale value on every unrelated re-render and undo the
  // imperative write — the two would fight, and the per-tick render this change
  // exists to remove would come straight back.
  if (overlayMode) {
    return (
      <div
        ref={playheadRef}
        onMouseDown={handleMouseDown}
        onTouchStart={handleMouseDown}
        onClick={(e) => e.stopPropagation()}
        onDragStart={(e) => e.preventDefault()}
        id="playhead"
        className="absolute z-50 pointer-events-auto"
        style={{
          top: 0,
          bottom: 0,
          width: "14px",
          cursor,
          transform: "translateX(-6px)",
        }}
      >
        {/* head diamond — sits on the ruler time scale, above the line */}
        <div
          className="absolute left-1/2 -translate-x-1/2 z-10"
          style={{
            top: 0,
            width: 12,
            height: 10,
            backgroundColor: color,
            clipPath: "polygon(50% 100%, 0 0, 100% 0)",
            boxShadow: "0 1px 6px rgba(239,68,68,0.5)",
          }}
        />
        {/* line — continuous from the very top (above ruler) through the entire track workspace */}
        <div
          className="absolute left-1/2 -translate-x-1/2 w-px"
          style={{
            top: 0,
            bottom: 0,
            backgroundColor: color,
            boxShadow: "none",
          }}
        />
        {/* full-height invisible grab area */}
        <div className="absolute inset-0" style={{ cursor }} />
      </div>
    );
  }

  return (
    <div
      ref={playheadRef}
      onMouseDown={handleMouseDown}
      onTouchStart={handleMouseDown}
      onClick={(e) => e.stopPropagation()}
      onDragStart={(e) => e.preventDefault()}
      id="playhead"
      className="absolute top-0 bottom-0 z-50"
      style={{
        width: "14px",
        cursor,
        transform: "translateX(-6px)",
      }}
    >
      <div
        className="w-px h-full mx-auto"
        style={{ backgroundColor: color, boxShadow: "none" }}
      />
    </div>
  );
};

export default Playhead;
