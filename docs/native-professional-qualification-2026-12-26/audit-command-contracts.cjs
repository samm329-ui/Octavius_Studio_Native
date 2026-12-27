// Read-only wire-command cross-reference. Source syntax is not runtime reachability.
const fs=require("node:fs"), path=require("node:path");
const ts=require("node:module").createRequire(path.resolve("apps/editor-ui/package.json"))("typescript");
const core="rust/engine/crates/octavius-core/src";
const registry=fs.readFileSync(core+"/command_registry.rs","utf8");
const commands=fs.readFileSync(core+"/commands.rs","utf8");
const records={};
const line=(s,i)=>s.slice(0,i).split("\n").length;
for (const m of registry.matchAll(/\b(ts_content|ts_transport|ts_ui|ts_review|tauri_internal|test_only)\("([A-Z_]+)"\s*,\s*"([^"]+)"/g)) {
  records[m[2]]={registryKind:m[1],registryLine:line(registry,m.index),registryTarget:m[3],factories:[]};
}
for (const m of commands.matchAll(/#\[serde\(rename\s*=\s*"([A-Z_]+)"\)\]\s*(?:\/\/[^\n]*\n\s*)*([A-Za-z0-9_]+)/g)) {
  const r=records[m[1]] ??= {factories:[]};
  r.rustVariant=m[2]; r.rustCommandLine=line(commands,m.index);
}
const dir="apps/editor-ui/src/features/editor/engine/commands";
for (const name of fs.readdirSync(dir)) {
  if (!name.endsWith(".ts")) continue;
  const file=dir+"/"+name, src=ts.createSourceFile(file,fs.readFileSync(file,"utf8"),ts.ScriptTarget.Latest,true);
  function visit(n) {
    if (ts.isFunctionDeclaration(n) && n.name && n.body) {
      function inspect(x) {
        if (ts.isReturnStatement(x) && x.expression && ts.isObjectLiteralExpression(x.expression)) {
          for (const p of x.expression.properties) if (ts.isPropertyAssignment(p) &&
            p.name.getText(src)==="type" && ts.isStringLiteral(p.initializer)) {
            const r=records[p.initializer.text] ??= {factories:[]};
            r.factories.push({name:n.name.text,file,line:src.getLineAndCharacterOfPosition(n.getStart(src)).line+1});
          }
        }
        ts.forEachChild(x,inspect);
      }
      inspect(n.body);
    }
    ts.forEachChild(n,visit);
  }
  visit(src);
}
const trace=JSON.parse(fs.readFileSync(path.join(__dirname,"control-local-traces.json"),"utf8"));
for (const [wire,r] of Object.entries(records)) {
  const names=new Set(r.factories.map(f=>f.name));
  r.controlCandidates=trace.controls.filter(c=>c.localEvidence.some(e=>names.has(e.callee)))
    .map(c=>({file:c.file,line:c.line,event:c.event,offset:c.offset}));
}
const counts={commands:Object.keys(records).length,withFactories:Object.values(records).filter(r=>r.factories.length).length,
  withControlCandidates:Object.values(records).filter(r=>r.controlCandidates.length).length};
fs.writeFileSync(path.join(__dirname,"command-contract-index.json"),JSON.stringify({note:"Candidate links only. Registry parsing excludes complex entries; factories returning other factories and imported callbacks may be missed. Control matches are syntactic, without symbol resolution.",counts,records},null,2)+"\n");
console.log(counts);
