import React, { useSyncExternalStore } from 'react';
import { createRoot } from 'react-dom/client';
import EffectControlsPanel from '../../apps/editor-ui/src/features/editor/panels/effect-controls-panel';
import { EngineProvider } from '../../apps/editor-ui/src/features/editor/engine/engine-provider';
import { engineStore } from '../../apps/editor-ui/src/features/editor/engine/engine-core';
import { syncAudioClipPan, flushAudioParamSync } from '../../apps/editor-ui/src/features/editor/bridge/audio-param-sync';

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
  (window as any).__auditReload = () => engineStore.dispatch(
    {type:'LOAD_PROJECT',payload:{project:native.project}} as any,{skipHistory:true});
  (window as any).__auditCaptureAudio = async (live=false) => {
    const response=await fetch('/invoke',{method:'POST',headers:{'Content-Type':'application/json'},
      body:JSON.stringify({invoke:'audit_audio_capture',args:{live}})});
    const result=await response.json();
    native={...native,audioCapture:{...result.rpc,captureId:++captureId}};
    for (const listener of listeners) listener();
  };
  (window as any).__auditSetPan = async (pan:number) => {
    syncAudioClipPan('a',pan);
    await flushAudioParamSync();
  };
}
function Harness() {
  const n = useSyncExternalStore(subscribe, snapshot, snapshot);
  const local = useSyncExternalStore(subscribe, () => engineStore.getState(), () => engineStore.getState());
  return <><EffectControlsPanel /><pre id="effects-evidence">{JSON.stringify({
    selection:local.ui.selection, local:local.clips.a, native:n.project.clips.a,
    reopened:n.reopenedClips?.a, evaluatedX:n.evaluatedXAt1000Ms, adjustments:n.evaluatedAdjustments,
    geometry:n.evaluatedGeometry, audioSessionProbe:n.audioSessionProbe, audioPanProbe:n.audioPanProbe, audioCapture:n.audioCapture, commands,
  })}</pre></>;
}
initialize().then(() => createRoot(document.getElementById('root')!).render(<EngineProvider><Harness /></EngineProvider>));
