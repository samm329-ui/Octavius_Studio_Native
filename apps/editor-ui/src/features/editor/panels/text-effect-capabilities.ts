/**
 * User-facing capability contract for text box fills.
 *
 * `boxBlur` is still serialized for project compatibility, but the native
 * caption box renderer does not perform backdrop sampling/blur. The editor
 * must not present that control as if it changed the exported pixels.
 */
export type TextBoxFillMode = "solid" | "gradient" | "glass";

export interface TextBoxFillModeOption {
	value: TextBoxFillMode;
	label: string;
}

export const TEXT_BOX_FILL_MODES: ReadonlyArray<TextBoxFillModeOption> = [
	{ value: "solid", label: "Solid" },
	{ value: "gradient", label: "Gradient" },
	{ value: "glass", label: "Glass tint" },
];

export const TEXT_BACKDROP_BLUR_SUPPORTED = false;

export const TEXT_GLASS_CAPABILITY_NOTE =
	"Backdrop blur is not available in the native renderer. Glass exports as a translucent tint; the legacy blur value is preserved but has no visual effect.";
