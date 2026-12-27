// Conservative JSX import graph. Reachability is a source lead, not visibility.
const fs = require('node:fs'), path = require('node:path');
const ts = require('node:module').createRequire(path.resolve('apps/editor-ui/package.json'))('typescript');
const root = path.resolve('apps/editor-ui/src');
const relative = p => path.relative(process.cwd(),p).replaceAll('\\','/');
const supplemental = process.argv[2] === '--additional';
const controls = supplemental
  ? fs.readFileSync(path.join(__dirname,'control-additional-handlers.jsonl'),'utf8').trim().split(/\r?\n/).map(JSON.parse)
  : JSON.parse(fs.readFileSync(path.join(__dirname,'control-source-index.json'),'utf8')).controls;
const moduleCache = new Map();
function resolve(from,spec) {
  const key=from+'|'+spec;
  if(moduleCache.has(key)) return moduleCache.get(key);
  let base=spec.startsWith('.') ? path.resolve(path.dirname(from),spec) :
    spec.startsWith('@/') ? path.resolve(root,spec.slice(2)) : null;
  let result=null;
  if(base && (base===root || base.startsWith(root+path.sep))) {
    for(const p of [base,base+'.tsx',base+'.ts',path.join(base,'index.tsx'),path.join(base,'index.ts')]) {
      if(/\.tsx?$/.test(p) && fs.existsSync(p) && fs.statSync(p).isFile()) {result=p;break;}
    }
  }
  moduleCache.set(key,result); return result;
}
function edges(file) {
  const src=ts.createSourceFile(file,fs.readFileSync(file,'utf8'),ts.ScriptTarget.Latest,true,
    file.endsWith('.tsx')?ts.ScriptKind.TSX:ts.ScriptKind.TS);
  const imports=new Map(), tags=new Set(), out=[];
  for(const n of src.statements) {
    if(ts.isImportDeclaration(n) && ts.isStringLiteral(n.moduleSpecifier) && !n.importClause?.isTypeOnly) {
      const clause=n.importClause, spec=n.moduleSpecifier.text;
      if(clause?.name) imports.set(clause.name.text,spec);
      const bindings=clause?.namedBindings;
      if(bindings && ts.isNamedImports(bindings))
        for(const e of bindings.elements) if(!e.isTypeOnly) imports.set(e.name.text,spec);
      if(bindings && ts.isNamespaceImport(bindings)) imports.set(bindings.name.text,spec);
    }
    if(ts.isExportDeclaration(n) && n.moduleSpecifier && ts.isStringLiteral(n.moduleSpecifier) && !n.isTypeOnly) {
      const target=resolve(file,n.moduleSpecifier.text);
      if(target) out.push({target,kind:'re-export',tag:'*',line:src.getLineAndCharacterOfPosition(n.pos).line+1});
    }
  }
  function visit(n) {
    if(ts.isJsxOpeningElement(n) || ts.isJsxSelfClosingElement(n)) {
      const tag=n.tagName.getText(src), name=tag.split('.')[0], spec=imports.get(name);
      if(spec) {
        const target=resolve(file,spec), key=tag+'|'+target;
        if(target && !tags.has(key)) {
          tags.add(key); out.push({target,kind:'jsx-import',tag,line:src.getLineAndCharacterOfPosition(n.getStart(src)).line+1});
        }
      }
    }
    ts.forEachChild(n,visit);
  }
  visit(src); return out;
}
const entry=path.join(root,'features/editor/editor.tsx');
const entries=[entry,...['app/page.tsx','app/edit/page.tsx','app/edit/[...id]/page.tsx','app/export/page.tsx']
  .map(p=>path.join(root,p)).filter(p=>fs.existsSync(p))];
const parents=new Map(entries.map(p=>[p,null])), queue=[...entries], graph=[];
for(let i=0;i<queue.length;i++) {
  const file=queue[i];
  for(const edge of edges(file)) {
    graph.push({from:relative(file),to:relative(edge.target),kind:edge.kind,tag:edge.tag,line:edge.line});
    if(!parents.has(edge.target)) {parents.set(edge.target,{file,edge});queue.push(edge.target);}
  }
}
const byFile=new Map([...parents.keys()].map(p=>[relative(p),p]));
// Also follow value imports and literal dynamic imports. These may be
// registries, callbacks or lazy components, and do not prove mounting.
function moduleEdges(file) {
  const src=ts.createSourceFile(file,fs.readFileSync(file,'utf8'),ts.ScriptTarget.Latest,true,
    file.endsWith('.tsx')?ts.ScriptKind.TSX:ts.ScriptKind.TS);
  const out=[];
  function add(spec,kind,node) {
    const target=resolve(file,spec);
    if(target) out.push({target,kind,tag:spec,line:src.getLineAndCharacterOfPosition(node.getStart(src)).line+1});
  }
  function visit(n) {
    if(ts.isImportDeclaration(n) && !n.importClause?.isTypeOnly && ts.isStringLiteral(n.moduleSpecifier))
      add(n.moduleSpecifier.text,'value-import',n);
    if(ts.isExportDeclaration(n) && !n.isTypeOnly && n.moduleSpecifier && ts.isStringLiteral(n.moduleSpecifier))
      add(n.moduleSpecifier.text,'re-export',n);
    if(ts.isCallExpression(n) && n.expression.kind===ts.SyntaxKind.ImportKeyword &&
       n.arguments.length===1 && ts.isStringLiteral(n.arguments[0])) add(n.arguments[0].text,'dynamic-import',n);
    ts.forEachChild(n,visit);
  }
  visit(src); return out;
}
const moduleParents=new Map(entries.map(p=>[p,null])), moduleQueue=[...entries];
for(let i=0;i<moduleQueue.length;i++) {
  const file=moduleQueue[i];
  for(const edge of moduleEdges(file)) if(!moduleParents.has(edge.target)) {
    moduleParents.set(edge.target,{file,edge}); moduleQueue.push(edge.target);
  }
}
const moduleByFile=new Map([...moduleParents.keys()].map(p=>[relative(p),p]));
const results=controls.map(c=>{
  const file=byFile.get(c.file);
  if(!file) {
    let cur=moduleByFile.get(c.file), route=[];
    while(cur && moduleParents.get(cur)) {
      const {file:prev,edge}=moduleParents.get(cur);
      route.push({file:relative(prev),line:edge.line,tag:edge.tag,kind:edge.kind}); cur=prev;
    }
    return {...c,jsxReachable:false,moduleReachable:moduleByFile.has(c.file),route:route.reverse()};
  }
  const route=[]; let cur=file;
  while(parents.get(cur)) {
    const {file:prev,edge}=parents.get(cur);
    route.push({file:relative(prev),line:edge.line,tag:edge.tag,kind:edge.kind});
    cur=prev;
  }
  return {...c,jsxReachable:true,moduleReachable:true,route:route.reverse()};
});
if (!supplemental) fs.writeFileSync(path.join(__dirname,'panel-jsx-graph.jsonl'),graph.map(x=>JSON.stringify(x)).join('\n')+'\n');
fs.writeFileSync(path.join(__dirname,supplemental ? 'control-additional-reachability.jsonl' : 'control-jsx-reachability.jsonl'),results.map(x=>JSON.stringify(x)).join('\n')+'\n');
console.log(JSON.stringify({entries:entries.map(relative),files:parents.size,edges:graph.length,
  moduleFiles:moduleParents.size,controls:results.length,sourceReachable:results.filter(x=>x.jsxReachable).length,
  moduleReachable:results.filter(x=>x.moduleReachable).length}));
