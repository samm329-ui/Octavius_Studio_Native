// Read-only syntax tracing. This deliberately reports unresolved edges.
const fs = require("node:fs"), path = require("node:path");
const ts = require("node:module").createRequire(path.resolve("apps/editor-ui/package.json"))("typescript");
const input = JSON.parse(fs.readFileSync(path.join(__dirname,"control-source-index.json"),"utf8"));
const grouped = Map.groupBy(input.controls, c => c.file);
const traces = [];
for (const [file, controls] of grouped) {
  const source = ts.createSourceFile(file, fs.readFileSync(file,"utf8"), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const functions = new Map(), attrs = new Map();
  const line = n => source.getLineAndCharacterOfPosition(n.getStart(source)).line + 1;
  function visit(n) {
    if (ts.isFunctionDeclaration(n) && n.name && n.body) add(n.name.text,n);
    if (ts.isVariableDeclaration(n) && ts.isIdentifier(n.name) && n.initializer &&
       (ts.isArrowFunction(n.initializer) || ts.isFunctionExpression(n.initializer) ||
        ts.isCallExpression(n.initializer))) add(n.name.text,n.initializer);
    if (ts.isJsxAttribute(n)) attrs.set(n.getStart(source), n);
    ts.forEachChild(n,visit);
  }
  function add(name,node) {
    if (!functions.has(name)) functions.set(name,[]);
    functions.get(name).push(node);
  }
  visit(source);
  function calls(node) {
    const list=[];
    function walk(n) {
      if (ts.isCallExpression(n)) {
        const callee=n.expression.getText(source);
        list.push({callee:callee.slice(0,100),line:line(n),args:n.arguments.map(a=>a.getText(source).slice(0,120)).slice(0,3)});
      }
      if (ts.isIdentifier(n) && functions.has(n.text) &&
          (ts.isJsxExpression(n.parent) || (ts.isParenthesizedExpression(n.parent)))) {
        list.push({callee:n.text,line:line(n),args:[]});
      }
      ts.forEachChild(n,walk);
    }
    walk(node); return list;
  }
  for (const c of controls) {
    const attr=attrs.get(c.offset);
    if (!attr?.initializer) continue;
    const queue=[{node:attr.initializer,chain:[]}], visited=new Set(), edges=[];
    while (queue.length && edges.length < 120) {
      const {node,chain}=queue.shift();
      for (const call of calls(node)) {
        if (edges.length >= 120) break;
        edges.push({...call,via:chain});
        const targets=functions.get(call.callee);
        if (!targets || targets.length !== 1 || chain.length >= 4 || visited.has(targets[0])) continue;
        visited.add(targets[0]);
        queue.push({node:targets[0],chain:[...chain,call.callee]});
      }
    }
    const relevant=edges.filter(e=>/dispatch|commitProjection|batch|invoke|seek|play|save|load|import|export|update|add|remove|delete|split|trim|keyframe/i.test(e.callee));
    traces.push({...c,localEvidence:relevant,traceTruncated:edges.length>=120});
  }
}
fs.writeFileSync(path.join(__dirname,"control-local-traces.json"),JSON.stringify({
  note:"Syntactic local call candidates only. No lexical scope or imported-symbol resolution. A call may be conditional; component props and native execution require manual verification.",
  count:traces.length,controls:traces
},null,2)+"\n");
console.log("Traced",traces.length,"JSX event attributes");
