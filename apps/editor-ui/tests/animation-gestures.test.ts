/**
 * A6 — bounded drag machines migrated to the shared pointer primitive.
 * Run: node --import tsx --test tests/animation-gestures.test.ts
 */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const src = (p: string) => readFileSync(p, "utf8");

test("keyframe drag keeps undo semantics while using the shared primitive", () => {
	const code = src("src/features/editor/panels/components/keyframe-timeline-lane.tsx");
	assert.match(code, /usePointerDrag<\{ kf: Keyframe \}>/);
	assert.match(code, /beginKeyframeEdit\(\)/);
	assert.match(code, /endKeyframeEdit\(`move keyframe/);
	assert.match(code, /excludeIds:\s*\[kf\.id\]/);
	assert.doesNotMatch(code, /window\.addEventListener\("mousemove"/);
	assert.doesNotMatch(code, /handleMouseDown/);
});

test("AUDIT: undo batch opens only on a real drag, never on a plain click", () => {
	const code = src("src/features/editor/panels/components/keyframe-timeline-lane.tsx");
	const beforeStart = code.slice(
		code.indexOf("onBeforeStart:"),
		code.indexOf("onStart:"),
	);
	const onStart = code.slice(code.indexOf("onStart:"), code.indexOf("onMove:"));
	assert.doesNotMatch(beforeStart, /beginKeyframeEdit/, "plain click must not open a batch");
	assert.match(onStart, /beginKeyframeEdit/, "real drag must open the batch");
	const onEnd = code.slice(code.indexOf("onEnd:"), code.indexOf("onCancel:"));
	assert.match(onEnd, /if \(!gestureActiveRef\.current\) return;[\s\S]*endKeyframeEdit/);
	assert.match(onStart, /beginKeyframeEdit\(\);[\s\S]*applyKeyframeMove\(data\)/);
	assert.match(code.slice(code.indexOf("onCancel:")), /cancelKeyframeEdit\(beforeGestureRef\.current\)/);
});

test("interactify Moveable stays a documented domain exception", () => {
	const code = src("src/features/editor/scene/interactions.tsx");
	assert.match(code, /interactify|Moveable/);
});
