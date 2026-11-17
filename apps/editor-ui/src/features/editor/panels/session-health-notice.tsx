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
import { nativeAudioTransport } from "../bridge/native-audio-transport";
import { driveNativeAudio } from "../player/native-audio-driver";
import { driveNativeTransport } from "../player/native-transport-driver";

const POLL_MS = 750;

export const SessionHealthNotice: React.FC = () => {
	const [reason, setReason] = React.useState<"starved" | "rerender" | "device" | null>(null);
	const [deviceMessage, setDeviceMessage] = React.useState<string | null>(null);
	const [underruns, setUnderruns] = React.useState(0);
	const [resuming, setResuming] = React.useState(false);

	React.useEffect(() => {
		let cancelled = false;
		const poll = async () => {
			try {
				const stats = await nativeAudioTransport.sessionStats();
				if (cancelled || !stats) return;
				if (stats.deviceStatus === 2 || stats.deviceStatus === 3) {
					// A dead device makes silence indistinguishable from a quiet
					// mix — surface it, never render it as healthy.
					setReason("device");
					setDeviceMessage(
						stats.deviceStatus === 2
							? "No audio output device is available. Audio is silent until a device appears and the session is restarted."
							: "The audio output device reported a stream error (disconnected or unplugged). Restart the session after reconnecting.",
					);
				} else if (stats.underrunAutopaused) {
					setReason("starved");
					setUnderruns(stats.underruns ?? 0);
				} else if ((stats.rerendersInFlight ?? 0) > 0) {
					setReason("rerender");
				} else {
					setReason(null);
					setDeviceMessage(null);
				}
			} catch {
				/* off-shell / transient IPC failure: hold last known state */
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
					<b className="font-semibold">Audio stopped.</b> The mix couldn&rsquo;t keep up ({underruns}{" "}
					underrun{underruns === 1 ? "" : "s"} — effects too heavy to re-render).
					<button
						type="button"
						disabled={resuming}
						onClick={async () => {
							setResuming(true);
							try {
								// Resume both legs — playback means video + audio, like the
								// transport bar and every other entry path.
								void driveNativeTransport({ type: "play" });
								await driveNativeAudio({ type: "play" });
							} finally {
								setResuming(false);
							}
						}}
						className="ml-1.5 rounded border border-amber-400/40 bg-amber-400/15 px-1.5 py-0.5 font-semibold text-amber-100 transition-colors hover:bg-amber-400/25 disabled:opacity-50"
					>
						{resuming ? "Resuming…" : "Resume"}
					</button>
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
