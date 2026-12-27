import React from 'react';
import { createRoot } from 'react-dom/client';
import VideoScopesPanel from '../../apps/editor-ui/src/features/editor/panels/video-scopes-panel';
import { captures, nextFrame, clearFrame } from './scope-panel-adapter';
import { captureFrameForScopes } from '../../apps/editor-ui/src/features/editor/panels/video-scopes/compute-scopes';
const wait=()=>new Promise(r=>setTimeout(r,150));
function measure() {
  return {captures, canvases:[...document.querySelectorAll('canvas')].map(c=>{
    const data=c.getContext('2d')!.getImageData(0,0,c.width,c.height).data;
    let nonzero=0,hash=2166136261; for(let i=0;i<data.length;i++){if(i%4===3 && data[i])nonzero++;hash=Math.imul(hash^data[i],16777619)>>>0;}
    return {width:c.width,height:c.height,nonzero,hash};
  })};
}
(window as any).runScopeAudit=async()=>{
  await wait(); const initial=measure();
  (document.querySelector('button') as HTMLButtonElement).click(); await wait();
  const select=document.querySelector('select')!;
  Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value')!.set!.call(select,'horizontal');
  select.dispatchEvent(new Event('change',{bubbles:true})); await wait(); const layout=measure();
  nextFrame(); await wait(); const next=measure();
  const handle=document.querySelector('.cursor-nwse-resize')!;
  handle.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,clientX:500,clientY:400}));
  window.dispatchEvent(new MouseEvent('mousemove',{clientX:580,clientY:450})); await wait();
  window.dispatchEvent(new MouseEvent('mouseup')); const resize=measure();
  nextFrame(); await wait(); const afterResizeFrame=measure();
  clearFrame(); await wait(); const noFrame=measure();
  const videos:HTMLVideoElement[]=[]; const streams:MediaStream[]=[];
  async function surface(color:string,top:number) {
    const canvas=document.createElement('canvas');canvas.width=320;canvas.height=180;
    const ctx=canvas.getContext('2d')!;ctx.fillStyle=color;ctx.fillRect(0,0,320,180);
    const stream=canvas.captureStream(30);streams.push(stream);
    const video=document.createElement('video');video.muted=true;video.autoplay=true;
    video.style.cssText=`position:fixed;left:0;top:${top}px;width:160px;height:90px;`;
    video.srcObject=stream;document.body.appendChild(video);videos.push(video);
    await video.play(); return video;
  }
  try {
    const source=await surface('#ff0000',0); await surface('#00ff00',100); await wait();
    const pixel=async()=>{const c=await captureFrameForScopes();const p=c.image?.data;
      return {sequence:c.sequence,rgb:p?Array.from(p.slice(0,3)):null};};
    const bothVideos=await pixel();source.remove();await wait();const programOnly=await pixel();
    return {initial,layout,next,resize,afterResizeFrame,noFrame,bothVideos,programOnly};
  } finally { for(const v of videos){v.pause();v.remove();} for(const s of streams)for(const t of s.getTracks())t.stop(); }
};
createRoot(document.getElementById('root')!).render(<VideoScopesPanel />);
