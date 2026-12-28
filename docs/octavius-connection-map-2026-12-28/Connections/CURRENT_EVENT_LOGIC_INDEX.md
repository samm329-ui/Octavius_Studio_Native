# Current event logic index

Literal event names found in native and UI source. A reference may be a constant, emitter, listener or other use. The excerpts are representative; check the linked locations for direction and lifecycle. Dynamically assembled event names may be absent.

21 distinct event names. Events are notifications unless the specific protocol supplies a separate acknowledgement. See the [flow report](CURRENT_FRONTEND_BACKEND_CONNECTION_LOGIC.md).

## `octavius://browser-download`

Native reference

[types.rs:29–34](../../apps/desktop/src-tauri/src/browser/runtime/types.rs#L29-L34)

```rust
    });
    eprintln!("DL_EMIT phase={phase} id={}", record.id);
    let _ = app.emit("octavius://browser-download", payload);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
```

All files with this literal

[types.rs:31](../../apps/desktop/src-tauri/src/browser/runtime/types.rs#L31), [win32_e2e.rs:618](../../apps/desktop/src-tauri/src/commands/browser_cmd/win32_e2e.rs#L618)

Ui literal not found.

## `octavius://browser-event`

Native reference

[control.rs:87–92](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L87-L92)

```rust
    state.browser_host.reset_cancel();
    if let Some(observation) = &status.observation {
        app.emit("octavius://browser-event", observation)
            .map_err(|error| error.to_string())?;
    }
    // The panel may have hydrated `running = false` seconds ago and be
```

All files with this literal

[control.rs:89](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L89), [research_session.rs:197](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L197)

Ui reference

[browser-agent-client.ts:1014–1019](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1014-L1019)

```typescript
	listen: (handler: (payload: BrowserObservation) => void) =>
		listenNativeEvent<BrowserWireObservation>(
			"octavius://browser-event",
			(payload) => handler(observation(payload)),
		),

```

All files with this literal

[browser-agent-client.ts:1016](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1016)

## `octavius://browser-host-state`

Native reference

[lifecycle.rs:620–625](../../apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs#L620-L625)

```rust
        );
        let _ = app.emit(
            "octavius://browser-host-state",
            session_info(&host, &app),
        );
        return;
```

All files with this literal

[lifecycle.rs:622](../../apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs#L622), [policy.rs:286](../../apps/desktop/src-tauri/src/browser/runtime/policy.rs#L286), [events_sync.rs:552](../../apps/desktop/src-tauri/src/browser/host/imp/windows_imp/events_sync.rs#L552), [host.rs:22](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L22)

Ui reference

[browser-agent-client.ts:1031–1036](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1031-L1036)

```typescript
	listenHostState: (handler: (payload: EmbeddedSession) => void) =>
		listenNativeEvent<EmbeddedSession>(
			"octavius://browser-host-state",
			(payload) => handler(payload),
		),

```

All files with this literal

[browser-agent-client.ts:1033](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1033)

## `octavius://browser-model`

Native reference

[control.rs:197–202](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L197-L202)

```rust
            format!("PERCEPTION_FAILED: the page model could not be read: {error}")
        })?;
    app.emit("octavius://browser-model", &parsed)
        .map_err(|error| error.to_string())?;
    Ok(parsed)
}
```

All files with this literal

[control.rs:199](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L199)

Ui literal not found.

## `octavius://browser-tab-event`

Native reference

[lifecycle.rs:583–588](../../apps/desktop/src-tauri/src/browser/host/imp/windows_imp/lifecycle.rs#L583-L588)

```rust
        );
        let _ = app.emit(
            "octavius://browser-tab-event",
            TabCreateEvent {
                kind: TabCreateKind::CreateFailed,
                tab: None,
```

All files with this literal

[lifecycle.rs:585](../../apps/desktop/src-tauri/src/browser/host/imp/windows_imp/lifecycle.rs#L585)

Ui reference

[browser-agent-client.ts:1046–1051](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1046-L1051)

```typescript
	listenTabEvents: (handler: (payload: TabCreateEvent) => void) =>
		listenNativeEvent<TabCreateEvent>(
			"octavius://browser-tab-event",
			(payload) => handler(payload),
		),

```

All files with this literal

[browser-agent-client.ts:1048](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1048)

## `octavius://captions-model-event`

Native reference

[captions.rs:57–62](../../apps/desktop/src-tauri/src/commands/captions.rs#L57-L62)

```rust
}

const MODEL_EVENT: &str = "octavius://captions-model-event";
const PROGRESS_EVENT: &str = "octavius://captions-progress";

use super::captions_dto::{
```

All files with this literal

[captions.rs:59](../../apps/desktop/src-tauri/src/commands/captions.rs#L59)

Ui reference

[native-captions-client.ts:165–170](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L165-L170)

```typescript
	handler: (event: CaptionModelEvent) => void,
): (() => void) | null {
	return listenNativeEvent<CaptionModelEvent>("octavius://captions-model-event", handler);
}

export function listenCaptionProgress(
```

All files with this literal

[native-captions-client.ts:167](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L167)

## `octavius://captions-progress`

Native reference

[captions.rs:58–63](../../apps/desktop/src-tauri/src/commands/captions.rs#L58-L63)

```rust

const MODEL_EVENT: &str = "octavius://captions-model-event";
const PROGRESS_EVENT: &str = "octavius://captions-progress";

use super::captions_dto::{
    parse_profile, parse_role, err, Capabilities, CaptionLayerDto, CaptionWordDto, GenerateProgress,
```

All files with this literal

[captions.rs:60](../../apps/desktop/src-tauri/src/commands/captions.rs#L60)

Ui reference

[native-captions-client.ts:171–176](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L171-L176)

```typescript
	handler: (event: CaptionProgressEvent) => void,
): (() => void) | null {
	return listenNativeEvent<CaptionProgressEvent>("octavius://captions-progress", handler);
}

/** True when the model set for a profile is verified and ready for inference. */
```

All files with this literal

[native-captions-client.ts:173](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L173)

## `octavius://clipping-done`

Native reference

[clipping.rs:20–25](../../apps/desktop/src-tauri/src/commands/clipping.rs#L20-L25)

```rust
use crate::AppState;

const DONE_EVENT: &str = "octavius://clipping-done";

#[derive(Clone, Debug)]
pub struct JobState {
```

All files with this literal

[clipping.rs:22](../../apps/desktop/src-tauri/src/commands/clipping.rs#L22)

Ui reference

[native-clipping-client.ts:12–17](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L12-L17)

```typescript

export const CLIPPING_PROGRESS_EVENT = "octavius://clipping-progress";
export const CLIPPING_DONE_EVENT = "octavius://clipping-done";

export interface ClippingProgressDto {
  job_id: string;
```

All files with this literal

[native-clipping-client.ts:14](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L14)

## `octavius://clipping-progress`

Native reference

[clipping_worker.rs:21–26](../../apps/desktop/src-tauri/src/commands/clipping_worker.rs#L21-L26)

```rust
use crate::AppState;

pub(crate) const PROGRESS_EVENT: &str = "octavius://clipping-progress";

struct CleanupDirectory(std::path::PathBuf);

```

All files with this literal

[clipping_worker.rs:23](../../apps/desktop/src-tauri/src/commands/clipping_worker.rs#L23)

Ui reference

[native-clipping-client.ts:11–16](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L11-L16)

```typescript
import { listenNativeEvent } from "./native-event-bridge";

export const CLIPPING_PROGRESS_EVENT = "octavius://clipping-progress";
export const CLIPPING_DONE_EVENT = "octavius://clipping-done";

export interface ClippingProgressDto {
```

All files with this literal

[native-clipping-client.ts:13](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L13)

## `octavius://export-done`

Native reference

[export.rs:1468–1473](../../apps/desktop/src-tauri/src/commands/export.rs#L1468-L1473)

```rust
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            let _ = app.emit("octavius://export-done", done);
        }
    });
}
```

All files with this literal

[export.rs:1470](../../apps/desktop/src-tauri/src/commands/export.rs#L1470), [export_watchdog.rs:110](../../apps/desktop/src-tauri/src/commands/export_watchdog.rs#L110)

Ui reference

[use-export-workspace.ts:161–166](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L161-L166)

```typescript
      void refreshJobs();
    });
    const undone = listenNativeEvent<ExportDoneWire>("octavius://export-done", () => {
      void refreshJobs();
    });
    const untick = listenNativeEvent<PlaybackTick>("octavius://playback-tick", (payload) => {
```

All files with this literal

[use-export-workspace.ts:163](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L163), [tauri-export-adapter.ts:156](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L156)

## `octavius://export-progress`

Native reference

[export.rs:842–847](../../apps/desktop/src-tauri/src/commands/export.rs#L842-L847)

```rust
        };
        let _ = self.app.emit(
            "octavius://export-progress",
            ExportProgress {
                job_id: self.job_id.clone(),
                name: self.job_name.clone(),
```

All files with this literal

[export.rs:844](../../apps/desktop/src-tauri/src/commands/export.rs#L844), [export_watchdog.rs:136](../../apps/desktop/src-tauri/src/commands/export_watchdog.rs#L136)

Ui reference

[use-export-workspace.ts:157–162](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L157-L162)

```typescript
    });
    void refreshJobs();
    const unprogress = listenNativeEvent<ExportProgressWire>("octavius://export-progress", (payload) => {
      metaRef.current = mergeProgress(metaRef.current, payload, configRef.current);
      void refreshJobs();
    });
```

All files with this literal

[use-export-workspace.ts:159](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L159), [tauri-export-adapter.ts:143](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L143)

## `octavius://mask-track-progress`

Native reference

[dispatch.rs:387–392](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L387-L392)

```rust
        let mut on_progress = |done: usize, total: usize| {
            let _ = app.emit(
                "octavius://mask-track-progress",
                serde_json::json!({ "requestId": emit_request_id, "done": done, "total": total }),
            );
        };
```

All files with this literal

[dispatch.rs:389](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L389), [mask_intel.rs:620](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L620)

Ui reference

[mask-tracking-run.ts:320–325](../../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts#L320-L325)

```typescript
	const unlisten = onProgress
		? listenNativeEvent<{ requestId?: string; done: number; total: number }>(
				"octavius://mask-track-progress",
				(p) => {
					if (p && p.requestId === reqId) {
						onProgress({ done: p.done, total: p.total, direction });
```

All files with this literal

[native-mask-tracking-client.ts:27](../../apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts#L27), [mask-tracking-run.ts:322](../../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts#L322)

## `octavius://mds-state`

Native reference

[mds.rs:315–320](../../apps/desktop/src-tauri/src/mds.rs#L315-L320)

```rust
    use tauri::Emitter;
    let _ = app.emit(
        "octavius://mds-state",
        serde_json::json!({
            "phase": status.get("phase").cloned().unwrap_or(serde_json::Value::Null),
            "active": status.get("active").cloned().unwrap_or(serde_json::Value::Bool(false)),
```

All files with this literal

[mds.rs:317](../../apps/desktop/src-tauri/src/mds.rs#L317)

Ui literal not found.

## `octavius://playback-anchor`

Native reference

[playback_clock.rs:721–726](../../apps/desktop/src-tauri/src/playback_clock.rs#L721-L726)

```rust
                loop_out_ms: anchor_t.loop_out_ms.min(upper.max(0.0)),
            };
            let _ = app.emit("octavius://playback-anchor", anchor);
        }

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 5. Apply pause-at-end flip into the engine ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
```

All files with this literal

[playback_clock.rs:723](../../apps/desktop/src-tauri/src/playback_clock.rs#L723)

Ui reference

[native-transport.ts:52–57](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L52-L57)

```typescript
 * playback-tick event. See `native-playhead-anchor.ts`.
 */
export const NATIVE_PLAYBACK_ANCHOR_EVENT = "octavius://playback-anchor";

/**
 * Mirror of `octavius_app`'s serialized `PlaybackTransport`.
```

All files with this literal

[native-transport.ts:54](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L54)

## `octavius://playback-ended`

Native reference

[playback_clock.rs:746–751](../../apps/desktop/src-tauri/src/playback_clock.rs#L746-L751)

```rust
            let ended = state.playback.lock().transport;
            let _ = app.emit(
                "octavius://playback-ended",
                PlaybackEnded {
                    sequence: ended.sequence,
                    playhead_ms: upper.max(0.0),
```

All files with this literal

[playback_clock.rs:748](../../apps/desktop/src-tauri/src/playback_clock.rs#L748)

Ui literal not found.

## `octavius://playback-tick`

Native reference

[playback_clock.rs:787–792](../../apps/desktop/src-tauri/src/playback_clock.rs#L787-L792)

```rust
        };
        if emit_tick {
            let _ = app.emit("octavius://playback-tick", PlaybackTransport::from(t));
        }
    }
}
```

All files with this literal

[playback_clock.rs:789](../../apps/desktop/src-tauri/src/playback_clock.rs#L789)

Ui reference

[use-export-workspace.ts:164–169](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L164-L169)

```typescript
      void refreshJobs();
    });
    const untick = listenNativeEvent<PlaybackTick>("octavius://playback-tick", (payload) => {
      if (typeof payload.playhead_ms === "number") setCurrentTimeMs(payload.playhead_ms);
      if (typeof payload.playing === "boolean") setPlaying(payload.playing);
    });
```

All files with this literal

[use-export-workspace.ts:166](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L166), [native-transport.ts:46](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L46)

## `octavius://preview-frame`

Native literal not found.

Ui reference

[native-preview.ts:130–135](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L130-L135)

```typescript
 * once; the string literal is also what the bridge-wiring gate allow-lists.
 */
export const NATIVE_PREVIEW_FRAME_EVENT = "octavius://preview-frame";

/**
 * The paintable part of a native frame.
```

All files with this literal

[native-preview.ts:132](../../apps/editor-ui/src/features/editor/player/native-preview.ts#L132)

## `octavius://preview-render-status`

Native reference

[status.rs:18–23](../../apps/desktop/src-tauri/src/preview_render/status.rs#L18-L23)

```rust

/// The event name. Also an allowlist key in `verify/bridge-wiring-allowlist.json`.
pub const STATUS_EVENT: &str = "octavius://preview-render-status";

/// One chunk's status as the UI sees it. Geometry-agnostic: the UI maps
/// `start_frame..end_frame` onto its own ruler with `pixelsPerMs`.
```

All files with this literal

[status.rs:20](../../apps/desktop/src-tauri/src/preview_render/status.rs#L20)

Ui reference

[native-preview-render-client.ts:36–41](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L36-L41)

```typescript
/** The coalesced status stream emitted by `status.rs`. */
export const NATIVE_PREVIEW_RENDER_STATUS_EVENT =
	"octavius://preview-render-status";

/** Wire states the UI colors from. Terminal states bypass the throttle. */
export type NativePreviewRenderSegmentState =
```

All files with this literal

[native-preview-render-client.ts:38](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L38)

## `octavius://preview-surface-state`

Native reference

[mod.rs:26–31](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L26-L31)

```rust

pub(crate) const SURFACE_ENV: &str = "OCTAVIUS_NATIVE_PREVIEW_SURFACE";
pub(crate) const STATE_EVENT: &str = "octavius://preview-surface-state";
/// One retry per second after a recoverable presenter loss. This is slow
/// enough not to spin while the GPU device is rebuilding, and fast enough that
/// the direct surface resumes without a restart once a new device exists.
```

All files with this literal

[mod.rs:28](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L28)

Ui reference

[native-preview-surface-host.ts:27–32](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L27-L32)

```typescript

const OFF: NativeSurfaceStatus = { optedIn: false, active: false, detail: null };
const STATE_EVENT = "octavius://preview-surface-state";

let current: NativeSurfaceStatus = OFF;
let started = false;
```

All files with this literal

[native-preview-surface-host.ts:29](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L29)

## `octavius://project-changed`

Native reference

[models.rs:250–255](../../apps/desktop/src-tauri/src/models.rs#L250-L255)

```rust
) {
    let _ = app.emit(
        "octavius://project-changed",
        ProjectChanged {
            revision,
            changed,
```

All files with this literal

[models.rs:252](../../apps/desktop/src-tauri/src/models.rs#L252)

Ui reference

[native-revision-mirror.ts:156–161](../../apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts#L156-L161)

```typescript
	deps: RevisionMirrorDeps = defaultDeps,
): UnlistenFn | null {
	return deps.listen("octavius://project-changed", (payload) => {
		if (!payload || typeof payload.revision !== "number") return;
		if (payload.revision <= lastSeenRevision) return;
		lastSeenRevision = payload.revision;
```

All files with this literal

[native-revision-mirror.ts:158](../../apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts#L158)

## `octavius://vcs-changed`

Native reference

[vcs.rs:230–235](../../apps/desktop/src-tauri/src/commands/vcs.rs#L230-L235)

```rust

    // 6. Broadcast VCS change to UI
    let _ = app.emit("octavius://vcs-changed", ());

    Ok(SaveVersionResponse {
        commit_id: res.commit_id,
```

All files with this literal

[vcs.rs:232](../../apps/desktop/src-tauri/src/commands/vcs.rs#L232)

Ui reference

[native-vcs-client.ts:10–15](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L10-L15)

```typescript
// Setup event bridge between Tauri native shell and web DOM
if (typeof window !== "undefined") {
  listenNativeEvent("octavius://vcs-changed", () => {
    window.dispatchEvent(new CustomEvent("octavius-vcs-changed"));
  });
}
```

All files with this literal

[native-vcs-client.ts:12](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L12)
