/**
 * bridge/preview-perf-transport.ts
 *
 * Typed client over the native preview-PERFORMANCE surface.
 *
 * WHAT THIS IS
 * ------------
 * The four diagnostics commands the shell exposes for preview performance:
 *
 *   - `octavius_preview_perf_snapshot` — the retained frame samples, the
 *     per-stage timing statistics, the resource counters and the verdict;
 *   - `octavius_preview_perf_export`   — write that report to a JSON file
 *     and return the absolute path it was written to;
 *   - `octavius_preview_perf_reset`    — drop the retained frame samples
 *     (the lifetime counters are NOT reset — only the samples are);
 *   - `octavius_system_telemetry`       — host memory / CPU / GPU readings
 *     for the same moment.
 *
 * The whole point of this surface is ATTRIBUTION: "the preview is slow" is
 * not an answer, but "decode is 36 % of the frame budget and the deadline
 * miss rate is 12 %" is. The TS half never guesses a stage — it renders
 * what the shell measured.
 *
 * CONVENTIONS (same as every surface in this directory):
 * - command strings are literals directly inside invoke calls (gate-visible);
 * - the IPC entry point is injectable, so the client is testable without
 *   Tauri;
 * - off-shell (no native shell) the call REJECTS with a readable message
 *   rather than resolving a fabricated report — a caller that treats a
 *   missing measurement as "0 % of budget" would be lying (I.3).
 *
 * The wire shapes below mirror the Rust structs field-for-field, in the
 * snake_case the shell serializes. They are NOT renamed on the way in: a
 * renamed field would silently read `undefined` and the panel would show
 * zeroes instead of the truth.
 */

import type { NativeInvoke } from "./native-audio-transport";
import { invokeNative } from "./native-event-bridge";

export type { NativeInvoke };

/**
 * Per-stage timing statistics for one pipeline stage.
 *
 * `share_of_budget_milli` is the stage's median as a share of the frame
 * budget, in thousandths of a percent (360 = 36.0 %). `share_of_frame_milli`
 * is the same stage's share of the measured frame time.
 */
export interface StageStats {
	count: number;
	median_us: number;
	p90_us: number;
	p95_us: number;
	max_us: number;
	mean_us: number;
	share_of_budget_milli: number;
	share_of_frame_milli: number;
}

/**
 * The lifetime resource counters of the preview pipeline.
 *
 * Every field is a count or a byte total. They are CUMULATIVE for the
 * session — `octavius_preview_perf_reset` clears the retained frame
 * samples, not these.
 */
export interface ResourceSnapshot {
	decoders_live: number;
	decoder_opens: number;
	decoder_closes: number;
	decoder_restarts: number;
	decoder_frames_delivered: number;
	decoder_bytes_delivered: number;
	/**
	 * Source-window requests DEFERRED because the decoder's window pool was
	 * full.
	 *
	 * A non-zero count is the capacity diagnosis: the project asked for more
	 * concurrent source windows than one cursor can serve.
	 */
	decoder_capacity_deferrals: number;
	/**
	 * Source windows RECYCLED to rescue a request the full pool could not
	 * serve.
	 *
	 * `deferrals` climbing while `recycles` stays flat means the pool is full
	 * of windows that ARE being read — real contention, not a leak.
	 */
	decoder_window_recycles: number;
	/** The highest number of concurrent source windows ever open at once. */
	decoder_peak_windows: number;
	cache_hits: number;
	cache_misses: number;
	cache_evictions: number;
	cache_bytes: number;
	render_target_allocations: number;
	render_target_live: number;
	render_target_bytes: number;
	texture_allocations: number;
	texture_live: number;
	pipeline_builds: number;
	frames_requested: number;
	frames_rendered: number;
	frames_presented: number;
	frames_superseded: number;
	frames_coalesced: number;
	frames_dropped: number;
	live_underruns: number;
	hard_decode_failures: number;
	decode_cancelled: number;
	shared_post_ok: number;
	shared_post_err: number;
	png_fallbacks: number;
	/** ORPV wire bytes actually handed to the channel (header + RGBA). */
	orpv_bytes_total?: number;
	orpv_frames?: number;
	audio_mixes: number;
	audio_mix_us: number;
	audio_buffer_samples: number;
}

/**
 * One retained frame sample: the identity of the frame plus the time each
 * stage took for it.
 *
 * The `*_us` fields are microseconds. The boolean flags are the frame's
 * OUTCOME (cache hit, deadline miss, presented, superseded) and whether a
 * transition was running while it was produced.
 */
export interface FrameSample {
	at_ms: number;
	frame_index: number;
	transport_sequence: number;
	generation: number;
	revision: number;
	time_us: number;
	raster_width: number;
	raster_height: number;
	out_width: number;
	out_height: number;
	snapshot_us: number;
	evaluation_us: number;
	decode_us: number;
	effect_us: number;
	transition_us: number;
	composite_us: number;
	grade_us: number;
	readback_us: number;
	scale_us: number;
	png_us: number;
	gpu_execute_us: number;
	delivery_us: number;
	total_us: number;
	queue_us: number;
	visible_clips: number;
	media_nodes: number;
	effect_nodes: number;
	pipeline_builds: number;
	underruns: number;
	cache_hit: boolean;
	deadline_miss: boolean;
	presented: boolean;
	superseded: boolean;
	transition_active: boolean;
	transition_progress_milli: number;
	transition_out_local_ms: number;
	transition_in_local_ms: number;
	decoders_live: number;
	decoder_restarts: number;
	bytes_out: number;
}

/**
 * The performance report for one native preview session.
 *
 * `frame_count` is how many samples are RETAINED in the ring right now;
 * `frames_observed` is how many were ever pushed. `verdict` and
 * `dominant_stage` are the shell's own attribution — they are passed
 * through verbatim rather than re-derived on this side, because a second
 * attribution that disagreed with the shell's would be worse than none.
 */
/** Stage A import measurement (mirrors ner_protocol::perf::ImportSample). */
export interface ImportSample {
	at_ms: number;
	request_id: number;
	dedupe_result: number;
	under_contention: boolean;
	bytes: number;
	slot_wait_us: number;
	hash_us: number;
	copy_us: number;
	probe_us: number;
	commit_us: number;
	total_us: number;
}

/** Stage C decoder measurement (mirrors ner_protocol::perf::DecodeSample). */
export interface DecodeSample {
	at_ms: number;
	event_kind: string;
	provider_key: string;
	timeline_ms: number;
	display_from_ms: number;
	trim_from_ms: number;
	source_ms: number;
	requested_pts_ms: number;
	returned_pts_ms: number;
	source_w: number;
	source_h: number;
	spawn_w: number;
	spawn_h: number;
	max_edge: number;
	returned_w: number;
	returned_h: number;
	returned_bytes: number;
	buffer_coverage_ms: number;
	buffer_depth: number;
	hit: boolean;
	miss_reason: string;
	prime_us: number;
	requested_fps: number;
}

export interface PerfReport {
	schema_version: number;
	session_id: string;
	generated_at_ms: number;
	budget_us: number;
	frame_count: number;
	frames_observed: number;
	deadline_misses: number;
	deadline_miss_rate_milli: number;
	dropped_frames: number;
	dominant_stage: string;
	verdict: string;
	stages: Record<string, StageStats>;
	resources: ResourceSnapshot;
	frames: FrameSample[];
	import_samples?: ImportSample[];
	decode_samples?: DecodeSample[];
}

/** One row of the host process table. */
export interface TelemetryProcess {
	name: string;
	pid: number;
	working_set_bytes: number;
	private_bytes: number;
	cpu_time_ms: number;
	thread_count: number;
}

/**
 * Host memory readings.
 *
 * `commit_permille` is the committed bytes as a share of the commit limit,
 * in thousandths of a percent. The shell reports a zero commit limit when
 * the platform query does not know it — zero means "unknown", not "no
 * limit".
 */
export interface TelemetrySystem {
	total_physical_bytes: number;
	available_physical_bytes: number;
	committed_bytes: number;
	commit_limit_bytes: number;
	commit_permille: number;
	logical_processors: number;
	/**
	 * Host CPU load as a percentage. Reserved: the current shell reports
	 * memory pressure rather than a CPU load, so this is absent from the
	 * wire and stays undefined until the shell sends it.
	 */
	cpu_load_percent?: number;
}

/** This process's own usage. */
export interface TelemetrySelfProcess {
	working_set_bytes: number;
	private_bytes: number;
	thread_count: number;
	handle_count: number;
	cpu_time_ms: number;
	uptime_ms: number;
}

/**
 * GPU adapter and memory readings.
 *
 * `vram_used_permille` is VRAM MEMORY utilisation (0..=1000), not GPU busy
 * time: a busy GPU with free VRAM is a different problem from a full VRAM
 * with an idle GPU.
 */
export interface TelemetryGpu {
	/** False when the platform query failed; every other field is then zero. */
	available: boolean;
	adapter_name: string;
	driver_version: string;
	dedicated_vram_bytes: number;
	shared_gpu_memory_bytes: number;
	used_vram_bytes: number;
	/** The VRAM budget (dedicated + shared), bytes. */
	vram_budget_bytes: number;
	vram_used_permille: number;
	/**
	 * GPU busy time as a percentage. Reserved: the current shell reports
	 * VRAM utilisation rather than busy time, so this is absent from the
	 * wire and stays undefined until the shell sends it.
	 */
	utilization_percent?: number;
}

/**
 * The host telemetry snapshot for one moment.
 *
 * The shell's own process usage is `self_process` — a TOP-LEVEL section,
 * not nested under `system`, because it is not a property of the machine.
 */
export interface SystemTelemetry {
	captured_at_ms: number;
	system: TelemetrySystem;
	gpu: TelemetryGpu;
	self_process: TelemetrySelfProcess;
	processes: TelemetryProcess[];
}

/**
 * The preview-performance surface.
 *
 * Every leg is a READ except `export` (writes a file) and `reset` (clears
 * the retained samples). None of them touch project state.
 */
export interface PreviewPerfTransport {
	/** The current performance report. */
	snapshot(): Promise<PerfReport>;
	/** Write the report to a JSON file; returns the absolute path written. */
	export(fileName?: string): Promise<{ path: string }>;
	/**
	 * Clear the retained frame samples (counters are NOT reset).
	 *
	 * `enabled` reports whether the shell is still collecting samples.
	 */
	reset(): Promise<{ ok: boolean; enabled?: boolean }>;
	/** Host memory / CPU / GPU telemetry for the same moment. */
	telemetry(): Promise<SystemTelemetry>;
}

/**
 * Turn "there is no native shell" into a rejection with a readable reason.
 *
 * The other surfaces in this directory resolve `null` off-shell, but a
 * performance report has no meaningful null: the panel would have to
 * decide whether "no measurement" means "0 % of budget" or "unknown", and
 * only one of those is honest. Rejecting lets the caller render an
 * explicit "unavailable" state instead.
 *
 * A THROW from the IPC entry point is caught here too, so a leg never
 * throws synchronously: the caller always gets a promise it can attach a
 * rejection handler to. A synchronous throw from a `useEffect` body would
 * take the whole editor tree down, and a diagnostics surface must never be
 * the thing that does that.
 */
function required<T>(
	call: () => Promise<T> | null,
	command: string,
): Promise<T> {
	let pending: Promise<T> | null;
	try {
		pending = call();
	} catch (cause) {
		return Promise.reject(
			cause instanceof Error ? cause : new Error(String(cause)),
		);
	}
	if (!pending) {
		return Promise.reject(
			new Error(
				`Native command "${command}" is unavailable — no native shell is attached.`,
			),
		);
	}
	return pending;
}

/**
 * Build the client over an injectable `invoke`.
 *
 * Literals stay directly inside the invoke calls: the bridge-wiring gate
 * scans source text for `invoke("<command>")`.
 */
export function createPreviewPerfTransport(
	invoke: NativeInvoke,
): PreviewPerfTransport {
	return {
		snapshot: () =>
			required(
				() => invoke<PerfReport>("octavius_preview_perf_snapshot"),
				"octavius_preview_perf_snapshot",
			),

		// `file_name` on Rust; camelCase from JS. Omitted entirely when the
		// caller has no name, so the shell can apply its own default.
		export: (fileName?: string) =>
			required(
				() =>
					invoke<{ path: string }>(
						"octavius_preview_perf_export",
						fileName === undefined ? undefined : { fileName },
					),
				"octavius_preview_perf_export",
			),

		reset: () =>
			required(
				() =>
					invoke<{ ok: boolean; enabled?: boolean }>(
						"octavius_preview_perf_reset",
					),
				"octavius_preview_perf_reset",
			),

		telemetry: () =>
			required(
				() => invoke<SystemTelemetry>("octavius_system_telemetry"),
				"octavius_system_telemetry",
			),
	};
}

/** The client bound to the real IPC entry point. */
export const previewPerfTransport: PreviewPerfTransport =
	createPreviewPerfTransport(invokeNative);
