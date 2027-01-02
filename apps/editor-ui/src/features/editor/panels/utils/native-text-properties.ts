import type { EditorCommand, NativeTextWordTarget } from "../../engine/engine-core/commands";
import { dispatchEditorCommand, dispatchEditorCommands } from "../../bridge/dispatch-facade";
import { nativeContentRouter } from "../../bridge/native-content-driver";
import { nativeProjectionTransactions } from "../../bridge/native-projection-transactions";
import { createTextSliderSessions } from "../../bridge/text-slider-session";
import { noteEffectDragTick, setEffectDragGestureActive } from "../../player/native-preview-revision";
import { showEditorNotice } from "../../editor-notice";

export const textSliderSessions = createTextSliderSessions({
  begin: () => nativeContentRouter.beginEditScope(),
  send: (commands, scopeId) => dispatchEditorCommands(commands, { scopeId }),
  finish: (scopeId, commit) => nativeContentRouter.finishEditScope(scopeId, commit),
  reconcile: (fence) => nativeProjectionTransactions.request(undefined, fence),
  tick: () => noteEffectDragTick(),
  active: setEffectDragGestureActive,
  report: (error) => {
    console.error("[text-slider] native gesture failed", error);
    showEditorNotice("The text adjustment could not be completed. The editor will refresh from the project.");
  },
});

/** Avoid opening a project-wide batch for a single slider update. */
export function dispatchTextCommands(commands: EditorCommand[]): Promise<boolean | null> {
  const gesture = textSliderSessions.offer(commands);
  if (gesture) return gesture;
  if (commands.length === 1) return dispatchEditorCommand(commands[0]);
  return dispatchEditorCommands(commands);
}

/** Capture the displayed word segmentation so Rust can reject stale selections. */
export function textWordTarget(
  details: Record<string, any>,
  indices: number[],
): NativeTextWordTarget | null {
  if (typeof details.text !== "string" || !Array.isArray(details.words) ||
      !indices.length || !details.words.every((word: any) => typeof word?.word === "string")) return null;
  return {
    expectedText: details.text,
    expectedWords: details.words.map((word: { word: string }) => word.word),
    indices: [...indices],
  };
}

export function textPropertiesCommand(
  clipId: string,
  patch: Record<string, unknown>,
  target: NativeTextWordTarget | null = null,
): EditorCommand {
  return { type: "EDIT_TEXT", payload: { clipId, edit: { kind: "properties", patch, target } } };
}
