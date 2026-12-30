import { DEFAULT_CAPTION_SCALE } from "@/features/editor/constants/constants";
import {
	generateCaptionsNative,
	isProfileInstalled,
	probeCaptions,
} from "@/features/editor/bridge/native-captions-client";
import {
	type Clip,
	createTrack,
	engineStore,
	nanoid,
} from "@/features/editor/engine";
import {
	addClip,
	addTrack,
	deleteClips,
	setSelection,
} from "@/features/editor/engine/commands";
import type { EditorCommand } from "@/features/editor/engine/engine-core";
import { dispatchEditorCommand, dispatchEditorCommands } from "@/features/editor/bridge/dispatch-facade";
import { selectTracksByGroup } from "@/features/editor/engine/selectors";
import {
	buildCaptionClips,
	captionPlacementFromClip,
} from "@/features/editor/captions/caption-timeline";
import { isNativeShell } from "@/features/editor/bridge/native-event-bridge";
import { safeError } from "../security/credentials";
import { CAPTION_COPY, friendlyCaptionError } from "@/features/editor/captions/caption-copy";

export interface TranscribeOptions {
	wordsPerLine?: number;
	intensity?: "light" | "medium" | "aggressive";
	language?: "hi" | "en" | "hinglish";
	applyToTimeline?: boolean;
	displayFrom?: number;
}

export interface TranscribeResult {
	ok: boolean;
	wordCount?: number;
	captionCount?: number;
	error?: string;
	/** Which engine produced the words. Only the local whisper.cpp engine is supported. */
	via?: "native-whisper";
	note?: string;
}

/**
 * Transcribe a media File with the native, offline whisper.cpp engine and
 * (optionally) write the resulting captions onto the timeline. No Python
 * service, no API key, no cloud provider and no network call at inference.
 */
export async function runTranscription(
	file: File,
	parentClipId: string | null,
	opts: TranscribeOptions = {},
): Promise<TranscribeResult> {
	try {
		const wordsPerLine = opts.wordsPerLine ?? 1;
		const intensity = opts.intensity ?? "medium";
		// "hinglish" is a prompt style, not a Whisper language code: send
		// auto-detect (the native bridge maps it the same way, defensively).
		const language = !opts.language || opts.language === "hinglish" ? "auto" : opts.language;
		const displayFrom = opts.displayFrom ?? 0;
		if (!Number.isFinite(wordsPerLine) || !Number.isFinite(displayFrom)) {
			return { ok: false, error: CAPTION_COPY.failure };
		}

		const probe = await probeCaptions();
		if (!probe) {
			return {
				ok: false,
				error: CAPTION_COPY.offline,
			};
		}
		// Same profile precedence as the timeline header (F8): persisted user
		// preference (if still installed), then the device recommendation,
		// then any installed profile. Never a silent quality-over-lite flip.
		let storedProfile: string | null = null;
		try {
			storedProfile = globalThis.localStorage?.getItem("octavius.captionProfile") ?? null;
		} catch {
			storedProfile = null;
		}
		const ready =
			probe.profiles.find((p) => p.id === storedProfile && isProfileInstalled(p))
			?? probe.profiles.find(
				(p) => p.id === probe.capabilities.recommendedProfile && isProfileInstalled(p),
			)
			?? probe.profiles.find((p) => isProfileInstalled(p));
		if (!ready) {
			return {
				ok: false,
				error: CAPTION_COPY.needModel,
			};
		}
		const sourcePath = (file as any).nativePath || (file as any).path;
		if (!sourcePath) {
			return {
				ok: false,
				error: CAPTION_COPY.noNativePath,
			};
		}

		const result = await generateCaptionsNative({
			sourcePath, language, intensity, profile: ready.id, wordsPerLine,
		});
		if (!result) {
			return { ok: false, error: CAPTION_COPY.offline };
		}
		const wordCount = result.layers.reduce(
			(count, layer) => count + layer.words.filter((w) => w.text.trim()).length,
			0,
		);
		if (wordCount === 0) {
			return { ok: false, error: CAPTION_COPY.noSpeech };
		}
		const via: TranscribeResult["via"] = "native-whisper";

		// Same offline font contract as the timeline header path: captions
		// must not depend on a network font fetch to render.
		const fontInfo = {
			fontFamily: "Inter Variable",
			fontSize: 32,
		};

		// CP-1: same layer-preserving builder the timeline header uses — the
		// old path flattened layers and re-grouped by count, producing
		// different captions for the same audio. CP-4: when the parent clip
		// is on the timeline, its trim/speed define the placement.
		const stateBefore = engineStore.getState();
		const parentClip = parentClipId
			? (stateBefore.clips[parentClipId]
				?? Object.values(stateBefore.clips).find((c) => c.assetId === parentClipId))
			: undefined;
		const placement = parentClip ? captionPlacementFromClip(parentClip) : undefined;

		const captions = buildCaptionClips({
			layers: result.layers,
			wordsPerLine,
			timelineOffsetMs: placement?.timelineOffsetMs ?? displayFrom,
			sourceMapping: placement?.sourceMapping,
			makeId: nanoid,
		});
		if (captions.length === 0) {
			return { ok: false, error: CAPTION_COPY.noSpeech };
		}

		// Generated-caption count is reported whether or not placement was
		// requested; an empty generation already returned ok:false above.
		let captionCount = captions.length;
		if (opts.applyToTimeline) {
			const state = engineStore.getState();
			const subtitleTracks = selectTracksByGroup("subtitle")(state);
			let track = subtitleTracks[0];
			const createCmds: EditorCommand[] = [];
			const newFrom = Math.min(...captions.map((c) => c.from));
			const newTo = Math.max(...captions.map((c) => c.to));
			const staleIds = Object.values(state.clips)
				.filter((c: any) => c?.type === "caption"
					&& c.metadata?.generatedCaptionFor?.sourceName === file.name
					&& c.display?.to > newFrom
					&& c.display?.from < newTo)
				.map((c: any) => c.id as string);
			if (staleIds.length > 0) createCmds.push(deleteClips(staleIds));
			if (!track) {
				track = createTrack("caption", { name: "S1", order: 0 });
				createCmds.push(addTrack(track));
			}
			const clipIds: string[] = [];
			for (const captionItem of captions) {
				const id = captionItem.id || nanoid();
				const displayStart = captionItem.from;
				const displayEnd = captionItem.to;
				// Absolute timeline ms, matching the header path's word shape.
				const words = captionItem.words.map((w) => ({
					word: w.word,
					start: w.startMs,
					end: w.endMs,
					is_keyword: w.isKeyword ?? w.isPower,
					is_power: w.isPower,
					alignment: w.alignment,
					timingConfidence: w.timingConfidence,
					speaker: w.speaker ?? null,
					speakerOverlap: w.speakerOverlap ?? false,
				}));
				const clip: Clip = {
					id,
					type: "caption",
					trackId: track.id,
					name: "Caption",
					display: { from: displayStart, to: displayEnd },
					trim: { from: 0, to: displayEnd - displayStart },
					transform: {
						x: 0,
						y: 0,
						scaleX: DEFAULT_CAPTION_SCALE,
						scaleY: DEFAULT_CAPTION_SCALE,
						rotate: 0,
						opacity: 1,
						flipX: false,
						flipY: false,
						anchorX: 0.5,
						anchorY: 0.5,
					},
					details: {
						text: captionItem.text,
						fontSize: fontInfo.fontSize,
						fontFamily: fontInfo.fontFamily,
						textAlign: "center",
						words,
						appearedColor: "#FFFFFF",
						activeColor: "#A0D83E",
						activeFillColor: "transparent",
						color: "#FFFFFF",
						// TXT-028: canonical stroke (was legacy borderWidth/borderColor).
						effects: {
							stroke: {
								enabled: true,
								layers: [{ color: "#000000", width: 2, opacity: 1 }],
							},
						},
					},
					appliedEffects: [],
					effectIds: [],
					keyframeIds: [],
					metadata: {
						sourceUrl: file.name,
						parentId: parentClipId ?? "",
						words,
						generatedCaptionFor: { sourceName: file.name },
					},
				};
				createCmds.push(addClip(clip, track.id));
				clipIds.push(id);
			}
			// One transcription gesture, one ordered native batch: the Rust
			// reducer declines an ADD_CLIP whose lane does not exist yet, and a
			// direct engineStore write never reached Rust at all (native preview
			// rendered no captions while the timeline showed them). CP-2: the
			// batch result gates success — in the shell anything but an
			// explicit native accept is a failure, never ok:true.
			const applied = await dispatchEditorCommands(createCmds);
			if (applied !== true && isNativeShell()) {
				return { ok: false, error: CAPTION_COPY.failure };
			}
			await dispatchEditorCommand(setSelection(clipIds));
			captionCount = clipIds.length;
		}

		return {
			ok: true,
			wordCount,
			captionCount,
			via,
			note: "Captions were prepared on your device. Nothing was uploaded.",
		};
	} catch (err) {
		safeError("transcription", err);
		return {
			ok: false,
			error: friendlyCaptionError(err),
		};
	}
}
