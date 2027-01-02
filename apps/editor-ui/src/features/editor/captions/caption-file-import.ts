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
