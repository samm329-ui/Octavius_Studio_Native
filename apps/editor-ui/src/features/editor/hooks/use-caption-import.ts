"use client";

/**
 * Caption file import (SRT / WebVTT) into the existing caption workflow.
 *
 * Parse file text, request a native plan, then commit it under its project fence.
 */

import { useCallback, useRef, useState } from "react";
import { DEFAULT_CAPTION_SCALE } from "../constants/constants";
import { dispatchEditorCommand, submitOwnedNativeBatch } from "../bridge/dispatch-facade";
import { parseCaptionFileNative, planCaptionFileNative, type CaptionImportSpec, type NativeCaptionFilePlan } from "../bridge/native-caption-file-client";
import { setSelection } from "../engine/commands";

/** Caption look for imported subtitles (matches generated captions). */
const IMPORT_STYLE = {
	fontFamily: "Inter-Bold",
	fontUrl: "https://fonts.gstatic.com/s/inter/v13/UcCO3FwrK3iLTeHuS_fvQtMwCp50KnMw2boKoduKmMEVuFuYAZ9hiA.woff2",
	fontSize: 32,
};

export interface PendingCaptionImport {
	fileName: string;
	format: "srt" | "vtt";
	specs: CaptionImportSpec[];
	warnings: string[];
	nativePlan: NativeCaptionFilePlan;
}

export function useCaptionImport() {
	const [pending, setPending] = useState<PendingCaptionImport | null>(null);
	const [isImporting, setIsImporting] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const preparation = useRef(0);

	/** Parse and validate a chosen file; opens the preview, never mutates. */
	const prepareImport = useCallback(async (file: File): Promise<string | null> => {
		const generation = ++preparation.current;
		setError(null);
		setPending(null);
		const fail = (message: string): string => {
			setError(message);
			return message;
		};
		try {
			if (file.size > 16 * 1024 * 1024) return fail("Caption file exceeds the 16 MB limit.");
			const content = await file.text();
			if (generation !== preparation.current) return null;
			const parsed = await parseCaptionFileNative(content);
			if (generation !== preparation.current) return null;
			if (parsed.cues.length === 0) return fail("No captions found in this file.");
			const nativePlan = await planCaptionFileNative({
				cues: parsed.cues,
				offsetMs: 0, trackId: null, sourceName: file.name, format: parsed.format,
				fontSize: IMPORT_STYLE.fontSize, fontFamily: IMPORT_STYLE.fontFamily,
				fontUrl: IMPORT_STYLE.fontUrl, scale: DEFAULT_CAPTION_SCALE,
			});
			if (generation !== preparation.current) return null;
			setPending({ fileName: file.name, format: parsed.format, specs: nativePlan.plan.specs,
					warnings: [...parsed.warnings, ...nativePlan.plan.warnings], nativePlan });
			return null;
		} catch (e) {
			if (generation !== preparation.current) return null;
			return fail(e instanceof Error ? e.message : String(e));
		}
	}, []);

	/** Apply the previewed import as a single facade batch. */
	const applyImport = useCallback(async () => {
		if (!pending) return;
		setIsImporting(true);
		setError(null);
		try {
			const { fence, plan } = pending.nativePlan;
			const result = await submitOwnedNativeBatch(plan.commands, fence);
			if (result.status !== "committed") {
				throw new Error(result.status === "unknown"
					? "Import outcome is uncertain. Refresh the project before retrying."
					: "The project changed or the import was rejected. Choose the file again to replan.");
			}
			await dispatchEditorCommand(setSelection(plan.clipIds));
			setPending(null);
		} catch (e) {
			setError(e instanceof Error ? e.message : String(e));
		} finally {
			setIsImporting(false);
		}
	}, [pending]);

	const cancelImport = useCallback(() => {
		++preparation.current;
		setPending(null);
		setError(null);
	}, []);

	return { pending, isImporting, error, prepareImport, applyImport, cancelImport };
}
