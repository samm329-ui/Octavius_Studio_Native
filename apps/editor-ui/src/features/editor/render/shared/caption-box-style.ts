import type { CSSProperties } from "react";

/**
 * Shared caption box style computation.
 *
 * The box model (solid / gradient / glass fill, padding, radius, border,
 * drop shadow) is computed ONCE here so the player renderer, the edit-panel
 * preview and the export evaluation all produce identical pixels. Backdrop
 * blur is intentionally absent: the native renderer has no backdrop-sampling
 * pass, so offering it only in the browser preview broke preview/export
 * parity. Pure function - no DOM, no React runtime.
 */

export interface CaptionBoxShadow {
  enabled?: boolean;
  color?: string;
  x?: number;
  y?: number;
  blur?: number;
  opacity?: number;
}

export type CaptionBoxFillType = "solid" | "gradient" | "glass";

export interface CaptionBoxInputs {
  /** When false, returns `{}` and nothing is painted. */
  enabled: boolean;
  fillType: CaptionBoxFillType;
  /** Resolved solid fill color (may be "transparent"). */
  solidColor: string;
  solidOpacity: number;
  gradientColorA?: string;
  gradientColorB?: string;
  gradientAngle?: number;
  gradientType?: "linear" | "radial";
  padX: number;
  padY: number;
  radiusTL: number;
  radiusTR: number;
  radiusBR: number;
  radiusBL: number;
  /** Deprecated compatibility input; the native exporter ignores it. */
  blur?: number;
  borderWidth?: number;
  borderColor?: string;
  shadow?: CaptionBoxShadow;
  /** Scale factor (preview only) so padding/radius round crisply. */
  scale?: number;
}

/**
 * TXT-016 (D4): THE canonical clip-container padding resolution (quantity A).
 * `boxPaddingX/Y` are the single source of truth; legacy `containerPaddingX/Y`
 * and scalar `padding` remain read-only fallbacks for older projects.
 * Chains: X `box ?? container ?? padding ?? 16`, Y `box ?? container ?? 8`.
 * Explicit `0` is a valid value and is preserved. `null`, non-numeric and
 * non-finite values count as absent at their precedence slot — malformed
 * values are never coerced into a padding.
 */
export function resolveCanonicalBoxPadding(details: Record<string, unknown>): {
  padX: number;
  padY: number;
} {
  const pick = (...keys: string[]): number | undefined => {
    for (const k of keys) {
      const v = details[k];
      if (typeof v === "number" && Number.isFinite(v)) return v;
    }
    return undefined;
  };
  return {
    padX: pick("boxPaddingX", "box_padding_x", "containerPaddingX", "padding") ?? 16,
    padY: pick("boxPaddingY", "box_padding_y", "containerPaddingY") ?? 8,
  };
}

/**
 * TXT-016 (D4): per-word pill padding (quantity C) — a SEPARATE quantity.
 * Resolves ONLY from the word's own `boxPaddingX/Y` entry with defaults
 * (8, 4) (dock preview parity). Clip-container padding never inherits
 * into a word pill. Same finite-number guard as quantity A.
 */
export function resolvePerWordBoxPadding(
  wbg: Record<string, unknown> | undefined | null,
): { padX: number; padY: number } {
  const pick = (...keys: string[]): number | undefined => {
    if (!wbg) return undefined;
    for (const k of keys) {
      const v = wbg[k];
      if (typeof v === "number" && Number.isFinite(v)) return v;
    }
    return undefined;
  };
  return {
    padX: pick("boxPaddingX", "box_padding_x") ?? 8,
    padY: pick("boxPaddingY", "box_padding_y") ?? 4,
  };
}

/**
 * TXT-003: THE single opacity-folding helper for text/caption styling,
 * shared by the player styles, the edit-panel preview and the shared box
 * style. It mirrors the Rust `fold_layer_rgba`: per-layer opacity
 * MULTIPLIES any existing alpha (so rgba(0,0,0,0.75) at layer opacity 0.5
 * becomes 0.375, not 0.5), accepts #rgb / #rrggbb / #rrggbbaa / rgb() /
 * rgba(), and clamps opacity to 0..1. The previous local copies (player
 * styles, this file, caption-preview's hexToRgba) each handled only a
 * subset of colour formats and silently ignored opacity for the rest.
 */
export function applyOpacityToColor(color: string, opacity: number): string {
  if (!color || opacity === undefined || opacity === null) return color;
  const o = Math.max(0, Math.min(1, Number(opacity)));
  if (color.startsWith("#")) {
    const hex = color.slice(1);
    const expanded =
      hex.length === 3
        ? hex
            .split("")
            .map((c) => c + c)
            .join("")
        : hex;
    if (expanded.length === 8) {
      const r = parseInt(expanded.slice(0, 2), 16);
      const g = parseInt(expanded.slice(2, 4), 16);
      const b = parseInt(expanded.slice(4, 6), 16);
      const aHex = parseInt(expanded.slice(6, 8), 16) / 255;
      return `rgba(${r}, ${g}, ${b}, ${aHex * o})`;
    }
    if (expanded.length !== 6) return color;
    const r = parseInt(expanded.slice(0, 2), 16);
    const g = parseInt(expanded.slice(2, 4), 16);
    const b = parseInt(expanded.slice(4, 6), 16);
    return `rgba(${r}, ${g}, ${b}, ${o})`;
  }
  if (color.startsWith("rgb(")) {
    return color.replace("rgb(", "rgba(").replace(")", `, ${o})`);
  }
  if (color.startsWith("rgba(")) {
    const m = color.match(/rgba\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*,\s*([0-9.]+)\s*\)/);
    if (m) {
      const baseA = parseFloat(m[4]);
      return `rgba(${m[1]}, ${m[2]}, ${m[3]}, ${baseA * o})`;
    }
    return color.replace(/,[\s]*[0-9.]+\)$/, `, ${o})`);
  }
  return color;
}

export function buildCaptionBoxStyle(inputs: CaptionBoxInputs): CSSProperties {
  const {
    enabled,
    fillType,
    solidColor,
    solidOpacity,
    gradientColorA,
    gradientColorB,
    gradientAngle,
    gradientType,
    padX,
    padY,
    radiusTL,
    radiusTR,
    radiusBR,
    radiusBL,
    borderWidth,
    borderColor,
    shadow,
    scale = 1,
  } = inputs;

  if (!enabled) return {};

  const rounded = (v: number) =>
    scale === 1 ? v : Math.max(1, Math.round(v * scale));

  let backgroundColor: string | undefined;
  if (fillType === "glass") {
    backgroundColor = `rgba(255, 255, 255, ${solidOpacity * 0.15})`;
  } else if (fillType === "solid") {
    backgroundColor =
      solidColor && solidColor !== "transparent"
        ? applyOpacityToColor(solidColor, solidOpacity)
        : undefined;
  }

  const gradientOn =
    fillType === "gradient" && (gradientColorA || gradientColorB);
  const backgroundImage =
    gradientOn && gradientColorA && gradientColorB
      ? gradientType === "radial"
        ? `radial-gradient(circle, ${gradientColorA}, ${gradientColorB})`
        : `linear-gradient(${gradientAngle ?? 90}deg, ${gradientColorA}, ${gradientColorB})`
      : undefined;

  const boxShadow =
    shadow?.enabled
      ? `${shadow.x ?? 0}px ${shadow.y ?? 0}px ${shadow.blur ?? 0}px ${applyOpacityToColor(
          shadow.color ?? "#000000",
          shadow.opacity ?? 1,
        )}`
      : undefined;

  return {
    backgroundColor,
    backgroundImage,
    boxShadow,
    borderRadius: `${rounded(radiusTL)}px ${rounded(radiusTR)}px ${rounded(
      radiusBR,
    )}px ${rounded(radiusBL)}px`,
    border:
      borderWidth && borderWidth > 0
        ? `${borderWidth}px solid ${borderColor ?? "#ffffff"}`
        : undefined,
    padding:
      padX > 0 || padY > 0
        ? `${rounded(padY)}px ${rounded(padX)}px`
        : undefined,
  };
}
