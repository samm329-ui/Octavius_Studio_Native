/**
 * User-facing copy for the caption pipeline.
 *
 * Native code reports machine states, model filenames, hashes and error codes.
 * None of that is product copy. This module is the single boundary that turns
 * those values into short, calm sentences. Every unknown value degrades to a
 * generic, actionable message — never to the raw string.
 */

export interface ModelEventLike {
	state: string;
	message: string;
}

export const CAPTION_COPY = {
	setupTitle: "Set up captions",
	setupIntro: "We'll prepare a small speech model once. Captions then work entirely on your device.",
	recommended: "Suggested for your device",
	ready: "Ready",
	done: "Done",
	notNow: "Not now",
	download: "Download",
	importHint: "Already have a model file? Add it here",
	importAction: "Add file",
	importMissing: "Choose a model file first.",
	readingCapabilities: "Checking your device…",
	preparing: "Preparing…",
	verifying: "Checking everything is ready…",
	readyContinuing: "Ready. Continuing…",
	offline: "Captions need the desktop app. This browser preview can't prepare them.",
	needModel: "Set up captions first — it only takes a moment.",
	noMedia: "Select a video or audio clip on the timeline first.",
	noNativePath: "This file needs to be re-imported before captions can be made.",
	lockedTrack: "Unlock the subtitle track before adding captions.",
	transcribing: "Getting your captions ready…",
	building: "Placing captions on your timeline…",
	success: "Captions added to your timeline.",
	noSpeech: "We couldn't find any speech in this audio.",
	failure: "We couldn't finish your captions. Please try again.",
	genericError: "Something went wrong. Please try again.",
} as const;

const ERROR_COPY: Array<[RegExp, string]> = [
	[/MODEL_NOT_INSTALLED/i, "The caption model isn't ready yet. Please try again."],
	[/MODEL_CHECKSUM_MISMATCH/i, "The download didn't pass verification. Please try again."],
	[/CANCELLED|cancelled by user/i, "Cancelled."],
	[/IO_ERROR|HTTP \d+|error sending request|download worker failed/i,
		"We couldn't reach the download source. Check your connection and try again."],
	[/INVALID_AUDIO|ffmpeg unavailable|ffmpeg spawn failed|audio conversion failed/i,
		"We couldn't read the audio from this file. Try another video."],
	[/TRANSCRIPTION_FAILED|TRANSCRIB/i, "We couldn't process this video's audio. Please try again."],
	[/ALIGNMENT_FAILED/i, "We couldn't line the words up with the audio. Please try again."],
	[/LLM_FAILED/i, "We couldn't finish preparing captions. Please try again."],
	[/INVALID_OPTIONS/i, "These caption settings aren't available. Please try again."],
	[/JOB_ALREADY_RUNNING|already in progress/i, "A caption task is already running. Please wait for it to finish."],
	[/unknown language/i, "This language isn't available for captions yet."],
	[/unknown (caption )?(download |generation )?job/i, "That task is no longer active. Please try again."],
	[/no words transcribed/i, "We couldn't find any speech in this video."],
	[/native caption engine is unavailable/i, CAPTION_COPY.offline],
];

/** Convert any native error into calm product copy. Never echoes internals. */
export function friendlyCaptionError(error: unknown): string {
	if (error === null || error === undefined) return CAPTION_COPY.genericError;
	const raw = error instanceof Error ? error.message : String(error);
	for (const [pattern, copy] of ERROR_COPY) {
		if (pattern.test(raw)) return copy;
	}
	return CAPTION_COPY.failure;
}

/** Convert a model-download event into one short line. `null` means "no line". */
export function friendlyModelUpdate(event: ModelEventLike | null): string | null {
	if (!event) return null;
	if (event.state === "Failed") return friendlyCaptionError(event.message);
	if (event.state === "Cancelled") return "Cancelled.";
	if (event.state === "ImportingLocal" || event.state === "Verifying") return CAPTION_COPY.verifying;
	if (event.state === "Installed") return CAPTION_COPY.readyContinuing;
	if (event.state === "Downloading") return "Downloading…";
	return null;
}

const WARNING_COPY: Array<[RegExp, (match: RegExpMatchArray) => string]> = [
	[/^interpolated_word_timing:(\d+)$/,
		(m) => `Timing was estimated for ${m[1]} word${m[1] === "1" ? "" : "s"} — word highlighting may drift a little.`],
	[/^alignment_quality_below_threshold$/, () => "Word timing didn't pass its quality check, so some highlights were estimated."],
	[/^language_detection_unavailable$/, () => "We couldn't tell which language this audio is in."],
	[/^no_caption_segments$/, () => "No captions came back for part of this audio."],
	[/^language_mismatch:/, () => "The audio language didn't match the language you picked. Check the spelling."],
	[/^low_asr_confidence:/, () => "Part of the audio was left out because it didn't sound reliable."],
	[/^uncertain_asr_confidence:/, () => "We were less sure about some words. Worth a quick review."],
	[/^no_asr_confidence_evidence$/, () => "Some words came back without confidence scores."],
	[/^timing_is_interpolated$/, () => "Some word timing was estimated rather than measured."],
	[/^partial_word_timing_coverage$/, () => "Only part of the timing matched the audio exactly."],
	[/^invalid_word_boundaries$/, () => "Part of the audio was left out because its timing didn't line up."],
	[/^hallucination_word_count$/, () => "Part of the audio was left out because it didn't match what was heard."],
	[/^empty_transcript$/, () => "A section had no speech we could use."],
	[/^repetitive_transcript$/, () => "A section repeated itself and was left out."],
	[/^single_word_transcript$/, () => "A section had only one word."],
	[/^repeated_ngram$/, () => "Some words repeat in the transcript. Worth a quick review."],
	[/^chunk_boundary_duplicate$/, () => "A repeated phrase at a join point may need a glance."],
	[/^speaker_detection_unavailable$/, () => "Speaker labels weren't available for this audio."],
	[/^speaker_detection_found_no_speakers$/, () => "No distinct speakers were found in this audio."],
	[/^speaker_detection_failed:/, () => "Speaker labels couldn't be detected for this audio."],
	[/^overlapping_speech:(\d+)$/,
		(m) => `${m[1]} word${m[1] === "1" ? "" : "s"} may have overlapping speakers.`],
];

/**
 * Convert one native quality/warning code into calm product copy.
 * Raw codes stay in clip metadata (evidence); they never reach the screen.
 * Unknown codes degrade to one generic, honest line — never the raw string.
 */
export function friendlyCaptionWarning(warning: string): string {
	for (const [pattern, copy] of WARNING_COPY) {
		const match = warning.match(pattern);
		if (match) return copy(match);
	}
	return "Some parts of this audio needed extra care. Please give the captions a quick review.";
}

/** Map + de-duplicate a warning list for display. */
export function friendlyCaptionWarnings(warnings: readonly string[]): string[] {
	return [...new Set(warnings.map(friendlyCaptionWarning))];
}

/** Convert an engine stage name into a human phrase. */
export function friendlyCaptionStage(stage: string | undefined): string {
	const value = stage ?? "";
	if (/fail/i.test(value)) return "We hit a problem. Trying to finish safely…";
	if (/init/i.test(value)) return "Getting everything ready…";
	if (/quality/i.test(value)) return "Checking your audio…";
	if (/chunk|processing/i.test(value)) return "Listening to your video…";
	if (/merg/i.test(value)) return "Putting the transcript together…";
	if (/split|sentence/i.test(value)) return "Organising captions…";
	if (/align|validat/i.test(value)) return "Timing each word…";
	if (/power|analyz/i.test(value)) return "Adding emphasis…";
	if (/complet/i.test(value)) return "Finishing up…";
	return "Working on your captions…";
}
