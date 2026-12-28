//! IPC boundary data transfer objects and view models.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use octavius_playback::TransportState;
use tauri::Emitter;
use octavius_app::dispatch::Store;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Versions {
    pub shell: String,
    pub protocol: String,
    /// Native build profile that produced the running binary (`release` or
    /// `debug`). Performance claims are only comparable within one profile:
    /// a debug build's decode/render timings must never be read as release
    /// performance (see the 15 Oct capture, which measured a debug binary).
    /// Defaulted so older frontends keep parsing.
    #[serde(default = "native_build_profile")]
    pub profile: String,
}

/// Compile-time build profile for [`Versions::profile`].
pub(crate) fn native_build_profile() -> String {
    if cfg!(debug_assertions) {
        "debug".to_string()
    } else {
        "release".to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeResult {
    pub path: String,
    /// Unified with the import taxonomy (`media_ops::kind_for_extension`):
    /// "video" | "image" | "audio". Closes divergence #3 (the media registry
    /// used to report its own `Video/Audio/...` enum, disagreeing with import).
    pub kind: String,
    pub duration_ms: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Real probe values that both Rust layers used to DISCARD (divergence #4).
    /// Surfaced so a future media-panel command is truthful.
    pub fps: Option<f64>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    /// Display rotation in degrees, when the probe detected one.
    pub rotation_deg: Option<f64>,
    /// Variable-frame-rate flag from the probe.
    pub vfr: bool,
    pub hash: Option<String>,
    /// Real on-disk byte size. Without this the UI had no size to show and
    /// rendered a `0B` placeholder for a perfectly good file.
    pub size_bytes: u64,
    /// MIME type derived from the extension (`media_ops::mime_for_extension`).
    /// The browser path fills `contentType` from `File.type`; this is the
    /// native equivalent, so both paths produce a complete upload record.
    pub mime: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeStatus {
    pub connection: String,
    pub compatibility: String,
    pub runtime_version: String,
    pub protocol_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectIo {
    pub path: String,
    pub bytes: usize,
}

/// Result of importing one file (mirrors `media_ops::ImportedAsset`, made
/// serializable for the IPC boundary).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub id: String,
    /// Display name. Equals the stored file's name unless an original filename
    /// was supplied, in which case it is what the user actually picked.
    pub name: String,
    /// The user's original filename, always preserved. Project storage names
    /// files by content hash; this is what the Project panel displays.
    pub source_name: String,
    pub kind: String,
    pub duration_ms: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Real probed frame rate. The TS side needs it to time the clip it is
    /// about to create; without it the editor falls back to a fabricated 30.
    pub fps: Option<f64>,
    /// Display rotation in degrees, when the probe detected one.
    pub rotation_deg: Option<f64>,
    /// Variable-frame-rate flag from the probe.
    pub vfr: bool,
    /// Absolute native path ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the asset's canonical source identity, and what
    /// the timeline clip's `details.src` must carry so the native renderer can
    /// resolve it without a blob/object-URL step.
    pub path: String,
    /// Real on-disk size in bytes.
    pub size_bytes: u64,
    /// MIME type derived from the extension.
    pub mime: String,
    /// Persistent storage identity decided at import (F3 step 2):
    /// `"managed"` (copied into project storage) or `"linked"` (external
    /// large video kept in place). The TS side persists this on the asset
    /// record it registers.
    #[serde(default = "default_storage_mode")]
    pub storage_mode: String,
    /// SHA-256 of the stored bytes for managed imports; `None` for linked
    /// imports (never hashed) and older payloads. Threaded so the TS side
    /// can persist `contentHash` on the registered asset (F3 step 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
}

fn default_storage_mode() -> String {
    "managed".to_string()
}

/// One in-flight blob/OPFS migration upload: bytes staged in a temp file
/// until `octavius_ingest_blob_finish` moves them into project-owned storage.
/// Chunked because a whole video as one IPC payload would balloon the JSON
/// bridge; each chunk arrives base64-encoded (`chunk_base64`).
pub struct BlobUpload {
    pub file_name: String,
    pub tmp_path: PathBuf,
    pub bytes_written: u64,
    pub project_id: String,
    pub project_name: String,
    pub project_epoch: uuid::Uuid,
    pub assets_base: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum BlobFinishStatus {
    Running,
    Completed { result: ImportResult },
    Failed { error: String },
    Unknown,
}

/// Hard cap for a SINGLE BLOB/MIGRATION UPLOAD — a transport and security
/// limit only. A stream larger than this is rejected loudly at the chunk
/// boundary instead of filling the temp disk.
///
/// F3 step 1: this constant no longer decides how a video is stored. That is
/// [`LINKED_VIDEO_MIN_BYTES`], a separate policy knob. Both are 2 GiB today so
/// behaviour is unchanged, but they are independent symbols: moving the
/// transport cap must not silently move the copy/link boundary.
pub const MAX_BLOB_UPLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Minimum size at which an imported VIDEO is LINKED instead of copied into
/// project-owned content-addressed storage. Storage policy only — it has no
/// say in blob upload size.
///
/// F3 step 2: this threshold ONLY decides copy-vs-link at import time.
/// Which external paths receive WebView asset-protocol access on load and
/// hydrate is decided by the persisted per-asset `storage_mode`, never by
/// re-measuring file size.
pub const LINKED_VIDEO_MIN_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Result of `octavius_drop_media`: the committed clip/lane plus the project
/// snapshot, so the UI hydrates in the same round trip. A rejected drop still
/// returns `Ok` with `success: false` and the user-facing `error` (the drop is
/// a *validation* outcome, not an IPC fault).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DropMediaResult {
    pub success: bool,
    pub error: Option<String>,
    pub clip_id: Option<String>,
    pub track_id: Option<String>,
    /// True when the drop materialised a new lane.
    pub created_track: bool,
    pub project: serde_json::Value,
}

/// One row for the Project panel's media list (mirrors `media_ops::MediaRow`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaRowView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub duration: String,
    pub dimensions: String,
    pub path: String,
    /// Human-readable size (`12.4 MB`), empty when unknown.
    pub size: String,
    /// Exact byte size, for a caller that wants the raw number.
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoRedoState {
    pub can_undo: bool,
    pub can_redo: bool,
}

/// Lock 3 sync event (`octavius://project-changed`): published after every
/// applied content mutation with the store's new revision AND the project
/// slices that mutation could touch. Transport-only mirrors never publish.
///
/// `changed` names `Project` fields (e.g. `clips`, `tracks`, `ui`), computed
/// from the command variant alone by `octavius_app::changed_slices`. It is an
/// over-approximation, not a diff: a slice the command did not actually write
/// simply re-reads to an identical value. `["project"]` means "the whole
/// project may differ" (load / undo / redo / batch close / restore). React
/// mirrors may use it to skip re-reading untouched slices; a mirror that
/// ignores `changed` still behaves correctly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectChanged {
    pub revision: u64,
    pub changed: Vec<String>,
    /// Independent audio-plan structure watermark. Continuous parameter
    /// updates advance `revision` but not this field, so the player never
    /// destroys a live session because a slider moved.
    pub audio_revision: u64,
}

/// Read the Lock 3 `(revision, changed)` pair under ONE lock hold, so a
/// caller can emit them together without risking a torn pair.
///
/// Generic over the guard type: the store uses a `parking_lot` mutex, so
/// `Deref<Target = Store>` is the only requirement.
pub(crate) fn revision_and_changed<G>(store: &G) -> (u64, Vec<String>, u64)
where
    G: std::ops::Deref<Target = Store>,
{
    (
        store.revision(),
        store.last_changed(),
        store.audio_revision(),
    )
}

/// Publish one `octavius://project-changed` event. Best-effort by design: a
/// dead webview must not fail the mutation that already applied. Call only
/// after the store lock is released (never hold it over an emit).
///
/// `changed` is read from the store BEFORE the lock is dropped, at the same
/// instant as `revision`, so the pair can never tear (a revision published
/// with a different mutation's slices).
pub(crate) fn emit_project_changed(
    app: &tauri::AppHandle,
    revision: u64,
    changed: Vec<String>,
    audio_revision: u64,
) {
    let _ = app.emit(
        "octavius://project-changed",
        ProjectChanged {
            revision,
            changed,
            audio_revision,
        },
    );
}

/// Serializable mirror of `octavius_playback::TransportState` for the IPC
/// boundary. The React UI reads this to drive its transport UI (play/pause
/// indicator, playhead position, rate, loop marks) without recomputing the
/// clock itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackTransport {
    pub sequence: u64,
    pub playing: bool,
    pub playhead_ms: f64,
    pub playback_rate: f64,
    pub loop_enabled: bool,
    pub loop_in_ms: f64,
    pub loop_out_ms: f64,
}

/// Anchor publication ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â sent on play/seek/scrub transitions (NOT every tick).
///
/// The desktop shell derives the visible playhead from a monotonic-time anchor:
///     current = anchor_playhead_ms + (now - anchor_epoch_ms) * playback_rate
/// where `anchor_epoch_ms` is the wall-clock millisecond at which the anchor
/// was captured on the Rust side. The browser derives its rAF-time playhead
/// from this anchor, so the visible motion is continuous (60-120 Hz from
/// the browser's rAF) regardless of how often Rust emits the playback-tick
/// event (the clock samples at 8 ms but the visible motion stays smooth).
///
/// One event per transition, NOT per tick ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â that is the point.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackAnchor {
    /// Monotonic transition sequence shared with `PlaybackTransport`. The UI
    /// accepts a transition only when its sequence is newer than the last
    /// applied transition.
    pub sequence: u64,
    /// Playhead position at the moment the anchor was captured (ms).
    pub anchor_playhead_ms: f64,
    /// Wall-clock millisecond at the Rust side when the anchor was captured.
    /// The browser can subtract `performance.now()` to get the elapsed.
    pub anchor_epoch_ms: f64,
    /// Playback rate active at the anchor moment (1 = real time).
    pub playback_rate: f64,
    /// True iff the transport is currently playing. The browser uses this
    /// to decide whether to keep advancing from the anchor or freeze it.
    pub playing: bool,
    /// True iff a mark-in/out loop was armed at the anchor moment. The browser
    /// folds its rAF-derived position through the same in/out rule the engine
    /// applies (see `native-playhead-anchor.ts::deriveAnchorPlayheadMs`), so
    /// the visible playhead cannot run past the out point while the transport loops.
    pub loop_enabled: bool,
    /// Loop in-point (ms) at the anchor moment.
    pub loop_in_ms: f64,
    /// Loop out-point (ms) at the anchor moment.
    pub loop_out_ms: f64,
}

impl From<TransportState> for PlaybackTransport {
    fn from(t: TransportState) -> Self {
        Self {
            sequence: t.sequence,
            playing: t.playing,
            playhead_ms: t.playhead_ms,
            playback_rate: t.playback_rate,
            loop_enabled: t.loop_enabled,
            loop_in_ms: t.loop_in_ms,
            loop_out_ms: t.loop_out_ms,
        }
    }
}

/// Deterministic end-of-media signal.
///
/// The clock already publishes a final `playback-tick` with `playing=false`,
/// but a coalesced or missed tick must never leave the UI believing playback
/// continues past content end. This event fires exactly on the automatic
/// `playing -> paused-at-end` transition so any surface (Remotion park logic,
/// playhead latch, transport mirror) can reconcile without guessing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackEnded {
    pub sequence: u64,
    pub playhead_ms: f64,
    pub playback_rate: f64,
}

/// Preview-render configuration surfaced to the UI (Phase 9). The native render
/// loop streams frames only while this is enabled AND the transport is playing.
///
/// `enabled` defaults to the Lock 6 policy, NOT to a literal ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â see
/// [`octavius_app::preview_default`]. That policy is currently `NativeOnly`:
/// Phase 5 removed the Remotion player, its composition and the WebM segment
/// cache, so the native renderer is the only one that can paint the Program
/// Monitor and the default is `true`. That records the *removal*, not a parity
/// claim ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the GATE 2 proof is still outstanding (`PROOF_RECORDED = false`).
/// Claiming authority (`NativeAuthoritative`) remains the Lock 6 exit
/// condition and requires a recorded proof run; it is a one-line, reviewed
/// change in `preview_default.rs`, never a silent default change here.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct PreviewConfig {
    pub enabled: bool,
    pub width: u32,
    pub height: u32,
    /// Authoritative working precision for both the live preview context and
    /// the paused one-shot context. Defaulted so an older frontend that omits
    /// the field keeps the RGBA8 fast path instead of silently selecting FP16.
    #[serde(default)]
    pub rendering_profile: ner_protocol::rendering_profile::RenderingProfile,
}

/// Longest edge of a preview frame.
///
/// This is the interactive preview budget for both the streamed loop and a
/// zero-size one-shot `octavius_render_frame` request. It is deliberately
/// independent of [`PreviewConfig::MAX_DIMENSION`] (which bounds an explicit
/// non-zero request). The preview path allocates `w * h * 4` bytes per output
/// frame plus a PNG, so the budgeted size has to stay cheap enough for
/// interactive use.
pub const PREVIEW_LONGEST_EDGE: u32 = 640;

impl PreviewConfig {
    /// Smallest accepted preview edge. Below this the preview conveys nothing
    /// and the per-frame encode cost stops being worth paying.
    pub const MIN_DIMENSION: u32 = 16;
    /// Largest accepted preview edge. 4K is the widest program monitor we
    /// support, and it bounds worst-case allocation at ~33 MB/frame.
    pub const MAX_DIMENSION: u32 = 3840;

    /// Clamp a requested size into the renderable range.
    ///
    /// Applied at the command boundary (I.3): the render loop is then entitled
    /// to trust its config instead of defending against a bad size deep inside a
    /// hot loop. An unbounded size here is a memory hazard, not a cosmetic
    /// issue ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â `width.max(1)` alone would happily accept 100_000ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â100_000.
    pub fn clamp_dimensions(width: u32, height: u32) -> (u32, u32) {
        (
            width.clamp(Self::MIN_DIMENSION, Self::MAX_DIMENSION),
            height.clamp(Self::MIN_DIMENSION, Self::MAX_DIMENSION),
        )
    }

    /// Bytes one rendered frame occupies at this size (RGBA8).
    pub fn frame_bytes(&self) -> usize {
        (self.width as usize) * (self.height as usize) * 4
    }
}

impl Default for PreviewConfig {
    fn default() -> Self {
        // 640x360 is `preview_size_for_canvas` applied to a 16:9 canvas ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the
        // default is the 16:9 case of the general rule, not a separate constant.
        // `enabled` comes from the Lock 6 policy (see `preview_default`), so the
        // migration-vs-authoritative decision has exactly one home.
        Self {
            enabled: octavius_app::preview_default::default_preview_enabled(),
            width: 640,
            height: 360,
            rendering_profile: ner_protocol::rendering_profile::RenderingProfile::default(),
        }
    }
}

/// Pick a streamed-preview size that **follows the sequence canvas aspect**
/// while staying within the streaming budget.
///
/// A fixed 640x360 default letterboxes a 9:16 or 1:1 project, so the program
/// monitor's framing would differ from the export. Deriving the size from the
/// canvas keeps framing identical at every aspect ratio:
///
/// | canvas | preview |
/// |---|---|
/// | 1920x1080 | 640x360 (unchanged default) |
/// | 1080x1920 | 360x640 |
/// | 1080x1080 | 640x640 |
/// | 640x360 | 640x360 (1:1, no upscale) |
///
/// `(0, 0)` means "canvas unknown" and falls back to 16:9.
#[cfg(test)]
pub(crate) fn preview_size_for_canvas(canvas_w: u32, canvas_h: u32) -> (u32, u32) {
    let (cw, ch) = if canvas_w == 0 || canvas_h == 0 {
        (16, 9)
    } else {
        (canvas_w, canvas_h)
    };
    let longest = cw.max(ch);
    let scale = PREVIEW_LONGEST_EDGE as f64 / longest as f64;
    let w = ((cw as f64 * scale).round() as u32).max(PreviewConfig::MIN_DIMENSION);
    let h = ((ch as f64 * scale).round() as u32).max(PreviewConfig::MIN_DIMENSION);
    PreviewConfig::clamp_dimensions(w, h)
}

/// One streamed preview frame: the transport at the moment of render plus the
/// PNG (base64) of the rendered program-monitor frame. The UI paints this
/// directly as `data:image/png;base64,ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â¦`.
///
/// `skipped_sources` names the media clips this frame is MISSING ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â sources the
/// project references that could not be decoded. It is empty in the normal case.
/// It exists because "a native frame was produced" and "the clip you are looking
/// at is in that frame" are different facts, and only the first one is visible
/// from the pixels: with a `blob:`-sourced clip the renderer skips the clip by
/// design, the monitor is black, and the diagnostic surface would otherwise
/// report `native` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a false green inside the tool built to catch false greens.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewFrame {
    pub transport: PlaybackTransport,
    pub width: u32,
    pub height: u32,
    pub png_base64: String,
    /// Identity copied from the ring descriptor so the WebView can correlate
    /// decode/presentation with the exact native render and playback session.
    #[serde(default)]
    pub frame_index: u64,
    #[serde(default)]
    pub transport_sequence: u64,
    #[serde(default)]
    pub ring_sequence: u64,
    #[serde(default)]
    pub generation: u64,
    #[serde(default)]
    pub timestamp_us: i64,
    /// `details.src` of every clip the renderer had to skip. Sorted.
    #[serde(default)]
    pub skipped_sources: Vec<String>,
    /// Snapshot revision the worker rendered from. The on-demand still path
    /// has carried this since the display-path fix; the live stream did not,
    /// so a playback freeze could never attribute its last delivered frame to
    /// a project state. Defaulted so older frontends keep parsing.
    #[serde(default)]
    pub revision: u64,
}

#[cfg(test)]
mod rendering_profile_config_tests {
    use super::*;
    use ner_protocol::rendering_profile::RenderingProfile;

    #[test]
    fn preview_config_defaults_to_rgba8_fast() {
        let cfg = PreviewConfig::default();
        assert_eq!(cfg.rendering_profile, RenderingProfile::Rgba8Fast);
    }

    #[test]
    fn preview_config_profile_roundtrips_and_defaults_when_absent() {
        let cfg = PreviewConfig {
            enabled: true,
            width: 640,
            height: 360,
            rendering_profile: RenderingProfile::Rgba16FloatQuality,
        };
        let json = serde_json::to_value(cfg).unwrap();
        assert_eq!(json["rendering_profile"], "rgba16_float_quality");
        let parsed: PreviewConfig = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(parsed, cfg);

        let mut legacy = json;
        legacy.as_object_mut().unwrap().remove("rendering_profile");
        let parsed: PreviewConfig = serde_json::from_value(legacy).unwrap();
        assert_eq!(parsed.rendering_profile, RenderingProfile::Rgba8Fast);
    }
}

