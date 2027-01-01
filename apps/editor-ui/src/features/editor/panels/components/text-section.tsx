"use client";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Slider } from "@/components/ui/slider";
import { NumericField } from "@/components/ui/numeric-field";
import { cn } from "@/lib/utils";
import {
	Popover,
	PopoverContent,
	PopoverTrigger,
} from "@/components/ui/popover";
import { Textarea } from "@/components/ui/textarea";
import {
	ChevronDown,
	ChevronRight,
	Minus,
	Plus,
	Search,
	Star,
	Check,
} from "@/components/shared/premium-lucide";
import React, { useEffect, useMemo, useRef, useState } from "react";
import { FONT_CATEGORIES, FONT_DEFINITIONS } from "../../data/font-definitions";
import { TextCompositionSession } from "../utils/text-composition";
import { useFontLibrary } from "../../store/use-font-library";
import { ensureCatalogFace, loadFonts } from "../../utils/fonts";
import { availableFacesForFamily } from "../../utils/font-faces";
import { dispatchEditorCommands } from "../../bridge/dispatch-facade";

interface QuickStyle {
	label: string;
	chip: string;
	preview: React.CSSProperties;
	isActive: (details: Record<string, any>) => boolean;
	apply: (details: Record<string, any>, onPropertyChange: (property: string, value: any) => void) => void;
}

/** Typography presets — weight/transform/color only. Never touch decorations. */
const TYPOGRAPHY_PRESETS: QuickStyle[] = [
	{ label: "Title", chip: "Title", preview: { fontWeight: 700, letterSpacing: "0.06em", textTransform: "uppercase" }, isActive: (d) => String(d.fontWeight) === "700" && d.textTransform === "uppercase" && d.color === "#ffffff", apply: (_d, cb) => { cb("color", "#ffffff"); cb("fontWeight", "700"); cb("textTransform", "uppercase"); } },
	{ label: "Heading", chip: "Heading", preview: { fontWeight: 700 }, isActive: (d) => String(d.fontWeight) === "700" && (d.textTransform ?? "none") === "none" && d.color === "#ffffff", apply: (_d, cb) => { cb("color", "#ffffff"); cb("fontWeight", "700"); cb("textTransform", "none"); } },
	{ label: "Subtitle", chip: "Subtitle", preview: { fontWeight: 500, color: "#aaaaaa" }, isActive: (d) => String(d.fontWeight) === "500" && d.color === "#aaaaaa", apply: (_d, cb) => { cb("color", "#aaaaaa"); cb("fontWeight", "500"); cb("textTransform", "none"); } },
	{ label: "Body", chip: "Body", preview: { fontWeight: 400 }, isActive: (d) => String(d.fontWeight ?? "400") === "400" && d.color === "#ffffff" && (d.textTransform ?? "none") === "none", apply: (_d, cb) => { cb("color", "#ffffff"); cb("fontWeight", "400"); cb("textTransform", "none"); } },
	{ label: "Impact", chip: "Impact", preview: { fontWeight: 900, textTransform: "uppercase" }, isActive: (d) => String(d.fontWeight) === "900" && d.textTransform === "uppercase", apply: (_d, cb) => { cb("color", "#ffffff"); cb("fontWeight", "900"); cb("textTransform", "uppercase"); } },
	{ label: "Elegant", chip: "Elegant", preview: { fontWeight: 300, color: "#d4af37", fontStyle: "italic" }, isActive: (d) => String(d.fontWeight) === "300" && d.color === "#d4af37", apply: (_d, cb) => { cb("color", "#d4af37"); cb("fontWeight", "300"); cb("fontStyle", "italic"); cb("textTransform", "none"); } },
];

/** Decorative treatments — strokes, boxes, transforms only. */
const DECORATIVE_TREATMENTS: QuickStyle[] = [
	{ label: "Bold White", chip: "Bold White", preview: { fontWeight: 700 }, isActive: (d) => ["700", "800", "900", "bold"].includes(String(d.fontWeight)) && d.color === "#ffffff", apply: (_d, cb) => { cb("color", "#ffffff"); cb("fontWeight", "700"); cb("textTransform", "none"); } },
	{ label: "Uppercase", chip: "Uppercase", preview: { fontWeight: 700, textTransform: "uppercase" }, isActive: (d) => d.textTransform === "uppercase" && ["700", "800", "900", "bold"].includes(String(d.fontWeight)), apply: (_d, cb) => { cb("fontWeight", "700"); cb("textTransform", "uppercase"); } },
	{ label: "Glow Border", chip: "Glow Border", preview: { color: "#00ffff", borderWidth: 1, borderColor: "#00ffff" }, isActive: (d) => d.effects?.stroke?.enabled === true && d.effects?.stroke?.layers?.[0]?.color === "#00ffff", apply: (d, cb) => { cb("color", "#00ffff"); cb("fontWeight", d.fontWeight ?? "400"); cb("effects", { stroke: { enabled: true, layers: [{ color: "#00ffff", width: 2, opacity: 1 }] }, shadow: { enabled: false, layers: [] }, glow: { enabled: false, layers: [] }, outline: { enabled: false, layers: [] } }); } },
	{ label: "Yellow Highlight", chip: "Yellow Highlight", preview: { backgroundColor: "#ffde00", color: "#000000", fontWeight: 700 }, isActive: (d) => d.boxBackgroundEnabled === true && d.boxColor === "#ffde00", apply: (d, cb) => { cb("color", "#000000"); cb("fontWeight", "700"); cb("boxBackgroundEnabled", true); cb("boxColor", "#ffde00"); cb("boxOpacity", 1); cb("boxStyle", "solid"); cb("boxRadius", typeof d.boxRadius === "number" ? d.boxRadius : 8); cb("boxRadiusLinked", true); cb("effects", { stroke: { enabled: false, layers: [] }, shadow: { enabled: false, layers: [] }, glow: { enabled: false, layers: [] }, outline: { enabled: false, layers: [] } }); cb("backgroundColor", "transparent"); } },
	{ label: "Red Border", chip: "Red Border", preview: { borderWidth: 2, borderColor: "#ff3333" }, isActive: (d) => d.effects?.stroke?.enabled === true && d.effects?.stroke?.layers?.[0]?.color === "#ff3333", apply: (d, cb) => { cb("color", "#ffffff"); cb("effects", { stroke: { enabled: true, layers: [{ color: "#ff3333", width: 4, opacity: 1 }] }, shadow: { enabled: false, layers: [] }, glow: { enabled: false, layers: [] }, outline: { enabled: false, layers: [] } }); } },
];

interface TextSectionProps {
	clipId: string;
	clipIds?: readonly string[];
	details: Record<string, any>;
	onPropertyChange: (property: string, value: any) => void;
	onPropertyPatch?: (patch: Record<string, unknown>) => void;
	showQuickStyles?: boolean;
	beforeContent?: React.ReactNode;
}

export const TextSection: React.FC<TextSectionProps> = ({
	clipId,
	clipIds,
	details,
	onPropertyChange,
	showQuickStyles = true,
	beforeContent,
}) => {
	const [isOpen, setIsOpen] = useState(true);
	const {
		favorites,
		recentlyUsed,
		activeCategory,
		searchQuery,
		toggleFavorite,
		addToRecentlyUsed,
		setActiveCategory,
		setSearchQuery,
		isFavorite,
	} = useFontLibrary();
	const [fontPickerOpen, setFontPickerOpen] = useState(false);
	const [editorExpanded, setEditorExpanded] = useState(false);
	const [compositionDraft, setCompositionDraft] = useState<string | null>(null);
	const [textDraft, setTextDraft] = useState<string | null>(null);
	const [textError, setTextError] = useState<string | null>(null);
	const lastSubmitted = useRef<string | null>(null);
	const targets = useRef<readonly string[]>([clipId]);
	targets.current = clipIds?.length ? clipIds : [clipId];
	const targetKey = JSON.stringify(targets.current);
	const draftOwner = useRef(targetKey);
	const composition = useRef(new TextCompositionSession());

	const fontFamily = details.fontFamily || "Inter Variable";
	const fontSize = details.fontSize || 120;
	const text = details.text ?? "Heading and some body";
	const commitText = (value: string) => {
		setTextError(null);
		setTextDraft(value);
	};
	useEffect(() => {
		if (draftOwner.current !== targetKey) {
			draftOwner.current = targetKey;
			lastSubmitted.current = null;
			setTextDraft(null);
			setCompositionDraft(null);
			setTextError(null);
			return;
		}
		if (textDraft === text) {
			lastSubmitted.current = null;
			setTextDraft(null);
			return;
		}
		if (textDraft === null || compositionDraft !== null || lastSubmitted.current === textDraft) return;
		const timer = window.setTimeout(() => {
			const value = textDraft;
			lastSubmitted.current = value;
			void dispatchEditorCommands(targets.current.map((id) => ({
				type: "SET_CLIP_TEXT" as const, payload: { clipId: id, text: value },
			}))).then((applied) => {
				if (draftOwner.current !== targetKey || lastSubmitted.current !== value) return;
				if (applied === false || applied === null) {
					setTextError("Text edit could not be applied safely. Check word formatting and try again.");
				}
			}).catch(() => {
				if (draftOwner.current === targetKey && lastSubmitted.current === value) setTextError("Text edit could not be applied.");
			});
		}, 300);
		return () => window.clearTimeout(timer);
	}, [textDraft, compositionDraft, text, targetKey]);
	const fontWeight = String(details.fontWeight || "400");
	const fontStyle = details.fontStyle || "normal";

	const filteredFonts = FONT_DEFINITIONS.filter((font) => {
		if (font.source === "unavailable") return false;
		const matchesCategory =
			activeCategory === "all" ||
			(activeCategory === "favorites" && favorites.includes(font.id)) ||
			(activeCategory === "recent" && recentlyUsed.includes(font.id)) ||
			font.category === activeCategory;
		const matchesSearch = font.name
			.toLowerCase()
			.includes(searchQuery.toLowerCase());
		return matchesCategory && matchesSearch;
	});

	const currentFontName = fontFamily || "Inter Variable";

	// Find the active font definition so we can list all of its available
	// faces (e.g. "Thin", "Thin Italic", "Regular", "Black Italic"). The
	// user wants up to 17 entries (9 weights x {regular, italic}).
	const activeFontDef = useMemo(() => {
		const name = currentFontName.toLowerCase();
		return (
			FONT_DEFINITIONS.find(
				(f) => f.name.toLowerCase() === name || f.id === name,
			) || FONT_DEFINITIONS.find((f) => f.id === "inter") || FONT_DEFINITIONS[0]
		);
	}, [currentFontName]);

	// Only offer faces that have a real file. The previous picker built its
	// list from family-level flags (weight range + "italic: true"), so it
	// advertised combinations such as Inter Bold Italic even though no such
	// face exists. Selecting one produced a silently synthesized face.
	const availableFaces = useMemo(() => {
		const family = activeFontDef?.name ?? currentFontName;
		return availableFacesForFamily(family).sort(
			(a, b) => a.weight - b.weight || Number(a.italic) - Number(b.italic),
		);
	}, [activeFontDef, currentFontName]);

	const availableWeights = useMemo(
		() => [...new Set(availableFaces.map((face) => face.weight))].sort((a, b) => a - b),
		[availableFaces],
	);

	// Pretty face label for the dropdown trigger (e.g. "Bold Italic").
	const weightLabel = (w: string) => {
		const wl = w.toLowerCase();
		if (wl === "regular" || wl === "normal") return "Regular";
		if (wl === "medium") return "Medium";
		if (wl === "semibold") return "Semibold";
		if (wl === "extrabold") return "Extrabold";
		if (wl === "black") return "Black";
		if (wl === "thin") return "Thin";
		if (wl === "extralight" || wl === "extra-light") return "Extra Light";
		if (wl === "light") return "Light";
		if (wl === "bold") return "Bold";
		// Numeric weights
		const n = Number.parseInt(wl, 10);
		if (!Number.isNaN(n)) {
			if (n <= 100) return "Thin";
			if (n <= 200) return "Extra Light";
			if (n <= 300) return "Light";
			if (n <= 400) return "Regular";
			if (n <= 500) return "Medium";
			if (n <= 600) return "Semibold";
			if (n <= 700) return "Bold";
			if (n <= 800) return "Extrabold";
			return "Black";
		}
		return w;
	};

	const currentFaceLabel = useMemo(() => {
		const fw = String(fontWeight || "400");
		const fs = String(fontStyle || "normal");
		const base = weightLabel(fw);
		return fs === "italic" ? base + " Italic" : base;
	}, [fontWeight, fontStyle]);

	return (
		<div className="border-b border-border/30">
			<button
				type="button"
				onClick={() => setIsOpen(!isOpen)}
				className="flex items-center gap-1 w-full px-1.5 py-1 text-[10px] font-medium text-muted-foreground hover:text-white transition-colors cursor-pointer"
			>
				{isOpen ? (
					<ChevronDown className="w-2 h-2 shrink-0" />
				) : (
					<ChevronRight className="w-2 h-2 shrink-0" />
				)}
				<span className="truncate">Edit</span>
			</button>
		{isOpen && (
			<div className="pb-1 px-1.5">
				{/* Before Content (e.g., Caption Preview) */}
				{beforeContent}

					{/* Text Content */}
					<div className="flex flex-col gap-1.5 py-1 hover:bg-white/5 rounded group">
						<div className="flex items-center justify-between gap-1">
							<span className="text-[10px] text-muted-foreground truncate">Text Box</span>
							<div className="flex items-center gap-2">
								<span className="text-[8px] tabular-nums text-muted-foreground/50">{String(text).length} characters</span>
								<button
									type="button"
									onClick={() => setEditorExpanded((v) => !v)}
									aria-pressed={editorExpanded}
									title={editorExpanded ? "Collapse editor" : "Expand editor"}
									className="flex h-4 w-4 items-center justify-center rounded text-muted-foreground/50 transition-colors hover:text-foreground"
								>
									{editorExpanded ? <ChevronDown className="h-3 w-3" /> : <ChevronRight className="h-3 w-3 -rotate-90" />}
								</button>
							</div>
						</div>
						<Textarea
							value={compositionDraft ?? textDraft ?? text}
							onCompositionStart={(e) => {
								composition.current.start();
								setCompositionDraft(e.currentTarget.value);
							}}
							onCompositionEnd={(e) => {
								const value = composition.current.end(e.currentTarget.value, text);
								setCompositionDraft(null);
								if (value !== null) commitText(value);
							}}
							onChange={(e) => {
								const result = composition.current.change(e.target.value, textDraft ?? text);
								if (result.draft !== undefined) setCompositionDraft(result.draft);
								if (result.commit !== undefined) commitText(result.commit);
							}}
							className={cn(
								"resize-none border border-white/[0.06] bg-[#1C1C21] px-2 py-1.5 text-[11px] leading-4 transition-colors focus-visible:border-[rgba(139,120,214,0.5)] focus-visible:ring-0",
								editorExpanded ? "min-h-[180px]" : "min-h-[84px]",
							)}
							placeholder="Enter text"
						/>
						{textError && <div role="alert" className="text-xs text-amber-400">{textError}</div>}
					</div>

					{/* Font Family */}
					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Font
						</span>
						<div className="flex-1 min-w-0">
							<Popover open={fontPickerOpen} onOpenChange={setFontPickerOpen}>
								<PopoverTrigger asChild>
									<Button
										variant="secondary"
										className="flex h-7 w-full items-center justify-between rounded-md border border-white/[0.06] bg-[#202329] px-2 text-[11px] text-white/85 transition-colors hover:border-white/[0.14]"
									>
										<span className="truncate">{currentFontName}</span>
										<ChevronDown className="w-2 h-2 text-muted-foreground" />
									</Button>
								</PopoverTrigger>
								<PopoverContent
									className="z-[300] w-64 p-0"
									side="bottom"
									align="start"
								>
									<div className="p-2 border-b border-border/30">
										<div className="relative">
											<Search className="absolute left-2 top-1/2 -translate-y-1/2 w-3 h-3 text-muted-foreground" />
											<Input
												placeholder="Search fonts..."
												value={searchQuery}
												onChange={(e) => setSearchQuery(e.target.value)}
												className="h-6 text-[10px] pl-6"
											/>
										</div>
										<div className="flex gap-1 mt-2 overflow-x-auto no-scrollbar">
											{FONT_CATEGORIES.map((cat) => (
												<Button
													key={cat.id}
													variant={
														activeCategory === cat.id ? "secondary" : "ghost"
													}
													size="sm"
													className="h-5 px-2 text-[9px] flex-none"
													onClick={() => setActiveCategory(cat.id)}
												>
													{cat.name}
												</Button>
											))}
										</div>
									</div>
									<div className="max-h-[320px] overflow-y-auto">
										{filteredFonts.map((font) => (
											<div
												key={font.id}
												className="flex items-center gap-2 px-2 py-1 hover:bg-zinc-800/50 cursor-pointer"
												onClick={async () => {
													if (font.url) {
														const loaded = await ensureCatalogFace(font.name, fontWeight, fontStyle);
														if (!loaded) {
															await loadFonts([{ family: font.name, url: font.url }]);
														}
													}
													onPropertyChange("fontFamily", font.name);
													if (font.url) onPropertyChange("fontUrl", font.url);
													addToRecentlyUsed(font.id);
													setFontPickerOpen(false);
												}}
											>
											<div
												className="w-[72px] h-8 rounded flex items-center justify-center text-[10px] font-bold text-white bg-zinc-700 overflow-hidden flex-none"
												title={font.name}
												style={{ fontFamily: font.name }}
											>
												AaBbCcDd
											</div>
												<div className="flex min-w-0 flex-1 flex-col">
													<span
														className="text-[11px] truncate"
														style={{ fontFamily: font.name }}
													>
														{font.name}
													</span>
													<span className="text-[8px] text-muted-foreground truncate">
														{font.category}
													</span>
												</div>
										<button
											type="button"
											onClick={(e) => {
												e.stopPropagation();
												toggleFavorite(font.id);
											}}
											className="text-muted-foreground/60 transition-colors hover:text-white"
											aria-pressed={isFavorite(font.id)}
											aria-label={isFavorite(font.id) ? "Remove from favorites" : "Add to favorites"}
										>
											<Star className={cn("h-3.5 w-3.5", isFavorite(font.id) && "fill-[#8B78D6] text-[#8B78D6]")} strokeWidth={1.8} />
										</button>
											</div>
										))}
									</div>
								</PopoverContent>
							</Popover>
						</div>
					</div>

					{/* Font Weight */}
					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Weight
						</span>
						<div className="flex-1 min-w-0">
							<Popover>
								<PopoverTrigger asChild>
									<Button
										variant="secondary"
										className="flex h-7 w-full items-center justify-between rounded-md border border-white/[0.06] bg-[#202329] px-2 text-[11px] text-white/85 transition-colors hover:border-white/[0.14]"
									>
										<span className="truncate">{fontWeight}</span>
										<ChevronDown className="w-2 h-2 text-muted-foreground" />
									</Button>
								</PopoverTrigger>
								<PopoverContent
									className="z-[300] w-28 p-0"
									side="bottom"
									align="start"
								>
									{(availableWeights.length
										? availableWeights.map(String)
										: ["100", "200", "300", "400", "500", "600", "700", "800", "900"]
									).map((weight) => (
										<div
											key={weight}
											onClick={() => {
												void ensureCatalogFace(fontFamily, weight, fontStyle);
												onPropertyChange("fontWeight", weight);
											}}
											className="flex h-6 cursor-pointer items-center px-2 text-[10px] text-zinc-200 hover:bg-zinc-800/50"
											style={{ fontWeight: weight }}
										>
											{weight}
										</div>
									))}
								</PopoverContent>
							</Popover>
						</div>
					</div>

					{/* Font Face */}
					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Face
						</span>
						<div className="flex-1 min-w-0">
							<Popover>
								<PopoverTrigger asChild>
									<Button
										variant="secondary"
										className="flex h-7 w-full items-center justify-between rounded-md border border-white/[0.06] bg-[#202329] px-2 text-[11px] text-white/85 transition-colors hover:border-white/[0.14]"
									>
										<span className="truncate">{currentFaceLabel}</span>
										<ChevronDown className="w-2 h-2 text-muted-foreground" />
									</Button>
								</PopoverTrigger>
								<PopoverContent
									className="z-[300] w-44 p-0 max-h-72 overflow-y-auto"
									side="bottom"
									align="start"
								>
									{(availableWeights.length
										? availableWeights.map(String)
										: (activeFontDef?.weights ?? ["400"])
									).flatMap((w) => {
										const base = weightLabel(w);
										const hasCatalogFace = availableFaces.length > 0;
										const hasRegular = !hasCatalogFace
											? true
											: availableFaces.some((face) => String(face.weight) === w && !face.italic);
										const hasItalic = hasCatalogFace
											? availableFaces.some((face) => String(face.weight) === w && face.italic)
											: Boolean(activeFontDef?.italic);
										const regularEntry = hasRegular ? (
											<div
												key={base}
												onClick={() => {
													// TXT-046: weight pick writes weight only;
													// it must not silently clear italic.
													void ensureCatalogFace(fontFamily, w, fontStyle);
													onPropertyChange("fontWeight", w);
												}}
												className={
													"flex h-6 cursor-pointer items-center px-2 text-[10px] text-zinc-200 hover:bg-zinc-800/50 justify-between " +
													(String(fontWeight) === w && fontStyle === "normal"
														? "bg-emerald-500/15 text-emerald-300"
														: "")
												}
												style={{ fontWeight: w }}
											>
													<span>{base}</span>
													{String(fontWeight) === w && fontStyle === "normal" ? (
														<Check className="h-2.5 w-2.5 text-emerald-300" strokeWidth={2.2} aria-hidden />
													) : null}
											</div>
										) : null;
										const italicEntry = hasItalic ? (
											<div
												key={base + " Italic"}
												onClick={() => {
													void ensureCatalogFace(fontFamily, w, "italic");
													onPropertyChange("fontWeight", w);
													onPropertyChange("fontStyle", "italic");
												}}
												className={
													"flex h-6 cursor-pointer items-center px-2 text-[10px] text-zinc-200 hover:bg-zinc-800/50 justify-between italic " +
													(String(fontWeight) === w && fontStyle === "italic"
														? "bg-emerald-500/15 text-emerald-300"
														: "")
												}
												style={{ fontWeight: w, fontStyle: "italic" }}
											>
												<span>{base + " Italic"}</span>
													{String(fontWeight) === w && fontStyle === "italic" ? (
														<Check className="h-2.5 w-2.5 text-emerald-300" strokeWidth={2.2} aria-hidden />
												) : null}
											</div>
										) : null;
										return [regularEntry, italicEntry].filter(Boolean);
									})}
								</PopoverContent>
							</Popover>
						</div>
					</div>

					{/* Font Size */}
					<div className="flex items-center gap-1 py-0.5 hover:bg-white/5 rounded group">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
							Size
						</span>
						<div className="flex-1 min-w-0 flex items-center gap-1">
							<Button
								variant="ghost"
								className="h-7 w-7 p-0 hover:bg-white/[0.06]"
								onClick={() =>
									onPropertyChange(
										"fontSize",
										Math.max(1, Number(fontSize) - 1),
									)
								}
							>
								<Minus className="h-3 w-3" />
							</Button>
							<NumericField
								className="w-[64px] flex-none justify-end"
								value={Number(fontSize) || 120}
								onChange={(v) => onPropertyChange("fontSize", Math.round(v))}
								min={1}
								max={1000}
								step={1}
								unit="px"
								ariaLabel="Font size"
							/>
							<Button
								variant="ghost"
								className="h-7 w-7 p-0 hover:bg-white/[0.06]"
								onClick={() =>
									onPropertyChange("fontSize", Number(fontSize) + 1)
								}
							>
								<Plus className="h-3 w-3" />
							</Button>
						</div>
					</div>
					<div className="flex items-center gap-1 py-0.5">
						<span className="text-[10px] text-muted-foreground w-12 flex-none truncate">
						</span>
						<Slider
							min={8}
							max={200}
							step={1}
							value={[fontSize]}
							onValueChange={([v]) => onPropertyChange("fontSize", v)}
							className="flex-1 h-0.5"
						/>
					</div>

					{/* Presets — typography (neutral chips, purple = active) */}
					{showQuickStyles && (
						<>
							<div className="flex items-start gap-1 py-0.5">
								<span className="w-12 flex-none pt-1 text-[10px] text-muted-foreground truncate">Presets</span>
								<div className="flex-1 min-w-0 grid grid-cols-3 gap-1">
									{TYPOGRAPHY_PRESETS.map((preset) => {
										const active = preset.isActive(details);
										return (
											<button
												type="button"
												key={preset.label}
												aria-pressed={active}
												onClick={() => preset.apply(details, onPropertyChange)}
												className={cn(
													"h-7 rounded-[5px] border px-1.5 text-[10px] font-medium transition-colors",
													active
														? "border-[rgba(139,120,214,0.55)] bg-[rgba(139,120,214,0.14)] text-white"
														: "border-white/[0.06] bg-white/[0.03] text-white/65 hover:border-white/[0.12] hover:bg-white/[0.05] hover:text-white",
												)}
												style={preset.preview}
											>
												{preset.chip}
											</button>
										);
									})}
								</div>
							</div>

							{/* Treatments — decorative styles (neutral, never arbitrary colors) */}
							<div className="flex items-start gap-1 py-0.5">
								<span className="w-12 flex-none pt-1 text-[10px] text-muted-foreground truncate">Treatments</span>
								<div className="flex-1 min-w-0 flex flex-wrap gap-1">
									{DECORATIVE_TREATMENTS.map((treatment) => {
										const active = treatment.isActive(details);
										return (
											<button
												type="button"
												key={treatment.label}
												aria-pressed={active}
												onClick={() => treatment.apply(details, onPropertyChange)}
												className={cn(
													"h-7 rounded-[5px] border px-2 text-[10px] font-medium transition-colors",
													active
														? "border-[rgba(139,120,214,0.55)] bg-[rgba(139,120,214,0.14)] text-white"
														: "border-white/[0.06] bg-white/[0.03] text-white/65 hover:border-white/[0.12] hover:bg-white/[0.05] hover:text-white",
												)}
												style={treatment.preview}
											>
												{treatment.chip}
											</button>
										);
									})}
								</div>
							</div>
						</>
					)}

					</div>
			)}
		</div>
	);
};
