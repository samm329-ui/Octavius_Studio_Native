"use client";

/**
 * panels/session-health-notice.tsx
 * ─────────────────────────────────────────────────────────────────────────────
 * Audible-state health HUD for the native audio session.
 *
 * The native mixer auto-pauses when the worker can't keep real time — 3
 * underruns in a 1-second window (e.g. heavy effects re-rendering big clips).
 * The session reports it through `octavius_audio_session_stats` — and every
 * previous version of the editor never read that flag, so the user's only
 * symptom of an overloaded engine was permanent silence with zero feedback.
 *
 * This notice surfaces the three states that matter:
 *   - device    - the output device could not be opened, or cpal reported a
 *                 stream error (disconnected or unplugged); audio is silent
 *                 and the session cannot fix that on its own.
 *   - starved   - the transport auto-paused after an underrun burst; offers
 *                 a one-click resume through the same play intent the
 *                 transport bar uses.
 *   • rerender  — Lane B is re-rendering a clip's rack right now; audio
 *                 resumes automatically when the render lands.
 *
 * Read-only polling (750 ms) + one resume action. Never blocks, never fakes.
 */

import React from "react";
import { isMdsActive, mdsRecordPoint } from "../bridge/mds-client";
import {
	nativeAudioTransport,
	type NativeSessionStats,
} from "../bridge/native-audio-transport";
import { driveNativeAudio } from "../player/native-audio-driver";
import { driveNativeTransport } from "../player/native-transport-driver";

const POLL_MS = 750;
const TRANSIENT_DWELL_MS = 600;

export const SessionHealthNotice: React.FC = () => {
	const [reason, setReason] = React.useState<
		"starved" | "rerender" | "device" | "buffering" | null
	>(null);
	const [deviceMessage, setDeviceMessage] = React.useState<string | null>(null);
	const [underruns, setUnderruns] = React.useState(0);
	const [resuming, setResuming] = React.useState(false);
	const transientSinceRef = React.useRef<{ kind: "rerender" | "buffering"; at: number } | null>(null);
	// Stage 0: this poll already exists for the health HUD. Reuse it to
	// record preparation/readiness transitions in MDS instead of adding a
	// second audio polling loop. Only changed snapshots become events.
	const lastStats = React.useRef<NativeSessionStats | null>(null);
	const lastStatsKey = React.useRef("");

	React.useEffect(() => {
		let cancelled = false;
		let inFlight = false;
		const poll = async () => {
			if (cancelled || inFlight) return;
			inFlight = true;
			try {
				const stats = await nativeAudioTransport.sessionStats();
				if (cancelled) return;
				if (!stats) {
					lastStats.current = null;
					lastStatsKey.current = "";
					return;
				}
				if (isMdsActive()) {
					const num = (value: number | undefined) => value ?? -1;
					const monitorKey = [
						num(stats.deviceStatus),
						num(stats.underruns),
						stats.underrunAutopaused ? 1 : 0,
						num(stats.rerendersInFlight),
						num(stats.planGeneration),
						num(stats.playheadAudioFrame),
						num(stats.playheadAudioTargets),
						stats.playheadAudioReady === undefined ? -1 : Number(stats.playheadAudioReady),
						stats.buffering ? 1 : 0,
						num(stats.prepReadyClips),
						num(stats.prepPendingClips),
						num(stats.prepFailedClips),
						num(stats.windowReady),
						num(stats.windowPending),
						num(stats.windowEvicted),
						num(stats.windowFailed),
						num(stats.windowTotal),
						num(stats.windowEvictions),
						num(stats.retainedWindowBytes),
						num(stats.wholeClipTotal),
						num(stats.wholeClipEstimatedBytes),
						num(stats.prepCancellations),
						num(stats.activeEffects),
					].join("|");
					if (monitorKey !== lastStatsKey.current) {
						const previous = lastStats.current;
						const underrunDelta =
							previous && stats.underruns !== undefined
								? Math.max(0, stats.underruns - (previous.underruns ?? 0))
								: 0;
						const deviceChanged =
							previous !== null && previous.deviceStatus !== stats.deviceStatus;
						const op =
							underrunDelta > 0
								? "audio.underrun"
								: deviceChanged
									? "audio.device"
									: "audio.readiness";
						mdsRecordPoint("pb-audio", op, {
							detail: [
								"source=session_poll",
								`poll_ms=${POLL_MS}`,
								`first=${previous === null ? 1 : 0}`,
								`device_status=${num(stats.deviceStatus)}`,
								`underruns=${num(stats.underruns)}`,
								`underrun_delta=${underrunDelta}`,
								`underrun_autopaused=${stats.underrunAutopaused ? 1 : 0}`,
								`device_changed=${deviceChanged ? 1 : 0}`,
								`plan_generation=${num(stats.planGeneration)}`,
								`playhead_audio_frame=${num(stats.playheadAudioFrame)}`,
								`playhead_audio_targets=${num(stats.playheadAudioTargets)}`,
								`playhead_audio_ready=${
									stats.playheadAudioReady === undefined
										? "unknown"
										: Number(stats.playheadAudioReady)
								}`,
								`buffering=${stats.buffering ? 1 : 0}`,
								`prep_ready_clips=${num(stats.prepReadyClips)}`,
								`prep_pending_clips=${num(stats.prepPendingClips)}`,
								`prep_failed_clips=${num(stats.prepFailedClips)}`,
								`window_ready=${num(stats.windowReady)}`,
								`window_pending=${num(stats.windowPending)}`,
								`window_evicted=${num(stats.windowEvicted)}`,
								`window_failed=${num(stats.windowFailed)}`,
								`window_total=${num(stats.windowTotal)}`,
								`window_evictions=${num(stats.windowEvictions)}`,
								`retained_window_bytes=${num(stats.retainedWindowBytes)}`,
								`whole_clip_total=${num(stats.wholeClipTotal)}`,
								`whole_clip_short=${num(stats.wholeClipShort)}`,
								`whole_clip_playback_rate=${num(stats.wholeClipPlaybackRate)}`,
								`whole_clip_keyframe_automation=${num(
									stats.wholeClipKeyframeAutomation,
								)}`,
								`whole_clip_range_effects=${num(stats.wholeClipRangeEffects)}`,
								`whole_clip_estimated_bytes=${num(stats.wholeClipEstimatedBytes)}`,
								`prep_cancellations=${num(stats.prepCancellations)}`,
								`last_window_prep_ms=${stats.lastWindowPrepMs ?? -1}`,
								`rerenders_in_flight=${num(stats.rerendersInFlight)}`,
								`active_effects=${num(stats.activeEffects)}`,
							].join(" "),
						});
						lastStatsKey.current = monitorKey;
						lastStats.current = stats;
					}
				} else {
					lastStats.current = null;
					lastStatsKey.current = "";
				}
				if (stats.deviceStatus === 2 || stats.deviceStatus === 3) {
					transientSinceRef.current = null;
					// A dead device makes silence indistinguishable from a quiet
					// mix — surface it, never render it as healthy.
					setReason("device");
					setDeviceMessage(
						stats.deviceStatus === 2
							? "No audio output device is available. Audio is silent until a device appears and the session is restarted."
							: "The audio output device reported a stream error (disconnected or unplugged). Restart the session after reconnecting.",
					);
				} else if (stats.underrunAutopaused) {
					transientSinceRef.current = null;
					setReason("starved");
					setUnderruns(stats.underruns ?? 0);
				} else if ((stats.rerendersInFlight ?? 0) > 0 || stats.buffering) {
					const kind: "rerender" | "buffering" =
						(stats.rerendersInFlight ?? 0) > 0 ? "rerender" : "buffering";
					const now = Date.now();
					if (!transientSinceRef.current || transientSinceRef.current.kind !== kind) {
						transientSinceRef.current = { kind, at: now };
					}
					if (now - transientSinceRef.current.at >= TRANSIENT_DWELL_MS) {
						setReason(kind);
					}
				} else {
					transientSinceRef.current = null;
					setReason(null);
					setDeviceMessage(null);
				}
			} catch {
				/* off-shell / transient IPC failure: hold last known state */
			} finally {
				inFlight = false;
			}
		};
		void poll();
		const id = window.setInterval(poll, POLL_MS);
		return () => {
			cancelled = true;
			window.clearInterval(id);
		};
	}, []);

	if (!reason) return null;

	return (
		<div
			role="status"
			aria-live="polite"
			className="fixed bottom-3 right-3 z-[70] flex max-w-xs items-center gap-2 rounded-lg border border-amber-400/40 bg-amber-500/15 px-2.5 py-1.5 text-[10px] leading-snug text-amber-100 shadow-lg backdrop-blur"
		>
			<span
				aria-hidden
				className="inline-block h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-amber-400"
			/>
			{reason === "device" ? (
				<span>
					<b className="font-semibold">Audio device problem.</b> {deviceMessage}
				</span>
			) : reason === "starved" ? (
				<span>
					<b className="font-semibold">Audio stopped.</b> The audio buffer ran out ({underruns}{" "}
					missing audio frame{underruns === 1 ? "" : "s"}).
					<button
						type="button"
						disabled={resuming}
						onClick={async () => {
							setResuming(true);
							try {
								// Resume both legs — playback means video + audio, like the
								// transport bar and every other entry path.
								void driveNativeTransport({ type: "play" });
								await driveNativeAudio({ type: "play", recover: true });
							} finally {
								setResuming(false);
							}
						}}
						className="ml-1.5 rounded border border-amber-400/40 bg-amber-400/15 px-1.5 py-0.5 font-semibold text-amber-100 transition-colors hover:bg-amber-400/25 disabled:opacity-50"
					>
						{resuming ? "Resuming…" : "Resume"}
					</button>
				</span>
			) : reason === "buffering" ? (
				<span>
					<b className="font-semibold">Buffering audio…</b> The transport is playing; audio resumes
					at the current position once the destination is prepared.
				</span>
			) : (
				<span>
					<b className="font-semibold">Re-rendering effects…</b> Audio resumes automatically when the
					render lands.
				</span>
			)}
		</div>
	);
};

export default SessionHealthNotice;
