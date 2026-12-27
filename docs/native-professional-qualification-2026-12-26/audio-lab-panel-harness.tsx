import React, { useSyncExternalStore } from 'react';
import { createRoot } from 'react-dom/client';
import AudioLabPanel from '../../apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabPanel';
import { engineStore } from '../../apps/editor-ui/src/features/editor/engine/engine-core';
import { dispatchEditorCommands } from '../../apps/editor-ui/src/features/editor/bridge/dispatch-facade';
import { runProjectSwitch } from '../../apps/editor-ui/src/features/editor/bridge/project-switch';
import { hydrateFromNativeProject } from '../../apps/editor-ui/src/features/editor/bridge/native-authority-hydrate';

let native: any;
let initialEffects: any;
let releaseBake: (()=>void) | undefined;
const calls: any[]=[];
const listeners=new Set<()=>void>();
const subscribe=(fn:()=>void)=>{listeners.add(fn);const stop=engineStore.subscribe(fn);return ()=>{stop();listeners.delete(fn);};};
const snapshot=()=>native;
async function init() {
  native=await (await fetch('/state')).json();
  initialEffects=native.project.clips.voice.appliedEffects;
  (window as any).__labAudit={calls,getNative:()=>native,releaseBake:()=>releaseBake?.(),
    changeTrim:()=>dispatchEditorCommands([{type:'UPDATE_CLIP',payload:{clipId:'voice',trim:{from:1500,to:3500}}}] as any),
    switchProject:()=>runProjectSwitch(async()=>{
      await (window as any).__TAURI_INTERNALS__.invoke('audit_switch_project');
      await hydrateFromNativeProject(native.project);
    })};
  (window as any).__TAURI_INTERNALS__={transformCallback:()=>1,unregisterCallback:()=>{},
    invoke:async (invoke:string,args:any)=>{
      if(invoke==='octavius_mds_status') return {active:false,phase:'none'};
      if(invoke==='octavius_undo_redo_state') return {canUndo:false,canRedo:false};
      if(invoke==='octavius_store_revision') return native.fence?.revision;
      calls.push({invoke,args});
      native={...native};
      for(const fn of listeners) fn();
      if(invoke==='octavius_audio_lab_process') return {audioPath:'preview.wav',durationSec:2,
        sampleRate:48000,channels:2,peaks:[],origPeaks:[],spectrum:[],lufsBefore:-20,lufsAfter:-20};
      if(invoke==='octavius_audio_lab_apply') {
        if(new URLSearchParams(location.search).has('labRace') || new URLSearchParams(location.search).has('labTrimRace') ||
           new URLSearchParams(location.search).has('labSwitchRace'))
          await new Promise<void>(resolve=>{releaseBake=resolve;});
        return {id:'baked',name:'voice (Cleaned).wav',path:'baked.wav',duration_ms:2000};
      }
      if(invoke==='octavius_dispatch_batch_fenced' && new URLSearchParams(location.search).has('labFail'))
        throw Error('audit injected native batch failure');
      if(invoke==='octavius_transaction_status') return {};
      const response=await fetch('/invoke',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({invoke,args})});
      if(!response.ok) throw Error(await response.text());
      native=await response.json();
      for(const fn of listeners) fn();
      return native.rpc;
    }};
  engineStore.dispatch({type:'LOAD_PROJECT',payload:{project:native.project}} as any,{skipHistory:true});
}
function Harness() {
  const n=useSyncExternalStore(subscribe,snapshot,snapshot);
  const showPanel=!(new URLSearchParams(location.search).has('labSwitchRace') && n.project.id==='incoming-project');
  return <>{showPanel && <AudioLabPanel hostDark={false} onClose={()=>{}} source={{clipId:'voice',clipAssetId:'original',
    clipName:'voice',nativePath:'source.wav',inMs:1000,outMs:3000,origUrl:'source.wav',savedState:{master:false},
    alreadyCleaned:false,originalAssetId:null,originalPath:null,originalUrl:null}} />}
    <pre id="lab-evidence">{JSON.stringify({calls,initialEffects,projectId:n.project.id,clip:n.project.clips.voice,reopened:n.reopenedClip,
      liveSourceMs:n.liveSourceMs,reopenedSourceMs:n.reopenedSourceMs,rpc:n.rpc})}</pre></>;
}
init().then(()=>createRoot(document.getElementById('root')!).render(<Harness />));
