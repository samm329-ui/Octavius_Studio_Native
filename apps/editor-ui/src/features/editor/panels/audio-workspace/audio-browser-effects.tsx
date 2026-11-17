"use client";

/**
 * audio-browser-effects.tsx — Effects + Favorites tabs of the audio browser.
 * Shared row rendering; the pin star toggles Favorites (quick insert).
 */

import React from "react";
import { Star } from "lucide-react";
import { cn } from "@/lib/utils";
import type { AudioEffectDef } from "../../data/audio-effects";
import { useAudioEditor } from "./audio-editor-store";

export function EffectRow({
  def,
  onAdd,
}: {
  def: AudioEffectDef;
  onAdd: () => void;
}) {
  const { state, store } = useAudioEditor();
  const pinned = state.favorites.includes(def.kind);
  return (
    <div className="flex items-center justify-between gap-2 px-2 py-1.5 rounded-md bg-[#1B1E28] border border-[#292C37] hover:border-[#383C4A] transition-colors">
      <div className="min-w-0">
        <div className="text-[10px] font-medium text-[#E7E8EF] truncate" title={def.name}>
          {def.name}
        </div>
        <div className="text-[8px] text-[#858A99] leading-snug line-clamp-1" title={def.description}>
          {def.description}
        </div>
      </div>
      <div className="flex items-center gap-1 shrink-0">
        <button
          type="button"
          onClick={() => store.toggleFavorite(def.kind)}
          title={pinned ? "Unpin from Favorites" : "Pin to Favorites"}
          aria-pressed={pinned}
          aria-label={pinned ? `Unpin ${def.name}` : `Pin ${def.name}`}
          className={cn(
            "p-1.5 rounded-md transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60",
            pinned ? "text-[#E9B45B]" : "text-[#5C606E] hover:text-[#E9B45B]",
          )}
        >
          <Star className="w-3.5 h-3.5" fill={pinned ? "currentColor" : "none"} strokeWidth={1.75} />
        </button>
        <button
          type="button"
          onClick={onAdd}
          className="px-2.5 py-1 rounded-md bg-[rgba(167,139,250,0.16)] hover:bg-[rgba(167,139,250,0.26)] text-[#A78BFA] text-[10px] font-medium transition-colors outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60"
        >
          Add
        </button>
      </div>
    </div>
  );
}

export function FavoritesEmptyState() {
  return (
    <div className="p-4 text-center text-[10px] text-[#858A99] space-y-1.5">
      <Star className="w-5 h-5 mx-auto text-[#383C4A]" strokeWidth={1.5} />
      <p className="text-[#A9ACB9] font-medium">No favorites pinned yet</p>
      <p className="text-[#5C606E] leading-snug">
        Pin effects from the Effects tab with the star. Favorites are quick-insert — they reuse the same
        effect definitions and the same processing.
      </p>
    </div>
  );
}
