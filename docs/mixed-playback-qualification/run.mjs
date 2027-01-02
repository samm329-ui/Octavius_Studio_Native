// Windows desktop qualification. Set MIXED_SECONDS=3600 for real-time endurance.
import fs from 'node:fs';
import os from 'node:os';
import net from 'node:net';
import path from 'node:path';
import crypto from 'node:crypto';
import { spawn, execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const dir=path.dirname(fileURLToPath(import.meta.url));
const out=process.env.MIXED_OUTPUT || path.join(dir,'run');
const project=JSON.parse(fs.readFileSync(process.env.MIXED_PROJECT || path.join(dir,'generated','project.json'),'utf8'));
const seconds=Number(process.env.MIXED_SECONDS || 3600);
if(!Number.isFinite(seconds)||seconds<=0||seconds>3600) throw Error('MIXED_SECONDS must be 1–3600');
if(fs.existsSync(out) && fs.readdirSync(out).length) throw Error('MIXED_OUTPUT must be a fresh directory');
const availableMemory=()=>Number(execFileSync('python',['-c','import psutil; print(psutil.virtual_memory().available)'],{encoding:'utf8',windowsHide:true}).trim());
if(availableMemory()<1024**3) throw Error('System available memory below 1 GiB; desktop not started');
fs.mkdirSync(out,{recursive:true});
const profile=fs.mkdtempSync(path.join(os.tmpdir(),'octavius-mixed-profile-'));
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const log=(event,values={})=>fs.appendFileSync(path.join(out,'events.jsonl'),JSON.stringify({at:new Date().toISOString(),event,...values})+'\n');
const server=net.createServer();
await new Promise(r=>server.listen(0,'127.0.0.1',r));
const port=server.address().port;
await new Promise(r=>server.close(r));
const fd=fs.openSync(path.join(out,'desktop.log'),'w');
const exe=process.env.OCTAVIUS_PROBE_EXE || 'D:/octavius-tauri-target/debug/octavius-tauri-shell.exe';
const runtime=process.env.OCTAVIUS_PROBE_RUNTIME || 'C:/Users/jishu/AppData/Local/Programs/gstreamer/1.0/msvc_x86_64';
const child=spawn(exe,[],{windowsHide:true,stdio:['ignore',fd,fd],env:{...process.env,
  WEBVIEW2_USER_DATA_FOLDER:path.join(profile,'webview'),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:`--remote-debugging-port=${port}`,
  OCTAVIUS_NATIVE_PREVIEW_SURFACE:'1',OCTAVIUS_PREVIEW_DIAGNOSTICS:'1',OCTAVIUS_AUDIO_DIAGNOSTICS:'1',
  OCTAVIUS_PREVIEW_DIAGNOSTIC_DIR:out,OCTAVIUS_GSTREAMER_RUNTIME:runtime,
  PATH:path.join(runtime,'bin')+';'+process.env.PATH}});
fs.closeSync(fd);
let ws, capture, sampler, captureStop;
function helper(command,args,file) {
  const f=fs.openSync(path.join(out,file),'w');
  const proc=spawn(command,args,{windowsHide:true,stdio:['ignore',f,f]});
  fs.closeSync(f); return proc;
}
try {
  let pages=[];
  for(let i=0;i<180;i++) {
    if(child.exitCode!==null) throw Error('Desktop exited '+child.exitCode);
    try { pages=(await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter(t=>t.type==='page'&&t.webSocketDebuggerUrl&&/tauri\.localhost|^tauri:\/\//.test(t.url)); } catch {}
    if(pages.length===1) break;
    await sleep(1000);
  }
  if(pages.length!==1) throw Error('Desktop WebView unavailable');
  ws=new WebSocket(pages[0].webSocketDebuggerUrl);
  await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j;});
  let id=0; const pending=new Map();
  ws.onmessage=({data})=>{const m=JSON.parse(data), p=pending.get(m.id);if(p){pending.delete(m.id);clearTimeout(p.timer);m.error?p.reject(Error(JSON.stringify(m.error))):p.resolve(m.result);}};
  const send=(method,params)=>new Promise((resolve,reject)=>{const n=++id;const timer=setTimeout(()=>{pending.delete(n);reject(Error(method+' timeout'));},60000);pending.set(n,{resolve,reject,timer});ws.send(JSON.stringify({id:n,method,params}));});
  const evaluate=async expression=>{const r=await send('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw Error(JSON.stringify(r.exceptionDetails));return r.result.value;};
  const invoke=(cmd,p={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)},${JSON.stringify(p)})`);
  for(let i=0;i<120;i++) {
    try {if(await evaluate(`document.readyState==='complete' && !!window.__TAURI_INTERNALS__ && !!localStorage`)) break;} catch {}
    await sleep(1000);
  }
  await evaluate(`localStorage.setItem('acs_project_v1',${JSON.stringify(JSON.stringify(project))})`);
  await send('Page.reload');
  let loaded=false;
  for(let i=0;i<120;i++) {
    try {const p=await invoke('octavius_get_project');if(p.id===project.id&&Object.keys(p.clips||{}).length===Object.keys(project.clips).length){loaded=true;break;}} catch {}
    await sleep(1000);
  }
  if(!loaded) throw Error('Project hydration timed out');
  log('hydrated',{id:project.id,clips:Object.keys(project.clips).length,seconds});
  let pixelFailures=0;
  // Request each still while paused. Moving transport invalidates the requested
  // frame and cannot establish pixel correctness at the requested position.
  for(const timeMs of [1000,6000,11000,26000,46000,150000,1806000,3598000]) {
    if(availableMemory()<1024**3) throw Error('System available memory below 1 GiB');
    try {
      await invoke('octavius_playback_pause');
      await invoke('octavius_playback_seek',{timeMs,origin:'mixed-qualification'});
      const rendered=await invoke('octavius_render_frame',{timeMs,width:640,height:360,reason:'manual'});
      if(!rendered.native_presented || rendered.skipped_sources?.length) {
        pixelFailures++;
        log('pixel_check_failed',{timeMs,nativePresented:rendered.native_presented,skippedSources:rendered.skipped_sources});
        continue;
      }
      let frame=null, lastError=null;
      for(let j=0;j<15;j++) {
        try {frame=await invoke('octavius_preview_readback');if(frame && Math.abs(frame.frame_index-Math.round(timeMs*30/1000))<=1 && frame.revision===rendered.revision)break;frame=null;} catch(e){lastError=String(e);}
        await sleep(500);
      }
      if(!frame) {pixelFailures++;log('pixel_check_failed',{timeMs,error:lastError||'no current frame'});}
      else {
        const bytes=Buffer.from(frame.rgba_base64,'base64');let sum=0,nonzero=0,count=0;
        for(let k=0;k+3<bytes.length;k+=4*97){const v=(bytes[k]+bytes[k+1]+bytes[k+2])/3;sum+=v;nonzero+=v>4?1:0;count++;}
        if(!count || nonzero/count<0.01) pixelFailures++;
        log('pixel_check',{timeMs,frameIndex:frame.frame_index,sequence:frame.sequence,width:frame.width,height:frame.height,
          meanRgb:count?sum/count:0,nonblackFraction:count?nonzero/count:0,hash:crypto.createHash('sha256').update(bytes).digest('hex')});
      }
    } catch(e){pixelFailures++;log('pixel_check_error',{timeMs,error:String(e)});}
    await invoke('octavius_playback_pause');
  }
  await invoke('octavius_playback_seek',{timeMs:0,origin:'mixed-start'});
  // The normal editor initializes audio after media reconciliation. Do not
  // mistake a missing session for silence or start endurance without one.
  let audioReady=false;
  for(let i=0;i<120;i++) {
    if(await invoke('octavius_audio_session_stats')) {audioReady=true;break;}
    await sleep(1000);
  }
  if(!audioReady) throw Error('Native audio session was not created');
  log('audio_session_ready');
  captureStop=path.join(out,'capture.stop');
  const ready=path.join(out,'capture.ready');
  capture=helper('python',[path.resolve(dir,'../../tools/measure_wasapi_loopback.py'),'--output',path.join(out,'loopback.jsonl'),
    '--seconds',String(seconds+30),'--ready-file',ready,'--stop-file',captureStop,'--tones','330','550','770','990'],'capture.log');
  for(let i=0;i<150&&!fs.existsSync(ready)&&capture.exitCode===null;i++)await sleep(100);
  if(!fs.existsSync(ready)) throw Error('WASAPI capture unavailable');
  sampler=helper('python',[path.resolve(dir,'../../tools/measure_process_tree.py'),'--pid',String(child.pid),
    '--seconds',String(seconds+30),'--interval-ms','5000','--output',path.join(out,'resources.jsonl')],'resources.log');
  const start=performance.now();
  await invoke('octavius_playback_play');
  log('play_started',{elapsedMs:performance.now()-start});
  let next=0;
  while(performance.now()-start<seconds*1000) {
    const [transport,preview,audio]=await Promise.all([invoke('octavius_playback_get_transport'),
      invoke('octavius_preview_presentation_status'),invoke('octavius_audio_session_stats')]);
    const elapsed=performance.now()-start;
    log('sample',{elapsedMs:elapsed,transport,preview,audio});
    if(!transport.playing && elapsed<seconds*1000-2000) throw Error('Transport stopped early');
    if(elapsed>=next) {
      next=elapsed+10000;
      const mem=JSON.parse(execFileSync('python',['-c','import psutil,json; print(json.dumps({"available":psutil.virtual_memory().available}))'],{encoding:'utf8',windowsHide:true}));
      if(mem.available<1024**3) throw Error('System available memory below 1 GiB');
      if(fs.existsSync(path.join(out,'resources.jsonl'))) {
        const lines=fs.readFileSync(path.join(out,'resources.jsonl'),'utf8').trim().split('\n');
        try {const r=JSON.parse(lines.at(-1));if(r.private_sum_bytes>4*1024**3)throw Error('Desktop process tree private bytes exceed 4 GiB');} catch(e){if(String(e).includes('exceed'))throw e;}
      }
    }
    await sleep(1000);
  }
  log('play_finished',{elapsedMs:performance.now()-start});
  await invoke('octavius_playback_pause');
  if(pixelFailures) throw Error(`${pixelFailures} native pixel checks failed`);
} catch(error) {log('run_failed',{error:String(error)});process.exitCode=1;}
finally {
  if(captureStop) fs.writeFileSync(captureStop,'');
  for(let i=0;i<50&&capture&&capture.exitCode===null;i++)await sleep(100);
  if(capture&&capture.exitCode===null)capture.kill();
  if(sampler&&sampler.exitCode===null)sampler.kill();
  ws?.close();
  if(child.pid&&child.exitCode===null)try{execFileSync('taskkill',['/PID',String(child.pid),'/T','/F'],{stdio:'ignore',windowsHide:true});}catch{}
  await sleep(2000);
  try {
    const resolved=fs.realpathSync(profile), temp=fs.realpathSync(os.tmpdir());
    if(path.dirname(resolved)!==temp || !path.basename(resolved).startsWith('octavius-mixed-profile-')) throw Error('Unexpected profile path');
    fs.rmSync(resolved,{recursive:true,force:true,maxRetries:5,retryDelay:500});
  }catch(e){log('profile_cleanup_failed',{error:String(e)});}
}
