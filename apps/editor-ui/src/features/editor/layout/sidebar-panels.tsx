import React, { useRef, useEffect } from "react";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { Tabs, TabsList, TabsTrigger, TabsContent } from "@/components/ui/tabs";
import { usePanelVisibility } from "../panel-visibility-context";
import { useEngineSelector, useEngineDispatch } from "../engine/engine-provider";
import { selectSelection, selectRotoscopePanelOpen } from "../engine/selectors";
import { setShowVideoScopes, setRotoscopePanelOpen } from "../engine/commands";
import { pollNativeMeter, meterDbToUnit } from "../player/lib/native-meter-tick";
import { usePanelSelection } from "./editor-context";
import { GeniePanel } from "./genie-panel";
import { ResizablePanelWrapper } from "./resizable-panel-wrapper";
import SourceControlPanel from "../panels/source-control-panel";
import ProjectPanel from "../panels/project-panel";
import EffectControlsPanel from "../panels/effect-controls-panel";
import TextPropertiesPanel from "../panels/text-properties-panel";
import SubtitlePanel from "../panels/subtitle-panel";
import { ScreenRecordingPanel } from "../recordly/ui/screen-recording-panel";
import TransitionPanel from "../panels/transition-panel";
import Timeline from "../timeline";
import EditingToolbar from "../editing-toolbar";
import VideoScopesPanel from "../panels/video-scopes-panel";
import RotoscopePanel from "../panels/rotoscope/rotoscope-panel";

export const LeftSidebar = () => {
	const { panelVisibility } = usePanelVisibility();
	if (!panelVisibility.sourceMonitor && !panelVisibility.projectPanel) return null;
	return (
		<div className="w-full flex flex-none h-[calc(100vh-60px)]">
			<ResizablePanelGroup direction="vertical" className="w-full min-h-0" onLayout={() => window.dispatchEvent(new Event("editor-panel-layout"))}>
				{panelVisibility.sourceMonitor && (
					<ResizablePanel id="sourceMonitor" order={1} defaultSize={59} minSize={5} className="min-h-0">
						<GeniePanel panel="sourceMonitor" className="h-full min-h-0">
							<ResizablePanelWrapper id="source" rounded>
								<SourceControlPanel />
							</ResizablePanelWrapper>
						</GeniePanel>
					</ResizablePanel>
				)}
				{panelVisibility.sourceMonitor && panelVisibility.projectPanel && <ResizableHandle className="h-2" />}
				{panelVisibility.projectPanel && (
					<ResizablePanel id="projectPanel" order={2} defaultSize={41} minSize={5} className="min-h-0">
						<GeniePanel panel="projectPanel" className="h-full min-h-0">
							<ResizablePanelWrapper id="project" rounded>
								<ProjectPanel />
							</ResizablePanelWrapper>
						</GeniePanel>
					</ResizablePanel>
				)}
			</ResizablePanelGroup>
		</div>
	);
};

export function EffectControlsEmptyState() {
	return (
		<div className="flex h-full min-h-0 w-full flex-col items-center justify-center px-6 text-center">
			<svg width="28" height="28" viewBox="0 0 48 48" fill="none" aria-hidden="true" className="shrink-0 text-muted-foreground" strokeWidth="1.5">
				<line x1="8" y1="12" x2="25.5" y2="12" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
				<line x1="34.5" y1="12" x2="40" y2="12" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
				<circle cx="30" cy="12" r="4" stroke="currentColor" strokeWidth="2" />
				<line x1="8" y1="24" x2="12.5" y2="24" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
				<line x1="21.5" y1="24" x2="40" y2="24" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
				<circle cx="17" cy="24" r="4" stroke="currentColor" strokeWidth="2" />
				<line x1="8" y1="36" x2="28.5" y2="36" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
				<line x1="37.5" y1="36" x2="40" y2="36" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
				<circle cx="33" cy="36" r="4" stroke="currentColor" strokeWidth="2" />
			</svg>
			<h3 className="mt-4 text-[13px] font-semibold leading-[1.3] text-foreground">
				No clip selected
			</h3>
			<p className="mt-1.5 max-w-[240px] text-[11px] leading-[1.5] text-muted-foreground">
				Select a clip in the timeline to edit its properties and effects.
			</p>
		</div>
	);
}

export const RightSidebar = () => {
	const { selectedPanel, setSelectedPanel } = usePanelSelection();
	const selection = useEngineSelector(selectSelection);
	const hasClipSelected = selection.length > 0;
	const { panelVisibility } = usePanelVisibility();

	if (!panelVisibility.effectControls) return null;

	return (
		<GeniePanel panel="effectControls">
			<div className="studio-panel flex flex-col h-[calc(100vh-60px)] w-full min-w-0 overflow-hidden rounded-lg">
				<div className="flex flex-col h-full min-h-0 relative">
					{selectedPanel === "effects" && (
						<div className="absolute inset-0 pointer-events-none ring-1 ring-[rgba(167,139,250,0.4)] ring-inset z-50 rounded-lg" />
					)}
					<Tabs defaultValue="effects" className="flex flex-col h-full" onClick={(e) => e.stopPropagation()}>
						<TabsList className="studio-tabbar flex-none h-9 px-1 border-b rounded-none w-full flex overflow-x-auto no-scrollbar justify-start">
							<TabsTrigger value="effects" className="text-[10px] h-full px-2 rounded-none font-medium shrink-0 whitespace-nowrap" title="Effect Controls" onClick={() => setSelectedPanel("effects")}>
								Effect Controls
							</TabsTrigger>
							<TabsTrigger value="text" className="text-[10px] h-full px-2 rounded-none font-medium shrink-0 whitespace-nowrap" title="Text" onClick={() => setSelectedPanel("text")}>
								Text
							</TabsTrigger>
							<TabsTrigger value="subtitle" className="text-[10px] h-full px-2 rounded-none font-medium shrink-0 whitespace-nowrap" title="Subtitle" onClick={() => setSelectedPanel("subtitle")}>
								Subtitle
							</TabsTrigger>
							<TabsTrigger value="recording" className="text-[10px] h-full px-2 rounded-none font-medium shrink-0 whitespace-nowrap" title="Screen Recording" onClick={() => setSelectedPanel("recording")}>
								Recording
							</TabsTrigger>
						</TabsList>
						<TabsContent value="effects" className="flex-1 overflow-hidden mt-0">
							{hasClipSelected ? <EffectControlsPanel /> : <EffectControlsEmptyState />}
						</TabsContent>
						<TabsContent value="text" className="flex-1 overflow-hidden mt-0">
							<TextPropertiesPanel />
						</TabsContent>
						<TabsContent value="subtitle" className="flex-1 overflow-hidden mt-0">
							<SubtitlePanel />
						</TabsContent>
						<TabsContent value="recording" className="flex-1 overflow-hidden mt-0">
							<ScreenRecordingPanel />
						</TabsContent>
					</Tabs>
				</div>
			</div>
		</GeniePanel>
	);
};

export const SidePanel = () => (
	<div className="studio-panel flex flex-col w-full h-full min-h-0 overflow-hidden">
		<TransitionPanel />
	</div>
);

export const TimelineContainer = () => (
	<div className="w-full h-full flex">
		<EditingToolbar className="flex-none" />
		<div className="flex-1 min-h-0 border-r border-border/40">
			<Timeline />
		</div>
	</div>
);

export const VideoScopesPanelWrapper = () => {
	const dispatch = useEngineDispatch();
	const { panelVisibility } = usePanelVisibility();
	const engineShow = useEngineSelector((s: any) => s.ui?.showVideoScopes ?? false);
	const shouldShow = panelVisibility.videoScopes;
	useEffect(() => {
		if (shouldShow !== engineShow) {
			dispatch(setShowVideoScopes(shouldShow));
		}
	}, [shouldShow, engineShow, dispatch]);
	if (!shouldShow) return null;
	return (
		<GeniePanel panel="videoScopes">
			<VideoScopesPanel />
		</GeniePanel>
	);
};

export const RotoscopePanelWrapper = () => {
	const dispatch = useEngineDispatch();
	const { panelVisibility } = usePanelVisibility();
	const engineOpen = useEngineSelector(selectRotoscopePanelOpen);
	const shouldShow = panelVisibility.rotoscopePanel;
	useEffect(() => {
		if (shouldShow !== engineOpen) {
			dispatch(setRotoscopePanelOpen(shouldShow));
		}
	}, [shouldShow, engineOpen, dispatch]);
	if (!shouldShow) return null;
	return (
		<GeniePanel panel="rotoscopePanel">
			<RotoscopePanel />
		</GeniePanel>
	);
};

export function VerticalTimelineMeter() {
	const isPlaying = useEngineSelector((s) => s.ui?.isPlaying ?? false);
	const fillRef = useRef<HTMLDivElement>(null);
	const peakLineRef = useRef<HTMLDivElement>(null);
	const dbTextRef = useRef<HTMLDivElement>(null);
	const levelPeakRef = useRef(0);
	const peakTimerRef = useRef(0);
	const rafRef = useRef<number | null>(null);

	const isPlayingRef = useRef(isPlaying);
	isPlayingRef.current = isPlaying;
	// Tapped frames from the native session mix (PCM post-rack) — the file's
	// web decode is gone. A `null` tap holds the last known level (meter dark),
	// never snaps to silence.
	const latestDbRef = useRef<number | null>(null);
	const lastPollRef = useRef(0);
	const pendingRef = useRef(false);

	useEffect(() => {
		const tick = () => {
			rafRef.current = requestAnimationFrame(tick);
			if (!isPlayingRef.current) return;
			const now = performance.now();
			if (!pendingRef.current && now - lastPollRef.current >= 100) {
				lastPollRef.current = now;
				pendingRef.current = true;
				void pollNativeMeter().then(
					(frame) => {
						pendingRef.current = false;
						latestDbRef.current = frame ? frame.rmsDb : null;
					},
					() => {
						pendingRef.current = false;
					},
				);
			}
			const db = latestDbRef.current;
			const normalized = meterDbToUnit(db ?? -Infinity);
			if (fillRef.current) fillRef.current.style.height = `${normalized * 100}%`;
			if (dbTextRef.current) dbTextRef.current.textContent = db !== null ? db.toFixed(1) : "-∞";
			if (normalized >= levelPeakRef.current) {
				levelPeakRef.current = normalized;
				peakTimerRef.current = 0;
				if (peakLineRef.current) peakLineRef.current.style.bottom = `${normalized * 100}%`;
			} else {
				peakTimerRef.current++;
				if (peakTimerRef.current > 30) {
					levelPeakRef.current = normalized;
					peakTimerRef.current = 0;
					if (peakLineRef.current) peakLineRef.current.style.bottom = `${normalized * 100}%`;
				}
			}
		};
		rafRef.current = requestAnimationFrame(tick);
		return () => {
			if (rafRef.current) cancelAnimationFrame(rafRef.current);
		};
	}, []);

	return (
		<div className="flex flex-col items-center bg-[#101014] border-l border-[#34343E] w-8 shrink-0 select-none py-1" style={{ minHeight: 0 }}>
			<div ref={dbTextRef} className="text-[7px] font-mono text-muted-foreground tabular-nums leading-none mb-1">-∞</div>
			<div className="relative w-1.5 flex-1 rounded-full overflow-hidden bg-white/10 min-h-[40px]">
				<div
					ref={fillRef}
					className="absolute bottom-0 left-0 right-0 transition-[height] duration-[50ms] ease-linear"
					style={{
						height: "0%",
						background: "linear-gradient(to top, #22c55e 0%, #22c55e 50%, #eab308 75%, #ef4444 100%)",
					}}
				/>
				<div ref={peakLineRef} className="absolute left-0 right-0 h-[2px] bg-white/70" style={{ bottom: "0%" }} />
			</div>
			<div className="text-[6px] text-muted-foreground/30 mt-1">dB</div>
		</div>
	);
}
