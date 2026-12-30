// Resolve local TypeScript declarations for JSX handlers. Dynamic dispatch remains unknown.
const fs = require('node:fs');
const path = require('node:path');
const ts = require('node:module').createRequire(path.resolve('apps/editor-ui/package.json'))('typescript');
const dir = __dirname;
const supplemental = process.argv[2] === '--additional';
const controls = supplemental
  ? fs.readFileSync(path.join(dir, 'control-additional-handlers.jsonl'), 'utf8').trim().split(/\r?\n/).map(JSON.parse)
  : JSON.parse(fs.readFileSync(path.join(dir, 'control-source-index.json'), 'utf8')).controls;
const commands = JSON.parse(fs.readFileSync(path.join(dir, 'command-contract-index.json'), 'utf8')).records;
const ipc = JSON.parse(fs.readFileSync(path.join(dir, 'ipc-source-references.json'), 'utf8')).references;
const nativeCommands = new Map();
const reducerFile='rust/engine/crates/octavius-core/src/reducer/reduce.rs';
const reducerText=fs.readFileSync(reducerFile,'utf8');
const reducerArms=new Map();
for (const m of reducerText.matchAll(/^[ \t]*EditorCommand::(\w+)(?:\s*\{[^{}]*\}|\([^()\n]*\))?\s*=>/gm)) {
  if (!reducerArms.has(m[1])) reducerArms.set(m[1],{file:reducerFile,line:reducerText.slice(0,m.index).split('\n').length});
}
function scanRust(folder) {
  for (const entry of fs.readdirSync(folder,{withFileTypes:true})) {
    const file=path.join(folder,entry.name);
    if (entry.isDirectory()) scanRust(file);
    else if (entry.name.endsWith('.rs')) {
      const source=fs.readFileSync(file,'utf8');
      for (const m of source.matchAll(/\bfn\s+(octavius_\w+)\s*\(/g)) {
        const line=source.slice(0,m.index).split('\n').length;
        nativeCommands.set(m[1],{file:file.replaceAll('\\','/'),line});
      }
    }
  }
}
scanRust('apps/desktop/src-tauri/src');
const factories = new Map();
const norm = p => path.resolve(p).replaceAll('\\', '/').toLowerCase();
for (const [wire, cmd] of Object.entries(commands)) for (const f of cmd.factories) {
  const key = norm(f.file) + '|' + f.name;
  factories.set(key, [...(factories.get(key) || []), wire]);
}
const cache = new Map();
function load(file) {
  file = path.resolve(file);
  const key = norm(file);
  if (cache.has(key)) { const v = cache.get(key); cache.delete(key); cache.set(key,v); return v; }
  const program = ts.createProgram([file], { noResolve: true, noLib: true, types: [],
    jsx: ts.JsxEmit.Preserve, target: ts.ScriptTarget.ES2022, skipLibCheck: true });
  const src = program.getSourceFile(file);
  if (!src) return null;
  const attrs = new Map();
  // CompilerHost strips UTF-8 BOMs, while the inventory uses raw file text offsets.
  const bom = fs.readFileSync(file,'utf8').charCodeAt(0) === 0xfeff ? 1 : 0;
  function visit(n) { if (ts.isJsxAttribute(n)) attrs.set(n.getStart(src)+bom, n); ts.forEachChild(n, visit); }
  visit(src);
  const info = {file, src, checker: program.getTypeChecker(), attrs};
  cache.set(key, info);
  if (cache.size > 48) cache.delete(cache.keys().next().value);
  return info;
}
function moduleFile(file, spec) {
  let base;
  if (spec.startsWith('.')) base = path.resolve(path.dirname(file),spec);
  else if (spec.startsWith('@/')) base = path.resolve('apps/editor-ui/src',spec.slice(2));
  else return null;
  return [base,base+'.ts',base+'.tsx',path.join(base,'index.ts'),path.join(base,'index.tsx')]
    .find(p => /\.tsx?$/.test(p) && fs.existsSync(p)) || null;
}
function exported(file, name, seen) {
  const key = norm(file)+'|export|'+name;
  if (seen.has(key)) return null;
  seen.add(key);
  const info = load(file);
  if (!info) return null;
  const symbol = info.checker.getSymbolAtLocation(info.src);
  const exp = symbol && info.checker.getExportsOfModule(symbol).find(s => s.name === name);
  return exp ? declaration(info, exp.declarations?.[0], seen) : null;
}
function declaration(info, d, seen) {
  if (!d) return null;
  if (ts.isImportSpecifier(d) || ts.isImportClause(d) || ts.isExportSpecifier(d)) {
    let parent = d;
    while (parent && !ts.isImportDeclaration(parent) && !ts.isExportDeclaration(parent)) parent = parent.parent;
    const spec = parent?.moduleSpecifier?.text;
    if (spec) {
      const target = moduleFile(info.file,spec);
      const name = ts.isImportClause(d) ? 'default' : (d.propertyName || d.name).text;
      return target ? exported(target,name,seen) : null;
    }
    if (ts.isExportSpecifier(d)) {
      const s = info.checker.getExportSpecifierLocalTargetSymbol(d);
      return declaration(info,s?.declarations?.[0],seen);
    }
    return null;
  }
  if (ts.isShorthandPropertyAssignment(d)) {
    const s=info.checker.getShorthandAssignmentValueSymbol(d);
    return declaration(info,s?.declarations?.[0],seen);
  }
  if (ts.isVariableDeclaration(d) || ts.isFunctionDeclaration(d) || ts.isMethodDeclaration(d)
      || ts.isPropertyAssignment(d) || ts.isPropertyDeclaration(d) || ts.isBindingElement(d)) return {info,node:d};
  return null;
}
function storeMember(info, expression, name) {
  const store=resolve(info,expression);
  const init=store?.node.initializer;
  if (!init || !ts.isCallExpression(init) || !/^(create|createStore)(<.*>)?$/.test(init.expression.getText(store.info.src))) return null;
  const fn=init.arguments[0];
  if (!fn || !(ts.isArrowFunction(fn) || ts.isFunctionExpression(fn))) return null;
  let body=fn.body;
  if (ts.isBlock(body)) body=body.statements.find(s => ts.isReturnStatement(s) && s.expression)?.expression;
  while (body && ts.isParenthesizedExpression(body)) body=body.expression;
  if (!body || !ts.isObjectLiteralExpression(body)) return null;
  const prop=body.properties.find(p => p.name && p.name.getText(store.info.src).replace(/^['\"]|['\"]$/g,'')===name);
  return prop ? declaration(store.info,prop,new Set()) : null;
}
function resolve(info, expr) {
  if (ts.isParenthesizedExpression(expr) || ts.isAsExpression(expr) || ts.isNonNullExpression(expr)) return resolve(info,expr.expression);
  if (ts.isPropertyAccessExpression(expr) && ts.isCallExpression(expr.expression)) {
    const call=expr.expression;
    if (ts.isPropertyAccessExpression(call.expression) && call.expression.name.text==='getState') {
      const member=storeMember(info,call.expression.expression,expr.name.text);
      if (member) return member;
    }
  }
  const at = ts.isPropertyAccessExpression(expr) ? expr.name : expr;
  const s = info.checker.getSymbolAtLocation(at);
  const direct = declaration(info,s?.declarations?.[0],new Set());
  if (direct || !ts.isPropertyAccessExpression(expr)) return direct;
  // Resolve properties on locally declared object literals, including imported objects.
  const owner = resolve(info,expr.expression);
  let init = owner?.node.initializer;
  while (init && (ts.isParenthesizedExpression(init) || ts.isAsExpression(init) || ts.isSatisfiesExpression(init))) init=init.expression;
  if (init && ts.isCallExpression(init)) {
    // Follow a local factory only when its body directly returns an object literal.
    const factory=resolve(owner.info,init.expression);
    const body=factory?.node.body;
    const ret=body && ts.isBlock(body) && body.statements.find(s => ts.isReturnStatement(s) && s.expression && ts.isObjectLiteralExpression(s.expression));
    if (ret) {
      const prop=ret.expression.properties.find(p => p.name && p.name.getText(factory.info.src).replace(/^['\"]|['\"]$/g,'') === expr.name.text);
      return prop ? declaration(factory.info,prop,new Set()) : null;
    }
  }
  if (!init || !ts.isObjectLiteralExpression(init)) return null;
  const prop = init.properties.find(p => p.name && p.name.getText(owner.info.src).replace(/^['\"]|['\"]$/g,'') === expr.name.text);
  return prop ? declaration(owner.info,prop,new Set()) : null;
}
function location(info,node) {
  return {file:path.relative(process.cwd(),info.file).replaceAll('\\','/'),
    line:info.src.getLineAndCharacterOfPosition(node.getStart(info.src)).line+1};
}
function trace(control) {
  const info = load(control.file), attr = control.keyboard ? null : info?.attrs.get(control.offset);
  const calls = [], guards = [], wires = new Set(), nativeWires = new Set(), visited = new Set();
  let truncated = false, unresolved = 0;
  if (attr && (attr.name.getText(info.src)!==control.event || location(info,attr).line!==control.line))
    return {file:control.file,line:control.line,offset:control.offset,status:'stale-inventory',calls,wires:[]};
  function follow(target,depth,via) {
    if (!target) return;
    const {info:src,node} = target;
    const key = norm(src.file)+'|'+node.pos;
    if (visited.has(key)) return;
    if (depth > 7 || calls.length >= 80) { truncated = true; return; }
    visited.add(key);
    const name = node.name?.getText(src.src);
    for (const wire of factories.get(norm(src.file)+'|'+name) || []) wires.add(wire);
    if (ts.isVariableDeclaration(node) && node.initializer && ts.isCallExpression(node.initializer)) {
      const call=node.initializer, selector=call.arguments[0];
      if (selector && ts.isArrowFunction(selector) && ts.isPropertyAccessExpression(selector.body)) {
        const member=storeMember(src,call.expression,selector.body.name.text);
        if (member) { follow(member,depth+1,[...via,'store-selector:'+name]); return; }
      }
    }
    if (ts.isBindingElement(node)) {
      const variable=node.parent?.parent, init=variable?.initializer;
      if (init && ts.isCallExpression(init)) {
        const member=storeMember(src,init.expression,(node.propertyName || node.name).getText(src.src));
        if (member) { follow(member,depth+1,[...via,'store-binding:'+name]); return; }
      }
    }
    let root = node.initializer || node.body;
    if (root && ts.isCallExpression(root) && /^(useCallback|useMemo)$/.test(root.expression.getText(src.src)))
      root = root.arguments[0];
    if (root) walk(src,root,depth,via);
    else if (ts.isBindingElement(node)) unresolved++;
  }
  function walk(src,root,depth,via) {
    const next = [];
    function visit(n) {
      if (calls.length >= 80) { truncated = true; return; }
      if (n !== root && (ts.isFunctionDeclaration(n) || ts.isMethodDeclaration(n))) return;
      if (n !== root && (ts.isArrowFunction(n) || ts.isFunctionExpression(n))) return;
      if ((ts.isIfStatement(n) || ts.isSwitchStatement(n)) && guards.length<50) {
        const condition=n.expression.getText(src.src);
        if (/\b(key|code|ctrlKey|metaKey|shiftKey|altKey|target|focus|text|suspend|shortcut|combo|editing|modal)\b/i.test(condition))
          guards.push({...location(src,n),condition:condition.slice(0,240),via});
      }
      if (ts.isCallExpression(n)) {
        const target = resolve(src,n.expression);
        const callee = n.expression.getText(src.src).slice(0,120);
        const item = {...location(src,n),callee,via};
        const first=n.arguments[0];
        if (/^(invoke|invokeNative|invokeSourceMonitor|.*\.invoke)$/.test(callee) && first && ts.isStringLiteralLike(first) && Object.hasOwn(ipc,first.text)) {
          nativeWires.add(first.text); item.nativeCommand=first.text;
        }
        if (target) {
          item.declaration = location(target.info,target.node);
          item.name = target.node.name?.getText(target.info.src);
          next.push({target,callee});
        } else { unresolved++; }
        calls.push(item);
        // Callback execution is conditional on the callee. Preserve that uncertainty.
        for (const arg of n.arguments) if (ts.isArrowFunction(arg) || ts.isFunctionExpression(arg)) {
          if (depth < 7 && calls.length < 80) walk(src,arg,depth+1,[...via,'callback:'+callee]);
          else truncated = true;
        }
      }
      ts.forEachChild(n,visit);
    }
    visit(root);
    for (const {target,callee} of next) follow(target,depth+1,[...via,callee]);
  }
  let expr = attr?.initializer && ts.isJsxExpression(attr.initializer) ? attr.initializer.expression : null;
  if (control.keyboard) {
    function find(n) {
      if (expr) return;
      if (ts.isCallExpression(n) && location(info,n).line===control.line && n.expression.getText(info.src)===control.callee) {
        if (control.callee.endsWith('addEventListener') || control.callee==='useShortcut') expr=n.arguments[1];
        else if (n.arguments[0] && ts.isObjectLiteralExpression(n.arguments[0])) {
          const handler=n.arguments[0].properties.find(p => p.name?.getText(info.src)==='handler');
          if (handler && ts.isPropertyAssignment(handler)) expr=handler.initializer;
        }
      }
      ts.forEachChild(n,find);
    }
    find(info.src);
  }
  if (!expr) return {...control,status:'missing-handler',calls,wires:[]};
  if (ts.isArrowFunction(expr) || ts.isFunctionExpression(expr)) walk(info,expr,0,[]);
  else {
    const target = resolve(info,expr);
    if (target) follow(target,0,[expr.getText(info.src)]);
    else { unresolved++; walk(info,expr,0,[]); }
  }
  return {file:control.file,line:control.line,offset:control.offset,event:control.event,owner:control.owner,
    calls,guards,wires:[...wires],native_commands:[...nativeWires].map(wire => ({wire,source:nativeCommands.get(wire) || null})),
    wire_routes:[...wires].map(wire => ({wire,
      rustVariant:commands[wire].rustVariant, rustCommandLine:commands[wire].rustCommandLine,
      registryTarget:commands[wire].registryTarget, reducerArm:reducerArms.get(commands[wire].rustVariant) || null})),unresolved,truncated};
}
const filter = supplemental ? undefined : process.argv[2];
const output = path.join(dir, supplemental ? 'control-additional-symbol-traces.jsonl' : filter ? 'control-symbol-sample.jsonl' : 'control-symbol-traces.jsonl');
const fd = fs.openSync(output,'w');
let count=0, withWires=0, unresolved=0, truncated=0;
try {
  for (const c of controls) {
    if (filter && !c.file.includes(filter)) continue;
    const row=trace(c); count++; withWires+=Number(row.wires.length>0);
    unresolved+=Number(row.unresolved>0); truncated+=Number(Boolean(row.truncated));
    fs.writeSync(fd,JSON.stringify(row)+'\n');
    if (count%50===0 && global.gc) global.gc();
  }
} finally { fs.closeSync(fd); }
console.log({count,withWires,unresolved,truncated,output});

if (!filter && !supplemental) {
  // Connect a child control's callback prop to each directly identified JSX caller.
  const readRows = name => fs.readFileSync(path.join(dir,name),'utf8').trim().split(/\r?\n/).map(JSON.parse);
  const key = c => norm(c.file)+'|'+c.offset;
  const byControl=new Map(controls.map(c => [key(c),c]));
  const callers=new Map();
  for (const row of readRows('control-prop-caller-traces.jsonl')) {
    const k=key(row.control), list=callers.get(k) || [];
    list.push(row.caller); callers.set(k,list);
  }
  const fd=fs.openSync(path.join(dir,'control-symbol-prop-traces.jsonl'),'w');
  let count=0, withWires=0, missing=0;
  try {
    for (const [origin, direct] of callers) {
      const seen=new Set([origin]), queue=direct.map(c => ({c,chain:[]}));
      const paths=[];
      while (queue.length) {
        const {c,chain}=queue.shift(), k=key(c);
        if (seen.has(k)) continue;
        seen.add(k);
        let control=byControl.get(k);
        if (!control) {
          // Component callback props such as onStop are outside the DOM-event inventory.
          const info=load(c.file), attr=info?.attrs.get(c.offset);
          if (!attr) { missing++; continue; }
          control={file:c.file,offset:c.offset,line:location(info,attr).line,
            event:attr.name.getText(info.src),owner:attr.parent?.tagName?.getText(info.src) || '<component>'};
        }
        const result=trace(control);
        paths.push({caller:{file:c.file,line:c.line,offset:c.offset},chain,...result});
        if (result.wires.length || result.native_commands?.length) withWires++;
        if (chain.length<3) for (const next of callers.get(k) || []) queue.push({c:next,chain:[...chain,k]});
      }
      fs.writeSync(fd,JSON.stringify({origin,paths})+'\n'); count++;
    }
  } finally { fs.closeSync(fd); }
  console.log({propOrigins:count,pathsWithCommand:withWires,missing});
  const keyboard=JSON.parse(fs.readFileSync(path.join(dir,'keyboard-registration-index.json'),'utf8')).entries;
  // The editor's useShortcut hook registers through a shared listener.
  function scanHooks(folder) {
    for (const item of fs.readdirSync(folder,{withFileTypes:true})) {
      const file=path.join(folder,item.name);
      if (item.isDirectory()) {
        if (!['node_modules','tests','__tests__'].includes(item.name)) scanHooks(file);
      } else if (/\.tsx?$/.test(item.name)) {
        const src=ts.createSourceFile(file,fs.readFileSync(file,'utf8'),ts.ScriptTarget.Latest,true);
        function visit(n) {
          if (ts.isCallExpression(n) && n.expression.getText(src)==='useShortcut') {
            keyboard.push({file:file.replaceAll('\\','/'),line:src.getLineAndCharacterOfPosition(n.getStart(src)).line+1,
              callee:'useShortcut',event:'shortcut',arguments:n.arguments.map(a=>a.getText(src).slice(0,300))});
          }
          ts.forEachChild(n,visit);
        }
        visit(src);
      }
    }
  }
  scanHooks('apps/editor-ui/src/features/editor');
  const keyboardFd=fs.openSync(path.join(dir,'control-symbol-keyboard-traces.jsonl'),'w');
  let keyboardResolved=0;
  try {
    for (const entry of keyboard) {
      const result=trace({...entry,offset:0,event:entry.event || 'shortcut',owner:entry.callee,keyboard:true});
      keyboardResolved+=Number(result.status!=='missing-handler');
      fs.writeSync(keyboardFd,JSON.stringify({registration:entry,...result})+'\n');
    }
  } finally { fs.closeSync(keyboardFd); }
  console.log({keyboardRegistrations:keyboard.length,keyboardHandlersLocated:keyboardResolved});
}
