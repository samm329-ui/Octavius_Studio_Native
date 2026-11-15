import { Moveable, Selection } from "@interactify/toolkit";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
	setSelection,
	updateDetails,
	updateTransform,
} from "../engine/commands";
import { engineStore } from "../engine/engine-core";
import {
	useEngineDispatch,
	useEngineSelector,
} from "../engine/engine-provider";
import { selectAllClips, selectFps } from "../engine/selectors";
import { useMaskDrawing } from "../panels/mask-drawing-context";
import useStore from "../store/use-store";
import { getIdFromClassName } from "../utils/scene";
import {
	SelectionInfo,
	emptySelection,
	getSelectionByIds,
	getTargetById,
} from "../utils/target";
import { calculateTextHeight } from "../utils/text";
import { getCurrentTime } from "../utils/time";

let holdGroupPosition: Record<string, { left: number; top: number }> | null =
	null;
let dragStartEnd = false;

const snapDirectionsEdgeOnly = {
	top: true,
	left: true,
	bottom: true,
	right: true,
	center: false,
	middle: false,
};

interface SceneInteractionsProps {
	containerRef: React.RefObject<HTMLDivElement>;
	playerContainerRef: React.RefObject<HTMLDivElement>;
	zoom: number;
	size: { width: number; height: number };
}

export function SceneInteractions({
	containerRef,
	playerContainerRef,
	zoom,
}: SceneInteractionsProps) {
	const [selection, setSelectionState] = useState<Selection>();
	const { isMaskDragging } = useMaskDrawing();
	const isMaskDraggingRef = useRef(false);
	useLayoutEffect(() => {
		isMaskDraggingRef.current = isMaskDragging;
	}, [isMaskDragging]);
	const { setSceneMoveableRef } = useStore();
	const moveableRef = useRef<Moveable>(null);
	const [selectionInfo, setSelectionInfo] =
		useState<SelectionInfo>(emptySelection);
	// Moveable's `.on(...)` handlers live in a mount-scoped effect and cannot
	// close over React state; they read this ref instead.
	const selectionInfoRef = useRef(selectionInfo);
	useEffect(() => {
		selectionInfoRef.current = selectionInfo;
	}, [selectionInfo]);
	// Shift-held gates magnetic snapping (default off, hold Shift to snap)
	const [shiftHeld, setShiftHeld] = useState(false);
	useEffect(() => {
		const onKey = (e: KeyboardEvent) => setShiftHeld(e.shiftKey);
		window.addEventListener("keydown", onKey);
		window.addEventListener("keyup", onKey);
		return () => {
			window.removeEventListener("keydown", onKey);
			window.removeEventListener("keyup", onKey);
		};
	}, []);

	const engineDispatch = useEngineDispatch();
	const engineSelection = useEngineSelector((p) => p.ui?.selection ?? []);
	const engineClips = useEngineSelector(selectAllClips);
	const activeTool = useEngineSelector((s) => s.ui?.activeTool ?? "select");

	// Build clips map for lookups (replaces legacy trackItemsMap)
	const clipsMap = useMemo(() => {
		const map: Record<string, (typeof engineClips)[0]> = {};
		for (const c of engineClips) map[c.id] = c;
		return map;
	}, [engineClips]);

	const clipIds = useMemo(() => engineClips.map((c) => c.id), [engineClips]);

	const elementGuidelines = useMemo(
		() =>
			clipIds
				.filter((id) => !engineSelection.includes(id))
				.map(
					(id) =>
						`#${
							typeof window !== "undefined" && window.CSS
								? window.CSS.escape(id)
								: id
						}`,
				),
		[clipIds, engineSelection],
	);

	useEffect(() => {
		const updateTargets = (time?: number) => {
			const currentTime = time ?? getCurrentTime();
			const currentIds = engineSelection;
			const targetIds = currentIds.filter((id: string) => {
				const clip = clipsMap[id];
				return (
					clip?.display.from <= currentTime && clip?.display.to >= currentTime
				);
			});
			const domTargets = targetIds
				.map((id) => getTargetById(id) as HTMLDivElement)
				.filter(Boolean);
			selection?.setSelectedTargets(domTargets);
			const selInfo = getSelectionByIds(targetIds);
			setSelectionInfo(selInfo);
		};

		const timer = setTimeout(updateTargets);

		// Phase 4: the Remotion player's "seeked" event is gone. Re-target
		// whenever the engine playhead moves instead — that is the same signal
		// (which clips are live at the current position), sourced from the
		// native clock's mirror.
		let lastPlayheadMs = engineStore.getState().ui?.playheadTime ?? 0;
		let rafId = 0;
		const unsubscribe = engineStore.subscribe(() => {
			const nextMs = engineStore.getState().ui?.playheadTime ?? 0;
			if (nextMs === lastPlayheadMs) return;
			lastPlayheadMs = nextMs;
			// Coalesce: the mirror writes at ~10Hz, and getTargetById hits the
			// DOM. One retarget per animation frame is plenty.
			if (rafId) return;
			rafId = requestAnimationFrame(() => {
				rafId = 0;
				updateTargets(nextMs);
			});
		});

		return () => {
			unsubscribe();
			if (rafId) cancelAnimationFrame(rafId);
			clearTimeout(timer);
		};
	}, [engineSelection, selection, clipsMap]);

	useEffect(() => {
		const sel = new Selection({
			container: containerRef.current,
			boundContainer: true,
			hitRate: 0,
			selectableTargets: [".designcombo-scene-item"],
			selectFromInside: false,
			selectByClick: true,
			toggleContinueSelect: "shift",
		})
			.on("select", (e) => {
				if (isMaskDraggingRef.current) return;
				// Also check if any selected element is inside mask overlay
				const hasMaskElement = e.selected.some((el) =>
					(el as HTMLElement).closest?.(".mask-overlay-svg"),
				);
				if (hasMaskElement) return;
				const filtered = e.selected.filter(
					(el) => !el.className.includes("designcombo-scene-item-type-audio"),
				);
				const ids = filtered.map((el) => getIdFromClassName(el.className));
				setSelectionInfo((prev) => ({
					...prev,
					targets: filtered as HTMLElement[],
				}));
				if (ids.length > 0) {
					engineDispatch(setSelection(ids));
				}
			})
			.on("dragStart", (e) => {
				const target = e.inputEvent.target as HTMLElement;
				// Block selection when clicking on mask overlay elements (SVG handles, shapes, etc.)
				if (target?.closest?.(".mask-overlay-svg")) {
					e.stop();
					return;
				}
				if (isMaskDraggingRef.current) {
					e.stop();
					return;
				}
				dragStartEnd = false;
				if (selectionInfoRef.current.targets.includes(target as HTMLElement)) e.stop();
				if (
					target &&
					moveableRef?.current?.moveable.isMoveableElement(
						target as HTMLDivElement,
					)
				)
					e.stop();
			})
			.on("dragEnd", () => {
				dragStartEnd = true;
			})
			.on("selectEnd", (e) => {
				if (isMaskDraggingRef.current) return;
				const target = e.inputEvent?.target as HTMLElement;
				if (target?.closest?.(".mask-overlay-svg")) return;
				const moveable = moveableRef.current;
				if (e.isDragStart) {
					e.inputEvent.preventDefault();
					// Sync rect before replaying dragStart so the first grab of an
					// unselected item does not jump (previously a setTimeout raced
					// the selection-driven re-render/updateRect).
					moveable?.moveable.updateRect();
					if (!dragStartEnd) moveable?.moveable.dragStart(e.inputEvent);
				} else {
					const filtered = e.selected.filter(
						(el) => !el.className.includes("designcombo-scene-item-type-audio"),
					) as HTMLDivElement[];
					const ids = filtered.map((el) => getIdFromClassName(el.className));
					if (ids.length > 0) {
						engineDispatch(setSelection(ids));
					}
					setSelectionInfo((prev) => ({
						...prev,
						targets: filtered as HTMLDivElement[],
					}));
				}
			});

		setSelectionState(sel);
		return () => sel.destroy();
	}, []);

	useEffect(() => {
		moveableRef.current?.moveable.updateRect();
	}, [clipsMap]);

	// Disable selection/moveable pointer events when mask is being dragged.
	// pointer-events:none on player-container blocks the Selection capture listener,
	// but mask overlay handles have pointer-events:auto so they stay interactive.
	useEffect(() => {
		const container = playerContainerRef.current;
		if (!container) return;
		if (isMaskDragging) {
			container.style.pointerEvents = "none";
		} else {
			container.style.pointerEvents = "";
		}
		return () => {
			container.style.pointerEvents = "";
		};
	}, [isMaskDragging, playerContainerRef]);

	useEffect(() => {
		setSceneMoveableRef(moveableRef as React.RefObject<Moveable>);
	}, []);

	// Hand tool: drag on the preview to reposition the clip under the cursor
	// (changing its transform x/y). The interactify Moveable is disabled while
	// the Hand tool is active (see `target` below) so the two never fight over
	// the same pointer gesture.
	const handDragRef = useRef<{
		id: string;
		el: HTMLElement;
		startClientX: number;
		startClientY: number;
		baseX: number;
		baseY: number;
		scale: number;
		rotate: number;
	} | null>(null);
	const zoomRef = useRef(zoom);
	zoomRef.current = zoom;

	// rAF coalescing for the hand-drag engine dispatch (see onPointerMove below).
	const pendingTransformRef = useRef<{
		id: string;
		x: number;
		y: number;
	} | null>(null);
	const transformRafRef = useRef<number | null>(null);
	const flushTransformRef = useRef<() => void>(() => {});

	useEffect(() => {
		const el = playerContainerRef.current;
		if (!el || activeTool !== "hand") return;

		// Mirror Moveable's live behaviour: write the transform directly onto the
		// scene-item DOM element so the preview updates every frame, then commit
		// the final position to the engine. (The preview only reads transform from
		// the engine on a React re-render, which is not happening live during the
		// drag — so the DOM must be updated imperatively, exactly like Moveable.)
		const buildTransform = (
			x: number,
			y: number,
			scale: number,
			rotate: number,
		) => {
			const rx = Math.round(x * 100) / 100;
			const ry = Math.round(y * 100) / 100;
			const parts: string[] = [];
			if (scale !== 1) parts.push(`scale(${scale})`);
			if (rx !== 0 || ry !== 0) parts.push(`translate(${rx}px, ${ry}px)`);
			if (rotate !== 0) parts.push(`rotate(${rotate}deg)`);
			return parts.length > 0 ? parts.join(" ") : "none";
		};

		// Coalesced engine commit — dispatches the latest transform once per frame.
		const flushTransform = () => {
			transformRafRef.current = null;
			const pending = pendingTransformRef.current;
			pendingTransformRef.current = null;
			if (!pending) return;
			engineDispatch(
				updateTransform(pending.id, { x: pending.x, y: pending.y }),
			);
		};
		flushTransformRef.current = flushTransform;

		const onPointerDown = (e: PointerEvent) => {
			if (e.button !== 0) return;
			const hit = document.elementFromPoint(
				e.clientX,
				e.clientY,
			) as HTMLElement | null;
			const itemEl = hit?.closest?.(
				".designcombo-scene-item",
			) as HTMLElement | null;
			if (!itemEl) {
				handDragRef.current = null;
				return;
			}
			const hitId = getIdFromClassName(itemEl.className) as string;
			const hitClip = engineStore.getState().clips[hitId];
			if (!hitClip) {
				handDragRef.current = null;
				return;
			}

			// The audio scene-item often sits on top of the video in the preview and
			// can be the topmost hit target. Always grab the *visual* (non-audio)
			// clip of the link group so we move the video, not the silent audio.
			let targetId = hitId;
			let targetEl: HTMLElement = itemEl;
			const isAudio = (c: any) =>
				c?.type === "audio" ||
				(c && itemEl.className.includes("designcombo-scene-item-type-audio"));
			if (isAudio(hitClip)) {
				const linkGroupId = (hitClip as any).linkGroupId;
				const linkedVideo = linkGroupId
					? (Object.values(engineStore.getState().clips) as any[]).find(
							(c) =>
								c.id !== hitId &&
								c.linkGroupId === linkGroupId &&
								c.type !== "audio",
						)
					: null;
				if (linkedVideo) {
					const linkedEl = document.querySelector(
						`.designcombo-scene-item.id-${linkedVideo.id}`,
					) as HTMLElement | null;
					if (linkedEl) {
						targetId = linkedVideo.id;
						targetEl = linkedEl;
					} else {
						// Visual clip exists in engine but not mounted in the preview.
						handDragRef.current = null;
						return;
					}
				} else {
					// No visual clip to drag.
					handDragRef.current = null;
					return;
				}
			}

			const clip = engineStore.getState().clips[targetId];
			const t = (clip as any).transform ?? {};
			const baseX = t.x ?? 0;
			const baseY = t.y ?? 0;
			engineDispatch(setSelection([targetId]));
			handDragRef.current = {
				id: targetId,
				el: targetEl,
				startClientX: e.clientX,
				startClientY: e.clientY,
				baseX,
				baseY,
				scale: t.scaleX ?? 1,
				rotate: t.rotate ?? 0,
			};
			el.setPointerCapture?.(e.pointerId);
			e.preventDefault();
			// Stop interactify's Selection from also handling this gesture.
			e.stopPropagation();
		};

		const onPointerMove = (e: PointerEvent) => {
			const drag = handDragRef.current;
			if (!drag) return;
			const dx = (e.clientX - drag.startClientX) / zoomRef.current;
			const dy = (e.clientY - drag.startClientY) / zoomRef.current;
			const nx = drag.baseX + dx;
			const ny = drag.baseY + dy;
			// Visual feedback is immediate (direct DOM write). The engine dispatch
			// is rAF-coalesced: per-event dispatches ran a full store cascade at
			// input-polling rate, fighting the render for the same frame budget.
			drag.el.style.transform = buildTransform(nx, ny, drag.scale, drag.rotate);
			pendingTransformRef.current = { id: drag.id, x: nx, y: ny };
			if (transformRafRef.current === null) {
				transformRafRef.current = requestAnimationFrame(
					flushTransformRef.current,
				);
			}
		};

		const onPointerUp = (e: PointerEvent) => {
			if (handDragRef.current) {
				el.releasePointerCapture?.(e.pointerId);
				handDragRef.current = null;
				// Flush any coalesced transform synchronously so the engine state
				// matches the final on-screen position before the gesture ends.
				if (transformRafRef.current !== null) {
					cancelAnimationFrame(transformRafRef.current);
					transformRafRef.current = null;
				}
				flushTransformRef.current?.();
			}
		};

		el.addEventListener("pointerdown", onPointerDown);
		el.addEventListener("pointermove", onPointerMove);
		el.addEventListener("pointerup", onPointerUp);
		el.addEventListener("pointercancel", onPointerUp);
		return () => {
			el.removeEventListener("pointerdown", onPointerDown);
			el.removeEventListener("pointermove", onPointerMove);
			el.removeEventListener("pointerup", onPointerUp);
			el.removeEventListener("pointercancel", onPointerUp);
		};
	}, [activeTool, engineDispatch]);

	const handleDragStart = () => {
		// No bookkeeping needed: Moveable's precomputed `transform` and
		// `translate` fields already give us the final position relative to
		// where the user grabbed the clip, so we can apply the change without
		// a WeakMap snapshot. The previous WeakMap approach was the source of
		// the drag jitter because mid-drag re-renders would reset
		// `target.style.transform` and leave the snapshot stale.
	};

	const handleDrag = ({
		target,
		transform,
	}: {
		target: HTMLElement | SVGElement;
		transform: string;
	}) => {
		// Use Moveable's precomputed transform — it already handles scale and
		// rotate correctly. We just trust the library and write the result
		// straight to the element so the box stays under the cursor on every
		// frame of the drag.
		target.style.transform = transform;
	};

	const handleDragEnd = ({
		target,
		isDrag,
		lastEvent,
	}: {
		target: HTMLElement | SVGElement;
		isDrag: boolean;
		lastEvent?: { translate?: number[]; beforeTranslate?: number[] } | null;
	}) => {
		if (!isDrag) return;
		const targetId = getIdFromClassName(target.className) as string;
		if (!targetId) return;
		// `translate` lives on `lastEvent` (the final OnDrag), NOT on the end
		// event itself — OnDragEnd extends OnEndEvent which only carries
		// `lastEvent`/`isDrag`. Reading `translate` off the end event always
		// yielded undefined → the dispatch was a no-op and dragged positions
		// never reached the engine (Transform panel + export stayed stale).
		// Moveable already converts to canvas-space units via the `zoom` prop.
		const dx =
			lastEvent?.translate?.[0] ?? lastEvent?.beforeTranslate?.[0] ?? 0;
		const dy =
			lastEvent?.translate?.[1] ?? lastEvent?.beforeTranslate?.[1] ?? 0;
		if (dx === 0 && dy === 0) return;
		// Add the cumulative translate to the engine's persisted position so the
		// next render matches the position the user just released at. Reading
		// `target.style.transform` here is fragile because React may have
		// re-applied the engine transform mid-drag.
		const baseClip = clipsMap[targetId];
		const baseX = (baseClip as any)?.transform?.x ?? 0;
		const baseY = (baseClip as any)?.transform?.y ?? 0;
		engineDispatch(
			updateTransform(targetId, {
				x: baseX + dx,
				y: baseY + dy,
			}),
		);
	};

	const handleScale = ({
		target,
		transform,
		direction,
	}: {
		target: HTMLElement | SVGElement;
		transform: string;
		direction: number[];
	}) => {
		const [xControl, yControl] = direction;
		const scaleRegex = /scale\(([^)]+)\)/;
		const match = target.style.transform.match(scaleRegex);
		if (!match) return;
		const [scaleX, scaleY] = match[1]
			.split(",")
			.map((v) => Number.parseFloat(v.trim()));
		const match2 = transform.match(scaleRegex);
		if (!match2) return;
		const [newScaleX, newScaleY] = match2[1]
			.split(",")
			.map((v) => Number.parseFloat(v.trim()));

		const currentW = target.clientWidth * scaleX;
		const currentH = target.clientHeight * scaleY;
		const newW = target.clientWidth * newScaleX;
		const newH = target.clientHeight * newScaleY;

		target.style.transform = transform;

		const diffX = currentW - newW;
		const diffY = currentH - newH;
		let newLeft = Number.parseFloat(target.style.left) - diffX / 2;
		let newTop = Number.parseFloat(target.style.top) - diffY / 2;
		if (xControl === -1) newLeft += diffX;
		if (yControl === -1) newTop += diffY;
		target.style.left = `${newLeft}px`;
		target.style.top = `${newTop}px`;
	};

	const handleScaleEnd = ({ target }: { target: HTMLElement | SVGElement }) => {
		if (!target.style.transform) return;
		const targetId = getIdFromClassName(target.className) as string;
		const currentLeft = Number.parseFloat(target.style.left);
		const currentTop = Number.parseFloat(target.style.top);

		// Parse scale from the DOM transform string
		const scaleMatch = target.style.transform.match(/scale\(([^)]+)\)/);
		let scaleX = 1,
			scaleY = 1;
		if (scaleMatch) {
			const parts = scaleMatch[1]
				.split(",")
				.map((v) => Number.parseFloat(v.trim()));
			scaleX = parts[0];
			scaleY = parts.length > 1 ? parts[1] : parts[0];
		}

		engineDispatch(
			updateTransform(targetId, {
				x: isNaN(currentLeft) ? 0 : currentLeft,
				y: isNaN(currentTop) ? 0 : currentTop,
				scaleX,
				scaleY,
			}),
		);
	};

	const handleRotate = ({
		target,
		transform,
	}: { target: HTMLElement | SVGElement; transform: string }) => {
		target.style.transform = transform;
	};

	const handleRotateEnd = ({
		target,
	}: { target: HTMLElement | SVGElement }) => {
		if (!target.style.transform) return;
		const targetId = getIdFromClassName(target.className) as string;

		const rotateMatch = target.style.transform.match(/rotate\(([^)]+)/);
		if (rotateMatch) {
			const degrees = Number.parseFloat(rotateMatch[1]);
			if (!isNaN(degrees)) {
				engineDispatch(updateTransform(targetId, { rotate: degrees }));
			}
		}
	};

	const handleResize = ({
		target,
		width: nextWidth,
		height: nextHeight,
		direction,
	}: {
		target: HTMLElement | SVGElement;
		width: number;
		height: number;
		direction: number[];
	}) => {
		const id = getIdFromClassName(target.className);
		if (!id || !clipsMap[id]) return;
		const type = clipsMap[id].type;

		if ((type as string) === "progressSquare") {
			const diffH = nextHeight - Number.parseFloat(target.style.height);
			const currentLeft = Number.parseFloat(target.style.left);
			const updateData: any = {
				width: nextWidth,
				height: nextHeight,
				left: isNaN(currentLeft) ? 0 : currentLeft,
			};
			if (direction[1] === -1) {
				const newTop = `${Number.parseFloat(target.style.top) - diffH}px`;
				target.style.top = newTop;
				updateData.top = newTop;
			}
			target.style.width = `${nextWidth}px`;
			target.style.height = `${nextHeight}px`;
			engineDispatch(updateDetails(id, updateData));
			return;
		}

		if (type === "text" || type === "caption") {
			const selector =
				type === "text" ? `[data-text-id="${id}"]` : `#caption-${id}`;
			const textEl = document.querySelector(selector) as HTMLDivElement;
			if (textEl) {
				const minH = calculateTextHeight({
					family: textEl.style.fontFamily,
					fontSize: textEl.style.fontSize,
					fontWeight: textEl.style.fontWeight,
					letterSpacing: textEl.style.letterSpacing,
					lineHeight: textEl.style.lineHeight,
					text: textEl.innerHTML,
					textShadow: textEl.style.textShadow,
					webkitTextStroke: (textEl.style as any).webkitTextStroke,
					width: nextWidth + "px",
					textTransform: textEl.style.textTransform,
				});
				const finalH = Math.max(nextHeight, minH);
				target.style.width = `${nextWidth}px`;
				target.style.height = `${finalH}px`;

				const animDiv = target.firstElementChild
					?.firstElementChild as HTMLDivElement | null;
				if (animDiv) {
					animDiv.style.width = `${nextWidth}px`;
					animDiv.style.height = `${finalH}px`;
					const textDiv = document.querySelector(
						`[data-text-id="${id}"]`,
					) as HTMLDivElement;
					if (textDiv) {
						textDiv.style.width = `${nextWidth}px`;
						textDiv.style.height = `${finalH}px`;
					}
				}
				engineDispatch(updateDetails(id, { width: nextWidth, height: finalH }));
				return;
			}
		}

		target.style.width = `${nextWidth}px`;
		target.style.height = `${nextHeight}px`;
		const animDiv = target.firstElementChild
			?.firstElementChild as HTMLDivElement | null;
		if (animDiv) {
			animDiv.style.width = `${nextWidth}px`;
			animDiv.style.height = `${nextHeight}px`;
		}
		engineDispatch(updateDetails(id, { width: nextWidth, height: nextHeight }));
	};

	const handleResizeEnd = ({
		target,
	}: { target: HTMLElement | SVGElement }) => {
		const targetId = getIdFromClassName(target.className) as string;
		if (!targetId || !clipsMap[targetId]) return;
		const type = clipsMap[targetId].type;

		const buildPayload = () => ({
			clipId: targetId,
			details: {
				...clipsMap[targetId].details,
				width: Number.parseFloat(target.style.width),
				height: Number.parseFloat(target.style.height),
			},
		});

		if (type === "text" || type === "caption") {
			const selector =
				type === "text"
					? `[data-text-id="${targetId}"]`
					: `#caption-${targetId}`;
			const textDiv = document.querySelector(selector) as HTMLDivElement;
			if (textDiv) {
				engineDispatch({
					type: "UPDATE_CLIP",
					payload: buildPayload(),
				});
			}
		} else if ((type as string) === "progressSquare") {
			const currentLeft = Number.parseFloat(target.style.left);
			engineDispatch({
				type: "UPDATE_CLIP",
				payload: {
					...buildPayload(),
					details: {
						...buildPayload().details,
						left: isNaN(currentLeft) ? 0 : currentLeft,
					},
				},
			});
		} else {
			engineDispatch({ type: "UPDATE_CLIP", payload: buildPayload() });
		}
	};

	const handleDragGroup = ({ events }: { events: any[] }) => {
		holdGroupPosition = {};
		for (const event of events) {
			const id = getIdFromClassName(event.target.className);
			const item = clipsMap[id];
			if (!item) continue;
			const currentLeft =
				item.transform?.x ??
				(Number.parseFloat(item.details?.left as string) || 0);
			const currentTop =
				item.transform?.y ??
				(Number.parseFloat(item.details?.top as string) || 0);
			const left = currentLeft + event.beforeTranslate[0];
			const top = currentTop + event.beforeTranslate[1];
			event.target.style.left = `${left}px`;
			event.target.style.top = `${top}px`;
			holdGroupPosition[id] = { left, top };
		}
	};

	const handleDragGroupEnd = () => {
		if (!holdGroupPosition) return;
		for (const [id, pos] of Object.entries(holdGroupPosition)) {
			engineDispatch(updateTransform(id, { x: pos.left, y: pos.top }));
		}
		holdGroupPosition = null;
	};

	return (
		<Moveable
			ref={moveableRef}
			rotationPosition={"bottom"}
			renderDirections={selectionInfo.controls}
			{...selectionInfo.ables}
			origin={true}
			target={isMaskDragging || activeTool === "hand" ? [] : selectionInfo.targets}
			zoom={1 / zoom}
			className="designcombo-scene-moveable"
			snappable={shiftHeld}
			elementGuidelines={elementGuidelines}
			elementSnapDirections={snapDirectionsEdgeOnly}
			snapDirections={snapDirectionsEdgeOnly}
			snapThreshold={2}
			snapGap={false}
			isDisplaySnapDigit={false}
			isDisplayInnerSnapDigit={false}
			onDragStart={handleDragStart}
			onDrag={handleDrag}
			onDragEnd={handleDragEnd}
			onScale={handleScale}
			onScaleEnd={handleScaleEnd}
			onRotate={handleRotate}
			onRotateEnd={handleRotateEnd}
			onDragGroup={handleDragGroup}
			onDragGroupEnd={handleDragGroupEnd}
			onResize={handleResize}
			onResizeEnd={handleResizeEnd}
		/>
	);
}
