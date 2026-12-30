import React, { useSyncExternalStore } from 'react';
import { createRoot } from 'react-dom/client';
import EditingToolbar from '../../apps/editor-ui/src/features/editor/editing-toolbar';
import { EngineProvider } from '../../apps/editor-ui/src/features/editor/engine/engine-provider';
import { engineStore } from '../../apps/editor-ui/src/features/editor/engine/engine-core';

let native: any;
const commands: string[] = [];
const receipts: any[] = [];
const listeners = new Set<() => void>();
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  const unsubscribe = engineStore.subscribe(listener);
  return () => { listeners.delete(listener); unsubscribe(); };
};
const snapshot = () => native;
async function initialize() {
  native = await (await fetch('/state')).json();
  (window as any).__TAURI_INTERNALS__ = {
    transformCallback: () => 1, unregisterCallback: () => {},
    invoke: async (invoke: string, args: unknown) => {
      const response = await fetch('/invoke', { method:'POST', headers:{'Content-Type':'application/json'},
        body:JSON.stringify({invoke,args}) });
      if (!response.ok) throw Error(await response.text());
      native = await response.json();
      if (native.rpc?.auditIpcError) throw Error(JSON.stringify(native.rpc.auditIpcError));
      commands.push(invoke);
      if (invoke === 'octavius_dispatch_fenced') receipts.push({ type:(args as any)?.command?.type,
        payload:(args as any)?.command?.payload, applied:native.rpc?.applied, receipt:native.rpc?.receipt?.outcome });
      for (const listener of listeners) listener();
      return native.rpc;
    },
  };
  engineStore.dispatch({type:'LOAD_PROJECT',payload:{project:native.project}} as any,{skipHistory:true});
}
function Harness() {
  const n = useSyncExternalStore(subscribe, snapshot, snapshot);
  const local = useSyncExternalStore(subscribe, () => engineStore.getState(), () => engineStore.getState());
  return <><EditingToolbar orientation="horizontal" /><pre id="toolbar-evidence">{JSON.stringify({
    tool:local.ui.activeTool, selection:local.ui.selection, playhead:local.ui.playheadTime, commands, receipts,
    local:local.clips, native:n.project.clips, reopened:n.reopenedClips,
  })}</pre></>;
}
initialize().then(() => createRoot(document.getElementById('root')!).render(<EngineProvider><Harness /></EngineProvider>));
