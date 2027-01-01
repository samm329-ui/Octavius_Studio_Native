import type { EditorCommand, Project } from "../engine/engine-core";
import { dispatchEditorCommand } from "./dispatch-facade";
import { nativeContentRouter } from "./native-content-driver";
import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "./project-switch";

/** Read the committed native result behind the command mailbox, for tool receipts. */
export async function dispatchAndReadNativeProject(command: EditorCommand, scopeId?: string): Promise<Project | null> {
  const generation = getProjectSwitchGeneration();
  if (await dispatchEditorCommand(command, { scopeId }) !== true) return null;
  const envelope = await nativeContentRouter.enqueuePersistence(
    () => nativeContentRouter.getProjectEnvelope?.() ?? Promise.resolve(null),
  );
  if (!envelope || isProjectSwitchInProgress() || generation !== getProjectSwitchGeneration()) return null;
  return envelope.project as unknown as Project;
}
