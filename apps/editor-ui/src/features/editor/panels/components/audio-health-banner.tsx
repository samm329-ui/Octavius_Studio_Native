/**
 * panels/components/audio-health-banner.tsx
 * ─────────────────────────────────────────────────────────────────────────────
 * Phase 1 (plan Stage A §20): the audio path must never die silently.
 *
 * When a DSP stage emits non-finite samples it quarantines itself (sanitized
 * passthrough) and reports via the dsp-health port channel. This banner
 * surfaces that state in the UI:
 *
 *   ⚠ Noise Reduction produced invalid samples.
 *     The effect has been bypassed to protect playback.
 *     [Bypass Effect] [Reset Effect]
 *
 * instead of the old behavior (audio disappears, user has no idea why).
 */
import { TriangleAlert } from "lucide-react";
import React from "react";
import { onDspHealth, recentDspHealth, type DspHealthEvent } from "../../audio/diagnostics";
import { getAudioEffectDef } from "../../data/audio-effects";

interface AudioHealthBannerProps {
  effects: { id: string; kind: string; enabled?: boolean }[];
  onBypass: (effectId: string) => void;
  onReset: (effectId: string) => void;
}

/** Latest quarantined event per effect instance, newest state wins. */
function collectQuarantined(): DspHealthEvent[] {
  const map = new Map<string, DspHealthEvent>();
  for (const e of recentDspHealth()) {
    if (e.quarantined && e.effectId) map.set(e.effectId, e);
  }
  return [...map.values()];
}

export const AudioHealthBanner: React.FC<AudioHealthBannerProps> = ({ effects, onBypass, onReset }) => {
  const [quarantined, setQuarantined] = React.useState<DspHealthEvent[]>(() => collectQuarantined());

  React.useEffect(() => {
    return onDspHealth(() => setQuarantined(collectQuarantined()));
  }, []);

  if (quarantined.length === 0) return null;

  return (
    <div className="px-1.5 pb-1">
      {quarantined.map((e) => {
        const fx = effects.find((f) => f.id === e.effectId);
        const def = fx ? getAudioEffectDef(fx.kind) : undefined;
        const name = def?.name ?? fx?.kind ?? e.processor;
        const stillApplied = !!fx && fx.enabled !== false;
        return (
          <div
            key={e.effectId}
            className="mb-1 rounded border border-amber-500/40 bg-amber-500/10 px-2 py-1 text-[9px] leading-relaxed text-amber-300"
            role="alert"
          >
            <div className="flex items-start gap-1">
              <TriangleAlert aria-hidden className="mt-0.5 h-3 w-3 flex-none text-amber-400" strokeWidth={2} />
              <span>
                <span className="font-medium">{name}</span> produced invalid samples.
                {stillApplied && " The effect has been bypassed to protect playback."}
              </span>
            </div>
            {fx && (
              <div className="mt-1 flex gap-1">
                <button
                  type="button"
                  onClick={() => onBypass(e.effectId!)}
                  className="rounded border border-amber-500/50 px-1.5 py-0.5 text-[8px] text-amber-200 hover:bg-amber-500/20"
                >
                  Bypass Effect
                </button>
                <button
                  type="button"
                  onClick={() => onReset(e.effectId!)}
                  className="rounded border border-border/40 px-1.5 py-0.5 text-[8px] text-muted-foreground hover:bg-muted/30"
                >
                  Reset Effect
                </button>
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
};
