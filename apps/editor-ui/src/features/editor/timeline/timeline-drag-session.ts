/**
 * timeline-drag-session.ts
 *
 * One clip-drag gesture, start to finish.
 *
 * WHY THIS EXISTS
 * ---------------
 * The old drag applied every rAF frame through the dispatch facade, which
 * mirrored each frame to Rust, and asked the snap engine for a *collision
 * clamped* position. On a track whose clips are back-to-back the only legal
 * slot for the dragged clip is its origin, so every frame was clamped to 0:
 * the clip looked frozen, and the Rust store never moved either. Releasing the
 * mouse committed that frozen position.
 *
 * THE CONTRACT NOW
 * ----------------
 *  - During the drag the local store is the only writer: positions follow the
 *    pointer (+ auto-scroll) with magnetic snapping but no collision wall.
 *  - On release the gesture becomes ONE transaction: a final placement for the
 *    whole link group, then overwrite resolution for whatever the drop covers
 *    (see `timeline-overwrite.ts`), mirrored to Rust in ONE native batch.
 *  - Escape restores the pre-drag snapshot and writes nothing anywhere.
 *  - Listeners live on `window`, so leaving the timeline mid-drag no longer
 *    commits the drag; blur finalises it so a native batch can never leak.
 */

"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import {
	engineStore,
	createTrack,
	getLinkedClipIds,
	type EditorCommand,
	type Project,
} from "../engine/engine-core";
import { addTrack, moveClip, resolveOverwrite, updateTrack } from "../engine/commands";
import { snapEngine } from "../engine/subsystems/snap-engine";
import type { NativeContentRouter } from "../bridge/native-content-driver";
import { isNativeShell } from "../bridge/native-event-bridge";
import { clipProjectionTarget, nativeProjectionTransactions, type ProjectionTransaction } from "../bridge/native-projection-transactions";
import { commitProjectionBatch } from "../bridge/native-projection-commit";
import { getProjectSwitchGeneration } from "../bridge/project-switch";
import { getLastSeenNativeRevision } from "../bridge/native-revision-mirror";
import { resolveDragTargetLane, moveLinkedClips } from "./timeline-drag-manager";
import { trackPreviewManager } from "./track-preview-manager";
import {
	computeNewAudioTrackIdentity,
	computeNewVideoTrackIdentity,
	deriveFileTypeGroup,
	resolveDropDestination,
} from "./new-track-drop-resolver";
import { detectTrackFromMousePosition } from "./timeline-drop-helpers";

const EDGE_SCROLL_ZONE_PX = 40;
const EDGE_SCROLL_STEP_PX = 18;
const POSITION_EPSILON_MS = 0.5;

interface DragSession {
	clipId: string;
	startX: number;
	startY: number;
	startTime: number;
	startScrollLeft: number;
	snapshot: Project;
	transaction: ProjectionTransaction;
}

interface DragState {
	active: boolean;
	clipId: string | null;
}

export interface TimelineDragOptions {
	pixelsPerMs: number;
	snapEnabled: boolean;
	tracks: any[];
	segmentHeights: Record<string, number>;
	timelineRef: React.RefObject<HTMLDivElement | null>;
	previewState: import("./track-preview-manager").TrackPreviewNonPayload;
	/** Display tracks incl. the virtual new-track lane — for zero-layout-read lane hit testing. */
	displayTracks?: any[];
}

export interface TimelineDragApi {
	isDraggingClip: boolean;
	dragClipId: string | null;
	snapBoundaryClipId: string | null;
	beginClipDrag: (e: { clientX: number; clientY: number }, clipId: string) => void;
}

// PRA-05: the internal-drag drop revalidates its destination through the
// same authoritative resolver as hover (see finalizeDrag) — never through
// the preview strip's DOM rect. The strip is a pointer-events-none overlay
// and must not be able to become the commit signal.

/** Test seams for the drag-commit mirror (EA-04); production uses singletons. */
export interface DragMirrorDeps {
	router: Pick<
		NativeContentRouter,
		"dispatch" | "batchCommands" | "batchBegin" | "batchEnd" | "batchCancel"
	>;
	getProject: () => Promise<Record<string, unknown> | null>;
	hydrate: (project: Record<string, unknown>) => Promise<void>;
	reportError: (error: unknown) => void;
	requestReconciliation?: () => void;
}

/**
 * Mirror the committed gesture to Rust as one undoable batch.
 *
 * EA-04: every dispatch result is inspected. `false` (Rust declined) or
 * `null` (not sent) means Rust did not apply a command the local mirror
 * already applied — throwing routes into the single recovery below
 * (cancel-with-restore + hydrate from Rust truth) instead of reaching
 * `batchEnd` and committing a partial batch. The throw unwinds the loop,
 * so recovery runs at most once per failed drag. Success (all `true`)
 * reaches `batchEnd` with no recovery and no refresh.
 */
export async function mirrorGestureToNativeWithDeps(
	commands: EditorCommand[],
	deps: DragMirrorDeps,
): Promise<void> {
	// Keep the complete gesture in one router mailbox operation so another
	// gesture cannot enter the native undo batch between awaits.
	if (deps.router.batchCommands) {
		try {
			if (await deps.router.batchCommands(commands) !== true) {
				throw new Error("native drag batch was not applied");
			}
		} catch (error) {
			deps.reportError(error);
			if (deps.requestReconciliation) {
				deps.requestReconciliation();
				return;
			}
			try {
				const project = await deps.getProject();
				if (project) await deps.hydrate(project);
			} catch (recoveryError) { deps.reportError(recoveryError); }
		}
		return;
	}
	try {
		await deps.router.batchBegin();
		for (const command of commands) {
			const applied = await deps.router.dispatch(command);
			if (applied !== true) {
				throw new Error(
					`native drag commit ${applied === false ? "declined" : "did not apply"} ${command.type}`,
				);
			}
		}
		await deps.router.batchEnd();
	} catch (error) {
		deps.reportError(error);
		try { await deps.router.batchCancel(true); } catch { /* reported above */ }
		if (deps.requestReconciliation) {
			deps.requestReconciliation();
			return;
		}
		// The local projection is optimistic; restore it from Rust truth so
		// a failed commit cannot leave the two stores describing different
		// timelines. Best-effort: the original failure is already reported.
		try {
			const project = await deps.getProject();
			if (project) await deps.hydrate(project);
		} catch { /* recovery is best-effort; see above */ }
	}
}

/** Mirror the committed gesture to Rust as one undoable batch. */
async function mirrorGestureToNative(commands: EditorCommand[], transaction: ProjectionTransaction): Promise<void> {
	if (commands.length === 0 || !isNativeShell()) return;
	try {
		if (!await commitProjectionBatch(transaction, commands)) throw new Error("native drag was declined");
	} catch (error) {
		console.error("[timeline] native drag commit failed", error);
		nativeProjectionTransactions.request(transaction.projectGeneration);
	}
}

// Native gestures are scoped by ProjectionTransactions. The web-only history
// batch must never absorb another native interaction's optimistic writes.
function dispatchDragPreview(command: EditorCommand): void {
	engineStore.dispatch(command, { skipHistory: isNativeShell() });
}

export function useTimelineDragSession(options: TimelineDragOptions): TimelineDragApi {
	const [state, setState] = useState<DragState>({ active: false, clipId: null });
	// Window-listener gate — independent of the visual drag state so a plain
	// selection click (mousedown before the deadzone is crossed) still keeps
	// the move/up listeners alive and tears them down on release.
	const [sessionActive, setSessionActive] = useState(false);
	const [snapBoundaryClipId, setSnapBoundaryClipId] = useState<string | null>(null);

	const sessionRef = useRef<DragSession | null>(null);
	const pointerRef = useRef<{ x: number; y: number } | null>(null);
	const lastAppliedRef = useRef<{ start: number; lane: string | null } | null>(null);
	const didMoveRef = useRef(false);
	// Commands emitted while the drag is in flight that must be mirrored to
	// Rust as part of the gesture's single undo batch at commit time (e.g. the
	// on-demand companion lane for a linked AV pair). Local-only at emission
	// time — engineStore.dispatch does not mirror.
	const pendingMirrorCmdsRef = useRef<EditorCommand[]>([]);
	const flushRafRef = useRef<number | null>(null);
	const edgeRef = useRef<-1 | 0 | 1>(0);
	const autoScrollRafRef = useRef<number | null>(null);

	const { pixelsPerMs, snapEnabled, tracks, segmentHeights, timelineRef, previewState, displayTracks } = options;

	const flush = useCallback(() => {
		flushRafRef.current = null;
		const session = sessionRef.current;
		const pointer = pointerRef.current;
		if (!session || !pointer) return;
		if (isNativeShell() && !nativeProjectionTransactions.touch(session.transaction)) return;
		const state = engineStore.getState();
		const clip = state.clips[session.clipId];
		if (!clip) return;

		// Deadzone — a click, or the sub-3px wobble of a text selection gesture,
		// must NOT move the clip, summon the new-track affordance, shift the
		// lanes, or dispatch anything. Only a real drag starts past this line.
		if (Math.hypot(pointer.x - session.startX, pointer.y - session.startY) < 3) {
			return;
		}

		const scrollDelta = (timelineRef.current?.scrollLeft ?? 0) - session.startScrollLeft;
		const desired = Math.max(
			0,
			session.startTime + (pointer.x - session.startX + scrollDelta) / pixelsPerMs,
		);

		const { moveLane, destination } = resolveDragTargetLane(
			pointer, clip, tracks, segmentHeights, timelineRef, previewState, pixelsPerMs, desired, displayTracks,
		);

		// New-track affordance — appears ONLY while the authoritative
		// destination is the external band beyond a stack edge (PRA-05 D2:
		// the same resolver the drop commits through). Inside any real
		// lane — including the top lane's upper region — no ask, no strip.
		const zone = destination.kind === "new-track" ? destination.group : null;
		if (zone) trackPreviewManager.setAffordance(zone);
		else trackPreviewManager.clearAffordance();

		let newStart = desired;
		if (snapEnabled) {
			const snap = snapEngine.magneticSnap(
				newStart,
				clip.display.to - clip.display.from,
				pixelsPerMs,
				session.clipId,
				moveLane ?? clip.trackId,
				{ allowOverlap: false },
			);
			newStart = snap.position;
			setSnapBoundaryClipId(snap.snapEdge !== null ? snap.boundaryClipId : null);
		}

		const appliedLane = moveLane ?? null;
		const last = lastAppliedRef.current;
		if (
			last &&
			last.lane === appliedLane &&
			Math.abs(last.start - newStart) < POSITION_EPSILON_MS
		) {
			return;
		}
		lastAppliedRef.current = { start: newStart, lane: appliedLane };
		if (!didMoveRef.current) {
			// First real movement — activate the drag visuals here, never on a
			// mere click. (Affordance is zone-gated above, not opened here.)
			setState({ active: true, clipId: session.clipId });
		}
		didMoveRef.current = true;
		dispatchDragPreview(moveClip(session.clipId, newStart, moveLane));
		moveLinkedClips(state, clip, session.clipId, newStart, dispatchDragPreview, moveLane, pendingMirrorCmdsRef.current);
	}, [pixelsPerMs, snapEnabled, tracks, segmentHeights, timelineRef, previewState, displayTracks]);

	const flushRef = useRef(flush);
	flushRef.current = flush;

	const scheduleFlush = useCallback(() => {
		if (flushRafRef.current !== null) return;
		flushRafRef.current = requestAnimationFrame(() => flushRef.current());
	}, []);

	const stopAutoScroll = useCallback(() => {
		if (autoScrollRafRef.current !== null) {
			cancelAnimationFrame(autoScrollRafRef.current);
			autoScrollRafRef.current = null;
		}
	}, []);

	const startAutoScroll = useCallback(() => {
		if (autoScrollRafRef.current !== null) return;
		const tick = () => {
			autoScrollRafRef.current = null;
			const el = timelineRef.current;
			if (!sessionRef.current || !el || edgeRef.current === 0) return;
			const max = el.scrollWidth - el.clientWidth;
			el.scrollLeft = Math.min(max, Math.max(0, el.scrollLeft + edgeRef.current * EDGE_SCROLL_STEP_PX));
			flushRef.current();
			autoScrollRafRef.current = requestAnimationFrame(tick);
		};
		autoScrollRafRef.current = requestAnimationFrame(tick);
	}, [timelineRef]);

	const updateEdgeScroll = useCallback((clientX: number) => {
		const el = timelineRef.current;
		if (!el) return;
		const rect = el.getBoundingClientRect();
		let edge: -1 | 0 | 1 = 0;
		if (clientX < rect.left + EDGE_SCROLL_ZONE_PX) edge = -1;
		else if (clientX > rect.right - EDGE_SCROLL_ZONE_PX) edge = 1;
		edgeRef.current = edge;
		if (edge === 0) stopAutoScroll();
		else startAutoScroll();
	}, [timelineRef, startAutoScroll, stopAutoScroll]);

	const resetUi = useCallback(() => {
		setState({ active: false, clipId: null });
		setSessionActive(false);
		setSnapBoundaryClipId(null);
		pendingMirrorCmdsRef.current = [];
		trackPreviewManager.clearAffordance();
		lastAppliedRef.current = null;
		pointerRef.current = null;
		edgeRef.current = 0;
		if (flushRafRef.current !== null) {
			cancelAnimationFrame(flushRafRef.current);
			flushRafRef.current = null;
		}
		stopAutoScroll();
	}, [stopAutoScroll]);

	const beginClipDrag = useCallback(
		(e: { clientX: number; clientY: number }, clipId: string) => {
			const clip = engineStore.getState().clips[clipId];
			if (!clip) return;
			// D24: hysteresis state is gesture-scoped, but the lock lives on
			// the shared SnapEngine singleton - a lock from the previous drag
			// would survive into this one and could snap to a boundary that
			// no longer exists. Reset at the gesture boundary.
			snapEngine.clearLock();
			if (!isNativeShell()) engineStore.beginBatch();
			pendingMirrorCmdsRef.current = [];
			sessionRef.current = {
				clipId,
				startX: e.clientX,
				startY: e.clientY,
				startTime: clip.display.from,
				startScrollLeft: timelineRef.current?.scrollLeft ?? 0,
				snapshot: engineStore.getState(),
				transaction: nativeProjectionTransactions.begin(clipProjectionTarget(clip), getLastSeenNativeRevision(), "timeline"),
			};
			pointerRef.current = { x: e.clientX, y: e.clientY };
			lastAppliedRef.current = null;
			didMoveRef.current = false;
			// Listeners live from session start (before the deadzone is crossed);
			// visual drag state activates on the first real movement (see flush).
			setSessionActive(true);
			setState({ active: false, clipId: null });
		},
		[timelineRef],
	);

	const cancelDrag = useCallback(() => {
		const session = sessionRef.current;
		if (!session) return;
		sessionRef.current = null;
		trackPreviewManager.clearAffordance();
		if (session.transaction.projectGeneration === getProjectSwitchGeneration()) {
			if (isNativeShell()) {
				// A whole-project snapshot can erase another control's accepted edit.
				// Restore from native truth after all active transactions settle.
				nativeProjectionTransactions.cancel(session.transaction);
				nativeProjectionTransactions.request(session.transaction.projectGeneration);
			} else {
				engineStore.cancelBatch(session.snapshot);
			}
		}
		nativeProjectionTransactions.settle(session.transaction);
		if (previewState.active) trackPreviewManager.collapse();
		resetUi();
	}, [previewState.active, resetUi]);

	const finalizeDrag = useCallback(() => {
		const session = sessionRef.current;
		if (!session) return;
		if (session.transaction.projectGeneration !== getProjectSwitchGeneration()) {
			sessionRef.current = null;
			nativeProjectionTransactions.settle(session.transaction);
			resetUi();
			return;
		}
		if (isNativeShell() && !nativeProjectionTransactions.isLatest(session.transaction)) {
			cancelDrag();
			return;
		}
		// Land the very last pointer position before committing.
		if (flushRafRef.current !== null) {
			cancelAnimationFrame(flushRafRef.current);
			flushRafRef.current = null;
		}
		flushRef.current();
		sessionRef.current = null;

		// Prepend anything the gesture itself emitted mid-flight (linked-pair
		// companion creation) so the native batch applies lanes before moves.
		const commands: EditorCommand[] = [...pendingMirrorCmdsRef.current];
		let failed = false;
		try {
			let clip = engineStore.getState().clips[session.clipId];
			// PRA-05 D2 (§4.6): the commit revalidates the destination at the
			// release pointer through the same authoritative resolver hover
			// used — a real-lane hit always wins over the external new-track
			// band, and the preview strip can never become the commit signal.
			let createdKind: "video" | "audio" | null = null;
			if (clip && pointerRef.current && timelineRef.current) {
				const el = timelineRef.current;
				const rect = el.getBoundingClientRect();
				const relY = pointerRef.current.y - rect.top + (el.scrollTop ?? 0);
				const hitId =
					detectTrackFromMousePosition(
						pointerRef.current.y,
						el,
						displayTracks ?? tracks,
						segmentHeights,
					)?.trackId ?? null;
				const dest = resolveDropDestination({
					fileGroup: deriveFileTypeGroup(clip.type),
					hitTrackId: hitId,
					relativeY: relY,
					tracks,
					segmentHeights,
				});
				if (dest.kind === "new-track") createdKind = dest.group;
			}
			if (clip && createdKind) {
				const identity =
					createdKind === "audio"
						? computeNewAudioTrackIdentity(tracks)
						: computeNewVideoTrackIdentity(tracks);
				const kind = createdKind;
				const track = createTrack(kind === "audio" ? "audio" : "video", {
					name: identity.name,
					order: identity.order,
				});
				const add = addTrack(track);
				const place = moveClip(clip.id, clip.display.from, track.id);
				dispatchDragPreview(add);
				dispatchDragPreview(place);
				commands.push(add, place);

				// Linked audio companions on a video-lane commit must DETACH and
				// land on a fresh paired audio lane below the audio stack
				// (Premiere: dropping the pair on a new lane births both lanes).
				if (kind === "video" && clip.linkGroupId) {
					const stateNow = engineStore.getState();
					const linkedIds = getLinkedClipIds(stateNow, clip.id) as string[];
					const linkedAudioIds = linkedIds.filter((id) => stateNow.clips[id]?.type === "audio");
					if (linkedAudioIds.length) {
						const audioTracks = (Object.values(stateNow.tracks) as Array<{
							type: string; group: string; id: string; name: string; order: number;
						}>).filter((t) => t.group === "audio");
						const maxAudioOrder = audioTracks.reduce((m, t) => Math.max(m, t.order ?? 0), 0);
						const takenA = new Set(audioTracks.map((t) => t.name));
						let aNum = audioTracks.length + 1;
						while (takenA.has(`A${aNum}`)) aNum++;
						const pairedAudioTrack = createTrack("audio", {
							name: `A${aNum}`,
							order: maxAudioOrder + 1,
						});
						const addA = addTrack(pairedAudioTrack);
						const pairVp = updateTrack(track.id, { pairedTrackId: pairedAudioTrack.id });
						const pairAp = updateTrack(pairedAudioTrack.id, { pairedTrackId: track.id });
						dispatchDragPreview(addA);
						dispatchDragPreview(pairVp);
						dispatchDragPreview(pairAp);
						commands.push(addA, pairVp, pairAp);
						for (const audioId of linkedAudioIds) {
							const aClip = stateNow.clips[audioId];
							if (aClip) {
								const moveAudio = moveClip(audioId, aClip.display.from, pairedAudioTrack.id);
								dispatchDragPreview(moveAudio);
								commands.push(moveAudio);
							}
						}
					}
				}
				clip = engineStore.getState().clips[clip.id];
			}

			if (didMoveRef.current && clip) {
				const state = engineStore.getState();
				const movedIds = clip.linkGroupId
					? (getLinkedClipIds(state, clip.id) as string[])
					: [clip.id];
				for (const id of movedIds) {
					const moved = state.clips[id];
					if (moved) commands.push(moveClip(id, moved.display.from, moved.trackId));
				}
				// One RESOLVE_OVERWRITE command resolves whatever the drop covers
				// (delete/trim/split on each lane). The TS reducer applies the TS
				// algorithm for the immediate preview; the Rust reducer applies the
				// same algorithm natively (`resolve_overwrite_clips`) in the mirrored
				// batch — both converge on the identical resolution, one command each.
				const overwrite = resolveOverwrite([...movedIds]);
				dispatchDragPreview(overwrite);
				commands.push(overwrite);
			}

		} catch (error) {
			// A rejected overwrite must never submit the preceding partial move.
			failed = true;
			console.error("[timeline] move rejected", error);
			toast.error(error instanceof Error ? error.message : "Move could not be completed");
			if (isNativeShell()) nativeProjectionTransactions.cancel(session.transaction);
			else engineStore.cancelBatch(session.snapshot);
		} finally {
			if (!isNativeShell() && !failed) engineStore.endBatch("Move clip");
			if (previewState.active) {
				if (failed) trackPreviewManager.collapse();
				else trackPreviewManager.commit();
			}
			resetUi();
			if (failed) {
				if (isNativeShell()) nativeProjectionTransactions.request(session.transaction.projectGeneration);
				nativeProjectionTransactions.settle(session.transaction);
			} else {
				void mirrorGestureToNative(commands, session.transaction).finally(() => {
					if (isNativeShell()) nativeProjectionTransactions.request(session.transaction.projectGeneration);
					nativeProjectionTransactions.settle(session.transaction);
				});
			}
		}
	}, [previewState.active, tracks, segmentHeights, displayTracks, timelineRef, resetUi, cancelDrag]);

	// Latest-callback refs keep the window listeners bound exactly once per
	// gesture, while always calling into the current props/closures.
	const finalizeRef = useRef(finalizeDrag);
	finalizeRef.current = finalizeDrag;
	const cancelRef = useRef(cancelDrag);
	cancelRef.current = cancelDrag;
	const scheduleRef = useRef(scheduleFlush);
	scheduleRef.current = scheduleFlush;
	const edgeScrollRef = useRef(updateEdgeScroll);
	edgeScrollRef.current = updateEdgeScroll;

	useEffect(() => {
		if (!sessionActive) return;
		const onMove = (e: MouseEvent) => {
			pointerRef.current = { x: e.clientX, y: e.clientY };
			edgeScrollRef.current(e.clientX);
			scheduleRef.current();
		};
		const onUp = () => finalizeRef.current();
		const onBlur = () => finalizeRef.current();
		const onKeyDown = (e: KeyboardEvent) => {
			if (e.key === "Escape") {
				e.preventDefault();
				e.stopPropagation();
				cancelRef.current();
			}
		};
		window.addEventListener("mousemove", onMove);
		window.addEventListener("mouseup", onUp);
		window.addEventListener("blur", onBlur);
		window.addEventListener("keydown", onKeyDown, true);
		return () => {
			window.removeEventListener("mousemove", onMove);
			window.removeEventListener("mouseup", onUp);
			window.removeEventListener("blur", onBlur);
			window.removeEventListener("keydown", onKeyDown, true);
			// D11: an unmount mid-gesture removes the mouseup listener, so the
			// drag could never finish and its batch stayed open forever (the
			// next gesture would nest inside it). Cancel instead of commit:
			// a half-finished drag must not become an edit. No-op when the
			// session already finalized.
			if (sessionRef.current) cancelRef.current();
		};
	}, [sessionActive]);

	return {
		isDraggingClip: state.active,
		dragClipId: state.clipId,
		snapBoundaryClipId,
		beginClipDrag,
	};
}
