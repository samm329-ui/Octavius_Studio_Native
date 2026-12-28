/**
 * player/native-preview-driver.ts
 *
 * GATE 1.3 / 1.4 — the WRITE half of the preview surface.
 *
 * `native-preview.ts` is the read-only mirror (the `octavius://preview-frame`
 * observer). This module is its counterpart: it issues the two commands the
 * native preview needs and hands back their results, so the toggle and the
 * on-demand frame request are reachable from React. The split is deliberate —
 * the mirror stays provably write-free, and everything that *changes* native
 * state lives here.
 *
 * The two commands cover the two halves of a preview:
 *   - `octavius_preview_config` — the **only** way `PreviewConfig.enabled`
 *     becomes true (GATE 1.4: there is no compiled-in "on"). It also derives
 *     the streamed size from the sequence canvas when given `0`, and clamps a
 *     hostile size at the boundary.
 *   - `octavius_render_frame` — one frame at a given time, for scrub/seek while
 *     paused. The event stream covers playback; this covers everything else.
 *
 * WHY THERE IS NO UI CONTROL HERE
 * -------------------------------
 * The ledger fixes that the toggle must exist, not *where it lives*. Adding a
 * visible control means changing the frozen web UI, so that placement is a
 * separate, explicit decision (I.6) rather than something this module guesses.
 * This module only makes the capability reachable and tested.
 *
 * ARGUMENT NAMING (easy to get wrong)
 * -----------------------------------
 * Tauri 2 renames command arguments to **camelCase** by default
 * (`tauri-macros` `ArgumentCase::Camel`), so Rust's `time_ms: f64` must be sent
 * as `{ timeMs }` — not `{ time_ms }`. Sending the snake_case name fails at the
 * boundary. `enabled` / `width` / `height` are single words and are unaffected.
 */

import { invokeNative, isNativeShell } from "../bridge/native-event-bridge";
import { pvLog } from "../bridge/preview-diag";
import {
	coerceRenderingProfile,
	DEFAULT_RENDERING_PROFILE,
	type RenderingProfile,
} from "./preview-quality";

/** Mirror of the shell's `PreviewConfig` (serialized with no rename attribute). */
export interface NativePreviewConfig {
	/** Present only in an explicitly enabled native diagnostic session. */
	production_diagnostics?: boolean;
	/** Whether the native render loop streams while the transport plays. */
	enabled: boolean;
	/** Streamed frame width in pixels, after canvas-derivation and clamping. */
	width: number;
	/** Streamed frame height in pixels, after canvas-derivation and clamping. */
	height: number;
	/** Working precision the shell actually applied, in canonical snake_case. */
	rendering_profile: RenderingProfile;
}

let nativeProductionDiagnostics = false;

/** Mirror of the shell's `RenderedFrameView` — the scrub/seek payload. */
export interface NativeRenderedFrame {
	native_presented?: boolean;
	width: number;
	height: number;
	/** PNG bytes, standard base64, with NO data-url prefix. */
	png_base64: string;
	/**
	 * `details.src` of every clip the renderer had to skip, because Rust could
	 * not resolve the source to a decodable file. Empty in the normal case.
	 *
	 * This is the difference between "a native frame was produced" and "your clip
	 * is in that frame". Without it a `blob:`-sourced clip renders black while the
	 * diagnostic reports `native` — the monitor and the readout disagreeing, with
	 * the readout confidently wrong.
	 *
	 * Optional on the TS side so a payload from an older shell still type-checks;
	 * the field manifests below still pin it as part of the contract.
	 */
	skipped_sources?: string[];
	/**
	 * Project snapshot revision the shell rendered from (`RenderedFrameView.revision`).
	 * Optional so payloads from an older shell still type-check; when present
	 * the scrub path logs it on `done … PUBLISHED` so a pasted log proves which
	 * slider value a displayed frame represents.
	 */
	revision?: number;
}

/** The four wire fields of `NativePreviewConfig`, for the contract test. */
export const NATIVE_PREVIEW_CONFIG_FIELDS = [
	"enabled",
	"width",
	"height",
	"rendering_profile",
] as const satisfies readonly (keyof NativePreviewConfig)[];

/** The five wire fields of `NativeRenderedFrame`, for the contract test. */
export const NATIVE_RENDERED_FRAME_FIELDS = [
	"width",
	"height",
	"png_base64",
	"skipped_sources",
	"revision",
] as const satisfies readonly (keyof NativeRenderedFrame)[];

/** The injectable IPC entry point, so the router is testable without Tauri. */
export type NativePreviewInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;

export interface NativePreviewRouter {
	/** Enable/disable the native render loop. `0` size means "use the preview budget". */
	configure(
		enabled: boolean,
		width?: number,
		height?: number,
		renderingProfile?: RenderingProfile,
	): Promise<NativePreviewConfig | null>;
	/** Render one frame at `timeMs`. `0` size means "use the active preview size". */
	renderFrame(
		timeMs: number,
		width?: number,
		height?: number,
		opts?: { reqId?: number; reason?: string; stillQuality?: string },
	): Promise<NativeRenderedFrame | null>;
}

/**
 * The rendering profile the UI intends the shell to use. Resize/cancel/adopt
 * writes must replay this value, just as they replay `previewRequested`, or a
 * geometry-only write would silently restore the default precision.
 */
let requestedRenderingProfile: RenderingProfile = DEFAULT_RENDERING_PROFILE;

/**
 * Build the router over an injectable `invoke`.
 *
 * Every method resolves to `null` when `invoke` returns `null` (i.e. not in the
 * native shell), which is the caller's signal to leave the web path in charge.
 *
 * The command strings are written as **literals** on purpose: the bridge-wiring
 * gate scans source text for `invoke("<command>")`, so routing them through a
 * constants map would make the tripwire blind to this surface.
 */
export function createNativePreviewRouter(
	invoke: NativePreviewInvoke,
): NativePreviewRouter {
	const settle = <T>(pending: Promise<T> | null): Promise<T | null> =>
		pending ?? Promise.resolve(null);

	return {
		// D1: shell-only console trace (proof or not) — shows whether the
		// command was even issued and with what args. No rev here: this
		// module is pinned to bridge-only imports, and the toggle/scrub/
		// mirror lines already carry it.
		configure: (
			enabled: boolean,
			width = 0,
			height = 0,
			renderingProfile = requestedRenderingProfile,
		) => {
			const profile = coerceRenderingProfile(renderingProfile);
			if (isNativeShell()) {
				pvLog(
					`ipc preview_config enabled=${enabled} ${width}x${height} profile=${profile}`,
				);
			}
			return settle(
				invoke<NativePreviewConfig>("octavius_preview_config", {
					enabled,
					width,
					height,
					// Tauri renames Rust's `rendering_profile` to camelCase.
					renderingProfile: profile,
				}),
			).then((config) => {
				nativeProductionDiagnostics = config?.production_diagnostics === true;
				return config;
			});
		},

		// `time_ms` on the Rust side; Tauri expects camelCase from JS.
		// `reqId`/`reason` travel only when the caller supplies them, so the
		// default wire shape is byte-identical to before (contract pinned).
		renderFrame: (
			timeMs: number,
			width = 0,
			height = 0,
			opts?: { reqId?: number; reason?: string; stillQuality?: string },
		) => {
			const diagnosticRequestMs = nativeProductionDiagnostics
				? performance.timeOrigin + performance.now() : null;
			const args: Record<string, unknown> = { timeMs, width, height };
			if (opts?.reqId !== undefined) args.reqId = opts.reqId;
			if (opts?.reason !== undefined) args.reason = opts.reason;
			// v13 Phase 2: explicit still quality ("inspect") is a typed field,
			// never overloaded onto `reason`. Omitted by default so the wire
			// shape is unchanged for existing callers.
			if (opts?.stillQuality !== undefined) args.stillQuality = opts.stillQuality;
			if (isNativeShell()) {
				pvLog(
					`ipc render_frame timeMs=${timeMs} ${width}x${height}` +
						(opts?.reqId !== undefined ? ` req=${opts.reqId}` : "") +
						(opts?.reason !== undefined ? ` reason=${opts.reason}` : ""),
				);
			}
			if (diagnosticRequestMs !== null) {
				args.frontendTiming = {
					requestEpochMs: diagnosticRequestMs,
					ipcEpochMs: performance.timeOrigin + performance.now(),
				};
			}
			return settle(
				invoke<NativeRenderedFrame>("octavius_render_frame", args),
			);
		},
	};
}

/** The production router. Every method resolves to `null` outside the shell. */
export const nativePreviewRouter = createNativePreviewRouter(invokeNative);

/**
 * Whether the shell's render loop is streaming, as last confirmed by the shell.
 *
 * Mirrored here because this module is the only thing that changes it, so on the
 * UI side this is the single source of truth. The on-demand scrub path reads it
 * so it does not render frames the user switched off — and, more importantly,
 * does not *publish* them, which would paint native pixels over a monitor the
 * user asked to show the web renderer.
 */
let previewEnabled = false;

/**
 * The last state the UI **requested**, as opposed to the last state the shell
 * confirmed.
 *
 * WHY THIS IS SEPARATE FROM `previewEnabled`
 * ------------------------------------------
 * `octavius_preview_config` is a WRITE of all three fields, including
 * `enabled`. The surface also uses it to push a new display size (zoom, DPR,
 * monitor resize), and the cancel path uses it to bump the shell's render
 * generation. Those calls were replaying `previewEnabled` — the last CONFIRMED
 * value — which is stale until the enable round-trip resolves.
 *
 * The failure that shipped: the always-on enable (`enabled=true`) and the
 * surface's first resize (`enabled=<stale false>`) were in flight together on
 * two Tauri command threads. The resize's write landed last, so the shell held
 * `enabled=false` while the UI believed `true`. The render worker then parked
 * forever (`workerLoops: 0`) while the transport played: audio advanced, the
 * picture froze, and a pause repainted only because the pause path renders on
 * demand outside the worker.
 *
 * So: a resize/cancel must replay the REQUESTED state (set synchronously before
 * the IPC is issued), never a confirmed answer that the request has already
 * superseded. Size writes can then never turn the stream off behind the user's
 * back.
 *
 * INITIAL VALUE: `true`, matching the shell's Lock 6 `NativeOnly` policy and the
 * always-on starter. This matters because React runs CHILD effects before
 * parent effects — the surface's first resize can be issued before
 * `startNativePreviewAlwaysOn()` has sent its enable. With a `false` initial
 * value that resize would be the first write and could land after the enable,
 * parking the worker from the very first play. The confirmed belief
 * (`previewEnabled`) still starts `false`, so nothing is painted until the shell
 * actually answers.
 */
let previewRequested = true;

/**
 * Epoch of the newest explicit enable/disable call. An older call's answer must
 * not overwrite a newer call's answer when two round-trips resolve out of
 * order (same class of race as above, on the belief rather than the shell).
 */
let explicitEpoch = 0;

/** True once `octavius_preview_config` has confirmed `enabled: true`. */
export function isNativePreviewEnabled(): boolean {
	return previewEnabled;
}

/**
 * The state a non-toggle configure (resize/cancel) must replay: the requested
 * state, and — when the shell has confirmed ON — ON. It is deliberately
 * impossible for this to be `false` while the shell is known to be streaming.
 */
function replayedEnabled(): boolean {
	return previewRequested || previewEnabled;
}

/**
 * Test seam: the value a non-toggle configure (resize/cancel/adoption probe)
 * replays. Exposed so the contract test can assert the replay rule without
 * reaching into module state.
 */
export function __nativePreviewReplayStateForTests(): boolean {
	return replayedEnabled();
}

/**
 * Adopt the shell's preview state WITHOUT changing it.
 *
 * Lock 6: the shell's `PreviewConfig.enabled` default is owned by Rust
 * (`rust/engine/crates/octavius-app/src/preview_default.rs`) — it was off during
 * the migration and is ON now that the browser preview is removed, with the
 * GATE 2 parity proof still outstanding. The UI must therefore learn the default
 * from the shell rather than assume a value, or the toggle would paint a state
 * the shell is not in.
 *
 * Called once on mount when the shell is present. Never issues a *change*: it
 * re-sends the state we want to hold, and the shell answers with what it holds.
 * A pending enable is already the intent, so the probe replays that intent
 * rather than a stale confirmed value (`previewRequested`). `probe` is
 * injectable so the adoption rule is testable without Tauri.
 *
 * The outcome of one probe: the belief, plus whether it came from the shell.
 * `fromShell: false` means nobody answered (IPC failure / no host), so a
 * caller that can retry must not mistake a kept belief for a state.
 */
export interface NativePreviewAdoption {
	/** The state now believed — the shell's answer, or the kept belief. */
	enabled: boolean;
	/** Whether a shell actually answered. `false` means "ask again". */
	fromShell: boolean;
}

/**
 * Adopt the shell's preview state WITHOUT changing it — detailed form.
 *
 * A probe that never reached the shell is not an answer: the default probe
 * also REPLAYS the surface's last display size (a retried probe must not
 * re-derive a budget size over geometry the monitor already asked for).
 * Resolves with `{ enabled, fromShell }` so the caller can retry on
 * `fromShell: false` instead of parking on a silent failure.
 */
export async function adoptNativePreviewDefaultDetailed(
	probe: (enabled: boolean) => Promise<NativePreviewConfig | null> = (
		enabled,
	) =>
		nativePreviewRouter.configure(
			enabled,
			displaySize?.width ?? 0,
			displaySize?.height ?? 0,
		),
): Promise<NativePreviewAdoption> {
	// The probe is a write, not a read: send the state we want to keep. Using a
	// bare `previewEnabled` here could disable a preview whose enable is still
	// in flight (the confirmed answer is stale until it resolves).
	const config = await probe(replayedEnabled()).catch(() => null);
	// The shell answers with whatever it actually holds; mirror that, never the
	// argument we probed with. A failed probe keeps the previous belief.
	previewEnabled = config?.enabled ?? previewEnabled;
	return { enabled: previewEnabled, fromShell: config !== null };
}

/**
 * The belief after one probe — the boolean form every existing caller wants.
 * A probe failure keeps the previous belief (never light up from an error).
 */
export async function adoptNativePreviewDefault(
	probe?: (enabled: boolean) => Promise<NativePreviewConfig | null>,
): Promise<boolean> {
	return (await adoptNativePreviewDefaultDetailed(probe)).enabled;
}

/**
 * Turn the native render loop on or off.
 *
 * Resolves to the shell's resulting config (with the derived/clamped size), or
 * `null` outside the shell. The loop is idle while `enabled` is false, so this
 * is the only thing that makes the shell stream at all.
 */
export async function setNativePreviewEnabled(
	enabled: boolean,
	width = 0,
	height = 0,
): Promise<NativePreviewConfig | null> {
	// Record the intent SYNCHRONOUSLY, before the IPC is issued: a resize that
	// runs while this round-trip is still in flight must replay `true`, not the
	// stale confirmed `false` (that race is the frozen-live-preview bug — see
	// `previewRequested`).
	previewRequested = enabled;
	const epoch = ++explicitEpoch;
	// A bare call (both sizes `0`) replays the geometry the surface asked for:
	// re-deriving would silently swap the screen back to the preview-budget
	// resolution every time the control is flipped. Before the first resize
	// there is nothing to replay, and `0` keeps meaning "derive" as before.
	const explicit = width !== 0 || height !== 0;
	const w = explicit ? width : (displaySize?.width ?? 0);
	const h = explicit ? height : (displaySize?.height ?? 0);
	const config = await nativePreviewRouter.configure(enabled, w, h);
	// Mirror the shell's answer, never the request — but only for the NEWEST
	// explicit call. An older round-trip resolving late must not overwrite a
	// newer decision (out-of-order IPC responses).
	if (epoch === explicitEpoch) {
		previewEnabled = config?.enabled ?? false;
		if (isNativeShell()) {
			if (!config) {
				// No shell answered. The intent stays armed so the always-on
				// retry (and any resize in between) keeps asking for ON.
				pvLog(
					`ipc preview_config enabled=${enabled} -> no answer (intent kept=${previewRequested})`,
				);
			} else {
				pvLog(
					`ipc preview_config enabled=${enabled} -> shell enabled=${config.enabled} ${config.width}x${config.height}`,
				);
			}
		}
	}
	return config;
}

/**
 * Request one frame at `timeMs` — the scrub/seek path, for when the transport is
 * not playing and the event stream is therefore silent.
 */
export function requestNativeFrame(
	timeMs: number,
	width = 0,
	height = 0,
	opts?: { reqId?: number; reason?: string },
): Promise<NativeRenderedFrame | null> {
	return nativePreviewRouter.renderFrame(timeMs, width, height, opts);
}

/**
 * Last display size requested by the surface, or `null` before the first one.
 *
 * `configure` derives a size when given `0`, so a cancel must replay the last
 * explicit size — re-sending `0` would silently swap the screen back to the
 * preview-budget derivation. Tracked here (not read from config responses,
 * which carry the derived size, not what the display asked for).
 */
let displaySize: { width: number; height: number } | null = null;

/** Last display size requested by the surface (`null` before the first resize). */
export function getNativePreviewDisplaySize(): { width: number; height: number } | null {
	return displaySize;
}

/**
 * Reconfigure the streamed size for the current display geometry.
 *
 * The only out-of-band size write: the surface calls this when the canvas,
 * zoom or device pixel ratio changes so the shell renders at the pixels the
 * monitor will actually paint (independent clamping in Rust would distort the
 * aspect ratio, so the caller preserves it before this point).
 */
export function resizeNativePreview(width: number, height: number): void {
	displaySize = { width, height };
	if (!isNativeShell()) return;
	// This is a SIZE write, so it must never be able to disable the stream. It
	// replays the requested state (synchronously armed by the enable call),
	// not the possibly-stale confirmed answer — see `previewRequested`.
	const intent = replayedEnabled();
	void nativePreviewRouter
		.configure(intent, width, height)
		.then((config) => {
			// A confirmed ON is a fact and may be adopted. A `false` answer to a
			// size write is not: it can only be the race this guard exists for,
			// and lowering the belief here would make the scrub path stop
			// rendering while the shell is still streaming.
			if (config?.enabled) previewEnabled = true;
			if (isNativeShell()) {
				pvLog(
					`ipc preview_config resize ${width}x${height} enabled=${config?.enabled ?? "null"} intent=${intent}`,
				);
			}
		})
		.catch(() => {
			/* a size write is best-effort; the enable retry owns recovery */
		});
}

/** The rendering profile the UI will replay on every future preview write. */
export function getNativePreviewRenderingProfile(): RenderingProfile {
	return requestedRenderingProfile;
}

/**
 * Select the working precision for the native preview session.
 *
 * This is a config WRITE, not a frame request: the shell retires its GPU
 * pipelines, clears the precision-aware cache and reconfigures both preview
 * contexts in one `octavius_preview_config` transition. The call replays the
 * current enable intent and size so a precision change can never park the
 * worker or swap the monitor resolution behind the user's back.
 */
export function setNativePreviewRenderingProfile(profile: RenderingProfile): void {
	const next = coerceRenderingProfile(profile);
	if (next === requestedRenderingProfile) return;
	requestedRenderingProfile = next;
	if (!isNativeShell()) return;
	const intent = replayedEnabled();
	void nativePreviewRouter
		.configure(
			intent,
			displaySize?.width ?? 0,
			displaySize?.height ?? 0,
			next,
		)
		.then((config) => {
			// Only an affirmative answer can raise the belief; a precision
			// write must never be the write that turns the stream off.
			if (config?.enabled) previewEnabled = true;
			if (isNativeShell()) {
				pvLog(
					`ipc preview_config profile=${next} enabled=${config?.enabled ?? "null"} intent=${intent}`,
				);
			}
		})
		.catch(() => {
			/* best-effort: the always-on retry replays the requested profile */
		});
}

/**
 * Cancel the in-flight scrub render without changing what is on screen.
 *
 * The shell supersedes an in-flight `octavius_render_frame` only when the
 * preview generation moves, so a queued newer target would otherwise wait for
 * the old request to settle on its own (a bad media source can take seconds).
 * Re-sending the current config is an idempotent generation bump — the shell's
 * `preview_configure` bumps unconditionally — so the in-flight request rejects
 * benignly (`SUPERSEDED_RENDER_MESSAGE`) and the drain proceeds to the newest
 * target. The last explicit size is replayed and `enabled` mirrors the shell's
 * last answer, so a cancel can never alter the screen or stop the stream.
 *
 * Inert off-shell: outside the shell nothing is in flight to cancel.
 */
export function cancelInFlightNativePreviewRender(): void {
	if (!isNativeShell()) return;
	// Generation bump only. Like a resize, it must never be able to turn the
	// stream off because a stale confirmed answer was replayed.
	const intent = replayedEnabled();
	pvLog(
		`ipc preview-cancel enabled=${intent} ${displaySize?.width ?? 0}x${displaySize?.height ?? 0}`,
	);
	void nativePreviewRouter
		.configure(intent, displaySize?.width ?? 0, displaySize?.height ?? 0)
		.then((config) => {
			if (config?.enabled) previewEnabled = true;
		})
		.catch(() => {
			/* best-effort: the newer request still wins the generation race */
		});
}

/**
 * Test seam: forget the display size so the next bare configure derives again.
 * Without it the replay state would leak between assertions in one test run.
 */
export function __resetNativePreviewDisplayForTests(): void {
	displaySize = null;
}

/** Test seam: forget the requested profile so module state cannot leak. */
export function __resetNativePreviewRenderingProfileForTests(): void {
	requestedRenderingProfile = DEFAULT_RENDERING_PROFILE;
}
