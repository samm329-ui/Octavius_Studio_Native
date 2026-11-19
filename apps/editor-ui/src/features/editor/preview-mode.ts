/**
 * preview-mode.ts
 *
 * One shared, dependency-free read-only flag. Every dispatch boundary reads
 * this so historical preview cannot be bypassed through batch dispatch,
 * direct store dispatch, undo/redo, or the native content router.
 */

let active = false;

/** View/transport commands that stay available while inspecting a preview. */
const ALLOWED: ReadonlySet<string> = new Set([
  "SET_SELECTION",
  "SET_ZOOM",
  "SET_SCROLL",
  "SET_PANEL",
  "SET_MARKERS",
]);

export function setPreviewModeActive(value: boolean): void {
  active = value;
}

export function isPreviewModeActive(): boolean {
  return active;
}

export function isBlockedDuringPreview(commandType: string): boolean {
  return active && !ALLOWED.has(commandType);
}
