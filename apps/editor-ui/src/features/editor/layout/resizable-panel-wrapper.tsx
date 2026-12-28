import React, { type ReactNode, useLayoutEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { cn } from "@/lib/utils";
import { useFullscreen, FLOATING_PANEL_IDS, getPanelExpansionLayer } from "./editor-context";
import { MENU_TOP_LAYER_ID, setMenuPortalContainer } from "./menu-portal";
import { usePanelFullscreenAnimation } from "./use-panel-fullscreen-animation";
import { computeExpandedRect } from "../panels/panel-expand-animation";
import { coverNativePreview } from "../player/native-preview-ownership";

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
		isMonitor,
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

	const monitorLayerRef = useRef<HTMLDivElement>(null);
	const menuLayerRef = useRef<HTMLDivElement>(null);
	const monitorMenuOwner = useRef(Symbol("monitor-menu-portal"));
	const floatingMenuOwner = useRef(Symbol("floating-menu-portal"));
	const previewCoverOwner = useRef(Symbol("floating-panel-preview-cover"));
	const isMonitorExpanded = isMonitor && isFullscreen;
	const coversNativePreview = isFloating && !isMonitor && phase !== "idle";
	useLayoutEffect(() => {
		if (!coversNativePreview) return;
		return coverNativePreview(previewCoverOwner.current);
	}, [coversNativePreview]);
	useLayoutEffect(() => {
		const layer = monitorLayerRef.current;
		if (!isMonitorExpanded || !layer?.showPopover) return;
		layer.showPopover();
		window.dispatchEvent(new Event("editor-panel-layout"));
		const frame = requestAnimationFrame(() => window.dispatchEvent(new Event("editor-panel-layout")));
		return () => {
			cancelAnimationFrame(frame);
			if (layer.matches(":popover-open")) layer.hidePopover();
			window.dispatchEvent(new Event("editor-panel-layout"));
		};
	}, [isMonitorExpanded]);

	// Menus opened by controls inside an expanded monitor must be in the same
	// top layer as the monitor; otherwise their body portal paints behind it.
	useLayoutEffect(() => {
		if (!isMonitorExpanded) return;
		const layer = menuLayerRef.current;
		if (!layer?.showPopover) return;
		layer.showPopover();
		setMenuPortalContainer(layer, monitorMenuOwner.current, 1);
		return () => {
			setMenuPortalContainer(null, monitorMenuOwner.current, 1);
			if (layer.matches(":popover-open")) layer.hidePopover();
		};
	}, [isMonitorExpanded]);

	// Non-monitor floating panels live in a body-level layer; portal their
	// menus into that same layer so z-50 content is not trapped below z-9999.
	const isFloatingActive = isFloating && phase !== "idle";
	useLayoutEffect(() => {
		if (!isFloatingActive || isMonitorExpanded) return;
		setMenuPortalContainer(getPanelExpansionLayer(), floatingMenuOwner.current, 0);
		return () => setMenuPortalContainer(null, floatingMenuOwner.current, 0);
	}, [isFloatingActive, isMonitorExpanded]);

	if (isAnyFullscreen && !isFullscreen && !FLOATING_PANEL_IDS.has(fullscreenPanel!)) return null;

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
		? "fixed z-[9999] bg-[#1C1F24] border border-[#30343B] shadow-[0_24px_64px_rgba(0,0,0,0.5),inset_0_1px_0_rgba(255,255,255,0.05)] overflow-hidden"
		: isMonitorExpanded
			? "z-[9999] w-full max-w-[800px] max-h-[700px] rounded-lg border border-white/10 shadow-2xl"
			: isFullscreen
			? "fixed inset-0 z-[9999] bg-card"
			: "";
	const showChrome = isFloating && !isMonitor ? (phase === "expanded" || phase === "expanding") : isFullscreen;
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
			{/* Right-click on an empty panel does nothing: the global
			    "Focus / Maximize / Hide panel" menu was unwanted and fired
			    everywhere. Child context menus still handle their own. */}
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
				onContextMenu={(e) => e.preventDefault()}
			>
				{isFloating && !isMonitor && id !== "sidepanel" ? (
					<div className="panel-expand-group h-full w-full min-h-0 flex flex-col" style={{ ["--peg-delay" as string]: "0ms" }}>
						{children}
					</div>
				) : (
					children
				)}
				{isSelected && (
					<div
						className={cn(
							"absolute inset-0 pointer-events-none ring-1 ring-[rgba(139,120,214,0.4)] ring-inset z-50 transition-opacity duration-300 ease-[cubic-bezier(0.16,1,0.3,1)]",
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
							className="bg-[rgba(0,0,0,0.5)] hover:bg-[rgba(139,120,214,0.4)] text-white p-1 rounded-md border border-[rgba(255,255,255,0.1)] transition-colors"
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

	if (isMonitor) {
		// Top-layer placement keeps the same canvas/video mounted. The monitor
		// also resizes once, without running backdrop filters over moving video.
		return (
			<>
				<div
					ref={monitorLayerRef}
					popover={isMonitorExpanded ? "manual" : undefined}
					className={isMonitorExpanded
						? "fixed inset-0 z-[9998] m-0 grid h-full max-h-none w-full max-w-none place-items-center overflow-hidden border-0 bg-transparent px-7 pb-12 pt-[60px]"
						: "h-full min-h-0"}
				>
					{isMonitorExpanded && (
						<div aria-hidden="true" className="absolute inset-0 bg-black/40" onClick={() => setFullscreenPanel(null)} />
					)}
					{shell}
				</div>
				{isMonitorExpanded && (
					<div
						ref={menuLayerRef}
						id={MENU_TOP_LAYER_ID}
						popover="manual"
						className="fixed left-0 top-0 z-[10060] m-0 h-0 w-0 overflow-visible border-0 bg-transparent"
					/>
				)}
			</>
		);
	}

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
