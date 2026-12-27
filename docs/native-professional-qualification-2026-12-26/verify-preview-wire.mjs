// Execute the actual private canvas parser from its source, without mounting UI.
import fs from "node:fs";
import path from "node:path";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { ORPV_VERSION, ORPV_HEADER_LEN, isKnownContextKind } from "../../apps/editor-ui/src/features/editor/player/preview-context.ts";

const root = path.resolve(import.meta.dirname, "../..");
const require = createRequire(path.join(root, "apps/editor-ui/package.json"));
const ts = require("typescript");
const source = fs.readFileSync(path.join(root, "apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx"), "utf8");
const ast = ts.createSourceFile("canvas.tsx", source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
const fn = ast.statements.find(n => ts.isFunctionDeclaration(n) && n.name?.text === "parseFrame");
assert.ok(fn, "canvas parser must exist");
const js = ts.transpileModule(fn.getText(ast), { compilerOptions: { target: ts.ScriptTarget.ES2022 } }).outputText;
const parse = new Function("FRAME_MAGIC", "ORPV_VERSION", "HEADER_LEN", "isKnownContextKind", js + "\nreturn parseFrame;")(
  0x5650524f, ORPV_VERSION, ORPV_HEADER_LEN, isKnownContextKind);
const dir = process.argv[2];
for (const [w,h,seed] of [[1,1,3],[7,3,19],[31,17,71]]) {
  const wire = fs.readFileSync(path.join(dir, `${w}x${h}-${seed}.orpv`));
  const frame = parse(wire);
  assert.ok(frame);
  assert.equal(frame.w, w); assert.equal(frame.h, h);
  assert.deepEqual(frame.identity, { kind:2, context_id:23, generation:7, revision:42,
    sequence:99, timestamp_us:-123456, frame_index:1234 });
  assert.equal(frame.pixels.length, w*h*4);
  for (let i=0; i<frame.pixels.length; i++) assert.equal(frame.pixels[i], (i*17+seed)%256);
  assert.equal(parse(wire.subarray(0, wire.length-1)), null);
  const bad = Buffer.from(wire); bad[0] = 0;
  assert.equal(parse(bad), null);
  console.log(`${w}x${h}: ${frame.pixels.length} payload bytes and identity preserved`);
}
