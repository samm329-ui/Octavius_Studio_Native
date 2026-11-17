/**
 * ws-theme.ts — Octavius Audio Engine visual foundation.
 * ─────────────────────────────────────────────────────────────────────────────
 * Single source of truth for the audio workspace's surfaces, borders, text
 * and signal colors. Restrained neutral dark with one controlled violet
 * accent — panels are separated by subtle surface steps and spacing, NOT by
 * outlined cards everywhere.
 *
 * Companion to panels/components/audio-fx/tokens.ts (which serves the effect
 * card/graph system). Both draw from the same palette.
 */

export const WS = {
	/** App background behind every panel. */
	bg: "#101116",
	/** Primary panel surface. */
	panel: "#151720",
	/** Raised surface: inputs, chips, dropdowns, selected rows. */
	raised: "#1B1E28",
	/** Deep inset: timecode readout, graph canvases. */
	inset: "#0D0E14",
	/** Panel divider: one step above the background. */
	divider: "#20222D",
	/** Stronger border (inputs, popovers). */
	border: "#292C37",
	text: "#E7E8EF",
	text2: "#858A99",
	text3: "#5C606E",
	accent: "#A78BFA",
	accentSoft: "rgba(167,139,250,0.14)",
	accentFaint: "rgba(167,139,250,0.08)",
	accentBorder: "rgba(167,139,250,0.38)",
	signal: "#55D6A0",
	warn: "#E9B45B",
	clip: "#F06C72",
} as const;

/** Panel chrome — surface, hairline border, 8px radius. No glow. */
export const WS_PANEL =
	"bg-[#151720] border border-[#1F212C] rounded-lg overflow-hidden min-h-0 min-w-0";

/** Section hairline divider inside panels / between modules. */
export const WS_DIVIDER = "border-[#20222D]";

/** Raised control surface (selects, readouts, segmented trays). */
export const WS_RAISED = "#1B1E28";

/** Timecode / technical readout block. */
export const WS_INSET = "#0D0E14";

/** tabular-nums style — spread onto numeric readouts. */
export const WS_TABULAR = { fontVariantNumeric: "tabular-nums" } as const;
