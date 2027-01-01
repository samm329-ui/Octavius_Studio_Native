/** Startup must finish before any editor command or autosave can run. */
export type ProjectSessionState =
  | { status: "ready" }
  | { status: "booting" }
  | { status: "blocked"; reason: string };

// Non-editor consumers and isolated tests start ready. EditorShell raises the
// barrier before loading any persisted data and renders no editing UI until ready.
let state: ProjectSessionState = { status: "ready" };
const listeners = new Set<() => void>();
export const getProjectSessionState = () => state;
export const isProjectSessionReady = () => state.status === "ready";
export function subscribeProjectSession(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
export function setProjectSessionState(next: ProjectSessionState) {
  state = next;
  for (const listener of listeners) listener();
}
