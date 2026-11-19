use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use octavius_core::model::Project;
use super::*;

/// Every distinct `details.src` in the project that a frame provider is needed
/// for. Deduplicated because one source may back many clips.
pub(crate) fn required_sources(project: &Project) -> HashSet<String> {
    project
        .clips
        .values()
        .filter(|clip| needs_frame_provider(&clip.clip_type))
        .filter_map(|clip| clip.details.get("src").and_then(|v| v.as_str()))
        .filter(|src| !src.trim().is_empty())
        .map(|src| src.to_string())
        .collect()
}

/// One source's worth of decoder-cursor allocation: the clips that may share a
/// single cursor, and the opaque id of that cursor.
pub(crate) struct ProviderSlot {
    /// The canonical source the clips reference (asset identity).
    pub(crate) src: String,
    /// Opaque cursor id. Deterministic per `(src, slot index)` and never a
    /// filesystem path — the cursor is opened from `src`, never from this.
    pub(crate) token: String,
    /// The `provider_key` of every clip this cursor answers for.
    pub(crate) keys: Vec<String>,
    /// The ids of the clips in this slot. The project-scoped resolution is
    /// per CLIP (each clip names its own asset), so the slot needs to know
    /// whose media it is about to open.
    pub(crate) clip_ids: Vec<String>,
    /// The first cursor for a source also answers the plain-`src` key, so
    /// lookups that predate the key migration keep resolving.
    pub(crate) primary: bool,
}

/// The clips that need a decoder cursor, expressed as NEUTRAL candidates.
///
/// The CONFLICT RULE itself lives in [`ner_evaluation::cursor_slots`] — one
/// implementation, shared with the export runtime, so the two cannot drift.
/// This function only adapts the shell's project model to it.
fn cursor_candidates(project: &Project) -> Vec<ner_evaluation::cursor_slots::CursorCandidate> {
    project
        .clips
        .values()
        .filter(|clip| needs_frame_provider(&clip.clip_type))
        .filter_map(|clip| {
            let src = clip.details.get("src").and_then(|v| v.as_str())?.trim();
            if src.is_empty() {
                return None;
            }
            Some(ner_evaluation::cursor_slots::CursorCandidate::new(
                src,
                clip.id.clone(),
                clip.display.from,
                clip.display.to,
            ))
        })
        .collect()
}

/// The clip pairs joined by a transition.
///
/// A transition keeps both clips live across the overlap window even when
/// their display ranges only touch, so the two must never share a cursor.
fn transition_pairs(project: &Project) -> Vec<(String, String)> {
    project
        .transitions
        .values()
        .filter_map(|t| {
            t.incoming_clip_id
                .as_deref()
                .map(|incoming| (t.outgoing_clip_id.clone(), incoming.to_string()))
        })
        .collect()
}

/// Decide how many physical decoder cursors each source needs.
///
/// Identity (`provider_key`, one per clip) is separate from allocation: two
/// clips that share a source may share one cursor *unless* they can be live at
/// the same instant and request different positions, or a transition joins
/// them.
///
/// The rule is [`ner_evaluation::cursor_slots::allocate_cursor_slots`] —
/// SHARED with the export runtime, so the desktop preview and the export
/// cannot disagree about which clips may share a cursor. That matters
/// because a disagreement is not a performance difference: it is one preview
/// serving a cursor-shared frame that the export renders correctly.
///
/// Conflict groups are coloured greedily in a deterministic order (`display.from`
/// then `id`), so an unchanged project always yields the same slots and cursors
/// are reused rather than reopened.
pub(crate) fn allocate_provider_slots(project: &Project) -> Vec<ProviderSlot> {
    ner_evaluation::cursor_slots::allocate_cursor_slots(
        &cursor_candidates(project),
        &transition_pairs(project),
    )
    .into_iter()
    .map(|slot| ProviderSlot {
        src: slot.src,
        token: slot.token,
        keys: slot.keys,
        clip_ids: slot.clip_ids,
        primary: slot.primary,
    })
    .collect()
}

/// Public version of `required_sources` for callers that want to compute the
/// snapshot identity without paying the open cost. Used by
/// [`crate::preview_pipeline::build_snapshot`] to derive a render-relevant
/// diff key.
pub fn required_sources_pub(project: &Project) -> Vec<String> {
    let set = required_sources(project);
    let mut v: Vec<String> = set.into_iter().collect();
    v.sort();
    v
}

/// Whether new video sources open as `StreamingVideoProvider` (persistent
/// ffmpeg pipe) instead of `VideoProvider` (per-frame spawn).
///
/// Defaults to ON: the streaming provider falls back to single-frame decode
/// per request on any stream trouble, so it degrades rather than breaks. Set
/// `OCTAVIUS_STREAMING_DECODE=0|false|no|off` to force the legacy path (e.g.
/// for a file the persistent child mishandles).
fn streaming_decode_enabled() -> bool {
    std::env::var("OCTAVIUS_STREAMING_DECODE")
        .map(|v| {
            !matches!(
                v.to_ascii_lowercase().as_str(),
                "0" | "false" | "no" | "off"
            )
        })
        .unwrap_or(true)
}

/// Open a decoder for one source, choosing by the file that `src` names,
/// with a caller-supplied ffmpeg budget.
///
/// The file is ALREADY resolved — and already checked against the active
/// project — by [`resolve_slot_source`]. This function only opens it, and
/// reports a failure as the typed [`AssetResolutionError`]: an open that
/// cannot happen must still say WHICH clip, WHICH file and WHY.
///
/// Only the video arm consumes `timeout` (image opens are local disk decodes
/// with no child process). The video probe is clamped to `timeout`, so this
/// open can never outlive the snapshot's remaining budget.
pub(crate) fn open_provider_with_timeout(
    path: &Path,
    timeout: Duration,
    clip_id: &str,
    decode_config: ner_decoder::PreviewDecodeConfig,
) -> Result<Provider, AssetResolutionError> {
    // The extension decides only WHICH decoder to try first. It is never a
    // permission gate, and there is deliberately no rejection arm: an
    // unrecognised name falls through to the magic-byte sniffer, and whatever
    // that decides is handed to ffmpeg, which probes the content itself. That
    // is what makes every container ffmpeg reads editable here — `ts`, `mts`,
    // `m2ts`, `mxf`, `flv`, `f4v`, `wmv`, `asf`, `vob`, `ogv`, `dv`, `dif`,
    // `3gp`, `3g2`, `divx`, `y4m` — instead of the nineteen extensions the old
    // `match ext` list allowed.
    let (class, detected_by) = ner_decoder::class_for_path_or_content(path);

    match class {
        // A still picture. `ImageProvider` runs the in-process `image` crate
        // first and falls back to ffmpeg, which is what makes AVIF, HEIC, JPEG
        // XL, PSD/PSB, EXR, Radiance HDR, DDS, QOI, PCX and TGA editable rather
        // than merely recognised.
        ner_decoder::MediaClass::Image => ner_decoder::ImageProvider::open(path)
            .map(|p| Arc::new(p) as Provider)
            .map_err(|e| format!("{e:#}")),
        // Everything else that can produce pixels. ffmpeg opens all of it, and
        // a format it cannot read surfaces as ffmpeg's own error message
        // instead of a hardcoded "unsupported media extension".
        _ => {
            if streaming_decode_enabled() {
                ner_decoder::StreamingVideoProvider::open_blocking_with_timeout(path, timeout)
                    .map(|p| Arc::new(p) as Provider)
                    .map_err(|e| format!("{e:#}"))
            } else {
                ner_decoder::VideoProvider::open_blocking_with_timeout(path, timeout)
                    .map(|p| Arc::new(p) as Provider)
                    .map_err(|e| format!("{e:#}"))
            }
        }
    }
    .map(|provider| {
        // Typed config is captured BEFORE the first decode. The decoder reads
        // it when the ffmpeg stream opens, so no process-global env var is
        // needed and live/still configurations cannot overwrite each other.
        provider.set_decode_config(decode_config);
        provider
    })
    .map_err(|err| {
        AssetResolutionError::MediaOpenFailed {
            clip_id: clip_id.to_string(),
            path: redacted_name(path),
            reason: format!(
                "cannot open {} as {}{}: {}",
                redacted_name(path),
                class.as_str(),
                match detected_by {
                    ner_decoder::DetectionSource::Extension => " (detected from file name)",
                    ner_decoder::DetectionSource::Magic => " (detected from file content)",
                    ner_decoder::DetectionSource::Fallback => {
                        " (format assumed from media default)"
                    }
                },
                // ffmpeg's own message quotes the file it choked on, so the
                // full user path is scrubbed out of it here too: the error
                // text is a log line.
                scrub_path(&err.to_string(), path),
            ),
        }
    })
}

/// Replace every occurrence of a path in a message with the path's file NAME.
///
/// A decoder error quotes the file it failed on, and that file lives under the
/// user's directory tree. The NAME is enough to identify it.
fn scrub_path(message: &str, path: &Path) -> String {
    let full = path.to_string_lossy().to_string();
    if full.is_empty() {
        return message.to_string();
    }
    message.replace(full.as_str(), &redacted_name(path))
}

