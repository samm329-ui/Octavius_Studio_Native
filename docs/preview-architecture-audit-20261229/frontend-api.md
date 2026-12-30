# Frontend API index

Exported declarations from Preview control and surface modules. Function bodies are omitted. Legacy or diagnostic exports may be present; export alone does not imply runtime use. See [contracts](contracts.md) for call relationships.

## [apps/editor-ui/src/features/editor/player/native-transport-driver.ts](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts)

- [L85](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L85)

~~~ts
export type NativeInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;
~~~

- [L96](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L96)

~~~ts
export type NativeSeekOrigin =
	| "ruler"
	| "rulerClick"
	| "rulerDrag"
	| "playheadDrag"
	| "seekBarDrag"
	| "timelineRuler"
	| "timelineClick"
	| "unknown";
~~~

- [L112](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L112)

~~~ts
export interface NativeTransportRouter {
	play(): Promise<NativePlaybackTransport | null>;
	pause(): Promise<NativePlaybackTransport | null>;
	toggle(currentlyPlaying: boolean): Promise<NativePlaybackTransport | null>;
	seek(timeMs: number, origin?: NativeSeekOrigin): Promise<NativePlaybackTransport | null>;
	stepFrames(frames: number): Promise<NativePlaybackTransport | null>;
	/** Stop: pause + rewind to 0 (no stop button exists yet; API-ready). */
	stop(): Promise<NativePlaybackTransport | null>;
	/** Preview speed; clamped natively to 0.1–4 like the TS reducer. */
	setRate(rate: number): Promise<NativePlaybackTransport | null>;
	/** Mark-in/out loop; transport-local, never mirrored into the project. */
	setLoop(enabled: boolean, inMs: number, outMs: number): Promise<NativePlaybackTransport | null>;
	/** Read the current transport (hydration / polling fallback). */
	getTransport(): Promise<NativePlaybackTransport | null>;
	/**
	 * Push externally-asserted store truth into the native clock so the two
	 * cannot diverge (used after local undo/redo/load, which rewrite
	 * playhead/history outside the transport commands).
	 */
	syncFromStore(playheadMs: number, playing: boolean, rate: number): Promise<NativePlaybackTransport | null>;
}
~~~

- [L144](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L144)

~~~ts
export function createNativeTransportRouter(invoke: NativeInvoke): NativeTransportRouter
~~~

- [L261](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L261)

~~~ts
export const nativeTransportRouter: NativeTransportRouter =
~~~

- [L293](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L293)

~~~ts
export function isNativeTransportPlayPending(): boolean
~~~

- [L298](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L298)

~~~ts
export function subscribeNativePlayPending(listener: () => void): () => void
~~~

- [L314](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L314)

~~~ts
export type NativeTransportSource = "command" | "event";
~~~

- [L333](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L333)

~~~ts
export function applyNativeTransport(
	t: NativePlaybackTransport,
	source: NativeTransportSource = "command",
): boolean
~~~

- [L479](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L479)

~~~ts
export function syncStoreTruthToNativeClock(): void
~~~

- [L502](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L502)

~~~ts
export function driveNativeTransport(
	intent:
		| { type: "play" }
		| { type: "pause" }
		| { type: "toggle"; currentlyPlaying: boolean }
		| { type: "seek"; timeMs: number; origin?: NativeSeekOrigin }
		| { type: "stepFrames"; frames: number }
		| { type: "rate"; rate: number }
		// Added for the `loop` AI tool / `/loop`: the native clock owns looping,
		// so a store-only work area never actually looped in the shell.
		| { type: "loop"; enabled: boolean; inMs: number; outMs: number },
): Promise<NativePlaybackTransport | null>
~~~

- [L671](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L671)

~~~ts
export function beginNativeSeek(): void
~~~

- [L680](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L680)

~~~ts
export function noteNativeSeek(): void
~~~

- [L690](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L690)

~~~ts
export function finishNativeSeek(): { targetMs: number | null; resume: boolean }
~~~

- [L696](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L696)

~~~ts
export function isNativeSeeking(): boolean
~~~

- [L701](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L701)

~~~ts
export function __resetNativeSeekForTests(): void
~~~

- [L711](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L711)

~~~ts
export function installNativeTransportDriver(): () => void
~~~

- [L731](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L731)

~~~ts
export function uninstallNativeTransportDriver(): void
~~~

- [L752](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L752)

~~~ts
export function isNativeTransportDriving(): boolean
~~~


## [apps/editor-ui/src/features/editor/player/native-transport.ts](../../apps/editor-ui/src/features/editor/player/native-transport.ts)

- [L46](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L46)

~~~ts
export const NATIVE_PLAYBACK_TICK_EVENT =
~~~

- [L54](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L54)

~~~ts
export const NATIVE_PLAYBACK_ANCHOR_EVENT =
~~~

- [L62](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L62)

~~~ts
export interface NativePlaybackTransport {
	/** Monotonic transition sequence from the Rust transport. */
	sequence: number;
	/** True while the native transport is advancing. */
	playing: boolean;
	/** Authoritative playhead position in milliseconds. */
	playhead_ms: number;
	/** Playback rate multiplier (1 = real time). */
	playback_rate: number;
	/** Whether the work-area loop is armed. */
	loop_enabled: boolean;
	/** Loop in-point in milliseconds. */
	loop_in_ms: number;
	/** Loop out-point in milliseconds. */
	loop_out_ms: number;
}
~~~

- [L86](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L86)

~~~ts
export interface NativePlaybackAnchor {
	/** Monotonic transition sequence from the Rust transport. */
	sequence: number;
	/** Playhead position at the moment the anchor was captured (ms). */
	anchor_playhead_ms: number;
	/** Wall-clock millisecond at the Rust side when the anchor was captured.
	 *  Field is reserved for future cross-process wall-clock use; the browser
	 *  today uses its own `performance.now()` receive-stamp instead, because
	 *  Rust's monotonic `Instant` and the browser's `performance.now()` are
	 *  not in a shared time origin. */
	anchor_epoch_ms: number;
	/** Playback rate active at the anchor moment (1 = real time). */
	playback_rate: number;
	/** True iff the transport is currently playing at the anchor moment. */
	playing: boolean;
	/** True iff a mark-in/out loop was armed at the anchor moment. */
	loop_enabled: boolean;
	/** Loop in-point (ms) at the anchor moment. */
	loop_in_ms: number;
	/** Loop out-point (ms) at the anchor moment. */
	loop_out_ms: number;
}
~~~

- [L110](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L110)

~~~ts
export const NATIVE_ANCHOR_FIELDS =
~~~

- [L121](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L121)

~~~ts
export type NativeAnchorListener = (anchor: NativePlaybackAnchor) => void;
~~~

- [L124](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L124)

~~~ts
export const NATIVE_TRANSPORT_FIELDS =
~~~

- [L134](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L134)

~~~ts
export type NativeTransportListener = (transport: NativePlaybackTransport) => void;
~~~

- [L173](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L173)

~~~ts
export function getNativeTransport(): NativePlaybackTransport | null
~~~

- [L189](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L189)

~~~ts
export function noteAppliedNativeTransport(transport: NativePlaybackTransport): void
~~~

- [L199](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L199)

~~~ts
export function subscribeNativeTransport(listener: NativeTransportListener): () => void
~~~

- [L214](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L214)

~~~ts
export function installNativeTransport(): UnlistenFn
~~~

- [L252](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L252)

~~~ts
export function uninstallNativeTransport(): void
~~~

- [L268](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L268)

~~~ts
export function isNativeTransportAvailable(): boolean
~~~


## [apps/editor-ui/src/features/editor/player/native-preview-scrub.ts](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts)

- [L79](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L79)

~~~ts
export const SUPERSEDED_RENDER_MESSAGE =
~~~

- [L82](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L82)

~~~ts
export type PreviewRequestReason = "transport" | "seek" | "revision" | "drag" | "manual";
~~~

- [L86](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L86)

~~~ts
export function nextPreviewRequestId(): number
~~~

- [L110](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L110)

~~~ts
export function isRenderRelevantChange(changed: readonly string[]): boolean
~~~

- [L115](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L115)

~~~ts
export interface NativePreviewScrubDeps {
	/** Render one frame at `timeMs`. Resolves `null` outside the shell. */
	requestFrame: (
		timeMs: number,
		meta: { reqId: number; reason: PreviewRequestReason },
	) => Promise<NativePreviewImage | null>;
	/** Hand the pixels to the mirror. */
	publish: (image: NativePreviewImage) => void;
	/** Whether the render loop is on. */
	isEnabled: () => boolean;
	/** Whether the mirror is still installed. */
	isInstalled: () => boolean;
	/**
	 * False while a matte revision the project references is still being
	 * staged. Requesting now would render `missingMatte: "fail"`; the stager
	 * refreshes the monitor once the pass settles.
	 */
	isReady?: () => boolean;
	/** The authoritative playhead, for the explicit "refresh now" path. */
	playheadMs: () => number;
	/** Whether the native transport is playing. While playing, the stream owns pixels. */
	isPlaying?: () => boolean;
	/** Retry a failed live subscription. Called at most once per transport transition. */
	retryStream?: () => void;
	/** Called when a request rejects. */
	onError?: (err: unknown) => void;
	/**
	 * Called with the failed request's reason + playhead after `onError`.
	 * The scrubber owns NO timers by architecture (see the contract test),
	 * so bounded failure recovery lives in the revision module, which owns
	 * the timer: production wires this to its retry scheduler, tests inject
	 * a counter. Superseded renders never reach this — only real failures.
	 */
	onRequestFailed?: (failed: { reason: PreviewRequestReason; ms: number }) => void;
	/**
	 * Current output configuration for the dedup key (`0x0` = derived).
	 * Optional so pure coalescing tests inject only the core deps; the
	 * production scrubber reads the driver's display size. A resize changes
	 * pixels for identical (playhead, revision), so it must break dedup.
	 */
	outputSize?: () => { width: number; height: number } | null;
	/**
	 * Out-of-band cancel for the in-flight render (optional, so the pure
	 * coalescing tests inject only the core deps). The shell supersedes an
	 * in-flight render only when the preview generation moves; without this a
	 * slow request (bad media decode) would block the queued newest target
	 * until it settles on its own. Fired at most once per queued wait.
	 */
	cancelInFlight?: () => void;
}
~~~

- [L166](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L166)

~~~ts
export interface PreviewRefreshOpts {
	hardCancel?: boolean;
	reason?: PreviewRequestReason;
	/**
	 * PLAY-001: explicit target for `refreshNow` only. The caller that just
	 * committed a position (e.g. playhead-drag release) knows the exact
	 * final ms, while `livePlayheadRef` still lags until the seek response
	 * lands — overriding here requests the drop frame, not a stale one.
	 * `refreshAt` ignores it (its positional argument is the target).
	 */
	timeMs?: number;
	/**
	 * Native project revision this request renders. Known only on the
	 * revision path (the revision module attaches it); seeks/transports
	 * leave it undefined and always render. Used solely to skip an
	 * identical request — same playhead, same revision, same quality — while
	 * idle.
	 */
	rev?: number;
}
~~~

- [L187](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L187)

~~~ts
export interface NativePreviewScrubber {
	/**
	 * Request a frame at `timeMs`, coalescing with anything in flight.
	 * Returns whether the request was accepted (issued or queued). A gate
	 * drop (disabled / not installed / playing / matte staging) returns
	 * `false` so callers can avoid consuming dedup state for a frame that
	 * was never requested (PLAY-001B).
	 */
	refreshAt(timeMs: number, opts?: PreviewRefreshOpts): boolean;
	/**
	 * React to an applied transport snapshot. Requests a frame **only when it is
	 * not playing**, which is the whole trigger rule.
	 *
	 * `playPending` covers the window between a Play command being issued and
	 * the transport snapshot that says `playing: true`: the preroll owns the
	 * pixels then, so the paused on-demand path must already be idle (otherwise
	 * it would race the first stream frame).
	 */
	noteTransport(transport: NativePlaybackTransport, playPending?: boolean): void;
	/** Request a frame at the current authoritative playhead. */
	refreshNow(opts?: PreviewRefreshOpts): void;
	/** True while a request is in flight (diagnostics and tests). */
	isBusy(): boolean;
}
~~~

- [L212](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L212)

~~~ts
export function createNativePreviewScrubber(
	deps: NativePreviewScrubDeps,
): NativePreviewScrubber
~~~

- [L564](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L564)

~~~ts
export const nativePreviewScrubber: NativePreviewScrubber =
~~~

- [L609](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L609)

~~~ts
export function refreshNativePreviewNow(opts?: PreviewRefreshOpts): void
~~~

- [L620](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L620)

~~~ts
export function noteNativePreviewTransport(
	transport: NativePlaybackTransport,
	playPending = false,
): void
~~~


## [apps/editor-ui/src/features/editor/player/native-preview-driver.ts](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts)

- [L45](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L45)

~~~ts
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
~~~

- [L61](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L61)

~~~ts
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
~~~

- [L90](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L90)

~~~ts
export const NATIVE_PREVIEW_CONFIG_FIELDS =
~~~

- [L98](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L98)

~~~ts
export const NATIVE_RENDERED_FRAME_FIELDS =
~~~

- [L107](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L107)

~~~ts
export type NativePreviewInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;
~~~

- [L112](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L112)

~~~ts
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
~~~

- [L146](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L146)

~~~ts
export function createNativePreviewRouter(
	invoke: NativePreviewInvoke,
): NativePreviewRouter
~~~

- [L222](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L222)

~~~ts
export const nativePreviewRouter =
~~~

- [L279](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L279)

~~~ts
export function isNativePreviewEnabled(): boolean
~~~

- [L297](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L297)

~~~ts
export function __nativePreviewReplayStateForTests(): boolean
~~~

- [L321](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L321)

~~~ts
export interface NativePreviewAdoption {
	/** The state now believed — the shell's answer, or the kept belief. */
	enabled: boolean;
	/** Whether a shell actually answered. `false` means "ask again". */
	fromShell: boolean;
}
~~~

- [L337](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L337)

~~~ts
export async function adoptNativePreviewDefaultDetailed(
	probe: (enabled: boolean) => Promise<NativePreviewConfig | null> = (
		enabled,
	) =>
		nativePreviewRouter.configure(
			enabled,
			displaySize?.width ?? 0,
			displaySize?.height ?? 0,
		),
): Promise<NativePreviewAdoption>
~~~

- [L361](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L361)

~~~ts
export async function adoptNativePreviewDefault(
	probe?: (enabled: boolean) => Promise<NativePreviewConfig | null>,
): Promise<boolean>
~~~

- [L374](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L374)

~~~ts
export async function setNativePreviewEnabled(
	enabled: boolean,
	width = 0,
	height = 0,
): Promise<NativePreviewConfig | null>
~~~

- [L419](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L419)

~~~ts
export function requestNativeFrame(
	timeMs: number,
	width = 0,
	height = 0,
	opts?: { reqId?: number; reason?: string },
): Promise<NativeRenderedFrame | null>
~~~

- [L439](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L439)

~~~ts
export function getNativePreviewDisplaySize(): { width: number; height: number } | null
~~~

- [L451](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L451)

~~~ts
export function resizeNativePreview(width: number, height: number): void
~~~

- [L478](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L478)

~~~ts
export function getNativePreviewRenderingProfile(): RenderingProfile
~~~

- [L491](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L491)

~~~ts
export function setNativePreviewRenderingProfile(profile: RenderingProfile): void
~~~

- [L533](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L533)

~~~ts
export function cancelInFlightNativePreviewRender(): void
~~~

- [L555](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L555)

~~~ts
export function __resetNativePreviewDisplayForTests(): void
~~~

- [L560](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L560)

~~~ts
export function __resetNativePreviewRenderingProfileForTests(): void
~~~


## [apps/editor-ui/src/features/editor/player/native-preview.ts](../../apps/editor-ui/src/features/editor/player/native-preview.ts)

- [L71](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L71)

~~~ts
export type SharedPreviewRate = {
	arrivalsPerSec: number;
	uploadsPerSec: number;
	coalescedPerSec: number;
	presentGapP50: number;
	presentGapP95: number;
	presentGapMaxMs: number;
};
~~~

- [L80](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L80)

~~~ts
export type SharedPreviewStats = {
	received: number;
	presented: number;
	coalesced: number;
	errors: number;
	bridge: boolean;
};
~~~

- [L88](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L88)

~~~ts
export const getSharedPreviewActive = (): boolean => …
~~~

- [L89](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L89)

~~~ts
export const getSharedPreviewEvidence = (): null => …
~~~

- [L90](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L90)

~~~ts
export const getSharedPreviewRate = (): SharedPreviewRate => …
~~~

- [L98](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L98)

~~~ts
export const getSharedPreviewStats = (): SharedPreviewStats => …
~~~

- [L105](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L105)

~~~ts
export const deactivateSharedPreview = (): void => …
~~~

- [L106](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L106)

~~~ts
export const noteSharedPreviewFallback = (): void => …
~~~

- [L107](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L107)

~~~ts
export const registerSharedPreviewCanvas = (_el: HTMLCanvasElement | null): void => …
~~~

- [L108](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L108)

~~~ts
export const unregisterSharedPreviewCanvas = (_el: HTMLCanvasElement | null): void => …
~~~

- [L109](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L109)

~~~ts
export const subscribeSharedPreviewChange = (_notify: () => void): (() => void) => …
~~~

- [L110](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L110)

~~~ts
export const installSharedPreviewBridge = (_onChange?: () => void): (() => void) => …
~~~

- [L111](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L111)

~~~ts
export const uninstallSharedPreviewBridge = (): void => …
~~~

- [L125](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L125)

~~~ts
export const NATIVE_BUILD_REV =
~~~

- [L132](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L132)

~~~ts
export const NATIVE_PREVIEW_FRAME_EVENT =
~~~

- [L147](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L147)

~~~ts
export interface NativePreviewImage {
	/** Streamed/rendered frame width in pixels. */
	width: number;
	/** Streamed/rendered frame height in pixels. */
	height: number;
	/** PNG bytes, standard base64, with NO data-url prefix. */
	png_base64: string;
	native_presented?: boolean;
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
~~~

- [L200](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L200)

~~~ts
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
~~~

- [L213](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L213)

~~~ts
export const NATIVE_PREVIEW_FRAME_FIELDS =
~~~

- [L228](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L228)

~~~ts
export const NATIVE_PREVIEW_IMAGE_FIELDS =
~~~

- [L241](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L241)

~~~ts
export type NativePreviewListener = (image: NativePreviewImage) => void;
~~~

- [L276](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L276)

~~~ts
export function subscribeNativePreviewChange(listener: () => void): () => void
~~~

- [L284](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L284)

~~~ts
export function isNativePreviewGateOpen(): boolean
~~~

- [L293](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L293)

~~~ts
export function setNativePreviewGate(open: boolean): void
~~~

- [L302](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L302)

~~~ts
export type NativePreviewStreamState = "idle" | "pending" | "ready" | "failed";
~~~

- [L309](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L309)

~~~ts
export function nativePreviewStreamState(): NativePreviewStreamState
~~~

- [L354](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L354)

~~~ts
export function nativePreviewDataUrl(image: NativePreviewImage): string
~~~

- [L369](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L369)

~~~ts
export function getNativePreviewImage(): NativePreviewImage | null
~~~

- [L379](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L379)

~~~ts
export function getVisibleNativePreviewImage(): NativePreviewImage | null
~~~

- [L388](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L388)

~~~ts
export function getVisibleSharedPreviewActive(): boolean
~~~

- [L405](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L405)

~~~ts
export type PreviewSurfaceState =
	| "live"
	| "waiting"
	| "off"
	| "no-shell"
	| "failed";
~~~

- [L412](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L412)

~~~ts
export function getPreviewSurfaceState(): PreviewSurfaceState
~~~

- [L436](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L436)

~~~ts
export function clearNativePreviewImage(): void
~~~

- [L525](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L525)

~~~ts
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
~~~

- [L543](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L543)

~~~ts
export function getNativePreviewDeliveryStats(): NativePreviewDeliveryStats
~~~

- [L560](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L560)

~~~ts
export function reportNativePreviewDecoded(image?: NativePreviewImage): void
~~~

- [L583](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L583)

~~~ts
export function getNativePreviewDecodedRevision(): number | undefined
~~~

- [L591](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L591)

~~~ts
export function reportNativePreviewDecodeError(): void
~~~

- [L607](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L607)

~~~ts
export function publishNativePreviewImage(image: NativePreviewImage): void
~~~

- [L652](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L652)

~~~ts
export function subscribeNativePreview(
	listener: NativePreviewListener,
): () => void
~~~

- [L669](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L669)

~~~ts
export function installNativePreview(): UnlistenFn
~~~

- [L689](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L689)

~~~ts
export function retryNativePreviewStream(): boolean
~~~

- [L705](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L705)

~~~ts
export function uninstallNativePreview(): void
~~~

- [L728](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L728)

~~~ts
export function isNativePreviewInstalled(): boolean
~~~

- [L738](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L738)

~~~ts
export function isNativePreviewAvailable(): boolean
~~~


## [apps/editor-ui/src/features/editor/player/native-preview-revision.ts](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts)

- [L32](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L32)

~~~ts
export const REVISION_REFRESH_DEBOUNCE_MS =
~~~

- [L46](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L46)

~~~ts
export const DRAG_PREVIEW_THROTTLE_MS =
~~~

- [L91](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L91)

~~~ts
export type RevisionIssueFn = (opts: PreviewRefreshOpts) => void;
~~~

- [L113](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L113)

~~~ts
export function noteNativeProjectRevision(
	changed: readonly string[],
	issue: RevisionIssueFn = defaultIssue,
	observeRev: () => number = observedRev,
): void
~~~

- [L193](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L193)

~~~ts
export function noteNativeDragRevision(changed: readonly string[], issue: RevisionIssueFn = defaultIssue): void
~~~

- [L198](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L198)

~~~ts
export function isEffectDragGestureActive(): boolean
~~~

- [L212](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L212)

~~~ts
export function setEffectDragGestureActive(
	active: boolean,
	issue: RevisionIssueFn = defaultIssue,
	observeRev: () => number = observedRev,
): void
~~~

- [L238](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L238)

~~~ts
export function noteEffectDragTick(issue: RevisionIssueFn = defaultIssue): void
~~~

- [L250](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L250)

~~~ts
export function __resetRevisionRefreshForTests(): void
~~~

- [L271](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L271)

~~~ts
export function __setClockForTests(fn: (() => number) | null): void
~~~

- [L276](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L276)

~~~ts
export const PREVIEW_FAILURE_RETRY_MS =
~~~

- [L278](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L278)

~~~ts
export const PREVIEW_FAILURE_RETRY_COOLDOWN_MS =
~~~

- [L286](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L286)

~~~ts
export function __setFailureRetryIssueForTests(fn: RevisionIssueFn | null): void
~~~

- [L303](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts#L303)

~~~ts
export function noteNativePreviewRequestFailed(
	reason: PreviewRequestReason,
	failedMs?: number,
): void
~~~


## [apps/editor-ui/src/features/editor/player/native-preview-ownership.ts](../../apps/editor-ui/src/features/editor/player/native-preview-ownership.ts)

- [L14](../../apps/editor-ui/src/features/editor/player/native-preview-ownership.ts#L14)

~~~ts
export function coverNativePreview(owner: symbol): () => void
~~~

- [L20](../../apps/editor-ui/src/features/editor/player/native-preview-ownership.ts#L20)

~~~ts
export function useNativePreviewCovered(): boolean
~~~


## [apps/editor-ui/src/features/editor/player/native-preview-occlusion.ts](../../apps/editor-ui/src/features/editor/player/native-preview-occlusion.ts)

- [L3](../../apps/editor-ui/src/features/editor/player/native-preview-occlusion.ts#L3)

~~~ts
export interface PreviewOcclusion {
	x: number;
	y: number;
	width: number;
	height: number;
}
~~~

- [L16](../../apps/editor-ui/src/features/editor/player/native-preview-occlusion.ts#L16)

~~~ts
export function previewOcclusionRects(): PreviewOcclusion[]
~~~

- [L23](../../apps/editor-ui/src/features/editor/player/native-preview-occlusion.ts#L23)

~~~ts
export function subscribePreviewOcclusions(listener: () => void): () => void
~~~

- [L29](../../apps/editor-ui/src/features/editor/player/native-preview-occlusion.ts#L29)

~~~ts
export function usePreviewOcclusion<T extends HTMLElement>(enabled = true)
~~~

- [L55](../../apps/editor-ui/src/features/editor/player/native-preview-occlusion.ts#L55)

~~~ts
export function setPreviewRef<T>(ref: Ref<T> | undefined, value: T | null): void
~~~


## [apps/editor-ui/src/features/editor/player/native-preview-always-on.ts](../../apps/editor-ui/src/features/editor/player/native-preview-always-on.ts)

- [L36](../../apps/editor-ui/src/features/editor/player/native-preview-always-on.ts#L36)

~~~ts
export function startNativePreviewAlwaysOn(): () => void
~~~


## [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts)

- [L23](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L23)

~~~ts
export interface NativeSurfaceStatus {
	optedIn: boolean;
	active: boolean;
	detail: string | null;
}
~~~

- [L78](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L78)

~~~ts
export function useNativeSurfaceStatus(): NativeSurfaceStatus
~~~

- [L83](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L83)

~~~ts
export function useNativeSurfaceActive(): boolean
~~~

- [L88](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L88)

~~~ts
export function nativeSurfaceStatusSnapshot(): NativeSurfaceStatus
~~~

- [L103](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L103)

~~~ts
export function useNativeSurfaceGeometry(
	hostRef: React.RefObject<HTMLElement | null>,
	enabled: boolean,
	presenting = true,
	onReady?: () => void,
	clipRef?: React.RefObject<HTMLElement | null>,
	layoutScale?: number,
): void
~~~


## [apps/editor-ui/src/features/editor/player/native-seek.ts](../../apps/editor-ui/src/features/editor/player/native-seek.ts)

- [L43](../../apps/editor-ui/src/features/editor/player/native-seek.ts#L43)

~~~ts
export type SeekDispatch = (command: EditorCommand) => void;
~~~

- [L45](../../apps/editor-ui/src/features/editor/player/native-seek.ts#L45)

~~~ts
export interface SeekPathwayDeps {
	/** Move the store playhead (synchronously, before any native leg). */
	dispatchSetPlayhead: (timeMs: number) => void;
	/** Seek the native transport clock; its paused snapshot drives stills. */
	driveTransportSeek: (timeMs: number) => void;
	/** Seek native audio to the same position. */
	driveAudioSeek: (timeMs: number) => void;
}
~~~

- [L54](../../apps/editor-ui/src/features/editor/player/native-seek.ts#L54)

~~~ts
export type SeekToTime = (timeMs: number) => void;
~~~

- [L57](../../apps/editor-ui/src/features/editor/player/native-seek.ts#L57)

~~~ts
export function createSeekToTime(deps: SeekPathwayDeps): SeekToTime
~~~

- [L70](../../apps/editor-ui/src/features/editor/player/native-seek.ts#L70)

~~~ts
export function seekToTimeMs(dispatch: SeekDispatch, timeMs: number): void
~~~

- [L83](../../apps/editor-ui/src/features/editor/player/native-seek.ts#L83)

~~~ts
export function useSeekToTime(): SeekToTime
~~~


## [apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx](../../apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx)

- [L49](../../apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx#L49)

~~~ts
export const NATIVE_PREVIEW_SURFACE_ATTR =
~~~

- [L128](../../apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx#L128)

~~~ts
export interface NativePreviewSurfaceProps {
	/** The stage clips the zoomed canvas to this editor-owned rectangle. */
	clipRef?: React.RefObject<HTMLElement | null>;
	/** Project canvas width in CSS px (layout size, before zoom). */
	canvasWidth: number;
	/** Project canvas height in CSS px (layout size, before zoom). */
	canvasHeight: number;
	/** Stage zoom the container is scaled by. */
	zoom: number;
	/** Active display mode; the canvas applies the letterbox math. */
	displayMode: DisplayMode;
	/**
	 * Whether the native child may own the pixels. Editor overlays and guides
	 * need the WebView above the footage; passing false hides the child while
	 * leaving its presenter/HWND alive for a fast resume.
	 */
	presenting?: boolean;
	/** Sequence pixel aspect (D9); absent = square. */
	pixelAspectNum?: number;
	pixelAspectDen?: number;
}
~~~


## [apps/editor-ui/src/features/editor/scene/guides/native-passive-overlays.ts](../../apps/editor-ui/src/features/editor/scene/guides/native-passive-overlays.ts)

- [L12](../../apps/editor-ui/src/features/editor/scene/guides/native-passive-overlays.ts#L12)

~~~ts
export function sendOverlay(overlay: NativeOverlay | null): Promise<void>
~~~

- [L26](../../apps/editor-ui/src/features/editor/scene/guides/native-passive-overlays.ts#L26)

~~~ts
export function useNativePassiveOverlays(canvas: CompositionSpace, grid: MonitorGridMode,
  guides: PreviewGuideState | null, enabled: boolean, playing: boolean, zoom: number)
~~~


## [apps/editor-ui/src/features/editor/scene/preview-transport.tsx](../../apps/editor-ui/src/features/editor/scene/preview-transport.tsx)


## [apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts)

- [L31](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L31)

~~~ts
export type NativeInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;
~~~

- [L37](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L37)

~~~ts
export const NATIVE_PREVIEW_RENDER_STATUS_EVENT =
~~~

- [L41](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L41)

~~~ts
export type NativePreviewRenderSegmentState =
	| "ready"
	| "queued"
	| "rendering"
	| "stale"
	| "missing"
	| "failed"
	| "cancelled";
~~~

- [L51](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L51)

~~~ts
export interface NativePreviewRenderSegmentStatus {
	startFrame: number;
	endFrameExclusive: number;
	state: NativePreviewRenderSegmentState | (string & {});
	expectedKeyHash: string;
	totalFrames: number;
}
~~~

- [L60](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L60)

~~~ts
export interface NativePreviewRenderStatus {
	enabled: boolean;
	snapshotRevision: number;
	profileHash: string;
	width: number;
	height: number;
	segments: NativePreviewRenderSegmentStatus[];
}
~~~

- [L70](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L70)

~~~ts
export type NativePreviewRenderTier = "quarter" | "half" | "full";
~~~

- [L78](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L78)

~~~ts
export interface NativePreviewRenderClient {
	/** Toggle the pipeline; OFF also clears the table + skip marker (Rust). */
	setEnabled(enabled: boolean): Promise<null>;
	/**
	 * "Render In-to-Out": enqueue a job over the mark range, or the full
	 * sequence when both marks are absent. Resolves the job id.
	 */
	generate(
		fromMs?: number,
		toMs?: number,
		tier?: NativePreviewRenderTier,
	): Promise<string | null>;
	/** Cancel one job, or every job when `jobId` is undefined. */
	cancel(jobId?: string): Promise<null>;
	/** One pull of the current status table (first paint / tests). */
	status(): Promise<NativePreviewRenderStatus | null>;
	/** Clear the whole cache directory (confirmed in the panel). */
	clear(): Promise<null>;
}
~~~

- [L103](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L103)

~~~ts
export function createNativePreviewRenderClient(
	invoke: NativeInvoke,
): NativePreviewRenderClient
~~~

- [L137](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L137)

~~~ts
export function defaultNativePreviewRenderClient(): NativePreviewRenderClient
~~~

