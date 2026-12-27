import { useSyncExternalStore } from 'react';

let state: any = null;
const listeners = new Set<() => void>();
function publish(value: any) { state = value; for (const listener of listeners) listener(); }
const subscribe = (listener: () => void) => { listeners.add(listener); return () => listeners.delete(listener); };
const snapshot = () => state;
export async function initialize() { publish(await (await fetch('/state')).json()); }
export function useAuditState() { return useSyncExternalStore(subscribe, snapshot, snapshot); }
export function useEngineSelector(selector: (project: any) => any) {
  return selector(useAuditState().project);
}
export function useEngineDispatch() {
  return (command: any) => {
    fetch('/command', { method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify(command) })
      .then(r => r.json()).then(publish);
  };
}
