"use client";

import { useState, useCallback } from "react";
import { Dialog, DialogContent, DialogTitle, DialogDescription } from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { CircleCheckIcon, XIcon, Loader2, Package, Film, FileText } from "lucide-react";
import { runConnectorExport, downloadConnectorPackage, type ConnectorExportResult } from "./interchange/adapter";

type ExportState = "idle" | "analyzing" | "staging" | "baking" | "packaging" | "done" | "error";

interface ConnectorExportModalProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  destination: "premiere" | "resolve";
}

export function ConnectorExportModal({ open, onOpenChange, destination }: ConnectorExportModalProps) {
  const [state, setState] = useState<ExportState>("idle");
  const [progress, setProgress] = useState(0);
  const [detail, setDetail] = useState("");
  const [result, setResult] = useState<ConnectorExportResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  const label = destination === "premiere" ? "Premiere Pro" : "DaVinci Resolve";

  const handleExport = useCallback(async () => {
    setState("analyzing");
    setProgress(5);
    setDetail("Analyzing timeline â€” classifying clips, transitions, effectsâ€¦");
    setError(null);
    setResult(null);
    try {
      // Staging + bakes + package are handled inside runConnectorExport
      // It logs progress via console; we mirror high-level stages here.
      setState("staging");
      setProgress(20);
      setDetail("Staging media assets (hashing, checking runtime)â€¦");

      const res = await runConnectorExport({ destination });

      // runConnectorExport already did staging â†’ bakes â†’ package
      // If we are here, package succeeded (either runtime or client)
      setState("packaging");
      setProgress(90);
      setDetail(res.mode === "runtime" ? "Package assembled with media + baked visuals via native runtime" : "Package assembled (media via relink, baked visuals flagged)");

      setResult(res);
      setState("done");
      setProgress(100);
      setDetail(res.mode === "runtime" ? "Ready â€” includes original media + baked ProRes" : "Ready â€” XML + manifest + SRT (media via relink)");
    } catch (e) {
      setState("error");
      setError(e instanceof Error ? e.message : String(e));
      setDetail("Export failed");
    }
  }, [destination]);

  const handleDownload = async () => {
    if (!result) return;
    await downloadConnectorPackage(result);
  };

  const handleOpenChange = (next: boolean) => {
    if (!next) {
      // Reset when closing after done/error so next open starts fresh
      if (state === "done" || state === "error") {
        setState("idle");
        setProgress(0);
        setDetail("");
        setResult(null);
        setError(null);
      }
    }
    onOpenChange(next);
  };

  // Auto-start when modal opens
  if (open && state === "idle") {
    // Defer to next tick so state updates don't happen during render
    setTimeout(() => handleExport(), 0);
  }

  const isRunning = state === "analyzing" || state === "staging" || state === "baking" || state === "packaging";
  const isDone = state === "done" && !!result;

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent showCloseButton={false} className="flex h-[620px] flex-col gap-0 bg-background p-0 sm:max-w-[720px]">
        <DialogTitle className="sr-only">Export to {label}</DialogTitle>
        <DialogDescription className="sr-only">Octavius Connector package for {label}</DialogDescription>
        <XIcon onClick={() => handleOpenChange(false)} className="absolute right-4 top-5 h-5 w-5 text-zinc-400 hover:cursor-pointer hover:text-zinc-500" />
        <div className="flex h-16 items-center border-b px-4 font-medium">
          Export for {label}
        </div>

        {isDone && result ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-4 p-6">
            <CircleCheckIcon className="h-10 w-10 text-green-500" />
            <div className="font-bold text-lg">Package ready</div>
            <div className="text-sm text-muted-foreground text-center">
              {result.mode === "runtime" ? "Self-contained ZIP â€” no manual relinking needed for staged media. Baked ProRes included." : "ZIP with XML + manifest + SRT â€” relink media folder in host NLE."}
            </div>
            <div className="w-full max-w-[560px] rounded-md border bg-zinc-900/50 p-3 text-xs font-mono">
              <div className="flex items-center gap-2 text-zinc-300"><Package className="h-3.5 w-3.5" /> {result.zipFilename} ({(result.zipBlob.size / 1024 / 1024).toFixed(2)} MB) â€” {result.mode}</div>
              <div className="mt-2 space-y-1 text-zinc-400">
                {result.summaryLines.map((l, i) => (
                  <div key={i} className="flex gap-2"><span className="text-zinc-600">Â·</span> {l}</div>
                ))}
              </div>
              {result.manifestJson && (
                <div className="mt-2 flex gap-3 text-[11px]">
                  <span className="flex items-center gap-1"><FileText className="h-3 w-3" /> manifest.json</span>
                  <span className="flex items-center gap-1"><Film className="h-3 w-3" /> project.xml</span>
                </div>
              )}
            </div>
            <div className="flex gap-2">
              <Button onClick={handleDownload}>Download ZIP</Button>
              <Button variant="outline" onClick={() => handleOpenChange(false)}>Close</Button>
            </div>
            <div className="text-[11px] text-zinc-500 text-center max-w-[520px]">
              Premiere: File â†’ Import â†’ project.xml â†’ auto-relink to media/. Resolve: File â†’ Import AAF/EDL/XML â†’ project.xml (media search = media/). Baked visuals are in baked/ as ProRes 4444 with alpha.
            </div>
          </div>
        ) : state === "error" ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-4 p-6">
            <div className="text-red-400 font-bold">Export failed</div>
            <div className="text-sm text-muted-foreground max-w-[520px] text-center">{error}</div>
            <div className="flex gap-2">
              <Button onClick={handleExport}>Retry</Button>
              <Button variant="outline" onClick={() => handleOpenChange(false)}>Close</Button>
            </div>
          </div>
        ) : (
          <div className="flex flex-1 flex-col items-center justify-center gap-6 p-6">
            <div className="text-5xl font-semibold">{Math.floor(progress)}%</div>
            <div className="font-bold">{detail || "Preparingâ€¦"}</div>
            <div className="flex items-center gap-2 text-sm text-zinc-500">
              <Loader2 className="h-4 w-4 animate-spin" />
              {state === "analyzing" && "Classifying timeline â€” TransferPlan"}
              {state === "staging" && "Hashing & staging original media (SHA-256)"}
              {state === "baking" && "Rendering baked visuals â†’ ProRes 4444"}
              {state === "packaging" && "Assembling ZIP â€” media + baked + XML + manifest"}
              {state === "idle" && "Startingâ€¦"}
            </div>
            <div className="w-64">
              <div className="h-2 overflow-hidden rounded-full bg-zinc-800">
                <div className="h-full rounded-full bg-[#A78BFA] transition-[width] duration-300" style={{ width: `${progress}%` }} />
              </div>
            </div>
            <div className="text-xs text-zinc-600">Octavius is source of truth â€” Premiere/Resolve receive native, translated, or baked representations. Nothing disappears silently.</div>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
