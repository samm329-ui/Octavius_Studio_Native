# Octavius Studio frontend and backend connection logic

## Scope and reading guide

This report describes the implementation visible in the current working tree on 28 December 2026. It records the connection corrections and explains the surrounding system as it exists now. It does not attribute every working-tree change to this correction pass. The working tree contains pre-existing changes.

The desktop UI runs TypeScript in a Tauri WebView. Rust owns the canonical project and native processing. Most control messages use Tauri invokes with JSON-compatible arguments and promise responses. Native events carry notifications. Preview pixels use Tauri binary channels. The browser and desktop paths have different availability and must be checked separately.

Each excerpt below is copied from the current source and linked to its line range. Excerpts show the relevant boundary, not the entire implementation. The [command logic index](CURRENT_COMMAND_LOGIC_INDEX.md) lists registered commands with native signatures and literal UI references. The [event logic index](CURRENT_EVENT_LOGIC_INDEX.md) lists event references. A registration or literal reference alone does not prove that a feature runs. The [existing connection assessment](FRONTEND_BACKEND_CONNECTION_ASSESSMENT.md) and [correction record](CONNECTION_CORRECTIONS.md) provide additional context.

## Connection map

| Connection | Transport and direction | Current suitability and evidence |
|---|---|---|
| Editing | UI → invoke → Rust store → receipt | Fenced commands and status lookup protect uncertain outcomes. Mailbox serialization can delay later edits. |
| Project lifecycle | UI ↔ invoke; native → revision event | Native owns project truth. Generation and revision fences protect hydration. |
| Playback | UI ↔ transport invoke; native → clock events | Native clock drives playback. Event delivery and physical timing need runtime observation. |
| Audio | UI ↔ session commands | Samples stay native for playback. Session ownership fences prevent stale project use. |
| Program preview | Native → binary channel → WebGPU; UI → ack invoke | Separate fetch and upload receipts bound accounting. GPU submission does not prove display. |
| Source monitor | Native → separate binary channel; UI → source commands | Independent source identity and receipts; actual presentation needs runtime checks. |
| Native surface | Native GPU presentation and host commands | Configuration and host availability determine use. Verify fallback on target hardware. |
| Media ingest | UI → chunk invokes → native staging and import | Sequential Base64 chunks with byte counts and finish-status recovery. |
| Asset access | UI → asset URL / WebView resource loader | Platform permissions and CSP govern access. Paths alone do not establish accessibility. |
| Export | UI → invoke; native → events; UI → status invoke | Desktop uses Tauri; job IDs and polling recover missed completion. |
| Captions | UI → invoke; native → progress; UI → cancel | Job IDs tie progress and results to the active request. |
| Clipping | UI → invoke; native worker → events/status | Reservation, cancellation and publication fences protect project ownership. |
| Mask tracking | UI → invoke; native → progress/cancel | Typed result and explicit cancel path. Verify long-running interruption in runtime. |
| AI stream | UI → invoke; native provider stream → channel | Duplicate IDs and disconnect cancellation are handled; upstream cancellation is asynchronous. |
| Rotoscope worker | UI → Web Worker with transferables | Local worker boundary, separate from native IPC. Check model loading and disposal. |
| Browser and web services | UI → browser commands or HTTP/WS | Desktop and browser capabilities differ. Verify the selected runtime and service. |
| Diagnostics | UI → batched invoke; native → receipt | Accepted/rejected counts are checked. Best-effort telemetry can be dropped. |

## 1. Editing and the command mailbox

The dispatcher translates editor intent into native commands. The mailbox bounds queued work and coalesces interactive values by key. Critical operations establish barriers and reserve a closing slot for transactions. A queued operation is not yet a committed edit. A slow invoke delays work behind it, so this path is suitable for ordered state mutation and less suitable for per-frame traffic.

The native router snapshots the payload with a transaction ID and expected fence. Applied and no-op responses update the confirmed fence. Divergence or reused IDs trigger resynchronization. On an uncertain transport result the router queries transaction status before deciding what happened. A successful invocation alone does not establish that the requested edit changed state.

**Queue admission**

[command-mailbox.ts:127–155](../../apps/editor-ui/src/features/editor/bridge/command-mailbox.ts#L127-L155)

```typescript
	enqueue<T>(
		operation: () => Promise<T> | null,
		options?: {
			priority?: CommandPriority;
			coalesceKey?: string;
			dependencyScope?: string;
			allowReservedCriticalSlot?: boolean;
		},
	): Promise<T | null> {
		const priority = options?.priority ?? "normal";
		const coalesceKey = options?.coalesceKey;
		const dependencyScope = options?.dependencyScope;
		const epoch = this.contextEpoch;
		const seq = ++this.seqCounter;
		this.stats.enqueued += 1;

		if (priority === "interactive" && coalesceKey) {
			return this.enqueueInteractive(
				coalesceKey,
				seq,
				epoch,
				dependencyScope,
				operation,
			);
		}

		// P0 critical commands (batchBegin/End/Cancel, batchCommands, undo/redo)
		// are bounded at `maxCriticalQueue` (with 1 reserved closing slot for
		// batchEnd/batchCancel so an open transaction can never be stranded).
```

**Native dispatch and uncertain completion**

[native-content-driver.ts:542–567](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L542-L567)

```typescript
				};
				if (mdsTrace) {
					payload.mdsTraceId = mdsTrace.traceId;
					payload.mdsParentSpanId = mdsTrace.parentSpanId;
				}
				const fencedPayload = snapshotArgs(payload);
				try {
					const pending = invokeNative<FencedDispatchResponse>(
						"octavius_dispatch_fenced",
						fencedPayload,
					);
					if (!pending) return { status: "offShell" };
					const res = await pending;
					confirmedFence = res.fence;
					return {
						status: res.applied ? "applied" : "noop",
						fence: res.fence,
						receipt: res.receipt,
					};
				} catch (err: unknown) {
					const code =
						typeof err === "object" && err !== null && "code" in err
							? String((err as { code: unknown }).code)
							: "";
					if (code === "stateDiverged" || code === "idReused" || code === "batchPoisoned") {
						await resyncEnvelope();
```

[dispatch.rs:919–943](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L919-L943)

```rust
#[tauri::command]
pub(crate) fn octavius_dispatch_fenced(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    transaction_id: String,
    expected_fence: octavius_app::dispatch_fenced::RevisionFence,
    command: serde_json::Value,
    mds_trace_id: Option<u64>,
    mds_parent_span_id: Option<u64>,
) -> Result<FencedDispatchResponse, crate::error_envelope::CommandErrorEnvelope> {
    use crate::error_envelope::{CommandErrorCode, CommandErrorEnvelope};
    use octavius_app::dispatch_fenced::ReceiptOutcome;
    use octavius_mds::schema::{ErrorClass, EventKind, Outcome, Subsystem};

    let wire_type = wire_command_type(&command);
    const PREVIEW_ALLOWED: [&str; 5] = [
        "SET_SELECTION", "SET_ZOOM", "SET_SCROLL", "SET_PANEL", "SET_MARKERS",
    ];
    if state.historical_preview.lock().is_some()
        && !PREVIEW_ALLOWED.contains(&wire_type.as_str())
    {
        return Err(CommandErrorEnvelope::new(
            CommandErrorCode::InvalidInput,
            format!("editing is disabled during historical preview: {wire_type}"),
            false,
```

The native fenced path is also implemented in the engine application layer. See [dispatch implementation](../../rust/engine/crates/octavius-app/src/dispatch_fenced.rs). Mailbox wait time and native execution time are distinct. No latency measurement was taken for this report.

## 2. Project state and switching

Native project state is authoritative for native editing. The frontend maintains a projection for UI rendering. Project replacement advances a switch generation; hydration loads the native project into the UI store, resets history, hydrates keyframes and marks audio stale. A revision mirror tracks native changes and affected slices. Asynchronous consumers must check their generation before applying results.

[project-switch.ts:52–60](../../apps/editor-ui/src/features/editor/bridge/project-switch.ts#L52-L60)

```typescript
export async function runProjectSwitch<T>(transition: () => Promise<T>): Promise<T> {
	switchGeneration += 1;
	switchDepth += 1;
	try {
		return await transition();
	} finally {
		switchDepth -= 1;
	}
}
```

[native-authority-hydrate.ts:61–81](../../apps/editor-ui/src/features/editor/bridge/native-authority-hydrate.ts#L61-L81)

```typescript
async function applyNativeProject(project: Record<string, unknown>): Promise<void> {
	engineStore.dispatch(
		{ type: "LOAD_PROJECT", payload: { project } } as never,
		{ skipHistory: true },
	);
	engineStore.resetHistory();
	const keyframes = (project as { keyframesByClip?: Record<string, never> })
		.keyframesByClip;
	hydrateFromProject(keyframes as never);
	syncStoreTruthToNativeClock();
	markNativeAudioStale();
	await refreshNativeHistoryState();
	// Step 7: hand the rotoscope frames the native preview renders from. The
	// dynamic import keeps the rotoscope layer off this module's static edges
	// and the transfer off the open/undo path — a project swap never waits on it.
	void import("../rotoscope/bridge/matte-preview-stager")
		.then((stager) => stager.scheduleMattePreviewStage("hydrate"))
		.catch(() => {});
}

/** Injectable seams for decline reconciliation (testable without Tauri). */
```

[native-revision-mirror.ts:155–174](../../apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts#L155-L174)

```typescript
export function installNativeRevisionMirror(
	deps: RevisionMirrorDeps = defaultDeps,
): UnlistenFn | null {
	return deps.listen("octavius://project-changed", (payload) => {
		if (!payload || typeof payload.revision !== "number") return;
		if (payload.revision <= lastSeenRevision) return;
		lastSeenRevision = payload.revision;
		if (typeof payload.audio_revision === "number") {
			lastSeenAudioRevision = payload.audio_revision;
		}
		lastSeenSlices = normaliseSlices(payload.changed);
		for (const listener of [...projectChangedListeners]) {
			try {
				listener({
					revision: payload.revision,
					changed: lastSeenSlices,
					audio_revision: lastSeenAudioRevision,
				});
			} catch {
				// A preview-refresh listener must never break history sync.
```

[project.rs:11–34](../../apps/desktop/src-tauri/src/commands/project.rs#L11-L34)

```rust
#[tauri::command]
pub(crate) fn octavius_new_project(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    name: Option<String>,
) -> Result<serde_json::Value, String> {
    let _lifecycle = state.project_lifecycle.lock();
    let (revision, changed, audio_revision) = {
        let mut store = state.store.lock();
        let fresh = Store::new(
            name.unwrap_or_else(|| "Untitled video".to_string())
                .as_str(),
        );
        store.replace_project(fresh.project);
        state.project_io_caps.lock().invalidate_all();
        log_project_asset_drift(&store.project);
        revision_and_changed(&store)
    };
    crate::commands::audio::invalidate_program_audio(&state);
    crate::commands::source_audio::invalidate_source_monitor(&state);
    *state.current_project_path.lock() = None;
    // Detach the old recovery session without deleting its recovery files.
    drop(state.recovery_session.lock().take());
    *state.vcs_engine.lock() = None;
```

Project save/open and version-control operations have their own commands. Replacing a project invalidates program audio ownership. A generation counter alone cannot cancel an already executing native operation; native epoch checks are needed at commit.

## 3. Program preview

The producer renders the requested frame natively and sends a binary frame through the program channel. The ORPV v2 envelope carries identity and timing information alongside RGBA pixels. The WebView parses the frame, uploads it through WebGPU and acknowledges the exact context and sequence. Fetch and upload acknowledgements are separate. Native accounting retains outstanding and retired entries until the matching receipt arrives.

[webgpu-preview-canvas.tsx:402–427](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L402-L427)

```tsx
							);
							const uploadT0 = sample ? performance.now() : 0;
							r.upload(frame.w, frame.h, frame.pixels, computeBlitUniforms(canvas, refs.current));
							setPaddingTimingSink(null);
							if (sample) sample.enqueue_us = (performance.now() - uploadT0) * 1000;
							noteUploaded();
							// Liveness advances only after a successful presentation.
							// Record the presented identity BEFORE the ack is
							// issued so its verdict can be fenced against it.
							latestPresentedIdentity.current = frame.identity;
							noteFramePresented(frame.identity, bindingKey);
							notePresentedFrame(frame.identity.timestamp_us);
							if (isProgramStream) noteFramePresentedToState(frame.identity.frame_index);
							noteDiagnosticsPresented();
							// Phase 5: acknowledge ONLY after a successful upload,
							// carrying the exact (context_id, sequence) pair. Unknown,
							// duplicate or expired acks are harmless natively.
							// Track B diagnostics: time the existing invoke (no new
							// call) into the trace sample when sampling.
							if (bindingKey === "source") {
							void acknowledgeFrame(internals, "octavius_source_ack", {
									contextId: frame.identity.context_id,
									sequence: frame.identity.sequence,
							}).catch((error) => {
								if (!cancelled) noteMonitorFailed(`source upload acknowledgement: ${String(error)}`);
							});
```

[frame_stream.rs:325–357](../../apps/desktop/src-tauri/src/frame_stream.rs#L325-L357)

```rust
    pub fn note_ack_kind(&self, context_id: u64, sequence: u64, kind: AckKind) {
        // Serialize context changes with accounting. Acknowledgements only
        // release the exact frame received, including retired attachments.
        let _channel = self.inner.lock();
        let now = process_clock_micros();
        let mut st = self.inflight.lock();
        let mut released = 0u64;
        if let Some(bytes) = st.retired.remove(&(context_id, sequence)) {
            st.forgiven_bytes = st.forgiven_bytes.saturating_sub(bytes);
            released += 1;
        } else if context_id == self.context_id.load(Ordering::Acquire) {
            if let Some(pos) = st.queue.iter().position(|entry| entry.0 == sequence) {
                let (_, bytes, sent_micros) = st.queue.remove(pos).expect("position checked");
                released += 1;
                st.bytes = st.bytes.saturating_sub(bytes);
                if sent_micros > 0 {
                    let age = now.saturating_sub(sent_micros);
                    match kind {
                        AckKind::Fetched => push_age(&mut st.fetched_ages_us, age),
                        AckKind::Upload => push_age(&mut st.upload_ages_us, age),
                    }
                }
            }
        }
        if st.queue.is_empty() {
            st.oldest_at = None;
        }
        self.sync_inflight_accounting(&st);
        if released > 0 {
            let kind_label = match kind {
                AckKind::Fetched => "fetched",
                AckKind::Upload => "upload",
            };
```

The stream has soft and hard byte budgets. A lost receipt may stall delivery while retained bytes remain charged. The UI retries acknowledgements and reports persistent failure. A GPU upload or submission is not proof that a physical display showed the frame. The native verdict can reject a stale identity.

The [wire definition](../../apps/desktop/src-tauri/src/preview_identity.rs#L40-L114) specifies version 2 and a 72-byte header followed by RGBA pixels. Identity includes context kind, context ID, generation, revision, frame index and microsecond timestamp. The stream adds a sequence for exact accounting. The source monitor uses the SourceLive context kind. The [accounting implementation](../../apps/desktop/src-tauri/src/frame_stream.rs#L311-L360) releases the matching entry on the first fetch or upload acknowledgement. A later acknowledgement for the same entry is a no-op for byte accounting. Upload remains a distinct frontend presentation signal. The accounting thresholds are 64 MiB soft and 256 MiB hard, with a 64 MiB forgiven-entry budget. These are accounting limits and do not bound all GPU or process memory.

## 4. Source monitor

Source preview has a separate stream and source-specific attach, detach, fetch and upload acknowledgements. The frontend selects the source binding when acknowledging. Source identity must remain separate from the timeline program identity. Source audio is controlled through its own native commands.

[webgpu-preview-canvas.tsx:419–436](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L419-L436)

```tsx
							// Track B diagnostics: time the existing invoke (no new
							// call) into the trace sample when sampling.
							if (bindingKey === "source") {
							void acknowledgeFrame(internals, "octavius_source_ack", {
									contextId: frame.identity.context_id,
									sequence: frame.identity.sequence,
							}).catch((error) => {
								if (!cancelled) noteMonitorFailed(`source upload acknowledgement: ${String(error)}`);
							});
							} else {
							const ackT0 = sample ? performance.now() : 0;
							void acknowledgeFrame<{
									outcome?: string;
									valid_for_current_asset: boolean;
									valid_for_current_request: boolean;
									monitor_presentation:
										| "never-received"
										| "waiting"
```

[source_stream.rs:69–95](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L69-L95)

```rust
#[command]
pub async fn octavius_source_attach_stream(
    app: AppHandle,
    webview: Webview,
    channel: tauri::ipc::JavaScriptChannelId,
) -> Result<PreviewStreamBinding, String> {
    let state = app.state::<AppState>();
    let context_id = state.source_frame_stream.attach(webview, channel);
    let (generation, fps) = {
        let guard = state.source_monitor.lock();
        let fps = guard
            .current
            .as_ref()
            .map(|h| h.core.fps)
            .unwrap_or(25.0);
        (guard.generation(), fps)
    };
    let (num, den) = if fps > 0.0 {
        (((fps * 1000.0).round() as u32).clamp(1, u32::MAX), 1000)
    } else {
        (25, 1)
    };
    Ok(PreviewStreamBinding {
        version: FRAME_VERSION,
        context_kind: PreviewContextKind::SourceLive.as_u32(),
        context_id,
        generation,
```

[source_stream.rs:117–138](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L117-L138)

```rust
#[command]
pub fn octavius_source_fetched(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<(), String> {
    app.state::<AppState>()
        .source_frame_stream
        .note_ack_fetched(context_id, sequence);
    Ok(())
}

#[command]
pub fn octavius_source_ack(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    state.source_frame_stream.note_ack(context_id, sequence);
    if let Some(handle) = state.source_monitor.lock().current.as_ref() {
        handle.core.note_presentation_ack(context_id, sequence);
```

A separate channel avoids mixing monitor receipts. Static inspection does not establish simultaneous source and program performance or source audio device behavior.

## 5. Native GPU surface

The native surface path has its own attach, presentation and status lifecycle. Host layout and native surface state must agree. Availability depends on configuration and platform support. The WebGPU channel path remains relevant when native presentation is unavailable or not selected.

[native-preview-surface-host.ts:47–69](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L47-L69)

```typescript
function bootstrap(): void {
	if (started || typeof window === "undefined") return;
	started = true;
	listenNativeEvent<NativeSurfaceStatus>(STATE_EVENT, (payload) => {
		if (payload && typeof payload.optedIn === "boolean") publish(payload);
	});
	const pending = invokeNative<NativeSurfaceStatus>("octavius_preview_surface_status");
	if (pending) {
		void pending.then(
			(status) => {
				if (status) publish(status);
			},
			() => {
				/* status is best-effort; the WebView path remains authoritative */
			},
		);
	}
}

function subscribe(listener: () => void): () => void {
	listeners.add(listener);
	bootstrap();
	return () => {
```

[mod.rs:559–583](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L559-L583)

```rust
/// unchanged WebView/ORPV path.
pub(crate) fn present(
    state: &AppState,
    frame: &crate::preview_pipeline::RenderedFrame,
) -> Result<PresentResult, String> {
    if !active() {
        return Ok(PresentResult::Skipped);
    }
    // Texture-less (CPU/fast-path) frames cannot be blitted natively. That
    // is a per-frame miss, not a surface failure: skip without marking the
    // surface failed so the caller delivers this frame via ORPV and later
    // GPU frames can still present natively. The child HWND is hidden for
    // the duration of the fallback so its last swapchain image can never
    // occlude the WebView frame being delivered underneath; it is shown
    // again only after a later frame presents successfully (below).
    if frame.texture.is_none() {
        {
            let mut guard = state.preview_surface.lock();
            guard.presenting = false;
        }
        sync_child_visibility(state);
        return Ok(PresentResult::Skipped);
    }
    let result = (|| -> Result<PresentResult, SurfacePresentError> {
        let mut guard = state.preview_surface.lock();
```

The native present result is a software observation. Verify visibility, resize, occlusion and fallback on each supported desktop platform.

## 6. Playback clock

Transport commands carry play, pause, seek, frame step, rate and loop intent. The frontend applies native transport snapshots and observes native events. The native clock advances playback and drives preview requests. The UI's local clock and native transport must reconcile after seeks and project changes.

[native-transport-driver.ts:178–197](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L178-L197)

```typescript
	return {
		play: () => settle(timed("octavius_playback_play", invoke<NativePlaybackTransport>("octavius_playback_play"))),

		pause: () => settle(timed("octavius_playback_pause", invoke<NativePlaybackTransport>("octavius_playback_pause"))),

		toggle: (currentlyPlaying: boolean) =>
			settle(
				currentlyPlaying
					? timed("octavius_playback_pause", invoke<NativePlaybackTransport>("octavius_playback_pause"))
					: timed("octavius_playback_play", invoke<NativePlaybackTransport>("octavius_playback_play")),
			),

	// `time_ms` on the Rust side; Tauri expects camelCase from JS.
	// `origin` is omitted (not `undefined`) when absent so the wire shape
	// for legacy callers is bit-identical to before.
	seek: (timeMs: number, origin?: NativeSeekOrigin) =>
		settle(
			timed(
				"octavius_playback_seek",
				invoke<NativePlaybackTransport>(
```

[native-transport-driver.ts:711–731](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L711-L731)

```typescript
export function installNativeTransportDriver(): () => void {
	if (installed) return uninstallNativeTransportDriver;
	if (!isNativeShell()) return () => {};

	installed = true;
	unlistenTick = installNativeTransport();
	unsubscribeAuthority = subscribeNativeTransport((t) => {
		applyNativeTransport(t, "event");
	});
	// Phase 6: also install the anchor surface so `livePlayheadRef` reads a
	// continuous value (anchor + rAF delta) instead of discrete tick samples.
	installNativeAnchor();
	// The rAF anchor clock derives visible motion locally, independent of how
	// often Rust emits `playback-tick`.
	installNativePlayheadClock();

	return uninstallNativeTransportDriver;
}

/** Release the clock, the latch, and the mirror. */
export function uninstallNativeTransportDriver(): void {
```

[playback_clock.rs:369–392](../../apps/desktop/src-tauri/src/playback_clock.rs#L369-L392)

```rust
/// diagnostic panic guard without changing what it does.
fn playback_clock_main(app: tauri::AppHandle, stop: tokio_util::sync::CancellationToken) {
    // Fixed cadence while playing: 8 ms (~120 Hz internal) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â higher
    // than the previous 16 ms because the per-tick work is now trivial
    // (no reducer pass). The playhead is continuous regardless, but the
    // higher cadence gives the preview scheduler and audio-drift check
    // more samples per second. While paused the loop parks on the
    // preview waker instead (zero wakeups until a transition).
    let tick_interval = std::time::Duration::from_millis(8);
    let mut next_tick = std::time::Instant::now() + tick_interval;
    let mut last_emitted_playing: Option<bool> = None;
    // The 8 ms cadence above stays internal (scheduler publish + audio
    // drift correction). The `playback-tick` IPC event is only the
    // browser's reconciliation channel now that it derives motion from
    // transition anchors on rAF ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ~30 Hz is plenty and keeps 120 evals/s
    // off the WebView thread.
    let mut tick_count: u64 = 0;
    // ~10 Hz store write ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â matches the TS throttle the React timeline
    // ruler already expects. The 8 ms clock samples 12ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â per write.
    const STORE_WRITE_INTERVAL_MS: u64 = 100;
    let mut last_store_write = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_millis(STORE_WRITE_INTERVAL_MS))
        .unwrap_or_else(std::time::Instant::now);
    // PRA-08: rate limit for invalid-clock audio recovery attempts
```

Control round trips are appropriate for intent. Clock notifications can arrive late or be missed. Verify end-of-playback recovery and seek ordering with a running application.

## 7. Native audio sessions

The frontend creates and controls a native audio session through JSON commands. The native side retains samples and performs playback; the WebView carries control values and selected analysis results. Session ownership includes project ID, epoch and audio revision. Creation and play/seek check ownership, and project replacement invalidates the old session.

[native-audio-transport.ts:351–374](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L351-L374)

```typescript
			typed(
				invoke<NativeAudioSessionInfo>("octavius_audio_session_create", {
					assetsDir,
					followTransport,
				}),
			),

		sessionPlay: (followTransport?: boolean) =>
			settle(invoke<"armed" | "buffering">("octavius_audio_session_play", { followTransport })),

		sessionPause: () => settle(invoke<"paused" | "already-paused" | "no-session">("octavius_audio_session_pause")),

		// `time_ms` on Rust; camelCase from JS.
		sessionSeek: (timeMs: number) =>
			settle(invoke<null>("octavius_audio_session_seek", { timeMs })),

		sessionPlayhead: () =>
			settle(invoke<number>("octavius_audio_session_playhead")),

		sessionIsActive: () =>
			settle(invoke<boolean>("octavius_audio_session_is_active")),

		sessionIsPlaying: () =>
			settle(invoke<boolean>("octavius_audio_session_is_playing")),
```

[audio.rs:464–493](../../apps/desktop/src-tauri/src/commands/audio.rs#L464-L493)

```rust
#[tauri::command]
pub(crate) async fn octavius_audio_session_play(
    state: State<'_, AppState>,
    follow_transport: Option<bool>,
) -> Result<String, String> {
    let _transition = state.transport_gate.lock();
    validate_audio_owner(&state)?;
    let target = if follow_transport.unwrap_or(false) {
        let upper = crate::content_upper_ms(&state);
        let playback = state.playback.lock();
        if !playback.transport.playing {
            return Err("AUDIO_PLAY_SUPERSEDED".to_string());
        }
        Some(playback.current_playhead_ms(upper))
    } else {
        None
    };
    let mut slot = state.audio_session.lock();
    let session = slot.as_mut().ok_or_else(|| "AUDIO_SESSION_UNAVAILABLE".to_string())?;
    {
        // PRA-08-FU1 Phase B: never play at a stale conversion rate.
        let rate_now = state.playback.lock().transport.playback_rate;
        session.set_playback_rate(rate_now);
        let at_ms = target.unwrap_or_else(|| session.playhead_ms());
        let armed = crate::state::transport::arm_audio_session_if_ready(session, at_ms);
        record_audio_session_point(
            "audio.session.play",
            session,
            &format!(
                "target_ms={} follow_transport={}",
```

Play can return `armed` or `buffering`. Pause distinguishes `paused`, `already-paused` and `no-session`. Armed means the session accepted intent. It does not prove audible device output. Legacy fade is explicitly unsupported. The transport driver handles buffering and stale-session outcomes.

## 8. Media ingest and project assets

For a browser File, the UI creates a staging session and sends sequential 1 MiB chunks encoded as Base64. Each response must match the cumulative byte count. Native staging binds the upload to the starting project epoch. Finish probes and registers the stored asset. If the finish invoke fails, the UI queries status instead of blindly repeating or aborting a possibly committed operation.

[native-ingest.ts:72–97](../../apps/editor-ui/src/features/editor/bridge/native-ingest.ts#L72-L97)

```typescript
		for (let offset = 0; offset < size; offset += NATIVE_INGEST_CHUNK_BYTES) {
			const chunk = await source
				.slice(offset, offset + NATIVE_INGEST_CHUNK_BYTES)
				.arrayBuffer();
			const written = await client.ingestBlobChunk(uploadId, arrayBufferToBase64(chunk));
			if (written !== sent + chunk.byteLength) throw new Error("Native upload chunk was not accepted.");
			sent += chunk.byteLength;
			onProgress?.(size > 0 ? sent / size : 1);
		}
		console.debug("[media-debug] ingest chunks done, finishing", { fileName, uploadId, sent });
		finishing = true;
		let imported: NativeImportResult | null;
		try {
			imported = await client.ingestBlobFinish(uploadId);
		} catch (error) {
			// A rejected invoke can leave native work running or already committed.
			if (!client.ingestBlobStatus) throw new Error(`Import outcome unknown for ${uploadId}: ${String(error)}`);
			imported = null;
			for (let attempt = 0; attempt < 300; attempt++) {
				const status = await client.ingestBlobStatus(uploadId);
				if (status?.state === "completed") { imported = status.result; break; }
				if (status?.state === "failed") throw new Error(status.error);
				if (status?.state !== "running") throw new Error(`Import outcome unknown for ${uploadId}`);
				await new Promise((resolve) => setTimeout(resolve, 1000));
			}
			if (!imported) throw new Error(`Import still running or unknown: ${uploadId}`);
```

[media.rs:978–1003](../../apps/desktop/src-tauri/src/commands/media.rs#L978-L1003)

```rust
#[tauri::command]
pub(crate) async fn octavius_ingest_blob_finish(
    app: tauri::AppHandle,
    upload_id: String,
) -> Result<ImportResult, String> {
    {
        let state = app.state::<AppState>();
        let mut statuses = state.blob_finish_status.lock();
        if statuses.contains_key(&upload_id) {
            return Err(format!("blob upload already finishing or finished: {upload_id}"));
        }
        if !state.blob_uploads.lock().contains_key(&upload_id) {
            return Err(format!("unknown blob upload: {upload_id}"));
        }
        if statuses.len() >= 64 {
            if let Some(id) = statuses.iter().find(|(_, status)| !matches!(status, crate::models::BlobFinishStatus::Running)).map(|(id, _)| id.clone()) {
                statuses.remove(&id);
            }
        }
        statuses.insert(upload_id.clone(), crate::models::BlobFinishStatus::Running);
    }
    let worker_id = upload_id.clone();
    let worker_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<ImportResult, String> {
        let app = worker_app;
        let upload_id = worker_id;
```

[media.rs:1068–1089](../../apps/desktop/src-tauri/src/commands/media.rs#L1068-L1089)

```rust
#[tauri::command]
pub(crate) fn octavius_ingest_blob_status(
    state: State<'_, AppState>, upload_id: String,
) -> crate::models::BlobFinishStatus {
    state.blob_finish_status.lock().get(&upload_id).cloned()
        .unwrap_or(crate::models::BlobFinishStatus::Unknown)
}

/// Normalize the requested extraction window (Item 4A).
///
/// `None` end means "to the end of the source" (legacy, still supported for
/// open-ended callers). An explicitly empty or reversed window is a typed
/// error: ffmpeg would otherwise emit a zero-length WAV that still enters the
/// asset store. Non-finite values are rejected rather than formattable into
/// ffmpeg arguments. `Some(0)` start normalizes to `None` so identical byte
/// ranges share one dedupe fingerprint.
fn resolve_audio_extract_window(
    in_ms: Option<f64>,
    out_ms: Option<f64>,
) -> Result<(Option<f64>, Option<f64>), String> {
    let start = match in_ms {
        Some(v) if !v.is_finite() => {
```

Base64 expands the payload and allocates encoded data. It is acceptable for the existing staged import contract, with sequential backpressure. It is unsuitable for continuous frames. A timeout can leave an unknown outcome; status is process-local and retained for a bounded period.

Native file-picker and path-based imports avoid sending the whole file through the WebView. Asset URLs use the desktop resource protocol and require permitted paths and CSP.

[native-asset-url.ts:67–87](../../apps/editor-ui/src/features/editor/bridge/native-asset-url.ts#L67-L87)

```typescript
export function nativeFileUrl(path: string): string {
	if (!path) return path;
	if (!looksLikeFilePath(path)) return path;

	const convert = injectedConvertFileSrc();
	// [media-debug] import/display diagnosis: which converter produced the URL matters —
	// the injected Tauri helper and the fallback replica encode differently.
	console.debug("[media-debug] nativeFileUrl", {
		path,
		injectedConvertPresent: convert !== null,
		userAgent: typeof navigator !== "undefined" ? navigator.userAgent : "no-navigator",
	});
	if (convert) {
		const url = convert(path);
		console.debug("[media-debug] nativeFileUrl -> injected", { path, url });
		return url;
	}

	// Replica of Tauri 2's `convertFileSrc` for a host that does not expose it.
	const encoded = encodeURIComponent(path);
	const isWindows =
```

[media.rs:140–161](../../apps/desktop/src-tauri/src/commands/media.rs#L140-L161)

```rust
#[tauri::command]
pub(crate) async fn octavius_probe_media(path: String) -> ProbeResult {
    // Hashing a large file plus ffprobe both block — keep them off the
    // WebView2 UI thread that invokes this.
    tauri::async_runtime::spawn_blocking(move || probe_media_blocking(path))
        .await
        .unwrap_or_else(|e| ProbeResult {
            path: String::new(),
            kind: "other".to_string(),
            duration_ms: None,
            width: None,
            height: None,
            fps: None,
            sample_rate: None,
            channels: None,
            rotation_deg: None,
            vfr: false,
            hash: None,
            size_bytes: 0,
            mime: "application/octet-stream".to_string(),
            error: Some(format!("probe worker failed: {e}")),
        })
```

## 9. Export and cancellation

Desktop export starts a native job with a frozen project snapshot and work-area bounds. The UI registers progress and completion listeners before submitting, waits for registration readiness, and filters by job ID. A status poll recovers a terminal event that arrived before the job ID or was missed. Listener registration has a timeout. Repeated status failures or an expired record leave the outcome unknown.

[tauri-export-adapter.ts:142–170](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L142-L170)

```typescript
  const progress = subscribeNativeEvent<TauriExportProgressEvent>(
    "octavius://export-progress",
    (payload) => {
      if (!jobId || payload.job_id !== jobId) return;
      onProgress?.({
        state: payload.stage || "rendering",
        percent: Math.round(payload.progress_0_1 * 100),
        frameIndex: payload.done_frames ?? 0,
        totalFrames: payload.total_frames ?? 0,
        message: payload.message || payload.stage || "",
      });
    },
  );
  const done = subscribeNativeEvent<TauriExportDoneEvent>(
    "octavius://export-done",
    (payload) => {
      if (jobId && payload.job_id === jobId) finish?.(payload);
    },
  );
  let timer: ReturnType<typeof setTimeout> | undefined;
  let registrationTimer: ReturnType<typeof setTimeout> | undefined;
  let settled = false;
  try {
    await Promise.race([
      Promise.all([progress.ready, done.ready]),
      new Promise<never>((_, reject) => {
        registrationTimer = setTimeout(() => reject(new Error("Native export listener registration timed out")), 10000);
      }),
    ]);
```

[tauri-export-adapter.ts:209–236](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L209-L236)

```typescript
      const recover = async () => {
        if (settled) return;
        try {
          const pending = invokeNative<Array<{
            id: string; status: "Idle" | "Queued" | "Running" | "Done" | "Failed" | "Cancelled";
            output: string | null; error: string | null;
          }>>("octavius_export_status");
          if (!pending) throw new Error("Native shell unavailable");
          const jobs = await pending;
          if (settled) return;
          const job = jobs.find((entry) => entry.id === activeId);
          if (!job) {
            settled = true;
            reject(new Error(`Export status unknown or expired: ${activeId}`));
            return;
          }
          failures = 0;
          if (job.status === "Done" || job.status === "Failed" || job.status === "Cancelled") {
            settle({
              job_id: activeId, name: "", ok: job.status === "Done",
              cancelled: job.status === "Cancelled", output: job.output ?? "",
              error: job.error,
            });
            return;
          }
        } catch (error) {
          if (settled) return;
          if (++failures >= 3) {
```

[export.rs:878–901](../../apps/desktop/src-tauri/src/commands/export.rs#L878-L901)

```rust
#[tauri::command]
pub(crate) fn octavius_export_start(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    output_path: String,
    asset_dir: String,
    fps: u32,
    // Exact rational rate (EA-02). Absent on legacy clients → derived from
    // `fps`/`config`/the frozen project sequence timebase.
    fps_num: Option<u32>,
    fps_den: Option<u32>,
    width: u32,
    height: u32,
    container: Option<String>,
    codec: Option<String>,
    audio_codec: Option<String>,
    quality: Option<String>,
    range_in_ms: Option<f64>,
    range_out_ms: Option<f64>,
    config: Option<ner_protocol::export_config::ExportConfiguration>,
    mds_trace_id: Option<u64>,
    mds_parent_span_id: Option<u64>,
) -> Result<String, String> {
    let mut mds_span = crate::mds::begin_span(
```

Cancellation is a request to the native job manager. A watchdog can mark a job failed and cancel its token; late workers must not publish an artifact after terminal failure. Explicit queue clearing can remove status records. Desktop chooses IPC; the legacy browser WebSocket path depends on a separately reachable service and is outside packaged desktop CSP.

[tauri-export-adapter.ts:47–67](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L47-L67)

```typescript
export function resolveExportTransport(): ExportTransport {
  if (isNativeShell()) return "tauri-ipc";
  try {
    if (typeof localStorage !== "undefined") {
      const flag = localStorage.getItem(FLAG_KEY);
      if (flag === "tauri-ipc" || flag === "legacy-ws") return flag;
    }
  } catch {
    // Storage unavailable (SSR/tests) — fall through to the safe default.
  }
  return isNativeShell() ? "tauri-ipc" : "legacy-ws";
}

/** Persist the transport choice (devtools / dogfood toggle, not UI). */
export function setExportTransport(transport: ExportTransport): void {
  try {
    localStorage?.setItem(FLAG_KEY, transport);
  } catch {
    // Non-fatal: the next call falls back to the default.
  }
}
```

## 10. Event registration and delivery

Tauri event registration is asynchronous. The bridge exposes a readiness promise and disposal function, including disposal while registration is pending. Events are suitable for progress and state notifications. They are not durable acknowledgements. Job status or a canonical snapshot is the recovery path where implemented.

[native-event-bridge.ts:144–176](../../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts#L144-L176)

```typescript
export function subscribeNativeEvent<T>(
	event: string,
	handler: (payload: T, envelope: NativeEventEnvelope<T>) => void,
): { ready: Promise<void>; dispose: UnlistenFn } {
	let rejectReady: (error: unknown) => void = () => {};
	let dispose: UnlistenFn | null = null;
	const ready = new Promise<void>((resolve, reject) => {
		rejectReady = reject;
		dispose = listenNativeEvent(event, handler, {
			onReady: () => resolve(),
			onError: reject,
		});
		if (!dispose) reject(new Error("Native event bridge unavailable"));
	});
	function disposeSubscription() {
		dispose?.();
		rejectReady(new Error("Native event subscription disposed"));
	}
	return { ready, dispose: disposeSubscription };
}

/**
 * Subscribe to a native event emitted by the Rust shell.
 *
 * Returns `null` when not running in the native shell — callers treat that as
 * "this surface does not exist here" rather than an error, which is what keeps
 * the web build a no-op.
 *
 * The returned function is idempotent and unsubscribes on both sides: it calls
 * `plugin:event|unlisten` so Rust stops emitting to us, and unregisters the JS
 * callback so the id cannot be reused after teardown.
 */
export function listenNativeEvent<T>(
```

A listener may miss an event before registration or after teardown. A command response and event delivery can arrive in either order. Each consumer must use identity and lifecycle checks appropriate to its own job.

## 11. Captions

The UI creates a generation job ID, passes it to the native command and filters progress for that ID. The result carries the same ID. The UI cancels the matching job and checks project-switch generation before dispatching generated captions. Model probing, download, import and cancellation use separate commands.

[native-captions-client.ts:137–160](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L137-L160)

```typescript
export function generateCaptionsNative(args: {
	sourcePath: string;
	language: string;
	intensity: string;
	profile: CaptionProfileId;
	wordsPerLine: number;
	jobId?: string;
}): Promise<NativeCaptionResult | null> {
	const jobId = args.jobId ?? newJobId("caption-generate");
	lastGenerateJobId = jobId;
	return invokeNative<NativeCaptionResult>("octavius_captions_generate", {
		sourcePath: args.sourcePath,
		language: args.language,
		intensity: args.intensity,
		profile: args.profile,
		wordsPerLine: args.wordsPerLine,
		jobId,
	}, { timeoutMs: 0 }) ?? Promise.resolve(null);
}

export function cancelCaptionGeneration(jobId?: string): Promise<void | null> {
	const id = jobId ?? lastGenerateJobId;
	if (!id) return Promise.resolve(null);
	return invokeNative<void>("octavius_captions_cancel_generate", { jobId: id })
```

[captions.rs:218–245](../../apps/desktop/src-tauri/src/commands/captions.rs#L218-L245)

```rust
#[tauri::command]
pub(crate) async fn octavius_captions_generate(
    app: AppHandle,
    state: State<'_, AppState>,
    source_path: String,
    language: String,
    intensity: String,
    profile: String,
    words_per_line: usize,
    job_id: String,
) -> Result<GenerateResult, String> {
    let p = parse_profile(&profile)?;
    let lang = Language::parse(&language).ok_or_else(|| format!("unknown language: {language}"))?;
    let intensity = match intensity.as_str() {
        "light" => Intensity::Light, "aggressive" => Intensity::Aggressive, _ => Intensity::Medium,
    };
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut jobs = state.caption_jobs.lock();
        if jobs.generation.contains_key(&job_id) {
            return Err("CAPTION_JOB_ALREADY_RUNNING".to_string());
        }
        jobs.generation.insert(job_id.clone(), Arc::clone(&cancel));
    }
    tauri::async_runtime::spawn_blocking(move || -> Result<GenerateResult, String> {
        let _token = TokenGuard { app: app.clone(), job_id: job_id.clone(), generation: true };
        let dir = data_dir(&app)?;
        let ffmpeg = ner_decoder::find_ffmpeg().map_err(|e| format!("ffmpeg unavailable: {e:#}"))?;
```

The correction covers communication ownership. Caption placement and recognition algorithms were unchanged. Model availability and actual cancellation latency need runtime checks.

## 12. Clipping

The start command reserves a job under a lock before launching the worker. Worker failure and launch failure are recorded. The worker checks cancellation and project epoch before publishing results. Import verifies the source fingerprint and rechecks the project and source path before mutation. Temporary files are cleaned up on failure.

[native-clipping-client.ts:142–161](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L142-L161)

```typescript
export function startClipping(
  clipId: string,
  language?: string,
): Promise<ClippingStartDto> {
  return settle(
    invokeNative<ClippingStartDto>("octavius_clipping_start", {
      clipId,
      language: language ?? null,
    }),
    "octavius_clipping_start",
  );
}

export function cancelClipping(jobId: string): Promise<void> {
  return settle(invokeNative<void>("octavius_clipping_cancel", { jobId }), "octavius_clipping_cancel");
}

export function clippingStatus(jobId: string): Promise<ClippingStatusDto> {
  return settle(
    invokeNative<ClippingStatusDto>("octavius_clipping_status", { jobId }),
```

[clipping.rs:249–270](../../apps/desktop/src-tauri/src/commands/clipping.rs#L249-L270)

```rust
#[tauri::command]
pub(crate) fn octavius_clipping_cancel(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    let queue = state.clipping.lock();
    if queue.jobs.get(&job_id).is_some_and(|job| !matches!(job.status, ClippingStatus::Queued | ClippingStatus::Running)) {
        return Err("CLIPPING_JOB_ALREADY_FINISHED".into());
    }
    let cancel = queue.cancels.get(&job_id).ok_or_else(|| format!("unknown clipping job: {job_id}"))?;
    cancel.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub(crate) fn octavius_clipping_status(state: State<'_, AppState>, job_id: String) -> Result<ClippingStatusDto, String> {
    let queue = state.clipping.lock();
    let job = queue.jobs.get(&job_id).ok_or_else(|| format!("unknown clipping job: {job_id}"))?;
    let mut dto = ClippingStatusDto::new(&job_id, &job.clip_id, job.status);
    dto.phase = job.phase.as_str();
    dto.stage = job.stage.clone();
    dto.percent = job.percent;
    dto.preview_count = job.preview_count;
    dto.error = job.error.clone();
    Ok(dto)
```

[clipping_worker.rs:38–63](../../apps/desktop/src-tauri/src/commands/clipping_worker.rs#L38-L63)

```rust
pub(crate) fn run(
    app: &AppHandle,
    state: &AppState,
    job_id: &str,
    clip_id: &str,
    source: &Path,
    source_name: &str,
    mapping: SourceMapping,
    ffmpeg: &Path,
    app_data: &Path,
    language: &str,
    project_epoch: uuid::Uuid,
    cancel: &AtomicBool,
) -> std::result::Result<usize, ClippingError> {
    let lang = Language::parse(language).unwrap_or(Language::En);
    // One canonical resolver, one verified manifest, no silent Lite downgrade.
    let profile = resolve_profile(app_data, None)
        .map_err(|e| ClippingError::ModelMissing(e.to_string()))?;
    let tmp = std::env::temp_dir().join(format!("octavius-clipping-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).map_err(|e| ClippingError::MediaIo(e.to_string()))?;
    let _tmp_cleanup = CleanupDirectory(tmp.clone());
    let wav = tmp.join("audio.wav");

    let result = (|| -> std::result::Result<usize, ClippingError> {
        let status = {
            use std::os::windows::process::CommandExt;
```

[clipping_import.rs:19–43](../../apps/desktop/src-tauri/src/commands/clipping_import.rs#L19-L43)

```rust
#[tauri::command]
pub(crate) async fn octavius_clipping_import(
    app: AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    candidate_ids: Vec<String>,
    expected_revision: Option<u64>,
) -> Result<ClippingImportResult, String> {
    if state.historical_preview.lock().is_some() {
        return Err("historical preview is active; timeline is read-only".to_string());
    }
    let set = set_store(&app).load(&clip_id).map_err(|e| error_text(&e))?;
    let (source_path, project_epoch) = {
        let store = state.store.lock();
        let clip = store.project.clips.get(&clip_id)
            .ok_or_else(|| format!("source clip not found: {clip_id}"))?;
        let path = clip.details.get("nativePath").and_then(serde_json::Value::as_str)
            .or_else(|| clip.details.get("src").and_then(serde_json::Value::as_str))
            .ok_or_else(|| "source clip has no media path".to_string())?;
        (PathBuf::from(path), store.epoch())
    };
    let hash_path = source_path.clone();
    let fingerprint = tauri::async_runtime::spawn_blocking(move || {
        octavius_media::media_hash::sha256_of_file(&hash_path).map_err(|e| format!("{e:#}"))
    }).await.map_err(|e| format!("source verification failed: {e}"))??;
```

Progress and done events are notifications; status is the recovery interface. Project replacement during a long job is a critical runtime scenario.

## 13. Mask tracking

The UI sends a typed tracking request to native processing and receives keyframes and result metadata. Progress events and a separate cancel command support long work. The consumer must check that the result still belongs to the active editing context.

[native-mask-tracking-client.ts:112–138](../../apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts#L112-L138)

```typescript
							onProgress(progress.done, progress.total);
						},
					)
				: null;
			const pending =
				invoke<NativeMaskTrackResult>("octavius_track_mask", {
					// The command signature is `(state, payload: Value)`, so the
					// request must arrive under the `payload` key — a flat argument
					// object is rejected by Tauri's arg parser.
					payload: {
						requestId,
						clipId: request.clipId,
						maskId: request.maskId,
						timesMs: request.timesMs,
						sourceStartMs: request.sourceStartMs,
						sourceRate: request.sourceRate,
						method: request.method ?? "position-scale-rotation",
					},
				}) ?? Promise.resolve(null);
			return pending.finally(() => unlisten?.());
		},
	};
}

/** The client bound to the real IPC entry point. */
export const nativeMaskTrackingClient: NativeMaskTrackingClient =
	createNativeMaskTrackingClient(invokeNative);
```

[dispatch.rs:328–354](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L328-L354)

```rust
#[tauri::command]
pub(crate) async fn octavius_track_mask(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    payload: serde_json::Value,
) -> Result<serde_json::Value, String> {
    // Lock 4: snapshot the project and release the store lock before any
    // ffmpeg spawn / heavy decode work.
    let (project_value, providers) = {
        let store = state.store.lock();
        let value = serde_json::to_value(&store.project)
            .map_err(|e| format!("serialize project: {e}"))?;
        let providers = state.media.snapshot(&store.project);
        (value, providers)
    };
    let request_id = payload
        .get("requestId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mds_span = crate::mds::begin_span(
        octavius_mds::schema::EventKind::Span,
        octavius_mds::schema::Subsystem::AiMask,
        "track_mask",
        None,
        None,
```

Frame segmentation and matte refinement have separate native commands. These paths depend on available processing resources and model support. Runtime cancellation and frame alignment remain unmeasured.

[mask_intel.rs:84–105](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L84-L105)

```rust
#[tauri::command]
pub(crate) async fn octavius_mask_segment_frame(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: Option<String>,
    mask_id: Option<String>,
    time_ms: Option<f64>,
    prompts: Vec<PromptInput>,
) -> Result<SegmentFrameResponse, String> {
    let mds_span = crate::mds::begin_span(
        octavius_mds::schema::EventKind::Span,
        octavius_mds::schema::Subsystem::AiMask,
        "mask_segment_frame",
        None,
        None,
    )
    .map(|s| s.with_ids(clip_id.clone().unwrap_or_default(), mask_id.clone().unwrap_or_default()));
    let engine = load_mask_engine(&app)?;
    let mut native_prompts = Vec::new();

    for p in &prompts {
        let pol = if p.polarity.as_deref() == Some("negative") { PromptPolarity::Negative } else { PromptPolarity::Positive };
```

## 14. AI streaming

The UI invokes the native AI gateway with a stream identity and channel. The gateway connects to the configured provider, parses the upstream stream and forwards messages to the WebView. Duplicate active IDs are rejected. A failed channel send signals cancellation and removes the registration on return. The upstream reader checks cancellation periodically.

[stream.rs:13–46](../../apps/desktop/src-tauri/src/ai/gateway/stream.rs#L13-L46)

```rust

pub async fn octavius_ai_stream(
    gateway: &AiGatewayState,
    request: LlmRequest,
    on_event: Channel<GatewayEvent>,
) -> Result<String, String> {
    validate_request(&request)?;
    let endpoint = resolve_endpoint(&request.provider_id, request.base_url.as_deref())?;
    let secret = gateway.vault.lock().secret_for(&request.provider_id)?;
    let stream_id = request
        .stream_id
        .clone()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let cancel = Arc::new(AtomicBool::new(false));
    // Consume a parked pre-registration cancel: a Stop that arrived while the
    // invoke was still queued must take effect instead of being lost.
    {
        let mut streams = gateway.streams.lock();
        if streams.contains_key(&stream_id) {
            return Err("AI_STREAM_ALREADY_RUNNING".into());
        }
        if gateway.pending_cancels.lock().remove(&stream_id).is_some() {
            cancel.store(true, Ordering::Relaxed);
        }
        streams.insert(stream_id.clone(), cancel.clone());
    }

    let mut receiver_lost = false;
    let mut send = |event: GatewayEvent| {
        if !receiver_lost && on_event.send(event).is_err() {
            receiver_lost = true;
            cancel.store(true, Ordering::Relaxed);
        }
```

[stream_sink.rs:183–202](../../apps/desktop/src-tauri/src/ai/gateway/stream_sink.rs#L183-L202)

```rust
        // on a socket the provider never closed.
        let mut terminal_sent = false;
        'stream: loop {
            if cancel.load(Ordering::Relaxed) {
                send(crate::ai::streaming::error_event(
                    "AI_CANCELLED",
                    "ACTION_CANCELLED".into(),
                ));
                break;
            }
            // Idle watchdog: a hung provider must not pin the task forever.
            // Two clocks — raw bytes (TCP alive) and tokens (real progress):
            // keep-alive comments must not defeat the timeout.
            if last_bytes.elapsed() > Duration::from_secs(120)
                || last_token.elapsed() > Duration::from_secs(120)
            {
                ai_trace(
                    "stream-idle-timeout",
                    format!(
                        "run={} since_bytes_ms={} since_token_ms={} events={event_total} \
```

[part_02.ts:175–192](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L175-L192)

```typescript
	return {
		streamId,
		done,
		cancel: () => {
			cancelled = true;
			settle();
			void transport
				.invoke<boolean>("octavius_ai_cancel", { streamId })
				?.catch(() => console.warn("[ai] Native stream cancellation could not be confirmed"));
		},
	};
}
export function gatewayDiscover(
	providerId: string,
	baseUrl?: string,
	transport: GatewayTransport = nativeTransport,
): Promise<string[]> | null {
	return transport.invoke<string[]>("octavius_ai_discover", {
```

The invoke result can precede queued channel messages. The client allows a short grace period and handles missing terminal delivery. Unconfirmed cancellation is surfaced. Voice generation is explicitly reported as unavailable where the HTTP endpoint is absent.

[ai-voice-add.ts:30–48](../../apps/editor-ui/src/features/editor/menu-item/ai-voice-add.ts#L30-L48)

```typescript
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
```

## 15. Rotoscope worker

The browser worker receives initialization and frame batches through postMessage. ImageBitmap objects are transferred, which transfers ownership. The worker returns processing messages. Cancel and dispose are explicit messages. This is a local browser worker boundary and does not use the native audio or preview IPC path.

[worker-client.ts:185–201](../../apps/editor-ui/src/features/editor/rotoscope/browser/worker-client.ts#L185-L201)

```typescript
      const bmp = await this.provider(fi, fps);
      frames.push({ frameIndex: fi, timestampMs: (fi / Math.max(1e-3, fps)) * 1000, bitmap: bmp });
    }
    const msg: WorkerInbound = { type: "frames", frames };
    this.worker!.postMessage(msg, frames.map((f) => f.bitmap));
  }

  private async persistChunk(chunkIndex: number, flagged: number[]) {
    const plan = this.plan[chunkIndex];
    if (!plan || !this.ctx) return;
    const records: MatteFrameRecord[] = [];
    for (let fi = plan.startFrame; fi <= plan.endFrame; fi++) {
      const rec = this.chunkBuffer.get(fi);
      if (rec) records.push(rec);
    }
    this.chunkBuffer.clear();
    const rec: MatteChunkRecord = {
```

[worker-client.ts:256–269](../../apps/editor-ui/src/features/editor/rotoscope/browser/worker-client.ts#L256-L269)

```typescript

  cancel(): void {
    this.cancelled = true;
    this.worker?.postMessage({ type: "cancel" } as WorkerInbound);
  }

  dispose(): void {
    this.worker?.postMessage({ type: "dispose" } as WorkerInbound);
    this.worker?.terminate();
    this.worker = null;
  }
}

function ctx_fps(ctx: ProcessContext): number {
```

Model and WASM loading depend on configured URLs and network access. Verify worker termination, transferred-object ownership and memory under repeated runs.

## 16. Browser services and HTTP

Browser command modules expose search and fetch operations through Tauri when available. Browser-only API routes and legacy export WebSockets depend on their hosting service. A registered command is not proof that the host or route is reachable. The desktop CSP restricts network destinations.

[media.rs:80–105](../../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L80-L105)

```rust
#[tauri::command]
pub(crate) async fn octavius_media_fetch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    url: String,
    file_name: Option<String>,
    source_page_url: Option<String>,
) -> Result<ImportResult, String> {
    let download_root = state.browser.lock().download_root().clone();
    std::fs::create_dir_all(&download_root)
        .map_err(|error| format!("AI_MEDIA_FETCH_FAILED: cannot stage download: {error}"))?;
    let name = file_name
        .filter(|name| !name.trim().is_empty())
        .or_else(|| {
            url.split(['/', '?', '#'])
                .next_back()
                .filter(|segment| !segment.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "download".into());
    let dest = media_fetch::staging_path(&download_root, &name);
    media_fetch::fetch_to_file(url.trim(), &dest).await?;
    let filename = dest
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("download")
```

[part_02.ts:149–171](../../apps/editor-ui/src/features/editor/render/native-export-adapter/part_02.ts#L149-L171)

```typescript
export async function isNativeRuntimeAvailable(
  timeoutMs = CONNECT_TIMEOUT_MS,
): Promise<boolean> {
  try {
    const ws = new WebSocket(getRuntimeWsUrl());
    return await new Promise<boolean>((resolve) => {
      const timer = setTimeout(() => {
        ws.close();
        resolve(false);
      }, timeoutMs);
      ws.onopen = () => {
        clearTimeout(timer);
        ws.close();
        resolve(true);
      };
      ws.onerror = () => {
        clearTimeout(timer);
        resolve(false);
      };
    });
  } catch {
    return false;
  }
```

Inspect [desktop configuration](../../apps/desktop/src-tauri/tauri.conf.json) for the packaged policy. The desktop export path selects Tauri IPC. The loopback WebSocket is not an established packaged listener.

## 17. Diagnostics and telemetry

The UI batches events and invokes native recording. The receipt must account for the whole batch. Accepted events count as sent, rejected events count as dropped. Invalid receipts and failed invokes count as failed delivery. The bounded queue and backoff protect the UI from telemetry pressure.

[mds-client.ts:346–378](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L346-L378)

```typescript
export async function flushMdsEvents(): Promise<void> {
	if (!active) return;
	if (queue.length === 0) return;
	if (Date.now() < nextFlushAllowedAt) return;
	const batch = queue.splice(0, Math.min(MAX_BATCH, queue.length));
	const events = batch.map(serializeEvent);
	const pending = rawInvoke<{ accepted?: number; rejected?: number }>(
		"octavius_mds_record_events",
		{ events },
	);
	if (!pending) {
		// Not a native shell: restore nothing, count as dropped.
		droppedCount += batch.length;
		return;
	}
	try {
		const result = await pending;
		if (!result || typeof result.accepted !== "number" || typeof result.rejected !== "number" ||
			result.accepted < 0 || result.rejected < 0 || result.accepted + result.rejected !== batch.length) {
			throw new Error("Invalid native telemetry receipt");
		}
		flushCount += 1;
		sentCount += result.accepted;
		droppedCount += result.rejected;
	} catch {
		flushFailureCount += 1;
		droppedCount += batch.length;
		nextFlushAllowedAt = Date.now() + FLUSH_FAILURE_BACKOFF_MS;
	}
	if (queue.length > 0 && active) scheduleFlush();
}

// ---------------------------------------------------------------------------
```

Telemetry is best effort. Missing records cannot establish that the underlying operation did not run. Preview timing and transport timing are instrumentation points, and no hardware measurements were collected for this report.

## 18. Persistence and version history

The persistence client orders project I/O requests and sends a native token for save operations. Save, save-copy and save-current have distinct commands. The native project layer performs persistence; a returned I/O record is the response to the operation. A save-copy should be interpreted separately from changing the active project path.

[native-persistence-client.ts:196–209](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L196-L209)

```typescript
			settle(invoke<ProjectIoBegin | null>("octavius_project_io_begin", { operation: kind })),

		saveProject: (token: string) =>
			ordering(() => invoke<NativeProjectIo>("octavius_project_save", { token })),

		saveCopyProject: (token: string) =>
			ordering(() => invoke<NativeProjectIo>("octavius_project_save_copy", { token })),

		saveCurrentProject: () =>
			ordering(() => invoke<NativeProjectIo | null>("octavius_project_save_current")),

		loadProject: (token: string) => {
			fenceProjectSwitch();
			return ordering(() =>
```

[project.rs:136–155](../../apps/desktop/src-tauri/src/commands/project.rs#L136-L155)

```rust
#[tauri::command]
pub(crate) async fn octavius_project_save(
    state: State<'_, AppState>,
    token: String,
) -> Result<ProjectIo, String> {
    let (path, epoch) = consume_project_save_target(&state, &token, ProjectIoOperation::Save)?;
    save_project_to_path_async(&state, Some(path), epoch, true).await?.ok_or_else(|| "missing save destination".to_string())
}

/// NAV-01: Save a Copy. Writes the same authoritative project snapshot to
/// the dialog-selected path WITHOUT retaining it as the current project:
/// the active project's working path, recovery-dirty marker and cached
/// VCS engine all stay bound to the original file, so a later ordinary
/// Save still targets the original. The copy keeps the project identity
/// (id/assets key off it) — independence is the file/save-target, not a
/// minted identity.
#[tauri::command]
pub(crate) async fn octavius_project_save_copy(
    state: State<'_, AppState>,
    token: String,
```

Version control exposes graph, version, branch, restore, recovery and historical-preview operations. Historical preview has begin/frame/end calls with a binding, so its lifecycle differs from the live preview stream. Restore and branch switching can replace project state and invalidate audio ownership.

[native-vcs-client.ts:341–366](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L341-L366)

```typescript
    commitId: string,
  ): Promise<HistoricalPreviewBinding | null> {
    const res = invokeVcs<HistoricalPreviewBinding>("octavius_vcs_preview_begin", {
      project,
      commitId,
    });
    return res ? await res : null;
  }

  async historicalPreviewFrame(
    timeMs: number,
    width: number = 0,
    height: number = 0,
  ): Promise<HistoricalPreviewFrameAck | null> {
    const res = invokeVcs<HistoricalPreviewFrameAck>("octavius_vcs_preview_frame", {
      timeMs,
      width,
      height,
    });
    return res ? await res : null;
  }

  async endHistoricalPreview(): Promise<boolean> {
    const res = invokeVcs<boolean>("octavius_vcs_preview_end", {});
    return (await res) === true;
  }
```

[vcs.rs:284–305](../../apps/desktop/src-tauri/src/commands/vcs.rs#L284-L305)

```rust
#[tauri::command]
pub(crate) fn octavius_vcs_switch_branch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    target_branch_id: String,
) -> Result<Option<serde_json::Value>, String> {
    let _lifecycle = state.project_lifecycle.lock();
    let replacement_fence = state.store.lock().fence();
    // Fail closed on a dirty working tree: switching replaces the live
    // project, so edits that exist only in the store / plain-saved file
    // would be lost without a trace. The user must save a version (or
    // explicitly discard) first. `is_dirty` derives exactly this way in
    // the state report above (current_revision != saved_revision).
    let current_revision = state.store.lock().revision();
    let saved_revision = state.saved_revision.load(Ordering::SeqCst);
    if current_revision != saved_revision {
        return Err(
            "Unsaved changes: save a version before switching branches \
             (a plain file save does not version your work)"
                .into(),
        );
    }
```

## 19. Waveforms and audio analysis

Waveform bytes, peaks and preparation use separate native commands. The frontend requests analysis data rather than routing the continuous playback sample stream through UI IPC. Preparation can be cancelled when its native task is dropped. Waveform data size and cache behavior still matter for large projects.

[native-waveform-client.ts:134–153](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L134-L153)

```typescript
		// decode + caching; only the envelope crosses IPC.
		readWaveformPeaks: (request) =>
			settle(
				invoke<NativeWaveformPeaks>("octavius_audio_waveform_peaks", {
					nativePath: request.nativePath,
					startSec: request.startSec,
					durationSec: request.durationSec,
					buckets: request.buckets,
					assetId: request.assetId ?? null,
					audioStream: request.audioStream ?? null,
				}),
			),
		prepareWaveform: (request) =>
			settle(
				invoke<unknown>("octavius_audio_waveform_prepare", {
					nativePath: request.nativePath,
					durationSec: request.durationSec,
					assetId: request.assetId ?? null,
					audioStream: request.audioStream ?? null,
				}),
```

[audio.rs:1640–1663](../../apps/desktop/src-tauri/src/commands/audio.rs#L1640-L1663)

```rust
#[tauri::command]
pub(crate) async fn octavius_audio_waveform_prepare(
    state: State<'_, AppState>,
    native_path: String,
    duration_secs: f64,
    asset_id: Option<String>,
    audio_stream: Option<usize>,
) -> Result<WaveformPrepareView, String> {
    let dir = state.sync_project_assets()?;
    let project = {
        let store = state.store.lock();
        store.project.clone()
    };
    let path = media_providers::resolve_waveform_asset_path_for(
        &project,
        &native_path,
        &dir,
        asset_id.as_deref(),
    )
    .map_err(|error| error.to_string())?;
    let metadata = std::fs::metadata(&path)
        .map_err(|e| format!("cannot stat the stored waveform: {e}"))?;
    let mtime_ns = metadata
        .modified()
```

## 20. Other preview and editing controls

Program stream attachment and fetch receipts are native commands. A fetch receipt describes receipt of data at the frontend boundary; upload acknowledgement is a later operation. Detaching a stream does not turn an old receipt into a receipt for a new context.

[preview_stream.rs:28–52](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L28-L52)

```rust
#[command]
pub async fn octavius_preview_attach_stream(
    app: AppHandle,
    webview: Webview,
    channel: tauri::ipc::JavaScriptChannelId,
) -> Result<PreviewStreamBinding, String> {
    let state = app.state::<AppState>();
    // The attach contract is the ONLY active authority channel for the canvas.
    // It returns the immutable timebase and the current epochs so the frontend
    // can fence every arriving frame before it paints.
    let _publish_gate = state.publish_gate.lock();
    let context_id = state.frame_stream.attach(webview, channel);
    state.fence_presentation_domain_locked();
    let generation = state.preview_generation.load(Ordering::Acquire);
    let revision = state.preview_snapshot.revision();
    let project = state.store.lock().project.clone();
    let rate = octavius_core::selectors::select_frame_rate(&project);
    let binding = PreviewStreamBinding {
        version: FRAME_VERSION,
        context_kind: PreviewContextKind::Live.as_u32(),
        context_id,
        generation,
        revision,
        timebase_num: rate.num.clamp(1, u32::MAX as i64) as u32,
        timebase_den: rate.den.clamp(1, u32::MAX as i64) as u32,
```

[preview_stream.rs:131–154](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L131-L154)

```rust
#[command]
pub fn octavius_preview_fetched(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<(), String> {
    app.state::<AppState>()
        .frame_stream
        .note_ack_fetched(context_id, sequence);
    Ok(())
}

/// Phase 5: acknowledge that a frame was VALIDATED and SUCCESSFULLY UPLOADED
/// by the frontend. Matches the full (context_id, sequence) pair; unknown,
/// duplicate and expired acknowledgements are harmless and separately counted.
#[command]
pub fn octavius_preview_ack(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    let (outcome, valid_asset, valid_request, monitor) = acknowledge_on_state(&state, context_id, sequence);
    serde_json::to_value(serde_json::json!({
```

Timeline editing tools and effects use the dispatch route when they change project content. Local gesture and hover state can remain in the UI. Mask tracking and historical preview use their own native requests. The [command index](CURRENT_COMMAND_LOGIC_INDEX.md) provides the narrower command names for these operations. An exact per-tool route requires following the tool's caller through the dispatcher.

## 21. Browser host and local worker boundaries

Browser host commands control a native browser session and its geometry. Search, fetch and research use distinct native commands. A registered host command does not establish that the required platform browser runtime is installed. Browser permission and session state also affect execution.

[control.rs:142–165](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L142-L165)

```rust
#[tauri::command]
pub(crate) async fn octavius_browser_command(
	app: tauri::AppHandle,
	state: State<'_, AppState>,
	command: serde_json::Value,
) -> Result<serde_json::Value, String> {
	let result = agent_browser_request(&app, &state, command)?;
	if let Some(observation) = result.get("observation") {
		app.emit("octavius://browser-event", observation)
			.map_err(|error| error.to_string())?;
	}
	// The authoritative view snapshot after every command: tabs, active tab,
	// URL and title with a sequence number, so the panel renders from a
	// compact state stream instead of waiting for a full perception to learn
	// where the browser is. Announcing never fails the command it follows.
	emit_browser_host_state(&app, &state);
	Ok(result)
}

/// Perceive the page and return the typed `PageModel` (C27).
///
/// Separate from `octavius_browser_command` because it returns a **typed** value
/// rather than `serde_json::Value`. Like every other Agent X entry point it
/// goes through `agent_browser_request` (embedded only): the internal
```

[host.rs:59–78](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L59-L78)

```rust
#[tauri::command]
pub(crate) async fn octavius_browser_host_set_bounds(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<browser::region::RegionPlan, String> {
    use tauri::Manager as _;
    let scale = app
        .get_webview_window("main")
        .and_then(|window| window.scale_factor().ok())
        .unwrap_or(1.0);
    let rect = browser::region::CssRect::new(x, y, width, height);
    state.browser_host.set_region(&app, rect, scale)
}

#[tauri::command]
pub(crate) async fn octavius_browser_host_set_surface(
```

The worker path in section 15 uses browser message transfer, with its own init, batch, cancel and disposal messages. It does not establish a native connection. Other UI-only operations have no frontend/backend transport to classify.

## 22. Gesture batches and history

A gesture begins and ends a local batch and requests the matching native batch. The client tracks pending calls and reconciles a failure once the gesture has closed and pending work has settled. Undo and redo return booleans; the history-state call maps native snake-case fields to UI names. These calls are control operations. Intermediate slider values can be coalesced by the mailbox.

[native-gesture-batch.ts:70–103](../../apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts#L70-L103)

```typescript
export function createGestureBatch(
	deps: GestureBatchDeps = defaultDeps,
): GestureBatch {
	let open = false;
	let pending = 0;
	let failure: { error: unknown } | undefined;
	const reconcileIfClosed = (): void => {
		if (open || pending !== 0 || !failure) return;
		const { error } = failure;
		failure = undefined;
		try {
			void Promise.resolve(deps.reconcileNative?.(error)).catch(console.error);
		} catch (reconcileError) {
			console.error("[gesture] native reconciliation failed", reconcileError);
		}
	};
	const fireNative = (call: () => Promise<unknown>): void => {
		if (!deps.isShell()) return;
		pending += 1;
		let operation: Promise<unknown>;
		try {
			operation = call();
		} catch (error) {
			operation = Promise.reject(error);
		}
		void operation.catch((error: unknown) => {
			failure ??= { error };
		}).finally(() => {
			pending -= 1;
			reconcileIfClosed();
		});
	};
	return {
		begin: () => {
```

[native-history-client.ts:64–83](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L64-L83)

```typescript
export function createNativeHistoryClient(invoke: NativeInvoke): NativeHistoryClient {
	const settle = <T>(pending: Promise<T> | null): Promise<T | null> =>
		pending ?? Promise.resolve(null);

	return {
		undo: () => settle(invoke<boolean>("octavius_undo")),

		redo: () => settle(invoke<boolean>("octavius_redo")),

		undoRedoState: async () => {
			const state = await settle(
				invoke<NativeUndoRedoState>("octavius_undo_redo_state"),
			);
			if (!state) return null;
			return { canUndo: state.can_undo, canRedo: state.can_redo };
		},

		storeRevision: () => settle(invoke<number>("octavius_store_revision")),
	};
}
```

## 23. Audio analysis and lab

Analysis sends a native path and optional options to a native command and returns a report. The lab separates processing from applying an asset. Apply can carry an expected project epoch. These operations can be expensive and should be evaluated separately from audio transport latency. A null result outside the native shell is handled by the client.

[native-audio-analysis-client.ts:176–188](../../apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts#L176-L188)

```typescript
export function createNativeAudioAnalysisClient(
	invoke: NativeInvoke,
): NativeAudioAnalysisClient {
	return {
		analyze: (nativePath: string, options?: AnalysisOptions | null) => {
			const pending = invoke<AudioAnalysisReport>("octavius_audio_analyze", {
				nativePath,
				...(options ? { options } : {}),
			});
			return pending ?? Promise.resolve(null);
		},
	};
}
```

[native-audio-lab-client.ts:96–122](../../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L96-L122)

```typescript
export function createNativeAudioLabClient(
	invoke: NativeInvoke,
): NativeAudioLabClient {
	return {
		process: (args) => {
			const pending = invoke<AudioLabProcessReport>(
				"octavius_audio_lab_process",
				{
					nativePath: args.nativePath,
					...(args.inMs != null ? { inMs: args.inMs } : {}),
					...(args.outMs != null ? { outMs: args.outMs } : {}),
					fxState: args.state,
				},
			);
			return pending ?? Promise.resolve(null);
		},
		apply: (args) => {
			const pending = invoke<NativeImportResult & { asset?: MediaAsset | null }>("octavius_audio_lab_apply", {
				nativePath: args.nativePath,
				...(args.inMs != null ? { inMs: args.inMs } : {}),
				...(args.outMs != null ? { outMs: args.outMs } : {}),
				fxState: args.state,
				...(args.displayName ? { displayName: args.displayName } : {}),
				...(args.expectedEpoch ? { expectedEpoch: args.expectedEpoch } : {}),
			});
			return pending ?? Promise.resolve(null);
		},
```

Audio output device listing and selection also use commands. Device availability and actual playback require the operating system and hardware.

[native-audio-output.ts:6–26](../../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L6-L26)

```typescript
	selected: boolean;
}

export async function listAudioOutputDevices(): Promise<AudioOutputDeviceView[]> {
	const pending = invokeNative<AudioOutputDeviceView[]>("octavius_audio_output_devices");
	if (!pending) return [];
	try {
		return await pending;
	} catch (error) {
		console.warn("Audio output enumeration unavailable", error);
		return [];
	}
}

export async function selectAudioOutputDevice(
	name: string | null,
): Promise<AudioOutputDeviceView[]> {
	const pending = invokeNative<AudioOutputDeviceView[]>("octavius_audio_output_set", { name });
	if (!pending) throw new Error("Audio output selection requires the native shell");
	return pending;
}
```

## 24. Preview cache and diagnostic readback

Preview rendering has separate enable, generate, cancel, status and clear requests. Generation returns a job ID. This cache job is distinct from the continuous program frame channel. Diagnostic readback requests a frame or a diagnostic snapshot; it should be assessed separately from the streaming hot path. Readback and cache behavior under load have not been measured here.

[native-preview-render-client.ts:103–130](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L103-L130)

```typescript
export function createNativePreviewRenderClient(
	invoke: NativeInvoke,
): NativePreviewRenderClient {
	const settle = <T>(pending: Promise<T> | null): Promise<T | null> =>
		pending ?? Promise.resolve(null);

	return {
		setEnabled: (enabled: boolean) =>
			settle(
				invoke<null>("octavius_preview_render_set_enabled", { enabled }),
			),
		generate: (fromMs?: number, toMs?: number, tier?: NativePreviewRenderTier) =>
			settle(
				invoke<string>("octavius_preview_render_generate", {
					fromMs,
					toMs,
					tier,
				}),
			),
		cancel: (jobId?: string) =>
			settle(invoke<null>("octavius_preview_render_cancel", { jobId })),
		status: () =>
			settle(
				invoke<NativePreviewRenderStatus>("octavius_preview_render_status"),
			),
		clear: () => settle(invoke<null>("octavius_preview_render_clear")),
	};
}
```

[native-readback-client.ts:166–185](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L166-L185)

```typescript
export function createNativeReadbackClient(
	invoke: NativeInvoke,
): NativeReadbackClient {
	const settle = <T>(pending: Promise<T> | null): Promise<T | null> =>
		pending ?? Promise.resolve(null);

	return {
		readPreviewFrame: () =>
			settle(invoke<NativePreviewReadback>("octavius_preview_readback")),
		readPreviewDiagnostics: () =>
			settle(invoke<NativePreviewDiagnostics>("octavius_preview_diagnostics")),
		readAudioDiagnostics: () =>
			settle(invoke<AudioSourceReport[]>("octavius_audio_diagnose")),
		setDecodeDiagnosis: (enabled: boolean) =>
			settle(invoke<void>("octavius_preview_decode_diagnosis", { enabled })).then(
				() => undefined,
			),
		readPreviewDiag: () =>
			settle(invoke<PreviewDiagSnapshot>("octavius_preview_diag")),
	};
```

## 25. What changed and what remains open

The following changes are recorded in the correction pass. The surrounding architecture and other working-tree changes predate that pass or have no established attribution here.

| Boundary | Earlier failure mode | Current logic |
|---|---|---|
| Export events | Completion could arrive before a listener or job ID was ready. | Wait for listener registration, filter by job ID and recover status by polling. Unknown records surface an error. |
| Export worker | A worker could finish after the watchdog marked failure. | Prevent late artifact registration and remove cancelled queued requests. |
| Preview | A receipt could release accounting for a different attachment or sequence. | Match the exact context and sequence; retain retired accounting until the matching receipt. Retry receipts a bounded number of times. |
| Audio | Stale or absent sessions could appear to accept playback. | Fence ownership by project and audio revision, invalidate on replacement and return explicit session outcomes. |
| Ingest | A finish timeout could hide an already committed import. | Query process-local finish status and avoid aborting an uncertain finish. Check cumulative chunk counts. |
| Captions | Progress could be attributed to another generation job. | Carry the job ID through progress, result and cancellation; check switch generation before dispatch. |
| Clipping | Duplicate admission, failed launch or late publication could leave inconsistent jobs. | Reserve atomically, record failure and fence publication against cancellation and project replacement. |
| AI | A disconnected receiver could leave the upstream stream running. | Signal cancellation on send failure and clean up the stream registration. |
| Voice | An absent endpoint could be called. | Report the unconfigured operation directly. |
| Telemetry | Rejected events could be counted as sent. | Validate receipt totals and count accepted and rejected events separately. |
| Desktop export route | The legacy loopback route lacked an established packaged listener. | Select the Tauri route in the desktop shell. |

The correction pass strengthened listener readiness, exact frame acknowledgements, session ownership, ingest finish recovery, caption and clipping job ownership, AI disconnect handling and telemetry accounting. It also selected native IPC for desktop export and exposed unavailable voice generation. See the [correction record](CONNECTION_CORRECTIONS.md) for the specific changed symbols.

The preceding focused checks reported 49 Node tests passing and no diagnostics in selected TypeScript files. Rust syntax was parsed with rustfmt. Native compilation, Rust tests, packaged execution and hardware behavior remain unverified. These checks do not establish release readiness.

| Priority | Verification needed | Reason |
|---|---|---|
| 1 | Compile native code and run focused frame-accounting tests | Rust type and platform integration remain unverified. |
| 2 | Switch projects during editing, audio preparation, ingest finish and clipping | Confirm stale work cannot publish into the replacement project. |
| 3 | Exercise source and program preview together under delayed/lost acknowledgements | Confirm recovery, bounded memory and visible output. |
| 4 | Seek, pause, resume and reach playback end with real audio hardware | Verify clock alignment and actual device output. |
| 5 | Cancel export and AI streams around completion or disconnect | Verify terminal state, cleanup and upstream cancellation. |
| 6 | Check packaged CSP, browser services, worker models and native surface fallback | Reachability depends on deployment and platform. |

## Evidence limits

The command index is a static inventory. Dynamic references and indirect call chains can be missed. Some commands are registered for optional features or compatibility. No throughput, latency, memory peak or physical presentation measurement is asserted. The report distinguishes source behavior from runtime results.

