/**
 * player/native-preview.ts
 *
 * GATE 1.3 — the `octavius://preview-frame` program-monitor surface.
 *
 * A MIRROR, WITH ONE WRITER
 * -------------------------
 * This is the second half of the GATE 1 exit criterion ("transport + scene
 * wired") and it follows the same shape the transport surface landed under
 * (GATE 1.2): an **observer**, not a driver. It mirrors the native pixels the
 * shell produces and notifies in-process subscribers. It writes nothing outside
 * itself — not the playhead, not the store, not the project, not the cache.
 *
 * There are **two** sources of those pixels and this module is the only place
 * they meet:
 *   - the `octavius://preview-frame` stream, which runs while the transport is
 *     playing (push, no polling);
 *   - `octavius_render_frame`, requested on demand by
 *     `native-preview-scrub.ts` when the transport is *not* playing, because the
 *     stream is silent then and the monitor would otherwise sit on a stale frame.
 * Both call {@link publishNativePreviewImage}, so there is exactly one stored
 * value and one notification path — a second slot for "the scrub frame" would be
 * duplicate state, and a consumer choosing between them could show a stale scrub
 * frame over live playback.
 *
 * WHY THE PIXELS ARE STILL LOCAL TODAY
 * ------------------------------------
 * The web program monitor paints the React `Composition` tree into a canvas.
 * The native loop streams a PNG of the same frame rendered by the *Rust*
 * pipeline (`render_monitor`). This module only makes those pixels *available*;
 * deciding when to paint them instead of the local tree is the consumer's job
 * and lands separately. Keeping that decision out of here is what keeps the
 * blast radius to new files (I.6: do not redesign the frozen UI).
 *
 * THE PAYLOAD CONTRACT
 * --------------------
 * Field-for-field mirror of `PreviewFrame` in
 * `apps/desktop/src-tauri/src/lib.rs`, which serializes with **no** rename
 * attribute — so the wire keys are the Rust field names exactly, and the
 * nested `transport` object is byte-identical to the `playback-tick` payload.
 * Both shapes are pinned by Rust tests (`preview_frame_payload_matches_the_ui_contract`)
 * and by this module's contract test, so a rename on either side fails loudly
 * rather than silently blanking the monitor.
 *
 * NO POLLING, NO SERIALIZATION
 * ----------------------------
 * Delivery is push-only via `native-event-bridge`: the shell emits only while
 * `preview.enabled` AND the transport is playing, so there is no interval here
 * and no re-request loop. The payload is a PNG plus seven scalars — the shell
 * never serializes the project per frame (I.2), and this module never asks it
 * to. (I.4's "low-copy path" is still outstanding: the transport is base64 over
 * IPC. That is a known, recorded gap, not something this module hides.)
 */

import {
	type UnlistenFn,
	isNativeShell,
	listenNativeEvent,
} from "../bridge/native-event-bridge";
import { pvLog } from "../bridge/preview-diag";
import {
	getWebGPUPreviewSnapshot,
	PREVIEW_LIVENESS_MS,
} from "./webgpu-preview-state";
import { notePublished } from "./playback-diagnostics";

import type { NativePlaybackTransport } from "./native-transport";

// Phase 5 Retirement: WebGL2 and SharedBuffer bridge are completely retired.
// Retained typed stubs maintain export contract without any WebGL runtime logic.
export type SharedPreviewRate = {
	arrivalsPerSec: number;
	uploadsPerSec: number;
	coalescedPerSec: number;
	presentGapP50: number;
	presentGapP95: number;
	presentGapMaxMs: number;
};

export type SharedPreviewStats = {
	received: number;
	presented: number;
	coalesced: number;
	errors: number;
	bridge: boolean;
};

export const getSharedPreviewActive = (): boolean => false;
export const getSharedPreviewEvidence = (): null => null;
export const getSharedPreviewRate = (): SharedPreviewRate => ({
	arrivalsPerSec: 0,
	uploadsPerSec: 0,
	coalescedPerSec: 0,
	presentGapP50: 0,
	presentGapP95: 0,
	presentGapMaxMs: 0,
});
export const getSharedPreviewStats = (): SharedPreviewStats => ({
	received: 0,
	presented: 0,
	coalesced: 0,
	errors: 0,
	bridge: false,
});
export const deactivateSharedPreview = (): void => {};
export const noteSharedPreviewFallback = (): void => {};
export const registerSharedPreviewCanvas = (_el: HTMLCanvasElement | null): void => {};
export const unregisterSharedPreviewCanvas = (_el: HTMLCanvasElement | null): void => {};
export const subscribeSharedPreviewChange = (_notify: () => void): (() => void) => () => {};
export const installSharedPreviewBridge = (_onChange?: () => void): (() => void) => () => {};
export const uninstallSharedPreviewBridge = (): void => {};

/**
 * Build identity for the native-preview fixation line (P1 + playhead-drag +
 * D1 diagnostics). Bump on every user-visible change to the native preview /
 * transport path so a pasted console line or the Exec popover footer tells us
 * EXACTLY what is live in the running window — ending all rebuild doubt.
 *
 * Owned HERE: the transport import above must stay type-only (pinned — no
 * runtime edge to the transport module), the preview driver is pinned to
 * bridge-only imports, and the overlay is pinned to this mirror alone. A
 * plain string needs no imports, so every native module can reference this
 * one definition without widening any ban.
 */
export const NATIVE_BUILD_REV =
	"transport-trace+livefetch-guard+stream-rev+audio-stale-guard+pause-dedup+resume-keep+audio-age+dec-stall+blit-lut+frame-id/2026-10-18" as const;

/**
 * The native event name. Kept as a named constant so the surface is declared
 * once; the string literal is also what the bridge-wiring gate allow-lists.
 */
export const NATIVE_PREVIEW_FRAME_EVENT = "octavius://preview-frame";

/**
 * The paintable part of a native frame.
 *
 * The mirror stores **this**, not the full stream payload, because there are two
 * sources of native pixels and only one of them carries transport metadata:
 *   - the `octavius://preview-frame` stream, which rides a playback tick and so
 *     includes `transport`;
 *   - `octavius_render_frame`, the on-demand scrub/seek path, whose
 *     `RenderedFrameView` is `{ width, height, png_base64 }` and **no transport**.
 * Narrowing to the common part is what lets both write into one mirror instead
 * of two half-truths the consumer would have to choose between. Nothing consumes
 * `transport` — it is metadata about *why* a frame exists, not about its pixels.
 */
export interface NativePreviewImage {
	/** Streamed/rendered frame width in pixels. */
	width: number;
	/** Streamed/rendered frame height in pixels. */
	height: number;
	/** PNG bytes, standard base64, with NO data-url prefix. */
	png_base64: string;
	/**
	 * `details.src` of every clip the shell had to SKIP when it produced this
	 * frame — sources it could not resolve to a decodable file. Empty normally.
	 *
	 * Carried with the pixels rather than queried separately because the two
	 * facts belong together: this frame, right here, is missing those clips. A
	 * separate query would be a snapshot at read time and could describe a
	 * different frame than the one on screen.
	 *
	 * It is what makes the execution readout honest. "A native frame was
	 * produced" and "your clip is in that frame" are different claims, and only
	 * the first is visible in the pixels — so a `blob:`-sourced clip renders
	 * black while a naive readout reports `native`.
	 */
	skipped_sources?: string[];
	/**
	 * Project snapshot revision the shell rendered from (scrub path via
	 * `RenderedFrameView`, stream path via `PreviewFrame`). Optional for
	 * backward compat. The overlay reports it on decode so logs prove which
	 * slider value — or which playback project state — actually reached
	 * the screen, not just that the renderer ran.
	 */
	revision?: number;
	/** Native ring frame identity; absent for on-demand scrub renders. */
	frame_index?: number;
	/** Native transport sequence that owns this frame's playback session. */
	transport_sequence?: number;
	/** Ring publication identity, unique within this process. */
	ring_sequence?: number;
	/** Preview generation used by stale-work fencing. */
	generation?: number;
	/** Requested timeline timestamp in microseconds. */
	timestamp_us?: number;
}

/**
 * Mirror of the shell's serialized `PreviewFrame` — the **wire** type for the
 * event stream, which is {@link NativePreviewImage} plus the transport the tick
 * carried.
 *
 * `width` / `height` are the size the shell chose (it derives it from the
 * sequence canvas aspect, so a portrait project is not letterboxed into 16:9).
 * `png_base64` is the **bare** base64 body — no `data:` prefix; use
 * {@link nativePreviewDataUrl} to get something an `<img>` can paint.
 */
export interface NativePreviewFrame extends NativePreviewImage {
	/** The native transport at the moment this frame was rendered. */
	transport: NativePlaybackTransport;
	/**
	 * Snapshot revision the worker rendered from (stream path). The scrub
	 * path already carries this via the base type; the stream did not, so a
	 * playback freeze could never attribute its last delivered frame to a
	 * project state. Optional for backward compat with older shells.
	 */
	revision?: number;
}

/** Wire fields, used by the contract test to detect drift. */
export const NATIVE_PREVIEW_FRAME_FIELDS = [
	"transport",
	"width",
	"height",
	"png_base64",
	"frame_index",
	"transport_sequence",
	"ring_sequence",
	"generation",
	"timestamp_us",
	"skipped_sources",
	"revision",
] as const satisfies readonly (keyof NativePreviewFrame)[];

/** The five paintable fields — the mirror's contract, from either source. */
export const NATIVE_PREVIEW_IMAGE_FIELDS = [
	"width",
	"height",
	"png_base64",
	"frame_index",
	"transport_sequence",
	"ring_sequence",
	"generation",
	"timestamp_us",
	"skipped_sources",
	"revision",
] as const satisfies readonly (keyof NativePreviewImage)[];

export type NativePreviewListener = (image: NativePreviewImage) => void;

/** Latest native pixels, or `null` before any frame has arrived. */
let latest: NativePreviewImage | null = null;

/**
 * P1 lifecycle gate — the Native-OFF invariant.
 *
 * `latest` answers "what pixels arrived"; this answers "may they be shown".
 * The two must be separable because disabling preview must instantly hide
 * native pixels WITHOUT waiting for the next frame: the mirror keeps the
 * last frame until a new one arrives, so without a gate a stale (possibly
 * black) frame would keep covering the web monitor after Native OFF — and
 * only a reload would clear it.
 *
 * Owned HERE (not the driver: the driver is pinned to bridge-only imports,
 * and not the overlay: the overlay is pinned to this mirror alone). The
 * always-on starter (`player/native-preview-always-on.ts`) — the single
 * orchestrator that already imports both — is the only writer. `false`
 * until it runs: a closed gate means zero native pixels on screen.
 */
let gateOpen = false;

/** Store-change subscribers (React). Fired on publish, clear, and gate flips. */
const changeListeners = new Set<() => void>();

function notifyChanged(): void {
	// Copy before iterating: a listener may unsubscribe itself.
	for (const listener of [...changeListeners]) listener();
}

/**
 * Observe mirror changes (pixels OR gate) without receiving pixels.
 * For `useSyncExternalStore` consumers that re-read the snapshot.
 */
export function subscribeNativePreviewChange(listener: () => void): () => void {
	changeListeners.add(listener);
	return () => {
		changeListeners.delete(listener);
	};
}

/** Whether native pixels are currently allowed on screen. */
export function isNativePreviewGateOpen(): boolean {
	return gateOpen;
}

/**
 * Open or close the gate. Closing ALSO drops the stored pixels, atomically:
 * "Native OFF" must leave no stale frame behind for a later lifetime to
 * resurrect. Opening never invents pixels — it only permits painting.
 */
export function setNativePreviewGate(open: boolean): void {
	if (!open) {
		latest = null;
	}
	gateOpen = open;
	notifyChanged();
}

/** Whether the live preview event subscription is usable. */
export type NativePreviewStreamState = "idle" | "pending" | "ready" | "failed";

/** Live subscription state. One-shot commands do not depend on it. */
let streamState: NativePreviewStreamState = "idle";
let streamGeneration = 0;

/** The live stream's subscription state. `failed` means live events cannot arrive. */
export function nativePreviewStreamState(): NativePreviewStreamState {
	return streamState;
}

/** In-process subscribers. A `Set` so subscribe/unsubscribe is O(1) and safe. */
const listeners = new Set<NativePreviewListener>();

/** The active unsubscribe handle, or `null` when not installed. */
let unlisten: UnlistenFn | null = null;

/**
 * Whether the surface is currently installed.
 *
 * Distinct from `unlisten !== null` because the Rust-side unsubscribe is
 * asynchronous: a frame can still arrive for a moment after teardown, and a
 * torn-down surface must not resurrect.
 */
let installed = false;

/**
 * Lifetime counter. Every install captures its own generation and the handler
 * ignores frames stamped with any other one.
 *
 * The Rust-side unlisten is asynchronous, so a callback from a previous
 * lifetime can still be registered when the next one starts — and `app.emit`
 * broadcasts to **every** listener of an event, so that stale callback would
 * deliver a second copy of each frame. Bumping this on teardown retires it.
 */
let generation = 0;

/**
 * Build the `data:` URL an `<img>` can paint.
 *
 * The prefix is added **here and only here**: the Rust side asserts the body
 * carries no prefix (`preview_frame_png_is_a_paintable_data_url_body`), because
 * a prefix on both sides would double up and paint nothing.
 *
 * Memoized per frame object: the overlay re-renders for reasons unrelated to
 * a new arrival (parent renders, gate flips), and rebuilding a ~MB string on
 * every render is pure main-thread churn for identical bytes. A `WeakMap`
 * keyed on object identity returns the same string for the same frame and
 * releases it when the frame is dropped.
 */
const dataUrlCache = new WeakMap<NativePreviewImage, string>();

export function nativePreviewDataUrl(image: NativePreviewImage): string {
	const hit = dataUrlCache.get(image);
	if (hit !== undefined) return hit;
	const url = `data:image/png;base64,${image.png_base64}`;
	dataUrlCache.set(image, url);
	return url;
}

/**
 * The most recent native pixels, or `null` if none have arrived yet.
 *
 * `null` is a meaningful state — "no native pixels are available" — and callers
 * must not read it as "a black frame". It is the normal state on the web build,
 * and in the shell until the user enables preview.
 */
export function getNativePreviewImage(): NativePreviewImage | null {
	return latest;
}

/**
 * The pixels the overlay may paint: the latest frame AND the gate.
 * Native OFF reads as `null` even when a stale frame is still stored, so a
 * consumer that only reads this can never cover the web renderer while the
 * user asked for the web pipeline.
 */
export function getVisibleNativePreviewImage(): NativePreviewImage | null {
	return gateOpen ? latest : null;
}

/**
 * Whether the shared canvas owns the program monitor: the gate AND a live
 * shared frame. The overlay reads this (not per-frame arrivals), so video
 * frames never cause component re-renders.
 */
export function getVisibleSharedPreviewActive(): boolean {
	return gateOpen && getSharedPreviewActive();
}

/**
 * The program monitor's surface state, for `scene/native-preview-surface`.
 *
 * - `live`: the streaming pipeline delivered frames and the canvas is
 *   painting them.
 * - `waiting`: gate is open, no frame decoded/painted yet.
 * - `failed`: WebGPU unavailable, or the stream reported a fault (the
 *   reason rides on the banner).
 * - `off`: the gate is closed — unreachable while always-on holds (kept as
 *   a diagnostic only; there is no switch anymore).
 * - `no-shell`: outside the Tauri shell the native pipeline cannot run, so
 *   the Next app is a UI development environment with no functional preview.
 */
export type PreviewSurfaceState =
	| "live"
	| "waiting"
	| "off"
	| "no-shell"
	| "failed";

export function getPreviewSurfaceState(): PreviewSurfaceState {
	if (!isNativeShell()) return "no-shell";
	if (!gateOpen) return "off";
	const stream = getWebGPUPreviewSnapshot();
	if (stream.status === "failed") return "failed";
	if (stream.status === "idle") return "waiting";
	if (stream.status === "live") {
		// Presence of a past frame record is NOT proof of a working monitor.
		// Freshness comes from the last successful presentation only.
		const age = stream.lastFrameAt > 0 ? Date.now() - stream.lastFrameAt : Infinity;
		return age <= PREVIEW_LIVENESS_MS ? "live" : "waiting";
	}
	return "waiting";
}

/**
 * Drop the stored pixels and notify. The disable path calls this (via the
 * gate) so toggling Native OFF instantly unpaints the overlay; the overlay
 * re-reads its snapshot (`null`) and renders nothing.
 */
export function clearNativePreviewImage(): void {
	latest = null;
	notifyChanged();
}

/**
 * Delivery coalescing — newest-frame-wins on the consumer side.
 *
 * The shell can deliver several frames before the browser paints once (a
 * busy main thread, a 30fps stream vs a 60Hz display). Notifying React and
 * swapping the `<img>` per arrival means N full renders + N image decodes
 * for N arrivals, of which N-1 are stale before they paint — the RAF
 * starvation the lag investigation measured (100–200ms gaps, 72 commits/s).
 *
 * So the mirror is a one-frame buffer: every arrival is stored synchronously
 * (no pixel is ever lost to the store), but subscribers are flushed at most
 * once per `requestAnimationFrame`, delivering only the newest frame. This is
 * still push-only — the flush is scheduled solely by an arrival, never by a
 * timer — and where there is no rAF (tests, SSR) delivery stays synchronous.
 */
let flushScheduled = false;

/** Frames stored since boot (every arrival, including coalesced ones). */
let arrivalCount = 0;

/** Flushes delivered to subscribers (≤ arrivals; one per delivered frame). */
let deliveredCount = 0;

/** Frames actually decoded by the overlay `<img>` (≤ deliveries). */
let decodedCount = 0;

/** Project revision of the last decoded overlay frame (`undefined` = none yet). */
let lastDecodedRevision: number | undefined;

/** Overlay image decode failures since boot. */
let decodeErrorCount = 0;

/** Throttle state for the D1 heartbeat below (shell only). */
let lastDiagMs = 0;
let lastDiagDims = "";
let arrivalsSinceDiag = 0;

/**
 * Wall time (`performance.now`) of the most recent arrival. Compared against
 * the overlay's image `onLoad` in `reportNativePreviewDecoded` to measure
 * the arrival→decode span — the only UI-display latency number that is
 * measurable without a shared clock with the Rust side.
 */
let lastArrivalMs = 0;

/**
 * Most recent arrival→decode span in ms (`null` = no decode reported yet).
 * Approximate by construction: newest-wins coalescing means the decoded
 * frame may be newer than some arrivals counted against it, so this reads as
 * "how long the freshest image took to decode after arrival", never as
 * a per-frame pipeline stage.
 */
let lastArrivalToDecodeMs: number | null = null;

function flushCoalesced(): void {
	flushScheduled = false;
	const image = latest;
	deliveredCount += 1;
	if (image) {
		// Copy before iterating: a listener may unsubscribe itself.
		for (const listener of [...listeners]) listener(image);
	}
	notifyChanged();
}

function scheduleFlush(): void {
	if (flushScheduled) return;
	if (typeof requestAnimationFrame === "function") {
		flushScheduled = true;
		requestAnimationFrame(flushCoalesced);
	} else {
		// No rAF (unit tests, SSR): preserve synchronous delivery so the
		// writer contract holds without a frame loop.
		flushCoalesced();
	}
}

/**
 * Arrival/delivery/decode telemetry: how many frames the shell delivered,
 * how many the UI passed to subscribers, how many the overlay image actually
 * decoded, and how many arrivals were coalesced away (`arrived - delivered`).
 * Delivery is not paint proof: only the overlay's image lifecycle can report
 * whether the browser decoded the bytes.
 */
export interface NativePreviewDeliveryStats {
	/** Every frame stored in the mirror, including ones never delivered. */
	arrived: number;
	/** Flushes delivered to subscribers (one per delivered frame, at most). */
	delivered: number;
	/** Overlay image loads that completed successfully. */
	decoded: number;
	/** Overlay image decode failures. */
	decodeErrors: number;
	/** Arrivals subsumed by a newer frame before delivery. */
	coalesced: number;
	/**
	 * Most recent arrival→decode span in ms (`null` = no decode reported
	 * yet). Approximate by construction — see `lastArrivalToDecodeMs`.
	 */
	lastArrivalToDecodeMs: number | null;
}

export function getNativePreviewDeliveryStats(): NativePreviewDeliveryStats {
	return {
		arrived: arrivalCount,
		delivered: deliveredCount,
		decoded: decodedCount,
		decodeErrors: decodeErrorCount,
		coalesced: arrivalCount - deliveredCount,
		lastArrivalToDecodeMs,
	};
}

/**
 * Report that the overlay image finished decoding. Called from the image's
 * load lifecycle, not from arrival or subscriber delivery. The revision
 * proves WHICH slider value reached the screen: compare with the scrub
 * `done … rev=<n> PUBLISHED` line for the same revision.
 */
export function reportNativePreviewDecoded(image?: NativePreviewImage): void {
	decodedCount += 1;
	if (typeof image?.revision === "number") lastDecodedRevision = image.revision;
	if (lastArrivalMs > 0) {
		lastArrivalToDecodeMs = performance.now() - lastArrivalMs;
	}
	if (typeof image?.frame_index === "number" && isNativeShell()) {
		pvLog(
			"preview-frame decoded",
			`session=${image.transport_sequence ?? "-"}`,
			`frame=${image.frame_index}`,
			`ring=${image.ring_sequence ?? "-"}`,
			`generation=${image.generation ?? "-"}`,
			`timestamp_us=${image.timestamp_us ?? "-"}`,
			`projrev=${image.revision ?? "-"}`,
			lastArrivalToDecodeMs === null
				? "arrival-to-decode=-"
				: `arrival-to-decode=${lastArrivalToDecodeMs.toFixed(1)}ms`,
		);
	}
}

/** Project revision of the last decoded overlay frame, if any. */
export function getNativePreviewDecodedRevision(): number | undefined {
	return lastDecodedRevision;
}

/**
 * Report that the overlay image failed to decode. Recorded for diagnosis;
 * a failed decode must not silently read as a successful paint.
 */
export function reportNativePreviewDecodeError(): void {
	decodeErrorCount += 1;
}

/**
 * The single writer for the mirror. **Both** sources of native pixels go through
 * here — the `octavius://preview-frame` stream and the on-demand
 * `octavius_render_frame` scrub path — so there is exactly one place the latest
 * pixels are stored and exactly one notification path.
 *
 * Dropped when the surface is not installed, which is what stops a scrub request
 * that was in flight across a teardown from repainting a preview the user has
 * switched off. (The stream needs a *second* guard as well — see the generation
 * check in {@link installNativePreview} — because its stale callback can outlive
 * a teardown and land in a later lifetime where `installed` is true again.)
 */
export function publishNativePreviewImage(image: NativePreviewImage): void {
	if (!installed) return;
	notePublished();
	// D1 diagnostic, throttled to a 1/sec heartbeat in the shell (proof or
	// not), so one console paste still shows what the renderer delivered —
	// dimensions plus how many sources it had to skip — without a per-frame
	// log line competing with the frames for the main thread. Guarded by
	// shell so the browser stays quiet.
	if (isNativeShell()) {
		arrivalsSinceDiag += 1;
		const dims = `${image.width}x${image.height}:skipped=${(image.skipped_sources ?? []).length}`;
		const now = performance.now();
		if (dims !== lastDiagDims || now - lastDiagMs >= 1000) {
			pvLog(
				`preview-frame published rev=${NATIVE_BUILD_REV}`,
				`${image.width}x${image.height}`,
				`skipped=${(image.skipped_sources ?? []).length}`,
				(image.skipped_sources ?? []).join(",") || "-",
				typeof image.frame_index === "number"
					? `session=${image.transport_sequence ?? "-"} frame=${image.frame_index} ring=${image.ring_sequence ?? "-"} gen=${image.generation ?? "-"} timestamp_us=${image.timestamp_us ?? "-"}`
					: "frame_identity=-",
				`x${arrivalsSinceDiag}`,
				typeof image.revision === "number" ? `projrev=${image.revision}` : "projrev=-",
				lastArrivalToDecodeMs === null
					? "decodelag=-"
					: `decodelag=${lastArrivalToDecodeMs.toFixed(1)}ms`,
			);
			lastDiagDims = dims;
			lastDiagMs = now;
			arrivalsSinceDiag = 0;
		}
	}
	arrivalCount += 1;
	lastArrivalMs = performance.now();
	latest = image;
	// Newest wins: an arrival before the scheduled flush simply replaces the
	// pending frame, so only the latest is ever delivered.
	scheduleFlush();
}

/**
 * Observe native pixels. Fires immediately with the latest snapshot when one
 * already exists, so a subscriber that mounts mid-playback is not left blank
 * until the next frame arrives.
 */
export function subscribeNativePreview(
	listener: NativePreviewListener,
): () => void {
	listeners.add(listener);
	if (latest) listener(latest);
	return () => {
		listeners.delete(listener);
	};
}

/**
 * Subscribe to the shell's preview stream. Idempotent — calling it twice does
 * not create a second listener.
 *
 * Outside the native shell this is a no-op: nothing is subscribed and the
 * mirror stays `null`, so the web editor behaves exactly as before.
 */
export function installNativePreview(): UnlistenFn {
	if (installed) return uninstallNativePreview;
	installed = true;
	const myGeneration = ++generation;
	streamGeneration = myGeneration;
	subscribePreviewStream(myGeneration);
	// The live path: inert without a WebView2 host, so the web build and
	// non-Windows shells install a no-op here. When the shared surface
	// activates, any stored fallback PNG predates it — drop it so a stale
	// fallback can neither cover the canvas nor kill the fresh activation
	// via the overlay's fallback effect.
	installSharedPreviewBridge(() => {
		if (getSharedPreviewActive()) latest = null;
		notifyChanged();
	});
	return uninstallNativePreview;
}

function subscribePreviewStream(myGeneration: number): void {
	streamState = "pending";
	notifyChanged();
	const stop = listenNativeEvent<NativePreviewFrame>(
		NATIVE_PREVIEW_FRAME_EVENT,
		(frame) => {
			// Ignore frames addressed to a retired lifetime. This covers both the
			// window between teardown and the Rust-side unlisten settling, and a
			// stale callback still registered after a re-install.
			if (generation !== myGeneration) return;
			// Narrow the wire payload to what is paintable; `transport` describes
			// why the frame exists, not what to draw. `skipped_sources` IS carried:
			// it describes these pixels, not the transport.
			publishNativePreviewImage({
				width: frame.width,
				height: frame.height,
				png_base64: frame.png_base64,
				frame_index: frame.frame_index,
				transport_sequence: frame.transport_sequence,
				ring_sequence: frame.ring_sequence,
				generation: frame.generation,
				timestamp_us: frame.timestamp_us,
				skipped_sources: frame.skipped_sources,
				...(typeof frame.revision === "number" ? { revision: frame.revision } : {}),
			});
		},
		{
			onReady: () => {
				if (generation !== myGeneration) return;
				streamState = "ready";
				notifyChanged();
			},
			onError: (error) => {
				if (generation !== myGeneration) return;
				streamState = "failed";
				if (isNativeShell()) {
					console.error(
						"[octavius] native preview stream subscription failed",
						error,
					);
				}
				notifyChanged();
			},
		},
	);

	if (!stop) {
		streamState = isNativeShell() ? "failed" : "idle";
		notifyChanged();
		return;
	}
	unlisten = stop;
}

/**
 * Retry a failed live subscription in the same lifetime. The retry is
 * event-driven: transport transitions call it when playback starts. One-shot
 * frames remain available while the stream is down.
 */
export function retryNativePreviewStream(): boolean {
	if (!installed || streamState !== "failed" || generation !== streamGeneration)
		return false;
	if (!isNativeShell()) return false;
	subscribePreviewStream(streamGeneration);
	return true;
}

/**
 * Tear the surface down: release the Rust listener, retire its generation, drop
 * the cached pixels and drop every in-process subscriber.
 *
 * The handle returned by {@link installNativePreview} **is** this function, so a
 * caller that uses the handle and one that calls this by name get identical
 * behaviour. An "uninstall" handle that only released the Rust listener would
 * leave `installed` true and make the next `install` a silent no-op — which is
 * exactly the bug this shape removes.
 *
 * Safe to call twice, and safe to call when the surface was never installed.
 */
export function uninstallNativePreview(): void {
	if (!installed && unlisten === null) return;
	uninstallSharedPreviewBridge();
	installed = false;
	generation += 1;
	streamState = "idle";
	streamGeneration = 0;
	unlisten?.();
	unlisten = null;
	latest = null;
	listeners.clear();
	// A flush scheduled before teardown must not suppress the first publish
	// of the next lifetime: the pending callback (if any) still fires, but it
	// re-arms scheduling for whatever arrives next.
	flushScheduled = false;
	// P1 hygiene: a torn-down surface must not leave the gate open for a
	// later lifetime to paint through. No notify — there are no subscribers
	// left to hear it, and the next install re-reads the snapshot.
	gateOpen = false;
	changeListeners.clear();
}

/** True while the surface is installed. Used by the on-demand refresh path. */
export function isNativePreviewInstalled(): boolean {
	return installed;
}

/**
 * True when a native shell is present. Distinct from
 * `getNativePreviewImage() !== null`: the shell can be present with no pixels
 * available (preview disabled, or paused with no scrub yet), which is the normal
 * idle state.
 */
export function isNativePreviewAvailable(): boolean {
	return isNativeShell();
}
