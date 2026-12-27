// Find JSX on* callbacks outside the original editor event inventory.
const fs = require('node:fs'), path = require('node:path');
const ts = require('node:module').createRequire(path.resolve('apps/editor-ui/package.json'))('typescript');
const dir = __dirname;
const existing = JSON.parse(fs.readFileSync(path.join(dir, 'control-source-index.json'), 'utf8')).controls;
const key = (file, offset) => file + '|' + offset;
const seen = new Set(existing.map(c => key(c.file, c.offset)));
const rows = [], counts = {};
function scan(file) {
  const src = ts.createSourceFile(file, fs.readFileSync(file, 'utf8'), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const relative = path.relative(process.cwd(), file).replaceAll('\\', '/');
  function visit(n) {
    if (ts.isJsxAttribute(n) && /^on[A-Z]/.test(n.name.getText(src))) {
      const offset = n.getStart(src);
      if (!seen.has(key(relative, offset))) {
        const tag = n.parent.parent;
        let owner = '<module>';
        for (let p = n.parent; p; p = p.parent) {
          if ((ts.isFunctionDeclaration(p) || ts.isMethodDeclaration(p)) && p.name) { owner = p.name.getText(src); break; }
          if (ts.isVariableDeclaration(p) && ts.isIdentifier(p.name)) { owner = p.name.text; break; }
        }
        const labels = {};
        for (const a of tag.attributes?.properties || []) {
          if (ts.isJsxAttribute(a) && ['title','aria-label','disabled','value'].includes(a.name.getText(src)))
            labels[a.name.getText(src)] = a.initializer?.getText(src).slice(0, 160) ?? 'true';
        }
        const event = n.name.getText(src);
        rows.push({file: relative, line: src.getLineAndCharacterOfPosition(offset).line + 1,
          offset, owner, tag: tag.tagName?.getText(src) ?? '', event, labels,
          handler: n.initializer?.getText(src).slice(0, 500) ?? ''});
        counts[event] = (counts[event] || 0) + 1;
      }
    }
    ts.forEachChild(n, visit);
  }
  visit(src);
}
function walk(folder) {
  for (const e of fs.readdirSync(folder, {withFileTypes: true})) {
    const file = path.join(folder, e.name);
    if (e.isDirectory()) {
      if (!['node_modules','__tests__','tests','__stories__'].includes(e.name)) walk(file);
    } else if (e.name.endsWith('.tsx') && !/\.(test|spec|stories)\.tsx$/.test(e.name)) scan(file);
  }
}
walk('apps/editor-ui/src');
fs.writeFileSync(path.join(dir, 'control-additional-handlers.jsonl'), rows.map(r => JSON.stringify(r)).join('\n') + '\n');
fs.writeFileSync(path.join(dir, 'control-additional-counts.json'), JSON.stringify({count: rows.length, counts}, null, 2) + '\n');
console.log(JSON.stringify({count: rows.length, counts}));
