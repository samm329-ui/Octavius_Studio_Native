// Isolated desktop reproduction. Run on Windows with Node 22+.
import fs from 'node:fs';
import path from 'node:path';
import net from 'node:net';
import os from 'node:os';
import { spawn, execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const dir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../playback-root-cause-2027-01-02');
const output = process.env.OCTAVIUS_PROBE_OUTPUT || dir;
fs.mkdirSync(output, { recursive: true });
const exe = process.env.OCTAVIUS_PROBE_EXE || 'D:/octavius-tauri-target/debug/octavius-tauri-shell.exe';
const runtime = process.env.OCTAVIUS_PROBE_RUNTIME || 'C:/Users/jishu/AppData/Local/Programs/gstreamer/1.0/msvc_x86_64';
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'octavius-playback-probe-'));
for (const name of ['roaming', 'local', 'webview']) fs.mkdirSync(path.join(profile, name));
const project = JSON.parse(fs.readFileSync(path.join(dir, '../final-engineering-investigation-2027-01-02/fixture-project.json'), 'utf8').replace(/^\uFEFF/, ''));
function relocate(value) {
  if (typeof value === 'string' && /qualification-final-tmp[\\/]fixture[\\/]/i.test(value)) {
    return path.join(dir, '../final-engineering-investigation-2027-01-02/fixture-media', path.win32.basename(value));
  }
  if (Array.isArray(value)) return value.map(relocate);
  if (value && typeof value === 'object') return Object.fromEntries(Object.entries(value).map(([k,v]) => [k,relocate(v)]));
  return value;
}
const fixture = relocate(project);
fixture.id = 'playback-repair-probe-' + Date.now();
for (const [id, clip] of Object.entries(fixture.clips)) {
  if (!['video','audio'].includes(clip.type)) continue;
  const nativePath = clip.details.nativePath || clip.details.src;
  const assetId = 'probe-asset-' + id;
  clip.assetId = assetId;
  clip.details.nativePath = nativePath;
  fixture.mediaAssets.push({id:assetId, name:path.win32.basename(nativePath),
    kind:clip.type, nativePath, storageMode:'linked', duration:clip.sourceDuration});
}
const formats = process.env.OCTAVIUS_PROBE_FORMATS
  ? JSON.parse(fs.readFileSync(process.env.OCTAVIUS_PROBE_FORMATS, 'utf8')) : null;
if (formats) {
  const template=fixture.clips['qual-video'];
  const track=fixture.tracks[template.trackId];
  delete fixture.clips['qual-video'];
  track.clipIds=[];
  let start=0;
  for(const [i,f] of formats.entries()) {
    const id='qual-format-'+i;
    const clip=structuredClone(template);
    clip.id=id; clip.name=path.basename(f.path);
    clip.display={from:start,to:start+f.durationMs};
    clip.trim={from:0,to:f.durationMs};
    clip.sourceDuration=f.durationMs/1000;
    clip.sourceFps=f.fps;
    clip.details.src=path.resolve(f.path);
    clip.details.nativePath=path.resolve(f.path);
    // Model a normal linked-video import so the project-scoped resolver can
    // open the external fixture without relaxing project isolation.
    const assetId='format-asset-'+i;
    clip.assetId=assetId;
    fixture.mediaAssets.push({id:assetId,name:path.basename(f.path),kind:'video',
      nativePath:path.resolve(f.path),storageMode:'linked',duration:f.durationMs/1000,
      fps:f.fps,width:640,height:360});
    fixture.clips[id]=clip; track.clipIds.push(id);
    start+=f.durationMs;
  }
  for(const seq of Object.values(fixture.sequences)) seq.duration=start;
  fixture.ui.markOut=start;
}
const sleep = ms => new Promise(r => setTimeout(r, ms));
const record = (phase, data) => fs.appendFileSync(path.join(output, 'probe.jsonl'), JSON.stringify({ at: new Date().toISOString(), phase, ...data })+'\n');
async function port() {
  const server = net.createServer();
  await new Promise(r => server.listen(0, '127.0.0.1', r));
  const n = server.address().port;
  await new Promise(r => server.close(r));
  return n;
}
async function connect(n, child) {
  for (let i=0; i<180 && child.exitCode === null; i++) {
    try {
      const pages = (await (await fetch(`http://127.0.0.1:${n}/json`)).json()).filter(t => t.type === 'page' && t.webSocketDebuggerUrl && /localhost:3001|tauri\.localhost|^tauri:\/\//.test(t.url));
      if (pages.length === 1) {
        const ws = new WebSocket(pages[0].webSocketDebuggerUrl);
        await new Promise((r,j) => { ws.onopen=r; ws.onerror=j; });
        let id=0; const pending=new Map();
        ws.onmessage=({data}) => { const msg=JSON.parse(data); const p=pending.get(msg.id); if(p){pending.delete(msg.id); clearTimeout(p.timer); msg.error ? p.reject(Error(JSON.stringify(msg.error))) : p.resolve(msg.result); } };
        const send=(method,params)=>new Promise((resolve,reject)=>{const key=++id; const timer=setTimeout(()=>{pending.delete(key);reject(Error(method+' timeout'));},15000);pending.set(key,{resolve,reject,timer});ws.send(JSON.stringify({id:key,method,params}));});
        const evaluate=async expression=>{const result=await send('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(result.exceptionDetails)throw Error(JSON.stringify(result.exceptionDetails));return result.result.value;};
        const invoke=(command,payload={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)},${JSON.stringify(payload)})`);
        return {ws,send,evaluate,invoke};
      }
    } catch {}
    await sleep(1000);
  }
  throw Error('Desktop page unavailable');
}
async function launch(phase, seed) {
  const n=await port();
  const log=fs.openSync(path.join(output, phase+'-app.log'),'w');
  const env={...process.env, APPDATA:path.join(profile,'roaming'), LOCALAPPDATA:path.join(profile,'local'),
    WEBVIEW2_USER_DATA_FOLDER:path.join(profile,'webview'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:`--remote-debugging-port=${n}`,
    OCTAVIUS_NATIVE_PREVIEW_SURFACE:'1', OCTAVIUS_PREVIEW_DIAGNOSTICS:'1', OCTAVIUS_AUDIO_DIAGNOSTICS:'1',
    OCTAVIUS_AUDIO_STAGE_TRACE:'1', OCTAVIUS_PREVIEW_DIAGNOSTIC_DIR:output, OCTAVIUS_PIPELINE_TRACE:'1',
    OCTAVIUS_PIPELINE_TRACE_DIR:output, OCTAVIUS_GSTREAMER_RUNTIME:runtime,
    PATH:path.join(runtime,'bin')+';'+process.env.PATH};
  if(process.env.OCTAVIUS_PROBE_DEVICE_TRACE === '1') {
    env.OCTAVIUS_SEEK_DEVICE_TRACE='1';
    env.OCTAVIUS_SEEK_DEVICE_TRACE_PATH=path.join(output,phase+'-device');
  }
  delete env.OCTAVIUS_LIVE_AUDIO_READER;
  const child=spawn(exe,[],{env,stdio:['ignore',log,log],windowsHide:true});
  let sampler;
  let loopback, stopFile;
  let threadSampler;
  if(process.env.OCTAVIUS_PROBE_THREADS === '1') {
    const threadLog=fs.openSync(path.join(output,phase+'-threads.log'),'w');
    threadSampler=spawn('python',[path.join(dir,'sample-threads.py'),String(child.pid),
      path.join(output,phase+'-threads.jsonl')],{stdio:['ignore',threadLog,threadLog],windowsHide:true});
    fs.closeSync(threadLog);
  }
  if(process.env.OCTAVIUS_PROBE_RESOURCES === '1') {
    const samplerLog=fs.openSync(path.join(output,phase+'-resources.log'),'w');
    sampler=spawn('python',[path.resolve(dir,'../../tools/measure_process_tree.py'),'--pid',String(child.pid),
      '--seconds','100','--interval-ms','1000','--output',path.join(output,phase+'-resources.jsonl')],
      {stdio:['ignore',samplerLog,samplerLog],windowsHide:true});
    fs.closeSync(samplerLog);
  }
  let client;
  try {
    client=await connect(n,child);
    let pageReady=false, lastPage;
    for(let i=0;i<90;i++) {
      try {
        lastPage=await client.evaluate(`(() => { let storage=false; try { storage=!!window.localStorage; } catch {} return {storage, ready:document.readyState, href:location.href, tauri:!!window.__TAURI_INTERNALS__}; })()`);
        if(lastPage.storage && lastPage.tauri && lastPage.ready==='complete') {pageReady=true;break;}
      } catch(error) {lastPage=String(error);}
      await sleep(1000);
    }
    if(!pageReady) throw Error('Desktop page not ready: '+JSON.stringify(lastPage));
    if(seed){
      await client.evaluate(`localStorage.setItem('acs_project_v1',${JSON.stringify(JSON.stringify(fixture))})`);
      await client.send('Page.reload');
    }
    let ready=false;
    for(let i=0;i<90;i++){
      try { const d=await client.invoke('octavius_preview_diagnostics'); if(d.nativeClipCount===Object.keys(fixture.clips).length){ready=true;record(phase,{event:'project_ready',diagnostics:d});break;} } catch {}
      await sleep(1000);
    }
    if(!ready) throw Error('Project did not restore');
    const sample=async event=>{const [surface,presentation,transport,prep,audio]=await Promise.all([
      client.invoke('octavius_preview_surface_status'),client.invoke('octavius_preview_presentation_status'),client.invoke('octavius_playback_get_transport'),
      client.invoke('octavius_audio_session_prep_stats'),client.invoke('octavius_audio_session_stats')]);
      record(phase,{event,surface,presentation,transport,prep,audio});};
    for(let i=0;i<5;i++){await sample('before_interaction');await sleep(1000);}
    try {
      const pixels=await client.evaluate(`(async()=>{try {
        const f=await window.__TAURI_INTERNALS__.invoke('octavius_preview_readback');
        const b=atob(f.rgba_base64); let sum=0,n=0;
        for(let i=0;i+3<b.length;i+=4*97){sum+=b.charCodeAt(i)+b.charCodeAt(i+1)+b.charCodeAt(i+2);n++;}
        return {frameIndex:f.frame_index,revision:f.revision,meanRgb:n?sum/(3*n):0};
      } catch(e){return {error:String(e)};} })()`);
      record(phase,{event:'before_interaction_pixels',pixels});
    } catch(e){record(phase,{event:'pixel_error',error:String(e)});}

    await client.invoke('octavius_playback_seek',{timeMs:1000,origin:'probe-first-operation'});
    for(let i=0;i<3;i++){await sample('after_first_seek');await sleep(1000);}
    if(process.env.OCTAVIUS_PROBE_UI === '1' || process.env.OCTAVIUS_PROBE_LOOPBACK === '1') {
      const readyFile=path.join(output,phase+'-loopback.ready');
      stopFile=path.join(output,phase+'-loopback.stop');
      const log=fs.openSync(path.join(output,phase+'-loopback.log'),'w');
      loopback=spawn('python',[path.resolve(dir,'../../tools/measure_wasapi_loopback.py'),
        '--output',path.join(output,phase+'-loopback.jsonl'),'--seconds','45',
        '--ready-file',readyFile,'--stop-file',stopFile],{stdio:['ignore',log,log],windowsHide:true});
      fs.closeSync(log);
      for(let i=0;i<100 && !fs.existsSync(readyFile) && loopback.exitCode===null;i++) await sleep(100);
      if(!fs.existsSync(readyFile)) throw Error('Loopback capture did not start');
    }
    if(process.env.OCTAVIUS_PROBE_UI === '1') {
      await client.evaluate('document.activeElement?.blur()');
      await client.send('Input.dispatchKeyEvent',{type:'keyDown',key:' ',code:'Space',windowsVirtualKeyCode:32});
      await client.send('Input.dispatchKeyEvent',{type:'keyUp',key:' ',code:'Space',windowsVirtualKeyCode:32});
    } else {
      await client.invoke('octavius_playback_play');
    }
    for(let i=0;i<8;i++){await sample('continuous');await sleep(1000);}
    if(process.env.OCTAVIUS_PROBE_UI === '1') {
      const rects=await client.evaluate(`Array.from(document.querySelectorAll('canvas,[data-timeline-seek-surface]')).map(e=>{const r=e.getBoundingClientRect();return {tag:e.tagName,cls:e.className,seek:e.hasAttribute('data-timeline-seek-surface'),x:r.x,y:r.y,w:r.width,h:r.height}}).filter(r=>r.w>20&&r.h>4)`);
      record(phase,{event:'ui_rects',rects});
      const ruler=rects.find(r=>r.tag==='CANVAS' && r.h>=8 && r.h<=60 && r.w>200 && r.y>0);
      if(!ruler) throw Error('No visible ruler canvas');
      const x=ruler.x+10, y=ruler.y+ruler.h/2;
      const mouse=(type,px,button,buttons)=>client.send('Input.dispatchMouseEvent',{type,x:px,y,button,buttons,clickCount:1});
      await mouse('mousePressed',x,'left',1);
      for(let i=1;i<=24;i++){await mouse('mouseMoved',x+75*i/24,'left',1);await sleep(16);}
      await mouse('mouseReleased',x+75,'left',0);
      await sample('ui_drag_release');
      for(let i=0;i<5;i++){await sleep(500);await sample('ui_drag_recovery');}
    }
    if(loopback) {
      fs.writeFileSync(stopFile,'');
      for(let i=0;i<100 && loopback.exitCode===null;i++) await sleep(100);
      record(phase,{event:'loopback_stopped',exitCode:loopback.exitCode});
    }
    await client.invoke('octavius_playback_pause');
    if(formats) {
      let start=0;
      for(const f of formats) {
        for(const timeMs of [start+Math.min(1000,f.durationMs/4),start+f.durationMs/2]) {
          const t=performance.now();
          try {
            const image=await client.invoke('octavius_render_frame',{timeMs,width:960,height:540,reason:'manual'});
            record(phase,{event:'format_render',file:path.basename(f.path),timeMs,
              elapsedMs:Math.round(performance.now()-t),nativePresented:image.native_presented,
              skippedSources:image.skipped_sources});
          } catch(error) {
            record(phase,{event:'format_render_error',file:path.basename(f.path),timeMs,
              elapsedMs:Math.round(performance.now()-t),error:String(error)});
          }
        }
        start+=f.durationMs;
      }
    }
  } finally {
    if(loopback && loopback.exitCode===null) {
      if(stopFile) fs.writeFileSync(stopFile,'');
      for(let i=0;i<100 && loopback.exitCode===null;i++) await sleep(100);
      if(loopback.exitCode===null) loopback.kill();
    }
    client?.ws.close();
    if(child.pid && child.exitCode===null) {
      try { execFileSync('taskkill',['/PID',String(child.pid),'/T','/F'],{stdio:'ignore',windowsHide:true}); } catch {}
    }
    fs.closeSync(log);
    if(sampler && sampler.exitCode===null) sampler.kill();
    if(threadSampler && threadSampler.exitCode===null) threadSampler.kill();
    await sleep(2000);
  }
}
try {
  record('setup',{profile,exe,runtime,reader:'legacy',instrumented:true});
  await launch('seed',true);
  await launch('reopen',false);
} finally {
  try {
    const resolved=fs.realpathSync(profile), temp=fs.realpathSync(os.tmpdir());
    if(path.dirname(resolved)!==temp || !path.basename(resolved).startsWith('octavius-playback-probe-')) throw Error('Unexpected profile path');
    fs.rmSync(resolved,{recursive:true,force:true,maxRetries:5,retryDelay:500});
  }
  catch(error) { console.warn('Could not remove temporary probe profile:',String(error)); }
}
