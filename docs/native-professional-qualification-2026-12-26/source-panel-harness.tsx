import React, { useState, useSyncExternalStore } from 'react';
import { createRoot } from 'react-dom/client';
import { engineStore } from '../../apps/editor-ui/src/features/editor/engine/engine-core';
import { useSourceMonitorStore } from '../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store';
import { runProjectSwitch } from '../../apps/editor-ui/src/features/editor/bridge/project-switch';
import { SourceMonitor } from '../../apps/editor-ui/src/features/editor/panels/source-monitor/SourceMonitor';

let native: any;
let editing = false;
const commands: string[] = [];
const clockEvidence: any[] = [];
const unhandled: string[] = [];
const listeners = new Set<() => void>();
const subscribe = (listener: () => void) => { listeners.add(listener); return () => listeners.delete(listener); };
const snapshot = () => native;
let nativeAReady: () => void;
let releaseA: () => void;
let releaseSwitch: (() => void) | undefined;
let switchTask: Promise<unknown> | undefined;
const aReady = new Promise<void>(r => { nativeAReady = r; });
const bReady = new Promise<void>(r => { releaseA = r; });
async function initialize() {
  (window as any).__sourceClearMarks = () => useSourceMonitorStore.getState().clearMarks();
  window.addEventListener('unhandledrejection', e => {
    unhandled.push(String(e.reason));
    for (const listener of listeners) listener();
  });
  native = await (await fetch('/state')).json();
  editing = (native.project.uploads ?? []).length > 0;
  (window as any).__TAURI_INTERNALS__ = {
    transformCallback: () => 1,
    unregisterCallback: () => {},
    invoke: async (invoke: string, args: any) => {
      const response = await fetch('/invoke', { method:'POST',
        headers:{'Content-Type':'application/json'}, body:JSON.stringify({invoke,args}) });
      if (!response.ok) throw Error(await response.text());
      const result = await response.json();
      if (result.rpc?.auditIpcError) throw Error(JSON.stringify(result.rpc.auditIpcError));
      native = result;
      commands.push(invoke);
      if (invoke === 'octavius_source_step_frame' || invoke === 'octavius_source_status') {
        const positionMs = invoke === 'octavius_source_status' ? result.rpc?.current?.positionMs : result.rpc?.positionMs;
        const previous = clockEvidence[clockEvidence.length - 1];
        if (invoke === 'octavius_source_step_frame' || !previous || previous.invoke !== invoke || previous.positionMs !== positionMs) {
          clockEvidence.push({ invoke, positionMs, frames:args.frames });
          if (clockEvidence.length > 12) clockEvidence.shift();
        }
      }
      for (const listener of listeners) listener();
      if (native.sourceSwitch && invoke === 'octavius_batch_begin') {
        switchTask = runProjectSwitch(() => new Promise<void>(r => { releaseSwitch = r; }));
      }
      if (invoke === 'octavius_batch_end') setTimeout(() => releaseSwitch?.(), 0);
      if (!editing && invoke === 'octavius_source_open' && args.assetId === 'asset-A') {
        nativeAReady();
        await bReady;
        await new Promise(r => setTimeout(r, 100));
      }
      if (!editing && invoke === 'octavius_source_open' && args.assetId === 'asset-B') releaseA();
      return result.rpc;
    },
  };
  engineStore.dispatch({type:'LOAD_PROJECT',payload:{project:native.project}} as any,{skipHistory:true});
}
function Harness() {
  const [result,setResult] = useState<any>(null);
  const current = useSyncExternalStore(subscribe, snapshot, snapshot);
  const ui = useSourceMonitorStore();
  const select = (clips: any) => Object.values(clips ?? {}).filter((c: any) => c.assetId === 'asset-A');
  if (editing) {
    const entry = ui.openSources.find(e => e.assetId === 'asset-A');
    const review = (assets: any) => (assets ?? []).find((a: any) => a.id === 'asset-A')?.sourceReview;
    const evidence = { activeAssetId:ui.activeAssetId, error:ui.error, commands, clockEvidence, unhandled,
      range:entry && { inMs:entry.inMs, outMs:entry.outMs, positionMs:entry.positionMs },
      nativeReview:review(current.project.mediaAssets), reopenedReview:review(current.reopenedAssets),
      switchInjected:current.sourceSwitch, local:select(engineStore.getState().clips),
      native:select(current.project.clips), reopened:select(current.reopenedClips) };
    return <><button id="open-source-a" onClick={() => void ui.openSource('asset-A','A')}>Open fixture</button>
      <SourceMonitor /><pre id="source-evidence">{JSON.stringify(evidence)}</pre></>;
  }
  const run = async () => {
    const store = useSourceMonitorStore.getState();
    const a = store.openSource('asset-A','A');
    await aReady;
    const b = store.openSource('asset-B','B');
    await Promise.all([a,b]);
    const ui = useSourceMonitorStore.getState();
    setResult({ activeAssetId:ui.activeAssetId, entries:ui.openSources,
      nativeOwner:native.sourceOwner, error:ui.error });
  };
  return <><button id="run-source-race" onClick={() => void run()}>{editing ? 'Run source insert' : 'Run source race'}</button>
    <pre id="source-evidence">{JSON.stringify(result)}</pre></>;
}
initialize().then(() => createRoot(document.getElementById('root')!).render(<Harness/>));
