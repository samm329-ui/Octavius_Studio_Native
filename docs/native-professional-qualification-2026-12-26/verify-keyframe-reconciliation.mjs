// Run from apps/editor-ui with node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-keyframe-reconciliation.mjs
import { createRequire } from "node:module";
import assert from "node:assert/strict";
const require = createRequire(new URL("../../apps/editor-ui/package.json", import.meta.url));
const React = require("react");
const {renderToString} = require("react-dom/server");
const accepted = [];
let rejectFirst, first = true;
globalThis.window = {location:{search:"",href:"http://localhost/"}, __TAURI_INTERNALS__: {
  invoke(command, args) {
    if (command !== "octavius_keyframe_add") return Promise.resolve(true);
    if (first) {
      first = false;
      return new Promise((_resolve, reject) => { rejectFirst = reject; });
    }
    accepted.push(args.value);
    return Promise.resolve(true);
  },
  transformCallback: () => 1,
  unregisterCallback: () => {},
}};
const {useKeyframeStore} = await import("../../apps/editor-ui/src/features/editor/store/use-keyframe-store.ts");
let store;
function Probe() { store=useKeyframeStore(); return null; }
renderToString(React.createElement(Probe));
store.addKeyframe("audit-clip","opacity",0,10,"linear");
store.addKeyframe("audit-clip","opacity",1000,90,"linear");
await new Promise(resolve => setTimeout(resolve,0));
assert.equal(typeof rejectFirst,"function");
rejectFirst(new Error("injected failure before native apply"));
for (let i=0;i<4;i++) await new Promise(resolve => setTimeout(resolve,0));
const local=store.getTrack("audit-clip","opacity").keyframes.map(k=>k.value);
console.log({localValues:local, mockNativeAcceptedValues:accepted});
assert.deepEqual(local,[10,90]);
assert.deepEqual(accepted,[90]);
// The imported editor diagnostics install long-lived timers in Node.
process.exit(0);
