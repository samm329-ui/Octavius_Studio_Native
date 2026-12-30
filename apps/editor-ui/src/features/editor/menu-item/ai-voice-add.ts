/**
 * AI Voice generation + timeline placement (U4). Previously the panel
 * toasted "Voice generated successfully!" and then discarded the audio
 * (`// TODO: Add the generated audio to the editor timeline`) — a false
 * success on the exact path users care about. This core reports success
 * only after the generated audio is confirmed placed on the timeline.
 *
 * Backend reality: there is NO `/api/generate-voice` route in this build
 * (and no native TTS command), so generation currently fails honestly
 * with the HTTP status instead of a misleading parse error. When/if a
 * generation backend lands, this same path completes end-to-end.
 */

export interface AiVoiceDeps {
	generate: (
		voiceId: string,
		text: string,
	) => Promise<{ url: string; duration?: number }>;
	addAudio: (payload: {
		name: string;
		details: { src: string };
		metadata?: { duration?: number };
	}) => Promise<{ ok: boolean; error?: string }>;
}

export type AiVoiceResult =
	| { ok: true }
	| { ok: false; error: string };

export async function generateAndAddAiVoice(
	input: { voiceId: string; text: string },
	deps: AiVoiceDeps,
): Promise<AiVoiceResult> {
	const text = input.text.trim();
	if (!input.voiceId) {
		return { ok: false, error: "select a voice first" };
	}
	if (!text) {
		return { ok: false, error: "enter the script text first" };
	}
	let generated: { url: string; duration?: number };
	try {
		generated = await deps.generate(input.voiceId, text);
	} catch (error) {
		return {
			ok: false,
			error: error instanceof Error ? error.message : String(error),
		};
	}
	if (!generated.url) {
		return {
			ok: false,
			error: "generation completed but returned no audio URL",
		};
	}
	let added: { ok: boolean; error?: string };
	try {
		added = await deps.addAudio({
			name: "AI voice",
			details: { src: generated.url },
			...(generated.duration !== undefined
				? { metadata: { duration: generated.duration } }
				: {}),
		});
	} catch (error) {
		return {
			ok: false,
			error: error instanceof Error ? error.message : String(error),
		};
	}
	if (!added.ok) {
		return { ok: false, error: added.error ?? "timeline placement failed" };
	}
	return { ok: true };
}

/** Voice generation has no registered backend in this build. */
export async function generateAiVoiceAudio(
	_voiceId: string,
	_text: string,
): Promise<{ url: string; duration?: number }> {
	throw new Error("Voice generation is not configured in this build.");
}
