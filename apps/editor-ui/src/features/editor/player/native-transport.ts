/**
 * player/native-transport.ts
 *
 * GATE 1.2 — the `octavius://playback-tick` transport surface.
 *
 * READ-ONLY BY DESIGN
 * -------------------
 * The checklist scopes this surface as "read-only, smallest blast radius", and
 * the locked constraints require that it create **no second playback clock**
 * (Rust stays authoritative) and that disabling it cannot break the UI.
 *
 * So this module is an *observer*: it mirrors the transport the Rust
 * `PlaybackEngine` reports and notifies in-process subscribers, and it writes
 * nothing — not the playhead, not the store, not the project. Taking over the
 * playhead write is the authority handoff, and that belongs with the native
 * play/pause/seek wiring (GATE 1.3), where the web drivers are re-pointed at
 * Rust. Doing it here would put two writers on `livePlayheadRef` and violate
 * I.1 for the sake of looking finished.
 *
 * THE PAYLOAD CONTRACT
 * --------------------
 * Field-for-field mirror of `PlaybackTransport` in
 * `apps/desktop/src-tauri/src/lib.rs` (serialized with no rename attribute, so
 * the wire keys are the Rust field names exactly). Every field is required and
 * snake_case on purpose: a renamed Rust field must break the contract test
 * rather than silently arrive as `undefined`.
 *
 * NO POLLING, NO SERIALIZATION
 * ----------------------------
 * Delivery is push-only via `native-event-bridge`, so there is no interval and
  * no re-request loop. The tick carries seven scalars — the shell never serializes
 * the project per tick (I.2), and this module never asks it to.
 */

import { setPreviewLivenessActive } from "./webgpu-preview-state";
import {
	isNativeShell,
	listenNativeEvent,
	type UnlistenFn,
} from "../bridge/native-event-bridge";

/**
 * The native event name. Kept as a named constant so the surface is declared
 * once; the string literal is also what the bridge-wiring gate allow-lists.
 */
export const NATIVE_PLAYBACK_TICK_EVENT = "octavius://playback-tick";

/**
 * Anchor event — emitted on play / pause / seek / play-after-end transitions,
 * NOT every tick. The browser uses the anchor to derive a continuous playhead
 * on every browser-driven repaint, independent of how often Rust emits the
 * playback-tick event. See `native-playhead-anchor.ts`.
 */
export const NATIVE_PLAYBACK_ANCHOR_EVENT = "octavius://playback-anchor";

/**
 * Mirror of `octavius_app`'s serialized `PlaybackTransport`.
 *
 * `playhead_ms` / `playback_rate` / `loop_in_ms` / `loop_out_ms` are `f64` in
 * Rust; JSON has one number type, so they arrive as plain `number`.
 */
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

/**
 * Mirror of `octavius_app`'s serialized `PlaybackAnchor`. Emitted only on
 * transport transitions (play / pause / seek / play-after-end), so the IPC
 * cost is paid once per state change. The browser derives the visible
 * playhead from this anchor on every rAF — see
 * `native-playhead-anchor.ts`.
 */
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

/** The eight wire fields, used by the contract test to detect drift. */
export const NATIVE_ANCHOR_FIELDS = [
	"sequence",
	"anchor_playhead_ms",
	"anchor_epoch_ms",
	"playback_rate",
	"playing",
	"loop_enabled",
	"loop_in_ms",
	"loop_out_ms",
] as const satisfies readonly (keyof NativePlaybackAnchor)[];

export type NativeAnchorListener = (anchor: NativePlaybackAnchor) => void;

/** The seven wire fields, used by the contract test to detect drift. */
export const NATIVE_TRANSPORT_FIELDS = [
	"sequence",
	"playing",
	"playhead_ms",
	"playback_rate",
	"loop_enabled",
	"loop_in_ms",
	"loop_out_ms",
] as const satisfies readonly (keyof NativePlaybackTransport)[];

export type NativeTransportListener = (transport: NativePlaybackTransport) => void;

/** Latest transport reported by the shell, or `null` before the first tick. */
let latest: NativePlaybackTransport | null = null;

/** In-process subscribers. A `Set` so subscribe/unsubscribe is O(1) and safe. */
const listeners = new Set<NativeTransportListener>();

/** The active unsubscribe handle, or `null` when not installed. */
let unlisten: UnlistenFn | null = null;

/**
 * Whether the surface is currently installed.
 *
 * Distinct from `unlisten !== null` because the Rust-side unsubscribe is
 * asynchronous: a tick can still arrive for a moment after teardown, and a
 * torn-down surface must not resurrect.
 */
let installed = false;

/**
 * Lifetime counter. Every install captures its own generation and the handler
 * ignores ticks stamped with any other one.
 *
 * The Rust-side unlisten is asynchronous, so a callback from a previous
 * lifetime can still be registered when the next one starts — and `app.emit`
 * broadcasts to **every** listener of an event, so that stale callback would
 * deliver a second copy of each tick (and a second playhead write). Bumping
 * this on teardown retires it.
 */
let generation = 0;

/**
 * The most recent transport, or `null` if the shell has not ticked yet.
 *
 * `null` is a meaningful state — "no native clock is running" — and callers
 * must not read it as "paused at 0". A paused-at-zero transport is a real
 * payload (`playing: false, playhead_ms: 0`) and is reported as such.
 */
export function getNativeTransport(): NativePlaybackTransport | null {
	return latest;
}

/**
 * PLAY-001: record an APPLIED transport snapshot in the mirror.
 *
 * The mirror was previously written only by the tick-event listener, so
 * between command responses it could still report the pre-seek `playing`
 * state. The scrubber's paused-still gate reads this mirror; a stale
 * `playing: true` silently dropped the paused refresh. Applied snapshots
 * (command responses, adopted seeks) are at least as authoritative as tick
 * events, so the driver notes them here BEFORE the scrubber is notified.
 * Listener notification stays with the tick path + the driver's own apply
 * fan-out — this only moves the cached snapshot.
 */
export function noteAppliedNativeTransport(transport: NativePlaybackTransport): void {
	latest = transport;
	setPreviewLivenessActive(transport.playing === true);
}

/**
 * Observe the native transport. Fires immediately with the latest snapshot when
 * one already exists, so a subscriber that mounts mid-playback is not left
 * blank until the next tick.
 */
export function subscribeNativeTransport(listener: NativeTransportListener): () => void {
	listeners.add(listener);
	if (latest) listener(latest);
	return () => {
		listeners.delete(listener);
	};
}

/**
 * Subscribe to the shell's playback clock. Idempotent — calling it twice does
 * not create a second listener.
 *
 * Outside the native shell this is a no-op: nothing is subscribed and the
 * mirror stays `null`, so the web editor behaves exactly as before.
 */
export function installNativeTransport(): UnlistenFn {
	if (installed) return uninstallNativeTransport;
	installed = true;
	const myGeneration = ++generation;

	const stop = listenNativeEvent<NativePlaybackTransport>(
		NATIVE_PLAYBACK_TICK_EVENT,
		(transport) => {
			// Ignore ticks addressed to a retired lifetime. This covers both the
			// window between teardown and the Rust-side unlisten settling, and a
			// stale callback still registered after a re-install.
			if (generation !== myGeneration) return;
			latest = transport;
			setPreviewLivenessActive(transport.playing === true);
			// Copy before iterating: a listener may unsubscribe itself.
			for (const listener of [...listeners]) listener(transport);
		},
	);

	unlisten = stop ?? (() => {});
	return uninstallNativeTransport;
}

/**
 * Tear the surface down: release the Rust listener, retire its generation, drop
 * the cached snapshot and drop every in-process subscriber.
 *
 * The handle returned by {@link installNativeTransport} **is** this function, so
 * a caller that uses the handle and one that calls this by name get identical
 * behaviour. An "uninstall" handle that only released the Rust listener would
 * leave `installed` true and make the next `install` a silent no-op — which is
 * exactly the bug this shape removes.
 *
 * Disabling the bridge must not break the UI, so this never touches playhead,
 * store or project state.
 *
 * Safe to call twice, and safe to call when the surface was never installed.
 */
export function uninstallNativeTransport(): void {
	if (!installed && unlisten === null) return;
	installed = false;
	generation += 1;
	unlisten?.();
	unlisten = null;
	latest = null;
	listeners.clear();
}

/**
 * True when a native shell is present. Distinct from `getNativeTransport() !==
 * null`: the shell can be present with no clock running (paused, or the
 * transport never started), and that is exactly the state GATE 1.2 lands in
 * until 1.3 wires play/pause.
 */
export function isNativeTransportAvailable(): boolean {
	return isNativeShell();
}
