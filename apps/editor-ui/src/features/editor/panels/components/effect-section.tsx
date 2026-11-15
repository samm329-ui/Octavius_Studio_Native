/**
 * panels/components/effect-section.tsx
 * Collapsible section accordion components for effect and property rows.
 */

"use client";

import React, { useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { StudioSection } from "@/components/ui/studio";

/**
 * Canonical collapsible section header (StudioSection).
 * Kept as a named export for backwards compatibility — prefer
 * `StudioSection` from "@/components/ui/studio" in new code.
 */
export const EffectSection: typeof StudioSection = StudioSection;

/**
 * Phase B card polish: secondary controls collapse behind an "Advanced â–¾"
 * disclosure (default CLOSED â€” "fewer simultaneous controls"). Pure UI
 * grouping: the same control rows render inside; DSP metadata is untouched.
 */
export const AdvancedSection: React.FC<{
  label: React.ReactNode;
  children: React.ReactNode;
}> = ({ label, children }) => {
  const [open, setOpen] = useState(false);
  return (
    <div className="mt-1 pt-0.5 border-t border-border/20">
      <div
        role="button"
        tabIndex={0}
        onClick={() => setOpen(!open)}
        onKeyDown={(e) => e.key === 'Enter' && setOpen(!open)}
        className="flex items-center gap-1 text-[8px] ui-monospace text-muted-foreground/60 hover:text-white/80 cursor-pointer select-none py-0.5"
      >
        {open ? <ChevronDown className="w-2 h-2" /> : <ChevronRight className="w-2 h-2" />}
        <span>{label}</span>
      </div>
      {open && <div className="space-y-0.5 mt-0.5">{children}</div>}
    </div>
  );
};


