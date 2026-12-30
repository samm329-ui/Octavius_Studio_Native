# Timeline component inventory

The [integration reference](TIMELINE_INTEGRATION_REFERENCE.md) defines the path prefixes and identifies the connected panels. This inventory describes the principal frontend modules and their dependencies.

| Module | Responsibility and state | Connections and cleanup |
|---|---|---|
| T/timeline.tsx | Composes the Timeline, selection shortcuts, clipboard, seeking and media drop | Connects hooks to engine dispatch, native transport/audio and media placement. Removes listeners on cleanup. |
| T/timeline-geometry-hook.ts | Memoizes track positions, clip lookup, height and time extent | Reads tracks, clips, zoom and segment heights. Feeds track rendering and hit testing. |
| T/timeline-tracks-layer.tsx | Renders tracks and visible clips | Reads geometry, selection and drag state. Scroll and resize listeners schedule viewport measurements and are removed on cleanup. |
| T/items/timeline-clip.tsx | Displays clip geometry, selection and handles | Sends pointer callbacks to interaction and trim hooks. Nested waveform and spectrogram views own their display work. |
| T/timeline-clip-interactions.ts | Handles click selection, razor and drag initiation | Reads linked IDs and active tool. Track-forward queries are fenced against newer selection and project changes. |
| T/clip-selection.ts | Computes modifier selection | Pure selection helpers operate on clip and link IDs. The caller publishes the result. |
| E/track-forward-selection.ts | Resolves forward selection | Uses native query in the shell, with a local fallback. The caller discards stale replies. |
| T/timeline-drag-session.ts | Owns pointer drag draft and finalization | Uses snap and lane resolution, then submits one move/overwrite batch. Escape cancels; release or blur finalizes. |
| T/timeline-drag-manager.ts | Resolves compatible lanes and linked moves | Coordinates track grouping and linked clip movement. The drag session owns commit. |
| E/subsystems/snap-engine.ts | Computes snap targets and magnetic hysteresis | Reads timeline boundaries, zoom and snap settings. Drag owns the live lock and clears it between gestures. |
| T/timeline-trim-handler.ts | Owns edge drag and final trim command | Converts pointer displacement into frame and source time. Escape cancels; native completion requests reconciliation. |
| T/timeline-overwrite.ts | Plans deletion, trim and split commands | Reads overlap geometry, link groups, locks and keyframes. Rejects unsafe plans before returning commands. |
| T/timeline-split-request.ts | Preflights interactive animation splits | Calls E/split-guard.ts before dispatch. Unsupported animations produce a notice. |
| T/timeline-ripple-actions.ts | Owns ripple-delete preview and confirmation | Uses the ripple planner, compares current project references, then awaits the native result. Cancel clears the preview. |
| T/source-insert.ts | Plans insert shifts and transition removals | P/source-monitor/source-edit.ts builds placements, validates patching and submits an owned batch. |
| T/timeline-media-drop.ts | Prepares media placement | Uses new-track-drop-resolver.ts and timeline-drop-helpers.ts for lane validation. Timeline calls placeMediaDrop and handles failures. |
| T/new-track-drop-resolver.ts | Resolves real lane versus new-track band | Shared by hover and drop. Virtual track preview is an overlay managed by track-preview-manager.ts. |
| T/use-transition-resize.ts | Owns transition duration draft | Sends UPDATE_TRANSITION once on release. Escape, blur and unmount cancel. |
| T/ruler.tsx and playhead.tsx | Present time and handle seek gestures | Use native transport and audio drivers. The native clock publishes transport snapshots. |
| T/timeline-ruler-overlay.tsx | Positions ruler overlays | Reads scroll and time state. Marker commands and selection ownership are handled by marker controls. |
| T/timeline-delete-ownership.ts | Arbitrates delete shortcuts | Separates marker deletion from clip and ripple deletion. |
| T/audio-range-gesture.ts | Selects audio ranges | Publishes range state to audio overlays and workspace controls. |
| T/audio-data-loader.ts | Loads and caches audio data | Prefers native path in the shell, shares pending requests and revokes temporary object URLs. Web decode is a fallback. |
| T/items/audio-waveform.tsx and clip-spectrogram.tsx | Draw audio visualizations | Waveform tiles use native peaks where available. Spectrogram computation uses spectrogram-fft.ts. Cache limits and decode costs need measurement. |
| T/clip-clipboard.ts | Holds frontend clipboard clips | Timeline copy also requests native clipboard copy. Native paste and local paste have separate paths. |
| T/timeline-context-menu-manager.tsx | Connects context actions to selected targets | Uses clip-context-menu.tsx and useClipAdoptionActions.tsx. Track locks and clip types determine available actions. |
| T/track-headers/ | Track controls and layout | Dispatches track commands, manages track controls and segment resize. Project track state drives the rows. |
| T/header.tsx | Timeline header controls and caption job entry | Caption job results are checked against job and project identity before a command batch. Caption internals remain separately owned. |
| T/preview-render-bar.tsx | Displays preview cache status | B/native-preview-render-client.ts requests cache status, generation and cancellation. It does not display the program frame. |
| T/timeline-scroll-sync-hook.ts and timeline-follow.ts | Coordinate scrolling and playhead follow | Viewport changes update the visible clip range. Scroll synchronization is local presentation state. |

## Backend and bridge dependencies

| Module | Responsibility |
|---|---|
| B/dispatch-facade.ts | Routes editor commands, groups owned batches and checks project ownership. |
| B/native-content-driver.ts | Sends fenced commands and batches, tracks receipts and queries uncertain outcomes. |
| B/command-mailbox.ts | Orders critical operations and coalesces eligible interactive updates. |
| B/native-projection-transactions.ts | Tracks active drafts and schedules authoritative reconciliation after they settle. |
| B/native-projection-commit.ts | Checks the base fence and submits the final gesture batch. |
| B/native-authority-hydrate.ts | Loads authoritative project content into the frontend and refreshes dependent state. |
| B/native-revision-mirror.ts | Consumes project-change events and tracks revision watermarks. |
| D/dispatch.rs | Validates wire commands, locks the native store and emits change events for committed revisions. |
| A/dispatch_fenced.rs | Owns native transaction receipts, revision fences and atomic batch rollback. |
| R/timeline_ops.rs, reducer/ and ripple_delete/ | Apply or plan native clip, track, overwrite, split and ripple edits. |
