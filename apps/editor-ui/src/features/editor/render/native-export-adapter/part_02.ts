// Part 2 of the split module (mechanical; logic unchanged).
import type { ExportSubmitMsg, HelloMsg, HelloOkMsg, ServerMessage } from "./part_01";
import { CONNECT_TIMEOUT_MS, HANDSHAKE_TIMEOUT_MS, SCHEMA_VERSION, computeFileHash, convertClip, getRuntimeWsUrl, isStagableSource, replaceBlobUrls, setRuntimeBuildLabel, uploadAllAssets } from "./part_01";
import type { ExportSnapshot } from "../export/types";
import { encodeTransitionParams } from "../../transitions/params";
import { getTransitionDef } from "../../data/video-transitions";


/** camelCase ExportSnapshot → snake_case native wire format.
 *  Exported for the certification harness (scripts/cert) so tests exercise
 *  the exact production conversion path. */
export function convertSnapshot(snapshot: ExportSnapshot): unknown {
  return {
    version: snapshot.version,
    evaluator_version: snapshot.evaluatorVersion,
    scene_revision: snapshot.sceneRevision,
    id: snapshot.id,
    name: snapshot.name,
    fps: snapshot.fps,
    width: snapshot.width,
    height: snapshot.height,
    duration_ms: snapshot.durationMs,
    start_frame: snapshot.startFrame,
    end_frame: snapshot.endFrame,
    total_frames: snapshot.totalFrames,
    background: snapshot.background,
    tracks: snapshot.tracks.map((t) => ({
      id: t.id,
      type: t.type,
      group: t.group,
      name: t.name,
      order: t.order,
      locked: t.locked,
      muted: t.muted,
      hidden: t.hidden,
      clip_ids: t.clipIds,
      solo: t.solo ?? false,
      effects: (t.effects ?? []).map((e) => ({
        id: e.id,
        kind: e.kind,
        params: e.params,
        enabled: e.enabled,
      })),
      format: t.format,
    })),
    clips: snapshot.clips.map((c) => convertClip(c, snapshot.width, snapshot.height)),
    transitions: snapshot.transitions.map((t) => ({
      id: t.id,
      kind: t.kind,
      family: t.family,
      shader: t.shader,
      outgoing_clip_id: t.outgoingClipId,
      incoming_clip_id: t.incomingClipId,
      duration_ms: t.durationMs,
      alignment: t.alignment,
      easing: t.easing,
      // Rust's Transition.params is HashMap<String, f64>: send the ENCODED
      // uniform bag, not the typed project bag (a hex colour would otherwise
      // fail deserialization). resolved_controls remains the authoritative
      // merged bag.
      params: encodeTransitionParams(getTransitionDef(t.kind), t.params),
      resolved_controls: t.resolvedControls,
      reverse: t.reverse,
      placement: t.placement ?? (t.incomingClipId ? "BETWEEN" : "OUT"),
    })),
    keyframes_by_clip: snapshot.keyframesByClip,
    fonts: snapshot.fonts,
    global_grading: snapshot.globalGrading,
    master_volume: snapshot.master_volume ?? 1,
  };
}

// ─── Public API ──────────────────────────────────────────────────────────────

export interface NativeExportProgress {
  state: string;
  percent: number;
  frameIndex: number;
  totalFrames: number;
  message: string;
}

export interface NativeExportResult {
  downloadUrl: string;
  durationMs: number;
  /**
   * Absolute path of the finished file, when the backend wrote to local
   * storage (Tauri IPC). The UI saves through the native dialog with this
   * path instead of fetching a URL the asset protocol may refuse.
   */
  localPath?: string;
}

/**
 * Check if the native export runtime is running.
 */
export async function isNativeRuntimeAvailable(
  timeoutMs = CONNECT_TIMEOUT_MS,
): Promise<boolean> {
  try {
    const ws = new WebSocket(getRuntimeWsUrl());
    return await new Promise<boolean>((resolve) => {
      const timer = setTimeout(() => {
        ws.close();
        resolve(false);
      }, timeoutMs);
      ws.onopen = () => {
        clearTimeout(timer);
        ws.close();
        resolve(true);
      };
      ws.onerror = () => {
        clearTimeout(timer);
        resolve(false);
      };
    });
  } catch {
    return false;
  }
}

/**
 * Export via the native runtime. Returns null if runtime is not available.
 *
 * @param snapshot - The frozen export snapshot from the editor
 * @param onProgress - Progress callback
 * @returns Export result with output path, or null to fall back to browser export
 */
export async function tryNativeExport(
  snapshot: ExportSnapshot,
  onProgress?: (progress: NativeExportProgress) => void,
): Promise<NativeExportResult | null> {
  // 1. Check if runtime is reachable
  const available = await isNativeRuntimeAvailable();
  if (!available) return null;

  // 2. Connect WebSocket
  const ws = new WebSocket(getRuntimeWsUrl());
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => {
      ws.close();
      reject(new Error("WebSocket connection timeout"));
    }, CONNECT_TIMEOUT_MS);
    ws.onopen = () => {
      clearTimeout(timer);
      resolve();
    };
    ws.onerror = () => {
      clearTimeout(timer);
      reject(new Error("Failed to connect to native runtime"));
    };
  });

  // 3. Send hello (no token needed for v1 LocalTrusted mode)
  const helloMsg: HelloMsg = {
    type: "hello",
  };

  const helloResponse = await new Promise<HelloOkMsg>((resolve, reject) => {
    const timer = setTimeout(() => {
      ws.close();
      reject(new Error("Handshake timeout"));
    }, HANDSHAKE_TIMEOUT_MS);

    const handler = (event: MessageEvent) => {
      const msg = JSON.parse(event.data) as ServerMessage;
      if (msg.type === "hello_ok") {
        clearTimeout(timer);
        ws.removeEventListener("message", handler);
        resolve(msg);
      } else if (msg.type === "hello_failed") {
        clearTimeout(timer);
        ws.removeEventListener("message", handler);
        reject(new Error(msg.message));
      }
    };
    ws.addEventListener("message", handler);
    ws.send(JSON.stringify(helloMsg));
  });

  // 4. Upload assets (blob URLs → runtime IDs)
  // ── BUILD IDENTITY: prove which binary is serving this export ────────────
  // A stale manually-started runtime silently serves old code; surface the
  // build identity in the console AND on the progress modal so mismatches
  // are instantly visible.
  try {
    const buildId = helloResponse.build_id ?? "unknown";
    const buildTs = helloResponse.build_timestamp
      ? new Date(helloResponse.build_timestamp * 1000).toISOString().replace("T", " ").slice(0, 19) + " UTC"
      : "unknown";
    const buildLabel = `Runtime v${helloResponse.runtime_version} build ${buildId} compiled ${buildTs}`;
    console.log(`[Export Native] ${buildLabel}`);
    setRuntimeBuildLabel(buildLabel);
  } catch { /* identity is best-effort */ }

  // 5. Upload assets (blob URLs → runtime IDs)
  // ── DIAGNOSTIC: Snapshot Creation Audit ──────────────────────────────────
  // Captures the snapshot state BEFORE uploadAllAssets() processes it.
  // This proves whether runtime:// URIs originate from the engine store
  // or are introduced during snapshot creation / conversion.
  try {
    const snapshotForAudit = snapshot as unknown as Record<string, unknown>;
    const clipsForAudit = snapshotForAudit.clips as Array<Record<string, unknown>> | undefined;
    if (clipsForAudit && clipsForAudit.length > 0) {
      console.log(`[ENGINE_AUDIT] snapshot.clip_count=${clipsForAudit.length}`);
      for (let i = 0; i < Math.min(clipsForAudit.length, 5); i++) {
        const clip = clipsForAudit[i];
        const details = clip.details as Record<string, unknown> | undefined;
        const src = details?.src;
        const clipId = clip.id || clip.clip_id || `<clip_${i}>`;
        if (typeof src === "string") {
          const prefix = src.length > 80 ? src.substring(0, 80) : src;
          console.log(`[ENGINE_AUDIT] clip=${clipId} src=${prefix}`);
        } else {
          console.log(`[ENGINE_AUDIT] clip=${clipId} src=<${typeof src}>`);
        }
      }
    } else {
      console.log(`[ENGINE_AUDIT] snapshot.clip_count=0`);
    }
  } catch (auditErr) {
    console.warn(`[ENGINE_AUDIT] audit failed: ${auditErr}`);
  }
  // ── END DIAGNOSTIC ──────────────────────────────────────────────────────

  let snapshotData: unknown;
  try {
    const mapping = await uploadAllAssets(snapshot, (msg) => {
      onProgress?.({
        state: "preparing",
        percent: 0,
        frameIndex: 0,
        totalFrames: snapshot.totalFrames,
        message: msg,
      });
    });
    // ── DIAGNOSTIC: Upload Result ──────────────────────────────────────────
    console.log(`[UPLOAD_RESULT] mapping.size=${mapping.size}`);
    if (mapping.size === 0) {
      console.log(`[UPLOAD_RESULT] No blob URLs found — using standard conversion`);
    } else {
      console.log(`[UPLOAD_RESULT] Uploaded ${mapping.size} assets, rewriting snapshot...`);
    }
    // ── END DIAGNOSTIC ────────────────────────────────────────────────────

    if (mapping.size > 0) {
      snapshotData = replaceBlobUrls(snapshot, mapping);
    } else {
      snapshotData = convertSnapshot(snapshot);
    }
  } catch (e) {
    ws.close();
    throw new Error(`Asset upload failed: ${e instanceof Error ? e.message : e}`);
  }

  // 5. Submit export
  const jobId = crypto.randomUUID();

  // DIAGNOSTIC: Verify every clip source is runtime-resolvable before sending.
  // Anything that is neither a staged `runtime://` ID nor a remote `http(s):`
  // URL — a leftover `blob:` or an unstaged asset-protocol URL — will fail to
  // resolve in the export runtime, so name it loudly instead of submitting it.
  const snapshotForLog = snapshotData as Record<string, unknown>;
  const clips = snapshotForLog.clips as Array<Record<string, unknown>> | undefined;
  let blobCount = 0;
  let runtimeCount = 0;
  let unstagedNativeCount = 0;
  if (clips) {
    for (const clip of clips) {
      const details = clip.details as Record<string, unknown> | undefined;
      const src = details?.src;
      if (typeof src === "string") {
        if (src.startsWith("blob:")) blobCount++;
        else if (src.startsWith("runtime://sha256:")) runtimeCount++;
        else if (isStagableSource(src)) unstagedNativeCount++;
      }
    }
  }
  console.log(`[NATIVE-EXPORT] Submitting: ${clips?.length ?? 0} clips (${runtimeCount} runtime URIs, ${blobCount} blob URLs, ${unstagedNativeCount} unstaged native)`);
  if (blobCount > 0) {
    console.warn(`[NATIVE-EXPORT-WARN] ${blobCount} clips still have blob: URLs — runtime will fail to resolve them`);
  }
  if (unstagedNativeCount > 0) {
    console.warn(`[NATIVE-EXPORT-WARN] ${unstagedNativeCount} clips still carry native asset URLs that were never staged — runtime will fail to resolve them`);
  }

  const submitMsg: ExportSubmitMsg = {
    type: "export_submit",
    job_id: jobId,
    schema_version: SCHEMA_VERSION,
    project_snapshot: snapshotData,
    export_settings: {
      width: snapshot.width,
      height: snapshot.height,
      fps: Math.round(snapshot.fps),
      codec: "h264",
      container: "mp4",
      quality: "high",
      color_range: "full",
    },
    output_path: `/tmp/export/${jobId}.mp4`,
    diagnostic: true,
  };

  // ── DIAGNOSTIC: capture export snapshot before sending ──────────────────────
  const reproducer = (window as unknown as Record<string, unknown>).__reproducer as
    Record<string, unknown> | undefined;
  if (reproducer?.captureExportSnapshot === true) {
    const snapshotJson = JSON.stringify(snapshotData);
    const sha256 = await computeFileHash(new TextEncoder().encode(snapshotJson).buffer);
    const exportDiag = {
      type: "native-export-snapshot",
      capturedAt: new Date().toISOString(),
      sha256,
      jobId,
      targetFrame: reproducer.diagTargetFrame ?? null,
      targetTimeMs: reproducer.diagTargetTimeMs ?? null,
      projectSnapshot: snapshotData,
      exportSettings: submitMsg.export_settings,
    };
    const blob = new Blob([JSON.stringify(exportDiag, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `native_export_snapshot_${sha256.slice(0, 12)}.json`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    console.log("[DIAG] Exported snapshot saved:", a.download);
  }

  ws.send(JSON.stringify(submitMsg));

  // 6. Wait for completion or failure
  return new Promise<NativeExportResult>((resolve, reject) => {
    let settled = false;

    const settle = (fn: () => void) => {
      if (settled) return;
      settled = true;
      fn();
    };

    const handler = (event: MessageEvent) => {
      const msg = JSON.parse(event.data) as ServerMessage;

      switch (msg.type) {
        case "export_progress":
          onProgress?.({
            state: msg.state,
            percent: msg.percent,
            frameIndex: msg.frame_index,
            totalFrames: msg.total_frames,
            message: msg.message,
          });
          if (msg.message.startsWith("[VERIFY")) {
            console.log(`[NATIVE-RUNTIME] ${msg.message}`);
          }
          break;

        case "export_completed":
          settle(() => {
            ws.removeEventListener("message", handler);
            ws.onclose = null;
            ws.onerror = null;
            ws.close();
            resolve({
              downloadUrl: msg.download_url,
              durationMs: msg.duration_ms,
            });
          });
          break;

        case "export_failed":
          settle(() => {
            ws.removeEventListener("message", handler);
            ws.onclose = null;
            ws.onerror = null;
            ws.close();
            reject(new Error(msg.message));
          });
          break;

        case "export_rejected":
          settle(() => {
            ws.removeEventListener("message", handler);
            ws.onclose = null;
            ws.onerror = null;
            ws.close();
            reject(new Error(`Export rejected: ${msg.message}`));
          });
          break;

        case "export_log":
          if (msg.level === "warning") {
            console.warn(`[runtime:${msg.stage}] ${msg.message}`);
          } else if (msg.level === "error") {
            console.error(`[runtime:${msg.stage}] ${msg.message}`);
          } else {
            console.log(`[runtime:${msg.stage}] ${msg.message}`);
          }
          break;
      }
    };

    ws.addEventListener("message", handler);

    ws.onclose = (ev: CloseEvent) => {
      settle(() => {
        reject(new Error(`WebSocket closed unexpectedly (code ${ev.code})`));
      });
    };

    ws.onerror = () => {
      settle(() => {
        reject(new Error("WebSocket error"));
      });
    };
  });
}
