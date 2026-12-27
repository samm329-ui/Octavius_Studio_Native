import React, { useSyncExternalStore } from 'react';
import { createRoot } from 'react-dom/client';
import KeyframePanel from '../../apps/editor-ui/src/features/editor/panels/keyframe-panel';
import { EngineProvider } from '../../apps/editor-ui/src/features/editor/engine/engine-provider';
import { engineStore } from '../../apps/editor-ui/src/features/editor/engine/engine-core';
import { sampleKeyframeTrack } from '../../apps/editor-ui/src/features/editor/engine/keyframe-engine';

let native: any;
let lastCommand: string | undefined;
const commands: string[] = [];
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
    transformCallback: () => 1,
    unregisterCallback: () => {},
    invoke: async (invoke: string, args: unknown) => {
      const response = await fetch('/invoke', { method:'POST',
        headers:{'Content-Type':'application/json'}, body:JSON.stringify({invoke,args}) });
      if (!response.ok) throw Error(await response.text());
      native = await response.json();
      if (native.rpc?.auditIpcError) throw Error(JSON.stringify(native.rpc.auditIpcError));
      lastCommand = invoke;
      commands.push(invoke);
      for (const listener of listeners) listener();
      return native.rpc;
    },
  };
  engineStore.dispatch({ type:'LOAD_PROJECT', payload:{ project:native.project } } as any, { skipHistory:true });
}
function Harness() {
  const state = useSyncExternalStore(subscribe, snapshot, snapshot);
  const local = useSyncExternalStore(subscribe, () => engineStore.getState(), () => engineStore.getState());
  const track = local.keyframesByClip?.a?.positionX;
  return <><KeyframePanel /><pre id="evidence">{JSON.stringify({
    rpc:state.rpc, lastCommand, commands, native:state.project.keyframesByClip,
    reopened:state.reopenedKeyframes, local:engineStore.getState().keyframesByClip,
    evaluatedXAt1000Ms:state.evaluatedXAt1000Ms,
    evaluatedXAt500Ms:state.evaluatedXAt500Ms,
    localSampleAt500Ms:track ? sampleKeyframeTrack(track, 500) : null,
    selection:local.ui.selection, playhead:local.ui.playheadTime,
  })}</pre></>;
}
initialize().then(() => createRoot(document.getElementById('root')!).render(<EngineProvider><Harness /></EngineProvider>));
