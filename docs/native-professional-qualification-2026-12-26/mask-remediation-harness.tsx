import React from 'react';
import {createRoot} from 'react-dom/client';
import {ObjectSelectionOverlay} from '../../apps/editor-ui/src/features/editor/player/object-selection-overlay';
import {changeClip,requests,updates} from './mask-remediation-adapter';
const wait=()=>new Promise(r=>setTimeout(r,100));
function clickSubject() {
  const svg=document.querySelector('svg')!;
  const rect=svg.getBoundingClientRect();
  svg.dispatchEvent(new MouseEvent('click',{bubbles:true,clientX:rect.left+rect.width/2,clientY:rect.top+rect.height/2}));
}
function clickGroup(label:string) {
  const group=Array.from(document.querySelectorAll('svg g')).find(g=>g.textContent===label);
  if (!group) throw Error('Missing group '+label);
  group.dispatchEvent(new MouseEvent('click',{bubbles:true}));
}
function enter() { window.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter'})); }
const result={confidence:0.9,boundsNorm:[0.1,0.2,0.4,0.6],contourPoints:[[0.1,0.2],[0.4,0.2],[0.4,0.6]]};
(window as any).runMaskOverlayAudit=async()=>{
  await wait();
  clickSubject(); await wait();
  const first=requests[0];
  changeClip('b',3000); await wait(); first.resolve(result); await wait(); enter(); await wait();
  const afterSwitch=updates.length;
  clickSubject(); await wait(); clickGroup('Clear'); await wait(); requests[1].resolve(result); await wait(); enter(); await wait();
  const afterClear=updates.length;
  clickSubject(); await wait();
  document.querySelector('svg g circle')!.parentElement!.dispatchEvent(new MouseEvent('click',{bubbles:true}));
  await wait(); requests[2].resolve(result); await wait(); enter(); await wait();
  const afterRemove=updates.length;
  clickSubject(); await wait(); window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'})); await wait();
  requests[3].resolve(result); await wait(); enter(); await wait();
  const afterEscape=updates.length;
  changeClip('b',3000); await wait(); clickSubject(); await wait(); requests[4].resolve(result); await wait(); enter(); await wait();
  return {request:{cmd:first.cmd,args:first.args},afterSwitch,afterClear,afterRemove,afterEscape,updates};
};
createRoot(document.getElementById('root')!).render(<ObjectSelectionOverlay/>);
