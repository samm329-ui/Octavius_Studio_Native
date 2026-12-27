import React, { useSyncExternalStore } from 'react';
import { createRoot } from 'react-dom/client';
import Timeline from '../../apps/editor-ui/src/features/editor/timeline/timeline';
import { EngineProvider } from '../../apps/editor-ui/src/features/editor/engine/engine-provider';
import { engineStore } from '../../apps/editor-ui/src/features/editor/engine/engine-core';
import { zoomToPixelsPerMs } from '../../apps/editor-ui/src/features/editor/engine/time-scale';
import { performUndo, performRedo } from '../../apps/editor-ui/src/features/editor/bridge/native-history-actions';
import { installNativeTransportDriver } from '../../apps/editor-ui/src/features/editor/player/native-transport-driver';
let native: any;
let captureId=0;
const commands: any[] = [];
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
    invoke: async (invoke: string, args: any) => {
      // The mock Tauri runtime has no WebView event delivery surface.
      if(invoke==='plugin:event|listen') return 1;
      if(invoke==='plugin:event|unlisten') return null;
      if ((window as any).__auditFailTrim && invoke === 'octavius_dispatch_fenced' && args?.command?.type === 'TRIM_CLIP') {
        (window as any).__auditFailTrim = false;
        commands.push({invoke, type:args.command.type, payload:args.command.payload, injectedFailure:true});
        throw Error('audit injected transport failure before native trim dispatch');
      }
      if ((window as any).__auditFailTransform && invoke === 'octavius_dispatch_fenced' && args?.command?.payload?.transform?.x === 120) {
        (window as any).__auditFailTransform = false;
        commands.push({invoke, type:args.command.type, payload:args.command.payload, injectedFailure:true});
        throw Error('audit injected transport failure before native transform dispatch');
      }
      if ((window as any).__auditFailGetProject && invoke==='octavius_get_project') {
        (window as any).__auditFailGetProject=false;
        commands.push({invoke, injectedFailure:true});
        throw Error('audit injected project reread failure after native history');
      }
      const response = await fetch('/invoke', { method:'POST', headers:{'Content-Type':'application/json'},
        body:JSON.stringify({invoke,args}) });
      if (!response.ok) throw Error(await response.text());
      native = await response.json();
      if (native.rpc?.auditIpcError) throw Error(JSON.stringify(native.rpc.auditIpcError));
      commands.push({invoke, type:args?.command?.type, payload:args?.command?.payload,
        batch:args?.commands, timeMs:args?.timeMs, origin:args?.origin,
        volumePct:args?.volumePct, pan:args?.pan, applied:native.rpc?.applied});
      for (const listener of listeners) listener();
      return native.rpc;
    },
  };
  engineStore.dispatch({type:'LOAD_PROJECT',payload:{project:native.project}} as any,{skipHistory:true});
}


function Harness() {
  const n=useSyncExternalStore(subscribe,snapshot,snapshot);
  const local=useSyncExternalStore(subscribe,()=>engineStore.getState(),()=>engineStore.getState());
  (window as any).__timelineHistory=(redo:boolean)=>redo?performRedo():performUndo();
  (window as any).__timelineInstallTransport=installNativeTransportDriver;
  (window as any).__timelineAudit=()=>({native,local:engineStore.getState(),commands,
    pixelsPerMs:zoomToPixelsPerMs(engineStore.getState().ui.zoom)});
  return <div id="timeline-audit" style={{width:1200,height:600}}>
    <style>{'.absolute{position:absolute}.relative{position:relative}.flex{display:flex}.flex-1{flex:1 1 0%}.min-w-0{min-width:0}.h-full{height:100%}.w-full{width:100%}.overflow-auto{overflow:auto}.pointer-events-none{pointer-events:none}[data-timeline]{position:fixed!important;left:150px!important;top:100px!important;width:900px!important;height:400px!important;z-index:100;background:#222}canvas[style*="touch-action"]{position:fixed!important;left:150px!important;top:70px!important;width:900px!important;height:25px!important;z-index:101}'}</style>
    <Timeline />
    <pre id="timeline-evidence" hidden>{JSON.stringify({fence:n.fence,clips:local.clips,commands})}</pre>
  </div>;
}
initialize().then(()=>createRoot(document.getElementById('root')!).render(<EngineProvider><Harness /></EngineProvider>));
