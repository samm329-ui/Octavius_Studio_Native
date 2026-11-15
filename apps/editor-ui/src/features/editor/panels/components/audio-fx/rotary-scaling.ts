/**
 * rotary-scaling.ts — shared parameter→knob mapping rules used by the
 * AudioFxCard (rotary presentation) and the AudioEffectExpandedEditor.
 * Registry controls carry only min/max/default — these rules decide display
 * treatment: Hz-like controls get logarithmic scaling, gain/pan/boost/cut get
 * bipolar zero emphasis.
 */

import type { AudioEffectControl } from "../../../data/audio-effects";
import type { RotaryScaling } from "./rotary-control";

export function scalingForControl(ctrl: AudioEffectControl): RotaryScaling {
  const unit = (ctrl.unit ?? "").toLowerCase();
  const key = ctrl.key.toLowerCase();
  if (unit === "hz") return "log";
  if (key.endsWith("hz") || key.includes("freq") || key.includes("cutoff") || key.includes("crossover")) {
    return "log";
  }
  return "linear";
}

export function isBipolarControl(ctrl: AudioEffectControl): boolean {
  const key = ctrl.key.toLowerCase();
  const label = (ctrl.label ?? "").toLowerCase();
  if (
    key.includes("gain") ||
    key.includes("pan") ||
    key.includes("boost") ||
    key.includes("cut") ||
    key === "balance" ||
    key.includes("offset")
  ) {
    return true;
  }
  if (label.includes("gain") || label.includes("pan") || label.includes("boost")) return true;
  const def = ctrl.default;
  return ctrl.min !== undefined && ctrl.max !== undefined && def === 0 && ctrl.min < 0 && ctrl.max > 0;
}
