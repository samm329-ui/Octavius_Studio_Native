// Inventory keyboard registration sites outside JSX. Run from repository root.
const fs = require("node:fs"), path = require("node:path");
const ts = require("node:module").createRequire(path.resolve("apps/editor-ui/package.json"))("typescript");
const entries = [];
function scan(dir) {
  for (const item of fs.readdirSync(dir, {withFileTypes:true})) {
    const file = path.join(dir,item.name);
    if (item.isDirectory()) {
      if (!["tests","__tests__","node_modules"].includes(item.name)) scan(file);
    } else if (/\.tsx?$/.test(file)) {
      const src = ts.createSourceFile(file,fs.readFileSync(file,"utf8"),ts.ScriptTarget.Latest,true);
      function visit(n) {
        if (ts.isCallExpression(n)) {
          const callee = n.expression.getText(src);
          const event = n.arguments[0] && ts.isStringLiteralLike(n.arguments[0]) ? n.arguments[0].text : "";
          if ((/\.addEventListener$/.test(callee) && ["keydown","keyup","keypress"].includes(event)) || /(?:^|\.)(?:registerShortcut|useHotkeys|hotkeys)$/.test(callee)) {
            const pos = src.getLineAndCharacterOfPosition(n.getStart(src));
            entries.push({file:file.replaceAll("\\","/"),line:pos.line+1,callee,event,arguments:n.arguments.map(a=>a.getText(src).slice(0,300))});
          }
        }
        ts.forEachChild(n,visit);
      }
      visit(src);
    }
  }
}
scan("apps/editor-ui/src/features/editor");
fs.writeFileSync(path.join(__dirname,"keyboard-registration-index.json"),JSON.stringify({note:"Literal registration syntax only; dynamic event names, component keyboard props, and actual mounting and focus behavior require separate verification.",count:entries.length,entries},null,2)+"\n");
console.log("Indexed",entries.length,"keyboard registration sites");
