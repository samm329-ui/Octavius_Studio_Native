/**
 * audio-effects/registry.ts
 * Master dictionary, discovery, and query functions for audio effects.
 */

import type { AudioEffectCategory, AudioEffectDef } from "./types";
import { hzRulesFromControls, type ParamRule } from "./param-rules";
import type { AutomationBinding } from "../../audio/automation/types";

import { AMPLIFY_GAIN, PEAK_NORMALIZE, LOUDNESS_NORMALIZE, CHANNEL_VOLUME } from "./categories/volume";
import { BASS_TREBLE, PARAMETRIC_EQ, GRAPHIC_EQ, SCIENTIFIC_FILTER, STANDALONE_FILTER, FFT_FILTER, SIMPLE_EQ, NOTCH_FILTER } from "./categories/eq";
import { COMPRESSOR, TUBE_COMPRESSOR, LIMITER, NOISE_GATE, EXPANDER, DE_ESSER, MULTIBAND_COMPRESSOR, DYNAMICS_RACK } from "./categories/dynamics";
import { DE_HUM, SPECTRAL_NOISE_REDUCTION, SPEECH_FOCUS, DE_CLICK, DE_REVERB, VOCAL_ENHANCER } from "./categories/cleanup";
import { STEREO_TOOLS, CHANNEL_MIXER, AMBISONICS_PANNER, BINAURALIZER } from "./categories/spatial";
import { REVERB, DELAY_ECHO, MULTITAP_DELAY, ANALOG_DELAY, CHORUS, FLANGER, PHASER } from "./categories/delay-reverb";
import { SATURATION, PITCH_SHIFT, TIME_STRETCH, LOUDNESS_METER, SPECTRUM_ANALYZER, FILMCRAFT_DISTORTION, GUITAR_SUITE, MASTERING, SURROUND_REVERB } from "./categories/creative";

// REGISTRY
// ═════════════════════════════════════════════════════════════════════════════

export const AUDIO_CATEGORY_ORDER: AudioEffectCategory[] = [
  "volume", "eq", "dynamics", "cleanup", "spatial", "time-pitch", "creative", "analysis",
];

export const AUDIO_CATEGORY_LABELS: Record<AudioEffectCategory, string> = {
  "volume": "Volume",
  "eq": "EQ",
  "dynamics": "Dynamics",
  "cleanup": "Repair",
  "spatial": "Spatial",
  "time-pitch": "Time & Pitch",
  "creative": "Creative",
  "analysis": "Analysis",
};

/** @deprecated — replaced by Octavius Icon System (components/shared/octavius-icons.tsx). Kept for reference. */
export const AUDIO_CATEGORY_ICONS: Record<AudioEffectCategory, string> = {
  "volume": "Volume2",
  "eq": "SlidersHorizontal",
  "dynamics": "Activity",
  "cleanup": "Eraser",
  "spatial": "Move3d",
  "time-pitch": "Clock",
  "creative": "Sparkles",
  "analysis": "BarChart3",
};

/**
 * Rust-adopted audio kinds (mirrors the video `[Rust]` convention in
 * `video-effects.ts`). A kind joins this set only when its donor DSP is
 * vendored into the Rust offline chain (`ner-audio` rack.rs) AND the preview
 * graph renders the same algorithm — the badge means preview and export both
 * run the real implementation, not a menu entry. All eight Phase 5 adoptions
 * are verified by rack_pipeline_test.rs (per-stage signal tests) and the
 * preflight export-capability parity tests.
 */
export const RUST_ADOPTED_AUDIO_KINDS: ReadonlySet<string> = new Set<string>([
  "chorus",
  "flanger",
  "phaser",
  "graphic-eq",
  "multitap-delay",
  "analog-delay",
  "tube-compressor",
  "channel-mixer",
  "de-click",
  "dereverb",
  "multiband-compressor",
  "scientific-filter",
  "standalone-filter",
  "fft-filter",
  "channel-volume",
  "notch-filter",
  "simple-eq",
  "distortion",
  "dynamics-rack",
  "vocal-enhancer",
  "binauralizer",
  "ambisonics-panner",
  "guitar-suite",
  "mastering",
  "surround-reverb",
]);

function withRustBadge<T extends { kind: string; name: string }>(def: T): T {
  return RUST_ADOPTED_AUDIO_KINDS.has(def.kind) && !def.name.endsWith(" [Rust]")
    ? { ...def, name: `${def.name} [Rust]` }
    : def;
}

const AUDIO_EFFECTS_BASE: AudioEffectDef[] = [
  AMPLIFY_GAIN, PEAK_NORMALIZE, LOUDNESS_NORMALIZE, CHANNEL_VOLUME,
  BASS_TREBLE, PARAMETRIC_EQ, GRAPHIC_EQ, SCIENTIFIC_FILTER, STANDALONE_FILTER, FFT_FILTER, SIMPLE_EQ, NOTCH_FILTER,
  COMPRESSOR, TUBE_COMPRESSOR, LIMITER, NOISE_GATE, EXPANDER, DE_ESSER, MULTIBAND_COMPRESSOR, DYNAMICS_RACK,
  DE_HUM, SPECTRAL_NOISE_REDUCTION, SPEECH_FOCUS, DE_CLICK, DE_REVERB, VOCAL_ENHANCER,
  STEREO_TOOLS, CHANNEL_MIXER, AMBISONICS_PANNER, BINAURALIZER,
  REVERB, DELAY_ECHO, MULTITAP_DELAY, ANALOG_DELAY, CHORUS, FLANGER, PHASER, SATURATION,
  PITCH_SHIFT, TIME_STRETCH,
  LOUDNESS_METER, SPECTRUM_ANALYZER,
  FILMCRAFT_DISTORTION, GUITAR_SUITE, MASTERING, SURROUND_REVERB,
];

export const AUDIO_EFFECTS: AudioEffectDef[] = AUDIO_EFFECTS_BASE.map(withRustBadge);

/** UI gating: ONLY production effects behave as finished processing. */

export function getAudioEffectsByCategory(category: AudioEffectCategory): AudioEffectDef[] {
  return AUDIO_EFFECTS.filter((e) => e.category === category);
}

export function getAudioEffectDef(kind: string): AudioEffectDef | undefined {
  return AUDIO_EFFECTS.find((e) => e.kind === kind);
}

/**
 * Phase B effects-tab gating: effects an ordinary video editor rarely needs
 * stay behind the "Show all effects" toggle. Search always reveals them; the
 * toggle is pure UI filtering — no DSP/registry change.
 */
export const AUDIO_EFFECT_HIDE_LIST: ReadonlySet<string> = new Set([
  "chorus",
  "flanger",
  "phaser",
  "audio-saturation",
  "speech-focus",
]);

/**
 * Library pruning (user directive): ONLY ten effects ship in the Effects →
 * Audio add-menu — Amplify/Gain, Normalize (Peak), Loudness Normalize (LUFS),
 * Compressor, Bass & Treble, Parametric EQ, Limiter, Noise Reduction, Reverb,
 * Pitch Shift. Everything else is REMOVED from the menu AND from search (a
 * removed kind is never re-revealable — unlike the Phase B hide list above).
 * The registry keeps all defs so existing projects still render/export and
 * the DSP/test surfaces stay intact; this list gates UI add-paths only.
 */
export const AUDIO_EFFECT_REMOVED_KINDS: ReadonlySet<string> = new Set([
  "noise-gate",
  "expander",
  "de-esser",
  "de-hum",
  "speech-focus",
  "stereo-tools",
  "delay",
  "chorus",
  "flanger",
  "phaser",
  "audio-saturation",
  "time-stretch",
  "loudness-meter",
  "spectrum-analyzer",
]);

export function isAudioEffectKind(kind: string): boolean {
  return AUDIO_EFFECTS.some((e) => e.kind === kind);
}

/**
 * The set offered by "add effect" UIs: production, chain-insertable, not
 * removed by the library pruning. Interactive surfaces must use this instead
 * of raw AUDIO_EFFECTS so analysis tools and the time-stretch clip transform
 * can never enter a processing chain.
 */
export function getAvailableChainableAudioEffects(): AudioEffectDef[] {
  return AUDIO_EFFECTS.filter(
    (d) =>
      d.status === "production" &&
      isAudioEffectChainable(d.kind) &&
      !AUDIO_EFFECT_REMOVED_KINDS.has(d.kind),
  );
}

/** UI gating: ONLY production effects behave as finished processing. */
export function isAudioEffectLive(kind: string): boolean {
  return getAudioEffectDef(kind)?.status === "production";
}

/** Chain-insertable kinds exclude analysis tools and clip transforms. */
export function isAudioEffectChainable(kind: string): boolean {
  const def = getAudioEffectDef(kind);
  return !!def && !def.clipTransform && def.status !== "analysis";
}

/**
 * Automation metadata for one effect kind (contract §4):
 *   - animatable controls WITH an automation binding → automatable
 *     ("audioParam" scheduling; worklet k-rate params evaluate per block,
 *     which is the contract's "block" mode).
 *   - animatable controls WITHOUT a binding (e.g. convolver IR properties,
 *     wasm clip transforms) → not automatable in the Web Audio runners.
 * Returns paramKey → scheduling mode.
 */
export function getAnimatableAutomationParams(
  kind: string
): Record<string, "audioParam" | "block"> {
  const def = getAudioEffectDef(kind);
  if (!def?.automationTargets) return {};
  const out: Record<string, "audioParam" | "block"> = {};
  const isWorklet = def.implementation === "worklet";
  for (const ctrl of def.controls) {
    if (!ctrl.animatable) continue;
    const binding = def.automationTargets[ctrl.key];
    const hasTarget = Array.isArray(binding) ? binding.length > 0 : !!binding;
    if (hasTarget) out[ctrl.key] = isWorklet ? "block" : "audioParam";
  }
  return out;
}

/** Flatten the (possibly multi-) bindings for one param key. */
export function getAutomationBindings(
  kind: string,
  paramKey: string
): AutomationBinding[] {
  const def = getAudioEffectDef(kind);
  const b = def?.automationTargets?.[paramKey];
  if (!b) return [];
  return Array.isArray(b) ? b : [b];
}

/** Build default params from a def's controls. */
export function defaultAudioParams(def: AudioEffectDef): Record<string, number | string | boolean> {
  const params: Record<string, number | string | boolean> = {};
  for (const ctrl of def.controls) params[ctrl.key] = ctrl.default;
  return params;
}

/** Effective param rules for a def (explicit rules + derived Hz/Nyquist rules). */
export function effectiveParamRules(def: AudioEffectDef): ParamRule[] {
  return [...(def.paramRules ?? []), ...hzRulesFromControls(def.controls)];
}

// ─── Rack Presets ─────────────────────────────────────────────────────────────

export interface AudioRackPreset {
  id: string;
  name: string;
  description: string;
  chain: { kind: string; params?: Record<string, number | string | boolean> }[];
}

/**
 * Availability check: a preset is applicable ONLY if every referenced effect
 * is production status (audit fix #27 — no silent passthrough steps inside
 * recipes users believe are finished).
 */
export function rackPresetAvailability(
  preset: AudioRackPreset
): { available: boolean; missing: { kind: string; status: string }[] } {
  const missing: { kind: string; status: string }[] = [];
  for (const step of preset.chain) {
    const def = getAudioEffectDef(step.kind);
    if (!def || def.status !== "production") {
      missing.push({ kind: step.kind, status: def?.status ?? "unknown" });
    }
  }
  return { available: missing.length === 0, missing };
}

export const AUDIO_RACK_PRESETS: AudioRackPreset[] = [
  {
    id: "voice-cleanup",
    name: "Voice Cleanup",
    description: "HPF mud removal, presence lift, gentle leveling, ess control, brickwall safety.",
    chain: [
      { kind: "parametric-eq", params: { hpfEnable: true, hpfFreq: 80, band1Enable: true, band1Freq: 3000, band1Gain: 2, band1Q: 0.8 } },
      { kind: "compressor", params: { thresholdDb: -18, ratio: 3, attackMs: 10, releaseMs: 100, makeupGainDb: 3 } },
      { kind: "de-esser", params: { freqHz: 6500, reductionDb: -6 } },
      { kind: "limiter", params: { ceilingDb: -1 } },
    ],
  },
  {
    id: "podcast-voice",
    name: "Podcast Voice",
    description: "Gate breathing gaps, warm tone, controlled dynamics, safety ceiling.",
    chain: [
      { kind: "noise-gate", params: { thresholdDb: -45, releaseMs: 150 } },
      { kind: "bass-treble", params: { bassGain: 2, trebleGain: 1.5 } },
      { kind: "compressor", params: { thresholdDb: -20, ratio: 3.5 } },
      { kind: "limiter", params: { ceilingDb: -1 } },
    ],
  },
  {
    id: "music-balance",
    name: "Music Under Voice",
    description: "Wide, controlled bed level for background music tracks.",
    chain: [
      { kind: "amplify-gain", params: { gainDb: -8 } },
      { kind: "stereo-tools", params: { widthPct: 130 } },
      { kind: "compressor", params: { thresholdDb: -26, ratio: 2, releaseMs: 250 } },
      { kind: "limiter", params: { ceilingDb: -2 } },
    ],
  },
  {
    id: "telephone-voice",
    name: "Telephone",
    description: "Narrow-band lo-fi voice effect.",
    chain: [
      { kind: "parametric-eq", params: { hpfEnable: true, hpfFreq: 400, highShelfEnable: true, highShelfType: "lowpass", highShelfFreq: 3400 } },
      { kind: "audio-saturation", params: { mode: "soft-clip", drive: 35, toneHz: 6000 } },
    ],
  },
  {
    id: "room-ambience",
    name: "Small Room Ambience",
    description: "Subtle space glue for dry VO recorded close.",
    chain: [
      { kind: "reverb", params: { roomSize: "room", decaySec: 0.9, wetPct: 15 } },
    ],
  },
  {
    id: "broadcast-loudness",
    name: "Broadcast Loudness",
    description: "-23 LUFS EBU delivery. LOCKED until loudness-normalize reaches production status.",
    chain: [
      { kind: "loudness-normalize", params: { targetLufs: -23 } },
    ],
  },
];
