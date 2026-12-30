/**
 * TXT-050 — the selected face and the selected background must be the same
 * thing in the panel, the browser preview, the native renderer and export.
 *
 * These are contract tests for the asset resolution and the preset patch that
 * feeds those consumers. Rendered-frame verification lives in
 * docs/text-subtitle-workstream.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { createExportSnapshot } from "../src/features/editor/render/export/snapshot";
import { buildPresetDetails, NONE_PRESET } from "../src/features/editor/control-item/floating-controls/text-preset-picker";
import { findCatalogFace, availableFacesForFamily, faceSpecFromPostScriptName, normalizeFontFamily } from "../src/features/editor/utils/font-faces";
import type { Project } from "../src/features/editor/engine/engine-core";

test("weight + italic selectors resolve to a real per-face file", () => {
	const faces = [700, 800, 900].map((weight) => {
		const face = findCatalogFace("Poppins", weight, "italic");
		assert.ok(face, `Poppins ${weight} italic must exist in the catalog`);
		assert.deepEqual(faceSpecFromPostScriptName(face.postScriptName), {
			weight,
			italic: true,
		});
		return face;
	});
	assert.equal(new Set(faces.map((face) => face.url)).size, faces.length,
		"each weight must have its own asset, not one shared file");
	assert.notEqual(
		faces[2].url,
		findCatalogFace("Poppins", "regular", "normal")?.url,
		"Black Italic must not point at the Regular asset",
	);
});

test("family normalization strips combined style tokens", () => {
	assert.equal(normalizeFontFamily("Poppins-ExtraBoldItalic"), "poppins");
	assert.equal(normalizeFontFamily("Poppins Black Italic"), "poppins");
	assert.equal(normalizeFontFamily("Great Vibes"), "great vibes");
});

test("the picker does not advertise a face with no asset", () => {
	// Inter ships Regular/Medium/SemiBold/Bold upright and Regular Italic,
	// but no Bold Italic. The old family-level `italic: true` flag advertised
	// it and let CSS synthesize the missing face.
	const faces = availableFacesForFamily("Inter");
	assert.ok(faces.some((face) => face.weight === 400 && face.italic));
	assert.ok(!faces.some((face) => face.weight === 700 && face.italic));
});

function projectWithTextClip(details: Record<string, unknown>): Project {
	const clip = {
		id: "c1",
		name: "caption",
		type: "text",
		trackId: "t1",
		display: { from: 0, to: 1000 },
		trim: { from: 0, to: 1000 },
		transform: {},
		details,
		appliedEffects: [],
		sourceFps: 30,
		sourceDuration: 1,
		isMerged: false,
		keyframeIds: [],
	};
	return {
		id: "p1",
		rootSequenceId: "s1",
		sequences: {
			s1: {
				id: "s1",
				name: "seq",
				fps: 30,
				duration: 1000,
				canvas: { width: 1280, height: 720 },
				trackIds: ["t1"],
			},
		},
		tracks: {
			t1: {
				id: "t1",
				name: "V1",
				type: "video",
				group: "video",
				order: 0,
				clipIds: ["c1"],
				hidden: false,
				locked: false,
				muted: false,
			},
		},
		clips: { c1: clip },
		transitions: {},
		keyframesByClip: {},
		fonts: [],
		ui: {},
		background: { type: "color", value: "#000000" },
		globalGrading: {},
	} as unknown as Project;
}

test("export snapshot registers the exact Bold/ExtraBold/Black Italic faces", () => {
	const snapshot = createExportSnapshot(
		projectWithTextClip({
			text: "Face",
			fontFamily: "Poppins",
			fontWeight: "900",
			fontStyle: "italic",
		}),
	);
	const blackItalic = snapshot.fonts.find(
		(face) => face.postScriptName === "Poppins-BlackItalic",
	);
	assert.ok(blackItalic, "Black Italic must be part of the frozen export snapshot");
	assert.equal(
		blackItalic?.url,
		findCatalogFace("Poppins", 900, "italic")?.url,
		"export must use the exact face asset the picker resolves",
	);
});

test("a no-background preset clears the still-read per-word box carriers", () => {
	const patch = buildPresetDetails(NONE_PRESET);
	assert.equal(patch.boxBackgroundEnabled, false);
	assert.equal(patch.boxColor, "transparent");
	assert.deepEqual(patch.wordBoxes, {});
	assert.deepEqual(patch.wordBackgrounds, {});
	// The reducer shallow-merges details, so an empty map is an explicit
	// replacement for a stale wordBoxes map, not a no-op.
});
