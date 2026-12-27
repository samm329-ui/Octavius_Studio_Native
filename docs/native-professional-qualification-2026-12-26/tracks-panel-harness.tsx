import React, { useSyncExternalStore } from 'react';
import { useShortcut } from '../../apps/editor-ui/src/features/editor/hooks/use-shortcuts';
import { performUndo, performRedo } from '../../apps/editor-ui/src/features/editor/bridge/native-history-actions';
import { createRoot } from 'react-dom/client';
import TrackHeaders from '../../apps/editor-ui/src/features/editor/timeline/track-headers/part_02';
import { EngineProvider, useEngineDispatch } from '../../apps/editor-ui/src/features/editor/engine/engine-provider';
import { engineStore } from '../../apps/editor-ui/src/features/editor/engine/engine-core';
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
        volumePct:args?.volumePct, pan:args?.pan, applied:native.rpc?.applied});
      for (const listener of listeners) listener();
      return native.rpc;
    },
  };
  engineStore.dispatch({type:'LOAD_PROJECT',payload:{project:native.project}} as any,{skipHistory:true});
}

function HistoryShortcuts() {
  // Same registrations as editor.tsx, using the production shortcut hook.
  useShortcut("mod+z", () => void performUndo(), {description:"Undo"});
  useShortcut("mod+shift+z", () => void performRedo(), {description:"Redo"});
  useShortcut("mod+y", () => void performRedo(), {description:"Redo (Ctrl+Y)"});
  return <input id="audit-text-field" defaultValue="" />;
}
function Harness() {
  const dispatch=useEngineDispatch();
  (window as any).__auditTrackCommand=(command:any)=>dispatch(command);
  (window as any).__auditNativeHistory=(redo:boolean)=>redo?performRedo():performUndo();
  const n=useSyncExternalStore(subscribe,snapshot,snapshot);
  const local=useSyncExternalStore(subscribe,()=>engineStore.getState(),()=>engineStore.getState());
  return <><HistoryShortcuts /><TrackHeaders tracks={Object.values(local.tracks)} />
    <pre id="tracks-evidence">{JSON.stringify({native:n.project.tracks,local:local.tracks,
      reopened:n.reopenedTracks,visible:n.evaluatedClips,commands})}</pre></>;
}
initialize().then(()=>createRoot(document.getElementById('root')!).render(<EngineProvider><Harness /></EngineProvider>));
