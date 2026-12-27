// Mount the production scope panel with a controlled preview source.
const path=require('node:path'), fs=require('node:fs'), os=require('node:os'), http=require('node:http');
const {spawn,execFileSync}=require('node:child_process');
const ui=path.resolve('apps/editor-ui');
const esbuild=require(path.join(ui,'node_modules/.pnpm/esbuild@0.28.1/node_modules/esbuild'));
const adapter=path.join(__dirname,'mask-remediation-adapter.tsx');
const stubs=new Set(['../engine/engine-core','../bridge/native-invoke','../panels/mask-drawing-context',
  '../engine/engine-provider','../engine/selectors','../bridge/dispatch-facade','../engine/commands']);
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function main(){
  const bundle=await esbuild.build({entryPoints:[path.join(__dirname,'mask-remediation-harness.tsx')],
    bundle:true,write:false,platform:'browser',tsconfig:path.join(ui,'tsconfig.json'),
    nodePaths:[path.join(ui,'node_modules')],define:{'process.env.NODE_ENV':'"production"'},
    plugins:[{name:'mask-audit',setup(b){b.onResolve({filter:/.*/},a=>
      a.importer.endsWith('object-selection-overlay.tsx') && stubs.has(a.path) ? {path:adapter} : undefined);}}]});
  const server=http.createServer((req,res)=>{
    if(req.url==='/bundle.js'){res.setHeader('Content-Type','text/javascript');return res.end(bundle.outputFiles[0].contents);}
    res.setHeader('Content-Type','text/html');res.end('<!doctype html><div id="root"></div><script src="/bundle.js"></script>');
  });
  await new Promise(r=>server.listen(0,'127.0.0.1',r));
  const profile=fs.mkdtempSync(path.join(os.tmpdir(),'octavius-mask-overlay-'));
  const edge=process.env.OCTAVIUS_AUDIT_EDGE || 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
  let browser,socket;
  try {
    browser=spawn(edge,['--headless=new','--disable-gpu','--no-first-run','--disable-extensions',
      '--disable-background-networking','--remote-debugging-port=0','--user-data-dir='+profile,'about:blank'],{windowsHide:true,stdio:'ignore'});
    const portFile=path.join(profile,'DevToolsActivePort');
    for(let i=0;i<150&&!fs.existsSync(portFile);i++) await sleep(100);
    const port=fs.readFileSync(portFile,'utf8').split(/\r?\n/)[0];
    const pages=await (await fetch('http://127.0.0.1:'+port+'/json/list')).json();
    socket=new WebSocket(pages.find(p=>p.type==='page').webSocketDebuggerUrl);
    await new Promise((r,j)=>{socket.onopen=r;socket.onerror=j;});
    let id=0;const pending=new Map();
    socket.onmessage=e=>{const m=JSON.parse(e.data);if(m.id&&pending.has(m.id)){
      const [r,j]=pending.get(m.id);pending.delete(m.id);m.error?j(m.error):r(m.result);}};
    const cdp=(method,params={})=>new Promise((r,j)=>{const n=++id;pending.set(n,[r,j]);socket.send(JSON.stringify({id:n,method,params}));});
    await cdp('Page.enable');await cdp('Runtime.enable');
    await cdp('Page.navigate',{url:'http://127.0.0.1:'+server.address().port+'/'});
    let ready=false;
    for(let i=0;i<150&&!ready;i++){await sleep(100);ready=(await cdp('Runtime.evaluate',{expression:'typeof window.runMaskOverlayAudit === "function"'})).result.value;}
    if(!ready)throw Error('Scope panel failed to mount');
    const result=await cdp('Runtime.evaluate',{expression:'window.runMaskOverlayAudit()',awaitPromise:true,returnByValue:true});
    if(result.exceptionDetails)throw Error(JSON.stringify(result.exceptionDetails));
    const value=result.result.value;console.log('mask_overlay_async',JSON.stringify(value));
    if(value.request.args.clipId!=='a' || value.request.args.timeMs!==2250 ||
      value.afterSwitch!==0 || value.afterClear!==0 || value.afterRemove!==0 || value.afterEscape!==0 ||
      value.updates.length!==1 || value.updates[0].id!=='b' ||
      value.updates[0].details.masks.masks[0].points.length!==3)
      throw Error('Stale selection was accepted or current selection was lost');

  } finally {
    socket?.close();server.close();
    if(browser && browser.exitCode===null) {try{execFileSync('taskkill',['/PID',String(browser.pid),'/T','/F'],{windowsHide:true,stdio:'ignore'});}catch{browser.kill();}}
    await sleep(1000);
    if(path.dirname(profile)===os.tmpdir() && path.basename(profile).startsWith('octavius-mask-overlay-')) {
      try { fs.rmSync(profile,{recursive:true,force:true,maxRetries:10,retryDelay:200}); }
      catch(e) { console.warn('Temporary browser profile retained:',profile,e.code); }
    }
  }
}
main().catch(e=>{console.error(e);process.exitCode=1;});
