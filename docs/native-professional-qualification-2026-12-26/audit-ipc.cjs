// Read-only source analysis. Run from the repository root with node.
const fs = require("node:fs");
const path = require("node:path");
const { createRequire } = require("node:module");
const ts = createRequire(path.resolve("apps/editor-ui/package.json"))("typescript");
const out = path.resolve(__dirname);
const surface = JSON.parse(fs.readFileSync("docs/master-system-reconstruction-2026-12-24/data/ipc-surface.json", "utf8"));
const names = new Set(Object.values(surface.groups).flat());
const refs = Object.fromEntries([...names].sort().map(name => [name, []]));
const dynamic = [];
function walkDir(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (!["node_modules", ".next", "out", "dist"].includes(entry.name)) walkDir(p);
    } else if (/\.[cm]?[jt]sx?$/.test(entry.name) && !entry.name.endsWith(".d.ts")) scan(p);
  }
}
function scan(file) {
  const source = ts.createSourceFile(file, fs.readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true);
  const rel = path.relative(process.cwd(), file).replaceAll("\\", "/");
  function line(node) { return source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1; }
  function owner(node) {
    for (let p = node.parent; p; p = p.parent) {
      if ((ts.isFunctionDeclaration(p) || ts.isMethodDeclaration(p)) && p.name) return p.name.getText(source);
      if (ts.isVariableDeclaration(p) && ts.isIdentifier(p.name)) return p.name.text;
    }
    return "<module>";
  }
  function visit(n) {
    if (ts.isStringLiteralLike(n) && names.has(n.text)) {
      let call = n.parent;
      while (call && !ts.isCallExpression(call) && !ts.isStatement(call) && !ts.isSourceFile(call)) call = call.parent;
      refs[n.text].push({ file: rel, line: line(n), owner: owner(n),
        context: call && ts.isCallExpression(call) ? call.expression.getText(source).slice(0, 100) : "declaration-or-data" });
    }
    if (ts.isCallExpression(n)) {
      const callee = n.expression.getText(source);
      if (/^(invokeNative|invokeSourceMonitor|invoke|.*\.invoke)$/.test(callee) &&
          n.arguments.length && !ts.isStringLiteralLike(n.arguments[0])) {
        dynamic.push({ file: rel, line: line(n), owner: owner(n), callee, argument: n.arguments[0].getText(source).slice(0, 120) });
      }
    }
    ts.forEachChild(n, visit);
  }
  visit(source);
}
walkDir("apps/editor-ui/src");
const summary = {
  baseline: "IPC names from master reconstruction surface; TypeScript syntax references only",
  registeredNames: names.size,
  namesWithLiteralReferences: Object.values(refs).filter(v => v.length).length,
  namesWithoutLiteralReferences: Object.values(refs).filter(v => !v.length).length,
  dynamicCalls: dynamic.length,
  references: refs,
  dynamic
};
fs.writeFileSync(path.join(out, "ipc-source-references.json"), JSON.stringify(summary, null, 2) + "\n");
console.log(JSON.stringify({ ...summary, references: undefined, dynamic: undefined }, null, 2));
