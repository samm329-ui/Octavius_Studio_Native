// Trace direct JSX caller expressions for component handler props.
const fs = require("node:fs");
const path = require("node:path");
const ts = require("node:module").createRequire(path.resolve("apps/editor-ui/package.json"))("typescript");
const { trace, load } = require("./trace-control-imports.cjs");
const read = name => fs.readFileSync(path.join(__dirname, name), "utf8");
const props = read("control-component-props.jsonl").trim().split(/\r?\n/).map(JSON.parse);
const commands = JSON.parse(read("command-contract-index.json")).records;
const factories = new Map();
for (const [wire, command] of Object.entries(commands))
  for (const f of command.factories) factories.set(f.name, [...(factories.get(f.name) || []), wire]);
const fd = fs.openSync(path.join(__dirname, "control-prop-caller-traces.jsonl"), "w");
let callers = 0, matched = 0, withCommands = 0, unresolved = 0;
try {
  for (const prop of props) for (const caller of prop.callers) {
    callers++;
    const info = load(caller.file);
    const matches = [...info.attrs.values()].filter(attr => {
      const line = info.src.getLineAndCharacterOfPosition(attr.getStart(info.src)).line + 1;
      const tag = attr.parent?.parent?.tagName?.getText(info.src);
      return line === caller.line && attr.name.getText(info.src) === prop.prop &&
        tag === prop.component && attr.initializer?.getText(info.src).startsWith(caller.expression);
    });
    if (matches.length !== 1) {
      unresolved++;
      fs.writeSync(fd, JSON.stringify({ prop, caller, status: "unresolved-location" }) + "\n");
      continue;
    }
    matched++;
    const attr = matches[0];
    const result = trace({file: caller.file, line: caller.line, offset: attr.getStart(info.src)});
    const wires = [...new Set(result.calls.flatMap(c => factories.get(c.callee) || []))];
    withCommands += Number(wires.length > 0);
    fs.writeSync(fd, JSON.stringify({control: {file: prop.file, offset: prop.offset, event: prop.event,
      component: prop.component, prop: prop.prop}, caller: {file: caller.file, line: caller.line,
      offset: attr.getStart(info.src)}, calls: result.calls, command_candidates: wires,
      unresolved: result.unresolved, truncated: result.truncated}) + "\n");
  }
} finally { fs.closeSync(fd); }
console.log({props: props.length, callers, matched, unresolved, withCommands});
