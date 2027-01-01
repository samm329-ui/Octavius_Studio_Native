import assert from "node:assert/strict";
import { test } from "node:test";
import { createEmptyProject } from "../src/features/editor/engine/engine-core";
import { setProjectSessionState } from "../src/features/editor/bridge/project-session-safety";
import { dispatchEditorCommand } from "../src/features/editor/bridge/dispatch-facade";
import { createNativePersistenceClient } from "../src/features/editor/bridge/native-persistence-client";
import { getLastProjectLoadError, loadProjectFromStorage, saveProjectToStorage,
  PROJECT_STORAGE_KEY, PROJECT_STORAGE_BACKUP_KEY } from "../src/features/editor/layout/editor-storage";

test("failed startup preserves the original and rejects edits and saves", async () => {
  const values = new Map([[PROJECT_STORAGE_KEY, "{broken"]]);
  const previous = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => { values.set(key, value); },
  } });
  try {
    setProjectSessionState({ status: "booting" });
    const empty = loadProjectFromStorage();
    assert.ok(getLastProjectLoadError());
    assert.equal(values.get(PROJECT_STORAGE_BACKUP_KEY), "{broken");
    setProjectSessionState({ status: "blocked", reason: "Unreadable" });
    assert.equal(await dispatchEditorCommand({ type: "SET_PROJECT_NAME", payload: { name: "Unsafe" } }), false);
    assert.equal(saveProjectToStorage(empty ?? createEmptyProject()).ok, false);
    let invoked = false;
    const client = createNativePersistenceClient(async <T>() => { invoked = true; return {} as T; });
    assert.equal(await client.saveCurrentProject(), null);
    assert.equal(invoked, false);
    assert.equal(values.get(PROJECT_STORAGE_KEY), "{broken");
  } finally {
    setProjectSessionState({ status: "ready" });
    if (previous) Object.defineProperty(globalThis, "localStorage", previous);
    else Reflect.deleteProperty(globalThis, "localStorage");
  }
});
