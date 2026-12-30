// Identify interactive-looking JSX elements with no direct event handler.
// Form submission, delegated events, native link behavior and spreads require review.
const fs=require('node:fs'),path=require('node:path');
const ts=require('node:module').createRequire(path.resolve('apps/editor-ui/package.json'))('typescript');
const root=path.resolve('apps/editor-ui/src/features/editor'), out=[];
function scan(dir){for(const e of fs.readdirSync(dir,{withFileTypes:true})){
 const file=path.join(dir,e.name); if(e.isDirectory()){scan(file);continue;} if(!e.name.endsWith('.tsx'))continue;
 const src=ts.createSourceFile(file,fs.readFileSync(file,'utf8'),ts.ScriptTarget.Latest,true,ts.ScriptKind.TSX);
 function visit(n){if((ts.isJsxOpeningElement(n)||ts.isJsxSelfClosingElement(n))&&ts.isIdentifier(n.tagName)){
  const tag=n.tagName.text;
  if(['button','input','select','textarea','a','Button','TransportButton'].includes(tag)){
   const attrs=n.attributes.properties, names=attrs.filter(ts.isJsxAttribute).map(a=>a.name.getText(src));
   if(!names.some(x=>/^on[A-Z]/.test(x))){
    const details={}; for(const a of attrs) if(ts.isJsxAttribute(a)&&['title','aria-label','disabled','type','href','role'].includes(a.name.getText(src))) details[a.name.getText(src)]=a.initializer?.getText(src)||'true';
    out.push({file:path.relative(process.cwd(),file).replaceAll('\\','/'),line:src.getLineAndCharacterOfPosition(n.getStart(src)).line+1,tag,details,spread:attrs.some(ts.isJsxSpreadAttribute)});
   }
  }
 }ts.forEachChild(n,visit);} visit(src);
}}scan(root);
fs.writeFileSync(path.join(__dirname,'control-no-direct-handler.jsonl'),out.map(x=>JSON.stringify(x)).join('\n')+'\n');
console.log(JSON.stringify({candidates:out.length,disabledLiteral:out.filter(x=>x.details.disabled==='true').length,spread:out.filter(x=>x.spread).length}));
