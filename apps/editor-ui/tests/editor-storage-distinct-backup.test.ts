import assert from "node:assert/strict";
import { test } from "node:test";
import {
  loadProjectFromStorage, saveProjectToStorage,
  PROJECT_STORAGE_KEY, PROJECT_STORAGE_BACKUP_KEY,
} from "../src/features/editor/layout/editor-storage";
import { createEmptyProject } from "../src/features/editor/engine/engine-core";

test("a different existing recovery copy cannot authorize overwriting unreadable data", () => {
  const data = new Map([
    [PROJECT_STORAGE_KEY, "{current unreadable project"],
    [PROJECT_STORAGE_BACKUP_KEY, "{older unreadable project"],
  ]);
  const original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => { data.set(key, value); },
  } });
  try {
    loadProjectFromStorage();
    const result = saveProjectToStorage(createEmptyProject());
    assert.equal(result.ok, false);
    assert.equal(data.get(PROJECT_STORAGE_KEY), "{current unreadable project");
    assert.equal(data.get(PROJECT_STORAGE_BACKUP_KEY), "{older unreadable project");
  } finally {
    if (original) Object.defineProperty(globalThis, "localStorage", original);
    else delete (globalThis as unknown as { localStorage?: unknown }).localStorage;
  }
});
