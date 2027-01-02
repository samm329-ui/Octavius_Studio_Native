/**
 * Caption file import (SRT / WebVTT) into plain cue records.
 *
 * Pure and self-contained: no state, no UI, no native calls. Cue times are
 * milliseconds; conversion into the project's time representation happens at
 * the caller. Malformed cues are skipped with a warning, never silently.
 */

export interface ImportedCue {
  startMs: number;
  endMs: number;
  text: string;
  id?: string;
  settings?: string;
}

export interface ParsedCaptionFile {
  format: "srt" | "vtt";
  cues: ImportedCue[];
  warnings: string[];
}

const TIMESTAMP = /^(?:(\d{1,4}):)?(\d{1,2}):(\d{2})[.,](\d{1,3})$/;

/** `[HH:]MM:SS[,.]mmm` → milliseconds, or null. */
export function parseTimestamp(raw: string): number | null {
  const m = TIMESTAMP.exec(raw.trim());
  if (!m) return null;
  const [, h = "0", mi, se, frac] = m;
  const minutes = Number(mi);
  const seconds = Number(se);
  if (minutes >= 60 || seconds >= 60) return null;
  return ((Number(h) * 60 + minutes) * 60 + seconds) * 1000 + Number(frac.padEnd(3, "0"));
}

export function detectCaptionFormat(content: string): "srt" | "vtt" | null {
  const head = content.replace(/^\uFEFF/, "").trimStart();
  if (/^WEBVTT([ \t\r\n]|$)/.test(head)) return "vtt";
  if (head.includes("-->")) return "srt";
  return null;
}

function normalize(content: string): string {
  return content.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
}

/**
 * SRT indexes make a missing blank separator recoverable: when a timing line
 * follows a numeric index line inside an open cue, close the cue before that
 * index. WebVTT cue ids are arbitrary text, so no reliable boundary exists
 * there and the merge behaviour is left documented.
 */
function injectCueBoundaries(content: string, format: "srt" | "vtt"): string {
  if (format !== "srt") return content;
  const lines = content.split("\n");
  const out: string[] = [];
  for (const line of lines) {
    const prev = out[out.length - 1];
    if (line.includes("-->") && prev !== undefined && /^\d+$/.test(prev.trim())) {
      const lastBlank = out.lastIndexOf("");
      const openCue = out.slice(lastBlank + 1, -1).some((l) => l.includes("-->"));
      if (openCue) {
        out.pop();
        out.push("", prev);
      }
    }
    out.push(line);
  }
  return out.join("\n");
}

function parseBlocks(content: string, format: "srt" | "vtt"): ParsedCaptionFile {
  const cues: ImportedCue[] = [];
  const warnings: string[] = [];
  const blocks = injectCueBoundaries(normalize(content), format).split(/\n{2,}/);
  blocks.forEach((block, index) => {
    const lines = block.split("\n");
    if (format === "vtt") {
      const first = lines[0].trim();
      if (first.startsWith("WEBVTT") || first.startsWith("NOTE") || first.startsWith("STYLE") || first.startsWith("REGION")) {
        return;
      }
    }
    const timingAt = lines.findIndex((line) => line.includes("-->"));
    if (timingAt < 0) {
      if (block.trim().length > 0) warnings.push(`block ${index + 1}: no timing line, skipped`);
      return;
    }
    const [rawStart, rawEnd = "", ...rest] = lines[timingAt].split("-->");
    const startMs = parseTimestamp(rawStart);
    const endToken = rawEnd.trim().split(/\s+/)[0] ?? "";
    let endMs = parseTimestamp(endToken);
    if (startMs === null || endMs === null) {
      warnings.push(`block ${index + 1}: invalid timestamp, skipped`);
      return;
    }
    if (endMs <= startMs) {
      warnings.push(`block ${index + 1}: end <= start, clamped to 1 ms`);
      endMs = startMs + 1;
    }
    const settings = rawEnd.trim().slice(endToken.length).trim();
    const idLine = timingAt > 0 ? lines[timingAt - 1].trim() : "";
    const text = lines.slice(timingAt + 1).join("\n").replace(/\n+$/, "");
    cues.push({
      startMs,
      endMs,
      text,
      ...(idLine ? { id: idLine } : {}),
      ...(settings ? { settings } : {}),
    });
    void rest;
  });
  return { format, cues, warnings };
}

export function parseSrt(content: string): ParsedCaptionFile {
  return parseBlocks(content, "srt");
}

export function parseVtt(content: string): ParsedCaptionFile {
  return parseBlocks(content, "vtt");
}

/** Detect and parse; unknown content yields an empty SRT result with a warning. */
export function parseCaptionFile(content: string): ParsedCaptionFile {
  const format = detectCaptionFormat(content);
  if (format === "vtt") return parseVtt(content);
  if (format === "srt") return parseSrt(content);
  return { format: "srt", cues: [], warnings: ["unrecognized caption file"] };
}
