import test from "node:test";
import assert from "node:assert/strict";
import { browserMatteReference } from "../src/features/editor/rotoscope/bridge/matte-revision-plan";

test("native selection mattes are not sent through browser storage", () => {
  assert.equal(browserMatteReference({ matteSetId: "native-1", matteVersion: 1, matteStorage: "native" }), null);
});

test("browser matte references retain their exact revision", () => {
  assert.deepEqual(browserMatteReference({ matteSetId: "browser-1", matteVersion: 3 }),
    { setId: "browser-1", version: 3 });
  assert.equal(browserMatteReference({}), null);
});
