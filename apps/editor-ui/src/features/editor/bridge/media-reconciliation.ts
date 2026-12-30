/**
 * bridge/media-reconciliation.ts
 *
 * Reconcile the media library against the ACTIVE PROJECT's storage.
 *
 * WHY THIS EXISTS
 * ---------------
 * A media row, a media asset record and a clip's `src` are THREE separate
 * records, written by different code paths. Nothing used to reconcile them, so
 * a row could keep pointing at a file OUTSIDE the project while the project
 * already held the identical content in its own content-addressed storage.
 *
 * The native resolver then refused the clip — correctly, by its own rule:
 *
 *     "clip 949015a11f15423198bfe references asset 34fe9669-…,
 *      which is not registered in project 0b4858d524a04ca2ba7bf"
 *
 * and the frame rendered as a blank texture with a "clip not shown" badge,
 * while the audio companion (ingested fresh, and therefore registered) played
 * fine. The scope check was doing its job; there was simply no repair path.
 *
 * WHAT IT DOES
 * ------------
 * For every upload row whose file lives OUTSIDE the project's assets dir:
 *
 * 1. Prepare a replacement in project storage without registering it.
 * 2. Submit the row, asset and matching clip references in one fenced batch.
 * 3. Reconcile the native result before adopting the next row.
 *
 * NOTHING IS DELETED. A row that cannot be adopted keeps its reference and is
 * reported as a skip, so the boot log attributes a black clip instead of
 * silently keeping one.
 *
 * ADOPTION HAPPENS ONCE PER LOGICAL ASSET
 * ---------------------------------------
 * Step 1 is skipped when the project already registers this row's id. That
 * check cannot be `isInsideProjectAssets`: a linked source (>= 2 GiB) is never
 * copied, so its row names an outside path forever. Without the id check every
 * boot re-imported the linked file and registered a new `MediaAsset` UUID that
 * no row referenced (runtime evidence, 2026-12-04). `decideAdoption` owns that
 * rule, including the two disagreement cases it must NOT resolve silently.
 *
 * WHY THE FACADE, NOT `engineStore.dispatch`
 * ------------------------------------------
 * The clip `src` rewrite is the load-bearing write: it is what tells the
 * renderer the clip's media is a project-owned path instead of an
 * out-of-project one. The fenced dispatch facade submits the related
 * commands together and awaits the native outcome.
 */

import { addMediaAsset, updateDetails, updateUpload } from "../engine/commands";
import { engineStore, type EditorCommand, type Project } from "../engine/engine-core";
import {
  captureOwnedEditSnapshot, isOwnedEditCurrent, reconcileOwnedEdit, stableEditJson,
  submitOwnedNativeBatch,
} from "./dispatch-facade";
import { isNativeShell } from "./native-event-bridge";
import { nativeProjectionTransactions } from "./native-projection-transactions";
import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "./project-switch";
import { nativeFileUrl } from "./native-asset-url";
import {
	type NativeMediaClient,
	nativeMediaClient,
} from "./native-media-client";

export interface MediaReconciliationSkip {
	/** Upload id or clip id that was left behind. */
	id: string;
	/** Machine-stable reason. */
	reason: string;
}

export interface MediaReconciliationOutcome {
	/** Rows adopted into project storage. */
	adoptedUploads: number;
	/** Clips re-pointed at a project-owned copy. */
	relinkedClips: number;
	/** Everything left behind, named. */
	skipped: MediaReconciliationSkip[];
}

/**
 * What to do with ONE row that lives outside the project's assets dir.
 *
 * WHY A SEPARATE DECISION
 * -----------------------
 * Adoption is only meaningful ONCE per logical asset. A linked source (a file
 * at or above `MAX_BLOB_UPLOAD_BYTES`) is never copied into project storage,
 * so its row keeps pointing outside the assets dir FOREVER — which means
 * `isInsideProjectAssets` can never be the thing that stops a second adoption.
 * The previous implementation therefore re-imported the same linked file on
 * every boot and registered a fresh `MediaAsset` UUID each time: the upload
 * row stayed singular while the native project accumulated one unreferenced
 * asset per open (proven at runtime, 2026-12-04, F3 linked-media audit).
 *
 * The identity that must be idempotent is the LOGICAL asset: the row's stable
 * id. Matching by path alone would merge two distinct rows that happen to name
 * the same file; matching by filename would be worse still.
 *
 * The three outcomes are deliberately conservative:
 *
 * - `adopt`      — no registration exists for this id and no OTHER id owns the
 *                  path; the caller imports and registers.
 * - `skip`       — the id is already registered at the same path. Nothing to
 *                  do, and no report: this is the steady state of a linked row.
 * - `skip`+reason— a registration exists but the facts disagree. We neither
 *                  import (that would mint another orphan) nor merge (identity
 *                  semantics are not established here). The caller records the
 *                  conflict so a boot log attributes it instead of hiding it.
 */
export type AdoptionDecision =
	| { action: "adopt" }
	| {
			action: "skip";
			reason?: "id-path-conflict" | "path-registered-under-other-id";
	  };

/**
 * Index the project's registered assets for `decideAdoption`.
 *
 * A registered asset with no stored path still OCCUPIES its id: the id is
 * taken, so a row reusing it is a disagreement, not an invitation to import.
 * That is why `registeredById` carries `null` rather than dropping the entry.
 */
export function indexRegisteredAssets(
	assets: Array<{ id?: unknown; nativePath?: unknown }>,
): {
	registeredById: Map<string, string | null>;
	registeredByPath: Map<string, string[]>;
} {
	const registeredById = new Map<string, string | null>();
	const registeredByPath = new Map<string, string[]>();
	for (const asset of assets) {
		if (!asset || typeof asset.id !== "string" || !asset.id) continue;
		const stored =
			typeof asset.nativePath === "string" && asset.nativePath.trim()
				? asset.nativePath.trim()
				: null;
		registeredById.set(asset.id, stored);
		if (stored) {
			const key = normalizeForCompare(stored);
			const ids = registeredByPath.get(key);
			if (ids) ids.push(asset.id);
			else registeredByPath.set(key, [asset.id]);
		}
	}
	return { registeredById, registeredByPath };
}

export function decideAdoption(args: {
	/** The row's stable id — the logical asset identity. */ rowId: string;
	/** The file the row names, as stored. */
	sourcePath: string;
	/** Registered asset id → its stored path (`null` when it has none). */
	registeredById: Map<string, string | null>;
	/** Normalised stored path → every registered id that names it. */
	registeredByPath: Map<string, string[]>;
}): AdoptionDecision {
	const normalised = normalizeForCompare(args.sourcePath);
	if (args.registeredById.has(args.rowId)) {
		const registeredPath = args.registeredById.get(args.rowId) ?? null;
		if (
			registeredPath === null ||
			normalizeForCompare(registeredPath) !== normalised
		) {
			// The id is taken by a DIFFERENT file. Importing would register a
			// second asset for one id; adopting silently would hide that the
			// row and the project disagree about what this asset is.
			return { action: "skip", reason: "id-path-conflict" };
		}
		return { action: "skip" };
	}
	if ((args.registeredByPath.get(normalised) ?? []).length > 0) {
		// The bytes are already registered under another id. Whether those two
		// ids are one asset or two is a product decision (F3 storage policy),
		// not something reconciliation may decide by importing again.
		return { action: "skip", reason: "path-registered-under-other-id" };
	}
	return { action: "adopt" };
}

/**
 * True when `candidate` names a file inside the project's assets dir.
 *
 * The comparison is case-insensitive on Windows only: a case-sensitive
 * comparison on macOS would reject a legitimately-cased path, and a
 * case-INsensitive one on macOS would accept a path that is not the same
 * file. Windows paths are compared with both separators normalised so a
 * stored `C:\a\b` and a reported `C:/a/b` are the same directory.
 */
export function isInsideProjectAssets(
	assetsDir: string,
	candidate: string,
): boolean {
	const base = normalizeForCompare(assetsDir);
	const target = normalizeForCompare(candidate);
	if (!base || !target) return false;
	if (target === base) return true;
	return target.startsWith(`${base}/`);
}

function normalizeForCompare(value: string): string {
	let out = value.trim().replace(/\\/g, "/");
	while (out.length > 1 && out.endsWith("/")) out = out.slice(0, -1);
	if (
		typeof navigator !== "undefined" &&
		/windows/i.test(navigator.userAgent)
	) {
		out = out.toLowerCase();
	}
	return out;
}

/**
 * The filesystem path behind a Tauri asset-protocol URL.
 *
 * `nativeFileUrl` produces `http://asset.localhost/<encoded>` on Windows and
 * `asset://localhost/<encoded>` elsewhere; both carry the absolute path
 * percent-encoded. A row that kept such a URL but lost its `nativePath` can
 * still be located, and therefore still adopted.
 */
export function pathBehindAssetUrl(url: string): string | null {
	const trimmed = url.trim();
	// Tauri v2 writes `http://asset.localhost/<encoded>` on Windows and
	// `asset://localhost/<encoded>` elsewhere. Only those two hosts carry a
	// local path; any other host is a REMOTE url and names no file here.
	const match =
		/^[a-z][a-z0-9+.-]*:\/\/(asset\.localhost|localhost)\/(.*)$/i.exec(trimmed);
	if (!match) return null;
	const encoded = match[2];
	if (!encoded) return null;
	try {
		return decodeURIComponent(encoded);
	} catch {
		return null;
	}
}

/** The file a media row points at, whichever field carries it. */
export function rowSourcePath(row: {
	nativePath?: string | null;
	objectUrl?: string | null;
}): string | null {
	const native = row.nativePath?.trim();
	if (native) return native;
	const url = row.objectUrl?.trim();
	if (!url) return null;
	return pathBehindAssetUrl(url);
}

/**
 * Adopt every media row that lives outside the project and re-point the clips
 * that referenced it.
 *
 * `assetsDir` MUST be the ACTIVE project's assets directory. The first
 * `octavius_assets_init` of the boot sequence runs BEFORE the project is
 * hydrated, so it names the pre-hydrate project; the caller must ask again
 * once the project is the hydrated one.
 */
export async function reconcileProjectMedia(
	assetsDir: string,
	client: NativeMediaClient = nativeMediaClient,
  relink: typeof relinkUploadMedia = relinkUploadMedia,
): Promise<MediaReconciliationOutcome> {
	const outcome: MediaReconciliationOutcome = {
		adoptedUploads: 0,
		relinkedClips: 0,
		skipped: [],
	};
	if (!assetsDir || !assetsDir.trim()) return outcome;

	const state = engineStore.getState() as unknown as {
		uploads?: Array<{
			id: string;
			fileName?: string;
			objectUrl?: string | null;
			nativePath?: string | null;
		}>;
		mediaAssets?: Array<{ id: string; nativePath?: string | null }>;
		clips?: Record<
			string,
			{
				id: string;
				assetId?: string | null;
				details?: { src?: unknown; nativePath?: unknown };
			}
		>;
	};
	const uploads = state.uploads ?? [];

	// What the project ALREADY holds, indexed both ways the decision needs:
	// by logical id (the row's identity) and by stored path (to refuse a
	// second id for bytes the project already registered).
	const { registeredById, registeredByPath } = indexRegisteredAssets(
		state.mediaAssets ?? [],
	);

  const generation = getProjectSwitchGeneration();
  for (const upload of uploads) {
    if (isProjectSwitchInProgress() || generation !== getProjectSwitchGeneration()) {
      outcome.skipped.push({ id: upload.id, reason: "project-changed" });
      break;
    }
    const sourcePath = rowSourcePath(upload);
    if (!sourcePath || isInsideProjectAssets(assetsDir, sourcePath)) continue;
    const decision = decideAdoption({
      rowId: upload.id, sourcePath, registeredById, registeredByPath,
    });
    if (decision.action === "skip") {
      if (decision.reason) outcome.skipped.push({ id: upload.id, reason: decision.reason });
      continue;
    }
    const result = await relink(upload.id, sourcePath, { client, skipProbe: true });
    if (!result.ok) {
      outcome.skipped.push({ id: upload.id, reason: "adopt-error:" + (result.reason ?? "unknown") });
      continue;
    }
    const current = engineStore.getState().uploads.find(u => u.id === upload.id);
    const storedPath = current ? rowSourcePath(current) : null;
    if (storedPath) {
      registeredById.set(upload.id, storedPath);
      const key = normalizeForCompare(storedPath);
      const ids = registeredByPath.get(key);
      if (ids) ids.push(upload.id);
      else registeredByPath.set(key, [upload.id]);
    }
    outcome.adoptedUploads++;
    outcome.relinkedClips += result.relinkedClips;
  }

	return outcome;
}

// ── F-09 user-facing relink (moved/missing source files) ────────────────────
//
// Adoption above runs at boot for rows that live outside the project. It does
// nothing when the file MOVED after import: the row still names the old path,
// `importMedia(oldPath)` fails, and the row is skipped forever with no way
// for the user to point it at the replacement. The functions below are that
// recovery path. Identity rules mirror adoption exactly: the row id stays
// the asset id (ADD_MEDIA_ASSET replaces in place by id), clips re-point by
// their old src/nativePath keys, and nothing is dispatched until the
// replacement has been probed AND imported successfully — a bad replacement
// path therefore leaves project state byte-identical.

export interface MediaRelinkOutcome {
	ok: boolean;
	/** Machine-stable failure reason when `ok` is false. */
	reason?: string;
	/** Clips re-pointed at the replacement's stored copy. */
	relinkedClips: number;
	skipped: MediaReconciliationSkip[];
}

export interface MediaRelinkDeps {
  client: NativeMediaClient;
  capture?: typeof captureOwnedEditSnapshot;
  submit?: typeof submitOwnedNativeBatch;
  /** Preparation itself probes; boot adoption can avoid a duplicate probe. */
  skipProbe?: boolean;
}

const defaultRelinkDeps = (): MediaRelinkDeps => ({ client: nativeMediaClient });

/**
 * Upload ids whose stored source path no longer resolves (probe error).
 * Rows with no filesystem path (web blobs) are skipped — there is nothing
 * to probe — and an IPC-level probe failure is treated as unknown, never
 * as missing evidence.
 */
export async function findMissingUploads(
	client: NativeMediaClient = nativeMediaClient,
): Promise<string[]> {
	const state = engineStore.getState() as unknown as {
		uploads?: Array<{ id: string; nativePath?: string | null; objectUrl?: string | null }>;
	};
	const missing: string[] = [];
	for (const upload of state.uploads ?? []) {
		const sourcePath = rowSourcePath(upload);
		if (!sourcePath) continue;
		let probe: Awaited<ReturnType<NativeMediaClient["probeMedia"]>>;
		try {
			probe = await client.probeMedia(sourcePath);
		} catch {
			continue;
		}
		if (probe && probe.error) missing.push(upload.id);
	}
	return missing;
}

/**
 * Point one upload row (and the clips referencing it) at a user-chosen
 * replacement file, preserving the row/asset identity. Directory-wide
 * matching is deliberately NOT done here: no filename-similarity guessing,
 * no silent substitution — the user picks each replacement explicitly.
 */
/** Plan by asset identity. Legacy path-only clips are eligible only when
 * the old reference identifies exactly one logical asset.
 */
export function planRelinkMedia(
  state: Project, uploadId: string, imported: import("./native-media-client").NativeImportResult & { probe?: unknown },
): { commands: EditorCommand[]; count: number } | null {
  const upload = state.uploads.find(u => u.id === uploadId);
  if (!upload || !imported.path) return null;
  const oldPath = rowSourcePath(upload);
  const oldUrl = upload.objectUrl?.trim() ?? "";
  const storedPath = imported.path;
  const storedUrl = nativeFileUrl(storedPath);
  const samePath = (path: string) => (!!oldPath && path === oldPath) || (!!oldUrl && path === oldUrl);
  const ambiguous = state.uploads.some(u => u.id !== uploadId && samePath(rowSourcePath(u) ?? "")) ||
    (state.mediaAssets ?? []).some(a => a.id !== uploadId && samePath(a.nativePath?.trim() ?? ""));
  const commands: EditorCommand[] = [];
  const patch = {
    nativePath: storedPath, filePath: storedPath, objectUrl: storedUrl,
    ...(imported.probe ? { probe: imported.probe as Project["uploads"][number]["probe"] } : {}),
    duration: typeof imported.duration_ms === "number" ? imported.duration_ms / 1000 : undefined,
    width: imported.width ?? undefined, height: imported.height ?? undefined, fps: imported.fps ?? undefined,
    fileName: imported.source_name || imported.name || upload.fileName,
    fileSize: imported.size_bytes ?? undefined, persistStatus: "persisted" as const,
  };
  if (Object.entries(patch).some(([key, value]) => value !== undefined &&
      stableEditJson((upload as unknown as Record<string, unknown>)[key]) !== stableEditJson(value))) {
    commands.push(updateUpload(uploadId, patch));
  }
  commands.push(addMediaAsset({
    id: uploadId, name: imported.source_name || imported.name || upload.fileName || "Media",
    kind: imported.kind === "image" || imported.kind === "audio" ? imported.kind : "video",
    duration: typeof imported.duration_ms === "number" ? imported.duration_ms / 1000 : undefined,
    width: imported.width ?? undefined, height: imported.height ?? undefined, fps: imported.fps ?? undefined,
    nativePath: storedPath,
    ...(imported.probe ? { probe: imported.probe as NonNullable<Project["mediaAssets"]>[number]["probe"] } : {}),
    ...(imported.storage_mode === "linked" || imported.storage_mode === "managed"
      ? { storageMode: imported.storage_mode } : {}),
    ...(imported.content_hash ? { contentHash: imported.content_hash } : {}),
    ...(typeof imported.size_bytes === "number" ? { sizeBytes: imported.size_bytes } : {}),
  }));
  let count = 0;
  for (const clip of Object.values(state.clips)) {
    const src = typeof clip.details?.src === "string" ? clip.details.src.trim() : "";
    const path = typeof clip.details?.nativePath === "string" ? clip.details.nativePath.trim() : "";
    const pathMatch = samePath(src) || samePath(path);
    if (clip.assetId ? clip.assetId !== uploadId : !pathMatch) continue;
    if (!clip.assetId && ambiguous) return null;
    if (src === storedUrl && path === storedPath) continue;
    commands.push(updateDetails(clip.id, { src: storedUrl, nativePath: storedPath }));
    count++;
  }
  return { commands, count };
}

/** Prepare without mutating the Store, then publish one fenced transaction. */
export async function relinkUploadMedia(
  uploadId: string, replacementPath: string, deps: MediaRelinkDeps = defaultRelinkDeps(),
): Promise<MediaRelinkOutcome> {
  const fail = (reason: string): MediaRelinkOutcome => ({
    ok: false, reason, relinkedClips: 0, skipped: [],
  });
  const replacement = replacementPath?.trim();
  if (!replacement) return fail("empty-replacement-path");
  const owner = await (deps.capture ?? captureOwnedEditSnapshot)();
  if (!owner?.fence || !isOwnedEditCurrent(owner)) return fail("project-changed");
  if (!owner.project.uploads.some(u => u.id === uploadId)) return fail("upload-not-found");
  if (!deps.client.prepareRelinkMedia) return fail("native-unavailable");
  try {
    if (!deps.skipProbe) {
      const probe = await deps.client.probeMedia(replacement);
      if (!probe) return fail("native-unavailable");
      if (probe.error) return fail(`probe-error:${probe.error}`);
    }
    if (!isOwnedEditCurrent(owner)) return fail("project-changed");
    const imported = await deps.client.prepareRelinkMedia(replacement, owner.fence.epoch);
    if (!imported?.path) return fail("import-no-path");
    if (!isOwnedEditCurrent(owner)) return fail("project-changed");
    const plan = planRelinkMedia(owner.project, uploadId, imported);
    if (!plan) return fail("ambiguous-asset-reference");
    const result = await (deps.submit ?? submitOwnedNativeBatch)(plan.commands, owner.fence);
    if (isNativeShell()) {
      if (result.status === "committed") await reconcileOwnedEdit(owner);
      nativeProjectionTransactions.request(owner.generation);
    }
    if (result.status !== "committed") return fail(result.status === "unknown"
      ? `outcome-unknown:${result.transactionId}` : "native-dispatch-rejected");
    return { ok: true, relinkedClips: plan.count, skipped: [] };
  } catch (error) {
    return fail(`relink-error:${error instanceof Error ? error.message : String(error)}`);
  }
}
