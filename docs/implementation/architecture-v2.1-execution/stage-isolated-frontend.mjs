import { cpSync, existsSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve(process.argv[2]);
const expected = resolve("D:/octavius-v21-ui-9d826cb1/apps/editor-ui");
if (root !== expected) throw new Error("Unexpected isolated frontend root");
const next = join(root, ".next");
const out = join(root, "out");
const html = join(next, "server", "app", "index.html");
if (!existsSync(html) || existsSync(out)) throw new Error("Missing build or output already exists");
mkdirSync(out, { recursive: true });
cpSync(join(next, "static"), join(out, "_next", "static"), { recursive: true });
cpSync(html, join(out, "index.html"));
if (existsSync(join(root, "public"))) cpSync(join(root, "public"), out, { recursive: true });
if (existsSync(join(next, "server", "app", "edit.html"))) {
  mkdirSync(join(out, "edit"), { recursive: true });
  cpSync(join(next, "server", "app", "edit.html"), join(out, "edit", "index.html"));
}
console.log("Staged production frontend:", out);
