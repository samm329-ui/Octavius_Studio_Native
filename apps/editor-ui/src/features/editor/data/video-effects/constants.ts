import type { EffectCategory } from "./types";

export const EFFECT_CATEGORY_ORDER: EffectCategory[] = [
  "adjust", "blur-sharpen", "color-correction", "channel", "distort",
  "film-impact-essential", "film-impact-lights", "film-impact-motion", "film-impact-tools",
  "stylize", "transform", "perspective", "time", "generate", "keying",
  "lights",
  "noise-grain", "image-control", "immersive-video", "transition-effect", "utility"
];

export const EFFECT_CATEGORY_LABELS: Record<EffectCategory, string> = {
  "adjust": "Adjust",
  "blur-sharpen": "Blur & Sharpen",
  "color-correction": "Color Correction",
  "channel": "Channel",
  "distort": "Distort",
  "film-impact-essential": "Film Impact Essential FX",
  "film-impact-lights": "Film Impact Lights & Blurs FX",
  "film-impact-motion": "Film Impact Motion FX",
  "film-impact-tools": "Film Impact Tools FX",
  "generate": "Generate",
  "image-control": "Image Control",
  "immersive-video": "Immersive Video",
  "keying": "Keying",
  "lights": "Lights & Glows",
  "noise-grain": "Noise & Grain",
  "perspective": "Perspective",
  "stylize": "Stylize",
  "time": "Time",
  "transform": "Transform",
  "transition-effect": "Transition Effect",
  "utility": "Utility",
};

// GPU-capable effect kinds (supported by GpuVideoWrapper WebGL shader)
export const GPU_CAPABLE_EFFECTS = [
  "lumetri-color",
  "asc-cdl",
  "brightness-contrast",
  "brightness",
  "contrast",
  "saturation",
  "hue-rotate",
  "hueRotate",
  "sepia",
  "invert",
  "gaussian-blur",
  "camera-blur",
  "directional-blur",
  "unsharp-mask",
  "color-balance",
  "tint",
  "extract",
  "sharpen",
  "levels",
  "procamp",
  "posterize",
  "lighting-effects",
  "glow",
];

export function supportsEffectMask(kind: string): boolean {
  return GPU_CAPABLE_EFFECTS.includes(kind);
}

export const isGpuCapable = supportsEffectMask;

export const DISABLED_EFFECT_CATEGORIES = new Set<EffectCategory>([
  "film-impact-essential",
  "film-impact-lights",
  "film-impact-motion",
  "film-impact-tools",
]);

export const RUST_ADOPTED_EFFECT_KINDS: ReadonlySet<string> = new Set([
  "extract", "levels", "lighting-effects", "procamp",
  "camera-blur", "directional-blur", "gaussian-blur", "sharpen", "unsharp-mask",
  "bokeh-blur", "channel-blur", "compound-blur", "focus-blur",
  "black-white", "color-pass", "gamma-correction", "channel-mix", "color-replace",
  "ultra-key", "color-key", "luma-key", "alpha-adjust", "logo-cutout",
  "horizontal-flip", "vertical-flip",
  "invert",
  "asc-cdl", "brightness", "contrast", "saturation", "brightness-contrast",
  "color-balance", "lumetri-color", "tint",
  "lens-distortion", "magnify", "mirror", "offset", "spherize",
  "turbulent-displace", "twirl", "wave-warp", "corner-pin",
  "posterize", "sepia",
  "brush-strokes", "color-emboss", "roughen-edges", "mosaic", "find-edges", "strobe",
  "stroke", "glow",
  "echo-glow", "edge-glow", "glint", "light-leaks", "rgb-split", "volumetric-rays",
  "wonder-glow", "lens-flare",
  "gradient", "four-color-gradient", "long-shadow", "drop-shadow", "basic-3d",
  "grow", "shrink", "move", "spin", "wiggle", "camera-shake", "rotate-3d", "spacer",
  "vignette", "cineon-converter", "noise", "rounded-crop", "clone", "auto-align",
  "grid", "circle", "replicate", "median", "ramp",
  "crop", "edge-feather", "leave-color", "change-to-color", "transform",
  "ellipse", "checkerboard", "cell-pattern", "paint-bucket", "bevel-alpha", "alpha-glow", "block-dissolve",
  "simple-text", "timecode",
  "clip-name", "metadata-burnin",
  "lightning",
  "linear-wipe",
  "posterize-time",
  "echo",
]);
