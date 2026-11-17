/**
 * panels/components/audio-fx/tokens.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * Audio FX inspector design tokens — the single source for the audio effect
 * card system (surfaces, borders, accent, signal colors, typography scale).
 *
 * Visual-only layer: DSP, parameter names/ranges/defaults, presets, bypass,
 * keyframes and graph math are untouched. These tokens describe how the
 * EXISTING data is presented (spec: "Audio Effect Controls Visual Redesign").
 *
 * Color rule: one restrained violet accent + neutral dark surfaces. Semantic
 * signal colors exist ONLY inside graphs where data meaning requires them.
 * No rainbow effects, no neon.
 */

export const FX = {
	/** Surfaces — never pure black; the graph sits deeper than the card. */
	surface: {
		card: "#151720",
		cardElevated: "#1B1E28",
		graph: "#0D0E14",
		input: "#1B1E28",
		meterBg: "#14151D",
	},
	border: {
		card: "rgba(231,232,239,0.07)",
		secondary: "rgba(231,232,239,0.045)",
		field: "rgba(231,232,239,0.06)",
	},
	/** Primary accent family (violet). */
	accent: {
		primary: "#A78BFA",
		bright: "#A78BFA",
		dark: "#7448D8",
		soft: "rgba(167,139,250,0.16)",
		softBorder: "rgba(167,139,250,0.28)",
		softBgHover: "rgba(167,139,250,0.12)",
	},
	/** Signal colors — graphs only, muted. Hierarchy: curve > target > grid. */
	signal: {
		/** DRY / input tap. */
		input: "rgba(133,138,153,0.70)",
		/** WET / output tap. */
		output: "rgba(167,139,250,0.95)",
		/** Subdued waveform trace. */
		waveform: "rgba(154,150,184,0.85)",
		/** Reference lines / harmonic ticks (dashed annotations). */
		reference: "rgba(184,182,217,0.60)",
		/** Peak warning (amber). */
		warning: "#E9B45B",
		/** Neutral measurement. */
		neutral: "#858A99",
		/** Clipping (red). */
		clipping: "#F06C72",
		/** Active signal (green). */
		active: "#55D6A0",
		/** Measured-provenance tag (M). */
		measured: "rgba(110,190,180,0.90)",
		/** DSP-detector telemetry tag ([DSP]). */
		dsp: "rgba(130,180,140,0.90)",
	},
	/** Restrained EQ band differentiation (low saturation, no neon). */
	eqBands: ["#A58CFF", "#8FA7D9", "#9BAE8B", "#B99E77", "#A98FAE"],
	text: {
		primary: "#E7E8EF", // effect name
		label: "#A9ACB9", // parameter label
		meta: "#858A99", // secondary metadata
		value: "#EDEEF3", // numeric values (stronger than labels)
		axis: "#767B89", // graph axis labels
		group: "#6F7480", // subgroup headers
		disabled: "#565B68",
	},
	/** Spacing system — 4px base (spec §55). */
	space: {
		cardGap: 6,
		cardPadX: 10,
		graphToParams: 8,
	},
	/** Geometry. Sliders/values reuse the Effect Controls PropertyRow system
	 *  (shared Radix Slider h-0.5, w-12 input) — only these differ. */
	size: {
		headerH: 38,
		paramRowH: 26,
		advancedH: 28,
		/** Fixed label column — kept SHORT so the slider track is long and starts
		 *  as far LEFT as possible (user feedback: slider length toward the left). */
		labelMinW: 64,
		toggleW: 30,
		toggleH: 18,
		thumb: 12,
	},
} as const;

/** Canvas-graph chrome tokens (consumed by audio-effect-graph.tsx). */
export const FX_GRAPH = {
	bg: FX.surface.graph,
	grid: FX.border.secondary, // grid lines sit BELOW reference lines
	gridMajor: "rgba(255,255,255,0.085)",
	label: "rgba(255,255,255,0.42)",
	input: FX.signal.input,
	output: FX.signal.output,
	wave: FX.signal.waveform,
	fill: "rgba(167,139,250,0.17)",
	model: "rgba(170,139,255,0.90)", // #AA8BFF — primary response curves
	mark: FX.signal.reference,
	measured: FX.signal.measured,
	dsp: FX.signal.dsp,
	reference: "rgba(255,255,255,0.18)",
} as const;

/** Shared canvas className — uniform graph frame (bg, 1px hairline, 6px radius). */
export const FX_GRAPH_CANVAS_CLASS =
	"w-full block rounded-[6px] bg-[#0D0E14] ring-1 ring-white/[0.045]";
