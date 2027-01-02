import { browserService } from "@/features/browser-agent";
import { nativeMediaClient } from "@/features/editor/bridge/native-media-client";
import { engineStore } from "@/features/editor/engine";
import {
	addFolder,
	addMediaAsset,
	addUpload,
	moveFileToFolder,
} from "@/features/editor/engine/commands";
import type {
	EditorCommand,
	MediaAsset,
	UploadedFile,
} from "@/features/editor/engine/engine-core";
import { tool, zodSchema } from "ai";
import { z } from "zod";
import { requiresApproval } from "./approval-policy";
import { resolvePlacementInput } from "./placement";
import { needsInputResult } from "./preconditions";
import { dispatchEditorCommands } from "@/features/editor/ai/runtime/scoped-dispatch";
import { nativeProjectionTransactions } from "@/features/editor/bridge/native-projection-transactions";

/**
 * Octavius Media Workflow v1 — the user-visible layer over frozen
 * Research + Acquisition.
 *
 * Request → research → candidate pool → PRESENT → user SELECTS →
 * ACQUIRE (existing command, sequential) → library → PLACE (existing
 * timeline path).
 *
 * What this layer MAY do:
 * - present frozen candidates as cards with an availability HINT;
 * - carry an ordered selection (source URLs only, never invented);
 * - drive the existing acquire command one candidate at a time;
 * - translate native terminals into user-facing workflow states;
 * - mirror an already-imported native row into the web store so the
 *   EXISTING placement path can find it.
 *
 * What this layer MUST NEVER do (the frozen boundary):
 * - invent, construct, alter or substitute a media URL;
 * - decide a candidate is downloadable (only an AcquisitionReport decides);
 * - retry a requires_human acquisition;
 * - reinterpret Unsupported / Discarded / ValidationFailed / walls;
 * - bypass a human gate or infer clearance;
 * - download, validate, hash, deduplicate or import anything itself.
 */

// ── M1: presentation ─────────────────────────────────────────────

export type EvidenceStatus =
	| "observed_video"
	| "image_only"
	| "no_observed_media";

export type AvailabilityHint =
	| "likely_importable"
	| "needs_verification"
	| "page_only";

/** One research candidate, as handed to the workflow by research output. */
export interface WorkflowCandidateInput {
	/** The candidate's provenance_url — the ONLY identity this layer uses. */
	sourceUrl: string;
	title?: string | null;
	sourceDomain?: string;
	previewUrl?: string | null;
	/** The page exposed video evidence (observed_media kind video). */
	observedVideo?: boolean;
	/** The page exposed only image/preview evidence. */
	observedImageOnly?: boolean;
	durationMs?: number | null;
	width?: number | null;
	height?: number | null;
	/** Reduced `w:h` from the frozen candidate — measured, never derived here. */
	aspectRatio?: string | null;
	/** The page's own terms statement, verbatim — never a permission claim. */
	license?: string | null;
}

export interface CandidateCard {
	sourceUrl: string;
	title: string;
	sourceDomain: string;
	previewUrl: string | null;
	evidenceStatus: EvidenceStatus;
	/** A hint, never a verdict: acquisition alone decides importability. */
	availabilityHint: AvailabilityHint;
	knownHumanGate: boolean;
	/** Measured duration (`mm:ss`), when the frozen candidate carried one. */
	durationLabel: string | null;
	/** Measured `W×H`, when the frozen candidate carried both. */
	resolutionLabel: string | null;
	/** Measured aspect ratio, when the frozen candidate carried one. */
	aspectRatio: string | null;
	/** The page's own terms statement, when it stated any. */
	licenseLine: string | null;
	/** The measured facts above, joined for display — never invented fields. */
	detailsLine: string;
	userLine: string;
}

function evidenceOf(candidate: WorkflowCandidateInput): {
	status: EvidenceStatus;
	hint: AvailabilityHint;
} {
	if (candidate.observedVideo === true) {
		return { status: "observed_video", hint: "likely_importable" };
	}
	if (candidate.observedImageOnly === true || candidate.previewUrl) {
		return { status: "image_only", hint: "page_only" };
	}
	return { status: "no_observed_media", hint: "page_only" };
}

function durationLabel(durationMs: number | null | undefined): string | null {
	if (typeof durationMs !== "number" || !Number.isFinite(durationMs))
		return null;
	const totalSeconds = Math.round(durationMs / 1000);
	if (totalSeconds <= 0) return null;
	const minutes = Math.floor(totalSeconds / 60);
	const seconds = totalSeconds % 60;
	return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

function resolutionLabel(
	width: number | null | undefined,
	height: number | null | undefined,
): string | null {
	if (
		typeof width !== "number" ||
		typeof height !== "number" ||
		!Number.isInteger(width) ||
		!Number.isInteger(height) ||
		width <= 0 ||
		height <= 0
	) {
		return null;
	}
	return `${width}×${height}`;
}

function licenseLine(license: string | null | undefined): string | null {
	const text = license?.trim();
	if (!text) return null;
	return `Terms stated: ${text}`;
}

/**
 * Project frozen candidates into user-facing cards. Pure: no native calls,
 * no acquisition, no decisions — evidence in, cards out.
 */
export function presentCandidates(
	candidates: WorkflowCandidateInput[],
	options: { requestedAssets: number; blockedDomains?: string[] },
): { cards: CandidateCard[]; requestedAssets: number; presentedCount: number } {
	const blocked = new Set(
		(options.blockedDomains ?? []).map((d) => d.toLowerCase()),
	);
	const seen = new Set<string>();
	const cards: CandidateCard[] = [];
	for (const candidate of candidates) {
		if (!candidate.sourceUrl || seen.has(candidate.sourceUrl)) continue;
		seen.add(candidate.sourceUrl);
		const { status, hint } = evidenceOf(candidate);
		const domain =
			candidate.sourceDomain ?? hostOf(candidate.sourceUrl) ?? "unknown";
		const knownHumanGate = blocked.has(domain.toLowerCase());
		const title = candidate.title?.trim() || domain;
		const duration = durationLabel(candidate.durationMs);
		const resolution = resolutionLabel(candidate.width, candidate.height);
		const aspectRatio = candidate.aspectRatio?.trim() || null;
		const license = licenseLine(candidate.license);
		const detailsLine = [duration, resolution, aspectRatio, license]
			.filter((part): part is string => part !== null)
			.join(" · ");
		const hintLine =
			hint === "likely_importable"
				? "observed video, ready to import (acquisition still decides)"
				: knownHumanGate
					? "verification required before import can continue"
					: "page found, downloadable media not exposed";
		const userLine = detailsLine
			? `${title} — ${detailsLine}; ${hintLine}`
			: `${title} — ${hintLine}`;
		cards.push({
			sourceUrl: candidate.sourceUrl,
			title,
			sourceDomain: domain,
			previewUrl: candidate.previewUrl ?? null,
			evidenceStatus: status,
			availabilityHint: knownHumanGate ? "needs_verification" : hint,
			knownHumanGate,
			durationLabel: duration,
			resolutionLabel: resolution,
			aspectRatio,
			licenseLine: license,
			detailsLine,
			userLine,
		});
	}
	return {
		cards,
		requestedAssets: options.requestedAssets,
		presentedCount: cards.length,
	};
}

function hostOf(url: string): string | null {
	try {
		return new URL(url).hostname.toLowerCase();
	} catch {
		return null;
	}
}

// ── Selection: requested vs selected stay separate ───────────────

export interface QueuedSelection {
	sourceUrl: string;
	directMediaUrl?: string;
	mediaKind: "video" | "image";
}

export interface SelectionIntent {
	requestedAssets: number;
	/** Ordered, deduplicated selections — every one from the pool. */
	orderedSelections: QueuedSelection[];
}

export type SelectionInput = string | QueuedSelection;

/**
 * Bind a user selection to the presented pool. A URL that was never
 * presented is rejected, never acquired: the workflow cannot be talked
 * into fetching an address it did not see.
 */
export function createSelectionIntent(
	presented: CandidateCard[],
	selections: SelectionInput[],
	requestedAssets: number,
): SelectionIntent {
	const pool = new Set(presented.map((card) => card.sourceUrl));
	const ordered: QueuedSelection[] = [];
	for (const selection of selections) {
		const normalized: QueuedSelection =
			typeof selection === "string"
				? { sourceUrl: selection, mediaKind: "video" }
				: {
						sourceUrl: selection.sourceUrl,
						directMediaUrl: selection.directMediaUrl,
						mediaKind: selection.mediaKind,
					};
		if (!pool.has(normalized.sourceUrl)) {
			throw new Error(
				`WORKFLOW_UNKNOWN_CANDIDATE: ${normalized.sourceUrl} was never presented — select only from the presented cards`,
			);
		}
		if (!ordered.some((each) => each.sourceUrl === normalized.sourceUrl)) {
			ordered.push(normalized);
		}
	}
	if (ordered.length === 0) {
		throw new Error("WORKFLOW_EMPTY_SELECTION: select at least one card");
	}
	return { requestedAssets, orderedSelections: ordered };
}

// ── M2: sequential acquisition over the selection ────────────────

export type AcquisitionTerminal =
	| "imported"
	| "requires_human"
	| "unsupported"
	| "discarded"
	| "acquisition_failed"
	| "validation_failed";

export interface AcquisitionReportLike {
	terminal: string;
	asset_id?: string | null;
	reused_asset_id?: string | null;
	failure?: unknown;
	provenance?: { sha256?: string | null } | null;
	fulfillment?: unknown;
}

export interface QueuedSelection {
	sourceUrl: string;
	directMediaUrl?: string;
	mediaKind: "video" | "image";
}

export type AcquireFn = (input: {
	taskId: string;
	sourceUrl: string;
	directMediaUrl?: string;
	mediaKind: "video" | "image";
}) => Promise<AcquisitionReportLike>;

export interface AcquiredAsset {
	sourceUrl: string;
	assetId: string;
	reused: boolean;
}

export interface SkippedCandidate {
	sourceUrl: string;
	terminal: string;
	userLine: string;
}

export interface AwaitingHuman {
	sourceUrl: string;
	reason: string;
	/** Selections not yet attempted — re-invoke after resume to continue. */
	remainingSourceUrls: string[];
	userLine: string;
}

export type WorkflowStatus = "fulfilled" | "partial" | "awaiting_human";

export interface WorkflowProgress {
	requestedAssets: number;
	assets: AcquiredAsset[];
	skipped: SkippedCandidate[];
	awaitingHuman: AwaitingHuman | null;
	status: WorkflowStatus;
	/** The native fulfillment block, verbatim when the last report had one. */
	fulfillment: unknown;
	/** One human line per attempted selection, in attempt order. */
	progressLines: string[];
	userMessage: string;
}

function failureReason(failure: unknown): string {
	if (!failure || typeof failure !== "object") return "no reason given";
	const entries = Object.entries(failure as Record<string, unknown>);
	if (entries.length !== 1) return "no reason given";
	const [kind, detail] = entries[0];
	if (detail && typeof detail === "object") {
		const reason = (detail as Record<string, unknown>).reason;
		if (typeof reason === "string" && reason) return `${kind}: ${reason}`;
		const stage = (detail as Record<string, unknown>).stage;
		if (typeof stage === "string" && stage) return `${kind} at ${stage}`;
	}
	return kind;
}

function shortTitle(sourceUrl: string): string {
	try {
		return new URL(sourceUrl).hostname;
	} catch {
		return sourceUrl;
	}
}

/** Terminal → user-facing line. Never an internal code, never a verdict. */
export function terminalUserLine(
	terminal: string,
	sourceUrl: string,
	reused: boolean,
	failure: unknown,
): string {
	const where = shortTitle(sourceUrl);
	switch (terminal) {
		case "imported":
			return reused
				? `${where} was already in your library — no duplicate created.`
				: `${where} added to your Media Library.`;
		case "requires_human":
			return `${where} needs verification before import can continue.`;
		case "unsupported":
		case "discarded":
			return `${where} — page found, downloadable media not exposed. Skipped; checking the next selected source.`;
		case "acquisition_failed":
			return `${where} — the download failed (${failureReason(failure)}). Skipped; checking the next selected source.`;
		case "validation_failed":
			return `${where} — the received file was not valid media (${failureReason(failure)}). Skipped; checking the next selected source.`;
		default:
			return `${where} — acquisition ended as ${terminal}. Skipped; checking the next selected source.`;
	}
}

export function workflowUserMessage(progress: WorkflowProgress): string {
	const have = progress.assets.length;
	const want = progress.requestedAssets;
	if (progress.status === "fulfilled") {
		return `${have} of ${want} clips added to your Media Library.`;
	}
	if (progress.status === "awaiting_human" && progress.awaitingHuman) {
		return (
			`${have} of ${want} clips added. ` +
			`${progress.awaitingHuman.userLine} After confirmation, verification decides — not me.`
		);
	}
	return `${have} of ${want} clips added. Some selected sources could not provide downloadable media, so I continued through your selection.`;
}

const TERMINALS = new Set<string>([
	"imported",
	"requires_human",
	"unsupported",
	"discarded",
	"acquisition_failed",
	"validation_failed",
]);

/**
 * Walk the selection in order, acquiring one candidate at a time through
 * the EXISTING acquire command. Sequential — never parallel — so the
 * frozen attempt ledger, budgets and human gates behave exactly as in
 * single-acquire use.
 *
 * - Stops when unique assets reach the requested count.
 * - A requires_human PAUSES the queue: nothing further is attempted, and
 *   the caller must take over, confirm, resume, then re-invoke with the
 *   remaining selections. The gate is never retried.
 * - Every other non-import terminal moves to the next selection.
 */
export async function runAcquisitionQueue(
	deps: { acquire: AcquireFn },
	taskId: string,
	intent: SelectionIntent,
): Promise<WorkflowProgress> {
	const seenAssets = new Map<string, AcquiredAsset>();
	const skipped: SkippedCandidate[] = [];
	const attempted: string[] = [];
	const progressLines: string[] = [];
	let fulfillment: unknown = null;
	let awaitingHuman: AwaitingHuman | null = null;

	for (const selection of intent.orderedSelections) {
		if (seenAssets.size >= intent.requestedAssets) break;
		const sourceUrl = selection.sourceUrl;
		const report = await deps.acquire({
			taskId,
			sourceUrl,
			directMediaUrl: selection.directMediaUrl,
			mediaKind: selection.mediaKind,
		});
		attempted.push(sourceUrl);
		fulfillment = report.fulfillment ?? fulfillment;
		const terminal = report.terminal;

		if (terminal === "imported") {
			const assetId = report.asset_id ?? report.reused_asset_id ?? null;
			if (!assetId) {
				const userLine = terminalUserLine(
					"imported_without_asset",
					sourceUrl,
					false,
					null,
				);
				skipped.push({
					sourceUrl,
					terminal: "imported_without_asset",
					userLine,
				});
				progressLines.push(userLine);
				continue;
			}
			const reused = report.reused_asset_id != null;
			if (!seenAssets.has(assetId)) {
				seenAssets.set(assetId, {
					sourceUrl,
					assetId,
					reused,
				});
			}
			progressLines.push(terminalUserLine("imported", sourceUrl, reused, null));
			continue;
		}

		if (terminal === "requires_human") {
			const remaining = intent.orderedSelections
				.map((selection) => selection.sourceUrl)
				.filter((url) => !attempted.includes(url));
			awaitingHuman = {
				sourceUrl,
				reason: failureReason(report.failure),
				remainingSourceUrls: remaining,
				userLine: terminalUserLine(terminal, sourceUrl, false, report.failure),
			};
			// Pause. Not skip, not retry: the human owns what happens next.
			progressLines.push(awaitingHuman.userLine);
			break;
		}

		if (!TERMINALS.has(terminal)) {
			const userLine = terminalUserLine(
				terminal,
				sourceUrl,
				false,
				report.failure,
			);
			skipped.push({
				sourceUrl,
				terminal: `unknown_terminal:${terminal}`,
				userLine,
			});
			progressLines.push(userLine);
			continue;
		}

		{
			const userLine = terminalUserLine(
				terminal,
				sourceUrl,
				false,
				report.failure,
			);
			skipped.push({
				sourceUrl,
				terminal,
				userLine,
			});
			progressLines.push(userLine);
		}
	}

	const assets = [...seenAssets.values()];
	const status: WorkflowStatus =
		assets.length >= intent.requestedAssets
			? "fulfilled"
			: awaitingHuman
				? "awaiting_human"
				: "partial";
	const progress: WorkflowProgress = {
		requestedAssets: intent.requestedAssets,
		assets,
		skipped,
		awaitingHuman,
		status,
		fulfillment,
		progressLines,
		userMessage: "",
	};
	progress.userMessage = workflowUserMessage(progress);
	return progress;
}

// ── M3: library confirmation + web mirror ────────────────────────

export interface NativeLibraryRow {
	id: string;
	name: string;
	kind: string;
	duration: string;
	dimensions: string;
	path: string;
	size: string;
	size_bytes: number;
}

export interface NativeProbe {
	duration_ms: number | null;
	width: number | null;
	height: number | null;
	fps: number | null;
	error: string | null;
}

const ROW_KINDS = new Set(["video", "image", "audio"]);

/**
 * Confirm acquired ids against the authoritative native library rows.
 * Off-shell the lister resolves null and every id is "unverified" —
 * reported, never assumed present.
 */
export async function confirmLibraryAssets(
	listLibrary: () => Promise<NativeLibraryRow[] | null>,
	assetIds: string[],
): Promise<{ confirmed: string[]; missing: string[]; unverified: boolean }> {
	const rows = await listLibrary();
	if (!rows) return { confirmed: [], missing: [...assetIds], unverified: true };
	const ids = new Set(rows.map((row) => row.id));
	return {
		confirmed: assetIds.filter((id) => ids.has(id)),
		missing: assetIds.filter((id) => !ids.has(id)),
		unverified: false,
	};
}

/**
 * Mirror an already-imported native row into the web store so the EXISTING
 * placement path can resolve it. No bytes move, nothing is re-imported:
 * the row carries the native path the resolvers already prefer. Idempotent
 * by construction only when the caller checks first (see place tool).
 */
export function mirrorNativeRow(
	row: NativeLibraryRow,
	probe: NativeProbe,
): { asset: MediaAsset; upload: UploadedFile } | { error: string } {
	if (!ROW_KINDS.has(row.kind)) {
		return {
			error: `WORKFLOW_UNKNOWN_KIND: library row ${row.id} has kind ${row.kind} — refusing to guess how to place it`,
		};
	}
	if (probe.error) {
		return { error: `WORKFLOW_UNPROBED_ASSET: ${probe.error}` };
	}
	const kind = row.kind as "video" | "image" | "audio";
	const duration =
		typeof probe.duration_ms === "number" && probe.duration_ms > 0
			? probe.duration_ms / 1000
			: undefined;
	const asset: MediaAsset = {
		id: row.id,
		name: row.name,
		kind,
		duration,
		width: probe.width ?? undefined,
		height: probe.height ?? undefined,
		fps: probe.fps ?? undefined,
		nativePath: row.path,
	};
	const upload: UploadedFile = {
		id: row.id,
		fileName: row.name,
		filePath: row.path,
		fileSize: row.size_bytes ?? 0,
		contentType:
			kind === "video"
				? "video/mp4"
				: kind === "audio"
					? "audio/mpeg"
					: "image/png",
		type: kind,
		objectUrl: "",
		status: "completed",
		progress: 100,
		createdAt: Date.now(),
		duration,
		width: probe.width ?? undefined,
		height: probe.height ?? undefined,
		fps: probe.fps ?? undefined,
		folderId: null,
		nativePath: row.path,
	};
	return { asset, upload };
}

/** The web mirror's folder for Agent X browser acquisitions. */
export const AGENT_BROWSER_FOLDER_ID = "agent-browser";
export const AGENT_BROWSER_FOLDER_NAME = "Agent Browser";

/**
 * Mirror one already-imported native row into the web store under the Agent
 * Browser folder. No bytes move, nothing is re-imported: the row carries the
 * native path the resolvers already prefer. Existing mirrors are only
 * regrouped, never duplicated.
 */
export async function mirrorLibraryRowForAgentBrowser(
	assetId: string,
	rows: NativeLibraryRow[] | null,
): Promise<boolean> {
	const row = rows?.find((candidate) => candidate.id === assetId);
	if (!row) return false;
	const state = engineStore.getState();
	const folder = (state.folders ?? []).find(f => f.id === AGENT_BROWSER_FOLDER_ID || f.name === AGENT_BROWSER_FOLDER_NAME);
	const folderId = folder?.id ?? AGENT_BROWSER_FOLDER_ID;
	const commands: EditorCommand[] = folder ? [] : [addFolder({
		id: folderId, name: AGENT_BROWSER_FOLDER_NAME, createdAt: Date.now(),
	})];
	const hasAsset = state.mediaAssets?.some((asset) => asset.id === assetId);
	const upload = state.uploads?.find((item) => item.id === assetId);
	if (!hasAsset || !upload) {
		const probe = await nativeMediaClient.probeMedia(row.path) as NativeProbe | null;
		if (!probe) return false;
		const mirrored = mirrorNativeRow(row, probe);
		if ("error" in mirrored) return false;
		if (!hasAsset) commands.push(addMediaAsset(mirrored.asset));
		if (!upload) commands.push(addUpload({ ...mirrored.upload, folderId }));
	}
	if (upload && upload.folderId !== folderId) commands.push(moveFileToFolder(assetId, folderId));
	if (commands.length && await dispatchEditorCommands(commands) !== true) return false;
	// Placement resolves against the UI projection, which can lag the receipt.
	return nativeProjectionTransactions.getStatus().status === "pending"
		? nativeProjectionTransactions.waitForReconciled()
		: !nativeProjectionTransactions.isEditingBlocked();
}

// ── Tools ────────────────────────────────────────────────────────

function failure(error: unknown) {
	return {
		ok: false,
		error: error instanceof Error ? error.message : String(error),
	};
}

function result(value: unknown) {
	return { ok: true, ...(value as Record<string, unknown>) };
}

const candidateSchema = z.object({
	sourceUrl: z.string().min(1),
	title: z.string().optional(),
	sourceDomain: z.string().optional(),
	previewUrl: z.string().optional(),
	observedVideo: z.boolean().optional(),
	observedImageOnly: z.boolean().optional(),
	durationMs: z.number().optional(),
	width: z.number().optional(),
	height: z.number().optional(),
	aspectRatio: z.string().optional(),
	license: z.string().optional(),
});

export function buildMediaWorkflowTools() {
	return {
		browser_media_present: tool({
			description:
				"Present frozen research candidates as user-facing cards (M1). Pure projection: title, source, preview, observed-video evidence and an availability HINT — never an acquisition verdict. Takes candidates exactly as browser_research_expand returned them, plus the requested asset count. Performs no acquisition and no native calls.",
			inputSchema: zodSchema(
				z.object({
					candidates: z
						.array(candidateSchema)
						.min(1)
						.describe("Candidates exactly as expand returned them."),
					requestedAssets: z
						.number()
						.int()
						.min(1)
						.describe("How many validated assets fulfill the request."),
					blockedDomains: z
						.array(z.string())
						.optional()
						.describe("Blocked domains from browser_research_status, if any."),
				}),
			),
			execute: async ({ candidates, requestedAssets, blockedDomains }) => {
				try {
					return result(
						presentCandidates(candidates, { requestedAssets, blockedDomains }),
					);
				} catch (error) {
					return failure(error);
				}
			},
		}),
		browser_media_acquire: tool({
			description:
				"Acquire an ordered user selection through the EXISTING research acquisition command, one candidate at a time (M2/M3). Every sourceUrl must come from the presented cards — unknown URLs are rejected, never fetched. Reads each native terminal and routes it: imported counts (reused counts once, no duplicates), unsupported/discarded/failed move to the next selection, requires_human PAUSES the queue for takeover + verified resume (never retried). Reports honest progress: fulfilled, partial, or awaiting_human. Confirm acquired ids against the native library afterwards.",
			inputSchema: zodSchema(
				z.object({
					taskId: z
						.string()
						.min(1)
						.describe("The task_id from browser_research_start."),
					selections: z
						.array(
							z.object({
								sourceUrl: z.string().min(1),
								directMediaUrl: z.string().min(1).optional(),
								mediaKind: z.enum(["video", "image"]).default("video"),
							}),
						)
						.min(1)
						.describe("Ordered selection of presented cards."),
					presentedSourceUrls: z
						.array(z.string().min(1))
						.min(1)
						.describe(
							"The full presented pool from browser_media_present. A selection URL outside this pool is rejected, never fetched.",
						),
					requestedAssets: z
						.number()
						.int()
						.min(1)
						.describe("How many unique validated assets fulfill the request."),
				}),
			),
			execute: async ({
				taskId,
				selections,
				presentedSourceUrls,
				requestedAssets,
			}) => {
				try {
					// Bind the selection to the presented pool. Only
					// provenance_urls the workflow itself presented may be
					// acquired — anything else is rejected before any call.
					// (Native enforces task membership again as backstop.)
					const presented = presentCandidates(
						presentedSourceUrls.map((sourceUrl) => ({ sourceUrl })),
						{ requestedAssets },
					);
					const intent = createSelectionIntent(
						presented.cards,
						selections,
						requestedAssets,
					);
					const progress = await runAcquisitionQueue(
						{
							acquire: async (input) =>
								(await browserService.researchAcquire({
									taskId,
									sourceUrl: input.sourceUrl,
									directMediaUrl: input.directMediaUrl,
									mediaKind: input.mediaKind,
								})) as AcquisitionReportLike,
						},
						taskId,
						intent,
					);
					const rows = (await nativeMediaClient.getMedia()) as
						| NativeLibraryRow[]
						| null;
					const library = await confirmLibraryAssets(
						async () => rows,
						progress.assets.map((asset) => asset.assetId),
					);
					// Confirmed browser assets must be visible in the Media panel
					// under the existing Agent Browser grouping — not only in
					// the native store the panel cannot read.
					let mirrored = 0;
					for (const assetId of library.confirmed) {
						if (await mirrorLibraryRowForAgentBrowser(assetId, rows)) {
							mirrored += 1;
						}
					}
					return result({
						progress,
						library,
						mirrored,
						agentBrowserFolder: AGENT_BROWSER_FOLDER_ID,
					});
				} catch (error) {
					return failure(error);
				}
			},
		}),
		browser_media_place: tool({
			description:
				"Place an acquired library asset on the timeline through the EXISTING add_to_timeline path (M4). Resolves the asset in uploads/library first; when only the native library row exists, mirrors that already-imported row into the web store (no bytes move, no re-import) and then delegates placement — including verification — to the existing tool. Approval is required, like every timeline mutation.",
			needsApproval: requiresApproval("browser_media_place"),
			inputSchema: zodSchema(
				z.object({
					assetRef: z
						.string()
						.min(1)
						.describe("The acquired asset id (or library name)."),
					targetTrackId: z.string().optional(),
					placement: z.enum(["playhead", "end", "time"]).optional(),
					dropTimeMs: z.number().min(0).optional(),
				}),
			),
			execute: async ({ assetRef, targetTrackId, placement, dropTimeMs }) => {
				try {
					const { resolveMediaStrict } = await import("./resolve");
					let mirrored = false;
					if (!resolveMediaStrict(assetRef).match) {
						// Only native-row mirroring may create web state here,
						// and only for an id the native library already holds.
						const rows = (await nativeMediaClient.getMedia()) as
							| NativeLibraryRow[]
							| null;
						const row = rows?.find((candidate) => candidate.id === assetRef);
						if (!row) {
							return {
								ok: false,
								error: `Media asset not found: ${assetRef} is in neither the project media nor the native library.`,
							};
						}
						if (!await mirrorLibraryRowForAgentBrowser(row.id, rows)) {
							return { ok: false, error: "The library asset could not be confirmed in the project view. Refresh the project before placing it." };
						}
						mirrored = true;
					}
					const { buildTimelineTools } = await import("./timeline-tools");
					// Resolve placement deterministically at execute time, the
					// same way browser_add_to_timeline does — the workflow
					// never guesses a track or a position.
					const live = engineStore.getState();
					const tracks = Object.values(live.tracks ?? {}).map((t) => ({
						id: t.id,
						kind: t.type,
					}));
					const playheadMs = live.ui?.playheadTime ?? 0;
					const ends: Record<string, number> = {};
					for (const clip of Object.values(live.clips ?? {})) {
						if (clip.type !== "video" && clip.type !== "audio") continue;
						const cur = ends[clip.trackId];
						const stop = clip.display?.to ?? 0;
						if (cur === undefined || stop > cur) ends[clip.trackId] = stop;
					}
					const resolved = resolvePlacementInput(
						{ targetTrackId, placement, dropTimeMs },
						tracks,
						playheadMs,
						ends,
					);
					if ("needsQuestion" in resolved) {
						return needsInputResult({
							tool: "browser_media_place",
							kind: resolved.kind,
							resolved: { assetRef },
							missing: resolved.missing,
							question: resolved.question,
							...(resolved.candidates
								? { candidates: resolved.candidates }
								: {}),
						});
					}
					// Delegate to the existing tool implementation (not its
					// SDK wrapper): same resolution, same placement, same
					// verification semantics — no second timeline path.
					const timelineTools = buildTimelineTools() as unknown as {
						add_to_timeline: {
							execute: (input: {
								fileName?: string;
								fileId?: string;
								trackId?: string;
								positionMs?: number;
							}) => Promise<{
								ok: boolean;
								error?: string | null;
								clipId?: string | null;
								committed?: boolean;
							} | null>;
						};
					};
					const placed = await timelineTools.add_to_timeline.execute({
						fileId: assetRef,
						trackId: resolved.targetTrackId,
						positionMs: resolved.dropTimeMs,
					});
					if (!placed?.ok) {
						return {
							ok: false,
							committed: placed?.committed,
							clipId: placed?.clipId ?? null,
							error:
								(placed as { error?: string } | null)?.error ??
								"The existing timeline path did not place the asset; nothing was placed.",
						};
					}
					// INVARIANT: re-read the landed clip from live state instead
					// of trusting the success flag.
					const landed = placed.clipId
						? (engineStore.getState().clips[placed.clipId] ?? null)
						: null;
					const landedTrack = landed?.trackId ?? null;
					const landedFrom = landed?.display?.from ?? null;
					return {
						ok: true,
						verified:
							landedTrack === resolved.targetTrackId &&
							typeof landedFrom === "number" &&
							Math.abs(landedFrom - resolved.dropTimeMs) <= 1,
						changed: Boolean(landed),
						clipId: placed.clipId ?? null,
						trackId: landedTrack,
						from: landedFrom,
						mirrored,
					};
				} catch (error) {
					return failure(error);
				}
			},
		}),
	};
}
