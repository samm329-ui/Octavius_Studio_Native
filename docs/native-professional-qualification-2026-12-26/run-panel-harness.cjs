const fs = require('node:fs'), path = require('node:path'), http = require('node:http');
const { spawn, execFileSync } = require('node:child_process');
const readline = require('node:readline');
const [native, bundle, work, edge] = process.argv.slice(2);
const sleep = ms => new Promise(r => setTimeout(r,ms));
const tauri = !!process.env.OCTAVIUS_PANEL_TAURI;
const child = spawn(native, tauri
  ? ['--exact','tests::fenced_ipc_audit::fenced_ui_server','--ignored','--nocapture','--test-threads=1']
  : [path.join(work,'project.octavius')], {
    windowsHide:true, stdio:['pipe','pipe','pipe'],
    env: {...process.env, OCTAVIUS_AUDIT_PROJECT_PATH:path.join(work,'project.octavius')}
  });
let waiting = [], current, browser, socket, server;
const initial = new Promise(resolve => waiting.push(resolve));
readline.createInterface({input:child.stdout}).on('line', line => {
  if (tauri) {
    const marker='OCTAVIUS_AUDIT_JSON ';
    const index=line.indexOf(marker);
    if(index<0) return;
    line=line.slice(index+marker.length);
  }
  try { current=JSON.parse(line); waiting.shift()?.(current); }
  catch (e) { console.error('native output',line.slice(0,200),e); }
});
child.stderr.on('data', b => process.stderr.write(b));
function command(value) {
  return new Promise(resolve => { waiting.push(resolve); child.stdin.write(JSON.stringify(value)+'\n'); });
}
async function main() {
  await initial;
  server=http.createServer(async (req,res) => {
    try {
      if (req.url==='/state') { res.setHeader('Content-Type','application/json'); return res.end(JSON.stringify(current)); }
      if (req.url==='/export-check' && req.method==='POST' && process.env.OCTAVIUS_EXPORT_PROBE) {
        let body=''; for await (const chunk of req) body+=chunk;
        const result=execFileSync(process.env.OCTAVIUS_EXPORT_PROBE,[],{input:body,encoding:'utf8',windowsHide:true});
        res.setHeader('Content-Type','application/json'); return res.end(result);
      }
      if ((req.url==='/command' || req.url==='/invoke') && req.method==='POST') {
        let body=''; for await (const chunk of req) body+=chunk;
        const result=await command(JSON.parse(body));
        res.setHeader('Content-Type','application/json'); return res.end(JSON.stringify(result));
      }
      if (req.url==='/bundle.js') { res.setHeader('Content-Type','text/javascript'); return fs.createReadStream(bundle).pipe(res); }
      res.setHeader('Content-Type','text/html');
      res.end('<!doctype html><html><body><div id="root"></div><script src="/bundle.js"></script></body></html>');
    } catch(e) { res.statusCode=500; res.end(String(e)); }
  });
  await new Promise(r=>server.listen(0,'127.0.0.1',r));
  const profile=path.join(work,'edge-profile');
  browser=spawn(edge,['--headless=new','--disable-gpu','--disable-extensions','--no-first-run',
    '--disable-background-networking','--remote-debugging-port=0','--user-data-dir='+profile,'about:blank'],
    {windowsHide:true,stdio:'ignore'});
  const portFile=path.join(profile,'DevToolsActivePort');
  for (let i=0; !fs.existsSync(portFile) && i<150; i++) await sleep(100);
  const port=fs.readFileSync(portFile,'utf8').split(/\r?\n/)[0];
  const pages=await (await fetch('http://127.0.0.1:'+port+'/json/list')).json();
  socket=new WebSocket(pages.find(p=>p.type==='page').webSocketDebuggerUrl);
  await new Promise((resolve,reject)=>{socket.onopen=resolve;socket.onerror=reject;});
  let seq=0, pending=new Map();
  socket.onmessage=e=>{const m=JSON.parse(e.data);
    if((process.env.OCTAVIUS_PANEL_LAB || process.env.OCTAVIUS_TRACK_HISTORY) && m.method==='Runtime.consoleAPICalled' && m.params.type==='error')
      console.error('lab browser console',m.params.args.map(a=>a.value??a.description).join(' '));
    if(m.method==='Runtime.exceptionThrown') console.error('browser exception',m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
    if(m.id && pending.has(m.id)) {
    const [resolve,reject]=pending.get(m.id); pending.delete(m.id); m.error?reject(m.error):resolve(m.result);
  }};
  const cdp=(method,params={})=>new Promise((resolve,reject)=>{
    const id=++seq; pending.set(id,[resolve,reject]); socket.send(JSON.stringify({id,method,params}));
  });
  const evaluate=async expression=>(await cdp('Runtime.evaluate',{expression,returnByValue:true})).result.value;
  await cdp('Page.enable'); await cdp('Runtime.enable');
  await cdp('Page.navigate',{url:'http://127.0.0.1:'+server.address().port+'/'+(process.env.OCTAVIUS_LAB_FAIL?'?labFail=1':process.env.OCTAVIUS_LAB_RACE?'?labRace=1':process.env.OCTAVIUS_LAB_TRIM_RACE?'?labTrimRace=1':process.env.OCTAVIUS_LAB_SWITCH_RACE?'?labSwitchRace=1':'')});
  if(process.env.OCTAVIUS_PANEL_TIMELINE) {
    for(let i=0;i<150 && !await evaluate('!!window.__timelineAudit && !!document.querySelector(".clip")');i++) await sleep(100);
    const initial=await evaluate(`(()=>{const a=window.__timelineAudit?.();return {pixelsPerMs:a?.pixelsPerMs,
      clips:a?.local?.clips,buttons:[...document.querySelectorAll('button')].map(e=>e.getAttribute('aria-label')||e.title).filter(Boolean).slice(0,35),
      dom:[...document.querySelectorAll('.clip')].map(e=>({text:e.textContent,rect:e.getBoundingClientRect().toJSON()})),
      timeline:document.querySelector('[data-timeline]')?.getBoundingClientRect().toJSON()}})()`);
    console.log('timeline_initial',JSON.stringify(initial));
    if(!initial?.dom?.length) throw Error('Timeline did not mount');
    if(process.env.OCTAVIUS_TIMELINE_INSPECT) return;
    const run=async expression=>{
      const response=await cdp('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});
      if(response.exceptionDetails) throw Error(response.exceptionDetails.exception?.description || response.exceptionDetails.text);
      return response.result.value;
    };
    await run(`window.__timelineGesture=async (id,dx,cancel)=>{
      const wait=ms=>new Promise(r=>setTimeout(r,ms));
      const audit=window.__timelineAudit(), clip=audit.local.clips[id];
      const e=[...document.querySelectorAll('.clip')].find(e=>Math.abs(parseFloat(e.style.left)-clip.display.from*audit.pixelsPerMs)<0.5);
      if(!e)throw Error('clip missing '+id);
      const r=e.getBoundingClientRect(), x=r.left+r.width/2, y=r.top+18;
      e.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,button:0,buttons:1,clientX:x,clientY:y}));
      await wait(80);
      window.dispatchEvent(new MouseEvent('mousemove',{bubbles:true,buttons:1,clientX:x+dx,clientY:y}));
      await wait(120);
      const preview=window.__timelineAudit().local.clips[id].display;
      const previewTransition=window.__timelineAudit().local.transitions?.tr1;
      if(cancel)window.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'Escape'}));
      else window.dispatchEvent(new MouseEvent('mouseup',{bubbles:true,button:0,clientX:x+dx,clientY:y}));
      await wait(300);
      return {preview,previewTransition,local:window.__timelineAudit().local.clips[id]?.display};
    }`);
    const toggle=async label=>{
      const result=await run(`(()=>{const b=document.querySelector('[aria-label="${label}"]');if(!b)return false;b.click();return true})()`);
      if(!result)throw Error('Missing snap toggle '+label);
      await sleep(100);
    };
    for(let i=0;i<6;i++){
      if(!await run(`(()=>{const b=document.querySelector('button[title="Zoom In"]');if(!b)return false;b.click();return true})()`))
        throw Error('Missing Zoom In button');
      await sleep(70);
    }
    for(let i=0;i<100 && !await run('Math.abs(window.__timelineAudit().native.project.ui.zoom-window.__timelineAudit().local.ui.zoom)<0.00001');i++) await sleep(50);
    const zoomBefore=await run('({local:window.__timelineAudit().local.ui.zoom,native:window.__timelineAudit().native.project.ui.zoom,ppm:window.__timelineAudit().pixelsPerMs})');
    const initialProject=await run('window.__timelineAudit().native.project');
    const dx=Math.round(3950*zoomBefore.ppm);
    await toggle('Snap Enabled');
    const cancelled=await run(`window.__timelineGesture("a",${dx},true)`);
    const zoomAfterCancel=await run('window.__timelineAudit().pixelsPerMs');
    await toggle('Snap Disabled');
    const committed=await run(`window.__timelineGesture("a",${Math.round(3950*zoomAfterCancel)},false)`);
    let state;
    for(let i=0;i<100;i++){
      state=await run(`(()=>{const a=window.__timelineAudit();return {local:a.local.clips.a?.display,
        native:a.native.project.clips.a?.display,reopened:a.native.reopenedClips?.a?.display,
        commands:a.commands.map(c=>({invoke:c.invoke,type:c.type,batch:c.batch,applied:c.applied})),
        fence:a.native.fence}})()`);
      if(state?.native?.from===4000 && state?.reopened?.from===4000)break;
      await sleep(100);
    }
    console.log('timeline_gestures',JSON.stringify({zoomBefore,cancelled,zoomAfterCancel,committed,state}));
    if(Math.abs(cancelled.preview.from-dx/zoomBefore.ppm)>0.01 || cancelled.local.from!==0 ||
       !committed.previewTransition || committed.previewTransition.outgoingClipId!=='a' ||
       committed.preview.from!==4000 || state?.local?.from!==4000 ||
       state?.native?.from!==4000 || state?.reopened?.from!==4000)
      throw Error('Timeline gesture boundaries differ from expected');
    if(process.env.OCTAVIUS_SCENE_PROBE) {
      const project=await run('window.__timelineAudit().native.project');
      const reopened=await run('window.__timelineAudit().native.reopenedClips');
      const scene=p=>JSON.parse(execFileSync(process.env.OCTAVIUS_SCENE_PROBE,[],{
        input:JSON.stringify(p),encoding:'utf8',windowsHide:true}));
      const before=scene(initialProject), after=scene(project), loaded=scene({...project,clips:reopened});
      const withoutTransition=scene({...project,transitions:{}});
      const withSource=scene({...project,clips:{...project.clips,b:{...project.clips.b,
        details:{src:'audit://synthetic-video-b'}}}});
      console.log('timeline_scene',JSON.stringify({before,after,loaded,transitions:project.transitions,withoutTransition,withSource}));
      if(JSON.stringify(after)!==JSON.stringify(loaded) ||
         !before[0].clips.some(c=>c.id==='a') || after[0].clips.some(c=>c.id==='a') ||
         !after[2].clips.some(c=>c.id==='a' && c.sourceMs===500))
        throw Error('Evaluated scene did not follow the moved clip');
      if(!project.transitions?.tr1 || !after[4].clips.some(c=>c.id==='b' && c.opacity>0) ||
         withoutTransition[4].clips.some(c=>c.id==='b') ||
         !withSource[4].clips.some(c=>c.id==='b' && c.sourceMs!==null))
        throw Error('Retained transition behavior was not reproduced');
    }
    const undo=await run('window.__timelineHistory(false)');
    const undone=await run('({local:window.__timelineAudit().local.clips.a?.display,native:window.__timelineAudit().native.project.clips.a?.display,reopened:window.__timelineAudit().native.reopenedClips?.a?.display})');
    const redo=await run('window.__timelineHistory(true)');
    const redone=await run('({local:window.__timelineAudit().local.clips.a?.display,native:window.__timelineAudit().native.project.clips.a?.display,reopened:window.__timelineAudit().native.reopenedClips?.a?.display})');
    console.log('timeline_history',JSON.stringify({undo,undone,redo,redone}));
    if(!undo || !redo || Object.values(undone).some(v=>v.from!==0) ||
       Object.values(redone).some(v=>v.from!==4000))throw Error('Timeline history boundaries differ');
    await run(`window.__timelineTrim=async (id,edge,dx,cancel)=>{
      const wait=ms=>new Promise(r=>setTimeout(r,ms));
      const audit=window.__timelineAudit(), clip=audit.local.clips[id];
      const e=[...document.querySelectorAll('.clip')].find(e=>Math.abs(parseFloat(e.style.left)-clip.display.from*audit.pixelsPerMs)<0.5);
      const handles=e?.querySelectorAll('[title^="Drag to trim"]');
      const h=handles?.[edge==='left'?0:1];
      if(!h)throw Error('trim handle missing');
      const x=e.getBoundingClientRect().left+(edge==='left'?0:parseFloat(e.style.width)), y=e.getBoundingClientRect().top+18;
      h.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,button:0,buttons:1,clientX:x,clientY:y}));
      await wait(50);
      window.dispatchEvent(new MouseEvent('mousemove',{bubbles:true,buttons:1,clientX:x+dx,clientY:y}));
      await wait(120);
      const preview=window.__timelineAudit().local.clips[id];
      if(cancel)window.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'Escape'}));
      else window.dispatchEvent(new MouseEvent('mouseup',{bubbles:true,button:0,clientX:x+dx,clientY:y}));
      await wait(300);
      return {preview:{display:preview.display,trim:preview.trim},local:window.__timelineAudit().local.clips[id]};
    }`);
    const trimDx=-Math.round(500*zoomBefore.ppm);
    const trimCancel=await run(`window.__timelineTrim("b","right",${trimDx},true)`);
    const trimCommit=await run(`window.__timelineTrim("b","right",${trimDx},false)`);
    let trimState;
    for(let i=0;i<100;i++){
      trimState=await run('({local:window.__timelineAudit().local.clips.b,native:window.__timelineAudit().native.project.clips.b,reopened:window.__timelineAudit().native.reopenedClips?.b})');
      if(trimState?.native?.trim.to===3500)break;
      await sleep(100);
    }
    console.log('timeline_trim',JSON.stringify({trimCancel:{preview:trimCancel.preview,local:trimCancel.local.display},
      trimCommit:{preview:trimCommit.preview,local:trimCommit.local.display},
      state:Object.fromEntries(Object.entries(trimState).map(([k,v])=>[k,{display:v?.display,trim:v?.trim}]))}));
    if(trimCancel.local.trim.to!==4000 || trimCommit.preview.trim.to!==3500 ||
       Object.values(trimState).some(v=>v?.display.to!==4000 || v?.trim.to!==3500))
      throw Error('Timeline trim boundaries differ');
    const trimAligned=await run(`window.__timelineTrim("b","right",${trimDx},false)`);
    let aligned;
    for(let i=0;i<100;i++){
      aligned=await run('({local:window.__timelineAudit().local.clips.b,native:window.__timelineAudit().native.project.clips.b,reopened:window.__timelineAudit().native.reopenedClips?.b})');
      if(aligned?.native?.display.to===3500)break;
      await sleep(100);
    }
    console.log('timeline_trim_aligned',JSON.stringify({preview:trimAligned.preview,
      state:Object.fromEntries(Object.entries(aligned).map(([k,v])=>[k,{display:v?.display,trim:v?.trim}]))}));
    if(Object.values(aligned).some(v=>v?.display.to!==3500 || v?.trim.to!==3000))
      throw Error('Aligned trim boundaries differ');
    await run('window.__timelineStopTransport=window.__timelineInstallTransport()');
    const seek=await run(`(async()=>{
      const canvas=document.querySelector('canvas[style*="touch-action"]');
      if(!canvas)throw Error('ruler canvas missing');
      const left=canvas.getBoundingClientRect().left, ppm=window.__timelineAudit().pixelsPerMs;
      const scroll=document.querySelector('[data-timeline]').scrollLeft;
      const x1=Math.round(left+1000*ppm), x2=Math.round(left+2500*ppm);
      const send=(type,x)=>canvas.dispatchEvent(new PointerEvent(type,{
        bubbles:true,pointerId:1,pointerType:'mouse',button:0,clientX:x,clientY:20}));
      send('pointerdown',x1); send('pointermove',x2); send('pointerup',x2);
      await new Promise(r=>setTimeout(r,400));
      const a=window.__timelineAudit();
      return {scroll,expected:(x2-left+scroll)/ppm,local:a.local.ui.playheadTime,
        native:a.native.project.ui.playheadTime,
        seeks:a.commands.filter(c=>c.invoke==='octavius_playback_seek').map(c=>({timeMs:c.timeMs,origin:c.origin}))};
    })()`);
    console.log('timeline_ruler_seek',JSON.stringify(seek));
    await run('window.__timelineStopTransport()');
    if(Math.abs(seek.local-seek.expected)>0.01 || Math.abs(seek.native-seek.expected)>0.01 ||
       seek.seeks.at(-1)?.origin!=='rulerDrag' ||
       Math.abs(seek.seeks.at(-1).timeMs-seek.expected)>0.01)
      throw Error('Ruler release did not preserve the final seek');
    const markerState=async()=>{
      const live=await run('({local:window.__timelineAudit().local.timelineMarkers,native:window.__timelineAudit().native.project.timelineMarkers})');
      const saved=JSON.parse(fs.readFileSync(process.env.OCTAVIUS_AUDIT_PROJECT_PATH,'utf8'));
      return {...live,saved:(saved.project??saved).timelineMarkers};
    };
    await run(`document.querySelector('[aria-label="Add Marker"]').click()`);
    let markers;
    for(let i=0;i<100;i++){markers=await markerState();if(markers.native?.length)break;await sleep(50);}
    console.log('timeline_marker_create',JSON.stringify({markers,seek:seek.local,
      commands:await run('window.__timelineAudit().commands.slice(-8)')}));
    if(markers.native?.length!==1 || markers.local?.[0]?.timeMs!==seek.local ||
       markers.saved?.[0]?.id!==markers.native[0].id)throw Error('Marker creation did not persist');
    const markerId=markers.native[0].id;
    await run(`window.__timelineMarkerDrag=async (id,dx,waitForFrame)=>{
      const pin=document.getElementById('grad-'+id)?.closest('svg')?.parentElement;
      if(!pin)throw Error('marker pin missing');
      const x=100,y=20;
      pin.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,button:0,buttons:1,clientX:x,clientY:y}));
      window.dispatchEvent(new MouseEvent('mousemove',{bubbles:true,buttons:1,clientX:x+dx,clientY:y}));
      if(waitForFrame)await new Promise(r=>setTimeout(r,100));
      window.dispatchEvent(new MouseEvent('mouseup',{bubbles:true,button:0,clientX:x+dx,clientY:y}));
      await new Promise(r=>setTimeout(r,300));
    }`);
    await run(`window.__timelineMarkerDrag(${JSON.stringify(markerId)},30,false)`);
    const quick=await markerState();
    await run(`window.__timelineMarkerDrag(${JSON.stringify(markerId)},30,true)`);
    let slow;
    for(let i=0;i<100;i++){slow=await markerState();if(slow.native?.[0]?.timeMs!==markers.native[0].timeMs)break;await sleep(50);}
    console.log('timeline_marker_drag',JSON.stringify({created:markers,quick,slow,expectedDelta:30/zoomBefore.ppm}));
    if(quick.native[0].timeMs!==markers.native[0].timeMs ||
       Math.abs(slow.native[0].timeMs-markers.native[0].timeMs-30/zoomBefore.ppm)>0.01 ||
       slow.saved[0].timeMs!==slow.native[0].timeMs)throw Error('Marker drag behavior differs');
    await run(`document.getElementById('grad-'+${JSON.stringify(markerId)}).closest('svg').parentElement.dispatchEvent(new MouseEvent('dblclick',{bubbles:true}))`);
    const focused=await run(`(()=>{const e=document.querySelector('input[placeholder="Enter marker label..."]');if(!e)return false;e.focus();e.select();return true})()`);
    if(!focused)throw Error('Marker editor did not open');
    await cdp('Input.insertText',{text:'Audit marker'});
    const notesFocused=await run(`(()=>{const e=document.querySelector('textarea[placeholder="Add notes..."]');if(!e)return false;e.focus();return true})()`);
    if(!notesFocused)throw Error('Marker notes field missing');
    await cdp('Input.insertText',{text:'Review this cut'});
    const colorChanged=await run(`(()=>{const e=document.querySelector('button[title="Red"]');if(!e)return false;e.click();return true})()`);
    if(!colorChanged)throw Error('Marker color control missing');
    await run(`[...document.querySelectorAll('button')].find(e=>e.textContent.trim()==='Save').click()`);
    let edited;
    for(let i=0;i<100;i++){edited=await markerState();if(edited.native?.[0]?.label==='Audit marker')break;await sleep(50);}
    console.log('timeline_marker_edit',JSON.stringify(edited));
    if(edited.local?.[0]?.label!=='Audit marker' || edited.native?.[0]?.label!=='Audit marker' ||
       edited.saved?.[0]?.label!=='Audit marker' || edited.saved[0].notes!=='Review this cut' ||
       edited.saved[0].color!=='color1')throw Error('Marker fields did not persist');
    await run(`document.getElementById('grad-'+${JSON.stringify(markerId)}).closest('svg').parentElement.dispatchEvent(new MouseEvent('dblclick',{bubbles:true}))`);
    await run(`(()=>{const e=document.querySelector('input[placeholder="Enter marker label..."]');e.focus();e.select();return true})()`);
    await cdp('Input.insertText',{text:'Discarded label'});
    await run(`[...document.querySelectorAll('button')].find(e=>e.textContent.trim()==='Cancel').click()`);
    const cancelledEdit=await markerState();
    if(cancelledEdit.saved[0].label!=='Audit marker')throw Error('Marker cancel changed the file');
    await run(`document.getElementById('grad-'+${JSON.stringify(markerId)}).closest('svg').parentElement.dispatchEvent(new MouseEvent('dblclick',{bubbles:true}))`);
    await run(`[...document.querySelectorAll('button')].find(e=>e.textContent.trim()==='Delete').click()`);
    let deleted;
    for(let i=0;i<100;i++){deleted=await markerState();if(deleted.native?.length===0)break;await sleep(50);}
    const markerUndo=await run('window.__timelineHistory(false)');
    let restored;
    for(let i=0;i<100;i++){restored=await markerState();if(restored.native?.[0]?.id===markerId)break;await sleep(50);}
    console.log('timeline_marker_history',JSON.stringify({deleted,markerUndo,restored}));
    if(deleted.native?.length!==0 || deleted.saved?.length!==0 || !markerUndo ||
       restored.native?.[0]?.id!==markerId || restored.saved?.[0]?.label!=='Audit marker')
      throw Error('Marker deletion or undo did not persist');
    return;
  }
  if(process.env.OCTAVIUS_PANEL_LAB) {
    const read=async()=>{const raw=await evaluate(`document.getElementById('lab-evidence')?.textContent`);return raw?JSON.parse(raw):null;};
    let evidence;
    for(let i=0;i<150;i++){evidence=await read();if(evidence?.calls.some(c=>c.invoke==='octavius_audio_lab_process'))break;await sleep(100);}
    const clickText=async()=>{
      const target=await evaluate(`(()=>{const e=[...document.querySelectorAll('button')].find(e=>e.textContent.trim()==='Apply to Timeline'&&!e.disabled);if(!e)return false;e.click();return true})()`);
      if(!target)throw Error('Audio Lab Apply button unavailable');
    };
    await clickText(); await clickText();
    if(process.env.OCTAVIUS_LAB_RACE) {
      for(let i=0;i<100 && !await evaluate(`window.__labAudit.calls.some(c=>c.invoke==='octavius_audio_lab_apply')`);i++) await sleep(50);
      const changed=await evaluate(`(()=>{const e=document.querySelector('[role="switch"][title^="Effects on/off"]');if(!e)return false;e.click();return true})()`);
      if(!changed) throw Error('Audio Lab master switch unavailable');
      for(let i=0;i<100 && !await evaluate(`document.querySelector('[role="switch"][title^="Effects on/off"]')?.getAttribute('aria-checked')==='true'`);i++) await sleep(25);
      await evaluate(`window.__labAudit.releaseBake()`);
    }
    if(process.env.OCTAVIUS_LAB_TRIM_RACE) {
      for(let i=0;i<100 && !await evaluate(`window.__labAudit.calls.some(c=>c.invoke==='octavius_audio_lab_apply')`);i++) await sleep(50);
      const changed=(await cdp('Runtime.evaluate',{expression:`window.__labAudit.changeTrim()`,awaitPromise:true,returnByValue:true})).result.value;
      if(changed!==true) throw Error('Native trim edit failed during bake');
      await evaluate(`window.__labAudit.releaseBake()`);
    }
    if(process.env.OCTAVIUS_LAB_SWITCH_RACE) {
      for(let i=0;i<100 && !await evaluate(`window.__labAudit.calls.some(c=>c.invoke==='octavius_audio_lab_apply')`);i++) await sleep(50);
      const switched=await cdp('Runtime.evaluate',{expression:`window.__labAudit.switchProject()`,awaitPromise:true,returnByValue:true});
      if(switched.exceptionDetails) throw Error('Project switch failed '+JSON.stringify(switched.exceptionDetails));
      await evaluate(`window.__labAudit.releaseBake()`);
    }
    for(let i=0;i<150;i++){evidence=await read();
      if(process.env.OCTAVIUS_LAB_FAIL ? await evaluate(`[...document.querySelectorAll('button')].some(e=>e.textContent.includes('Applied ✓'))`) : evidence?.rpc?.receipt?.outcome==='committed' && evidence?.clip?.assetId==='baked')break;
      await sleep(100);}
    console.log('audio_lab_mounted_apply',JSON.stringify(evidence));
    if(process.env.OCTAVIUS_LAB_FAIL) {
      const applied=await evaluate(`[...document.querySelectorAll('button')].some(e=>e.textContent.includes('Applied ✓'))`);
      const actual=await evaluate(`({calls:window.__labAudit?.calls.map(c=>c.invoke),asset:window.__labAudit?.getNative().project.clips.voice.assetId,buttons:[...document.querySelectorAll('button')].map(e=>e.textContent.trim()).filter(t=>/Apply|Applied|Rendering/.test(t))})`);
      console.log('audio_lab_failure_state',JSON.stringify(actual));
      if(!applied || actual?.asset!=='original' || !actual?.calls.includes('octavius_dispatch_batch_fenced'))
        throw Error('Expected rejected batch with applied UI was not reproduced');
      console.log('audio_lab_rejected_batch_ui_applied',applied);
      return;
    }
    if(evidence?.rpc?.receipt?.outcome!=='committed' || evidence?.clip?.assetId!=='baked' ||
       JSON.stringify(evidence?.liveSourceMs)!==JSON.stringify(process.env.OCTAVIUS_LAB_SWITCH_RACE?[0,500,1500,1999]:process.env.OCTAVIUS_LAB_TRIM_RACE?[1500,2000,3000,3499]:[1000,1500,2500,2999]) ||
       JSON.stringify(evidence?.reopenedSourceMs)!==JSON.stringify(evidence.liveSourceMs))
      throw Error('Audio Lab mounted repoint result did not match');
    if(process.env.OCTAVIUS_LAB_EFFECTS) {
      const ids=effects=>effects.map(e=>e.id).sort().join(',');
      if(ids(evidence.initialEffects)!=='comp,eq,nr-off,reverb' || ids(evidence.clip.appliedEffects)!=='reverb' ||
         ids(evidence.reopened.appliedEffects)!=='reverb') throw Error('Expected effect removal not reproduced');
      console.log('audio_lab_effects_removed',JSON.stringify({before:evidence.initialEffects,after:evidence.clip.appliedEffects}));
    }
    if(process.env.OCTAVIUS_LAB_RACE) {
      const requested=evidence.calls.find(c=>c.invoke==='octavius_audio_lab_apply')?.args?.fxState?.master;
      const saved=evidence.reopened?.details?.audioLab?.state?.master;
      console.log('audio_lab_settings_race',JSON.stringify({requestedMaster:requested,savedMaster:saved}));
      if(requested!==false || saved!==true) throw Error('Expected stale bake settings mismatch not reproduced');
    }
    if(process.env.OCTAVIUS_LAB_TRIM_RACE) {
      const request=evidence.calls.find(c=>c.invoke==='octavius_audio_lab_apply')?.args;
      console.log('audio_lab_trim_race',JSON.stringify({requested:[request?.inMs,request?.outMs],finalTrim:evidence.reopened?.trim}));
      if(request?.inMs!==1000 || request?.outMs!==3000 || evidence.reopened?.trim?.from!==1500)
        throw Error('Expected stale source window was not reproduced');
    }
    if(process.env.OCTAVIUS_LAB_SWITCH_RACE) {
      console.log('audio_lab_switch_race',JSON.stringify({project:evidence.projectId,asset:evidence.reopened?.assetId}));
      if(evidence.projectId!=='incoming-project' || evidence.reopened?.assetId!=='baked')
        throw Error('Expected stale bake on incoming project was not reproduced');
    }
    return;
  }
  if(process.env.OCTAVIUS_PANEL_SOURCE) {
    if(process.env.OCTAVIUS_PANEL_SOURCE_EDIT) {
      const click=async selector=>{
        const point=await evaluate(`(()=>{const e=document.querySelector(${JSON.stringify(selector)});if(!e||e.disabled)return null;e.scrollIntoView({block:'center'});const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
        if(!point) throw Error('Missing source control '+selector);
        await cdp('Input.dispatchMouseEvent',{type:'mouseMoved',...point});
        await cdp('Input.dispatchMouseEvent',{type:'mousePressed',button:'left',clickCount:1,...point});
        await cdp('Input.dispatchMouseEvent',{type:'mouseReleased',button:'left',clickCount:1,...point});
      };
      const insert='button[title="Insert source selection at playhead (,)"]';
      for(let i=0;i<150 && !await evaluate(`!!document.getElementById('open-source-a')`);i++) await sleep(100);
      await click('#open-source-a');
      for(let i=0;i<150 && !await evaluate(`!!document.querySelector(${JSON.stringify(insert)}) && !document.querySelector(${JSON.stringify(insert)}).disabled`);i++) await sleep(100);
      const readSource=async()=>{
        const raw=await evaluate(`document.getElementById('source-evidence')?.textContent`);
        return raw ? JSON.parse(raw) : null;
      };
      const waitSource=async(label,predicate)=>{
        let evidence;
        for(let i=0;i<150;i++) {
          evidence=await readSource();
          if(predicate(evidence)) return evidence;
          await sleep(100);
        }
        throw Error(label+' timed out '+JSON.stringify(evidence));
      };
      if(process.env.OCTAVIUS_PANEL_SOURCE_SHORTCUT) {
        await evaluate(`(()=>{window.__sourceKeys=[];window.addEventListener('keydown',e=>{
          window.__sourceKeys.push({key:e.key,ctrl:e.ctrlKey,prevented:e.defaultPrevented,target:e.target.getAttribute('aria-label')});
        });document.querySelector('[aria-label="Source Monitor"]').focus();})()`);
        const before=await readSource();
        const key=async modifiers=>{
          const k={key:'i',code:'KeyI',windowsVirtualKeyCode:73,modifiers};
          await cdp('Input.dispatchKeyEvent',{type:'keyDown',...k});
          await cdp('Input.dispatchKeyEvent',{type:'keyUp',...k});
        };
        await key(2);
        const modified=await waitSource('modified source mark',e=>e?.range?.inMs===0 && e?.nativeReview?.inMs===0);
        const modifiedKeys=await evaluate('window.__sourceKeys');
        await evaluate('window.__sourceClearMarks()');
        await waitSource('clear source mark',e=>e?.range?.inMs==null);
        await key(0);
        const plain=await waitSource('plain source mark',e=>e?.range?.inMs===0);
        console.log('source_shortcut_ownership',JSON.stringify({before:before?.range,modified:modified.range,
          modifiedNative:modified.nativeReview,modifiedKeys,plain:plain.range,keys:await evaluate('window.__sourceKeys')}));
        if(before?.range?.inMs!=null || !modifiedKeys?.[0]?.prevented || !modifiedKeys[0].ctrl)
          throw Error('Modified shortcut behavior not reproduced');
        return;
      }
      if(process.env.OCTAVIUS_PANEL_SOURCE_RANGE) {
        const step=async()=>{
          await evaluate(`document.querySelector('[aria-label="Source Monitor"]').focus()`);
          const key={key:'ArrowRight',code:'ArrowRight',windowsVirtualKeyCode:39,modifiers:8};
          await cdp('Input.dispatchKeyEvent',{type:'keyDown',...key});
          await cdp('Input.dispatchKeyEvent',{type:'keyUp',...key});
        };
        await click('button[title="Mark In (I)"]');
        await waitSource('persist in',e=>e?.range?.inMs===0 && e?.nativeReview?.inMs===0 && e?.reopenedReview?.inMs===0);
        // Observe the mounted projection in-page so the mark occurs before
        // the next 250 ms status poll, even when the IPC adapter is slow.
        await evaluate(`(()=>{const node=document.getElementById('source-evidence');
          const observer=new MutationObserver(()=>{const e=JSON.parse(node.textContent);
            if(e.range?.positionMs===400){observer.disconnect();document.querySelector('button[title="Mark Out (O)"]').click();}});
          observer.observe(node,{childList:true,subtree:true,characterData:true});})()`);
        await step();
        await waitSource('persist out',e=>e?.range?.outMs===400 && e?.nativeReview?.outMs===400 && e?.reopenedReview?.outMs===400);
        const reset=await waitSource('paused clock reset',e=>e?.clockEvidence?.some((v,i,a)=>i>0 && v.invoke==='octavius_source_status' && v.positionMs===0 && a[i-1].invoke==='octavius_source_step_frame' && a[i-1].positionMs===400));
        await step();
        const marked=await waitSource('repeated step',e=>e?.clockEvidence?.filter(v=>v.invoke==='octavius_source_step_frame' && v.positionMs===400).length>=2);
        console.log('source_paused_clock_reset',JSON.stringify(reset.clockEvidence));
        console.log('source_range_marks',JSON.stringify(marked));
      }
      await click(insert);
      let result;
      for(let i=0;i<150;i++) {
        const raw=await evaluate(`document.getElementById('source-evidence')?.textContent`);
        if(raw) result=JSON.parse(raw);
        if(result?.commands?.includes('octavius_batch_end')) break;
        await sleep(100);
      }
      console.log('source_insert',JSON.stringify(result));
      const a=result?.local?.[0], b=result?.native?.[0], c=result?.reopened?.[0];
      if(result?.switchInjected) {
        if(result.error || !a || b || c || result.commands.includes('octavius_dispatch') ||
           !result.commands.includes('octavius_batch_end')) throw Error('Unsent insert not reproduced');
        return;
      }
      const range=process.env.OCTAVIUS_PANEL_SOURCE_RANGE;
      if(result?.error || !a || !b || !c || a.id!==b.id || b.id!==c.id ||
         b.type!=='audio' || b.trim?.from!==0 || b.trim?.to!==(range?400:1000) ||
         b.display?.from!==0 || b.display?.to!==(range?400:1000) ||
         !result.commands.includes('octavius_dispatch') || !result.commands.includes('octavius_batch_end'))
        throw Error('Source insert did not match native and reopened clip');
      if(range) {
        const priorId=b.id;
        const ends=result.commands.filter(c=>c==='octavius_batch_end').length;
        await click('button[title="Overwrite at playhead (.)"]');
        const replaced=await waitSource('overwrite batch exception',e=>
          e?.unhandled?.some(s=>s.includes('appliedEffects')) && e?.local?.length===1 &&
          e?.native?.length===1 && e?.reopened?.length===1 && e.local[0].id!==priorId &&
          e.native[0].id===priorId && e.reopened[0].id===priorId);
        if(replaced.commands.filter(c=>c==='octavius_batch_end').length!==ends ||
           replaced.commands.filter(c=>c==='octavius_batch_begin').length!==ends)
          throw Error('Unexpected native overwrite batch activity');
        console.log('source_range_overwrite_divergence',JSON.stringify(replaced));
      }
      return;
    }
    for(let i=0;i<150 && !await evaluate(`!!document.getElementById('run-source-race')`);i++) await sleep(100);
    await evaluate(`document.getElementById('run-source-race').click()`);
    let result;
    for(let i=0;i<150;i++) {
      const raw=await evaluate(`document.getElementById('source-evidence')?.textContent`);
      if(raw && raw!=='null') { result=JSON.parse(raw); break; }
      await sleep(100);
    }
    if(process.env.OCTAVIUS_PANEL_SOURCE_EDIT) {
      console.log('source_insert',JSON.stringify(result));
      const a=result?.local?.[0], b=result?.native?.[0], c=result?.reopened?.[0];
      if(result?.switchInjected) {
        if(result.error || !a || b || c || result.commands.includes('octavius_dispatch') ||
           !result.commands.includes('octavius_batch_end'))
          throw Error('Expected unsent native insert was not reproduced');
        return;
      }
      if(result?.error || !a || !b || !c || a.id!==b.id || b.id!==c.id ||
         b.type!=='audio' || b.trim?.from!==0 || b.trim?.to!==1000 ||
         b.display?.from!==0 || b.display?.to!==1000 ||
         !result.commands.includes('octavius_batch_end') || !result.commands.includes('octavius_dispatch'))
        throw Error('Source insert did not match native and reopened clip');
      return;
    }
    console.log('source_delayed_reply',JSON.stringify(result));
    if(result?.activeAssetId!=='asset-A' || result.nativeOwner!=='source-2' ||
       result.entries?.find(e=>e.assetId==='asset-A')?.sessionId!=='source-1')
      throw Error('Expected stale UI response divergence was not reproduced');
    return;
  }
  if(process.env.OCTAVIUS_PANEL_RELINK) {
    for(let i=0;i<150&&!await evaluate(`!!document.querySelector('#run-relink')`);i++) await sleep(100);
    await evaluate(`document.querySelector('#run-relink').click()`);
    let result;
    for(let i=0;i<300;i++) {
      const raw=await evaluate(`document.querySelector('#relink-evidence')?.textContent`);
      result=raw?JSON.parse(raw):null;
      if(result)break;
      await sleep(100);
    }
    console.log('relink_native_retry',JSON.stringify(result));
    if(!result || result.error || result.first.ok!==false || result.retry.ok!==false ||
       result.firstState.upload!==result.replacement || result.after.clip!==result.old ||
       result.after.reopened!==result.old || result.retry.reason!=='native-dispatch-rejected' ||
       result.sharedPathResult.ok!==true || result.sharedPathState.aUpload!==result.replacement ||
       result.sharedPathState.bUpload!==result.otherReplacement || result.sharedPathState.aClip!==result.old ||
       result.sharedPathState.aReopened!==result.old || result.sharedPathState.bClip!==result.replacement ||
       result.first.relinkedClips!==1)
      throw Error('Unexpected relink result');
    return;
  }
  if(process.env.OCTAVIUS_PANEL_PROJECT) {
    const read=async()=>{
      const raw=await evaluate(`document.getElementById('project-evidence')?.textContent`);
      return raw ? JSON.parse(raw) : null;
    };
    const wait=async(label,predicate)=>{
      let e;
      for(let i=0;i<150;i++) {
        e=await read();
        if(predicate(e)) return e;
        await sleep(100);
      }
      throw Error(label+' timed out '+JSON.stringify(e));
    };
    await wait('project assets',e=>e?.uploads?.includes('asset-A'));
    const point=await evaluate(`(()=>{const e=[...document.querySelectorAll('span')].find(e=>e.textContent==='asset-A');if(!e)return null;e.scrollIntoView({block:'center'});const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
    if(!point) throw Error('Asset A row missing');
    await cdp('Input.dispatchMouseEvent',{type:'mousePressed',button:'right',clickCount:1,...point});
    await cdp('Input.dispatchMouseEvent',{type:'mouseReleased',button:'right',clickCount:1,...point});
    const menu=await evaluate(`(()=>{const e=[...document.querySelectorAll('[role="menu"] button')].find(e=>e.textContent.trim()==='Add to timeline');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
    if(!menu) throw Error('Add to timeline menu missing');
    await cdp('Input.dispatchMouseEvent',{type:'mousePressed',button:'left',clickCount:1,...menu});
    await cdp('Input.dispatchMouseEvent',{type:'mouseReleased',button:'left',clickCount:1,...menu});
    const added=await wait('project add native',e=>e?.local?.length===1 && e?.native?.length===1 && e?.reopened?.length===1);
    console.log('project_add_timeline',JSON.stringify(added));
    if(added.local[0].id!==added.native[0].id || added.native[0].id!==added.reopened[0].id ||
       added.native[0].type!=='audio' || added.native[0].display?.to-added.native[0].display?.from!==1000)
      throw Error('Project panel insertion differs across stores');
    await wait('first preview ready',e=>e?.previewReady?.length===1);
    await evaluate(`window.__auditFailProjectAdd=true`);
    const second=await evaluate(`(()=>{const e=[...document.querySelectorAll('span')].find(e=>e.textContent==='asset-B');if(!e)return null;e.scrollIntoView({block:'center'});const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
    if(!second) throw Error('Asset B row missing');
    await cdp('Input.dispatchMouseEvent',{type:'mousePressed',button:'right',clickCount:1,...second});
    await cdp('Input.dispatchMouseEvent',{type:'mouseReleased',button:'right',clickCount:1,...second});
    const secondMenu=await evaluate(`(()=>{const e=[...document.querySelectorAll('[role="menu"] button')].find(e=>e.textContent.trim()==='Add to timeline');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
    if(!secondMenu) throw Error('Second add menu missing');
    await cdp('Input.dispatchMouseEvent',{type:'mousePressed',button:'left',clickCount:1,...secondMenu});
    await cdp('Input.dispatchMouseEvent',{type:'mouseReleased',button:'left',clickCount:1,...secondMenu});
    await wait('false preview ready',e=>e?.commands?.some(c=>c.injectedFailure) && e?.previewReady?.length===2);
    await sleep(1000);
    const failure=await read();
    if(failure.native.some(c=>c.assetId==='asset-B') || failure.reopened.some(c=>c.assetId==='asset-B') ||
       failure.native.some(c=>c.id===failure.previewReady[1].clipId))
      throw Error('Expected missing native clip after injected failure');
    console.log('project_add_failed_but_ready',JSON.stringify(failure));
    return;
  }
  if(process.env.OCTAVIUS_PANEL_TRACKS) {
    const read=async()=>{const raw=await evaluate(`document.getElementById('tracks-evidence')?.textContent`);return raw?JSON.parse(raw):null;};
    const wait=async(label,predicate)=>{
      let e; for(let i=0;i<150;i++){e=await read();if(e && predicate(e)){console.log(label,JSON.stringify(e));return e;}await sleep(100);}
      throw Error(label+' did not match '+JSON.stringify(e));
    };
    const track=(e,name,key)=>Object.values(e[key]??{}).find(t=>t.name===name);
    const clickTitle=async title=>{
      const ok=await evaluate(`(()=>{const e=[...document.querySelectorAll('button')].find(b=>b.title===${JSON.stringify(title)});if(!e)return false;e.click();return true})()`);
      if(!ok)throw Error('Missing '+title);
    };
    await wait('tracks initial',e=>track(e,'V1','native') && track(e,'A1','native'));
    for(const [title,name,field,value] of [
      ['Hide track','V1','hidden',true],['Show track','V1','hidden',false],
      ['Lock track','V1','locked',true],['Unlock track','V1','locked',false],
      ['Disable track audio','A1','hidden',true],['Enable track audio','A1','hidden',false],
      ['Mute track','A1','muted',true],['Unmute track','A1','muted',false],
      ['Solo track','A1','solo',true],['Unsolo track','A1','solo',false]]) {
      await clickTitle(title);
      await wait('track '+title,e=>(track(e,name,'native')?.[field]??false)===value &&
        (track(e,name,'reopened')?.[field]??false)===value &&
        e.commands.some(c=>c.type==='UPDATE_TRACK' && c.payload?.[field]===value) &&
        (field!=='hidden' || name!=='V1' || e.visible.some(c=>c.id==='a')===!value));
    }
    if(process.env.OCTAVIUS_TRACK_HISTORY) {
      const initial=await read();
      const a=track(initial,'A1','native');
      const second={...a,id:'audit-a2',name:'A2',order:2,clipIds:[],hidden:true,pairedTrackId:undefined};
      await evaluate(`void window.__auditTrackCommand(${JSON.stringify({type:'ADD_TRACK',payload:{track:second}})})`);
      await wait('track added',e=>track(e,'A2','native')?.hidden===true);
      const opened=await evaluate(`(()=>{const b=document.querySelector('button[title="Hide track"]');
        b.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:10,clientY:10}));return true})()`);
      if(!opened)throw Error('Context menu unavailable');
      await evaluate(`[...document.querySelectorAll('button')].find(b=>b.textContent.trim()==='Toggle Audio Output').click()`);
      await wait('batch applied',e=>track(e,'A1','native')?.hidden===true &&
        track(e,'A2','native')?.hidden===false && e.commands.some(c=>c.invoke==='octavius_batch_end'));
      if(process.env.OCTAVIUS_TRACK_SHORTCUTS) {
        const key=async(key,code,virtualKey,modifiers)=>{
          await cdp('Input.dispatchKeyEvent',{type:'keyDown',key,code,windowsVirtualKeyCode:virtualKey,modifiers});
          await cdp('Input.dispatchKeyEvent',{type:'keyUp',key,code,windowsVirtualKeyCode:virtualKey,modifiers});
        };
        const before=await read();
        const historyCount=e=>e.commands.filter(c=>c.invoke==='octavius_undo'||c.invoke==='octavius_redo').length;
        await evaluate(`document.getElementById('audit-text-field').focus()`);
        await cdp('Input.insertText',{text:'caption edit'});
        await key('z','KeyZ',90,2);
        await sleep(300);
        const field=await evaluate(`document.getElementById('audit-text-field').value`);
        const focused=await read();
        if(historyCount(focused)!==historyCount(before) || field!=='') throw Error('Text undo was intercepted '+field);
        console.log('text undo retained native state',JSON.stringify({field,historyCount:historyCount(focused)}));
        await evaluate('document.activeElement.blur()');
        await key('z','KeyZ',90,2);
        await wait('shortcut undo',e=>track(e,'A1','local')?.hidden===false &&
          track(e,'A2','local')?.hidden===true && track(e,'A1','native')?.hidden===false);
        await key('Z','KeyZ',90,10);
        await wait('shortcut shift redo',e=>track(e,'A1','local')?.hidden===true &&
          track(e,'A2','local')?.hidden===false && track(e,'A1','native')?.hidden===true);
        await key('z','KeyZ',90,2);
        await wait('shortcut undo again',e=>track(e,'A1','local')?.hidden===false &&
          track(e,'A2','local')?.hidden===true);
        await key('y','KeyY',89,2);
        await wait('shortcut y redo',e=>track(e,'A1','local')?.hidden===true &&
          track(e,'A2','local')?.hidden===false);
        return;
      }
      if(process.env.OCTAVIUS_TRACK_HISTORY_FAILURE) {
        const result=await cdp('Runtime.evaluate',{expression:
          '(window.__auditFailGetProject=true,window.__auditNativeHistory(false))',
          awaitPromise:true,returnByValue:true});
        if(result.result.value!==false) throw Error('Expected failed history action');
        await wait('undo reread failure',e=>track(e,'A1','native')?.hidden===false &&
          track(e,'A2','native')?.hidden===true && track(e,'A1','local')?.hidden===true &&
          track(e,'A2','local')?.hidden===false && e.commands.some(c=>c.injectedFailure));
        return;
      }
      await evaluate('void window.__auditNativeHistory(false)');
      await wait('batch undo',e=>track(e,'A1','native')?.hidden===false &&
        track(e,'A2','native')?.hidden===true && track(e,'A2','reopened')?.hidden===true &&
        track(e,'A1','local')?.hidden===false && track(e,'A2','local')?.hidden===true);
      if(process.env.OCTAVIUS_TRACK_REDO_FAILURE) {
        const result=await cdp('Runtime.evaluate',{expression:
          '(window.__auditFailGetProject=true,window.__auditNativeHistory(true))',
          awaitPromise:true,returnByValue:true});
        if(result.result.value!==false) throw Error('Expected failed redo action');
        await wait('redo reread failure',e=>track(e,'A1','native')?.hidden===true &&
          track(e,'A2','native')?.hidden===false && track(e,'A1','local')?.hidden===false &&
          track(e,'A2','local')?.hidden===true && e.commands.some(c=>c.injectedFailure));
        return;
      }
      await evaluate('void window.__auditNativeHistory(true)');
      await wait('batch redo',e=>track(e,'A1','native')?.hidden===true &&
        track(e,'A2','native')?.hidden===false && track(e,'A1','reopened')?.hidden===true &&
        track(e,'A1','local')?.hidden===true && track(e,'A2','local')?.hidden===false);
    }
    if(process.env.OCTAVIUS_TRACK_BATCH) {
      for(const [label,name] of [['Toggle Audio Output','A1'],['Toggle Video Output','V1']]) {
        for(const value of [true,false]) {
          const opened=await evaluate(`(()=>{const b=document.querySelector('button[title="Hide track"],button[title="Show track"]');if(!b)return false;
            b.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:10,clientY:10}));return true})()`);
          if(!opened)throw Error('Track context menu unavailable');
          const clicked=await evaluate(`(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.trim()===${JSON.stringify(label)});if(!b)return false;b.click();return true})()`);
          if(!clicked)throw Error('Missing '+label);
          await wait(label+' '+value,e=>track(e,name,'native')?.hidden===value &&
            track(e,name,'reopened')?.hidden===value);
          await sleep(250);
        }
      }
    }
    return;
  }
  if(process.env.OCTAVIUS_PANEL_EFFECTS) {
    const read=async()=>{
      const raw=await evaluate(`document.getElementById('effects-evidence')?.textContent`);
      return raw ? JSON.parse(raw) : null;
    };
    const wait=async(label,predicate)=>{
      let e;
      for(let i=0;i<150;i++) {
        e=await read();
        if(predicate(e)) return e;
        await sleep(100);
      }
      throw Error(label+' timed out '+JSON.stringify(e));
    };
    await wait('inspector initial',e=>e?.selection?.[0]==='a' && e?.evaluatedX===0);
    if((await read())?.audioSessionProbe) {
      await evaluate('void window.__auditCaptureAudio()');
      const baseline=await wait('audio baseline',e=>e?.audioCapture?.auditAudioRms>0.001);
      const focus=await evaluate(`(()=>{const e=document.querySelector('input[aria-label="Volume"]');if(!e)return false;e.focus();e.select();return true})()`);
      if(!focus) throw Error('Volume input missing');
      await cdp('Input.insertText',{text:'50'});
      await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
      await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
      const changed=await wait('volume native update',e=>e?.native?.details?.volume===50 &&
        e?.reopened?.details?.volume===50 && e?.commands?.some(c=>c.invoke==='octavius_audio_session_set_clip_volume' && c.volumePct===50));
      await evaluate('void window.__auditCaptureAudio()');
      const measured=await wait('audio changed capture',e=>e?.audioCapture &&
        e.audioCapture.captureId>baseline.audioCapture.captureId && e.audioCapture.auditAudioRms>0);
      const ratio=measured.audioCapture.auditAudioRms/baseline.audioCapture.auditAudioRms;
      if(Math.abs(ratio-0.5)>0.01) throw Error('Unexpected mixed PCM volume ratio '+ratio);
      console.log('inspector_volume_audio',JSON.stringify({baseline:baseline.audioCapture,changed:measured.audioCapture,
        ratio,
        native:measured.native.details.volume,reopened:measured.reopened.details.volume}));
      if((await read())?.audioPanProbe) {
        let prior=measured.audioCapture.captureId;
        for(const pan of [0.001,1,-1,0]) {
          await evaluate('void window.__auditSetPan('+pan+')');
          await wait('pan IPC '+pan,e=>e?.commands?.some(c=>c.invoke==='octavius_audio_session_set_clip_pan' && c.pan===pan));
          await evaluate('void window.__auditCaptureAudio(true)');
          const live=await wait('live pan capture '+pan,e=>e?.audioCapture?.captureId>prior);
          prior=live.audioCapture.captureId;
          const center=measured.audioCapture.leftRms;
          const angle=(pan+1)*Math.PI/4;
          const expected=pan===0?[1,1]:[Math.cos(angle),Math.sin(angle)];
          if(Math.abs(live.audioCapture.leftRms/center-expected[0])>0.002 ||
             Math.abs(live.audioCapture.rightRms/center-expected[1])>0.002)
            throw Error('Unexpected live pan channel gains '+JSON.stringify(live.audioCapture));
          console.log('audio_pan_live_ring',JSON.stringify({pan,...live.audioCapture}));
          await evaluate('void window.__auditCaptureAudio()');
          const capture=await wait('pan capture '+pan,e=>e?.audioCapture?.captureId>prior);
          prior=capture.audioCapture.captureId;
          console.log('audio_pan_ring',JSON.stringify({pan,...capture.audioCapture}));
        }
      }
    }
    const focused=await evaluate(`(()=>{const e=document.querySelector('input[aria-label="Position X"]');if(!e)return false;e.focus();e.select();return true})()`);
    if(!focused) throw Error('Position X input missing');
    await cdp('Input.insertText',{text:'120'});
    await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
    await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
    const changed=await wait('position X native',e=>e?.native?.transform?.x===120 && e?.reopened?.transform?.x===120 && e?.evaluatedX===120);
    console.log('inspector_position_x',JSON.stringify({local:changed.local.transform,native:changed.native.transform,
      reopened:changed.reopened.transform,evaluatedX:changed.evaluatedX,commands:changed.commands}));
    const point=await evaluate(`(()=>{const e=document.querySelector('input[aria-label="Position X"]')?.closest('div.group')?.querySelector('button[title="Reset to default"]');if(!e)return null;e.scrollIntoView({block:'center'});const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
    if(!point) throw Error('Position X reset missing');
    await cdp('Input.dispatchMouseEvent',{type:'mousePressed',button:'left',clickCount:1,...point});
    await cdp('Input.dispatchMouseEvent',{type:'mouseReleased',button:'left',clickCount:1,...point});
    const reset=await wait('position X reset',e=>e?.native?.transform?.x===0 && e?.reopened?.transform?.x===0 && e?.evaluatedX===0 && e?.commands?.length>changed.commands.length);
    console.log('inspector_position_reset',JSON.stringify({local:reset.local.transform,native:reset.native.transform,
      reopened:reset.reopened.transform,evaluatedX:reset.evaluatedX,commands:reset.commands}));
    const opened=await evaluate(`(()=>{const b=[...document.querySelectorAll('button[aria-expanded]')]
      .find(e=>e.textContent.trim()==='Adjustments');if(!b)return false;if(b.getAttribute('aria-expanded')==='false')b.click();return true})()`);
    if(!opened) throw Error('Adjustments section missing');
    for(const [label,key,value,kind,param,expected] of [
      ['Brightness','brightness',150,'brightness','brightness',1.5],
      ['Contrast','contrast',125,'contrast','contrast',1.25],
      ['Saturation','saturation',75,'saturate','saturation',0.75],
      ['Blur','blur',12,'blur','blur',12],
    ]) {
      const focus=await evaluate(`(()=>{const e=document.querySelector('input[aria-label="${label}"]');if(!e)return false;e.focus();e.select();return true})()`);
      if(!focus) throw Error(label+' input missing');
      await cdp('Input.insertText',{text:String(value)});
      await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
      await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
      const result=await wait(label+' adjustment',e=>e?.native?.details?.[key]===value &&
        e?.reopened?.details?.[key]===value &&
        e?.adjustments?.some(a=>a.kind===kind && a[param]===expected));
      console.log('inspector_adjustment',JSON.stringify({label,value,native:result.native.appliedEffects,
        reopened:result.reopened.appliedEffects,evaluated:result.adjustments}));
    }
    const enterValue=async(label,value)=>{
      const focus=await evaluate(`(()=>{const e=document.querySelector('input[aria-label="${label}"]');if(!e)return false;e.focus();e.select();return true})()`);
      if(!focus) throw Error(label+' input missing');
      await cdp('Input.insertText',{text:String(value)});
      await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
      await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
    };
    const openSection=async title=>{
      const found=await evaluate(`(()=>{const b=[...document.querySelectorAll('button[aria-expanded]')]
        .find(e=>e.textContent.trim()===${JSON.stringify(title)});if(!b)return false;
        if(b.getAttribute('aria-expanded')==='false')b.click();return true})()`);
      if(!found) throw Error(title+' section missing');
    };
    await enterValue('Opacity',60);
    const opacity=await wait('opacity geometry',e=>e?.native?.transform?.opacity===0.6 &&
      e?.reopened?.transform?.opacity===0.6 && e?.geometry?.opacity===0.6);
    console.log('inspector_opacity',JSON.stringify({native:opacity.native.transform.opacity,
      reopened:opacity.reopened.transform.opacity,geometry:opacity.geometry}));
    await openSection('Crop');
    for(const [label,key,value] of [['Left','cropLeft',10],['Right','cropRight',15],
      ['Top','cropTop',5],['Bottom','cropBottom',20]]) {
      await enterValue(label,value);
      const crop=await wait(label+' crop',e=>e?.native?.details?.[key]===value &&
        e?.reopened?.details?.[key]===value && Math.abs(e?.geometry?.crop?.[label.toLowerCase()]-value/100)<1e-9);
      console.log('inspector_crop',JSON.stringify({label,value,geometry:crop.geometry}));
    }
    await openSection('Time Remapping');
    await enterValue('Speed',200);
    const speed=await wait('speed mapping',e=>e?.native?.details?.timeRemap===200 &&
      e?.reopened?.details?.timeRemap===200 && e?.geometry?.sourceMs===2000);
    console.log('inspector_speed',JSON.stringify({display:speed.native.display,trim:speed.native.trim,
      reopened:speed.reopened.display,geometry:speed.geometry}));
    const interpolation=await evaluate(`(()=>{const e=[...document.querySelectorAll('label')]
      .find(e=>e.textContent.trim()==='Frame Blending')?.querySelector('input');if(!e)return false;e.click();return true})()`);
    if(!interpolation) throw Error('Frame Blending control missing');
    const blended=await wait('frame blending',e=>e?.native?.details?.timeInterpolation==='frameBlending' &&
      e?.reopened?.details?.timeInterpolation==='frameBlending');
    console.log('inspector_interpolation',JSON.stringify({native:blended.native.details.timeInterpolation,
      reopened:blended.reopened.details.timeInterpolation}));
    await evaluate('window.__auditFailTrim=true');
    await enterValue('Speed',250);
    const partialSpeed=await wait('speed transport failure',e=>e?.commands?.some(c=>c.injectedFailure && c.type==='TRIM_CLIP') &&
      e?.native?.details?.timeRemap===250);
    await sleep(1000);
    const settledSpeed=await read();
    console.log('inspector_speed_partial_failure',JSON.stringify({local: {details:settledSpeed.local.details,
      display:settledSpeed.local.display,trim:settledSpeed.local.trim},native:{details:settledSpeed.native.details,
      display:settledSpeed.native.display,trim:settledSpeed.native.trim},reopened:{display:settledSpeed.reopened.display,
      trim:settledSpeed.reopened.trim},geometry:settledSpeed.geometry}));
    await evaluate('window.__auditReload()');
    const reloaded=await wait('adjustment local reload',e=>e?.local?.appliedEffects?.some(
      a=>a.kind==='blur' && a.params?.__quarantine==='unsupported-kind'));
    console.log('inspector_adjustment_reload',JSON.stringify({local:reloaded.local.appliedEffects,
      native:reloaded.native.appliedEffects,reopened:reloaded.reopened.appliedEffects,evaluated:reloaded.adjustments}));
    const refocus=await evaluate(`(()=>{const e=document.querySelector('input[aria-label="Brightness"]');if(!e)return false;e.focus();e.select();return true})()`);
    if(!refocus) throw Error('Brightness input missing after reload');
    await cdp('Input.insertText',{text:'160'});
    await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
    await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
    const editedReload=await wait('adjustment edit after reload',e=>e?.native?.details?.brightness===160 &&
      e?.native?.appliedEffects?.some(a=>a.kind==='blur' && a.enabled===false));
    console.log('inspector_adjustment_after_reload_edit',JSON.stringify({local:editedReload.local.appliedEffects,
      native:editedReload.native.appliedEffects,reopened:editedReload.reopened.appliedEffects,evaluated:editedReload.adjustments}));
    const retryFocus=await evaluate(`(()=>{const e=document.querySelector('input[aria-label="Position X"]');if(!e)return false;window.__auditFailTransform=true;e.focus();e.select();return true})()`);
    if(!retryFocus) throw Error('Position X input missing for failure injection');
    await cdp('Input.insertText',{text:'120'});
    await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
    await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
    const failed=await wait('position X injected failure',e=>e?.commands?.some(c=>c.injectedFailure) &&
      e?.native?.details?.left===120 && e?.native?.transform?.x===0 && e?.reopened?.transform?.x===0);
    await sleep(1000);
    const settled=await read();
    console.log('inspector_position_partial_failure',JSON.stringify({local: settled.local, native:settled.native,
      reopened:settled.reopened,evaluatedX:settled.evaluatedX,commands:settled.commands}));
    return;
  }
  if(process.env.OCTAVIUS_PANEL_TOOLBAR) {
    const read=async()=>{
      const raw=await evaluate(`document.getElementById('toolbar-evidence')?.textContent`);
      return raw ? JSON.parse(raw) : null;
    };
    const wait=async(label,predicate)=>{
      let evidence;
      for(let i=0;i<150;i++) {
        evidence=await read();
        if(predicate(evidence)) return evidence;
        await sleep(100);
      }
      throw Error(label+' timed out '+JSON.stringify(evidence));
    };
    const key=async()=>{
      const k={key:'c',code:'KeyC',windowsVirtualKeyCode:67};
      await cdp('Input.dispatchKeyEvent',{type:'keyDown',...k});
      await cdp('Input.dispatchKeyEvent',{type:'keyUp',...k});
    };
    await wait('toolbar initial',e=>e?.selection?.[0]==='a' && e.playhead===1000);
    await key();
    const razor=await wait('razor active',e=>e?.tool==='razor');
    console.log('toolbar_razor',JSON.stringify({tool:razor.tool,commands:razor.commands}));
    await key();
    const split=await wait('split native and reopen',e=>e && Object.keys(e.native??{}).length===3 && Object.keys(e.reopened??{}).length===3);
    const summarize=clips=>Object.values(clips).map(c=>({id:c.id,display:c.display,trim:c.trim})).sort((a,b)=>a.display.from-b.display.from);
    const result={commands:split.commands,local:summarize(split.local),native:summarize(split.native),reopened:summarize(split.reopened)};
    console.log('toolbar_split',JSON.stringify(result));
    if(JSON.stringify(result.native)!==JSON.stringify(result.reopened) ||
       result.native[0].display.to!==1000 || result.native[1].display.from!==1000)
      throw Error('Native split or reopen mismatch');
    const del={key:'Delete',code:'Delete',windowsVirtualKeyCode:46};
    await cdp('Input.dispatchKeyEvent',{type:'keyDown',...del});
    await cdp('Input.dispatchKeyEvent',{type:'keyUp',...del});
    const after=await wait('delete receipt',e=>e?.receipts?.some(r=>r.type==='DELETE_CLIP'));
    const deleted=after.receipts.find(r=>r.type==='DELETE_CLIP');
    if(deleted.applied!==false || deleted.receipt!=='noOp' ||
       !deleted.payload?.clipIds?.every(id=>!split.native[id]))
      throw Error('Expected stale split IDs were not declined');
    console.log('toolbar_delete_after_split',JSON.stringify({selection:after.selection,commands:after.commands,
      receipts:after.receipts,local:summarize(after.local),native:summarize(after.native),reopened:summarize(after.reopened)}));
    await sleep(1500);
    const settled=await read();
    if(Object.keys(settled.native).length!==3 || Object.keys(settled.reopened).length!==3)
      throw Error('Unexpected native deletion');
    console.log('toolbar_delete_settled',JSON.stringify({selection:settled.selection,commands:settled.commands,
      receipts:settled.receipts,local:summarize(settled.local),native:summarize(settled.native),reopened:summarize(settled.reopened)}));
    return;
  }
  if(process.env.OCTAVIUS_PANEL_KEYFRAMES) {
    const read=async()=>await evaluate(`document.getElementById('evidence')?.textContent`);
    const click=async selector=>{
      const point=await evaluate(`(()=>{const e=document.querySelector(${JSON.stringify(selector)});if(!e||e.disabled)return null;e.scrollIntoView({block:'center'});const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2};})()`);
      if(!point) throw Error('Missing or disabled control '+selector);
      await cdp('Input.dispatchMouseEvent',{type:'mouseMoved',...point});
      await cdp('Input.dispatchMouseEvent',{type:'mousePressed',button:'left',clickCount:1,...point});
      await cdp('Input.dispatchMouseEvent',{type:'mouseReleased',button:'left',clickCount:1,...point});
    };
    const waitFor=async (label,predicate)=>{
      let evidence;
      for(let i=0;i<150;i++) {
        const raw=await read();
        if(raw) evidence=JSON.parse(raw);
        if(evidence && predicate(evidence)) { console.log(label,JSON.stringify(evidence)); return evidence; }
        await sleep(100);
      }
      throw Error(label+' did not match '+JSON.stringify(evidence));
    };
    await waitFor('keyframe_initial',e=>e.selection?.[0]==='a' && e.playhead===1000);
    await click('[aria-label="Add keyframe at playhead"]');
    const keys=e=>e?.a?.positionX?.keyframes ?? [];
    const curve=!!process.env.OCTAVIUS_PANEL_CURVE;
    const target=e=>keys(e).find(k=>k.time===1000);
    const added=await waitFor('keyframe_add',e=>e.lastCommand==='octavius_keyframe_add' &&
      e.rpc===true && keys(e.native).length===(curve?2:1) && !!target(e.reopened));
    if(!target(added.native) || target(added.local)?.id!==target(added.native).id)
      throw Error('Keyframe identity or time mismatch');
    const focused=await evaluate(`(()=>{const e=document.querySelector('input[aria-label="Keyframe value"]');if(!e)return false;e.focus();e.select();return true})()`);
    if(!focused) throw Error('Keyframe numeric input did not mount');
    await cdp('Input.insertText',{text:'120'});
    await cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
    await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
    const value=await waitFor('keyframe_value',e=>target(e.native)?.value===120 &&
      target(e.reopened)?.value===120 && e.evaluatedXAt1000Ms===120 &&
      e.commands?.includes('octavius_batch_end'));
    if(curve && (value.evaluatedXAt500Ms!==60 || value.localSampleAt500Ms!==60))
      throw Error('Linear midpoint differs from 60: '+JSON.stringify(value));
    const interpolation=await evaluate(`(()=>{const e=document.querySelector('select[aria-label="Interpolation"]');if(!e||e.disabled)return false;e.value='hold';e.dispatchEvent(new Event('change',{bubbles:true}));return true})()`);
    if(!interpolation) throw Error('Interpolation selector did not mount');
    const held=await waitFor('keyframe_interpolation',e=>target(e.native)?.interpolation==='hold' &&
      target(e.reopened)?.interpolation==='hold' && e.evaluatedXAt1000Ms===120 &&
      e.commands.filter(c=>c==='octavius_batch_end').length>=2);
    if(curve && (held.evaluatedXAt500Ms!==60 || held.localSampleAt500Ms!==60))
      throw Error('Changing the second key altered the preceding linear segment: '+JSON.stringify(held));
    if(curve) {
      await click('[aria-label="Previous keyframe"]');
      await waitFor('keyframe_previous',e=>e.playhead===0);
      const selected=await evaluate(`(()=>{const e=document.querySelector('select[aria-label="Interpolation"]');if(!e||e.disabled)return false;e.value='hold';e.dispatchEvent(new Event('change',{bubbles:true}));return true})()`);
      if(!selected) throw Error('First key interpolation selector did not mount');
      await waitFor('keyframe_hold_segment',e=>keys(e.native).find(k=>k.id==='seed')?.interpolation==='hold' &&
        keys(e.reopened).find(k=>k.id==='seed')?.interpolation==='hold' &&
        e.evaluatedXAt500Ms===0 && e.localSampleAt500Ms===0 &&
        e.commands.filter(c=>c==='octavius_batch_end').length>=3);
      return;
    }
    await click('[aria-label="Delete keyframe"]');
    await waitFor('keyframe_delete',e=>e.lastCommand==='octavius_keyframe_remove' &&
      e.rpc===true && keys(e.native).length===(curve?1:0) &&
      !target(e.native) && !target(e.reopened) && !target(e.local));
    return;
  }
  if(process.env.OCTAVIUS_PANEL_EXPORT) {
    for(let i=0;i<150 && !await evaluate(`!!document.querySelector('[aria-label="Resolution preset"]')`);i++) await sleep(100);
    const select=async (label,value)=>{
      const ok=await evaluate(`(()=>{const e=document.querySelector('[aria-label='+JSON.stringify(${JSON.stringify(label)})+']');if(!e||![...e.options].some(o=>o.value===${JSON.stringify(value)}))return false;e.value=${JSON.stringify(value)};e.dispatchEvent(new Event('change',{bubbles:true}));return true})()`);
      if(!ok) throw Error('Missing option '+label+' '+value);
      await sleep(200);
    };
    const snapshot=async()=>await evaluate(`JSON.stringify({config:JSON.parse(document.getElementById('export-evidence').textContent),resolution:document.querySelector('[aria-label="Resolution preset"]').value,widthMounted:!!document.querySelector('[aria-label="Width"]'),heightMounted:!!document.querySelector('[aria-label="Height"]')})`);
    console.log('export_initial',await snapshot());
    await select('Resolution preset','custom');
    const custom=JSON.parse(await snapshot()); console.log('export_custom',JSON.stringify(custom));
    if(custom.widthMounted || custom.heightMounted || custom.resolution==='custom') throw Error('Custom-size behavior changed');
    await select('Video codec','h265');
    const codec=JSON.parse(await snapshot()); console.log('export_codec',JSON.stringify(codec));
    if(codec.config.video.codec!=='h265' || codec.config.video.profile!=='High') throw Error('Codec profile behavior changed');
    const check=async()=>{
      const wire=await evaluate(`document.getElementById('export-wire').textContent`);
      const response=await fetch('http://127.0.0.1:'+server.address().port+'/export-check',
        {method:'POST',body:wire});
      if(!response.ok) throw Error(await response.text());
      return await response.json();
    };
    const hevc=await check(); console.log('export_hevc_wire',JSON.stringify(hevc));
    if(!hevc.mux?.videoArgs?.includes('High')) throw Error('Native profile carry-over changed');
    await select('Rendering precision','rgba16_float_quality');
    const fp16=await check(); console.log('export_fp16_wire',JSON.stringify(fp16));
    if(fp16.renderingProfile!=='rgba16_float_quality' || fp16.validationError!==null)
      throw Error('FP16 working profile did not survive wire validation');
    await select('Container format','mov');
    await select('Audio codec','pcm');
    await select('Audio bit depth','24');
    const pcm=await check(); console.log('export_pcm24_wire',JSON.stringify(pcm));
    if(!pcm.mux?.audioArgs?.includes('pcm_s16le')) throw Error('PCM depth behavior changed');
    const matrix=await evaluate(`(()=>{const e=document.querySelector('input[aria-label="Matrix"]');if(!e)return false;e.focus();e.select();return true})()`);
    if(!matrix) throw Error('Matrix field did not mount');
    await cdp('Input.insertText',{text:'bt709'});
    await sleep(200);
    const tagged=await check(); console.log('export_matrix_wire',JSON.stringify(tagged));
    if(!tagged.validationError?.includes('colour tags')) throw Error('Explicit matrix validation behavior changed');
    return;
  }
  let ready=false;
  for(let i=0;i<150;i++) { if(await evaluate(`!!document.querySelector('input[aria-label="Duration"]')`)) {ready=true;break;} await sleep(100); }
  if(!ready) throw Error('Duration input did not mount');
  console.log('initial',await evaluate(`document.getElementById('evidence').textContent`));
  await evaluate(`(()=>{const e=document.querySelector('input[aria-label="Duration"]');e.focus();e.select();})()`);
  await cdp('Input.insertText',{text:'500'});
  let evidence;
  for(let i=0;i<150;i++) {
    evidence=await evaluate(`JSON.parse(document.getElementById('evidence').textContent)`);
    if(evidence?.durationMs===500 && evidence?.reopenedDurationMs===500 && evidence?.applied===true) break;
    await sleep(100);
  }
  console.log('after',JSON.stringify(evidence));
  if(evidence?.durationMs!==500 || evidence?.reopenedDurationMs!==500 || !evidence?.applied)
    throw Error('Native update or reopen did not match');
  const checkReceipt=(e,revision)=>{
    if(process.env.OCTAVIUS_PANEL_FACADE &&
       (e.receipt?.outcome!=='committed' || e.receipt?.result?.revision!==revision ||
        e.fence?.revision!==revision || e.receipt?.commandTag!=='UPDATE_TRANSITION'))
      throw Error('Unexpected fenced receipt '+JSON.stringify(e.receipt));
  };
  checkReceipt(evidence,1);
  const values=Object.fromEntries(evidence.evaluatedClips.map(c=>[c.id,c.opacity]));
  if(values.a!==0.75 || values.b!==0.25) throw Error('Unexpected evaluated weights '+JSON.stringify(values));
  const click=async selector=>{
    const point=await evaluate(`(()=>{const e=document.querySelector(${JSON.stringify(selector)});if(!e)return null;e.scrollIntoView({block:'center'});const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2};})()`);
    if(!point || !Number.isFinite(point.x) || !Number.isFinite(point.y)) throw Error('Missing control '+selector);
    await cdp('Input.dispatchMouseEvent',{type:'mouseMoved',...point});
    await cdp('Input.dispatchMouseEvent',{type:'mousePressed',button:'left',clickCount:1,...point});
    await cdp('Input.dispatchMouseEvent',{type:'mouseReleased',button:'left',clickCount:1,...point});
  };
  const waitFor=async (label,predicate)=>{
    let result;
    for(let i=0;i<150;i++) {
      result=await evaluate(`JSON.parse(document.getElementById('evidence').textContent)`);
      if(predicate(result)) { console.log(label,JSON.stringify(result)); return result; }
      await sleep(100);
    }
    throw Error(label+' did not match '+JSON.stringify(result));
  };
  await click('button[title="Window begins at the cut"]');
  const alignment=await waitFor('alignment',e=>e.applied && e.alignment==='start' && e.reopenedAlignment==='start');
  checkReceipt(alignment,2);
  if(alignment.evaluatedAt2250Ms.find(c=>c.id==='b')?.opacity!==0.5) throw Error('Unexpected aligned midpoint');
  await click('[aria-label="Reverse direction"]');
  const reverse=await waitFor('reverse',e=>e.applied && e.reverse===true && e.reopenedReverse===true);
  checkReceipt(reverse,3);
  await click('button[aria-label="Easing"]');
  for(let i=0;i<50 && !await evaluate(`!![...document.querySelectorAll('[data-slot="popover-content"] button')].find(e=>e.textContent.trim()==='Ease In')`);i++) await sleep(100);
  const easingSelector=await evaluate(`(()=>{const e=[...document.querySelectorAll('[data-slot="popover-content"] button')].find(e=>e.textContent.trim()==='Ease In');if(!e)return null;e.setAttribute('data-audit-target','easing');return '[data-audit-target="easing"]';})()`);
  if(!easingSelector) throw Error('Ease In menu item did not mount');
  await click(easingSelector);
  const easing=await waitFor('easing',e=>e.applied && e.easing==='ease-in' && e.reopenedEasing==='ease-in');
  checkReceipt(easing,4);
  if(easing.evaluatedAt2250Ms.find(c=>c.id==='b')?.opacity!==0.25) throw Error('Unexpected eased midpoint');
}
const timeout=setTimeout(()=>{console.error('Panel harness timed out');process.exitCode=1;cleanup();},45000);
function cleanup() {
  clearTimeout(timeout); socket?.close(); server?.close(); child.stdin.end();
  if(browser && !browser.killed && browser.exitCode===null) {
    try { execFileSync('taskkill',['/PID',String(browser.pid),'/T','/F'],{windowsHide:true,stdio:'ignore'}); }
    catch { browser.kill(); }
  }
}
main().catch(e=>{console.error(e);process.exitCode=1;}).finally(cleanup);

