"use client";

import("./data/font-imports");

import React, { useState, useEffect, useRef } from "react";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { useShortcut } from "./hooks/use-shortcuts";
import { useMarkerShortcuts } from "./panels/timeline-markers";
import useTimelineEvents from "./hooks/use-timeline-events";
import useDataState from "./store/use-data-state";
import { usePanelVisibility, PanelVisibilityProvider } from "./panel-visibility-context";
import { useIsLargeScreen } from "@/hooks/use-media-query";
import { useEngineDispatch, useEngineSelector, EngineProvider } from "./engine/engine-provider";
import { engineStore, createEmptyProject } from "./engine/engine-core";
import { setGlobalGrading } from "./engine/commands";
import { isNativeShell, reportBootReady } from "./bridge/native-event-bridge";
import { nativePersistenceClient } from "./bridge/native-persistence-client";
import { installNativeTransport, uninstallNativeTransport } from "./player/native-transport";
import { installNativeTransportDriver, uninstallNativeTransportDriver } from "./player/native-transport-driver";
import { installNativePreview, uninstallNativePreview } from "./player/native-preview";
import { startNativePreviewAlwaysOn } from "./player/native-preview-always-on";
import { installNativeRevisionMirror, subscribeNativeProjectChanged, WHOLE_PROJECT_SLICE } from "./bridge/native-revision-mirror";
import { noteNativeProjectRevision } from "./player/native-preview-revision";
import { scheduleMattePreviewStage } from "./rotoscope/bridge/matte-preview-stager";
import { refreshNativeHistoryState } from "./bridge/native-history-state";
import { performUndo, performRedo } from "./bridge/native-history-actions";
import { installNativeAudioDriver, uninstallNativeAudioDriver } from "./player/native-audio-driver";
import { FONTS, BUNDLED_FONTS } from "./data/fonts";
import { SECONDARY_FONT, SECONDARY_FONT_URL } from "./constants/constants";
import { loadFonts, toFontData } from "./utils/fonts";
import { MaskDrawingProvider } from "./panels/mask-drawing-context";
import { HSLEyedropperProvider } from "./panels/hsl-eyedropper-context";
import { AudioGraphMount } from "./panels/audio-graph-mount";
import PanelAnimationLayer from "./panels/panel-animation-layer";
import { BrowserAgentWindow } from "@/features/browser-agent";

import { validateProjectLumetri, saveProjectToStorage, loadProjectFromStorage, PROJECT_SAVE_DEBOUNCE_MS } from "./layout/editor-storage";
import { FullscreenProvider, usePanelSelection } from "./layout/editor-context";
import { GENIE_STYLE, useMinSizePx } from "./layout/genie-panel";
import { ResizablePanelWrapper } from "./layout/resizable-panel-wrapper";
import { LeftSidebar, RightSidebar, VideoScopesPanelWrapper, RotoscopePanelWrapper } from "./layout/sidebar-panels";
import { CenterArea, SceneContainer } from "./layout/editor-areas";
import type { SceneRef } from "./scene/scene.types";

import Navbar from "./navbar";
import FloatingControl from "./control-item/floating-controls/floating-control";
import CropModal from "./crop-modal/crop-modal";
import RecoveryDialog from "./history/recovery-dialog";
import HistoricalPreviewBanner from "./history/historical-preview-banner";
import ControlItemHorizontal from "./control-item-horizontal";
import DragOverlay from "./drag-overlay";
import ColorWorkspace from "./panels/color-workspace";
import AudioWorkspace from "./panels/audio-workspace";
import AgentingWorkspace from "./panels/agenting-workspace";
import { AIPanel } from "./ai/ui/ai-panel";
import PointerMediaDragLayer from "./drag/pointer-media-drag-layer";

export { usePanelSelection };

function EditorShell() {
	const dispatch = useEngineDispatch();
	const { setFonts } = useDataState();
	const sceneRef = useRef<SceneRef>(null);
	const isLargeScreen = useIsLargeScreen();
	const { panelVisibility } = usePanelVisibility();
	const bootstrapped = useRef(false);

	useTimelineEvents();
	useMarkerShortcuts();

	useEffect(() => {
		if (bootstrapped.current) return;
		bootstrapped.current = true;

		const stored = loadProjectFromStorage();
		let project = stored ?? createEmptyProject();
		project = validateProjectLumetri(project);

		engineStore.dispatch({ type: "LOAD_PROJECT", payload: { project } });

		if (isNativeShell()) {
			reportBootReady();
			void (async () => {
				try {
					const { useAIStore } = await import("./ai/store/ai-store");
					await useAIStore.getState().restorePersisted();
				} catch (error) {
					console.error("[editor] AI vault restore failed", error);
				}
			})();
			void (async () => {
				// Order is load-bearing: the native store seeds with a placeholder
				// before hydration. If assets are resolved against the seed before
				// the real project lands, they are stored under the placeholder
				// identity and every later consumer (preview, waveform, export)
				// sees a mismatch it cannot reconcile. Hydrate FIRST, then init
				// storage, then migrate — never the reverse.
				try {
					const p = project as unknown as Record<string, unknown>;
					const clips = (p?.clips ?? {}) as Record<string, { details?: { masks?: { masks?: Array<Record<string, unknown>> } } }>;
					for (const clip of Object.values(clips)) {
						clip?.details?.masks?.masks?.forEach((m) => {
							if (m.matteSetId && typeof m.matteVersion !== "number") delete m.matteSetId;
						});
					}
					await nativePersistenceClient.hydrateProject(p);
				} catch (error: unknown) {
					console.error("[editor] native boot hydrate failed", error);
				}
				try {
					const { nativeMediaClient } = await import("./bridge/native-media-client");
					await nativeMediaClient.assetsInit();
				} catch (error) {
					console.error("[editor] native asset storage init failed", error);
				}
				try {
					const { migrateLegacyMediaToNativeStorage } = await import("./bridge/native-migration");
					await migrateLegacyMediaToNativeStorage();
				} catch (error) {
					console.error("[editor] native media migration failed", error);
				}
				try {
					const { nativeMediaClient } = await import("./bridge/native-media-client");
					const assetsDir = await nativeMediaClient.assetsInit();
					if (assetsDir) {
						const { reconcileProjectMedia } = await import("./bridge/media-reconciliation");
						await reconcileProjectMedia(assetsDir);
					}
				} catch (error) {
					console.error("[editor] media reconciliation failed", error);
				}
			})();
		}
	}, []);

	useEffect(() => {
		installNativeTransport();
		installNativeTransportDriver();
		const unmirror = installNativeRevisionMirror();
		const unRevision = subscribeNativeProjectChanged((payload) => {
			noteNativeProjectRevision(payload.changed);
			// Which matte frames the renderer must hold follows the clips: a
			// move, a trim or a speed change asks for different source
			// timestamps. Re-plan the preview staging for exactly those slices
			// (transport-only changes never publish, and a scrub must not cost
			// a pass).
			if (
				payload.changed.includes(WHOLE_PROJECT_SLICE) ||
				payload.changed.includes("clips") ||
				payload.changed.includes("keyframesByClip")
			) {
				scheduleMattePreviewStage("revision");
			}
		});
		void refreshNativeHistoryState().catch((error: unknown) => {
			console.error("[editor] native history seed refresh failed", error);
		});
		installNativeAudioDriver();
		return () => {
			uninstallNativeAudioDriver();
			unRevision();
			unmirror?.();
			uninstallNativeTransportDriver();
			uninstallNativeTransport();
		};
	}, []);

	useEffect(() => {
		installNativePreview();
		const stopAlwaysOn = startNativePreviewAlwaysOn();
		return () => {
			stopAlwaysOn();
			uninstallNativePreview();
		};
	}, []);

	useEffect(() => {
		let timer: ReturnType<typeof setTimeout> | null = null;
		let pendingState: any = null;
		let firstPendingTime = 0;
		const MAX_SAVE_WAIT_MS = 5000;

		const flush = () => {
			if (timer !== null) {
				clearTimeout(timer);
				timer = null;
			}
			firstPendingTime = 0;
			if (pendingState) {
				saveProjectToStorage(pendingState);
				pendingState = null;
			}
		};

		const unsub = engineStore.subscribe((state, command) => {
			if (command?.type === "SET_PLAYHEAD") return;
			pendingState = state;
			const now = Date.now();
			if (firstPendingTime === 0) firstPendingTime = now;
			if (timer !== null) clearTimeout(timer);
			const delay = Math.min(
				PROJECT_SAVE_DEBOUNCE_MS,
				Math.max(0, MAX_SAVE_WAIT_MS - (now - firstPendingTime))
			);
			timer = setTimeout(flush, delay);
		});

		const onFlushEvent = () => {
			if (timer !== null) {
				clearTimeout(timer);
				flush();
			}
		};
		document.addEventListener("visibilitychange", onFlushEvent);
		window.addEventListener("pagehide", onFlushEvent);

		return () => {
			unsub();
			if (timer !== null) clearTimeout(timer);
			document.removeEventListener("visibilitychange", onFlushEvent);
			window.removeEventListener("pagehide", onFlushEvent);
			if (pendingState) saveProjectToStorage(pendingState);
		};
	}, []);

	useShortcut("mod+z", () => void performUndo(), { description: "Undo" });
	useShortcut("mod+shift+z", () => void performRedo(), { description: "Redo" });
	useShortcut("mod+y", () => void performRedo(), { description: "Redo (Ctrl+Y)" });

	const fontsLoadedRef = useRef(false);
	useEffect(() => {
		if (fontsLoadedRef.current) return;
		fontsLoadedRef.current = true;
		(async () => {
			const primary = FONTS.find((f) => f.postScriptName === SECONDARY_FONT);
			if (primary) await loadFonts([{ family: SECONDARY_FONT, url: SECONDARY_FONT_URL }]);
			// Bundled families ship with the app: register their base faces at
			// boot so text using them renders after a project reload, not only
			// in the session where the family was picked.
			await loadFonts(
				BUNDLED_FONTS.filter((f) => /regular/i.test(f.postScriptName)).map((f) => ({
					family: f.family,
					url: f.url,
				})),
			);
			setFonts(toFontData(FONTS));
		})();
	}, [setFonts]);

	const workspace = useEngineSelector((s) => s.ui?.workspace ?? "edit");
	const globalGradingEnabled = useEngineSelector((s) => Boolean(s.globalGrading?.enabled));
	const hasGradingParams = useEngineSelector(
		(s) => Boolean(s.globalGrading?.params && Object.keys(s.globalGrading.params).length > 0)
	);

	useEffect(() => {
		if (workspace === "edit" && globalGradingEnabled) {
			dispatch(setGlobalGrading({ enabled: false }));
		} else if (workspace === "color" && !globalGradingEnabled && hasGradingParams) {
			dispatch(setGlobalGrading({ enabled: true }));
		}
	}, [workspace, globalGradingEnabled, hasGradingParams, dispatch]);

	const navbarProps = { projectName: "Untitled video", user: null, setProjectName: () => {} };
	const leftMinSize = useMinSizePx(300);

	if (workspace === "color" && isLargeScreen) {
		return (
			<FullscreenProvider>
				<div className="studio-shell pc-app-bg flex h-screen flex-col overflow-hidden bg-background">
					<Navbar {...navbarProps} />
					<div className="z-[1] flex-1">
						<ColorWorkspace sceneRef={sceneRef} />
					</div>
					<FloatingControl />
					<CropModal />
					<RecoveryDialog />
				</div>
			</FullscreenProvider>
		);
	}

	if (workspace === "audio" && isLargeScreen) {
		return (
			<FullscreenProvider>
				<div className="studio-shell pc-app-bg flex h-screen flex-col overflow-hidden bg-background">
					<Navbar {...navbarProps} />
					<div className="z-[1] flex-1 min-h-0 flex flex-col">
						<AudioWorkspace sceneRef={sceneRef} />
					</div>
					<FloatingControl />
					<CropModal />
					<RecoveryDialog />
				</div>
			</FullscreenProvider>
		);
	}

	if (workspace === "agenting" && isLargeScreen) {
		return (
			<FullscreenProvider>
				<style dangerouslySetInnerHTML={{ __html: GENIE_STYLE }} />
				<PanelAnimationLayer />
				<div className="studio-shell pc-app-bg flex h-screen flex-col overflow-hidden bg-background">
					<Navbar {...navbarProps} />
					<div className="z-0 flex-1 min-h-0 flex flex-col overflow-hidden pt-2 bg-background">
						<AgentingWorkspace sceneRef={sceneRef} />
					</div>
					<FloatingControl />
					<CropModal />
					<RecoveryDialog />
					<VideoScopesPanelWrapper />
					<RotoscopePanelWrapper />
					<DragOverlay />
					<PointerMediaDragLayer />
				</div>
			</FullscreenProvider>
		);
	}

	if (isLargeScreen) {
		return (
			<FullscreenProvider>
				<style dangerouslySetInnerHTML={{ __html: GENIE_STYLE }} />
				<PanelAnimationLayer />
				<div className="studio-shell pc-app-bg flex h-screen flex-col overflow-hidden bg-background">
					<Navbar {...navbarProps} />
					<div data-genie-layout-root className="flex flex-1 min-h-0 overflow-hidden z-0 pt-2 bg-background">
						<ResizablePanelGroup direction="horizontal" className="flex-1" onLayout={() => window.dispatchEvent(new Event("editor-panel-layout"))}>
							{(panelVisibility.sourceMonitor || panelVisibility.projectPanel) && (
								<>
									<ResizablePanel id="left-sidebar" order={1} defaultSize={25} minSize={leftMinSize}>
										<LeftSidebar />
									</ResizablePanel>
									<ResizableHandle className="w-2" />
								</>
							)}
							<ResizablePanel id="center-area" order={2} defaultSize={55} minSize={20}>
								<CenterArea sceneRef={sceneRef} />
							</ResizablePanel>
							{panelVisibility.effectControls && (
								<>
									<ResizableHandle className="w-2" />
									<ResizablePanel id="effect-controls" order={3} defaultSize={20} minSize={10}>
										<RightSidebar />
									</ResizablePanel>
								</>
							)}
							{panelVisibility.aiChat && (
								<>
									<ResizableHandle className="w-2" />
									<ResizablePanel id="ai-chat" order={4} defaultSize={24} minSize={15}>
										<ResizablePanelWrapper id="aiChat" rounded>
											<AIPanel />
										</ResizablePanelWrapper>
									</ResizablePanel>
								</>
							)}
						</ResizablePanelGroup>
					</div>
					<FloatingControl />
					<CropModal />
					<RecoveryDialog />
					<VideoScopesPanelWrapper />
					<RotoscopePanelWrapper />
					<DragOverlay />
					<PointerMediaDragLayer />
				</div>
			</FullscreenProvider>
		);
	}

	return (
		<FullscreenProvider>
			<style dangerouslySetInnerHTML={{ __html: GENIE_STYLE }} />
			<PanelAnimationLayer />
			<div className="studio-shell pc-app-bg flex h-screen flex-col overflow-hidden bg-background">
				<Navbar {...navbarProps} />
				<div data-genie-layout-root className="flex flex-1 min-h-0 flex-col overflow-hidden z-[1] pt-2 bg-background">
					<SceneContainer sceneRef={sceneRef} />
				</div>
				<div className="border-t border-border/60 overflow-y-auto max-h-64 bg-card z-[1]">
					<ControlItemHorizontal />
				</div>
				<FloatingControl />
				<CropModal />
				<RecoveryDialog />
				<HistoricalPreviewBanner />
				<VideoScopesPanelWrapper />
				<RotoscopePanelWrapper />
				<DragOverlay />
			</div>
		</FullscreenProvider>
	);
}

export default function Editor() {
	return (
		<EngineProvider>
			<PanelVisibilityProvider>
				<MaskDrawingProvider>
					<HSLEyedropperProvider>
						<AudioGraphMount />
						<EditorShell />
						<BrowserAgentWindow />
					</HSLEyedropperProvider>
				</MaskDrawingProvider>
			</PanelVisibilityProvider>
		</EngineProvider>
	);
}
