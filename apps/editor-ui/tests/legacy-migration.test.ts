/**
 * TXT-028 — saved-shorthand load-time merge migration (D1-D4 rulings).
 * Red-first suite (authored before the migration module existed):
 * fixtures are the exact saved shapes from TXT-026 inventory F1-F5.
 *
 * RUN: node --import tsx --test tests/legacy-migration.test.ts
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { migrateLegacyClipDetails } from "../src/features/editor/layout/legacy-effects-migration";

const F1 = () => ({
	fontSize: 32,
	fontFamily: "Inter-Bold",
	color: "#FFFFFF",
	wordBehavior: { mode: "currentWord", activeWordColor: "#A0D83E" },
	effects: {
		glow: { radius: 18, color: "#A0D83E", intensity: 1 },
		stroke: { width: 0.06, color: "#000000" },
		blur: { amount: 2 },
	},
	borderWidth: 2,
	borderColor: "#000000",
});

test("F1 shorthand: glow radius->blur layer, stroke fraction x current fontSize, blur amount -> details.blur", () => {
	const out: any = migrateLegacyClipDetails(F1() as any, { clipType: "caption", generatedCaption: true });
	assert.deepEqual(out.effects.glow, {
		enabled: true,
		layers: [{ color: "#A0D83E", blur: 18, intensity: 1, spread: 0, opacity: 1 }],
	});
	assert.equal(out.effects.stroke.layers[0].width, 1.92); // 0.06 * 32 (D1)
	assert.equal(out.effects.stroke.layers[0].color, "#000000");
	assert.equal(out.effects.stroke.enabled, true);
	assert.equal(out.blur, 2);
	assert.equal(out.effects.blur, undefined);
	// D3: canonical now present -> legacy carrier neutralised (established sentinel).
	assert.equal(out.borderWidth, 0);
	assert.equal(out.borderColor, "transparent");
});

test("F1 stroke width >= 1 stays px verbatim", () => {
	const d: any = F1();
	d.effects.stroke = { width: 3, color: "#111111" };
	const out: any = migrateLegacyClipDetails(d, { clipType: "caption", generatedCaption: true });
	assert.equal(out.effects.stroke.layers[0].width, 3);
});

test("D1: fractional width uses CURRENT fontSize (edited clip)", () => {
	const d: any = F1();
	d.fontSize = 100;
	const out: any = migrateLegacyClipDetails(d, { clipType: "caption", generatedCaption: true });
	assert.equal(out.effects.stroke.layers[0].width, 6); // 0.06 * 100
});

test("canonical panel-authored sub-1 width untouched (no signature)", () => {
	const d: any = {
		fontSize: 48,
		effects: { stroke: { enabled: true, layers: [{ color: "#111111", width: 0.5, opacity: 1 }] } },
	};
	const out: any = migrateLegacyClipDetails(d, { clipType: "text" });
	assert.equal(out.effects.stroke.layers[0].width, 0.5);
	assert.equal(out, d, "unchanged details returned as-is (same ref)");
});

test("TXT-020 signature: canonical 0.06 with generatedCaption converts; without ctx untouched", () => {
	const d: any = {
		fontSize: 32,
		effects: { stroke: { enabled: true, layers: [{ color: "#000000", width: 0.06, opacity: 1 }] } },
	};
	const noCtx: any = migrateLegacyClipDetails(d, { clipType: "caption" });
	assert.equal(noCtx.effects.stroke.layers[0].width, 0.06);
	const withCtx: any = migrateLegacyClipDetails(d, { clipType: "caption", generatedCaption: true });
	assert.equal(withCtx.effects.stroke.layers[0].width, 1.92);
});

test("F2 factory shape: borderWidth-only -> canonical layer + neutralised", () => {
	const d: any = { fontSize: 48, borderWidth: 2, borderColor: "#000000" };
	const out: any = migrateLegacyClipDetails(d, { clipType: "caption" });
	assert.deepEqual(out.effects.stroke, {
		enabled: true,
		layers: [{ color: "#000000", width: 2, opacity: 1 }],
	});
	assert.equal(out.borderWidth, 0);
	assert.equal(out.borderColor, "transparent");
});

test("D3 both-present: canonical layers verbatim, legacy neutralised", () => {
	const layers = [
		{ color: "#111111", width: 2, opacity: 0.9, enabled: true },
		{ color: "#222222", width: 5, opacity: 0.5, enabled: false },
	];
	const d: any = {
		fontSize: 48,
		borderWidth: 7,
		borderColor: "#ff0000",
		effects: { stroke: { enabled: true, layers } },
	};
	const out: any = migrateLegacyClipDetails(d, { clipType: "text" });
	assert.deepEqual(out.effects.stroke.layers, layers);
	assert.equal(out.effects.stroke.enabled, true);
	assert.equal(out.borderWidth, 0);
	assert.equal(out.borderColor, "transparent");
});

test("F3 legacy top-level glow: caption domain preserves intensity/spread; plain normalises", () => {
	const glow = { enabled: true, color: "#FF0000", blur: 20, intensity: 2, spread: 3, opacity: 0.5 };
	const cap: any = migrateLegacyClipDetails(
		{ fontSize: 48, wordBehavior: { mode: "plain" }, glow: { ...glow } } as any,
		{ clipType: "caption" },
	);
	assert.deepEqual(cap.effects.glow.layers[0], { color: "#FF0000", blur: 20, intensity: 2, spread: 3, opacity: 0.5 });
	assert.equal(cap.glow, null);

	const plain: any = migrateLegacyClipDetails(
		{ fontSize: 48, glow: { ...glow } } as any,
		{ clipType: "text" },
	);
	assert.equal(plain.effects.glow.layers[0].intensity, 1);
	assert.equal(plain.effects.glow.layers[0].spread, 0);
	assert.equal(plain.effects.glow.layers[0].blur, 20);
	assert.equal(plain.glow, null);
});

test("F4 boxShadow preserved untouched (dual-role carrier ambiguity)", () => {
	const d: any = { fontSize: 48, boxShadow: { x: 2, y: 3, blur: 4, color: "#123123" } };
	const out: any = migrateLegacyClipDetails(d, { clipType: "text" });
	assert.deepEqual(out.boxShadow, { x: 2, y: 3, blur: 4, color: "#123123" });
	assert.equal(out.effects?.shadow, undefined);
});

test("D2: per-word glow radius deep-unchanged", () => {
	const wordGlows = { "0": { radius: 22, color: "#C8FF00", intensity: 1.2 } };
	const d: any = { fontSize: 48, wordGlows, effects: { glow: { radius: 10, color: "#00f" } } };
	const out: any = migrateLegacyClipDetails(d, { clipType: "caption" });
	assert.deepEqual(out.wordGlows, wordGlows);
	// Clip-level shorthand glow still migrates.
	assert.equal(out.effects.glow.layers[0].blur, 10);
});

test("preservation: unknown fields, layer order, enabled states survive migration", () => {
	const d: any = {
		fontSize: 32,
		customSentinel: { keep: [1, 2, 3] },
		effects: {
			customKind: { enabled: true, layers: [{ z: 9 }] },
			glow: { radius: 18, color: "#A0D83E", intensity: 1, customGlowField: "stay" },
			stroke: { enabled: true, layers: [
				{ color: "#111111", width: 0.06, opacity: 0.9, enabled: false, layerCustom: 7 },
				{ color: "#222222", width: 5, opacity: 0.5 },
			] },
		},
	};
	const out: any = migrateLegacyClipDetails(d, { clipType: "caption", generatedCaption: true });
	assert.deepEqual(out.customSentinel, { keep: [1, 2, 3] });
	assert.deepEqual(out.effects.customKind, { enabled: true, layers: [{ z: 9 }] });
	assert.equal(out.effects.glow.customGlowField, "stay");
	assert.equal(out.effects.stroke.layers.length, 2);
	assert.equal(out.effects.stroke.layers[0].enabled, false);
	assert.equal(out.effects.stroke.layers[0].layerCustom, 7);
	assert.equal(out.effects.stroke.layers[0].width, 1.92);
	assert.equal(out.effects.stroke.layers[1].width, 5);
});

test("idempotence: second migration is a no-op (same ref); marker only when changed", () => {
	const once: any = migrateLegacyClipDetails(F1() as any, { clipType: "caption", generatedCaption: true });
	assert.equal(once.__effectsMigratedV1, true);
	const twice: any = migrateLegacyClipDetails(once, { clipType: "caption", generatedCaption: true });
	assert.equal(twice, once);
	assert.equal(twice.effects.stroke.layers[0].width, 1.92);

	const pristine: any = { fontSize: 48, effects: { stroke: { enabled: true, layers: [{ color: "#111111", width: 3, opacity: 1 }] } } };
	const out: any = migrateLegacyClipDetails(pristine, { clipType: "text" });
	assert.equal(out, pristine);
	assert.equal(out.__effectsMigratedV1, undefined);
});

test("JSON round-trip: migrated details serialize/reload identically", () => {
	const once: any = migrateLegacyClipDetails(F1() as any, { clipType: "caption", generatedCaption: true });
	assert.deepEqual(JSON.parse(JSON.stringify(once)), once);
});

test("writer: autoCaptionEffectsDetails emits generation-time px width 1.92 (D4)", async () => {
	const m: any = await import("../src/features/editor/captions/auto-caption-effects");
	const frag = m.autoCaptionEffectsDetails();
	assert.equal(frag.effects.stroke.layers[0].width, 1.92);
	assert.equal(frag.borderWidth, 0);
});
