/**
 * export-workspace/export-client.ts — typed IPC surface for the export page.
 *
 * Command strings stay literal at the invoke site (the repo's bridge-wiring
 * gate reads source text). Every method degrades to null/false outside the
 * native shell rather than inventing a result.
 */

import { invokeNative } from "../bridge/native-event-bridge";
import { coerceCapabilities, type ExportCapabilities } from "../render/export/export-capabilities";
import { qualityScale, type ExportConfiguration } from "../render/export/export-config";

export type NativeInvoke = <T>(
  command: string,
  args?: Record<string, unknown>,
) => Promise<T> | null;

export type ExportStatus = "Idle" | "Queued" | "Running" | "Done" | "Failed" | "Cancelled" | (string & {});

/** Verbatim `ExportJob` wire shape from `octavius_app::export_manager`. */
export interface ExportJobWire {
  id: string;
  name: string;
  status: ExportStatus;
  progress_0_1: number;
  range_in_ms?: number | null;
  range_out_ms?: number | null;
  output?: string | null;
  error?: string | null;
}

export interface ExportProgressWire {
  job_id: string;
  name?: string;
  progress_0_1: number;
  stage?: string;
  message?: string;
  done_frames?: number;
  total_frames?: number;
}

export interface ExportDoneWire {
  job_id: string;
  ok: boolean;
  cancelled?: boolean;
  output?: string;
  error?: string | null;
}

/** Same arguments as the existing start command, plus the authoritative config. */
export interface StartExportArgs {
  outputPath: string;
  assetDir: string;
  fps: number;
  /** Exact rational frame rate (EA-02); authoritative over `fps`. */
  fpsNum: number;
  fpsDen: number;
  width: number;
  height: number;
  container: string;
  codec: string;
  audioCodec: string;
  quality: "low" | "medium" | "high" | "ultra";
  rangeInMs: number;
  rangeOutMs: number;
  config: ExportConfiguration;
}

export function qualityLabel(config: ExportConfiguration, caps: ExportCapabilities | null): StartExportArgs["quality"] {
  const scale = qualityScale(caps, config.video.codec);
  const value = config.video.quality ?? scale.default;
  const span = Math.max(1, scale.max - scale.min);
  const ratio = (value - scale.min) / span;
  if (ratio <= 0.33) return "low";
  if (ratio <= 0.66) return "medium";
  if (ratio <= 0.9) return "high";
  return "ultra";
}

function gcd(a: number, b: number): number {
  let x = Math.abs(a);
  let y = Math.abs(b);
  while (y !== 0) {
    const t = y;
    y = x % y;
    x = t;
  }
  return x || 1;
}

/**
 * Exact rational for a float frame rate (EA-02): broadcast presets snap to
 * their exact rationals, anything else becomes a millihertz rational.
 * Mirrors `ner_protocol::messages::rational_from_f64`.
 */
export function rationalFromFrameRate(fps: number): { num: number; den: number } {
  // Phase 4 D7: unified invalid fallback 30/1 (matches Rust protocol).
  if (!Number.isFinite(fps) || fps <= 0) return { num: 30, den: 1 };
  const presets: Array<[number, number, number]> = [
    [24, 24, 1],
    [25, 25, 1],
    [25.5, 51, 2],
    [30, 30, 1],
    [48, 48, 1],
    [50, 50, 1],
    [60, 60, 1],
    [120, 120, 1],
    [23.976, 24000, 1001],
    [29.97, 30000, 1001],
    [59.94, 60000, 1001],
    [23.98, 24000, 1001],
  ];
  for (const [preset, num, den] of presets) {
    if (Math.abs(preset - fps) < 0.0005 || Math.abs(num / den - fps) < 1e-6) {
      return { num, den };
    }
  }
  const scaled = Math.round(fps * 1000);
  const g = gcd(scaled, 1000);
  return { num: scaled / g, den: 1000 / g };
}

/** Build start arguments from the canonical config; no second source of truth. */
export function startArgsFromConfig(
  config: ExportConfiguration,
  source: {
    width: number | null; height: number | null; fps: number | null; durationMs: number | null;
    fpsNum?: number | null; fpsDen?: number | null;
  },
  caps: ExportCapabilities | null,
): StartExportArgs {
  // Phase 4 D7: when the config rate still mirrors the source sequence's
  // exact pair, preserve that pair verbatim (gcd-canonicalized) instead of
  // re-deriving it from the rounded float shadow. An explicitly changed
  // config rate wins over the source pair.
  const configRate = config.video.frameRate || source.fps || 30;
  const sn = source.fpsNum;
  const sd = source.fpsDen;
  const sourcePair =
    sn != null && sd != null &&
    Number.isInteger(sn) && Number.isInteger(sd) &&
    sn > 0 && sd > 0
      ? (() => { const g = gcd(sn, sd); return { num: sn / g, den: sd / g }; })()
      : null;
  const rate =
    sourcePair && Math.abs(configRate - sourcePair.num / sourcePair.den) < 0.0005
      ? sourcePair
      : rationalFromFrameRate(configRate);
  return {
    outputPath: config.output.directory,
    assetDir: "",
    fps: Math.max(1, Math.round(rate.num / rate.den)),
    fpsNum: rate.num,
    fpsDen: rate.den,
    width: config.video.width,
    height: config.video.height,
    container: config.container,
    codec: config.video.codec,
    audioCodec: config.audio.codec,
    quality: qualityLabel(config, caps),
    rangeInMs: 0,
    rangeOutMs: Math.max(0, source.durationMs ?? 0),
    config,
  };
}

function settle<T>(pending: Promise<T> | null): Promise<T | null> {
  return pending ?? Promise.resolve(null);
}

export function fetchCapabilities(invoke: NativeInvoke = invokeNative): Promise<ExportCapabilities | null> {
  return settle(invoke<unknown>("octavius_export_capabilities")).then((raw) =>
    raw === null ? null : coerceCapabilities(raw),
  );
}

export function fetchExportStatus(invoke: NativeInvoke = invokeNative): Promise<ExportJobWire[]> {
  return settle(invoke<unknown>("octavius_export_status")).then((raw) =>
    Array.isArray(raw) ? (raw as ExportJobWire[]) : [],
  );
}

export function startExport(args: StartExportArgs, invoke: NativeInvoke = invokeNative): Promise<string | null> {
  return settle(invoke<string>("octavius_export_start", { ...args }));
}

export function cancelExport(jobId: string, invoke: NativeInvoke = invokeNative): Promise<boolean> {
  return settle(invoke<boolean>("octavius_export_cancel", { jobId })).then((ok) => ok === true);
}

export interface PreviewFrame {
  pngBase64: string;
  width: number;
  height: number;
}

/** `octavius_render_frame` → base64 PNG (no data-url prefix on the wire). */
let exportPreviewRequestId = 0;
export function nextExportPreviewRequestId(): number {
  exportPreviewRequestId = Math.max(exportPreviewRequestId + 1, Date.now() * 1000);
  return exportPreviewRequestId;
}

export function cancelExportPreview(reqId: number): void {
  void invokeNative("octavius_cancel_export_preview", { reqId })?.catch(() => {});
}

export function renderPreviewFrame(
  timeMs: number,
  width: number,
  height: number,
  invoke: NativeInvoke = invokeNative,
  reqId: number = nextExportPreviewRequestId(),
): Promise<PreviewFrame | null> {
  return settle(
    invoke<{ png_base64?: string; pngBase64?: string; width?: number; height?: number }>(
      "octavius_render_frame",
      { timeMs, width, height, reqId, reason: "export-workspace-preview" },
    ),
  ).then((frame) => {
    if (!frame) return null;
    const base64 = frame.png_base64 ?? frame.pngBase64;
    if (typeof base64 !== "string" || base64.length === 0) {
      throw new Error("Export preview returned no image data.");
    }
    return {
      pngBase64: base64,
      width: typeof frame.width === "number" ? frame.width : width,
      height: typeof frame.height === "number" ? frame.height : height,
    };
  });
}
