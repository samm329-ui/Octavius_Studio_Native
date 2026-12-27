// Isolated mounted production hook and queue controls with a controllable IPC boundary.
const fs=require('node:fs'), path=require('node:path'), os=require('node:os'), http=require('node:http');
const {spawn,execFileSync}=require('node:child_process');
const ui=path.resolve('apps/editor-ui');
const esbuild=require(path.join(ui,'node_modules/.pnpm/esbuild@0.28.1/node_modules/esbuild'));
const edge='C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const dir=fs.mkdtempSync(path.join(os.tmpdir(),'octavius-queue-audit-'));
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
let browser,server,ws;
async function main(){
  const bundle=path.join(dir,'bundle.js');
  await esbuild.build({entryPoints:[path.join(__dirname,'export-queue-harness.tsx')],bundle:true,
    platform:'browser',outfile:bundle,nodePaths:[path.join(ui,'node_modules')],
    tsconfig:path.join(ui,'tsconfig.json'),define:{'process.env.NODE_ENV':'"production"'},logLevel:'warning'});
  server=http.createServer((req,res)=>{
    if(req.url==='/bundle.js'){res.setHeader('Content-Type','text/javascript');return fs.createReadStream(bundle).pipe(res);}
    res.setHeader('Content-Type','text/html');res.end('<!doctype html><div id="root"></div><script src="/bundle.js"></script>');
  });
  await new Promise(r=>server.listen(0,'127.0.0.1',r));
  const profile=path.join(dir,'profile');
  browser=spawn(edge,['--headless=new','--disable-gpu','--disable-extensions','--no-first-run',
    '--disable-background-networking','--remote-debugging-port=0','--user-data-dir='+profile,'about:blank'],
    {windowsHide:true,stdio:'ignore'});
  const portFile=path.join(profile,'DevToolsActivePort');
  for(let i=0;i<150&&!fs.existsSync(portFile);i++) await sleep(100);
  const port=fs.readFileSync(portFile,'utf8').split(/\r?\n/)[0];
  const pages=await (await fetch('http://127.0.0.1:'+port+'/json/list')).json();
  ws=new WebSocket(pages.find(p=>p.type==='page').webSocketDebuggerUrl);
  await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j;});
  let id=0;const pending=new Map();
  ws.onmessage=e=>{const m=JSON.parse(e.data);if(pending.has(m.id)){const [r,j]=pending.get(m.id);pending.delete(m.id);m.error?j(m.error):r(m.result);}};
  const cdp=(method,params={})=>new Promise((r,j)=>{const n=++id;pending.set(n,[r,j]);ws.send(JSON.stringify({id:n,method,params}));});
  await cdp('Page.enable'); await cdp('Runtime.enable');
  await cdp('Page.navigate',{url:'http://127.0.0.1:'+server.address().port+'/'});
  const expression=`(async()=>{
    const sleep=ms=>new Promise(r=>setTimeout(r,ms));
    const wait=async(label,fn)=>{for(let i=0;i<150;i++){const v=fn();if(v)return v;await sleep(20);}throw Error('timeout '+label);};
    const read=()=>JSON.parse(document.querySelector('#queue-evidence').textContent);
    const button=t=>[...document.querySelectorAll('button')].find(b=>b.textContent.trim().startsWith(t));
    await wait('mount',()=>window.queueAudit&&button('Queue'));
    button('Queue').click(); await wait('queued',()=>read().queued.length===1);
    const id=read().queued[0].id, config=read().queued[0].config;
    button('Start').click(); await wait('pending',()=>window.queueAudit.pending.length===1);
    await wait('removed before response',()=>read().queued.length===0 && read().busy);
    const removedBeforeReply=true;
    window.queueAudit.pending[0].reject(Error('audit rejected submission'));
    await wait('rejection',()=>read().error==='audit rejected submission'&&!read().busy);
    const rejected={queued:read().queued.length,error:read().error};
    if(rejected.queued!==0)throw Error('unexpected retained rejection');
    button('Queue').click(); await wait('second queued',()=>read().queued.length===1);
    button('Start').click(); await wait('second pending',()=>window.queueAudit.pending.length===2);
    window.queueAudit.pending[1].resolve(null);
    await wait('null job',()=>read().error?.includes('did not return an export job id')&&!read().busy);
    const nullReply={queued:read().queued.length,error:read().error};
    button('Queue').click(); await wait('third queued',()=>read().queued.length===1);
    const nextId=read().queued[0].id, start=window.queueAudit.controller.startQueued;
    const a=start(nextId), b=start(nextId);
    await wait('duplicate calls',()=>window.queueAudit.pending.length===4);
    window.queueAudit.pending[2].resolve('audit-job-a');window.queueAudit.pending[3].resolve('audit-job-b');
    await Promise.all([a,b]);
    await wait('accepted',()=>Object.keys(read().meta).length===2&&!read().busy);
    const calls=window.queueAudit.calls.filter(c=>c.command==='octavius_export_start');
    if(calls.length!==4)throw Error('unexpected submission count '+calls.length);
    return {removedBeforeReply,firstId:id,settingsRetainedInSubmittedArgs:JSON.stringify(calls[0].args.config)===JSON.stringify(config),
      rejected,nullReply,duplicateStartSubmissions:2,acceptedJobIds:Object.keys(read().meta),totalStartCalls:calls.length};
  })()`;
  const result=await cdp('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});
  if(result.exceptionDetails)throw Error(result.exceptionDetails.exception?.description||result.exceptionDetails.text);
  console.log(JSON.stringify(result.result.value,null,2));
}
main().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(ws?.readyState===WebSocket.OPEN){try{ws.send(JSON.stringify({id:999999,method:'Browser.close'}));}catch{}}
  for(let i=0;browser?.exitCode===null&&i<30;i++)await sleep(100);
  ws?.close();server?.close();
  if(browser?.pid&&browser.exitCode===null){try{execFileSync('taskkill',['/PID',String(browser.pid),'/T','/F'],{stdio:'ignore',windowsHide:true});}catch{}}
  await sleep(1000);
  const resolved=path.resolve(dir);
  if(path.dirname(resolved)===path.resolve(os.tmpdir())&&path.basename(resolved).startsWith('octavius-queue-audit-')) {
    try{fs.rmSync(resolved,{recursive:true,force:true,maxRetries:10,retryDelay:200});}
    catch(e){console.warn('Temporary audit profile retained:',resolved,e.code);}
  }
});
