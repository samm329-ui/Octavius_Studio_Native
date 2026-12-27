import React, {useState} from 'react';
import {createRoot} from 'react-dom/client';
import {engineStore} from '../../apps/editor-ui/src/features/editor/engine/engine-core';
import {addClip} from '../../apps/editor-ui/src/features/editor/engine/commands';
import {dispatchEditorCommand} from '../../apps/editor-ui/src/features/editor/bridge/dispatch-facade';
import {relinkUploadMedia} from '../../apps/editor-ui/src/features/editor/bridge/media-reconciliation';

let native:any;
let failClip=false;
const calls:any[]=[];
async function initialize(){
  native=await (await fetch('/state')).json();
  (window as any).__TAURI_INTERNALS__={transformCallback:()=>1,unregisterCallback:()=>{},
    invoke:async(invoke:string,args:any)=>{
      if(failClip && invoke==='octavius_dispatch_fenced' && args?.command?.type==='UPDATE_CLIP'){
        failClip=false;calls.push({invoke,type:args.command.type,injected:true});throw {code:'invalidInput'};
      }
      const response=await fetch('/invoke',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({invoke,args})});
      native=await response.json();
      if(native.rpc?.auditIpcError)throw Error(JSON.stringify(native.rpc.auditIpcError));
      calls.push({invoke,type:args?.command?.type,applied:native.rpc?.applied,outcome:native.rpc?.receipt?.outcome});
      return native.rpc;
    }};
  engineStore.dispatch({type:'LOAD_PROJECT',payload:{project:native.project}} as any,{skipHistory:true});
}
async function run(){
  const upload=native.project.uploads.find((u:any)=>u.id==='asset-A');
  if(!upload?.nativePath)throw Error('missing seeded upload');
  const track=Object.values(native.project.tracks).find((t:any)=>t.type==='audio') as any;
  if(!track)throw Error('missing audio track');
  const template=native.project.clips.a;
  const clip={...template,id:'relink-a',type:'audio',trackId:track.id,assetId:'asset-A',
    display:{from:0,to:1000},trim:{from:0,to:1000},details:{src:upload.nativePath,nativePath:upload.nativePath}};
  if(await dispatchEditorCommand(addClip(clip,track.id))!==true)throw Error('seed clip rejected');
  const other={...clip,id:'relink-b',assetId:'asset-B',display:{from:1000,to:2000}};
  if(await dispatchEditorCommand(addClip(other,track.id))!==true)throw Error('second seed clip rejected');
  const old=upload.nativePath, replacement=old+'.replacement';
  const client={probeMedia:async()=>({error:null}),importMedia:async()=>({path:replacement,kind:'audio',name:'replacement.wav',size_bytes:9999})};
  const deps={client,dispatch:dispatchEditorCommand} as any;
  failClip=true;
  const first=await relinkUploadMedia('asset-A',replacement,deps);
  const firstState={upload:native.project.uploads.find((u:any)=>u.id==='asset-A')?.nativePath,
    clip:native.project.clips['relink-a']?.details?.nativePath,reopened:native.reopenedClips?.['relink-a']?.details?.nativePath};
  const retry=await relinkUploadMedia('asset-A',replacement,deps);
  const after={upload:native.project.uploads.find((u:any)=>u.id==='asset-A')?.nativePath,
    clip:native.project.clips['relink-a']?.details?.nativePath,reopened:native.reopenedClips?.['relink-a']?.details?.nativePath};
  const otherReplacement=old+'.replacement-b';
  const otherClient={...client,importMedia:async()=>({path:otherReplacement,kind:'audio',name:'replacement-b.wav',size_bytes:9999})};
  const sharedPathResult=await relinkUploadMedia('asset-B',otherReplacement,{client:otherClient,dispatch:dispatchEditorCommand} as any);
  const sharedPathState={aUpload:native.project.uploads.find((u:any)=>u.id==='asset-A')?.nativePath,
    bUpload:native.project.uploads.find((u:any)=>u.id==='asset-B')?.nativePath,
    aClip:native.project.clips['relink-a']?.details?.nativePath,bClip:native.project.clips['relink-b']?.details?.nativePath,
    aReopened:native.reopenedClips?.['relink-a']?.details?.nativePath};
  return {old,replacement,first,firstState,retry,after,otherReplacement,sharedPathResult,sharedPathState,calls};
}
function Harness(){
  const [result,setResult]=useState<any>(null);
  return <><button id="run-relink" onClick={()=>run().then(setResult).catch(e=>setResult({error:String(e)}))}>Run</button>
    <pre id="relink-evidence">{JSON.stringify(result)}</pre></>;
}
initialize().then(()=>createRoot(document.getElementById('root')!).render(<Harness/>));
