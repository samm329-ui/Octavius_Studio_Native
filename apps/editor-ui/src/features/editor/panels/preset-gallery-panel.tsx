"use client";

import React, {
	useMemo,
	useCallback,
	useState,
	useRef,
	useEffect,
} from "react";
import { ScrollArea } from "@/components/ui/scroll-area";
import { useEngineSelector } from "../engine/engine-provider";
import { selectActiveClip, selectSelection } from "../engine/selectors";
import {
	templates,
} from "../data/caption-templates";
import { applyCaptionTemplate } from "../data/caption-template-apply";
import type {
	CaptionTemplate,
} from "../data/caption-template-types";

interface PresetCardProps {
	template: CaptionTemplate;
	isActive: boolean;
	onClick: () => void;
	fontsLoaded: boolean;
}

const PresetCard: React.FC<PresetCardProps> = ({
	template,
	isActive,
	onClick,
	fontsLoaded,
}) => {
	const canvasRef = useRef<HTMLCanvasElement>(null);
	const containerRef = useRef<HTMLDivElement>(null);
	const [isHovered, setIsHovered] = useState(false);
	const animFrameRef = useRef<number>(0);

		useEffect(() => {
		const canvas = canvasRef.current;
		const container = containerRef.current;
		if (!canvas || !container) return;
		const ctx = canvas.getContext("2d");
		if (!ctx) return;

		const dpr = window.devicePixelRatio || 1;
		const h = 120;
		// Live canvas drawing width. We measure the canvas element itself
		// (not just the container) so the coordinate space always matches
		// the rendered display size, even if the parent flex column has a
		// stale clientWidth on first paint. Using only container.clientWidth
		// was the source of the off-center bug: the text was drawn against
		// a width that did not match the canvas's actual display width
		// after the panel settled.
		let w = canvas.getBoundingClientRect().width || container.clientWidth || 200;
		let startTime = performance.now();

		const resize = () => {
			const rect = canvas.getBoundingClientRect();
			const nextW = (rect.width > 0 ? rect.width : container.clientWidth) || 200;
			if (Math.abs(nextW - w) < 0.5) return;
			w = nextW;
			// Internal bitmap resolution (sharp on HiDPI displays).
			canvas.width = Math.round(w * dpr);
			canvas.height = Math.round(h * dpr);
			// CSS display size. We set this on the first resize to make
			// the canvas actually occupy `w` pixels in the flex column
			// even before any CSS rule applies. After the canvas has
			// been laid out, the inline style is cleared so the
			// className="w-full" CSS (width:100%) takes over and the
			// canvas can grow with the parent without us needing to
			// re-write the style on every resize tick.
			canvas.style.width = `${w}px`;
			canvas.style.height = `${h}px`;
			ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
		};

		// Initial size
		resize();

		// Re-measure over several frames. The Subtitle > Presets tab is
		// mounted inside a TabsContent whose layout settles after the
		// tab becomes visible, and a single requestAnimationFrame is
		// often not enough. We keep retrying for ~30 frames so the
		// canvas eventually draws at the panel's settled width.
		let settleFrames = 0;
		const settle = () => {
			resize();
			settleFrames += 1;
			if (settleFrames < 30) {
				requestAnimationFrame(settle);
			} else {
				// Once the layout has settled, clear the inline
				// style.width/style.height so the canvas can grow
				// with its parent on future resizes (the ResizeObserver
				// below will still call resize() to update the bitmap
				// resolution).
				canvas.style.width = "";
				canvas.style.height = "";
			}
		};
		const rafId = requestAnimationFrame(settle);

		// Re-measure whenever the canvas's actual rendered size
		// changes (panel resize, layout shifts, etc.) so the "Your
		// Text Here" preview stays centered and the canvas never leaves
		// a transparent dead band.
		const ro = new ResizeObserver(() => {
			resize();
			// Reset the animation clock so the looping entry animation
			// doesn't appear frozen at the last frame.
			startTime = performance.now();
		});
		ro.observe(canvas);

		const draw = (now: number) => {
			const elapsed = now - startTime;
			ctx.clearRect(0, 0, w, h);

			// Background. Only draw it when the template defines one so the
			// card stays fully transparent otherwise (no checkerboard, no
			// fallback fill); the studio chrome shows through and the
			// caption preview is the focal point.
			const bg = template.colors.background;
			if (bg && bg !== "transparent") {
				ctx.fillStyle = bg;
				ctx.beginPath();
				ctx.roundRect(0, 0, w, h, 8);
				ctx.fill();
			}

			const words = ["Your", "Text", "Here"];
			const totalDuration = template.animation.durationMs ?? 200;
			const stagger = template.animation.perWordStaggerMs ?? 0;

			ctx.textAlign = "center";
			ctx.textBaseline = "middle";

			const baseFontSize = 24;
			ctx.font = `${template.typography.fontWeight ?? 400} ${baseFontSize}px ${template.typography.fontFamily}, sans-serif`;

			const spacing = 8;
			const totalWidth = words.reduce(
				(acc, word) => acc + ctx.measureText(word).width + spacing,
				-spacing,
			);
			let xPos = (w - totalWidth) / 2;

			words.forEach((word, i) => {
				const wordStart = i * stagger;
				const progress = Math.min(
					1,
					Math.max(0, (elapsed - wordStart) / totalDuration),
				);

				let scale = 1;
				let opacity = 1;
				let translateY = 0;

				switch (template.animation.entry) {
					case "fadeIn":
						opacity = progress;
						break;
					case "slideUp":
						opacity = progress;
						translateY = (1 - progress) * 10;
						break;
					case "scalePop":
						scale = 0.6 + progress * 0.4;
						opacity = progress;
						break;
					case "bounce":
						opacity = progress;
						translateY = (1 - progress) * -15;
						break;
					case "pulseGlow":
						opacity = progress;
						scale = 0.95 + progress * 0.05;
						break;
					case "wordReveal":
						opacity = progress;
						break;
					case "karaoke":
						scale = 0.9 + progress * 0.1;
						opacity = 0.3 + progress * 0.7;
						break;
					case "staggeredLineReveal":
						opacity = progress;
						xPos -= (1 - progress) * 5;
						break;
					default:
						opacity = 1;
				}

				const isActiveWord =
					template.wordBehavior?.mode === "keywordHighlight" && i === 1;
				let textColor = template.colors.text ?? "#FFFFFF";

				if (template.wordBehavior?.mode === "currentWord") {
					const wordDuration = totalDuration;
					const wordProgress = Math.min(
						1,
						Math.max(0, (elapsed - wordStart) / wordDuration),
					);
					if (wordProgress > 0 && wordProgress < 1) {
						textColor =
							template.wordBehavior.activeWordColor ??
							template.colors.highlight ??
							"#FFD700";
					}
				} else if (isActiveWord && isHovered) {
					textColor =
						template.wordBehavior?.activeWordColor ??
						template.colors.highlight ??
						template.colors.text ??
						"#FFFFFF";
				}

				const wordWidth = ctx.measureText(word).width;

				ctx.save();
				ctx.globalAlpha = opacity;
				ctx.translate(xPos + wordWidth / 2, h / 2 + translateY);
				ctx.scale(scale, scale);

				// Glow effect
				if (
					template.effects?.glow &&
					(isActiveWord || template.wordBehavior?.mode === "plain")
				) {
					ctx.shadowColor = template.effects.glow.color;
					ctx.shadowBlur =
						template.effects.glow.radius *
						(template.effects.glow.intensity ?? 1);
				}

				// Stroke effect
				if (template.effects?.stroke) {
					ctx.strokeStyle = template.effects.stroke.color;
					ctx.lineWidth = template.effects.stroke.width * 100;
					ctx.strokeText(word, 0, 0);
				}

				// Shadow effect
				if (template.effects?.shadow) {
					ctx.shadowColor = template.effects.shadow.color;
					ctx.shadowBlur = template.effects.shadow.blur ?? 0;
					ctx.shadowOffsetX = template.effects.shadow.x;
					ctx.shadowOffsetY = template.effects.shadow.y;
				}

				ctx.fillStyle = textColor;
				ctx.fillText(word, 0, 0);
				ctx.restore();

				xPos += wordWidth + spacing;
			});

			// Loop animation
			const maxDuration = totalDuration + stagger * words.length + 500;
			if (elapsed > maxDuration) {
				startTime = now;
			}

			animFrameRef.current = requestAnimationFrame(draw);
		};

		animFrameRef.current = requestAnimationFrame(draw);
		return () => {
			cancelAnimationFrame(rafId);
			cancelAnimationFrame(animFrameRef.current);
			ro.disconnect();
		};
	}, [template, isHovered, fontsLoaded]);

	return (
		<div
			className="group flex flex-col cursor-pointer rounded-lg overflow-hidden border"
			onClick={onClick}
			onMouseEnter={() => setIsHovered(true)}
			onMouseLeave={() => setIsHovered(false)}
			ref={containerRef}
			style={{
				borderWidth: isActive ? 2 : 1,
				borderStyle: "solid",
				borderColor: isActive ? "rgba(167,139,250,0.85)" : "rgba(255,255,255,0.06)",
				boxShadow: isActive
					? "inset 0 1px 0 rgba(255,255,255,0.04)"
					: "inset 0 1px 0 rgba(255,255,255,0.03)",
				transition: "opacity 0.15s ease, box-shadow 0.15s ease, border-color 0.15s ease",
			}}
		>
			<canvas
				ref={canvasRef}
				className="w-full"
				style={{ background: "transparent" }}
			/>
			<div className="px-2.5 py-2 bg-[#0E0E12] border-t border-[rgba(255,255,255,0.04)]">
				<p className="text-[9px] font-medium truncate text-foreground/90">{template.name}</p>
				<p className="text-[8px] text-muted-foreground capitalize">
					{template.category}
				</p>
			</div>
		</div>
	);
};

const PresetGalleryPanel: React.FC = () => {
	const clip = useEngineSelector(selectActiveClip);
	const selection = useEngineSelector(selectSelection);
	const allClips = useEngineSelector((p: any) => p.clips || {});
	const [fontsLoaded, setFontsLoaded] = useState(false);

	useEffect(() => {
		const families = [...new Set(templates.map((t) => t.typography.fontFamily))];
		Promise.allSettled(
			families.map((f) => document.fonts.load(`400 24px "${f}"`)),
		).then(() => setFontsLoaded(true));
	}, []);

	const captionClipIds = useMemo(() => {
		const ids: string[] = [];
		if (selection.length > 0) {
			for (const id of selection) {
				if (allClips[id]?.type === "caption") ids.push(id);
			}
		}
		if (ids.length === 0 && clip && clip.type === "caption") {
			ids.push(clip.id);
		}
		if (ids.length === 0) {
			for (const [id, c] of Object.entries(allClips)) {
				if ((c as any)?.type === "caption") ids.push(id);
			}
		}
		return ids;
	}, [selection, clip, allClips]);

	const appliedTemplateId = useMemo(() => {
		if (captionClipIds.length === 0) return null;
		const firstClip = allClips[captionClipIds[0]] as any;
		return (firstClip?.details?.appliedTemplateId as string) ?? null;
	}, [captionClipIds, allClips]);

	const handleApplyPreset = useCallback(
		(template: CaptionTemplate) => {
			applyCaptionTemplate(template, captionClipIds);
		},
		[captionClipIds],
	);

	if (captionClipIds.length === 0) {
		return (
			<div className="flex flex-col items-center justify-center h-full text-muted-foreground text-[9px] gap-1 px-2 text-center">
				<p>Select a caption clip to apply presets</p>
			</div>
		);
	}

	return (
		<div className="flex flex-col h-full min-h-0">
			<ScrollArea className="h-full">
				<div className="p-2 flex flex-col gap-2">
					{templates.map((template) => (
						<PresetCard
							key={template.id}
							template={template}
							isActive={appliedTemplateId === template.id}
							onClick={() => handleApplyPreset(template)}
							fontsLoaded={fontsLoaded}
						/>
					))}
				</div>
			</ScrollArea>
		</div>
	);
};

export default PresetGalleryPanel;
