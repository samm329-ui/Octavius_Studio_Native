// Bounded source-level call candidates across local TypeScript modules.
// This is an inventory, not proof of execution or a complete UI qualification.
const fs = require("node:fs");
const path = require("node:path");
const ts = require("node:module").createRequire(path.resolve("apps/editor-ui/package.json"))("typescript");
const input = JSON.parse(fs.readFileSync(path.join(__dirname, "control-source-index.json"), "utf8"));
const cache = new Map();
const modules = new Map();
const MAX_DEPTH = 3, MAX_CALLS = 40, CACHE_FILES = 16;
function resolveModule(file, spec) {
  const key = file + "|" + spec;
  if (modules.has(key)) return modules.get(key);
  let base;
  if (spec.startsWith(".")) base = path.resolve(path.dirname(file), spec);
  else if (spec.startsWith("@/")) base = path.resolve("apps/editor-ui/src", spec.slice(2));
  else return null;
  const candidates = [base, base + ".ts", base + ".tsx", path.join(base, "index.ts"), path.join(base, "index.tsx")];
  const found = candidates.find(p => /\.tsx?$/.test(p) && fs.existsSync(p)) || null;
  modules.set(key, found);
  return found;
}
function scopeOf(n) {
  for (let p = n.parent; p; p = p.parent)
    if (ts.isBlock(p) || ts.isSourceFile(p)) return p;
  return null;
}
function load(file) {
  file = path.resolve(file);
  if (cache.has(file)) {
    const value = cache.get(file); cache.delete(file); cache.set(file, value); return value;
  }
  const src = ts.createSourceFile(file, fs.readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true,
    file.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const scopes = new Map(), imports = new Map(), attrs = new Map(), exports = new Map();
  function add(scope, name, node) {
    if (!scope) return;
    if (!scopes.has(scope)) scopes.set(scope, new Map());
    const names = scopes.get(scope);
    if (!names.has(name)) names.set(name, node);
  }
  function visit(n) {
    if (ts.isFunctionDeclaration(n) && n.name && n.body) {
      add(scopeOf(n), n.name.text, n);
      if (n.modifiers?.some(m => m.kind === ts.SyntaxKind.DefaultKeyword)) exports.set("default", n);
    }
    if (ts.isVariableDeclaration(n) && ts.isIdentifier(n.name) && n.initializer)
      add(scopeOf(n), n.name.text, n.initializer);
    if (ts.isImportDeclaration(n) && ts.isStringLiteral(n.moduleSpecifier)) {
      const clause = n.importClause, spec = n.moduleSpecifier.text;
      if (clause && !clause.isTypeOnly) {
        if (clause.name) imports.set(clause.name.text, { spec, name: "default" });
        if (clause.namedBindings && ts.isNamedImports(clause.namedBindings))
          for (const e of clause.namedBindings.elements)
            if (!e.isTypeOnly) imports.set(e.name.text, { spec, name: (e.propertyName || e.name).text });
      }
    }
    if (ts.isJsxAttribute(n)) attrs.set(n.getStart(src), n);
    ts.forEachChild(n, visit);
  }
  visit(src);
  const value = { file, src, scopes, imports, attrs, exports };
  cache.set(file, value);
  if (cache.size > CACHE_FILES) cache.delete(cache.keys().next().value);
  return value;
}
function resolve(info, at, name, seen = new Set()) {
  if (!/^[A-Za-z_$][\w$]*$/.test(name)) return null;
  for (let p = at; p; p = p.parent) {
    const n = info.scopes.get(p)?.get(name);
    if (n) return { info, node: n };
  }
  const imp = info.imports.get(name);
  if (!imp) return null;
  const file = resolveModule(info.file, imp.spec);
  if (!file || seen.has(file + "|" + imp.name)) return null;
  seen.add(file + "|" + imp.name);
  const target = load(file);
  const n = target.exports.get(imp.name) || target.scopes.get(target.src)?.get(imp.name);
  return n ? { info: target, node: n } : null;
}
function trace(control) {
  const info = load(control.file), attr = info.attrs.get(control.offset);
  const calls = [], visited = new Set();
  let truncated = false;
  function follow(target, depth, via) {
    if (!target) return;
    const key = target.info.file + ":" + target.node.pos;
    if (visited.has(key)) return;
    if (depth > MAX_DEPTH || calls.length >= MAX_CALLS) { truncated = true; return; }
    visited.add(key);
    walk(target.info, target.node, depth, via);
  }
  function walk(current, root, depth, via) {
    const next = [];
    function visit(n) {
      if (calls.length >= MAX_CALLS) { truncated = true; return; }
      if (n !== root && (ts.isFunctionDeclaration(n) || ts.isMethodDeclaration(n))) return;
      if (n !== root && ts.isVariableDeclaration(n) && n.initializer &&
          (ts.isArrowFunction(n.initializer) || ts.isFunctionExpression(n.initializer))) return;
      if (ts.isCallExpression(n)) {
        const callee = n.expression.getText(current.src);
        const line = current.src.getLineAndCharacterOfPosition(n.getStart(current.src)).line + 1;
        calls.push({ file: path.relative(process.cwd(), current.file).replaceAll("\\", "/"),
          line, callee: callee.slice(0, 120), via,
          args: n.arguments.slice(0, 3).map(a => a.getText(current.src).slice(0, 100)) });
        if (ts.isIdentifier(n.expression))
          next.push({ target: resolve(current, n, callee), callee });
      }
      ts.forEachChild(n, visit);
    }
    visit(root);
    // Preserve the immediate handler's calls before expanding helper calls.
    // Bridge-related names are useful leads, and remain candidates only.
    next.sort((a, b) => Number(/dispatch|invoke|commit|native/i.test(b.callee))
      - Number(/dispatch|invoke|commit|native/i.test(a.callee)));
    for (const { target, callee } of next)
      follow(target, depth + 1, [...via, callee]);
  }
  if (!attr?.initializer) return { ...control, calls, unresolved: true, truncated };
  const expression = ts.isJsxExpression(attr.initializer) ? attr.initializer.expression : null;
  if (expression && ts.isIdentifier(expression)) follow(resolve(info, expression, expression.text), 0, [expression.text]);
  else if (expression) walk(info, expression, 0, []);
  return { ...control, calls, unresolved: calls.length === 0, truncated };
}
module.exports = { trace, load };
if (require.main === module) {
const output = path.join(__dirname, "control-import-traces.jsonl");
const fd = fs.openSync(output, "w");
let unresolved = 0, truncated = 0, bridgeCandidates = 0;
try {
  for (const c of input.controls) {
    const result = trace(c);
    unresolved += Number(result.unresolved);
    truncated += Number(result.truncated);
    bridgeCandidates += Number(result.calls.some(x => /dispatch|invoke|commit|native.*client/i.test(x.callee)));
    fs.writeSync(fd, JSON.stringify(result) + "\n");
  }
} finally { fs.closeSync(fd); }
console.log(JSON.stringify({ controls: input.controls.length, unresolved, truncated, bridgeCandidates,
  maxDepth: MAX_DEPTH, maxCalls: MAX_CALLS }));
}
