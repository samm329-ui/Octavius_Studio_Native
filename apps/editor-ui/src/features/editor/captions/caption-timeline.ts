/**
 * Pure caption-timeline construction.
 *
 * The native engine returns word timings grouped into sentence/segment layers.
 * The old editor path flattened those layers and re-grouped words by a fixed
 * count, which crossed speaker turns and silence gaps and produced overlapping
 * or misplaced captions. This module keeps layer boundaries, honours pauses,
 * and enforces a strict non-overlap invariant on every emitted caption and
 * every word inside it.
 *
 * All times are absolute timeline milliseconds on output.
 */

export interface CaptionWordTiming {
	word: string;
	startMs: number;
	endMs: number;
	isPower: boolean;
	isKeyword?: boolean;
	alignment?: string;
	timingConfidence?: number | null;
	speaker?: number | null;
	speakerOverlap?: boolean;
}

export interface CaptionLayerInput {
	startMs: number;
	endMs: number;
	words: ReadonlyArray<{
		text: string;
		startMs: number;
		endMs: number;
		bold?: boolean;
		alignment?: string;
		timingConfidence?: number | null;
		speaker?: number | null;
		speakerOverlap?: boolean;
	}>;
}

export interface CaptionClipSpec {
	id: string;
	from: number;
	to: number;
	text: string;
	words: CaptionWordTiming[];
}

export interface RangeLike {
	from: number;
	to: number;
	minDurationMs?: number;
}

export interface ResolvedRange {
	from: number;
	to: number;
	/** Forward shift applied to the item. Callers must shift contained words by this. */
	shift: number;
	/** Minimum length this range must keep when an earlier neighbour is trimmed. */
	minDuration: number;
	/**
	 * True when the input range was non-finite and this entry is a
	 * zero-length placeholder emitted only to preserve index alignment
	 * for the surviving ranges. Callers must not emit a caption for it.
	 */
	placeholder?: boolean;
}

/** Strict gap between neighbouring captions. Non-zero means never touching. */
export const CAPTION_GAP_MS = 20;
/** Strict gap between neighbouring words inside a caption. */
const WORD_GAP_MS = 1;
const MIN_CAPTION_DURATION_MS = 120;
const MIN_WORD_DURATION_MS = 20;
/** A pause at least this long starts a new caption, even inside one sentence. */
export const SILENCE_GAP_MS = 500;

/**
 * Resolve a list of ranges so that no two overlap. Prefer trimming the earlier
 * range's tail (keeps start times in sync with the audio); shift the later
 * range forward only when trimming would make the earlier one too short.
 * Input order is preserved; caller should sort chronologically first.
 */
export function resolveNonOverlappingRanges(
	ranges: ReadonlyArray<RangeLike>,
	gapMs: number = CAPTION_GAP_MS,
): ResolvedRange[] {
	const out: ResolvedRange[] = [];
	// The last *valid* range, tracked separately from `out` so a placeholder
	// (below) never becomes an overlap anchor. Output length always equals
	// input length: callers index ranges by original position, and silently
	// dropping a non-finite entry used to shift every following caption
	// onto its neighbour's window (CP-3).
	let prevValid: ResolvedRange | null = null;
	for (const raw of ranges) {
		let from = Math.round(raw.from);
		let to = Math.round(raw.to);
		const requestedMin = raw.minDurationMs ?? MIN_CAPTION_DURATION_MS;
		const minDuration = Number.isFinite(requestedMin)
			? Math.max(1, Math.round(requestedMin))
			: MIN_CAPTION_DURATION_MS;
		if (!Number.isFinite(from) || !Number.isFinite(to)) {
			const at = prevValid ? prevValid.to : 0;
			out.push({ from: at, to: at, shift: 0, minDuration, placeholder: true });
			continue;
		}
		if (to < from) { const swap = from; from = to; to = swap; }
		if (to - from < minDuration) to = from + minDuration;

		const prev = prevValid;
		let shift = 0;
		if (prev && from < prev.to + gapMs) {
			// Trimming is only safe if the earlier range can still honour its
			// OWN minimum duration and end strictly before this one starts.
			const lowestPrevEnd = prev.from + prev.minDuration;
			const trimmedEnd = from - gapMs;
			if (prev.from < from && trimmedEnd >= lowestPrevEnd) {
				prev.to = trimmedEnd;
			} else {
				shift = prev.to + gapMs - from;
				from += shift;
				to += shift;
			}
		}
		const resolved: ResolvedRange = { from, to, shift, minDuration };
		out.push(resolved);
		prevValid = resolved;
	}
	return out;
}

/**
 * How source-media milliseconds map onto the timeline for one parent clip
 * (CP-4). `timelineMs = timelineOffsetMs + (sourceMs - trimFromMs) / speedFactor`,
 * mirrored inside the trim window when `reverse` is set. This mirrors the
 * constant-rate leg of `player/mask/matte-time.ts#sourceTimeMs`
 * (`source = trim.from + clipMs * factor`); keyframed variable speed is not
 * integrated here — `details.timeRemap`/`playbackRate` are the constant-rate
 * inputs the matte path also falls back to.
 */
export interface CaptionSourceMapping {
	trimFromMs: number;
	/** Source end of the trim window; words outside [trimFromMs, trimToMs] are not on the timeline. */
	trimToMs?: number;
	speedFactor: number;
	reverse?: boolean;
}

/** Resolved placement for caption generation against one parent clip. */
export interface CaptionPlacement {
	timelineOffsetMs: number;
	sourceMapping: CaptionSourceMapping;
}

const MIN_SPEED_FACTOR = 0.0625;

/**
 * Constant speed factor from clip details, mirroring matte-time:
 * `(timeRemap% / 100) * playbackRate`, clamped to a positive floor.
 * Throws on non-finite persisted values instead of letting NaN reach
 * caption ranges (CP-3).
 */
export function speedFactorFromDetails(details: Record<string, unknown>): number {
	const timeRemap = details.timeRemap === undefined ? 100 : details.timeRemap;
	const playbackRate = details.playbackRate === undefined ? 1 : details.playbackRate;
	if (typeof timeRemap !== "number" || !Number.isFinite(timeRemap)) {
		throw new TypeError(`Invalid clip timeRemap for caption placement: ${String(timeRemap)}`);
	}
	if (typeof playbackRate !== "number" || !Number.isFinite(playbackRate)) {
		throw new TypeError(`Invalid clip playbackRate for caption placement: ${String(playbackRate)}`);
	}
	return Math.max(MIN_SPEED_FACTOR, (timeRemap / 100) * Math.max(0, playbackRate));
}

/**
 * Derive caption placement from a timeline clip's own display/trim/details,
 * so generated captions land where the clip actually plays (CP-4) instead
 * of assuming the whole source file starts at the clip's first frame.
 * Throws TypeError on non-finite persisted timing values.
 */
export function captionPlacementFromClip(clip: {
	display: { from: number; to: number };
	trim: { from: number; to: number };
	details: Record<string, unknown>;
}): CaptionPlacement {
	const { display, trim, details } = clip;
	if (!Number.isFinite(display.from)) {
		throw new TypeError(`Invalid clip display.from for caption placement: ${String(display.from)}`);
	}
	if (!Number.isFinite(trim.from)) {
		throw new TypeError(`Invalid clip trim.from for caption placement: ${String(trim.from)}`);
	}
	const hasTrimEnd = Number.isFinite(trim.to) && trim.to > trim.from;
	return {
		timelineOffsetMs: display.from,
		sourceMapping: {
			trimFromMs: trim.from,
			...(hasTrimEnd ? { trimToMs: trim.to } : {}),
			speedFactor: speedFactorFromDetails(details),
			reverse: details.reverse === true,
		},
	};
}

/** Map one source-media millisecond onto the absolute timeline. */
export function mapSourceMsToTimelineMs(
	sourceMs: number,
	timelineOffsetMs: number,
	mapping?: CaptionSourceMapping,
): number {
	if (!Number.isFinite(sourceMs)) {
		throw new TypeError(`Invalid source time for caption placement: ${String(sourceMs)}`);
	}
	if (!Number.isFinite(timelineOffsetMs)) {
		throw new TypeError(`Invalid timeline offset for caption placement: ${String(timelineOffsetMs)}`);
	}
	if (!mapping) return timelineOffsetMs + sourceMs;
	const { trimFromMs, trimToMs, speedFactor, reverse } = mapping;
	if (!Number.isFinite(trimFromMs) || !(speedFactor > 0) || !Number.isFinite(speedFactor)) {
		throw new TypeError("Invalid caption source mapping (trim/speed).");
	}
	if (reverse && trimToMs !== undefined && trimToMs > trimFromMs) {
		return timelineOffsetMs + (trimToMs - sourceMs) / speedFactor;
	}
	return timelineOffsetMs + (sourceMs - trimFromMs) / speedFactor;
}

function normalizeLayerWords(
	words: CaptionLayerInput["words"],
	offsetMs: number,
	mapping?: CaptionSourceMapping,
): CaptionWordTiming[] {
	const clean = words
		.filter((w) => !!w.text?.trim() && Number.isFinite(w.startMs) && Number.isFinite(w.endMs))
		// With a trim window, speech outside the played segment never reaches
		// the timeline; mapping it anyway would place captions before/after
		// the parent clip (CP-4).
		.filter((w) => !mapping || mapping.trimToMs === undefined
			|| (w.startMs >= mapping.trimFromMs && w.endMs <= mapping.trimToMs))
		.map((w) => ({
			word: w.text,
			startMs: mapSourceMsToTimelineMs(w.startMs, offsetMs, mapping),
			endMs: mapSourceMsToTimelineMs(w.endMs, offsetMs, mapping),
			isPower: !!w.bold,
			isKeyword: !!w.bold,
			alignment: w.alignment,
			timingConfidence: w.timingConfidence,
			speaker: w.speaker ?? null,
			speakerOverlap: w.speakerOverlap ?? false,
		}));
	for (const w of clean) {
		if (w.endMs < w.startMs) { const swap = w.startMs; w.startMs = w.endMs; w.endMs = swap; }
		if (w.endMs - w.startMs < WORD_GAP_MS) w.endMs = w.startMs + WORD_GAP_MS;
	}
	return clean.sort((a, b) => a.startMs - b.startMs || a.endMs - b.endMs);
}

/** Split one layer into lines: max `wordsPerLine` words, or at a silence gap. */
export function splitLayerIntoLines(
	words: readonly CaptionWordTiming[],
	wordsPerLine: number,
): CaptionWordTiming[][] {
	const limit = Math.max(1, Math.min(8, Math.floor(wordsPerLine) || 3));
	const lines: CaptionWordTiming[][] = [];
	let current: CaptionWordTiming[] = [];
	for (const word of words) {
		if (current.length > 0) {
			const gap = word.startMs - current[current.length - 1].endMs;
			if (current.length >= limit || gap >= SILENCE_GAP_MS) {
				lines.push(current);
				current = [];
			}
		}
		current.push({ ...word });
	}
	if (current.length > 0) lines.push(current);
	return lines;
}

/** Place words inside a caption window, strictly ordered and non-overlapping. */
function fitWordsToRange(
	words: readonly CaptionWordTiming[],
	range: ResolvedRange,
	previousCaptionEndMs: number,
): CaptionWordTiming[] {
	const fitted: CaptionWordTiming[] = [];
	let cursor = Math.max(range.from, previousCaptionEndMs + WORD_GAP_MS);
	for (const source of words) {
		let start = Math.round(Math.max(source.startMs + range.shift, cursor));
		let end = Math.round(Math.max(source.endMs + range.shift, start + MIN_WORD_DURATION_MS));
		if (end > range.to) end = range.to;
		if (start >= end) start = Math.max(cursor, end - MIN_WORD_DURATION_MS);
		if (start >= end || start >= range.to) continue;
		fitted.push({ ...source, startMs: start, endMs: end });
		cursor = end + WORD_GAP_MS;
	}
	return fitted;
}

export interface BuildCaptionClipsArgs {
	layers: ReadonlyArray<CaptionLayerInput>;
	wordsPerLine: number;
	/** Timeline position of the video/audio clip the words came from. */
	timelineOffsetMs: number;
	/** Source-media offset (ms) of an extraction that began at a source range. */
	sourceOffsetMs?: number;
	/**
	 * Parent-clip trim/speed mapping (CP-4). When present, word times are
	 * source-media times and are placed via the mapping; when absent, word
	 * times are already relative to `timelineOffsetMs`.
	 */
	sourceMapping?: CaptionSourceMapping;
	makeId: () => string;
}

/**
 * Build caption clips with a hard no-overlap guarantee:
 *  - engine layer boundaries are never crossed;
 *  - pauses start a new caption;
 *  - every caption and every word is clamped into a strictly increasing range.
 */
export function buildCaptionClips(args: BuildCaptionClipsArgs): CaptionClipSpec[] {
	// A non-finite origin is invalid input, not a silent zero: placing
	// captions at timeline 0 would misalign every one of them (CP-3).
	if (!Number.isFinite(args.timelineOffsetMs)) {
		throw new TypeError(`Invalid caption timeline offset: ${String(args.timelineOffsetMs)}`);
	}
	const offset = args.timelineOffsetMs;
	const sourceOffsetMs = args.sourceOffsetMs ?? 0;
	if (!Number.isFinite(sourceOffsetMs)) {
		throw new TypeError(`Invalid caption source offset: ${String(sourceOffsetMs)}`);
	}
	const shiftedLayers = args.layers.map((layer) => ({
		...layer,
		words: layer.words.map((word) => ({
			...word,
			startMs: word.startMs + sourceOffsetMs,
			endMs: word.endMs + sourceOffsetMs,
		})),
	}));
	const lines: CaptionWordTiming[][] = [];
	for (const layer of shiftedLayers) {
		const words = normalizeLayerWords(layer.words, offset, args.sourceMapping);
		if (words.length > 0) lines.push(...splitLayerIntoLines(words, args.wordsPerLine));
	}
	if (lines.length === 0) return [];

	lines.sort((a, b) => a[0].startMs - b[0].startMs || a[0].endMs - b[0].endMs);

	const ranges = resolveNonOverlappingRanges(lines.map((group) => {
		const from = Math.min(...group.map((w) => w.startMs));
		const to = Math.max(...group.map((w) => w.endMs));
		return {
			from,
			to,
			minDurationMs: Math.max(MIN_CAPTION_DURATION_MS, group.length * MIN_WORD_DURATION_MS),
		};
	}));

	const out: CaptionClipSpec[] = [];
	let previousCaptionEnd = -Infinity;
	for (let i = 0; i < lines.length; i++) {
		const range = ranges[i];
		// Placeholder ranges keep indices aligned but carry no caption.
		if (!range || range.placeholder) continue;
		const words = fitWordsToRange(lines[i], range, previousCaptionEnd);
		if (words.length === 0) continue;
		out.push({
			id: args.makeId(),
			from: range.from,
			to: range.to,
			text: words.map((w) => w.word).join(" "),
			words,
		});
		previousCaptionEnd = range.to;
	}
	return out;
}
