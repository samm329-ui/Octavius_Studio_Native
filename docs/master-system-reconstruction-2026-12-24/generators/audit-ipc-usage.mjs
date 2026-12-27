import { fileURLToPath } from "node:url";
// Verification aid: cross-check the registered Tauri commands against
// TypeScript callers (all of apps/editor-ui/src and tests).
import { readFileSync, writeFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const ipc = JSON.parse(readFileSync(join(ROOT, "docs/master-system-reconstruction-2026-12-24/data/ipc-surface.json"), "utf8"));
const names = ipc.commands.map((c) => c.name);

function walk(dir, out) {
  for (const e of readdirSync(dir)) {
    if (e === "node_modules" || e === ".next" || e === "out" || e === "dist" || e === ".next.cold-build-audit") continue;
    const p = join(dir, e);
    const st = statSync(p);
    if (st.isDirectory()) walk(p, out);
    else if (/\.(ts|tsx|js|mjs|cjs)$/.test(e)) out.push(p);
  }
}
const srcFiles = [];
walk(join(ROOT, "apps/editor-ui/src"), srcFiles);
const testFiles = [];
walk(join(ROOT, "apps/editor-ui/tests"), testFiles);
const srcContents = new Map(srcFiles.map((f) => [f, readFileSync(f, "utf8")]));
const srcText = [...srcContents.values()].join("\n");
const testText = testFiles.map((f) => readFileSync(f, "utf8")).join("\n");
const nonClientFiles = (p) => !/bridge\/(native-|audio-param|stage5|preview-|dispatch)|tauri-export-adapter|export-client|native-export-adapter/.test(p);
const invokeFiles = [];
for (const f of srcFiles) {
  const t = srcContents.get(f);
  if (/invokeNative|invokeNative<|__TAURI_INTERNALS__|\binvoke\(/.test(t) && !/bridge\/native-|tauri-export-adapter|export-client|native-export-adapter|hooks\/use-native-runtime|download-progress-modal/.test(f)) invokeFiles.push(f);
}

const rows = [];
for (const name of names) {
  const re = new RegExp(name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "g");
  const srcCount = (srcText.match(re) || []).length;
  const testCount = (testText.match(re) || []).length;
  // files in src that mention the literal, excluding the centrally-generated/typed clients is not done: list all.
  const files = srcFiles.filter((f) => srcContents.get(f).includes(name)).map((f) => relative(ROOT, f).replaceAll("\\", "/"));
  rows.push({ name, group: ipc.commands.find((c) => c.name === name).group, srcCount, testCount, srcFiles: files });
}

// TS-invoked strings that are NOT registered.
const invoked = new Set();
for (const f of srcFiles) {
  const t = srcContents.get(f);
  for (const m of t.matchAll(/["'`](octavius_[a-z0-9_]+)["'`]/g)) invoked.add(m[1]);
}
const unregistered = [...invoked].filter((n) => !names.includes(n)).sort();

const byGroup = {};
for (const r of rows) {
  const g = (byGroup[r.group] = byGroup[r.group] ?? { total: 0, mentionedInSrc: 0, mentionedOnlyInTests: 0, noCaller: 0, names: [] });
  g.total++;
  if (r.srcCount > 0) g.mentionedInSrc++;
  else if (r.testCount > 0) g.mentionedOnlyInTests++;
  else g.noCaller++;
  if (r.srcCount === 0) g.names.push(r.name);
}

const noCaller = rows.filter((r) => r.srcCount === 0).map((r) => r.name);
writeFileSync(
  join(ROOT, "docs/master-system-reconstruction-2026-12-24/data/ipc-usage-audit.json"),
  JSON.stringify({ generatedAt: new Date().toISOString(), total: names.length, mentionedInSrc: rows.length - noCaller.length, notMentionedInSrc: noCaller.length, unregisteredTsStrings: unregistered, byGroup, noCaller, rows }, null, 1),
);
console.log("total", names.length, "mentioned in src", rows.length - noCaller.length, "not mentioned in src", noCaller.length);
console.log("unregistered TS strings:", unregistered.length, unregistered.slice(0, 20));
for (const [g, v] of Object.entries(byGroup)) console.log(g, JSON.stringify({ total: v.total, inSrc: v.mentionedInSrc, testOnly: v.mentionedOnlyInTests, none: v.noCaller }));
console.log("noCaller sample:", noCaller.slice(0, 80).join(", "));
