/**
 * TXT-003 — preview parity primitives.
 *
 * One opacity-folding helper (render/shared/caption-box-style.ts) serves
 * the player styles, the edit-panel mini preview and the shared box
 * style, mirroring Rust fold_layer_rgba. Box opacity defaults to the
 * Rust builder's 0.8. Outline-only clips must emit a text stroke in the
 * player instead of dropping the outline on the floor.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import {
	applyOpacityToColor,
	buildCaptionBoxStyle,
} from "../src/features/editor/render/shared/caption-box-style";
import { calculateTextStyles } from "../src/features/editor/player/styles";

test("opacity fold: hex forms", () => {
	assert.equal(applyOpacityToColor("#ff0000", 0.5), "rgba(255, 0, 0, 0.5)");
	assert.equal(applyOpacityToColor("#f00", 0.5), "rgba(255, 0, 0, 0.5)");
	// 8-digit hex carries alpha 0x80/255 ≈ 0.502; folded by 0.5 → ≈0.251.
	const folded = applyOpacityToColor("#ff000080", 0.5);
	assert.match(folded, /^rgba\(255, 0, 0, 0\.25\d*\)$/);
});

test("opacity fold: rgb/rgba forms multiply existing alpha", () => {
	assert.equal(applyOpacityToColor("rgb(10, 20, 30)", 0.5), "rgba(10, 20, 30, 0.5)");
	assert.equal(
		applyOpacityToColor("rgba(0, 0, 0, 0.75)", 0.5),
		"rgba(0, 0, 0, 0.375)",
	);
});

test("opacity fold: passthrough and clamping", () => {
	assert.equal(applyOpacityToColor("transparent", 0.5), "transparent");
	assert.equal(applyOpacityToColor("", 0.5), "");
	assert.equal(applyOpacityToColor("#ff0000", 2), "rgba(255, 0, 0, 1)");
	assert.equal(applyOpacityToColor("#ff0000", -1), "rgba(255, 0, 0, 0)");
	assert.equal(applyOpacityToColor("not-a-color", 0.5), "not-a-color");
});

test("shared box style folds rgba solid colours (previously ignored)", () => {
	const style: any = buildCaptionBoxStyle({
		enabled: true,
		fillType: "solid",
		solidColor: "rgba(0, 0, 0, 0.75)",
		solidOpacity: 0.5,
		padX: 10,
		padY: 5,
		radiusTL: 4,
		radiusTR: 4,
		radiusBR: 4,
		radiusBL: 4,
		blur: 0,
	});
	assert.equal(style.backgroundColor, "rgba(0, 0, 0, 0.375)");
});

test("box fills do not emit browser-only backdrop blur (native parity)", () => {
	for (const fillType of ["glass", "solid"] as const) {
		const style: any = buildCaptionBoxStyle({
			enabled: true,
			fillType,
			solidColor: "#000000",
			solidOpacity: 0.8,
			padX: 10,
			padY: 5,
			radiusTL: 4,
			radiusTR: 4,
			radiusBR: 4,
			radiusBL: 4,
			// Legacy serialized value; the native caption renderer ignores it.
			blur: 12,
		});
		assert.equal(style.backdropFilter, undefined);
		assert.equal(style.WebkitBackdropFilter, undefined);
	}
});

test("player text styles: outline-only emits text stroke; stroke wins when both present", () => {
	const outlineOnly: any = calculateTextStyles({
		effects: {
			outline: { enabled: true, layers: [{ color: "#00ff00", width: 3, opacity: 1 }] },
		},
	} as any);
	assert.equal(outlineOnly.WebkitTextStroke, "3px rgba(0, 255, 0, 1)");

	const both: any = calculateTextStyles({
		effects: {
			stroke: { enabled: true, layers: [{ color: "#ff0000", width: 2, opacity: 1 }] },
			outline: { enabled: true, layers: [{ color: "#00ff00", width: 3, opacity: 1 }] },
		},
	} as any);
	assert.equal(both.WebkitTextStroke, "2px rgba(255, 0, 0, 1)");
});

test("player text styles: box opacity defaults to Rust builder's 0.8", () => {
	const style: any = calculateTextStyles({
		boxBackgroundEnabled: true,
		boxColor: "#102030",
		boxStyle: "solid",
	} as any);
	assert.equal(style.backgroundColor, "rgba(16, 32, 48, 0.8)");
});
