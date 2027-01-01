"use client";

import("./data/font-imports");

import React, { useState, useEffect, useRef, useSyncExternalStore } from "react";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { useShortcut } from "./hooks/use-shortcuts";
import { useMarkerShortcuts } from "./panels/timeline-markers";
import useTimelineEvents from "./hooks/use-timeline-events";
import useDataState from "./store/use-data-state";
import { usePanelVisibility, PanelVisibilityProvider } from "./panel-visibility-context";
import { useIsLargeScreen } from "@/hooks/use-media-query";
import { useEngineDispatch, useEngineSelector, EngineProvider } from "./engine/engine-provider";
import { engineStore, createEmptyProject } from "./engine/engine-core";
import { setGlobalGrading, setWorkspace } from "./engine/commands";
import { acceptProjectName } from "./project-name-action";
import { isNativeShell, reportBootReady } from "./bridge/native-event-bridge";

import { stage5Telemetry } from "./bridge/stage5-telemetry";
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
import {
	installNativeAudioDriver,
	notifyNativeAudioStructure,
	uninstallNativeAudioDriver,
} from "./player/native-audio-driver";
import { FONTS, BUNDLED_FONTS } from "./data/fonts";
import { SECONDARY_FONT, SECONDARY_FONT_URL } from "./constants/constants";
import { ensureCatalogFace, ensureTextFaces, loadFonts, toFontData } from "./utils/fonts";
import { faceSpecFromPostScriptName } from "./utils/font-faces";
import { MaskDrawingProvider } from "./panels/mask-drawing-context";
import { HSLEyedropperProvider } from "./panels/hsl-eyedropper-context";
import { AudioGraphMount } from "./panels/audio-graph-mount";
import PanelAnimationLayer from "./panels/panel-animation-layer";
import { BrowserAgentWindow } from "@/features/browser-agent";

import { validateProjectLumetri, saveProjectToStorage, loadProjectFromStorage, getLastProjectLoadError, commitPendingSave, subscribeProjectSaveResult, autosaveNoticeFor, stateToFlushOnUnload, PROJECT_SAVE_DEBOUNCE_MS } from "./layout/editor-storage";
import { getProjectSessionState, subscribeProjectSession, setProjectSessionState, isProjectSessionReady } from "./bridge/project-session-safety";
import { ProjectStartupRecovery } from "./layout/project-startup-recovery";
import { nativeProjectionTransactions } from "./bridge/native-projection-transactions";
import { initializeProjectMedia } from "./bridge/initialize-project-media";
import { normalizeSequenceSettingsOnLoad, formatLoadRepairs } from "./settings/load-sequence-repair";
import { showEditorNotice } from "./editor-notice";
import { FullscreenProvider, usePanelSelection } from "./layout/editor-context";
import { GENIE_STYLE } from "./layout/genie-panel";
import { ResizablePanelWrapper } from "./layout/resizable-panel-wrapper";
import { RightSidebar, VideoScopesPanelWrapper, RotoscopePanelWrapper } from "./layout/sidebar-panels";
import { AudioLabPanelWrapper } from "./panels/audio-lab/AudioLabWrapper";
import { MainWorkspace, SceneContainer } from "./layout/editor-areas";
import type { SceneRef } from "./scene/scene.types";

import Navbar from "./navbar";
import FloatingControl from "./control-item/floating-controls/floating-control";
import CropModal from "./crop-modal/crop-modal";
import RecoveryDialog from "./history/recovery-dialog";
import HistoricalPreviewBanner from "./history/historical-preview-banner";
import DragOverlay from "./drag-overlay";
import { AIPanel } from "./ai/ui/ai-panel";
import PointerMediaDragLayer from "./drag/pointer-media-drag-layer";

export { usePanelSelection };

/**
 * Marker shortcuts must be installed INSIDE the panel-selection provider.
 * Installing them in EditorShell (which renders the provider) left them with
 * the default context and let `M` add a sequence marker even while the Source
 * Monitor owned the keyboard.
 */
function MarkerShortcutsInstaller() {
	useMarkerShortcuts();
	return null;
}

function WorkspaceProvider({ children }: { children: React.ReactNode }) {
	return (
		<FullscreenProvider>
			<MarkerShortcutsInstaller />
			{children}
		</FullscreenProvider>
	);
}

function EditorShell() {
	const dispatch = useEngineDispatch();
	const projectName = useEngineSelector((state) => state.name);
	const { setFonts } = useDataState();
	const sceneRef = useRef<SceneRef>(null);
	const isLargeScreen = useIsLargeScreen();
	const { panelVisibility } = usePanelVisibility();
	const bootstrapped = useRef(false);
	const [bootStarted, setBootStarted] = useState(false);
	const session = useSyncExternalStore(subscribeProjectSession, getProjectSessionState, getProjectSessionState);
	const projection = useSyncExternalStore(nativeProjectionTransactions.subscribe,
		nativeProjectionTransactions.getStatus, nativeProjectionTransactions.getStatus);

	useTimelineEvents();

	useEffect(() => {
		if (bootstrapped.current) return;
		bootstrapped.current = true;
		setProjectSessionState({ status: "booting" });
		setBootStarted(true);
		if (isNativeShell()) reportBootReady(); // IPC readiness, including the recovery screen

		const stored = loadProjectFromStorage();
		const loadError = getLastProjectLoadError();
		if (loadError) {
			setProjectSessionState({ status: "blocked", reason: loadError });
			return;
		}
		let project = stored ?? createEmptyProject();
		project = validateProjectLumetri(project);

		// Batch 4 (D6+D10): the session restore is a load — run the same
		// sequence-settings policy the reducer applies, but HERE so repairs
		// reach the user as a notice (the pure reducer cannot toast) and an
		// unrepresentable saved project is refused by name instead of being
		// silently masked by selector fallbacks. A fresh empty project is
		// valid by construction and never triggers either branch.
		if (stored) {
			const restored = normalizeSequenceSettingsOnLoad(project);
			if ("error" in restored) {
				setProjectSessionState({ status: "blocked", reason: `Saved project could not be loaded: ${restored.error}` });
				return;
			} else {
				project = restored.project;
				if (restored.repairs.length > 0) {
					showEditorNotice(
						`Saved project repaired on load: ${formatLoadRepairs(restored.repairs)}`,
					);
				}
			}
		}

		// D6: in the desktop shell Rust owns undo/redo; the local stacks are a
		// preview mirror and must not grow (web and tests keep recording).


		// D22: booting is not an edit. Without skipHistory the restored project
		// is the first undo entry and Ctrl+Z walks back to an empty document.
		engineStore.replaceProjection(project);

		if (isNativeShell()) {
			void stage5Telemetry.captureClockAnchor();
			(window as unknown as { __stage5Telemetry?: typeof stage5Telemetry }).__stage5Telemetry =
				stage5Telemetry;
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
				//
				// AUTHORITY (B7.1, decided): localStorage is the boot/session
				// recovery authority; the native store is the in-process mutation
				// authority. At boot NO native project is open (the store is a
				// placeholder), so this hydrate SEEDS it from the session — it
				// does not overwrite native truth. Explicit Open replaces both.
				try {
					const p = project as unknown as Record<string, unknown>;
					const clips = (p?.clips ?? {}) as Record<string, { details?: { masks?: { masks?: Array<Record<string, unknown>> } } }>;
					for (const clip of Object.values(clips)) {
						clip?.details?.masks?.masks?.forEach((m) => {
							if (m.matteSetId && typeof m.matteVersion !== "number") delete m.matteSetId;
						});
					}
					const hydrated = await nativePersistenceClient.hydrateProject(p);
					if (!hydrated) throw new Error("Native project hydration was not available");
					setProjectSessionState({ status: "ready" });
				} catch (error: unknown) {
					console.error("[editor] native boot hydrate failed", error);
					setProjectSessionState({ status: "blocked", reason: "The native project could not be restored." });
					// Media migration and audio prewarming must never run against
					// the placeholder Store after a failed restore.
					return;
				}
				await initializeProjectMedia();
			})();
		} else setProjectSessionState({ status: "ready" });
	}, []);

	useEffect(() => {
		if (!isProjectSessionReady()) return;
		installNativeTransport();
		installNativeTransportDriver();
		const unmirror = installNativeRevisionMirror();
		const unRevision = subscribeNativeProjectChanged((payload) => {
			noteNativeProjectRevision(payload.changed);
			// Structural audio changes pause the old mix immediately and
			// coalesce a replacement; continuous parameter revisions leave the
			// audio watermark untouched and never reach this path.
			if (typeof payload.audio_revision === "number") {
				notifyNativeAudioStructure(payload.audio_revision);
			}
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
		// Boot hydration triggers prewarmNativeAudioSession() once project media
		// reconciliation completes (avoiding a blind timer race on cold open).
		stage5Telemetry.startFrameCollector();
		return () => {
			stage5Telemetry.stopFrameCollector();
			uninstallNativeAudioDriver();
			unRevision();
			unmirror?.();
			uninstallNativeTransportDriver();
			uninstallNativeTransport();
		};
	}, [session.status]);

	useEffect(() => {
		if (!isProjectSessionReady()) return;
		installNativePreview();
		const stopAlwaysOn = startNativePreviewAlwaysOn();
		return () => {
			stopAlwaysOn();
			uninstallNativePreview();
		};
	}, [session.status]);

	useEffect(() => {
		let timer: ReturnType<typeof setTimeout> | null = null;
		let idleHandle: number | null = null;
		let pendingState: any = null;
		let firstPendingTime = 0;
		// B3: playhead of the last successful save, so the unload flush knows
		// whether the last visible playhead still needs persisting. The
		// restored project's playhead is by definition already saved.
		let lastSavedPlayhead: number | null = engineStore.getState().ui?.playheadTime ?? null;
		const MAX_SAVE_WAIT_MS = 5000;

		// B2: a failed autosave must be VISIBLE, not just logged. One notice
		// per failure streak and one on recovery - never one per retry.
		let autosaveHealthy = true;
		const unsubSaveResult = subscribeProjectSaveResult((result) => {
			const next = autosaveNoticeFor(autosaveHealthy, result);
			autosaveHealthy = next.healthy;
			if (next.notice === "failed") {
				showEditorNotice("Autosave failed - your latest edits are not saved yet. Retrying...");
			} else if (next.notice === "recovered") {
				showEditorNotice("Autosave recovered - your edits are being saved again.");
			}
		});

		const clearScheduled = () => {
			if (timer !== null) {
				clearTimeout(timer);
				timer = null;
			}
			if (idleHandle !== null && typeof cancelIdleCallback === "function") {
				cancelIdleCallback(idleHandle);
				idleHandle = null;
			}
		};

		const commitSave = () => {
			firstPendingTime = 0;
			if (!isProjectSessionReady()) return;
			// A failed save keeps the edit pending so the next change, idle
			// flush or pagehide retries it instead of silently losing it.
			const saving = pendingState;
			pendingState = commitPendingSave(pendingState, saveProjectToStorage);
			if (saving && !pendingState) {
				lastSavedPlayhead = saving.ui?.playheadTime ?? null;
			}
		};

		const flushDeferred = () => {
			clearScheduled();
			if (!pendingState) return;
			if (typeof requestIdleCallback === "function") {
				idleHandle = requestIdleCallback(() => {
					idleHandle = null;
					commitSave();
				}, { timeout: 2000 });
			} else {
				commitSave();
			}
		};

		const flushSync = () => {
			clearScheduled();
			commitSave();
		};

		const unsub = engineStore.subscribe((state, command) => {
			if (!isProjectSessionReady()) return;
			if (command?.type === "SET_PLAYHEAD") return;
			pendingState = state;
			const now = Date.now();
			if (firstPendingTime === 0) firstPendingTime = now;
			clearScheduled();
			const delay = Math.min(
				PROJECT_SAVE_DEBOUNCE_MS,
				Math.max(0, MAX_SAVE_WAIT_MS - (now - firstPendingTime))
			);
			timer = setTimeout(flushDeferred, delay);
		});

		const onFlushEvent = () => {
			// B3: fold the live playhead into the final flush (it is part of the
			// project JSON but excluded from autosave scheduling).
			pendingState = stateToFlushOnUnload(
				pendingState,
				engineStore.getState(),
				lastSavedPlayhead,
			);
			if (timer !== null || idleHandle !== null || pendingState) {
				flushSync();
			}
		};
		document.addEventListener("visibilitychange", onFlushEvent);
		window.addEventListener("pagehide", onFlushEvent);

		return () => {
			unsub();
			unsubSaveResult();
			clearScheduled();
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
			// Bundled families ship with the app. Register every bundled face
			// with its real descriptor: registering only the Regular files
			// makes CSS synthesize Medium/SemiBold/Bold/Italic and makes the
			// editor preview disagree with the native renderer, which loads
			// the exact face file.
			await Promise.all(
				BUNDLED_FONTS.map((f) => {
					const spec = faceSpecFromPostScriptName(f.postScriptName);
					return ensureCatalogFace(f.family, spec.weight, spec.italic ? "italic" : "normal");
				}),
			);
			setFonts(toFontData(FONTS));
			// A reopened project may use non-bundled faces. Load only the
			// faces its text clips actually reference so the browser preview
			// is not left with a base family file and a synthetic face.
			const textDetails = Object.values(engineStore.getState().clips)
				.filter((clip) => clip.type === "text" || clip.type === "caption")
				.map((clip) => clip.details as Record<string, any>);
			await Promise.all(textDetails.map((details) => ensureTextFaces(details)));
		})();
	}, [setFonts]);

	const storedWorkspace = useEngineSelector((s) => s.ui?.workspace ?? "edit");

	// Only the editing workspace is provided. A persisted or legacy
	// non-edit workspace value normalises back to edit; the other
	// workspace shells are not rendered.
	useEffect(() => {
		if (storedWorkspace !== "edit") dispatch(setWorkspace("edit"));
	}, [storedWorkspace, dispatch]);

	const globalGradingEnabled = useEngineSelector((s) => Boolean(s.globalGrading?.enabled));

	useEffect(() => {
		if (globalGradingEnabled) {
			dispatch(setGlobalGrading({ enabled: false }));
		}
	}, [globalGradingEnabled, dispatch]);

	const setProjectName = (name: string) => { acceptProjectName(name, dispatch); };
	const navbarProps = { projectName, user: null, setProjectName };

	if (!bootStarted || session.status === "booting") {
		return <main className="flex min-h-screen items-center justify-center">Restoring project…</main>;
	}
	if (session.status === "blocked") return <ProjectStartupRecovery reason={session.reason} />;

	const projectionNotice = projection.status === "failed" ? (
		<div role="alert" className="flex items-center gap-3 bg-amber-950 p-2 text-amber-100">
			<span>The project view could not refresh. Editing is paused. Your confirmed edits remain in the native project.</span>
			<button onClick={() => nativeProjectionTransactions.retry()}>Retry refresh</button>
		</div>
	) : projection.status === "pending" && (projection.committed || projection.recovering) ? (
		<div role="status" className="bg-muted px-3 py-1 text-sm">
			{projection.recovering ? "Recovering project view…" : "Edit committed. Updating project view…"}
		</div>
	) : null;

	if (isLargeScreen) {
		return (
			<WorkspaceProvider>
				<AudioGraphMount />
				<BrowserAgentWindow />
				<style dangerouslySetInnerHTML={{ __html: GENIE_STYLE }} />
				<PanelAnimationLayer />
				<div className="studio-shell pc-app-bg flex h-screen flex-col overflow-hidden bg-background">
					<Navbar {...navbarProps} />
					{projectionNotice}
					<div data-genie-layout-root className="flex flex-1 min-h-0 overflow-hidden z-0 pt-2 bg-background">
						<ResizablePanelGroup direction="horizontal" className="flex-1" onLayout={() => window.dispatchEvent(new Event("editor-panel-layout"))}>
							<ResizablePanel id="main-area" order={1} defaultSize={80} maxSize={100} minSize={40}>
								<MainWorkspace sceneRef={sceneRef} />
							</ResizablePanel>
							{panelVisibility.effectControls && (
								<>
									<ResizableHandle className="w-2" />
									<ResizablePanel id="effect-controls" order={2} defaultSize={20} maxSize={30} minSize={12}>
										<RightSidebar />
									</ResizablePanel>
								</>
							)}
							{panelVisibility.aiChat && (
								<>
									<ResizableHandle className="w-2" />
									<ResizablePanel id="ai-chat" order={3} defaultSize={24} minSize={15}>
										<ResizablePanelWrapper id="aiChat" rounded>
											<AIPanel />
										</ResizablePanelWrapper>
									</ResizablePanel>
								</>
							)}
						</ResizablePanelGroup>
					</div>
					{/* User-directed removal: bottom horizontal bar panel deleted
					    (redundant with right-side editors). Component files kept
					    under control-item-horizontal/ for now (unmounted). */}
					<FloatingControl />
					<CropModal />
					<RecoveryDialog />
					<VideoScopesPanelWrapper />
					<RotoscopePanelWrapper />
					<AudioLabPanelWrapper />
					<DragOverlay />
					<PointerMediaDragLayer />
				</div>
			</WorkspaceProvider>
		);
	}

	return (
		<WorkspaceProvider>
			<AudioGraphMount />
			<BrowserAgentWindow />
			<style dangerouslySetInnerHTML={{ __html: GENIE_STYLE }} />
			<PanelAnimationLayer />
			<div className="studio-shell pc-app-bg flex h-screen flex-col overflow-hidden bg-background">
				<Navbar {...navbarProps} />
				{projectionNotice}
				<div data-genie-layout-root className="flex flex-1 min-h-0 flex-col overflow-hidden z-[1] pt-2 bg-background">
					<SceneContainer sceneRef={sceneRef} />
				</div>
				<FloatingControl />
				<CropModal />
				<RecoveryDialog />
				<HistoricalPreviewBanner />
				<VideoScopesPanelWrapper />
				<RotoscopePanelWrapper />
					<AudioLabPanelWrapper />
				<DragOverlay />
			</div>
		</WorkspaceProvider>
	);
}

export default function Editor() {
	return (
		<EngineProvider>
			<PanelVisibilityProvider>
				<MaskDrawingProvider>
					<HSLEyedropperProvider>
						<EditorShell />
					</HSLEyedropperProvider>
				</MaskDrawingProvider>
			</PanelVisibilityProvider>
		</EngineProvider>
	);
}
