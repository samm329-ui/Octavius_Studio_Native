// Syntax inventory for interaction qualification. Run from the repository root.
const fs = require("node:fs");
const path = require("node:path");
const ts = require("node:module").createRequire(path.resolve("apps/editor-ui/package.json"))("typescript");
const root = "apps/editor-ui/src/features/editor";
const result = [];
function scanDir(dir) {
  for (const ent of fs.readdirSync(dir, {withFileTypes:true})) {
    const file = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      if (!["node_modules", "__tests__", "tests"].includes(ent.name)) scanDir(file);
    } else if (/\.tsx$/.test(file)) scan(file);
  }
}
function scan(file) {
  const src = ts.createSourceFile(file, fs.readFileSync(file,"utf8"), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const rel = file.replaceAll("\\","/");
  function line(n) { return src.getLineAndCharacterOfPosition(n.getStart(src)).line + 1; }
  function owner(n) {
    for (let p=n.parent;p;p=p.parent) {
      if ((ts.isFunctionDeclaration(p) || ts.isMethodDeclaration(p)) && p.name) return p.name.getText(src);
      if (ts.isVariableDeclaration(p) && ts.isIdentifier(p.name)) return p.name.text;
    }
    return "<module>";
  }
  function visit(n) {
    if (ts.isJsxAttribute(n) && /^on(?:Click|Change|Pointer|Mouse|Key|Drag|Drop|DoubleClick|Input|Submit|Blur|ValueChange|CheckedChange)/.test(n.name.getText(src))) {
      const tag = n.parent.parent;
      const attrs = tag.attributes ? tag.attributes.properties : [];
      const labels = {};
      for (const a of attrs) if (ts.isJsxAttribute(a) && ["title","aria-label","disabled","value"].includes(a.name.getText(src))) {
        labels[a.name.getText(src)] = a.initializer?.getText(src).slice(0,160) ?? "true";
      }
      const expression = n.initializer?.getText(src) ?? "";
      result.push({file:rel,line:line(n),offset:n.getStart(src),owner:owner(n),tag:tag.tagName?.getText(src) ?? "",event:n.name.getText(src),labels,handler:expression.slice(0,500)});
    }
    ts.forEachChild(n, visit);
  }
  visit(src);
}
scanDir(root);
const out = path.join(__dirname,"control-source-index.json");
fs.writeFileSync(out, JSON.stringify({note:"JSX handler syntax inventory; includes hidden and conditional controls. Imported handlers and component internals require separate tracing.",count:result.length,controls:result},null,2)+"\n");
console.log("Indexed", result.length, "JSX event attributes");
