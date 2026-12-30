// Run from apps/editor-ui with the native capability probe executable as argument.
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import { legalCodecs } from "../../apps/editor-ui/src/features/editor/render/export/export-config";

const output = execFileSync(process.argv[2], { encoding: "utf8", timeout: 30000 });
const videoEncoders: Record<string, string> = {};
const nativeMov: string[] = [];
for (const line of output.split(/\r?\n/)) {
  const [kind, key, value] = line.split("\t");
  if (kind === "encoder") videoEncoders[key] = value;
  if (kind === "mov") nativeMov.push(key);
}
const offered = legalCodecs("mov", { videoEncoders });
console.log(JSON.stringify({ rawEncoder: videoEncoders.prores_raw,
  nativeOffersRaw: nativeMov.includes("prores_raw"), uiOffersRaw: offered.includes("prores_raw") }));
assert.equal(videoEncoders.prores_raw, "prores_ks");
assert.ok(nativeMov.includes("prores_raw"));
assert.ok(offered.includes("prores_raw"));
