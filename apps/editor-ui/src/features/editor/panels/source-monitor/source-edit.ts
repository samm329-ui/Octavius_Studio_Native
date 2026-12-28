/**
 * source-edit.ts — Source Monitor Insert/Overwrite execution (Phase 3).
 *
 * Builds timeline clip(s) from the active source entry + patching
 * resolution, plans via the pure planners (`timeline/source-insert.ts`,
 * `timeline/timeline-overwrite.ts`), then submits one fenced batch.
 * Planning uses the pure reducer for explicit placement IDs. Validation
 * happens before submission, and a stale project rejects the batch.
 * Source selection/playhead focus is preserved after the edit.
 */

import {
	nanoid,
	reducer,
	type Clip,
	type EditorCommand,
	type UploadedFile,
} from "../../engine/engine-core";
import { addClip } from "../../engine/commands";
import { preferredMediaSrc } from "../../bridge/native-asset-url";
import {
	captureOwnedEditSnapshot, dispatchEditorCommands, isOwnedEditCurrent, submitOwnedNativeBatch,
} from "../../bridge/dispatch-facade";
import { isNativeShell } from "../../bridge/native-event-bridge";
import { nativeProjectionTransactions } from "../../bridge/native-projection-transactions";
import { planInsertCommands } from "../../timeline/source-insert";
import { planOverwriteCommands } from "../../timeline/timeline-overwrite";
import {
	effectiveRange,
	resolvePatching,
	type PatchingState,
	type ResolvedPatching,
} from "./source-monitor-model";
import type { OpenSourceEntry } from "./source-monitor-store";

export type SourceEditKind = "insert" | "overwrite";

export type SourceEditResult =
	| {
			ok: true;
			placedClipIds: string[];
			shiftedLockedTrackIds: string[];
			removedTransitionIds: string[];
	  }
	| { ok: false; error: string };

const EPSILON_MS = 0.5;

function knownPositive(raw: unknown): number | undefined {
	return typeof raw === "number" && Number.isFinite(raw) && raw > 0 ? raw : undefined;
}

function defaultTransform(): Clip["transform"] {
	return {
		x: 0,
		y: 0,
		scaleX: 1,
		scaleY: 1,
		rotate: 0,
		opacity: 1,
		flipX: false,
		flipY: false,
		anchorX: 0.5,
		anchorY: 0.5,
	};
}

/**
 * Build the timeline clip(s) for resolved placements at `atMs`.
 * Video clip mirrors `addFileToTimeline`'s shape exactly; the audio
 * companion references the SAME asset (no extracted WAV) and the video
 * clip is muted (volume 0) whenever a companion is placed, matching the
 * extraction flow's landing state.
 */
export function buildSourceClips(
	upload: UploadedFile,
	entry: OpenSourceEntry,
	resolved: ResolvedPatching,
	atMs: number,
): Clip[] {
	const range = effectiveRange(entry.inMs, entry.outMs, entry.durationMs);
	const durationMs = range.toMs - range.fromMs;
	const playableSrc =
		preferredMediaSrc({ nativePath: upload.nativePath, objectUrl: upload.objectUrl }) ||
		upload.objectUrl ||
		"";
	const sourceDurationSec = knownPositive((upload as any).duration);
	const groupId =
		resolved.video && resolved.audio.length > 0 ? nanoid() : undefined;
	const clips: Clip[] = [];

	if (resolved.video) {
		clips.push({
			id: nanoid(),
			type: upload.type === "audio" ? "audio" : upload.type === "image" ? "image" : "video",
			trackId: resolved.video.trackId,
			assetId: upload.id,
			name: upload.fileName,
			display: { from: atMs, to: atMs + durationMs },
			trim: { from: range.fromMs, to: range.toMs },
			transform: defaultTransform(),
			details: {
				src: playableSrc,
				...(upload.nativePath ? { nativePath: upload.nativePath } : {}),
				width: upload.width ?? 0,
				height: upload.height ?? 0,
				name: upload.fileName,
				volume: resolved.audio.length > 0 ? 0 : 100,
				playbackRate: 1,
			},
			appliedEffects: [],
			effectIds: [],
			keyframeIds: [],
			sourceFps: knownPositive((upload as any).fps),
			sourceDuration: sourceDurationSec,
			insertionIn: range.fromMs,
			insertionOut: range.toMs,
			linkGroupId: groupId,
			metadata: {
				previewUrl: upload.type === "video" ? playableSrc : undefined,
				duration: sourceDurationSec,
				width: upload.width,
				height: upload.height,
				fps: knownPositive((upload as any).fps),
			},
		});
	}

	for (const a of resolved.audio) {
		// Decoder APIs address audio streams by their ordinal among audio
		// streams, while the source panel displays container stream indices.
		const audioStreamOrdinal = entry.streams
			.filter((stream) => stream.kind === "audio")
			.sort((left, right) => left.index - right.index)
			.findIndex((stream) => stream.index === a.streamIndex);
		if (audioStreamOrdinal < 0) continue;
		clips.push({
			id: nanoid(),
			type: "audio",
			trackId: a.trackId,
			assetId: upload.id,
			name: upload.fileName,
			display: { from: atMs, to: atMs + durationMs },
			trim: { from: range.fromMs, to: range.toMs },
			transform: defaultTransform(),
			details: {
				src: playableSrc,
				...(upload.nativePath ? { nativePath: upload.nativePath } : {}),
				width: 0,
				height: 0,
				name: upload.fileName,
				volume: 100,
				playbackRate: 1,
				audioSourceType: "extracted",
				audioStreamOrdinal,
			},
			appliedEffects: [],
			effectIds: [],
			keyframeIds: [],
			sourceFps: knownPositive((upload as any).fps),
			sourceDuration: sourceDurationSec,
			insertionIn: range.fromMs,
			insertionOut: range.toMs,
			linkGroupId: groupId,
			metadata: { duration: sourceDurationSec },
		});
	}

	return clips;
}

export async function executeSourceEdit(
	kind: SourceEditKind,
	entry: OpenSourceEntry,
	patching: PatchingState,
): Promise<SourceEditResult> {
	const owner = await captureOwnedEditSnapshot();
	if (!owner || !isOwnedEditCurrent(owner)) return { ok: false, error: "ProjectChanged: retry the source edit" };
	const state = owner.project;
	const upload = (state.uploads ?? []).find((u) => u.id === entry.assetId);
	if (!upload) {
		return { ok: false, error: "MediaMissing: source asset is not in the project library" };
	}
	if (entry.availability === "offline") {
		return { ok: false, error: "MediaOffline: source file cannot be resolved" };
	}
	const range = effectiveRange(entry.inMs, entry.outMs, entry.durationMs);
	if (!(range.toMs - range.fromMs > EPSILON_MS)) {
		return { ok: false, error: "InvalidRange: select a source In/Out range first" };
	}
	if (knownPositive((upload as any).duration) == null && upload.type !== "image") {
		return {
			ok: false,
			error:
				"Media duration is unknown — the file imported but its length could not be determined. Please re-import or re-probe the file.",
		};
	}
	const sequence = state.sequences[state.rootSequenceId];
	if (!sequence) {
		return { ok: false, error: "NoSequence: active sequence not found" };
	}
	const resolvedResult = resolvePatching(
		state.tracks as Record<string, any>,
		sequence.trackIds,
		entry.streams ?? [],
		patching,
	);
	if (!resolvedResult.ok) {
		return { ok: false, error: resolvedResult.error };
	}
	const atMs = Math.max(0, state.ui?.playheadTime ?? 0);
	const clips = buildSourceClips(upload, entry, resolvedResult.resolved, atMs);
	if (clips.length === 0) {
		return { ok: false, error: "NothingToPlace: no enabled source streams" };
	}

	// Insert planning is pure against pre-edit state; overwrite planning
	// runs after local placement (drag-drop precedent), inside the same
	// local batch so the whole edit is one undo entry on both legs.
	let insertPlan: ReturnType<typeof planInsertCommands> | null = null;
	if (kind === "insert") {
		insertPlan = planInsertCommands(state, clips, atMs);
		if (!insertPlan.ok) return { ok: false, error: insertPlan.error };
	}

	const collected: EditorCommand[] = [];
	try {
		const initial: EditorCommand[] =
			kind === "insert" && insertPlan?.ok
				? insertPlan.commands
				: clips.map((c) => addClip(c, c.trackId));
		collected.push(...initial);
		if (kind === "overwrite") {
			// Placement IDs are explicit. Run the pure reducer to plan the
			// subsequent overwrite without opening a shared batch.
			const placed = initial.reduce(reducer, state);
			const planned = planOverwriteCommands(
				placed,
				clips.map((c) => c.id),
			);
			collected.push(...planned);
		}
		if (!isOwnedEditCurrent(owner)) return { ok: false, error: "ProjectChanged: retry the source edit" };
		if (isNativeShell()) {
			if (!owner.fence) return { ok: false, error: "Native ownership is unavailable" };
			const result = await submitOwnedNativeBatch(collected, owner.fence);
			if (result.status !== "committed")
				return { ok: false, error: result.status === "unknown"
					? `Source edit outcome unknown. Check transaction ${result.transactionId} before retrying.`
					: "Source edit was not committed. Retry against the current project." };
			nativeProjectionTransactions.request(owner.generation);
		} else {
			await dispatchEditorCommands(collected);
		}
	} catch (err) {
		return {
			ok: false,
			error: `SourceEditFailed: ${err instanceof Error ? err.message : String(err)}`,
		};
	}

	return {
		ok: true,
		placedClipIds: clips.map((c) => c.id),
		shiftedLockedTrackIds: insertPlan?.ok ? insertPlan.shiftedLockedTrackIds : [],
		removedTransitionIds: insertPlan?.ok ? insertPlan.removedTransitionIds : [],
	};
}
