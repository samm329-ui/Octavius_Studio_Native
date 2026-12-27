// Map direct component prop handlers to JSX call sites. This is a syntactic
// aid. Re-exports, spread props, wrappers and dynamic composition need review.
const fs=require('node:fs'), path=require('node:path');
const ts=require('node:module').createRequire(path.resolve('apps/editor-ui/package.json'))('typescript');
const root=path.resolve('apps/editor-ui/src');
const controls=JSON.parse(fs.readFileSync(path.join(__dirname,'control-source-index.json'),'utf8')).controls;
const byFile=new Map(), callers=new Map(), results=[];
const norm=p=>path.relative(process.cwd(),p).replaceAll('\\','/');
function resolve(file,spec) {
  let base=spec.startsWith('.')?path.resolve(path.dirname(file),spec):spec.startsWith('@/')?path.join(root,spec.slice(2)):null;
  if(!base) return null;
  return [base,base+'.tsx',base+'.ts',path.join(base,'index.tsx'),path.join(base,'index.ts')].find(p=>/\.tsx?$/.test(p)&&fs.existsSync(p))||null;
}
function files(dir) {
  let out=[]; for(const e of fs.readdirSync(dir,{withFileTypes:true})) {
    const p=path.join(dir,e.name); if(e.isDirectory()) out.push(...files(p)); else if(e.name.endsWith('.tsx')) out.push(p);
  } return out;
}
function parse(file) {return ts.createSourceFile(file,fs.readFileSync(file,'utf8'),ts.ScriptTarget.Latest,true,ts.ScriptKind.TSX);}
function componentName(fn) {
  if(fn.name&&ts.isIdentifier(fn.name)) return fn.name.text;
  if(ts.isVariableDeclaration(fn.parent)&&ts.isIdentifier(fn.parent.name)) return fn.parent.name.text;
  return null;
}
function props(fn) {
  const name=componentName(fn), param=fn.parameters[0];
  if(!name||!param||!ts.isObjectBindingPattern(param.name)) return null;
  const map=new Map();
  for(const e of param.name.elements) if(ts.isIdentifier(e.name)) map.set(e.name.text,(e.propertyName||e.name).getText());
  return {name,map};
}
for(const c of controls) {const f=path.resolve(c.file); if(!byFile.has(f)) byFile.set(f,[]); byFile.get(f).push(c);}
const all=files(root);
for(const file of all) {
  const src=parse(file), imports=new Map();
  for(const s of src.statements) if(ts.isImportDeclaration(s)&&ts.isStringLiteral(s.moduleSpecifier)&&s.importClause&&!s.importClause.isTypeOnly) {
    const target=resolve(file,s.moduleSpecifier.text); if(!target) continue;
    const clause=s.importClause;
    if(clause.name) imports.set(clause.name.text,[target,'default']);
    if(clause.namedBindings&&ts.isNamedImports(clause.namedBindings)) for(const e of clause.namedBindings.elements)
      if(!e.isTypeOnly) imports.set(e.name.text,[target,(e.propertyName||e.name).text]);
  }
  function visit(n) {
    if((ts.isJsxSelfClosingElement(n)||ts.isJsxOpeningElement(n))&&ts.isIdentifier(n.tagName)&&/^[A-Z]/.test(n.tagName.text)) {
      const tag=n.tagName.text, target=imports.get(tag)||[file,tag];
      const key=norm(target[0])+'#'+target[1];
      for(const a of n.attributes.properties) if(ts.isJsxAttribute(a)&&/^on[A-Z]/.test(a.name.getText(src))) {
        const prop=a.name.getText(src), k=key+'#'+prop;
        if(!callers.has(k)) callers.set(k,[]);
        callers.get(k).push({file:norm(file),line:src.getLineAndCharacterOfPosition(a.getStart(src)).line+1,expression:a.initializer?.getText(src).slice(0,300)||''});
      }
    } ts.forEachChild(n,visit);
  } visit(src);
}
for(const [file,cs] of byFile) {
  const src=parse(file), wanted=new Map(cs.map(c=>[c.offset,c]));
  function visit(n) {
    if(ts.isJsxAttribute(n)) {
      const c=wanted.get(n.getStart(src));
      const expr=n.initializer&&ts.isJsxExpression(n.initializer)?n.initializer.expression:null;
      if(c&&expr&&ts.isIdentifier(expr)) {
        for(let p=n.parent;p;p=p.parent) if(ts.isFunctionDeclaration(p)||ts.isArrowFunction(p)||ts.isFunctionExpression(p)) {
          const prop=props(p); if(!prop) continue;
          const property=prop.map.get(expr.text); if(!property) continue;
          const links=callers.get(norm(file)+'#'+prop.name+'#'+property)||[];
          results.push({file:c.file,line:c.line,offset:c.offset,event:c.event,handler:expr.text,component:prop.name,prop:property,callers:links});
          break;
        }
      }
    } ts.forEachChild(n,visit);
  } visit(src);
}
fs.writeFileSync(path.join(__dirname,'control-component-props.jsonl'),results.map(x=>JSON.stringify(x)).join('\n')+'\n');
console.log(JSON.stringify({files:all.length,propHandlers:results.length,withDirectCallers:results.filter(x=>x.callers.length).length}));
