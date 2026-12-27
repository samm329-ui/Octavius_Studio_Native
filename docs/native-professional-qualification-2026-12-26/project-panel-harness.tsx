import React, { useSyncExternalStore } from 'react';
import { createRoot } from 'react-dom/client';
import ProjectPanel from '../../apps/editor-ui/src/features/editor/panels/project-panel';
import { EngineProvider } from '../../apps/editor-ui/src/features/editor/engine/engine-provider';
import { engineStore } from '../../apps/editor-ui/src/features/editor/engine/engine-core';

let native: any;
const commands: any[] = [];
const previewReady: any[] = [];
const listeners = new Set<() => void>();
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  const unsubscribe = engineStore.subscribe(listener);
  return () => { listeners.delete(listener); unsubscribe(); };
};
const snapshot = () => native;
async function initialize() {
  window.addEventListener('timeline-preview-ready', e => {
    previewReady.push((e as CustomEvent).detail);
    for (const listener of listeners) listener();
  });
  native = await (await fetch('/state')).json();
  (window as any).__TAURI_INTERNALS__ = {
    transformCallback: () => 1, unregisterCallback: () => {},
    invoke: async (invoke: string, args: any) => {
      if ((window as any).__auditFailProjectAdd && invoke === 'octavius_dispatch_batch_fenced' &&
          args?.commands?.some((c: any) => c.payload?.clip?.assetId === 'asset-B')) {
        (window as any).__auditFailProjectAdd = false;
        commands.push({invoke,injectedFailure:true});
        for (const listener of listeners) listener();
        throw Error('audit injected failure before native batch');
      }
      const response = await fetch('/invoke', { method:'POST', headers:{'Content-Type':'application/json'},
        body:JSON.stringify({invoke,args}) });
      if (!response.ok) throw Error(await response.text());
      native = await response.json();
      if (native.rpc?.auditIpcError) throw Error(JSON.stringify(native.rpc.auditIpcError));
      commands.push({invoke, applied:native.rpc?.applied, receipt:native.rpc?.receipt?.outcome,
        type:args?.command?.type, commands:args?.commands?.map((c: any) => c.type)});
      for (const listener of listeners) listener();
      return native.rpc;
    },
  };
  engineStore.dispatch({type:'LOAD_PROJECT',payload:{project:native.project}} as any,{skipHistory:true});
}
function Harness() {
  const n = useSyncExternalStore(subscribe, snapshot, snapshot);
  const local = useSyncExternalStore(subscribe, () => engineStore.getState(), () => engineStore.getState());
  const clips = (values: any) => Object.values(values ?? {}).filter((c: any) => ['asset-A','asset-B'].includes(c.assetId));
  return <><ProjectPanel /><pre id="project-evidence">{JSON.stringify({commands,previewReady,
    uploads:local.uploads?.map(u=>u.id), local:clips(local.clips), native:clips(n.project.clips),
    reopened:clips(n.reopenedClips), playhead:local.ui.playheadTime,
  })}</pre></>;
}
initialize().then(() => createRoot(document.getElementById('root')!).render(<EngineProvider><Harness /></EngineProvider>));
