"use client";

import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Check, X } from "lucide-react";
import { cn } from "@/lib/utils";

interface ToolApprovalCardProps {
  toolName: string;
  args: unknown;
  /** Pre-resolved human description of the pending action. Falls back to the humanized tool name. */
  description?: string | null;
  onApprove: () => void;
  onDeny: () => void;
}

function humanTool(tool?: string): string {
  if (!tool) return "Editor action";
  return tool
    .replace(/_/g, " ")
    .replace(/^(get|set|do|run)\s+/i, "")
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

export function ToolApprovalCard({
  toolName,
  args,
  description,
  onApprove,
  onDeny,
}: ToolApprovalCardProps) {
  const [open, setOpen] = useState(false);
  const actionText = description || humanTool(toolName);
  return (
    <div className="rounded-lg border border-white/[0.07] bg-[#18181B] p-2.5">
      <div className="mb-2 flex items-center justify-between">
        <span className="text-[11px] font-medium text-[#B9A3FF]">
          Approval required
        </span>
        <button
          type="button"
          onClick={() => setOpen((v) => !v)}
          className="text-[11px] text-[#5F5F68] hover:text-[#8B8B94]"
        >
          {open ? "Hide" : "Details"}
        </button>
      </div>
      <div className="text-[12.5px] text-[#E7E7EA]">{actionText}</div>
      {open && (
        <pre className="mt-2 max-h-40 overflow-auto rounded-md bg-black/30 p-2 text-[11px] text-[#8B8B94]">
          {safeStringify(args)}
        </pre>
      )}
      <div className="mt-2.5 flex gap-2">
        <Button
          size="sm"
          onClick={onApprove}
          className={cn(
            "h-7 bg-[#B9A3FF] text-[#14121F] text-[12px] hover:bg-[#C4B5FD]",
          )}
        >
          <Check className="mr-1 h-3.5 w-3.5" /> Approve
        </Button>
        <Button
          size="sm"
          variant="outline"
          onClick={onDeny}
          className="h-7 border-white/10 text-[12px] text-[#8B8B94] hover:text-[#E7E7EA]"
        >
          <X className="mr-1 h-3.5 w-3.5" /> Cancel
        </Button>
      </div>
    </div>
  );
}

function safeStringify(value: unknown): string {
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return String(value);
  }
}
