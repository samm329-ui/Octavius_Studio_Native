import { computeScopes, getScopeData } from '../../apps/editor-ui/src/features/editor/panels/video-scopes/compute-scopes';
import React from 'react';
export const X=()=> <svg />; export const Settings=()=> <svg />; export const Move=()=> <svg />;
export const cn=(...parts:any[])=>parts.filter(Boolean).join(' ');
export { computeScopes, getScopeData };
let sequence=1;
let available=true;
export let captures=0;
export async function captureFrameForScopes() {
  captures++;
  if(!available) return {image:null,sequence:null};
  const image=new ImageData(320,180);
  for(let i=0;i<image.data.length;i+=4) {
    image.data[i]=sequence%2?255:0; image.data[i+1]=sequence%2?0:255; image.data[i+3]=255;
  }
  return {image,sequence};
}
export function subscribeNativePreviewChange(fn:()=>void) {
  window.addEventListener('audit-preview',fn); return ()=>window.removeEventListener('audit-preview',fn);
}
export function nextFrame() { available=true; sequence++; window.dispatchEvent(new Event('audit-preview')); }
export function clearFrame() { available=false; window.dispatchEvent(new Event('audit-preview')); }
export function useEngineSelector(fn:(s:any)=>any) { return fn({ui:{showVideoScopes:true,isPlaying:false}}); }
export function usePanelSelection() { return {selectedPanel:null,setSelectedPanel:()=>{}}; }
export function usePanelVisibility() { return {panelVisibility:{videoScopes:true},setPanelVisible:()=>{},togglePanelAnimated:()=>{}}; }
export function setShowVideoScopes(v:boolean) { return {type:'SET_SHOW_VIDEO_SCOPES',payload:v}; }
export async function dispatchEditorCommand() { return true; }
