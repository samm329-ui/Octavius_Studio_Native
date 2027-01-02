/**
 * tests/webgpu-preview-contract.test.ts
 *
 * Structural contract for the WebGPU <canvas> preview pipeline (Rust →
 * IPC channel → navigator.gpu). The browser-frozen-reference invariants and
 * the single-pipeline rule both live here.
 *
 * RUN: node --import tsx --test tests/webgpu-preview-contract.test.ts
 */

import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const SRC = join(HERE, "../src/features/editor");
const CANVAS_SRC = join(SRC, "player/webgpu-preview-canvas.tsx");
const RENDERERS_SRC = join(SRC, "player/preview-blit-renderers.ts");
const SURFACE_SRC = join(SRC, "scene/native-preview-surface.tsx");
const SCENE_SRC = join(SRC, "scene/scene.tsx");
const EDITOR_SRC = join(SRC, "editor.tsx");
const DRIVER_SRC = join(SRC, "player/native-preview-driver.ts");
const SCRUB_SRC = join(SRC, "player/native-preview-scrub.ts");
const NATIVE_PREVIEW_SRC = join(SRC, "player/native-preview.ts");

/** Source with comments stripped — the guard scans code, not prose. */
function code(path: string): string {
	return readFileSync(path, "utf8")
		.replace(/\/\*[\s\S]*?\*\//g, " ")
		.replace(/(^|[^:])\/\/.*$/gm, "$1 ");
}

test("the WebGPU backend self-tests before the monitor paints with it", () => {
	const src = code(RENDERERS_SRC);
	assert.ok(
		src.includes("navigator") && src.includes("gpu"),
		"renderers must read navigator.gpu",
	);
	assert.ok(src.includes("requestAdapter"), "renderers must request an adapter");
	assert.ok(
		src.includes("writeTexture"),
		"renderers must upload frames via queue.writeTexture",
	);
	assert.ok(
		src.includes("getPreferredCanvasFormat"),
		"renderers must configure with the preferred format",
	);
	// A broken (blocklisted) adapter accepts device creation but executes
	// nothing: an offscreen clear must come back non-zero before WebGPU is
	// trusted. That is the whole point of the probe.
	assert.ok(
		src.includes("probeWebGPU"),
		"renderers must expose the WebGPU capability probe",
	);
	assert.ok(
		src.includes("copyTextureToBuffer") && src.includes("mapAsync"),
		"the probe must verify pixels survive an offscreen render + readback",
	);
});

test("the WebGL2 fallback exists and is selected only when the probe fails", () => {
	const canvas = code(CANVAS_SRC);
	const renderers = code(RENDERERS_SRC);
	assert.ok(
		renderers.includes("createWebGL2Renderer"),
		"renderers must provide the WebGL2 backend",
	);
	assert.ok(
		canvas.includes("probeWebGPU"),
		"the canvas must await the probe before choosing a backend",
	);
	assert.ok(
		canvas.includes("createWebGL2Renderer"),
		"the canvas must fall back to WebGL2 when WebGPU does not survive the probe",
	);
});

test("the canvas never mounts video elements or the SharedBuffer path", () => {
	const src = code(CANVAS_SRC);
	for (const forbidden of [
		"HTMLVideoElement",
		"SharedBuffer",
		"CreateSharedBuffer",
		"PostSharedBufferToScript",
		"<video",
	]) {
		assert.ok(
			!src.includes(forbidden),
			`canvas must not reference ${forbidden}`,
		);
	}
	// WebGL2 is allowed as the fallback backend, and only there: the canvas
	// must not smuggle in a WebGL1 style path or raw shader strings itself;
	// those live in the renderers module.
	assert.ok(
		!src.includes("#version"),
		"shader sources live in preview-blit-renderers.ts, not the canvas",
	);
});

test("the program monitor retains a measurable native host and reports unavailable presentation", () => {
  const surface = code(SURFACE_SRC);
  assert.ok(surface.includes("data-native-preview-host"));
  assert.ok(surface.includes("useNativeSurfaceGeometry("));
  assert.ok(surface.includes("useNativeSurfaceActive()"));
  assert.ok(surface.includes("nativePresenting && !nativeActive"));
  assert.ok(surface.includes('role="status"'));
  assert.ok(!surface.includes("<WebGPUPreviewCanvas"), "program pixels use the native presenter");
  const delivery = readFileSync(
    new URL("../../desktop/src-tauri/src/preview_loop/delivery.rs", import.meta.url), "utf8",
  );
  assert.ok(delivery.includes("Native presentation is the sole program sink"));
});

test("scene.tsx mounts the surface with the stage geometry it needs", () => {
	const scene = readFileSync(SCENE_SRC, "utf8");
	assert.ok(
		scene.includes("<NativePreviewSurface"),
		"scene.tsx must render the surface",
	);
	assert.ok(
		scene.includes("canvasWidth={canvasSize.width}") &&
			scene.includes("canvasHeight={canvasSize.height}") &&
			scene.includes("zoom={zoom}"),
		"the surface must receive the stage geometry it forwards to the shell",
	);
	assert.ok(
		!scene.includes("<video") && !scene.includes("<RemotionPlayer"),
		"scene.tsx must not mount a browser player",
	);
});

test("the streaming canvas is a DOM node — it paints with CSS intact", () => {
	const src = code(CANVAS_SRC);
	// The canvas renders through the normal DOM style stack, so Genie and
	// zoom animations apply to it. A foreign window would break them.
	// The host is *not* positioned absolutely over a panel sibling by
	// anything outside this component; it fills its container exactly.
	assert.ok(
		/style=\{\{[^}]*inset:\s*0/.test(src) || src.includes("position: \"absolute\""),
		"the canvas fills its monitor container (it is a DOM node)",
	);
	assert.ok(
		!src.includes("SetWindowPos") && !src.includes("CreateWindowExW") && !src.includes("ws_child"),
		"the canvas source never creates a native child window",
	);
});

test("no native host module exists anywhere in the tree", () => {
	const walk = (dir: string): string[] => {
		const out: string[] = [];
		for (const entry of readdirSync(dir)) {
			const full = join(dir, entry);
			if (statSync(full).isDirectory()) {
				out.push(...walk(full));
				continue;
			}
			if (/\.(ts|tsx)$/.test(entry)) out.push(full);
		}
		return out;
	};
	const forbidden = [
		join(SRC, "player/native-preview-host.ts"),
		join(SRC, "player/native-preview-host-bridge.ts"),
		join(SRC, "player/native-preview-overlay.tsx"),
		join(SRC, "player/native-preview-events.ts"),
		join(SRC, "player/monitor-overlay-sync.ts"),
	];
	for (const path of forbidden) {
		assert.ok(
			!walk(SRC).includes(path),
			`legacy module still exists: ${path}`,
		);
	}
});

test("the frame driver and scrubber still drive the rust pipeline", () => {
	const driver = code(DRIVER_SRC);
	const scrub = code(SCRUB_SRC);
	assert.ok(
		driver.includes("octavius_render_frame"),
		"driver still renders frames on demand",
	);
	assert.ok(
		scrub.includes("octavius_render_frame") || scrub.includes("requestNativeFrame"),
		"scrubber still drives renders while paused",
	);
});

test("the surface declares no native window API of its own", () => {
	const surface = code(SURFACE_SRC);
	for (const forbidden of [
		"SetWindowPos",
		"CreateWindowExW",
		"ShowWindow",
		"ws_child",
		"preview_host_attach",
		"preview_host_resize",
	]) {
		assert.ok(
			!surface.includes(forbidden),
			`surface must not reference ${forbidden}`,
		);
	}
	// The native host is a plain, flag-gated placeholder div. All Win32 work
	// lives in Rust; the surface only measures a rectangle.
	assert.ok(surface.includes("data-native-preview-host"));
});

test("editor.tsx starts the always-on driver and does not reintroduce DOM mask paint", () => {
	const editor = code(EDITOR_SRC);
	assert.ok(
		editor.includes("startNativePreviewAlwaysOn"),
		"editor must still arm the native preview",
	);
	assert.ok(
		!editor.includes("monitor-overlay-sync"),
		"the removed mask IPC pusher must not come back",
	);
	assert.ok(
		!editor.includes("native-preview-host"),
		"the removed host bridge must not come back",
	);
});

test("native-preview mirror keeps its single writer contract", () => {
	const mirror = code(NATIVE_PREVIEW_SRC);
	assert.ok(
		mirror.includes("publishNativePreviewImage"),
		"mirror keeps the single writer",
	);
	assert.ok(
		!mirror.includes("getSharedPreviewActive") || mirror.includes("getSharedPreviewActive = ()"),
		"shared-path shims stay stubbed",
	);
});

test("the canvas wires all three preview-stream bridge commands with their argument contract", () => {
	const src = code(CANVAS_SRC);
	for (const command of [
		"octavius_preview_attach_stream",
		"octavius_preview_ack",
		"octavius_preview_detach_stream",
	]) {
		assert.ok(
			src.includes(`"${command}"`),
			`canvas must invoke "${command}" as a quoted literal`,
		);
	}

	// Attach subscribes the transform-callback channel before asking the shell
	// to bind it; the response is the only active-context authority.
	assert.match(
		src,
		/"octavius_preview_attach_stream",\s*\{\s*channel:\s*`__CHANNEL__:\$\{callbackId\}`\s*\}/,
		"attach must carry the channel id returned by transformCallback",
	);
	assert.ok(
		src.indexOf("internals.transformCallback(onFrame)") <
			src.indexOf('"octavius_preview_attach_stream"'),
		"the channel must be registered before the attach is issued",
	);
	assert.match(
		src,
		/setActiveBinding\(binding,\s*bindingKey\)/,
		"the attach response must become the active binding for this canvas's monitor slot (program default preserves the original single-monitor contract)",
	);

	// Ack carries the exact identity of the frame that was uploaded, and is
	// issued only after a successful presentation.
	assert.match(
		src,
		/"octavius_preview_ack",\s*\{\s*contextId:\s*frame\.identity\.context_id,\s*sequence:\s*frame\.identity\.sequence,\s*\}/,
		"ack must carry (contextId, sequence) from the admitted frame",
	);
	assert.ok(
		src.indexOf("r.upload(") < src.indexOf('"octavius_preview_ack"'),
		"ack must follow a successful upload",
	);

	// Detach is installed as the cleanup handler for the same stream, and is
	// scoped to this canvas's context so unmounting cannot detach another
	// canvas's live stream (R12: octavius_preview_detach_stream takes an
	// optional context_id).
	// Detach selects the stream's own command by binding key, but both
	// branches scope teardown to this canvas's context (R12).
	assert.match(
		src,
		/detachHandler\.current\s*=\s*\(\)\s*=>\s*\{[\s\S]*?"octavius_preview_detach_stream",\s*\{\s*contextId:\s*boundContextId\.current\s*\?\?\s*undefined,[\s\S]*?\};/,
		"detach must be the cleanup handler and scope teardown to its own context",
	);
	assert.match(
		src,
		/"octavius_source_detach_stream",\s*\{\s*contextId:\s*boundContextId\.current\s*\?\?\s*undefined,/,
		"source detach must scope teardown to its own context identically",
	);
});

test("a late ack verdict cannot overwrite the current presentation", () => {
	const src = code(CANVAS_SRC);

	// The canvas records the exact identity it last presented, after the
	// upload and before the ack is issued.
	assert.match(
		src,
		/latestPresentedIdentity\s*=\s*useRef<FrameIdentity \| null>\(null\)/,
		"the canvas must track the last presented frame identity",
	);
	assert.ok(
		src.indexOf("r.upload(") < src.indexOf("latestPresentedIdentity.current = frame.identity"),
		"the presented identity must be recorded after a successful upload",
	);
	assert.ok(
		src.indexOf("latestPresentedIdentity.current = frame.identity") <
			src.indexOf('"octavius_preview_ack"'),
		"the presented identity must be recorded before the ack is issued",
	);

	// The ack response is fenced: cancelled mounts and verdicts naming any
	// frame other than the last presented one are dropped before they can
	// mutate monitor validity state.
	assert.match(
		src,
		/\.then\(\(verdict\) => \{[\s\S]*?if \(cancelled\) return;/,
		"a verdict arriving after unmount must be ignored",
	);
	assert.match(
		src,
		/latest\.context_id !== frame\.identity\.context_id/,
		"a verdict for a different attachment must be ignored",
	);
	assert.match(
		src,
		/latest\.sequence !== frame\.identity\.sequence/,
		"a verdict for a superseded sequence must be ignored",
	);
	assert.match(
		src,
		/latest\.generation !== frame\.identity\.generation/,
		"a verdict from an older generation must be ignored",
	);
	assert.match(
		src,
		/latest\.revision !== frame\.identity\.revision/,
		"a verdict from an older revision must be ignored",
	);
	assert.match(
		src,
		/verdict\.outcome === "duplicate"/,
		"a duplicate ack carries no new verdict and must not erase confirmed validity",
	);
	assert.ok(
		src.indexOf("latest.revision !== frame.identity.revision") <
			src.indexOf("applyNativePresentationVerdict(verdict)"),
		"the stale-response fence must run before the verdict is applied",
	);

	// A re-attach is a new presentation domain: the recorded identity is
	// cleared so verdicts from the previous attachment cannot apply.
	assert.match(
		src,
		/setActiveBinding\(binding,\s*bindingKey\);[\s\S]*?latestPresentedIdentity\.current = null;/,
		"attach must clear the presented identity for the new domain",
	);
});
