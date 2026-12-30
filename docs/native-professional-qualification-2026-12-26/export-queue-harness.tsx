import React from 'react';
import {createRoot} from 'react-dom/client';
import {useExportWorkspace} from '../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace';
import {QueuePanel} from '../../apps/editor-ui/src/features/editor/export-workspace/queue-panel';
import {BottomBar} from '../../apps/editor-ui/src/features/editor/export-workspace/bottom-bar';

const audit = {calls: [] as {command:string; args:unknown}[], pending: [] as {resolve:(v:unknown)=>void; reject:(e:Error)=>void}[], controller:null as ReturnType<typeof useExportWorkspace>|null};
(window as any).queueAudit = audit;
(window as any).__TAURI_INTERNALS__ = {
  transformCallback: () => 1, unregisterCallback: () => {},
  invoke: (command:string, args:unknown) => {
    audit.calls.push({command,args});
    if(command === 'octavius_export_start') return new Promise((resolve,reject)=>audit.pending.push({resolve,reject}));
    if(command === 'octavius_export_status') return Promise.resolve([]);
    if(command === 'octavius_export_capabilities') return Promise.resolve(null);
    return Promise.resolve(null);
  },
};
function Harness() {
  const controller = useExportWorkspace();
  audit.controller = controller;
  return <><BottomBar controller={controller}/><QueuePanel controller={controller}/>
    <pre id="queue-evidence">{JSON.stringify({queued:controller.queuedJobs,busy:controller.busy,error:controller.error,meta:controller.jobMeta})}</pre></>;
}
createRoot(document.getElementById('root')!).render(<Harness/>);
