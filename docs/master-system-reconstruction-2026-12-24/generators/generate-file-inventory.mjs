#!/usr/bin/env node
/**
 * Regenerate data/file-inventory.json against the current tree.
 *
 * Rule (recovered from the 2026-12-23 inventory, which had no generator
 * checked in): walk apps/, rust/, connector/, scripts/, specs/, tools/,
 * verify/; skip node_modules, target, .next, .next.cold-build-audit, .git,
 * dist, out; keep text/code extensions listed below. Area key = first two
 * path segments. This reproduces the old inventory shape exactly
 * (e.g. old total 3,613 files; the same rule yields the current-tree total).
 */
import { readFileSync, writeFileSync, readdirSync, statSync } from "node:fs";
import { join, dirname, relative } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const ROOT = join(here, "..", "..", "..");
const EXCLUDE = new Set(["node_modules", "target", ".next", ".next.cold-build-audit", ".git", "dist", "out"]);
const EXTS = new Set([".rs", ".ts", ".tsx", ".json", ".mjs", ".toml", ".py", ".h", ".cjs", ".css", ".js", ".cpp", ".hpp"]);
const ROOTS = ["apps", "rust", "connector", "scripts", "specs", "tools", "verify"];

const files = [];
function walk(dir) {
  for (const entry of readdirSync(dir)) {
    if (EXCLUDE.has(entry)) continue;
    const p = join(dir, entry);
    const st = statSync(p);
    if (st.isDirectory()) walk(p);
    else if (EXTS.has(entry.slice(entry.lastIndexOf(".")).toLowerCase())) {
      const text = readFileSync(p, "utf8");
      const lines = text.length === 0 ? 0 : (text.match(/\n/g) || []).length + (text.endsWith("\n") ? 0 : 1);
      files.push({
        path: relative(ROOT, p),
        bytes: st.size,
        lines,
      });
    }
  }
}
for (const r of ROOTS) walk(join(ROOT, r));
files.sort((a, b) => a.path.localeCompare(b.path));

const byArea = {};
let totalLines = 0;
for (const f of files) {
  const norm = f.path.replaceAll("\\", "/");
  const area = norm.split("/").slice(0, 2).join("/");
  byArea[area] ??= { files: 0, lines: 0 };
  byArea[area].files++;
  byArea[area].lines += f.lines;
  totalLines += f.lines;
}

const inventory = {
  generatedAt: new Date().toISOString(),
  totalFiles: files.length,
  totalLines,
  byArea,
  files,
};
writeFileSync(join(here, "..", "data", "file-inventory.json"), JSON.stringify(inventory, null, 1));
console.log(`file inventory: ${files.length} files, ${totalLines} lines, ${Object.keys(byArea).length} areas`);
