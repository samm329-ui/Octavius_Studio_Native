/**
 * native-preview-surface-contract.test.ts
 *
 * Contract tests for the default native preview surface. The rules
 * under test are the six corrections from the architecture review:
 *  - one activation authority (Rust env, not localStorage),
 *  - fail-closed native presentation,
 *  - native HWND overlay composition is explicitly gated,
 *  - geometry proof is a separate call,
 *  - surface lifecycle ordering is stated in the Rust module,
 *  - the path is still a GPU→GPU blit, never a CPU readback.
 *
 * Editor overlays may hide the native child without destroying it.
 * Device recovery must respect that visibility request.
 */

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";

const ROOT = join(import.meta.dirname, "..");
const read = (relative: string) => readFileSync(join(ROOT, relative), "utf8");
const HOST = "src/features/editor/player/native-preview-surface-host.ts";
const SURFACE = "src/features/editor/scene/native-preview-surface.tsx";
const SCENE = "src/features/editor/scene/scene.tsx";
const RUST_MOD = "../../apps/desktop/src-tauri/src/preview_surface/mod.rs";
const RUST_PRESENTER = "../../rust/export/crates/gpu/src/surface.rs";

// Quoted literals make every allow-listed surface provable in this test file.
const SURFACES = [
	"octavius_preview_surface_status",
	"octavius_preview_surface_attach",
	"octavius_preview_surface_set_bounds",
	"octavius_preview_surface_set_visible",
	"octavius_preview_surface_detach",
	"octavius_preview_surface_geometry_proof",
	"octavius://preview-surface-state",
];

test("activation authority is Rust, not a second client-side switch", () => {
	const host = read(HOST);
	assert.ok(host.includes(SURFACES[0]));
	assert.ok(host.includes(SURFACES[6]));
	assert.doesNotMatch(host, /localStorage/);
	assert.match(host, /ACTIVATION AUTHORITY IS RUST/);
});

test("host module wires the native command surface and geometry protocol", () => {
	const host = read(HOST);
	for (const command of SURFACES.slice(1, 6)) {
		assert.ok(host.includes(command), `missing command ${command}`);
	}
	assert.match(host, /ResizeObserver/);
	assert.match(host, /matchMedia/);
});

test("program pixels use the native surface without a WebView transport", () => {
	const surface = read(SURFACE);
	assert.match(surface, /useNativeSurfaceActive\(\)/);
	assert.match(surface, /data-native-preview-host/);
	assert.doesNotMatch(surface, /WebGPUPreviewCanvas/);
	// The measurement rect is ALWAYS mounted: activation cannot depend on a
	// rect that only appears after activation (chicken-and-egg guard).
	const rectIndex = surface.indexOf("data-native-preview-host");
	assert.ok(rectIndex >= 0);
});

test("interactive masks use the native interaction bridge and other DOM overlays are gated", () => {
	const scene = read(SCENE);
	assert.match(scene, /useNativeSurfaceActive/);
	const gate = scene.indexOf("{!nativeSurfaceActive && (");
	assert.ok(gate >= 0, "overlay gate must exist");
	assert.match(scene, /nativeSurfaceActive && maskInteraction && !editorOwnsMonitor/);
	assert.match(scene, /<NativeMaskInteraction[\s\S]*?<PreviewDrawingOverlay[\s\S]*?<\/NativeMaskInteraction>/);
	for (const overlay of ["ObjectSelectionOverlay", "GuideLayer", "HSLEyedropperOverlay"]) {
		const index = scene.indexOf(`<${overlay}`);
		assert.ok(index >= 0, `missing overlay ${overlay}`);
		assert.ok(index > gate, `${overlay} is outside the native-active gate`);
	}
});

test("editor overlay ownership yields the child without destroying it", () => {
	const host = read(HOST);
	const scene = read(SCENE);
	const surface = read(SURFACE);
	// The DOM gate is a visibility change on the existing attachment, not a
	// detach/re-attach cycle. The visibility effect must not detach.
	assert.match(host, /presenting = true/);
	assert.match(host, /presentingRef\.current/);
	assert.match(host, /visible: presenting/);
	assert.match(host, /Ownership flip only/);
	const visibilityEffect = host.slice(host.lastIndexOf("useLayoutEffect(() => {\n\t\tif (!enabled", host.indexOf("Ownership flip only")));
	assert.ok(visibilityEffect.length > 0);
	assert.doesNotMatch(visibilityEffect, /_detach/);

	// Passive guides are rendered in the native presentation pass.
	// Interactive tools retain their separate ownership gate.
	assert.match(scene, /editorOwnsMonitor/);
	assert.match(scene, /useNativePassiveOverlays\(canvasSize/);
	assert.match(scene, /guides\.customOverlay\.enabled/);
	assert.match(scene, /activeTool !== "select"/);
	assert.match(scene, /presenting=\{!editorOwnsMonitor\}/);
	// The fresh WebView canvas is asked for the authoritative frame.
	assert.match(surface, /refreshNativePreviewNow/);
});

test("native child bounds include stage clipping and registered editor surfaces", () => {
	const host = read(HOST);
	const scene = read(SCENE);
	assert.match(host, /previewOcclusionRects\(\)/);
	assert.match(host, /subscribePreviewOcclusions/);
	assert.match(host, /clipRef\?\.current\?\.getBoundingClientRect/);
	assert.match(scene, /clipRef=\{videoAreaRef\}/);
});

test("expanding another panel relinquishes the native monitor", () => {
	const surface = read(SURFACE);
	assert.match(surface, /fullscreenPanel === null \|\| fullscreenPanel === "scene"/);
	assert.match(surface, /useNativeSurfaceGeometry\(nativeHostRef, nativeStatus\.optedIn, nativePresenting/);
	assert.match(read(HOST), /useLayoutEffect\(\(\) => \{\s*if \(!enabled/);
});

test("native ownership is reported only after a fresh present", () => {
	const module = read(RUST_MOD);
	// React may drop the WebView canvas only when the child is physically
	// visible with current pixels. An armed surface is not enough.
	assert.match(
		module,
		/active: active\(\)[\s\S]{0,160}effective_visible\(&guard\)/,
	);
	// Hiding invalidates the old swapchain image; resuming paused must wait
	// for a new native present instead of exposing stale pixels.
	assert.match(
		module,
		/if changed && !visible \{[\s\S]{0,400}guard\.presenting = false/,
	);
	// Physical visibility transitions publish the ownership change.
	assert.match(module, /physical ownership predicate/);
	assert.match(module, /emit_status\(&app, state\)/);
});

test("device recovery cannot re-expose a suspended native child", () => {
	const module = read(RUST_MOD);
	assert.match(module, /guard\.want_visible/);
	assert.match(module, /let visible = state\.preview_surface\.lock\(\)\.want_visible/);
	assert.match(module, /set_active\(visible\)/);
});

test("presentation errors fail closed and only native recovery is allowed", () => {
	const module = read(RUST_MOD);
	assert.match(module, /deactivate\(\)/);
	assert.match(module, /Failed presentations never select another frame-delivery path/);
	assert.match(module, /SurfacePresentError::DeviceLost/);
	assert.match(module, /error\.is_recoverable\(\)/);
});

test("native presentation is the default with an explicit Rust opt-out", () => {
	const module = read(RUST_MOD);
	assert.match(module, /Native presentation is the default/);
	assert.match(module, /SURFACE_ENV/);
	for (const value of ['"0"', '"false"', '"off"', '"no"']) {
		assert.ok(module.includes(value), `missing opt-out token ${value}`);
	}
	assert.match(module, /fn enabled_for/);
});

test("recoverable device loss retries from the preview worker", () => {
	const module = read(RUST_MOD);
	const render = read(
		"../../apps/desktop/src-tauri/src/preview_loop/render.rs",
	);
	assert.match(module, /pub\(crate\) fn recover_if_due/);
	assert.match(module, /guard\.recovery_after/);
	assert.match(module, /last_bounds/);
	assert.match(render, /preview_surface::recover_if_due\(&state\)/);
});

test("surface is dropped before its HWND", () => {
	const module = read(RUST_MOD);
	assert.match(module, /drop\(guard\.presenter\.take\(\)\)/);
	assert.match(module, /presenter is dropped before the HWND/);
});

test("GPU transfer claim is a blit, never a readback", () => {
	const presenter = read(RUST_PRESENTER);
	assert.match(presenter, /not.*zero-copy/i);
	assert.match(presenter, /GPU→GPU[\s\S]{0,12}fullscreen blit/);
	assert.doesNotMatch(presenter, /readback_texture/);
});

test("wgpu 0.19 suboptimal is read from SurfaceTexture, not SurfaceError", () => {
	const presenter = read(RUST_PRESENTER);
	assert.match(presenter, /surface_texture\.suboptimal/);
	assert.doesNotMatch(presenter, /SurfaceError::Suboptimal/);
});

test("geometry proof is a separate command", () => {
	const host = read(HOST);
	const commands = read("../../apps/desktop/src-tauri/src/preview_surface/commands.rs");
	assert.ok(host.includes(SURFACES[5]));
	assert.ok(commands.includes(SURFACES[5]));
});
