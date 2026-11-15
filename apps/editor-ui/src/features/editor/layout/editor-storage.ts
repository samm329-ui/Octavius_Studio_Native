import type { Project, Clip, FontData } from "../engine/engine-core";
import { createEmptyProject } from "../engine/engine-core";
import { isLumetriColorParams, createLumetriColorParams } from "../engine/lumetri-types";
import { nativeFileUrl } from "../bridge/native-asset-url";
import { normalizeAdjustmentEffects } from "../engine/adjustment-effects";
import { normalizePersistedFonts } from "../utils/fonts";

export const PROJECT_STORAGE_KEY = "acs_project_v1";
export const PROJECT_SAVE_DEBOUNCE_MS = 800;

export function validateProjectLumetri(project: Project): Project {
	const validatedClips = { ...project.clips };
	let hasChanges = false;

	for (const [clipId, clip] of Object.entries(validatedClips)) {
		const appliedEffects = clip.appliedEffects || [];
		const lumetriEffect = appliedEffects.find(
			(e) => e.kind === "lumetri-color",
		);

		if (lumetriEffect && lumetriEffect.params) {
			if (!isLumetriColorParams(lumetriEffect.params)) {
				const defaultLumetri = createLumetriColorParams();
				lumetriEffect.params = defaultLumetri;
				hasChanges = true;
				console.log(`[Editor] Fixed invalid Lumetri in clip ${clipId}`);
			}
		}
	}

	return hasChanges ? { ...project, clips: validatedClips } : project;
}

export function saveProjectToStorage(project: Project): void {
	try {
		localStorage.setItem(PROJECT_STORAGE_KEY, JSON.stringify(project));
	} catch {
		// storage unavailable / quota exceeded
	}
}

export function loadProjectFromStorage(): Project {
	try {
		const raw = localStorage.getItem(PROJECT_STORAGE_KEY);
		if (!raw) return createEmptyProject();

		const parsed = JSON.parse(raw) as Partial<Project>;
		if (
			parsed &&
			typeof parsed === "object" &&
			parsed.clips &&
			parsed.tracks &&
			parsed.sequences
		) {
			const rootSeqId =
				parsed.rootSequenceId || Object.keys(parsed.sequences || {})[0];
			const seq = rootSeqId ? parsed.sequences?.[rootSeqId] : null;

			if (!rootSeqId || !seq) {
				console.log("Invalid project in storage, creating empty");
				return createEmptyProject();
			}

			const validUploads = (parsed.uploads || []).filter((upload) => {
				if (!upload.objectUrl) return false;
				if (upload.type === "adjustment" || upload.type === "colormatte") return false;
				if (upload.nativePath) return true;
				return !upload.objectUrl.startsWith("blob:");
			});

			const nativePathByAssetId = new Map<string, string>();
			for (const upload of validUploads) {
				if (upload.nativePath) nativePathByAssetId.set(upload.id, upload.nativePath);
			}

			const validClipIds = new Set<string>();
			const validClips = { ...parsed.clips };
			for (const [clipId, clip] of Object.entries(validClips)) {
				const clipAny = clip as any;
				if (clipAny?.type === "adjustment" || clipAny?.type === "colormatte") {
					delete validClips[clipId];
					continue;
				}
				const src = clipAny?.details?.src || clipAny?.metadata?.previewUrl;
				const nativePath = clipAny?.assetId ? nativePathByAssetId.get(clipAny.assetId) : undefined;
				if (nativePath && typeof src === "string" && src.startsWith("blob:")) {
					const resolved = nativeFileUrl(nativePath);
					clipAny.details = { ...clipAny.details, src: resolved };
					clipAny.metadata = { ...clipAny.metadata, previewUrl: resolved };
					validClipIds.add(clipId);
				} else if (src && !src.startsWith("blob:")) {
					validClipIds.add(clipId);
				} else {
					delete validClips[clipId];
				}
			}

			const validMediaAssets = (parsed.mediaAssets || []).filter(
				(asset: any) => {
					if (!asset) return false;
					const identity = asset.nativePath || asset.sourceUrl;
					if (!identity) return false;
					return !String(identity).startsWith("blob:");
				},
			);

			for (const [clipId, clip] of Object.entries(validClips)) {
				if (clip) validClips[clipId] = normalizeAdjustmentEffects(clip as Clip);
			}

			for (const [clipId, clip] of Object.entries(validClips)) {
				if (!clip) continue;
				const disp = (clip as any).display as { from: number; to: number } | undefined;
				const fromOk = disp && Number.isFinite(disp.from) && disp.from >= 0;
				const toOk = disp && Number.isFinite(disp.to) && disp.to > (disp.from ?? 0);
				if (!fromOk || !toOk) {
					const durMs = (() => {
						const raw = (clip as any).details?.duration as unknown;
						if (typeof raw === "number" && Number.isFinite(raw) && raw > 0) return raw * 1000;
						const t = (clip as any).trim;
						if (t && Number.isFinite(t.from) && Number.isFinite(t.to) && t.to > t.from) return t.to - t.from;
						return 5000;
					})();
					const safeFrom = fromOk ? (disp as any).from : 0;
					(clip as any).display = { from: safeFrom, to: safeFrom + durMs };
					const trim = (clip as any).trim as { from: number; to: number } | undefined;
					if (!trim || !Number.isFinite(trim.from) || !Number.isFinite(trim.to) || trim.to <= trim.from) {
						(clip as any).trim = { from: 0, to: durMs };
					}
				}
			}

			for (const clip of Object.values(validClips) as Clip[]) {
				const raw = (clip as unknown as { details?: Record<string, unknown> })?.details?.volume as unknown;
				if (typeof raw === "number" && raw > 0 && raw <= 2) {
					(clip as unknown as { details: Record<string, unknown> }).details.volume = Math.round(raw * 100);
				}
			}

			const defaultUi = createEmptyProject().ui;
			const parsedUi = (parsed.ui as unknown as Record<string, unknown>) || {};
			const parsedGuides = (parsedUi.guides as unknown as Record<string, unknown>) || {};
			const mergedGuides = {
				...defaultUi.guides,
				...(parsedGuides as object),
				composition: {
					...defaultUi.guides.composition,
					...((parsedGuides.composition as Record<string, unknown>) || {}),
				},
				aspectRatio: {
					...defaultUi.guides.aspectRatio,
					...((parsedGuides.aspectRatio as Record<string, unknown>) || {}),
				},
				safeZone: {
					...defaultUi.guides.safeZone,
					...((parsedGuides.safeZone as Record<string, unknown>) || {}),
					visibleKinds: {
						...defaultUi.guides.safeZone.visibleKinds,
						...((((parsedGuides.safeZone as Record<string, unknown>)?.visibleKinds as Record<string, unknown>) || {})),
					},
				},
				customOverlay: {
					...defaultUi.guides.customOverlay,
					...((parsedGuides.customOverlay as Record<string, unknown>) || {}),
				},
			};

			return {
				...createEmptyProject(),
				...parsed,
				fonts: normalizePersistedFonts(
					parsed.fonts as Array<Partial<FontData> & { family?: string }>
				),
				rootSequenceId: rootSeqId,
				uploads: validUploads,
				clips: validClips,
				mediaAssets: validMediaAssets,
				ui: { ...defaultUi, ...(parsedUi as object), guides: mergedGuides },
				globalGrading: parsed.globalGrading || { enabled: false, params: {} },
				masterVolume: typeof parsed.masterVolume === "number" && Number.isFinite(parsed.masterVolume) ? parsed.masterVolume : 1,
				compactFonts: undefined,
			} as Project;
		}
		return createEmptyProject();
	} catch (e) {
		console.log("Failed to load project, creating empty");
		return createEmptyProject();
	}
}
