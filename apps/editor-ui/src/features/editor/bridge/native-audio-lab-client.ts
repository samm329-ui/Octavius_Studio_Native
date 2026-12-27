/**
 * bridge/native-audio-lab-client.ts
 *
 * Typed native surface over the Audio Lab commands
 * (`octavius_audio_lab_process` / `octavius_audio_lab_apply` in
 * apps/desktop/src-tauri/src/commands/audio_lab.rs).
 *
 * WHAT THIS IS
 * ------------
 * The vendored Audio Lab chain (noise reduction, declick, hum notch, pause
 * gate, voice EQ, loudness) runs in Rust over a project-stored clip by its
 * native path — the TS side only transports the FxState JSON and reads back
 * measurements plus a preview/asset path. `process` renders a preview into
 * the project cache (audition only, registers nothing); `apply` bakes the
 * same chain into a NEW registered asset the caller repoints its clip to.
 * The original asset is never modified by either leg.
 *
 * CONVENTIONS (same as every surface here):
 * - command strings are literals directly inside invoke calls (gate-visible);
 * - off-shell (invoke returns null) the leg resolves null and issues nothing;
 * - rejections propagate — reporting is the caller's job;
 * - non-finite numbers arrive as `null` (JSON has no infinities; digital
 *   silence), which is why every dB field is nullable.
 */

import type { NativeInvoke } from "./native-audio-transport";
import { invokeNative } from "./native-event-bridge";
import type { NativeImportResult } from "./native-media-client";
import type { MediaAsset } from "../engine/engine-core";

export type { NativeInvoke };
export type { NativeImportResult };

/** FxState transport: the panel owns the typed shape (`panels/audio-lab/types`). */
export type AudioLabFxState = Record<string, unknown>;

export interface AudioLabProcessArgs {
	/** Clip's native-stored asset path (resolved project-scoped in Rust). */
	nativePath: string;
	/** Source range in ms (the clip's trim). Omit for the whole file. */
	inMs?: number | null;
	outMs?: number | null;
	state: AudioLabFxState;
}

export interface AudioLabApplyArgs extends AudioLabProcessArgs {
	/** Display name for the baked asset. Defaults Rust-side from the stem. */
	displayName?: string;
	/** Native project lifecycle that owns the bake. */
	expectedEpoch?: string;
}

/** Preview render report — mirrors the Rust `outcome_json` field-for-field. */
export interface AudioLabProcessReport {
	ok: true;
	/** Absolute path of the preview WAV in the project audio-lab cache. */
	audioPath: string;
	audition: string;
	lufsBefore: number | null;
	lufsAfter: number | null;
	peakDbAfter: number | null;
	truePeakDbAfter: number | null;
	truePeakDbExported: number | null;
	durationSec: number;
	sampleRate: number;
	channels: number;
	peaks: [number, number, number][];
	origPeaks: [number, number, number][];
	residualPeaks?: [number, number, number][] | null;
	spectrogram?: { cols: number; rows: number; data: number[] } | null;
	spectrum: number[];
	clicks?: number[];
	clicksRemoved: number;
	manualFilledRegions?: number;
	nrProfileSource?: string;
	nrProfileDurationSec?: number;
	nrReductionDb?: number | null;
	speechLeakageDb?: number | null;
	nrProfileSpectrumDb?: number[];
	nrMode?: string;
}

export interface NativeAudioLabClient {
	/** Render a preview/audition of the chain over a clip range. Null off-shell. */
	process(args: AudioLabProcessArgs): Promise<AudioLabProcessReport | null>;
	/** Bake into managed storage. New assets are registered by the caller. */
	apply(args: AudioLabApplyArgs): Promise<(NativeImportResult & { asset?: MediaAsset | null }) | null>;
}

/**
 * Build the client over an injectable `invoke`.
 *
 * Literals stay directly inside the invoke calls: the bridge-wiring gate
 * scans source text for `invoke("<command>")`.
 */
export function createNativeAudioLabClient(
	invoke: NativeInvoke,
): NativeAudioLabClient {
	return {
		process: (args) => {
			const pending = invoke<AudioLabProcessReport>(
				"octavius_audio_lab_process",
				{
					nativePath: args.nativePath,
					...(args.inMs != null ? { inMs: args.inMs } : {}),
					...(args.outMs != null ? { outMs: args.outMs } : {}),
					fxState: args.state,
				},
			);
			return pending ?? Promise.resolve(null);
		},
		apply: (args) => {
			const pending = invoke<NativeImportResult & { asset?: MediaAsset | null }>("octavius_audio_lab_apply", {
				nativePath: args.nativePath,
				...(args.inMs != null ? { inMs: args.inMs } : {}),
				...(args.outMs != null ? { outMs: args.outMs } : {}),
				fxState: args.state,
				...(args.displayName ? { displayName: args.displayName } : {}),
				...(args.expectedEpoch ? { expectedEpoch: args.expectedEpoch } : {}),
			});
			return pending ?? Promise.resolve(null);
		},
	};
}

/** The client bound to the real IPC entry point. */
export const nativeAudioLabClient: NativeAudioLabClient =
	createNativeAudioLabClient(invokeNative);
