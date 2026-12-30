"use client";

import { Input } from "@/components/ui/input";
import {
	Popover,
	PopoverContent,
	PopoverTrigger,
} from "@/components/ui/popover";
import { Slider } from "@/components/ui/slider";
import { Button } from "@/components/ui/button";
import { SectionShell } from "@/components/ui/section-renderer";
import { StudioSegmentedControl as ToggleGroup, StudioSegmentedItem as ToggleGroupItem } from "@/components/ui/studio";
import {
	AlignCenter,
	AlignLeft,
	AlignRight,
	Bold,
	ChevronDown,
	Italic,
	Strikethrough,
	Underline,
} from "lucide-react";
import React from "react";
import { ensureCatalogFace } from "../../utils/fonts";

interface FormatSectionProps {
	details: Record<string, any>;
	onPropertyChange: (property: string, value: any) => void;
}

/**
 * TXT-046: compute ONLY the changed style writes for a Bold/Italic
 * toggle change. Toggling one must never rewrite (and potentially
 * clear) the other property.
 */
export function diffStyleToggleWrites(
	prev: { bold: boolean; italic: boolean },
	next: readonly string[],
): Record<string, string> {
	const writes: Record<string, string> = {};
	const boldNext = next.includes("bold");
	const italicNext = next.includes("italic");
	if (boldNext !== prev.bold) writes.fontWeight = boldNext ? "700" : "400";
	if (italicNext !== prev.italic) writes.fontStyle = italicNext ? "italic" : "normal";
	return writes;
}

/**
 * Format section.
 *
 * Owns the per-selection formatting toggles (Bold, Italic, Underline,
 * Strikethrough) and text alignment. Splitting these out of the old
 * Appearance / Text-Section avoids the cross-cutting `ToggleGroup`
 * bug where toggling Bold would re-evaluate the underline/strike value
 * string and silently clear the active state of the toggle.
 */
export const FormatSection: React.FC<FormatSectionProps> = ({
	details,
	onPropertyChange,
}) => {
	const fontWeight = String(details.fontWeight || "400");
	const fontStyle = details.fontStyle || "normal";
	const textDecoration = details.textDecoration || "none";
	const textAlign = details.textAlign || "center";
	const lineHeight = details.lineHeight || "normal";
	const letterSpacing = String(details.letterSpacing ?? "0").replace(/px$/, "");
	const wordSpacing = String(details.wordSpacing ?? "0").replace(/px$/, "");
	const textTransform = details.textTransform || "none";
	const decorationValues = textDecoration.split(" ").filter(Boolean);

	return (
		<SectionShell title="Format" defaultOpen>
					{/* Style toggles (Bold / Italic) */}
					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Style
						</span>
						<div className="flex-1 min-w-0">
							<ToggleGroup
								type="multiple"
								value={[
									fontWeight === "700" || fontWeight === "bold" ? "bold" : "",
									fontStyle === "italic" ? "italic" : "",
								].filter(Boolean)}
								onValueChange={(v) => {
									const writes = diffStyleToggleWrites(
										{
											bold: fontWeight === "700" || fontWeight === "bold",
											italic: fontStyle === "italic",
										},
										v,
									);
									for (const [property, value] of Object.entries(writes)) {
										onPropertyChange(property, value);
									}
									void ensureCatalogFace(
										String(details.fontFamily ?? ""),
										writes.fontWeight ?? fontWeight,
										writes.fontStyle ?? fontStyle,
									);
								}}
								className="grid grid-cols-2 gap-1"
							>
								<ToggleGroupItem value="bold" className="h-6 px-2" title="Bold">
									<Bold className="w-3 h-3" />
								</ToggleGroupItem>
								<ToggleGroupItem
									value="italic"
									className="h-6 px-2"
									title="Italic"
								>
									<Italic className="w-3 h-3" />
								</ToggleGroupItem>
							</ToggleGroup>
						</div>
					</div>

					{/* Decoration toggles (Underline / Strikethrough) */}
					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Decor
						</span>
						<div className="flex-1 min-w-0">
							<ToggleGroup
								type="multiple"
							value={decorationValues.filter(
								(v: string) => v === "underline" || v === "line-through",
							)}
								onValueChange={(v) => {
									onPropertyChange(
										"textDecoration",
										v.join(" ") || "none",
									);
								}}
								className="grid grid-cols-2 gap-1"
							>
								<ToggleGroupItem
									value="underline"
									className="h-6 px-2"
									title="Underline"
								>
									<Underline className="w-3 h-3" />
								</ToggleGroupItem>
								<ToggleGroupItem
									value="line-through"
									className="h-6 px-2"
									title="Strike"
								>
									<Strikethrough className="w-3 h-3" />
								</ToggleGroupItem>
							</ToggleGroup>
						</div>
					</div>

					{/* Text Alignment */}
					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Align
						</span>
						<div className="flex-1 min-w-0">
							<ToggleGroup
								type="single"
								value={textAlign}
								onValueChange={(v) => v && onPropertyChange("textAlign", v)}
								className="grid grid-cols-3"
							>
								<ToggleGroupItem value="left" className="h-6 px-2" title="Align left">
									<AlignLeft className="w-3 h-3" />
								</ToggleGroupItem>
								<ToggleGroupItem value="center" className="h-6 px-2" title="Align center">
									<AlignCenter className="w-3 h-3" />
								</ToggleGroupItem>
								<ToggleGroupItem value="right" className="h-6 px-2" title="Align right">
									<AlignRight className="w-3 h-3" />
								</ToggleGroupItem>
							</ToggleGroup>
						</div>
					</div>

					{/* Text Case */}
					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Case
						</span>
						<div className="flex-1 min-w-0">
							<Popover>
								<PopoverTrigger asChild>
									<Button
										variant="secondary"
										className="flex h-7 w-full items-center justify-between rounded-md border border-white/[0.06] bg-[#202329] px-2 text-[11px] text-white/85 transition-colors hover:border-white/[0.14]"
									>
										<span className="truncate">
											{textTransform === "none" ? "As Typed" : textTransform}
										</span>
										<ChevronDown className="w-2 h-2 text-muted-foreground" />
									</Button>
								</PopoverTrigger>
								<PopoverContent
									className="z-[300] w-32 p-0"
									side="bottom"
									align="start"
								>
									{["none", "uppercase", "lowercase", "capitalize"].map(
										(option) => (
											<div
												key={option}
												onClick={() =>
													onPropertyChange("textTransform", option)
												}
												className="flex h-6 cursor-pointer items-center px-2 text-[10px] text-zinc-200 hover:bg-zinc-800/50"
											>
												{option === "none" ? "As Typed" : option}
											</div>
										),
									)}
								</PopoverContent>
							</Popover>
						</div>
					</div>
		</SectionShell>
	);
};

export default FormatSection;