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
    <div className="flex items-center justify-between p-1.5 rounded bg-[#171920]/60 border border-white/5 hover:border-[#A78BFA]/30 gap-1.5">
      <div className="min-w-0">
        <div className="text-[9.5px] font-medium text-foreground truncate" title={def.name}>
          {def.name}
        </div>
        <div className="text-[7.5px] text-muted-foreground/80 leading-snug line-clamp-1" title={def.description}>
          {def.description}
        </div>
      </div>
      <div className="flex items-center gap-1 shrink-0">
        <button
          onClick={() => store.toggleFavorite(def.kind)}
          title={pinned ? "Unpin from Favorites" : "Pin to Favorites"}
          className={cn(
            "p-1 rounded transition-colors",
            pinned ? "text-[#FBBF24]" : "text-muted-foreground/40 hover:text-[#FBBF24]",
          )}
        >
          <Star className="w-3.5 h-3.5" fill={pinned ? "currentColor" : "none"} />
        </button>
        <button
          onClick={onAdd}
          className="px-2 py-0.5 rounded bg-[#A78BFA]/20 hover:bg-[#A78BFA]/30 text-[#A78BFA] text-[9px] font-semibold"
        >
          Add
        </button>
      </div>
    </div>
  );
}

export function FavoritesEmptyState() {
  return (
    <div className="p-3 text-center text-[9.5px] text-muted-foreground/70 space-y-1">
      <Star className="w-5 h-5 mx-auto text-muted-foreground/40" />
      <p>No favorites pinned yet.</p>
      <p className="text-muted-foreground/50">
        Pin effects from the Effects tab with the star. Favorites are quick-insert — they reuse the same
        effect definitions and the same processing.
      </p>
    </div>
  );
}
