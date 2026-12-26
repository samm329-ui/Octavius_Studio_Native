"use client";
// Part 1 of the split module (mechanical; logic unchanged).
import { ColorChip, HexInput } from "@/components/ui/studio-color";
export { ColorChip, HexInput };

export interface BackgroundSectionProps {
	details: Record<string, any>;
	onPropertyChange: (property: string | Record<string, unknown>, value?: any) => void;
	/** TXT-016 (D4): word-selected mode — edits route to per-word pill
	 *  padding (C, defaults 8/4) instead of clip-container padding (A, 16/8). */
	wordMode?: boolean;
}

export type FillType = "solid" | "gradient" | "glass";

export interface BackgroundShadow {
	enabled?: boolean;
	color?: string;
	x?: number;
	y?: number;
	blur?: number;
	opacity?: number;
}
