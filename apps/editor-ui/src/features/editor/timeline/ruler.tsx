import { useEffect, useRef, useState, type ReactNode, useCallback } from "react";
import { useEngineSelector, useEngineDispatch } from "../engine/engine-provider";
import { selectDuration, selectNaturalEndMs, selectFps } from "../engine/selectors";
import { formatTimecode } from "../utils/time";
import { zoomToPixelsPerMs, pxToMs } from "../engine/time-scale";
import { setPlayhead } from "../engine/commands";
import {
	beginNativeSeek,
	driveNativeTransport,
	finishNativeSeek,
	isNativeTransportDriving,
	noteNativeSeek,
	type NativeSeekOrigin,
} from "../player/native-transport-driver";
import { driveNativeAudio } from "../player/native-audio-driver";
import { pvLog } from "../bridge/preview-diag";
import { useRafThrottle } from "../hooks/use-raf-throttle";
import { noteUserSeekCommitted } from "../player/live-playhead";
import {
	TIMELINE_RULER_HEIGHT,
	timelineRulerHeight,
} from "./timeline-constants";

interface RulerProps {
  scrollLeft?: number;
  trackLabelWidth?: number;
  visible?: boolean;
  children?: ReactNode;
  scrollContainerRef?: React.RefObject<HTMLElement | null>;
}

// The ruler height is CANONICAL and shared - see timeline-constants.ts.
// It used to be declared here AND (unused) in playhead.tsx.

// Nice-interval ladder in seconds — every value *100 is integer for exact modulo
const LADDER: number[] = [0.01, 0.02, 0.05, 0.1, 0.25, 0.5, 1, 2, 5, 10, 15, 30, 60];

function pickInterval(pps: number, minPx: number): number {
  for (const iv of LADDER) {
    if (iv * pps >= minPx) return iv;
  }
  return LADDER[LADDER.length - 1];
}

const Ruler = ({
  scrollLeft = 0,
  trackLabelWidth = 140,
  visible = true,
  children,
  scrollContainerRef,
}: RulerProps) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [dimensions, setDimensions] = useState({ width: 0, height: TIMELINE_RULER_HEIGHT });

  const engineDispatch = useEngineDispatch();
  const sequenceDuration = useEngineSelector(selectDuration);
  const naturalEndMs = useEngineSelector(selectNaturalEndMs);
  const fpsRaw = useEngineSelector(selectFps);
  const sequenceFps = fpsRaw > 0 && Number.isFinite(fpsRaw) ? fpsRaw : 30;
  const zoomState = useEngineSelector((state) => state.ui?.zoom ?? 0.1);
  const markIn = useEngineSelector((s) => s.ui?.markIn ?? null);
  const markOut = useEngineSelector((s) => s.ui?.markOut ?? null);

  const zoom = zoomState > 0 ? zoomState : 0.1;
  const pixelsPerMs = zoomToPixelsPerMs(zoom);
  const pixelsPerSecond = pixelsPerMs * 1000;

  // rAF coalescing for scroll — read actual scrollLeft, not React state
  const rafIdRef = useRef<number | null>(null);
  const lastDrawScrollLeftRef = useRef<number>(scrollLeft);
  const dprRef = useRef<number>(1);
  const lastWRef = useRef<number>(0);
  const lastHRef = useRef<number>(0);

  useEffect(() => {
    const updateDimensions = () => {
      if (containerRef.current) {
        const rect = containerRef.current.getBoundingClientRect();
        setDimensions({ width: rect.width, height: TIMELINE_RULER_HEIGHT });
      }
    };

    updateDimensions();
    const resizeObserver = new ResizeObserver(updateDimensions);
    if (containerRef.current) {
      resizeObserver.observe(containerRef.current);
    }

    return () => resizeObserver.disconnect();
  }, []);

  const draw = useCallback(
    (scrollLeftVal: number) => {
      const canvas = canvasRef.current;
      if (!canvas) return;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;

      const dpr = window.devicePixelRatio || 1;
      const canvasWidth = Math.max(dimensions.width - trackLabelWidth, 100);
      const canvasHeight = TIMELINE_RULER_HEIGHT;

      // Only recreate bitmap when size or DPR actually changed — scrolling must not reallocate
      const needResize = lastWRef.current !== canvasWidth || lastHRef.current !== canvasHeight || dprRef.current !== dpr;
      if (needResize) {
        canvas.width = canvasWidth * dpr;
        canvas.height = canvasHeight * dpr;
        canvas.style.width = `${canvasWidth}px`;
        canvas.style.height = `${canvasHeight}px`;
        lastWRef.current = canvasWidth;
        lastHRef.current = canvasHeight;
        dprRef.current = dpr;
      }
      // Always reset transform to DPR scale (width assignment already did, but for clearRect path we need it)
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, canvasWidth, canvasHeight);

      // --- Nice-interval selection — guarantees min pixel spacing ---
      const minorInterval = pickInterval(pixelsPerSecond, 7);
      const labelInterval = pickInterval(pixelsPerSecond, 72);
      // medium is the smallest interval >=20px that sits strictly between minor and label
      let mediumInterval: number | null = null;
      for (const iv of LADDER) {
        if (iv <= minorInterval) continue;
        if (iv >= labelInterval) break;
        if (iv * pixelsPerSecond >= 18) {
          mediumInterval = iv;
          break;
        }
      }

      const startSec = Math.max(0, scrollLeftVal / pixelsPerSecond);
      const endSec = (scrollLeftVal + canvasWidth) / pixelsPerSecond;

      // Work in integer hundredths to avoid floating modulo drift — all ladder values *100 are integers
      const toHund = (s: number) => Math.round(s * 100);
      const minorHund = toHund(minorInterval);
      const labelHund = toHund(labelInterval);
      const mediumHund = mediumInterval !== null ? toHund(mediumInterval) : null;

      const startHund = Math.ceil((toHund(startSec) / minorHund)) * minorHund;
      const endHund = Math.ceil(toHund(endSec) / minorHund) * minorHund;

      const LABEL_Y = 2;
      const MAJOR_TOP = 14;
      const MEDIUM_TOP = 18;
      const MINOR_TOP = 21;

      for (let h = startHund; h <= endHund; h += minorHund) {
        const seconds = h / 100;
        const x = seconds * pixelsPerSecond - scrollLeftVal;
        // Skip ticks just outside viewport by <0.5px to avoid edge aliasing — keep clip
        if (x < -1 || x > canvasWidth + 1) continue;

        const isLabel = h % labelHund === 0;
        const isMedium = !isLabel && mediumHund !== null && h % mediumHund === 0;

        // Quantize x to device pixel to avoid sub-pixel alpha accumulation
        const qx = Math.round(x) + 0.5;

        if (isLabel) {
          const label = formatTimecode(seconds * 1000, sequenceFps);
          ctx.fillStyle = "#B9B9C4";
          ctx.font = "10px Inter, -apple-system, BlinkMacSystemFont, sans-serif";
          ctx.textBaseline = "top";
          ctx.fillText(label, qx + 2.5, LABEL_Y);

          ctx.strokeStyle = "rgba(255,255,255,0.22)";
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(qx, MAJOR_TOP);
          ctx.lineTo(qx, canvasHeight);
          ctx.stroke();
        } else if (isMedium) {
          ctx.strokeStyle = "rgba(255,255,255,0.10)";
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(qx, MEDIUM_TOP);
          ctx.lineTo(qx, canvasHeight);
          ctx.stroke();
        } else {
          ctx.strokeStyle = "rgba(255,255,255,0.05)";
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(qx, MINOR_TOP);
          ctx.lineTo(qx, canvasHeight);
          ctx.stroke();
        }
      }

      // Mark In/Out indicators
      if (markIn != null) {
        const markInX = (markIn / 1000) * pixelsPerSecond - scrollLeftVal;
        if (markInX >= 0 && markInX <= canvasWidth) {
          const qx = Math.round(markInX) + 0.5;
          ctx.fillStyle = "rgba(255, 255, 255, 0.95)";
          ctx.beginPath();
          ctx.moveTo(qx - 4, 0);
          ctx.lineTo(qx + 4, 0);
          ctx.lineTo(qx, 6);
          ctx.closePath();
          ctx.fill();
          ctx.strokeStyle = "rgba(255, 255, 255, 0.7)";
          ctx.lineWidth = 1.5;
          ctx.beginPath();
          ctx.moveTo(qx, 6);
          ctx.lineTo(qx, canvasHeight);
          ctx.stroke();
        }
      }
      if (markOut != null) {
        const markOutX = (markOut / 1000) * pixelsPerSecond - scrollLeftVal;
        if (markOutX >= 0 && markOutX <= canvasWidth) {
          const qx = Math.round(markOutX) + 0.5;
          ctx.fillStyle = "rgba(255, 255, 255, 0.95)";
          ctx.beginPath();
          ctx.moveTo(qx - 4, 0);
          ctx.lineTo(qx + 4, 0);
          ctx.lineTo(qx, 6);
          ctx.closePath();
          ctx.fill();
          ctx.strokeStyle = "rgba(255, 255, 255, 0.7)";
          ctx.lineWidth = 1.5;
          ctx.beginPath();
          ctx.moveTo(qx, 6);
          ctx.lineTo(qx, canvasHeight);
          ctx.stroke();
        }
      }

      lastDrawScrollLeftRef.current = scrollLeftVal;
    },
    [dimensions.width, trackLabelWidth, pixelsPerSecond, markIn, markOut, sequenceFps]
  );

  // Prop-driven redraw (zoom, marks, dimensions) — uses rAF coalesced scroll value when available
  useEffect(() => {
    draw(scrollLeft);
  }, [draw, scrollLeft, pixelsPerSecond]);

  // rAF scroll sync — read actual scrollLeft, coalesce multiple scroll events per frame
  useEffect(() => {
    const el = scrollContainerRef?.current;
    if (!el) {
      // Fallback: if no ref provided, rely on prop-driven draws (already handled above)
      return;
    }
    const onScroll = () => {
      if (rafIdRef.current !== null) return;
      rafIdRef.current = requestAnimationFrame(() => {
        rafIdRef.current = null;
        const actual = el.scrollLeft;
        // Avoid redundant draw if prop already matches (e.g., programmatic scroll that also set state)
        if (Math.abs(actual - lastDrawScrollLeftRef.current) < 0.5) return;
        draw(actual);
      });
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      el.removeEventListener("scroll", onScroll);
      if (rafIdRef.current !== null) {
        cancelAnimationFrame(rafIdRef.current);
        rafIdRef.current = null;
      }
    };
  }, [draw, scrollContainerRef]);

	// The synchronous scrub body: one local + native seek at `clientX`.
	// Shared by the press commit, the RAF throttle (pointer storms) and the
	// release commit (which must land the exact drop position, not a throttled
	// sample). Every leg commits synchronously so the UI playhead never waits
	// for a future tick.
	const performRulerSeek = (clientX: number, origin: NativeSeekOrigin): number | null => {
		// For rAF mode, read actual scrollLeft at seek time to avoid prop lag
		const actualScrollLeft = scrollContainerRef?.current?.scrollLeft ?? scrollLeft;
		const rect = canvasRef.current?.getBoundingClientRect();
		if (!rect) return null;

		const x = clientX - rect.left;
		const clickPosition = x + actualScrollLeft;

		if (clickPosition < 0) return null;

		const clampMax = Math.max(sequenceDuration, naturalEndMs);
		const timeMs = Math.min(clampMax, pxToMs(clickPosition, pixelsPerMs));

		engineDispatch(setPlayhead(timeMs));
		void driveNativeTransport({ type: "seek", timeMs, origin });
		void driveNativeAudio({ type: "seek", timeMs });
		noteNativeSeek();
		return timeMs;
	};

	// Drag-to-scrub: press and move anywhere on the ruler to scrub the playhead.
	const dragScrubbingRef = useRef(false);
	const lastClientXRef = useRef(0);
	// True once the pointer actually moved: distinguishes a single click
	// (press + release, no move) from a drag scrub. Decided at release — the
	// press commit cannot know the future — and used for the release origin.
	const dragMovedRef = useRef(false);

	// Scrub seek: RAF-throttled so a pointermove storm dispatches at most one
	// setPlayhead + seek per frame — matching playhead.tsx drag physics. Raw
	// per-event dispatches here made ruler scrubbing measurably heavier than
	// playhead dragging even though it's the same gesture.
	//
	// The guard below is the click fix: a throttled callback scheduled during
	// the gesture can fire AFTER the release already committed and resumed
	// playback. Without the guard that stale seek pauses the transport again —
	// a ruler click during playback stranded it in pause. The release commit
	// is authoritative; late throttled samples are dropped.
	const throttledSeekFromClientX = useRafThrottle((clientX: number) => {
		if (!dragScrubbingRef.current) return;
		performRulerSeek(clientX, "ruler");
	});

	const seekFromClientX = (clientX: number) => {
		throttledSeekFromClientX(clientX);
	};

	// Press/move/release handlers: pointer events cover mouse, touch and pen.
	// There is deliberately NO onClick handler — a click is press + release
	// with no movement, already committed by endDrag. A separate click seek
	// would be RAF-deferred and land after the release's resume-play,
	// re-pausing a transport the user never asked to stop.
	const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
		e.preventDefault();
		dragScrubbingRef.current = true;
		dragMovedRef.current = false;
		lastClientXRef.current = e.clientX;
		// Capture whether playback was active so the release can resume it:
		// every native seek pauses by design.
		beginNativeSeek();
		try {
			e.currentTarget.setPointerCapture(e.pointerId);
		} catch {
			/* noop */
		}
		// Synchronous, NOT throttled: a press is a single event, so throttling
		// buys nothing — and a deferred press-seek would fire after the
		// release's resume-play on a click, re-pausing the transport.
		performRulerSeek(e.clientX, "ruler");
	};

	const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
		if (!dragScrubbingRef.current) return;
		if (e.clientX !== lastClientXRef.current) dragMovedRef.current = true;
		lastClientXRef.current = e.clientX;
		seekFromClientX(e.clientX);
	};

	const endDrag = (e: React.PointerEvent<HTMLCanvasElement>) => {
		if (!dragScrubbingRef.current) return;
		// Stand down FIRST: any throttled move-seek still queued on the next
		// animation frame sees `false` and drops itself instead of pausing a
		// just-resumed transport.
		dragScrubbingRef.current = false;
		try {
			e.currentTarget.releasePointerCapture(e.pointerId);
		} catch {
			/* noop */
		}
		// Commit the exact drop position synchronously — the throttle may still
		// hold an older sample — then resume playback when the gesture began
		// while playing. A press without movement is a single click: the same
		// commit runs with the click origin so the logs prove which gesture
		// the pause-then-resume belongs to.
		const origin: NativeSeekOrigin = dragMovedRef.current ? "rulerDrag" : "rulerClick";
		performRulerSeek(lastClientXRef.current, origin);
		noteUserSeekCommitted();
		const { resume } = finishNativeSeek();
		pvLog(`ruler release origin=${origin} resume=${resume}`);
		if (resume && isNativeTransportDriving()) {
			void driveNativeTransport({ type: "play" });
			void driveNativeAudio({ type: "play" });
		}
	};

  return (
    <div
      ref={containerRef}
      className="shrink-0 bg-[#0e0f10] border-b border-border/30 flex relative"
      style={{
        width: "100%",
        // The COLLAPSED geometry: a collapsed ruler has NO height, so the
        // track workspace gets the space back.
        //
        // The canvas inside keeps its full height (it is clipped by the
        // container's `overflow: hidden`), because resizing the canvas to
        // zero would destroy the measurement the resize observer took and
        // make the expand glitch.
        height: `${timelineRulerHeight(visible)}px`,
        cursor: "pointer",
        overflow: "hidden",
        transition: "height 0.15s ease",
      }}
    >
      {trackLabelWidth > 0 && (
        <div
          className="bg-[#151619] border-r border-border/35 shrink-0"
          style={{ width: `${trackLabelWidth}px` }}
        />
      )}
      <canvas
        ref={canvasRef}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        style={{ display: "block", flex: 1, height: "100%", touchAction: "none", userSelect: "none" }}
      />
      {/* Marker pins layer: pointerEvents none so press/drag passes through to
          the canvas for seek; the pins themselves opt back in individually. */}
      {children && (
        <div
          className="absolute top-0 left-0 h-full"
          style={{
            width: "100%",
            marginLeft: trackLabelWidth > 0 ? `${trackLabelWidth}px` : 0,
            pointerEvents: "none",
          }}
        >
          <div className="relative h-full" style={{ marginLeft: -scrollLeft, pointerEvents: "none" }}>
            {children}
          </div>
        </div>
      )}
    </div>
  );
};

export default Ruler;
