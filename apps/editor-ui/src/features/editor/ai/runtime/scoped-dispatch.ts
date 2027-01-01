import { dispatchEditorCommand as dispatchOne, dispatchEditorCommands as dispatchMany,
  type FacadeDispatchOpts } from "../../bridge/dispatch-facade";
import { dispatchAndReadNativeProject as dispatchAndRead } from "../../bridge/native-command-result";
import type { EditorCommand } from "../../engine/engine-core";

let scope: string | undefined;
export function setAgentEditScope(id?: string): void { scope = id; }
export function dispatchEditorCommand(command: EditorCommand, options?: FacadeDispatchOpts) {
  return dispatchOne(command, { ...options, scopeId: scope });
}
export function dispatchEditorCommands(commands: readonly EditorCommand[], options?: FacadeDispatchOpts) {
  return dispatchMany(commands, { ...options, scopeId: scope });
}
export function dispatchAndReadNativeProject(command: EditorCommand) {
  return dispatchAndRead(command, scope);
}
