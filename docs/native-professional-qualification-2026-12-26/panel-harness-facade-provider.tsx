import { useSyncExternalStore } from 'react';
import { EngineStore } from '../../apps/editor-ui/src/features/editor/engine/engine-core/store';
import { createEditorDispatcher } from '../../apps/editor-ui/src/features/editor/bridge/dispatch-facade';
import { createNativeContentRouter } from '../../apps/editor-ui/src/features/editor/bridge/native-content-driver';

let local: EngineStore;
let native: any;
let snapshot: any = null;
let dispatch: ReturnType<typeof createEditorDispatcher>;
const listeners = new Set<() => void>();
function publish() {
  snapshot = { ...native, project: local.getState(), localDurationMs: local.getState().transitions.tr1.durationMs };
  for (const listener of listeners) listener();
}
const subscribe = (listener: () => void) => { listeners.add(listener); return () => listeners.delete(listener); };
const getSnapshot = () => snapshot;
export async function initialize() {
  native = await (await fetch('/state')).json();
  local = new EngineStore(native.project);
  const router = createNativeContentRouter(async (invoke, args) => {
    const response = await fetch('/invoke', { method:'POST', headers:{'Content-Type':'application/json'},
      body:JSON.stringify({invoke,args}) });
    native = await response.json();
    publish();
    return native.rpc;
  });
  dispatch = createEditorDispatcher((command, options) => local.dispatch(command, options), {
    isShell: () => true,
    isAuthority: () => true,
    router,
    reportError: error => console.error(error),
  });
  local.subscribe(publish);
  publish();
}
export function useAuditState() { return useSyncExternalStore(subscribe, getSnapshot, getSnapshot); }
export function useEngineSelector(selector: (project: any) => any) { return selector(useAuditState().project); }
export function useEngineDispatch() { return (command: any) => { void dispatch(command); }; }
