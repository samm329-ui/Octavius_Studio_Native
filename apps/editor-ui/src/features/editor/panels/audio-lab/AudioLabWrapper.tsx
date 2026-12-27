"use client";

import { AudioWaveform, X } from "lucide-react";
/**
 * AudioLabWrapper — floating panel host for the Audio Lab. Deliberately
 * portal + fixed-positioned (no GeniePanel): dock-flight opacity flags and
 * ancestor stacking must never be able to hide this panel.
 *
 * Visibility lives in PanelVisibility (`audioLab`); entry points are the
 * clip context menu ("Clean Audio in Audio Lab…") and the Audio Meters
 * panel. The wrapper resolves the single selected audio clip to its
 * native-stored source + trim range and hands it to AudioLabPanel — no
 * file picking anywhere in the embedded flow.
 */
import {
	Component,
	type ReactNode,
	useCallback,
	useEffect,
	useMemo,
} from "react";
import { createPortal } from "react-dom";
import { nativeFileUrl } from "../../bridge/native-asset-url";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectActiveClip, selectSelection } from "../../engine/selectors";
import { resolveClipNativePath } from "../../engine/silence-native";
import { usePanelVisibility } from "../../panel-visibility-context";
import AudioLabPanel, { type AudioLabSource } from "./AudioLabPanel";
import type { FxState } from "./types";
import "./styles.css";

/** Last-resort guard: a panel that crashes on mount must say so in place,
 *  never disappear silently. */
class AudioLabErrorBoundary extends Component<
	{ children: ReactNode },
	{ error: string | null }
> {
	override state: { error: string | null } = { error: null };

	static getDerivedStateFromError(error: unknown): { error: string } {
		return { error: error instanceof Error ? error.message : String(error) };
	}

	override componentDidCatch(error: unknown): void {
		console.error("[AudioLab] panel crashed on mount", error);
	}

	override render(): ReactNode {
		if (this.state.error) {
			return (
				<div className="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
					<p className="text-[13px] font-medium text-destructive">
						Audio Lab failed to load
					</p>
					<p className="max-w-md text-[12px] break-words text-muted-foreground">
						{this.state.error}
					</p>
					<p className="max-w-sm text-[11px] text-muted-foreground">
						Please report this message (with the console output) so it can be
						fixed.
					</p>
				</div>
			);
		}
		return this.props.children;
	}
}

interface SavedAudioLab {
	state?: Partial<FxState>;
	sourceAssetId?: string | null;
	sourceInMs?: number | null;
	bakedAssetId?: string | null;
}

export function AudioLabPanelWrapper() {
	const { panelVisibility, setPanelVisible } = usePanelVisibility();
	useEffect(() => {
		const open = () => setPanelVisible("audioLab", true);
		window.addEventListener("octavius:open-audio-lab", open);
		return () => window.removeEventListener("octavius:open-audio-lab", open);
	}, [setPanelVisible]);
	return panelVisibility.audioLab ? <VisibleAudioLabPanel /> : null;
}

// The hidden host has no project-store subscriptions or panel work.
function VisibleAudioLabPanel() {
	const { panelVisibility, setPanelVisible } = usePanelVisibility();
	const clip = useEngineSelector(selectActiveClip);
	const selection = useEngineSelector(selectSelection);
	const uploads = useEngineSelector((s) => s.uploads);
	const mediaAssets = useEngineSelector((s) => s.mediaAssets);
	const close = useCallback(
		() => setPanelVisible("audioLab", false),
		[setPanelVisible],
	);
	const hostDark = useMemo(
		() =>
			typeof document !== "undefined" &&
			(document.documentElement.classList.contains("dark") ||
				document.documentElement.dataset.theme === "dark"),
		[],
	);

	const visible = panelVisibility.audioLab;
	useEffect(() => {
		if (visible) {
			// Diagnostic trace (remove after the panel-appearance issue is closed).
			console.info("[AudioLab] panel opened", {
				clipId: clip?.id ?? null,
				clipType: clip?.type ?? null,
				selection: selection.length,
			});
		}
	}, [visible, clip?.id, clip?.type, selection.length]);

	if (!visible) return null;

	let source: AudioLabSource | null = null;
	let emptyReason: string | null = null;
	try {
		if (selection.length > 1) {
			emptyReason =
				"Audio Lab cleans one clip at a time — select a single audio clip in the timeline.";
		} else if (!clip) {
			emptyReason =
				"Select an audio clip in the timeline, then open Audio Lab from its right-click menu or the Audio Meters panel.";
		} else if (clip.type !== "audio") {
			emptyReason =
				clip.type === "video"
					? "This is a video clip. Select its linked audio clip to clean the sound."
					: "Audio Lab cleans audio clips — select an audio clip.";
		} else {
			const nativePath = resolveClipNativePath(clip);
			if (!nativePath) {
				emptyReason =
					"This clip's audio isn't stored in the project yet, so it can't be cleaned here.";
			} else {
				const details = clip.details ?? {};
				const lab = (details.audioLab ?? null) as SavedAudioLab | null;
				const alreadyCleaned = !!(
					lab?.bakedAssetId &&
					clip.assetId &&
					lab.bakedAssetId === clip.assetId
				);
				const originalAssetId = alreadyCleaned
					? (lab?.sourceAssetId ?? null)
					: null;
				const originalUpload = originalAssetId
					? (uploads ?? []).find((u) => u.id === originalAssetId)
					: undefined;
				const originalAsset = originalAssetId
					? (mediaAssets ?? []).find((a) => a.id === originalAssetId)
					: undefined;
				const originalPath =
					originalUpload?.nativePath ?? originalAsset?.nativePath ?? null;
				const origUrl =
					typeof details.src === "string" && details.src
						? details.src
						: nativeFileUrl(nativePath);
				source = {
					clipId: clip.id,
					clipAssetId: clip.assetId ?? null,
					clipName: clip.name ?? "Audio clip",
					nativePath,
					inMs: clip.trim?.from ?? 0,
					outMs: clip.trim?.to ?? 0,
					origUrl,
					savedState: lab?.state ?? null,
					alreadyCleaned,
					originalAssetId,
					originalSourceInMs: typeof lab?.sourceInMs === "number" && Number.isFinite(lab.sourceInMs)
						? lab.sourceInMs : null,
					originalPath,
					originalUrl:
						originalUpload?.objectUrl ??
						(originalPath ? nativeFileUrl(originalPath) : null),
				};
			}
		}
	} catch (error) {
		// Never let source resolution take the panel down with it.
		console.error("[AudioLab] source resolution failed", error);
		source = null;
		emptyReason =
			"Audio Lab couldn't resolve this clip's audio. See the console for details.";
	}

	// No GeniePanel: a floating panel must not participate in dock FLIP
	// flights or the `revealing` opacity flag — nothing may hide it.
	const panel = (
		<div
			data-audiolab-panel
			className="fixed top-6 right-6 z-[300] flex h-[calc(100vh-48px)] max-h-[94vh] w-[min(1180px,96vw)] flex-col overflow-hidden rounded-[7px] border border-border bg-card text-card-foreground shadow-2xl backdrop-blur"
		>
			<div className="flex flex-none items-center justify-between border-b border-border px-4 py-2">
				<span className="truncate text-[12px] font-medium">
					Audio Lab{source ? ` — ${source.clipName}` : ""}
				</span>
				<button
					type="button"
					aria-label="Close Audio Lab"
					title="Close Audio Lab"
					onClick={close}
					className="rounded-md p-1 hover:bg-white/10"
				>
					<X className="h-4 w-4" />
				</button>
			</div>
			<div className="min-h-0 flex-1 overflow-y-auto">
				{source ? (
					<AudioLabErrorBoundary key={source.clipId}>
						<AudioLabPanel
							key={source.clipId}
							source={source}
							hostDark={hostDark}
							onClose={close}
						/>
					</AudioLabErrorBoundary>
				) : (
					<div className="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
						<AudioWaveform className="h-8 w-8 text-muted-foreground" />
						<p className="max-w-sm text-[13px] text-muted-foreground">
							{emptyReason}
						</p>
					</div>
				)}
			</div>
		</div>
	);
	// Portal + fixed: the panel must never depend on ancestor stacking,
	// overflow clipping, or flex layout of the editor shell.
	return createPortal(panel, document.body);
}
