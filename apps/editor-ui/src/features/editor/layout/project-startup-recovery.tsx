"use client";

import { useState } from "react";
import { nativePersistenceClient } from "../bridge/native-persistence-client";
import { hydrateFromNativeProject } from "../bridge/native-authority-hydrate";
import { runProjectSwitch } from "../bridge/project-switch";
import { setProjectSessionState } from "../bridge/project-session-safety";
import { isNativeShell } from "../bridge/native-event-bridge";
import { initializeProjectMedia } from "../bridge/initialize-project-media";
import { preserveProjectForRecovery, PROJECT_STORAGE_KEY, PROJECT_STORAGE_BACKUP_KEY } from "./editor-storage";

/** No editing surface is mounted until a project has been restored. */
export function ProjectStartupRecovery({ reason }: { reason: string }) {
  const [message, setMessage] = useState(reason);
  const [busy, setBusy] = useState(false);

  async function openProject() {
    setBusy(true);
    try {
      const picker = await nativePersistenceClient.beginProjectIo("open");
      if (!picker) return;
      if (!preserveProjectForRecovery()) {
        setMessage("The existing recovery copy differs from the saved project or storage is unavailable. Preserve both copies before opening another project.");
        return;
      }
      const loaded = await runProjectSwitch(async () => {
        const result = await nativePersistenceClient.loadProject(picker.token);
        if (result) await hydrateFromNativeProject(result.project);
        return result;
      });
      if (!loaded) throw new Error("The selected project could not be opened.");
      setProjectSessionState({ status: "ready" });
      void initializeProjectMedia();
    } catch (error) {
      setMessage(error instanceof Error ? error.message : "Project recovery failed. Stored data remains protected.");
    } finally {
      setBusy(false);
    }
  }

  async function copyStoredData() {
    try {
      const data = {
        project: localStorage.getItem(PROJECT_STORAGE_KEY),
        recovery: localStorage.getItem(PROJECT_STORAGE_BACKUP_KEY),
      };
      await navigator.clipboard.writeText(JSON.stringify(data));
      setMessage("Stored project and recovery data copied to the clipboard.");
    } catch {
      setMessage("Could not copy stored data. Keep this window open and check storage access.");
    }
  }

  return (
    <main className="flex min-h-screen items-center justify-center bg-background p-6 text-foreground">
      <section className="max-w-lg space-y-4" role="alert">
        <h1 className="text-xl font-semibold">Project recovery required</h1>
        <p>{message}</p>
        <p>Editing and saving are paused to protect your stored project.</p>
        <div className="flex flex-wrap gap-3">
          <button disabled={busy} onClick={() => window.location.reload()}>Retry startup</button>
          {isNativeShell() && <button disabled={busy} onClick={() => void openProject()}>Open project file</button>}
          <button disabled={busy} onClick={() => void copyStoredData()}>Copy stored data</button>
        </div>
      </section>
    </main>
  );
}
