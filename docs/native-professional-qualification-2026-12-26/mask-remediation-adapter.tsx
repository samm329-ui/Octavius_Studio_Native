import { useSyncExternalStore } from 'react';
let state={clipId:'a',playhead:2250,active:true};
const clips: Record<string, {details: Record<string, never>}> = {a:{details:{}},b:{details:{}}};
const listeners=new Set<()=>void>();
export const requests:any[]=[];
export const updates:any[]=[];
export function changeClip(clipId:string,playhead:number) {
  state={clipId,playhead,active:true}; for(const fn of listeners)fn();
}
function subscribe(fn:()=>void){listeners.add(fn);return ()=>{listeners.delete(fn);};}
function useStateSnapshot(){return useSyncExternalStore(subscribe,()=>state);}
export function useMaskDrawing(){
  const s=useStateSnapshot();
  return {isObjectSelectionMode:s.active,objectSelectionClipId:s.clipId,exitObjectSelectionMode:()=>{state={...state,active:false};for(const fn of listeners)fn();}};
}
export function useEngineSelector(selector:any){
  const s=useStateSnapshot();
  return selector({id:'project',ui:{playheadTime:s.playhead},clips});
}
export const selectCanvasSize=()=>({width:1920,height:1080});
export const selectPlayheadTime=(s:any)=>s.ui.playheadTime;
let counter=0;
export const nanoid=()=>String(++counter);
export function invokeNative(cmd:string,args:any){
  return new Promise(resolve=>requests.push({cmd,args,resolve}));
}
export function updateDetails(id:string,details:any){return {id,details};}
export function dispatchEditorCommand(command:any){updates.push(command);return Promise.resolve();}
