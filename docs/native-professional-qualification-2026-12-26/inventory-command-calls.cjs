// Inventory direct imported command-factory calls and literal dispatch candidates.
const fs = require('node:fs'), path = require('node:path');
const ts = require('node:module').createRequire(path.resolve('apps/editor-ui/package.json'))('typescript');
const dir = __dirname;
const index = JSON.parse(fs.readFileSync(path.join(dir, 'command-contract-index.json'), 'utf8')).records;
const factories = new Map();
for (const [wire, record] of Object.entries(index)) for (const f of record.factories) {
  const rows = factories.get(f.name) || [];
  rows.push({wire, factory:f.file, variant:record.rustVariant, registryLine:record.registryLine});
  factories.set(f.name, rows);
}
const reducerFile = 'rust/engine/crates/octavius-core/src/reducer/reduce.rs';
const reducer = fs.readFileSync(reducerFile,'utf8'), arms = new Map();
for (const m of reducer.matchAll(/^[ \t]*EditorCommand::(\w+)(?:\s*\{[^{}]*\}|\([^()\n]*\))?\s*=>/gm))
  if (!arms.has(m[1])) arms.set(m[1], reducer.slice(0,m.index).split('\n').length);
const rows = [], counts = new Map();
function scan(file) {
  const src = ts.createSourceFile(file, fs.readFileSync(file,'utf8'), ts.ScriptTarget.Latest, true);
  const imports = new Map(), namespaces = new Set();
  for (const s of src.statements) if (ts.isImportDeclaration(s) && s.importClause?.namedBindings) {
    const spec = s.moduleSpecifier.text, binding = s.importClause.namedBindings;
    if (!/(?:^|\/)(?:commands(?:\/[^/]*)?|engine)(?:$|\/)/.test(spec)) continue;
    if (ts.isNamedImports(binding)) for (const e of binding.elements) {
      const name = (e.propertyName || e.name).text;
      if (factories.has(name)) imports.set(e.name.text, name);
    }
    if (ts.isNamespaceImport(binding)) namespaces.add(binding.name.text);
  }
  const line = n => src.getLineAndCharacterOfPosition(n.getStart(src)).line + 1;
  function owner(n) {
    for (let p=n.parent; p && p!==src; p=p.parent) {
      if (ts.isFunctionDeclaration(p) && p.name) return p.name.text;
      if (ts.isVariableDeclaration(p) && ts.isIdentifier(p.name)) return p.name.text;
      if (ts.isMethodDeclaration(p)) return p.name.getText(src);
      if (ts.isJsxAttribute(p)) return p.name.getText(src);
    }
    return '<module>';
  }
  function visit(n) {
    if (ts.isCallExpression(n)) {
      const e=n.expression;
      const name=ts.isIdentifier(e) ? imports.get(e.text) :
        ts.isPropertyAccessExpression(e) && ts.isIdentifier(e.expression) && namespaces.has(e.expression.text)
          ? e.name.text : undefined;
      if (name && factories.has(name)) for (const f of factories.get(name)) {
        rows.push({file,line:line(n),owner:owner(n),call:name,...f,reducerLine:arms.get(f.variant) || null});
        counts.set(f.wire,(counts.get(f.wire)||0)+1);
      }
      for (const arg of n.arguments) if (ts.isObjectLiteralExpression(arg)) {
        const prop=arg.properties.find(p=>ts.isPropertyAssignment(p) && p.name.getText(src).replace(/["']/g,'')==='type' && ts.isStringLiteral(p.initializer));
        if (prop && index[prop.initializer.text] && /dispatch|command|send|invoke/i.test(e.getText(src))) {
          const wire=prop.initializer.text, r=index[wire];
          rows.push({file,line:line(n),owner:owner(n),call:e.getText(src),wire,variant:r.rustVariant,
            registryLine:r.registryLine,reducerLine:arms.get(r.rustVariant)||null,kind:'literal-argument'});
          counts.set(wire,(counts.get(wire)||0)+1);
        }
      }
    }
    ts.forEachChild(n,visit);
  }
  visit(src);
}
function walk(folder) {
  for (const e of fs.readdirSync(folder,{withFileTypes:true})) {
    const f=folder+'/'+e.name;
    if (e.isDirectory()) { if (!['node_modules','__tests__','tests'].includes(e.name)) walk(f); }
    else if (/\.tsx?$/.test(e.name) && !/\.(test|spec)\.tsx?$/.test(e.name) &&
             !f.includes('/engine/commands/')) scan(f);
  }
}
walk('apps/editor-ui/src');
fs.writeFileSync(path.join(dir,'command-call-sites.jsonl'),rows.map(r=>JSON.stringify(r)).join('\n')+'\n');
const coverage = Object.fromEntries(Object.entries(index).map(([wire,r]) => [wire, {
  registryKind:r.registryKind || null, registryLine:r.registryLine || null, variant:r.rustVariant || null,
  reducerLine:arms.get(r.rustVariant) || null, factories:r.factories,
  directCallSites:counts.get(wire) || 0
}]));
fs.writeFileSync(path.join(dir,'command-call-coverage.json'), JSON.stringify(coverage,null,2)+'\n');
console.log({callSites:rows.length,wireCommands:counts.size,withReducer:rows.filter(r=>r.reducerLine).length});
