/**
 * tauri-export-adapter.ts — Native export via Tauri IPC (no WebSocket/HTTP).
 *
 * Same public shapes as `native-export-adapter.ts` (`NativeExportProgress`,
 * `NativeExportResult`) so callers switch transports without changing UI
 * logic. Differences from the WS adapter:
 *
 * - No `hello` handshake, no service discovery, no `ws://127.0.0.1:9876`.
 * - No asset upload: the shell resolves media from disk (asset-protocol URLs,
 *   `file://`, `runtime://sha256:`, plain paths) via
 *   `octavius_media::resolve_media_source`. `blob:` sources still cannot
 *   resolve natively — those jobs fail loudly in Rust instead of rendering
 *   black frames.
 * - No `download_url`: Rust returns a filesystem path; this adapter converts
 *   it to a playable asset-protocol URL via `nativeFileUrl`.
 * - This adapter sends only fps/dimensions/range; the shell freezes its
 *   native project copy at submission (EA-01) and the worker renders that
 *   immutable snapshot — edits made while a job waits in the queue never
 *   change what it renders.
 * - The output format (container, video codec, audio codec, quality) travels in
 *   `octavius_export_start` and is validated by the Rust rulebook before any
 *   rendering happens. Omitted means H.264 in MP4 with AAC, which is what this
 *   adapter always produced before formats were selectable.
 *
 * Backend selection: `resolveExportTransport()` reads
 * `localStorage["octavius.exportBackend"]` (`"tauri-ipc"` | `"legacy-ws"`).
 * Desktop uses Tauri IPC because the legacy loopback WebSocket is outside the
 * desktop CSP. Outside the shell this module
 * always reports unavailable (null) so the browser export path is untouched.
 */

import type { ExportSnapshot } from "./export/types";
import { coerceFormat, defaultFormat, type ExportFormat } from "./export/export-formats";
import { invokeNative, isNativeShell, subscribeNativeEvent } from "../bridge/native-event-bridge";
import { nativeFileUrl } from "../bridge/native-asset-url";
import { canonicalRational } from "../settings/sequence-settings-model";
import type {
  NativeExportProgress,
  NativeExportResult,
} from "./native-export-adapter";

export type ExportTransport = "tauri-ipc" | "legacy-ws";

const FLAG_KEY = "octavius.exportBackend";

/** Desktop IPC is available within the packaged application's CSP. */
export function resolveExportTransport(): ExportTransport {
  if (isNativeShell()) return "tauri-ipc";
  try {
    if (typeof localStorage !== "undefined") {
      const flag = localStorage.getItem(FLAG_KEY);
      if (flag === "tauri-ipc" || flag === "legacy-ws") return flag;
    }
  } catch {
    // Storage unavailable (SSR/tests) — fall through to the safe default.
  }
  return isNativeShell() ? "tauri-ipc" : "legacy-ws";
}

/** Persist the transport choice (devtools / dogfood toggle, not UI). */
export function setExportTransport(transport: ExportTransport): void {
  try {
    localStorage?.setItem(FLAG_KEY, transport);
  } catch {
    // Non-fatal: the next call falls back to the default.
  }
}

interface TauriExportProgressEvent {
  job_id: string;
  name: string;
  progress_0_1: number;
  stage?: string;
  done_frames?: number;
  total_frames?: number;
  /** Stage detail, or a watchdog heartbeat while a non-frame stage runs. */
  message?: string;
}

interface TauriExportDoneEvent {
  job_id: string;
  name: string;
  ok: boolean;
  cancelled: boolean;
  output: string;
  error?: string | null;
}

/**
 * Export via the in-process Tauri pipeline. Returns null outside the shell
 * (caller reports native-unavailable, same contract as `tryNativeExport`).
 *
 * `format` selects the output container, video codec, audio codec and quality.
 * It is optional so every existing caller keeps working: omitted, the shell
 * applies the documented default of H.264 in MP4 with AAC, which is exactly
 * what it did before formats were selectable.
 *
 * An illegal pairing is refused by the shell BEFORE any rendering starts, with a
 * sentence naming the container and the codec, so the failure arrives
 * immediately rather than at the end of a long export. The UI does not offer
 * one in the first place — see `export-formats.ts`.
 */
export async function tryTauriExport(
  snapshot: ExportSnapshot,
  onProgress?: (progress: NativeExportProgress) => void,
  format?: ExportFormat,
  onJobId?: (jobId: string) => void,
): Promise<NativeExportResult | null> {
  if (!isNativeShell()) return null;

  const startedAt = Date.now();
  const invoke = (cmd: string, args?: Record<string, unknown>) => {
    const pending = invokeNative<string>(cmd, args);
    if (!pending) throw new Error("Native shell unavailable");
    return pending;
  };

  // Queue the export. Empty paths = Rust-owned working output
  // (`%TEMP%/native-export/{job_id}.mp4`); the UI copies to the user
  // destination afterwards via the save dialog.
  const chosen = coerceFormat(format ?? defaultFormat());
  // EA-02: exact rational rate from the snapshot; legacy snapshots without
  // fpsNum/fpsDen derive a millihertz rational from the float fps. The
  // integer `fps` arg stays as the legacy mirror only — never authoritative.
  const rateOf = (snap: ExportSnapshot): { num: number; den: number } => {
    if (
      snap.fpsNum &&
      snap.fpsDen &&
      Number.isInteger(snap.fpsNum) &&
      Number.isInteger(snap.fpsDen) &&
      snap.fpsNum > 0 &&
      snap.fpsDen > 0
    ) {
      return canonicalRational(snap.fpsNum, snap.fpsDen);
    }
    const scaled = Math.max(1, Math.round((snap.fps || 30) * 1000));
    return canonicalRational(scaled, 1000);
  };
  const rate = rateOf(snapshot);
  let jobId: string | null = null;
  let finish: ((payload: TauriExportDoneEvent) => void) | null = null;
  const progress = subscribeNativeEvent<TauriExportProgressEvent>(
    "octavius://export-progress",
    (payload) => {
      if (!jobId || payload.job_id !== jobId) return;
      onProgress?.({
        state: payload.stage || "rendering",
        percent: Math.round(payload.progress_0_1 * 100),
        frameIndex: payload.done_frames ?? 0,
        totalFrames: payload.total_frames ?? 0,
        message: payload.message || payload.stage || "",
      });
    },
  );
  const done = subscribeNativeEvent<TauriExportDoneEvent>(
    "octavius://export-done",
    (payload) => {
      if (jobId && payload.job_id === jobId) finish?.(payload);
    },
  );
  let timer: ReturnType<typeof setTimeout> | undefined;
  let registrationTimer: ReturnType<typeof setTimeout> | undefined;
  let settled = false;
  try {
    await Promise.race([
      Promise.all([progress.ready, done.ready]),
      new Promise<never>((_, reject) => {
        registrationTimer = setTimeout(() => reject(new Error("Native export listener registration timed out")), 10000);
      }),
    ]);
    if (registrationTimer !== undefined) clearTimeout(registrationTimer);
    const activeId: string = await invoke("octavius_export_start", {
      outputPath: "",
      assetDir: "",
      fps: Math.max(1, Math.round(rate.num / rate.den)),
      fpsNum: rate.num,
      fpsDen: rate.den,
      width: snapshot.width,
      height: snapshot.height,
      container: chosen.container,
      codec: chosen.codec,
      audioCodec: chosen.audio,
      quality: chosen.quality,
      // Bound the render to the computed work area (frames -> ms, exact
      // rational rate) so the shell no longer exports the whole sequence.
      rangeInMs: (snapshot.startFrame * rate.den * 1000) / rate.num,
      rangeOutMs: (snapshot.endFrame * rate.den * 1000) / rate.num,
    });
    jobId = activeId;
    onJobId?.(activeId);
    return await new Promise<NativeExportResult>((resolve, reject) => {
      const settle = (payload: TauriExportDoneEvent) => {
        if (settled) return;
        settled = true;
        if (timer !== undefined) clearTimeout(timer);
        if (payload.ok && !payload.cancelled && payload.output) {
          resolve({
            downloadUrl: nativeFileUrl(payload.output),
            localPath: payload.output,
            jobId: activeId,
            durationMs: Date.now() - startedAt,
          });
        } else {
          reject(new Error(payload.cancelled ? "Export cancelled" : payload.error || "Tauri export failed"));
        }
      };
      finish = settle;
      let failures = 0;
      const recover = async () => {
        if (settled) return;
        try {
          const pending = invokeNative<Array<{
            id: string; status: "Idle" | "Queued" | "Running" | "Done" | "Failed" | "Cancelled";
            output: string | null; error: string | null;
          }>>("octavius_export_status");
          if (!pending) throw new Error("Native shell unavailable");
          const jobs = await pending;
          if (settled) return;
          const job = jobs.find((entry) => entry.id === activeId);
          if (!job) {
            settled = true;
            reject(new Error(`Export status unknown or expired: ${activeId}`));
            return;
          }
          failures = 0;
          if (job.status === "Done" || job.status === "Failed" || job.status === "Cancelled") {
            settle({
              job_id: activeId, name: "", ok: job.status === "Done",
              cancelled: job.status === "Cancelled", output: job.output ?? "",
              error: job.error,
            });
            return;
          }
        } catch (error) {
          if (settled) return;
          if (++failures >= 3) {
            settled = true;
            reject(new Error(`Export status unavailable for ${activeId}; native work may still be running: ${String(error)}`));
            return;
          }
        }
        if (!settled) timer = setTimeout(() => { void recover(); }, 2000);
      };
      // A completion may precede the start response or its event may be lost.
      void recover();
    });
  } finally {
    settled = true;
    if (registrationTimer !== undefined) clearTimeout(registrationTimer);
    if (timer !== undefined) clearTimeout(timer);
    progress.dispose();
    done.dispose();
  }
}

/** Ask a running Tauri export to stop at the next frame boundary. */
export async function cancelTauriExport(jobId: string): Promise<boolean> {
  const pending = invokeNative<boolean>("octavius_export_cancel", { jobId });
  if (!pending) return false;
  return pending;
}
