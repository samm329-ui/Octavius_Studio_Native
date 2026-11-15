"use client";

/**
 * scene/scale-control.tsx — compact monitor utility (spec §12-17)
 *
 * Clip Scale control linked to Effect Controls → Scale (same engine fields,
 * same dual dispatch). Renders as an INLINE compact control (~118×30) meant
 * for the Preview transport row's right-aligned utility slot — not a floating
 * button. Dropdown opens upward (the transport row sits at the panel bottom).
 */

import { ChevronDown, Minus, Plus } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { updateTransform } from "../engine/commands";
import { engineStore } from "../engine/engine-core";
import {
	useEngineDispatch,
	useEngineSelector,
} from "../engine/engine-provider";
import { selectSelection } from "../engine/selectors";

const PRESETS = [25, 50, 75, 100, 150, 200] as const;
const MIN_SCALE = 1;
const MAX_SCALE = 500;
const STEP = 10;

function clamp(v: number) {
	return Math.max(MIN_SCALE, Math.min(MAX_SCALE, Math.round(v)));
}

export default function ScaleControl() {
	const dispatch = useEngineDispatch();
	const selection = useEngineSelector(selectSelection);
	const clip = useEngineSelector((s) => {
		const sel = s.ui?.selection;
		const id = sel && sel.length > 0 ? sel[0] : null;
		if (!id) return null;
		return (s.clips as Record<string, any>)[id] ?? null;
	});

	const hasSelection = selection.length > 0;
	const currentScale = clip
		? clip.transform?.scaleX !== undefined
			? Math.round(clip.transform.scaleX * 100)
			: (clip.details as any)?.scale !== undefined
				? Math.round(Number((clip.details as any).scale))
				: 100
		: 100;

	const [open, setOpen] = useState(false);
	const rootRef = useRef<HTMLDivElement>(null);

	useEffect(() => {
		if (!open) return;
		const onDown = (e: MouseEvent) => {
			if (!rootRef.current?.contains(e.target as Node)) setOpen(false);
		};
		const onKey = (e: KeyboardEvent) => {
			if (e.key === "Escape") setOpen(false);
		};
		document.addEventListener("mousedown", onDown);
		document.addEventListener("keydown", onKey);
		return () => {
			document.removeEventListener("mousedown", onDown);
			document.removeEventListener("keydown", onKey);
		};
	}, [open]);

	const apply = useCallback(
		(pct: number) => {
			const v = clamp(pct);
			const sel = (engineStore.getState() as any).ui?.selection as
				| string[]
				| undefined;
			const ids: string[] = sel && sel.length > 0 ? sel : clip ? [clip.id] : [];
			if (ids.length === 0) return;
			const factor = v / 100;
			for (const id of ids) {
				dispatch(updateTransform(id, { scaleX: factor, scaleY: factor }));
				dispatch({
					type: "UPDATE_CLIP",
					payload: { clipId: id, details: { scale: v } },
				} as any);
			}
		},
		[clip, dispatch],
	);

	if (!hasSelection) {
		// Disabled at 100% — visible but non-interactive (user decision).
		return (
			<div
				className="flex h-[30px] items-center select-none opacity-50"
				style={{
					background: "#15171D",
					border: "1px solid rgba(255,255,255,0.065)",
					borderRadius: 7,
				}}
			>
				<span className="px-3 text-[11px] font-medium tabular-nums text-white/30">
					100%
				</span>
			</div>
		);
	}

	return (
		<div
			ref={rootRef}
			className="relative flex h-[30px] flex-none items-center"
		>
			<div
				className="flex h-[30px] items-center overflow-visible"
				style={{
					background: "#15171D",
					border: "1px solid rgba(255,255,255,0.065)",
					borderRadius: 7,
				}}
			>
				{/* Minus zone — 30px */}
				<button
					type="button"
					onClick={() => apply(currentScale - STEP)}
					title="Decrease scale (−10%)"
					className="flex h-[28px] w-[30px] items-center justify-center rounded-l-[7px] text-[#9999A6] transition-colors hover:bg-white/[0.05] hover:text-[#E5E1EA] focus-visible:outline focus-visible:outline-1 focus-visible:outline-[rgba(167,139,250,0.55)]"
				>
					<Minus className="h-[13px] w-[13px]" />
				</button>

				{/* Value zone — 48px, perfectly centered */}
				<button
					type="button"
					onClick={() => setOpen((o) => !o)}
					title="Clip Scale — linked to Effect Controls → Scale"
					className="flex h-[28px] w-[48px] items-center justify-center border-x border-white/[0.06] text-[11px] font-medium tabular-nums text-[#E6E6EC] transition-colors hover:bg-white/[0.05] focus-visible:outline focus-visible:outline-1 focus-visible:outline-[rgba(167,139,250,0.55)]"
				>
					<span className="flex items-center gap-0.5">
						{currentScale}%
						<ChevronDown
							className={`h-2.5 w-2.5 text-white/35 transition-transform ${open ? "rotate-180" : ""}`}
						/>
					</span>
				</button>

				{/* Plus zone — 30px */}
				<button
					type="button"
					onClick={() => apply(currentScale + STEP)}
					title="Increase scale (+10%)"
					className="flex h-[28px] w-[30px] items-center justify-center rounded-r-[7px] text-[#9999A6] transition-colors hover:bg-white/[0.05] hover:text-[#E5E1EA] focus-visible:outline focus-visible:outline-1 focus-visible:outline-[rgba(167,139,250,0.55)]"
				>
					<Plus className="h-[13px] w-[13px]" />
				</button>
			</div>

			{open && (
				<div
					className="absolute bottom-full right-0 z-[210] mb-1.5 min-w-[110px] overflow-hidden rounded-md border border-white/[0.07] bg-[#15171D] py-1 shadow-xl"
					style={{ boxShadow: "0 6px 20px rgba(0,0,0,0.55)" }}
				>
					{PRESETS.map((p) => (
						<button
							key={p}
							type="button"
							onClick={() => {
								apply(p);
								setOpen(false);
							}}
							className={`w-full px-3 py-1.5 text-left text-[11px] tabular-nums transition-colors hover:bg-white/[0.06] ${
								p === currentScale ? "text-[#A78BFA]" : "text-white/80"
							}`}
						>
							{p}%
						</button>
					))}
					<div className="my-1 h-px bg-white/[0.06]" />
					<button
						type="button"
						onClick={() => {
							apply(100);
							setOpen(false);
						}}
						className="w-full px-3 py-1.5 text-left text-[11px] text-white/60 transition-colors hover:bg-white/[0.06] hover:text-white/90"
					>
						Reset 100%
					</button>
				</div>
			)}
		</div>
	);
}
