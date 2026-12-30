# Timeline IPC contracts

This reference lists the main desktop boundaries used by Timeline workflows. The [integration reference](TIMELINE_INTEGRATION_REFERENCE.md) maps these contracts to the connected panels. Browser builds may use local implementations or return an unavailable result.

## Project edits

| Command | Caller and payload | Response and consequence |
|---|---|---|
| `octavius_dispatch_fenced` | B/native-content-driver.ts sends transaction ID, expected fence and one editor command | D/dispatch.rs validates and dispatches under the store lock. The receipt and new fence determine acceptance. |
| `octavius_dispatch_batch_fenced` | B/native-content-driver.ts sends transaction ID, expected fence and ordered commands | D/dispatch.rs parses the batch before A/dispatch_fenced.rs applies it. A declined command rolls back the batch. A committed revision emits a project-change event. |
| `octavius_dispatch` | Content router legacy dispatch path sends an editor command | Returns whether the reducer applied it. The fenced route adds identity and receipt handling. |
| `octavius_project_envelope` | Projection reconciliation and content router request authoritative project and fence | The store returns a snapshot under one lock. The frontend checks generation and active drafts before applying it. |
| `octavius_store_fence` | Content router requests current store fence | Gesture commits compare the fence to the revision used to build the draft. |
| `octavius_transaction_status` | Content router queries a transaction ID, with optional expected fence and commands | Resolves an uncertain outcome where a retained receipt exists. A missing receipt does not prove that a command was never applied. |
| `octavius_batch_begin`, `octavius_batch_end`, `octavius_batch_cancel` | Compatibility batch path | Group history or restore on cancellation. Fenced batches are preferred for owned gestures. |
| `octavius_track_forward_selection` | E/track-forward-selection.ts sends anchor, origin time and all-tracks flag | Returns clip IDs. The caller checks that its selection request and project remain current. |
| `octavius_clipboard_copy`, `octavius_clipboard_paste` | Timeline sends selected IDs or paste playhead | Native clipboard owns its copy. Paste reads back project state. A lost response can leave the outcome uncertain. |

The native event `octavius://project-changed` carries revision and changed-slice information. B/native-revision-mirror.ts ignores older revisions and refreshes dependent state. Rejected batches may emit no event. Projection recovery therefore reads the project explicitly.

## Time and audio

| Command or event | Caller and payload | Response and consequence |
|---|---|---|
| `octavius_playback_play`, `pause`, `stop` | V/native-transport-driver.ts uses the corresponding full `octavius_playback_*` commands | Returns native transport state. The driver handles unavailable or failed requests. |
| `octavius_playback_seek`, `octavius_playback_step_frame` | Driver sends time or frame direction | Native transport returns the resulting position. Timeline and monitor consume clock updates. |
| `octavius_playback_set_rate`, `octavius_playback_set_loop` | Driver sends rate or loop bounds | Native transport owns the resulting playback configuration. |
| `octavius_playback_get_transport`, `octavius_playback_sync_from_store` | Driver reads or synchronizes transport state | Used at synchronization boundaries. Source Monitor transport has a separate owner. |
| `octavius://playback-tick`, `octavius://playback-anchor` | Native transport → frontend | V/native-transport.ts receives clock snapshots. Display components derive playhead presentation from the native clock. |
| `octavius_audio_session_create`, `play`, `pause`, `seek`, `dispose` | B/native-audio-transport.ts and V/native-audio-driver.ts use the corresponding full `octavius_audio_session_*` commands | Session creation installs the audio plan and returns a token. Transport-follow mode can let native transport drive the session. |
| `octavius_audio_session_set_effect_param`, `set_clip_volume`, `set_clip_pan`, `set_clip_keyframes`, `set_track_effect_param` | B/audio-param-sync.ts and native-audio-transport.ts send target IDs, values and session token | D/audio.rs validates the installed owner at application time. The frontend rejects superseded callbacks. |
| `octavius_audio_waveform_bytes`, `octavius_audio_waveform_peaks`, `octavius_audio_waveform_prepare` | B/native-waveform-client.ts requests source data or peaks | Used for visualizations. Cached data and pending requests can be reused. Availability does not establish audio output. |

## Rendering and export

| Command or event | Caller and payload | Response and consequence |
|---|---|---|
| `octavius_preview_surface_attach`, `set_bounds`, `set_visible`, `detach`, `status` | V/native-preview-surface-host.ts uses the corresponding full `octavius_preview_surface_*` commands | Native surface attachment, bounds and visibility control presentation. `octavius://preview-surface-state` reports status. |
| `octavius_preview_render_generate`, `cancel`, `status`, `clear`, `set_enabled` | B/native-preview-render-client.ts uses the corresponding full `octavius_preview_render_*` commands | Controls cache jobs. `octavius://preview-render-status` reports progress and availability. |
| `octavius_export_start`, `octavius_export_status`, `octavius_export_cancel` | render/tauri-export-adapter.ts submits settings and a project snapshot, checks job status or requests cancellation | `octavius://export-progress` and `octavius://export-done` report job results. Export output requires separate frame and audio comparison. |

## Failure and ordering

1. A local draft may appear before the native result arrives.
2. A fenced batch compares the expected project fence under the native store lock.
3. A declined batch preserves the canonical project. The frontend requests reconciliation after active drafts settle.
4. A project read that races a new draft or project switch is discarded. A fresh read is requested when appropriate.
5. A timeout or lost response can be ambiguous. The router queries transaction status before deciding whether the batch committed. Inspect the authoritative project before retrying an uncertain destructive edit.

The native store rollback test and simulated frontend hydration check cover different parts of this sequence. A live desktop round trip remains unverified.
