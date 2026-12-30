/**
 * Typed bridge to the native, offline caption engine.
 *
 * No Python service, no port 8000, no browser-side model download. The Rust
 * shell owns model install/verification and inference; this client only sends
 * explicit user actions and renders the typed result. `invokeNative` returns
 * null off-shell so the web build degrades instead of hanging.
 */

import { listenNativeEvent } from "./native-event-bridge";
import { invokeNative } from "./native-invoke";

export type CaptionProfileId = "quality" | "lite";

export interface CaptionModelInfo {
	role: string;
	state: string;
	filename: string;
	bytes: number;
	sha256: string;
}

export interface CaptionProfileInfo {
	id: CaptionProfileId;
	displayName: string;
	minRamGb: number;
	approxDownloadBytes: number;
	models: CaptionModelInfo[];
}

export interface CaptionCapabilities {
	totalRamGb: number;
	availableRamGb: number;
	availableDiskGb: number;
	recommendedProfile: CaptionProfileId;
}

export interface CaptionProbe {
	capabilities: CaptionCapabilities;
	profiles: CaptionProfileInfo[];
}

export interface CaptionModelEvent {
	profile: CaptionProfileId;
	role: string;
	state: string;
	downloaded: number;
	total: number;
	percent: number;
	message: string;
}

export interface CaptionProgressEvent {
	jobId: string;
	stage: string;
	percent: number;
	phase: string;
}

export interface CaptionLayerDto {
	text: string;
	startMs: number;
	endMs: number;
	speaker: number | null;
	words: Array<{
		text: string;
		startMs: number;
		endMs: number;
		score: number;
		bold: boolean;
		alignment: "whisper_token" | "forced_alignment" | "interpolated";
		timingConfidence: number | null;
		speaker: number | null;
		speakerOverlap: boolean;
	}>;
}

export interface NativeCaptionResult {
	layers: CaptionLayerDto[];
	audioDurationS: number;
	totalChunks: number;
	accepted: number;
	rejected: number;
	avgScore: number;
	jobId: string;
	requestedLanguage: string | null;
	detectedLanguage: string | null;
	detectedLanguages: string[];
	mixedLanguage: boolean;
	warnings: string[];
	sourceOffsetS: number;
	speakerCount: number | null;
}

/** Job ids are generated per invocation so cancelling one job cannot cancel another. */
let lastGenerateJobId: string | null = null;
const activeGenerateJobIds = new Set<string>();
let lastDownloadJobId: string | null = null;

function newJobId(prefix: string): string {
	const uuid = (globalThis as { crypto?: { randomUUID?: () => string } }).crypto?.randomUUID?.();
	return `${prefix}-${uuid ?? `${Date.now()}-${Math.random().toString(36).slice(2)}`}`;
}

export function createCaptionGenerateJobId(): string {
	return newJobId("caption-generate");
}

/** The most recent generation job id; callers may also pass an explicit id. */
export function currentCaptionGenerateJobId(): string | null {
	return lastGenerateJobId;
}

/** Read host capability facts and the two explicit model tiers. */
export function probeCaptions(): Promise<CaptionProbe | null> {
	return invokeNative<CaptionProbe>("octavius_captions_probe") ?? Promise.resolve(null);
}

export function captionModels(profile: CaptionProfileId): Promise<CaptionModelInfo[] | null> {
	return invokeNative<CaptionModelInfo[]>("octavius_captions_status", { profile })
		?? Promise.resolve(null);
}

/** One-time explicit download; progress arrives on `octavius://captions-model-event`. */
export function downloadCaptionModels(profile: CaptionProfileId): Promise<CaptionModelInfo[] | null> {
	const jobId = newJobId("caption-download");
	lastDownloadJobId = jobId;
	return invokeNative<CaptionModelInfo[]>("octavius_captions_download", { profile, jobId })
		?? Promise.resolve(null);
}

export function cancelCaptionDownload(jobId?: string): Promise<void | null> {
	const id = jobId ?? lastDownloadJobId;
	if (!id) return Promise.resolve(null);
	return invokeNative<void>("octavius_captions_cancel_download", { jobId: id })
		?? Promise.resolve(null);
}

export function importCaptionModel(
	profile: CaptionProfileId,
	role: string,
	path: string,
): Promise<CaptionModelInfo[] | null> {
	return invokeNative<CaptionModelInfo[]>("octavius_captions_import", { profile, role, path })
		?? Promise.resolve(null);
}

export function generateCaptionsNative(args: {
	sourcePath: string;
	language: string;
	intensity: string;
	profile: CaptionProfileId;
	wordsPerLine: number;
	rangeStartS?: number;
	rangeEndS?: number;
	detectSpeakers?: boolean;
	jobId?: string;
}): Promise<NativeCaptionResult | null> {
	const jobId = args.jobId ?? newJobId("caption-generate");
	lastGenerateJobId = jobId;
	activeGenerateJobIds.add(jobId);
	return (invokeNative<NativeCaptionResult>("octavius_captions_generate", {
		sourcePath: args.sourcePath,
		language: args.language,
		intensity: args.intensity,
		profile: args.profile,
		wordsPerLine: args.wordsPerLine,
		rangeStartS: args.rangeStartS ?? null,
		rangeEndS: args.rangeEndS ?? null,
		detectSpeakers: args.detectSpeakers ?? false,
		jobId,
	}, { timeoutMs: 0 }) ?? Promise.resolve(null)).finally(() => {
		activeGenerateJobIds.delete(jobId);
	});
}

export function cancelCaptionGeneration(jobId?: string): Promise<void | null> {
	const ids = jobId ? [jobId] : Array.from(activeGenerateJobIds);
	if (ids.length === 0 && lastGenerateJobId) ids.push(lastGenerateJobId);
	if (ids.length === 0) return Promise.resolve(null);
	return Promise.all(ids.map((id) =>
		invokeNative<void>("octavius_captions_cancel_generate", { jobId: id }) ?? Promise.resolve(null),
	)).then(() => undefined);
}

export function listenCaptionModelEvents(
	handler: (event: CaptionModelEvent) => void,
): (() => void) | null {
	return listenNativeEvent<CaptionModelEvent>("octavius://captions-model-event", handler);
}

export function listenCaptionProgress(
	handler: (event: CaptionProgressEvent) => void,
): (() => void) | null {
	return listenNativeEvent<CaptionProgressEvent>("octavius://captions-progress", handler);
}

/** True when the model set for a profile is verified and ready for inference. */
export function isProfileInstalled(profile: CaptionProfileInfo | undefined): boolean {
	return !!profile && profile.models.length > 0
		&& profile.models.every((m) => m.state === "Installed");
}
