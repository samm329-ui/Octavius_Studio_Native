import React, { useState, useEffect, type RefObject } from "react";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { usePanelVisibility } from "../panel-visibility-context";
import { GeniePanel } from "./genie-panel";
import { ResizablePanelWrapper } from "./resizable-panel-wrapper";
import CropModal from "../crop-modal/crop-modal";
import Scene from "../scene";
import type { SceneRef } from "../scene/scene.types";
import MediaToolbar from "../media-toolbar";
import EditingToolbar from "../editing-toolbar";
import Timeline from "../timeline";
import { KeyframeEditorStrip } from "../panels/keyframe-editor-strip";
import { SidePanel, VerticalTimelineMeter } from "./sidebar-panels";

export const CenterArea = ({
	sceneRef,
}: {
	sceneRef: RefObject<SceneRef | null>;
}) => {
	const { panelVisibility } = usePanelVisibility();
	const [waveformMeterVisible, setWaveformMeterVisible] = useState(false);
	const [keyframeEditorOpen, setKeyframeEditorOpen] = useState(false);

	useEffect(() => {
		const h = (e: CustomEvent) => setWaveformMeterVisible(!!e.detail);
		window.addEventListener("timeline-waveform-toggle", h as EventListener);
		return () => window.removeEventListener("timeline-waveform-toggle", h as EventListener);
	}, []);

	useEffect(() => {
		const h = (e: CustomEvent) => setKeyframeEditorOpen(!!e.detail);
		window.addEventListener("timeline-keyframe-editor-toggle", h as EventListener);
		return () => window.removeEventListener("timeline-keyframe-editor-toggle", h as EventListener);
	}, []);

	const showTopRow = panelVisibility.preview || panelVisibility.keyframePanel;

	return (
		<div className="flex flex-col bg-background h-full min-w-0 overflow-hidden">
			<ResizablePanelGroup
				direction="vertical"
				className="h-full min-h-0 min-w-0"
				onLayout={() => window.dispatchEvent(new Event("editor-panel-layout"))}
			>
				{showTopRow && (
					<ResizablePanel id="center-top" order={1} defaultSize={60} minSize={10} className="min-h-0 min-w-0">
						<ResizablePanelGroup
							direction="horizontal"
							className="h-full min-h-0 min-w-0"
							onLayout={() => window.dispatchEvent(new Event("editor-panel-layout"))}
						>
							{panelVisibility.preview && (
								<ResizablePanel
									id="preview"
									order={1}
									defaultSize={panelVisibility.keyframePanel ? 70 : 100}
									minSize={20}
									className="min-h-0 min-w-0"
								>
									<GeniePanel panel="preview" className="h-full min-h-0">
										<ResizablePanelWrapper id="scene" rounded>
											<div className="flex-1 relative overflow-hidden w-full h-full min-h-0 studio-panel">
												<div className="absolute left-3 top-2 z-20 text-[11px] font-medium text-foreground/90">
													Program Monitor
												</div>
												<CropModal />
												<Scene ref={sceneRef} />
											</div>
										</ResizablePanelWrapper>
									</GeniePanel>
								</ResizablePanel>
							)}
							{panelVisibility.preview && panelVisibility.keyframePanel && <ResizableHandle className="w-2" />}
							{panelVisibility.keyframePanel && (
								<ResizablePanel
									id="keyframePanel"
									order={2}
									defaultSize={panelVisibility.preview ? 30 : 100}
									minSize={10}
									className="min-h-0 min-w-0"
								>
									<GeniePanel panel="keyframePanel" className="h-full min-h-0">
										<ResizablePanelWrapper id="sidepanel" rounded>
											<SidePanel />
										</ResizablePanelWrapper>
									</GeniePanel>
								</ResizablePanel>
							)}
						</ResizablePanelGroup>
					</ResizablePanel>
				)}
				{showTopRow && panelVisibility.timeline && <ResizableHandle className="h-2" />}
				{panelVisibility.timeline && (
					<ResizablePanel
						id="timeline"
						order={2}
						defaultSize={showTopRow ? 40 : 100}
						minSize={10}
						className="min-h-0 min-w-0"
					>
						<GeniePanel panel="timeline" className="h-full min-h-0">
							<ResizablePanelWrapper id="timeline" rounded>
								<div className="w-full h-full flex flex-col overflow-hidden min-h-0 studio-panel-muted">
									<MediaToolbar />
									<div className="flex-1 min-h-0 flex overflow-hidden">
										<EditingToolbar className="flex-none" />
										{waveformMeterVisible && <VerticalTimelineMeter />}
										<div className="flex-1 min-h-0 border-r border-border/40 relative overflow-hidden">
											<Timeline />
											<div className="absolute right-0 top-0 bottom-0 w-1.5 bg-border/60 cursor-col-resize hover:bg-primary/50 transition-colors z-50" />
										</div>
									</div>
									{keyframeEditorOpen && (
										<KeyframeEditorStrip
											onClose={() => window.dispatchEvent(new CustomEvent("timeline-keyframe-editor-toggle", { detail: false }))}
										/>
									)}
								</div>
							</ResizablePanelWrapper>
						</GeniePanel>
					</ResizablePanel>
				)}
			</ResizablePanelGroup>
		</div>
	);
};

export const SceneContainer = ({
	sceneRef,
}: {
	sceneRef: RefObject<SceneRef | null>;
}) => (
	<div className="flex flex-col bg-background h-full">
		<div className="flex-1 min-h-0">
			<ResizablePanelGroup direction="vertical" className="h-full">
				<ResizablePanel defaultSize={65} minSize={10}>
					<ResizablePanelWrapper id="scene" rounded>
						<div className="flex-1 relative overflow-hidden w-full h-full">
							<CropModal />
							<Scene ref={sceneRef} />
						</div>
					</ResizablePanelWrapper>
				</ResizablePanel>
				<ResizableHandle />
				<ResizablePanel defaultSize={35} minSize={10}>
					<ResizablePanelWrapper id="media-toolbar" rounded>
						<MediaToolbar />
					</ResizablePanelWrapper>
				</ResizablePanel>
			</ResizablePanelGroup>
		</div>
	</div>
);
