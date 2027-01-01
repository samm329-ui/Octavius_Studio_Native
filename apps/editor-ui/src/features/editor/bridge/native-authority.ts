import { isNativeShell } from "./native-event-bridge";

/** Project edits require the native engine. */
export function isNativeAuthority(): boolean {
  return isNativeShell();
}
