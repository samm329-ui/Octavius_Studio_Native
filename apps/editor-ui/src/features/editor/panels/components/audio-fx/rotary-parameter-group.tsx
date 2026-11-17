/**
 * rotary-parameter-group.tsx — RotaryParameterGroup.
 *
 * Labeled group of rotary controls for expanded effect editors. Handles the
 * 1–6 column flow layout, the group title, and the hairline separators.
 */

import React from "react";

export function RotaryParameterGroup({
  title,
  children,
  right,
}: {
  title?: string;
  children: React.ReactNode;
  right?: React.ReactNode;
}) {
  return (
    <section className="border-t border-[#20222D] first:border-t-0 pt-2 first:pt-0">
      {(title || right) && (
        <div className="flex items-center justify-between px-1 pb-1.5">
          <h4 className="text-[8.5px] font-bold text-[#A78BFA]/90">
            {title}
          </h4>
          {right && <div className="flex items-center gap-1">{right}</div>}
        </div>
      )}
      <div className="flex flex-wrap items-start gap-x-2 gap-y-3 px-1 pb-2">{children}</div>
    </section>
  );
}
