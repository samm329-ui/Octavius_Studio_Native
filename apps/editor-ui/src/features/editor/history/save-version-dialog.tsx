"use client";

import React, { useState } from "react";
import { X, Plus, Sparkles, Check } from "lucide-react";
import { Button } from "@/components/ui/button";
import { nativeVcsClient } from "../bridge/native-vcs-client";
import { showEditorNotice } from "../editor-notice";

interface SaveVersionDialogProps {
  open: boolean;
  onClose: () => void;
  onSaved: () => Promise<void>;
}

function capturePreviewCanvasBase64(): string | null {
  try {
    const canvas =
      document.querySelector<HTMLCanvasElement>('canvas[data-scope-source="gpu"]') ??
      document.querySelector<HTMLCanvasElement>('canvas');
    if (!canvas || canvas.width === 0 || canvas.height === 0) return null;
    const dataUrl = canvas.toDataURL("image/jpeg", 0.7);
    const prefix = "data:image/jpeg;base64,";
    return dataUrl.startsWith(prefix) ? dataUrl.slice(prefix.length) : null;
  } catch {
    return null;
  }
}

export default function SaveVersionDialog({
  open,
  onClose,
  onSaved,
}: SaveVersionDialogProps) {
  const [name, setName] = useState<string>("");
  const [description, setDescription] = useState<string>("");
  const [saving, setSaving] = useState<boolean>(false);

  // Never resume a half-typed dialog from a previous session.
  React.useEffect(() => {
    if (!open) return;
    setName("");
    setDescription("");
    setSaving(false);
  }, [open]);

  React.useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const handleSave = async (autoDescription: boolean = false) => {
    setSaving(true);
    try {
      const finalName = autoDescription
        ? `Snapshot ${new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}`
        : name.trim() || undefined;

      const thumbnailBase64 = capturePreviewCanvasBase64() ?? undefined;

      const res = await nativeVcsClient.saveVersion({
        message: finalName,
        description: description.trim() || undefined,
        thumbnailBase64,
      });

      if (res) {
        showEditorNotice(
          res.is_new
            ? `Version ${res.summary.sequence_number} saved permanently.`
            : `Project unchanged (already at Version ${res.summary.sequence_number}).`
        );
        setName("");
        setDescription("");
        await onSaved();
      }
    } catch (err) {
      console.error("[SaveVersion] Failed:", err);
      showEditorNotice(`Save failed: ${err instanceof Error ? err.message : err}`);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-[600] pointer-events-auto flex items-center justify-center bg-black/75 backdrop-blur-sm animate-in fade-in duration-150">
      <div className="relative pointer-events-auto w-full max-w-md rounded-xl border border-[#2A2A32] bg-[#141418] p-6 text-white shadow-2xl">
        <div className="flex items-center justify-between pb-4 border-b border-[#2A2A32]">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-[#A78BFA]/20 text-[#A78BFA]">
              <Plus className="h-4 w-4" />
            </div>
            <h3 className="text-sm font-semibold text-white">Save Version</h3>
          </div>
          <button
            onClick={onClose}
            className="rounded-lg p-1 text-[#8A8A96] hover:bg-white/5 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="mt-4 space-y-4">
          <div>
            <label className="text-xs font-medium text-[#8A8A96] block mb-1.5">
              Version Name (optional)
            </label>
            <input
              type="text"
              placeholder="e.g. Cut interview pacing, Color graded intro"
              value={name}
              onChange={(e) => setName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  void handleSave(false);
                }
              }}
              className="w-full rounded-lg border border-[#2A2A32] bg-[#1A1A22] px-3 py-2 text-xs text-white placeholder-[#757582] outline-none focus:border-[#A78BFA]"
              autoFocus
            />
          </div>

          <div>
            <label className="text-xs font-medium text-[#8A8A96] block mb-1.5">
              Description or Notes (optional)
            </label>
            <textarea
              rows={3}
              placeholder="Add details about what was trimmed, added, or resolved in this edit..."
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              className="w-full rounded-lg border border-[#2A2A32] bg-[#1A1A22] p-3 text-xs text-white placeholder-[#757582] outline-none focus:border-[#A78BFA] resize-none"
            />
          </div>
        </div>

        <div className="mt-6 flex items-center justify-between pt-4 border-t border-[#2A2A32]">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => handleSave(true)}
            disabled={saving}
            className="text-xs text-[#8A8A96] hover:text-white"
          >
            Quick Save (Auto Name)
          </Button>

          <div className="flex items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              onClick={onClose}
              disabled={saving}
              className="h-8 border-[#2A2A32] bg-[#1A1A22] text-xs text-[#A0A0B0] hover:bg-[#252530]"
            >
              Cancel
            </Button>
            <Button
              size="sm"
              onClick={() => handleSave(false)}
              disabled={saving}
              className="h-8 bg-[#A78BFA] hover:bg-[#B4A0FB] text-xs font-semibold text-[#1B1430] shadow-none"
            >
              Save Version
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
