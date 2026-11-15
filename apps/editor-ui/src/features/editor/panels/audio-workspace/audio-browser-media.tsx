"use client";

/**
 * audio-browser-media.tsx — the Media tab of the audio browser:
 * audio uploads + bin folders. Click adds to the timeline at the playhead.
 */

import React, { useMemo, useState } from "react";
import {
  FileAudio,
  Folder,
  ChevronDown,
  ChevronRight,
  Upload,
} from "lucide-react";
import { useUploadStore, addFileToTimeline } from "@/store/upload-store";
import { showEditorNotice } from "../../editor-notice";

const fmtDuration = (sec?: number): string => {
  if (sec == null || !Number.isFinite(sec)) return "—";
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${m}:${String(s).padStart(2, "0")}`;
};

export function MediaTab({ searchQuery }: { searchQuery: string }) {
  const { uploads, folders } = useUploadStore();
  const [expandedBins, setExpandedBins] = useState<Record<string, boolean>>({});

  const audioUploads = useMemo(
    () => uploads.filter((u) => u.type === "audio"),
    [uploads],
  );

  const bins = useMemo(() => {
    const audioFolderIds = new Set(
      audioUploads.map((u) => u.folderId).filter((v): v is string => !!v),
    );
    return folders
      .filter((f) => audioFolderIds.has(f.id))
      .map((f) => ({ ...f, items: audioUploads.filter((u) => u.folderId === f.id) }));
  }, [audioUploads, folders]);

  const filteredUploads = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return audioUploads;
    return audioUploads.filter((u) => u.fileName.toLowerCase().includes(q));
  }, [audioUploads, searchQuery]);

  const insertUpload = async (upload: (typeof audioUploads)[number]) => {
    const res = await addFileToTimeline(upload);
    showEditorNotice(
      res.success ? `Added ${upload.fileName} to timeline` : res.error ?? "Insert failed",
    );
  };

  return (
    <>
      {filteredUploads.length === 0 ? (
        <div className="p-3 text-center text-[9.5px] text-muted-foreground/70 space-y-1.5">
          <Upload className="w-5 h-5 mx-auto text-muted-foreground/40" />
          <p>{audioUploads.length === 0 ? "No audio imported yet." : "No audio matches the search."}</p>
          <p className="text-muted-foreground/50">Import audio from the Media panel or drag it onto the timeline.</p>
        </div>
      ) : (
        filteredUploads.map((u) => (
          <button
            key={u.id}
            onClick={() => void insertUpload(u)}
            title="Add to timeline at the playhead"
            className="w-full p-1.5 rounded bg-[#171920]/60 hover:bg-[#171920] border border-white/5 hover:border-[#A78BFA]/30 flex items-center gap-2 cursor-pointer text-left transition-colors"
          >
            <div className="w-7 h-7 rounded bg-[#A78BFA]/15 flex items-center justify-center text-[#A78BFA] shrink-0 border border-[#A78BFA]/25">
              <FileAudio className="w-4 h-4" />
            </div>
            <div className="flex-1 min-w-0">
              <div className="text-[10px] font-medium text-foreground truncate">{u.fileName}</div>
              <div className="text-[9px] text-muted-foreground flex items-center justify-between gap-2">
                <span>{fmtDuration(u.duration)}</span>
                <span className="text-[#A78BFA]/70">{u.status === "completed" ? "Ready" : u.status}</span>
              </div>
            </div>
          </button>
        ))
      )}

      {bins.length > 0 && (
        <div className="pt-2">
          <div className="px-1 pb-1 text-[9px] font-semibold text-muted-foreground/70 uppercase tracking-wider">
            Bins ({bins.length})
          </div>
          {bins.map((bin) => {
            const isExp = expandedBins[bin.id] ?? false;
            return (
              <div key={bin.id}>
                <button
                  onClick={() => setExpandedBins((prev) => ({ ...prev, [bin.id]: !prev[bin.id] }))}
                  className="w-full flex items-center justify-between px-2 py-1 rounded hover:bg-white/5 text-[10px] text-muted-foreground hover:text-foreground"
                >
                  <span className="flex items-center gap-1.5 truncate">
                    {isExp ? <ChevronDown className="w-2.5 h-2.5" /> : <ChevronRight className="w-2.5 h-2.5" />}
                    <Folder className="w-3 h-3 text-[#A78BFA]/80 shrink-0" />
                    <span className="truncate">{bin.name}</span>
                  </span>
                  <span className="text-[8.5px] text-muted-foreground/60">{bin.items.length}</span>
                </button>
                {isExp && (
                  <div className="pl-7 pr-1 py-0.5 space-y-0.5">
                    {bin.items.map((u) => (
                      <button
                        key={u.id}
                        onClick={() => void insertUpload(u)}
                        className="flex items-center gap-1.5 w-full text-left py-0.5 text-[9px] text-muted-foreground/80 hover:text-foreground truncate"
                      >
                        <FileAudio className="w-2.5 h-2.5 shrink-0" />
                        <span className="truncate">{u.fileName}</span>
                      </button>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </>
  );
}
