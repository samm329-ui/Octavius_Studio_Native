import React, { type ReactNode } from "react";
import { createPortal } from "react-dom";
import { cn } from "@/lib/utils";
import { useFullscreen, FLOATING_PANEL_IDS, getPanelExpansionLayer } from "./editor-context";
import { usePanelFullscreenAnimation } from "./use-panel-fullscreen-animation";
import { computeExpandedRect } from "../panels/panel-expand-animation";

export interface ResizablePanelWrapperProps {
	id: string;
	children: ReactNode;
	className?: string;
	rounded?: boolean;
}

export function ResizablePanelWrapper({
	id,
	children,
	className,
	rounded,
}: ResizablePanelWrapperProps) {
	const { fullscreenPanel, setFullscreenPanel } = useFullscreen();
	const {
		isFullscreen,
		isAnyFullscreen,
		isSelected,
		isFloating,
		phase,
		contentHidden,
		scrimVisible,
		wrapperRef,
		placeholderRef,
		flightOriginRef,
		compactRectRef,
		handleClick,
		toggle,
	} = usePanelFullscreenAnimation(id);

	if (isAnyFullscreen && !isFullscreen && !FLOATING_PANEL_IDS.has(fullscreenPanel!)) return null;

	const isFloatingActive = isFloating && phase !== "idle";
	const floatingInline: React.CSSProperties | undefined = (() => {
		if (!isFloating) return undefined;
		if (phase === "expanding") {
			const r = flightOriginRef.current ?? compactRectRef.current;
			if (r) return { left: r.left, top: r.top, width: r.width, height: r.height } as React.CSSProperties;
			return undefined;
		}
		if (phase === "expanded" || phase === "collapsing") {
			const r = computeExpandedRect(id);
			return { left: r.left, top: r.top, width: r.width, height: r.height } as React.CSSProperties;
		}
		return undefined;
	})();

	const radiusCls = rounded && phase === "idle" && !isFullscreen ? "rounded-lg" : isFloatingActive ? "rounded-lg" : "";
	const fullscreenCls = isFloatingActive
		? "fixed z-[9999] bg-[#18181D] border border-white/10 shadow-[0_0_0_1px_rgba(255,255,255,0.03),0_24px_64px_rgba(0,0,0,0.55),0_12px_28px_rgba(0,0,0,0.35),inset_0_1px_0_rgba(255,255,255,0.04)] overflow-hidden"
		: isFullscreen
			? "fixed inset-0 z-[9999] bg-card"
			: "";
	const showChrome = isFloating ? (phase === "expanded" || phase === "expanding") : isFullscreen;
	const scrimMounted = isFloatingActive;

	const shell = (
		<>
			{scrimMounted && (
				<div
					aria-hidden="true"
					className="fixed inset-0 z-[9998] bg-black/40 backdrop-blur-[6px] transition-[background-color,backdrop-filter] duration-[480ms] ease-[cubic-bezier(0.16,1,0.3,1)]"
					style={{ opacity: scrimVisible ? 1 : 0 }}
					onClick={() => {
						if (phase === "expanded") setFullscreenPanel(null);
					}}
					onDoubleClick={(e) => e.stopPropagation()}
				/>
			)}
			<div
				ref={wrapperRef}
				data-expand-flight={isFloatingActive ? "active" : undefined}
				className={cn(
					"relative group h-full min-h-0 overflow-hidden",
					fullscreenCls,
					"studio-panel",
					radiusCls,
					className,
					contentHidden && isFloatingActive && "panel-content-hidden"
				)}
				style={phase === "expanding" || phase === "expanded" ? floatingInline : undefined}
				onDoubleClick={toggle}
				onClick={handleClick}
			>
				{isFloating && id !== "sidepanel" ? (
					<div className="panel-expand-group h-full w-full min-h-0 flex flex-col" style={{ ["--peg-delay" as string]: "0ms" }}>
						{children}
					</div>
				) : (
					children
				)}
				{isSelected && (
					<div
						className={cn(
							"absolute inset-0 pointer-events-none ring-1 ring-[rgba(167,139,250,0.4)] ring-inset z-50 transition-opacity duration-300 ease-[cubic-bezier(0.16,1,0.3,1)]",
							radiusCls,
							isFloating && (phase === "expanding" || phase === "expanded") ? "opacity-0" : "opacity-100"
						)}
					/>
				)}
				{showChrome && (
					<div className="absolute top-2 right-2 z-[10000]">
						<button
							onClick={(e) => {
								e.stopPropagation();
								setFullscreenPanel(null);
							}}
							onDoubleClick={(e) => e.stopPropagation()}
							aria-label="Close expanded panel"
							className="bg-[rgba(0,0,0,0.5)] hover:bg-[rgba(167,139,250,0.4)] text-white p-1 rounded-md border border-[rgba(255,255,255,0.1)] transition-colors"
						>
							<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
								<path d="M18 6L6 18M6 6l12 12" />
							</svg>
						</button>
					</div>
				)}
			</div>
		</>
	);

	return (
		<>
			{isFloatingActive && (
				<div ref={placeholderRef} aria-hidden="true" className={cn("h-full min-h-0 w-full min-w-0 studio-panel", rounded ? "rounded-lg" : "")} />
			)}
			{isFloating && isFloatingActive ? (getPanelExpansionLayer() ? createPortal(shell, getPanelExpansionLayer()!) : shell) : shell}
		</>
	);
}

export default ResizablePanelWrapper;
