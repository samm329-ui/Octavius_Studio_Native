import assert from "node:assert/strict";
import test from "node:test";
import { TextCompositionSession } from "../src/features/editor/panels/utils/text-composition";

test("IME drafts remain local and the final text commits once", () => {
	const session = new TextCompositionSession();
	session.start();
	assert.deepEqual(session.change("に", ""), { draft: "に" });
	assert.deepEqual(session.change("日本", ""), { draft: "日本" });
	assert.equal(session.end("日本", ""), "日本");
	assert.deepEqual(session.change("日本", ""), {});
	assert.deepEqual(session.change("日本語", "日本"), { commit: "日本語" });
});

test("cancelled composition and ordinary empty edits are handled", () => {
	const session = new TextCompositionSession();
	session.start();
	assert.deepEqual(session.change("draft", "old"), { draft: "draft" });
	assert.equal(session.end("old", "old"), null);
	assert.deepEqual(session.change("old", "old"), {});
	assert.deepEqual(session.change("", "old"), { commit: "" });
});
