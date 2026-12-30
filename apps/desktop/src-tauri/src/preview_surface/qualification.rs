//! Opt-in, bounded diagnostic readback. Never used for presentation or export.
use super::{ownership_trace, AppState};
use crate::preview_identity::FramePublishIdentity;
use crate::preview_pipeline::RenderedFrame;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};

fn enabled() -> bool {
    std::env::var_os("OCTAVIUS_PREVIEW_QUALIFY").as_deref() == Some(std::ffi::OsStr::new("1"))
}

pub(crate) fn source_fingerprint(sources: &[String]) -> u64 {
    if !enabled() || sources.is_empty() {
        return 0;
    }
    let mut hash = DefaultHasher::new();
    sources.hash(&mut hash);
    hash.finish()
}

/// Trace the actual paused provider boundary without recording paths or errors
/// that could contain paths. Source time is distinct from timeline time.
#[allow(clippy::too_many_arguments)]
pub(crate) fn trace_decode(
    key: &str,
    generation: u64,
    revision: u64,
    request: u64,
    source_ms: f64,
    stage: &str,
    status: &str,
    bytes: Option<&[u8]>,
    dimensions: Option<(u32, u32)>,
    pts_ms: Option<f64>,
    synthetic: Option<bool>,
) {
    static SEEN: OnceLock<Mutex<HashSet<(u64, u64, u64, String, String, u64)>>> = OnceLock::new();
    if !enabled() {
        return;
    }
    let source = source_fingerprint(&[key.to_owned()]);
    let mut seen = SEEN.get_or_init(Default::default).lock().unwrap();
    let entry = (
        generation,
        revision,
        source,
        stage.to_owned(),
        status.to_owned(),
        source_ms.to_bits(),
    );
    if seen.len() >= 96 || !seen.insert(entry) {
        return;
    }
    drop(seen);
    ownership_trace::record(
        "provider_decode",
        serde_json::json!({
            "generation": generation, "revision": revision, "request": request,
            "source_fingerprint": source, "source_ms": source_ms, "stage": stage,
            "status": status, "dimensions": dimensions, "pts_ms": pts_ms, "synthetic": synthetic,
            "payload": bytes.map(pixels_summary)
        }),
    );
}

fn pixels_summary(bytes: &[u8]) -> serde_json::Value {
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let nonzero = bytes
        .chunks_exact(4)
        .filter(|p| p[0] != 0 || p[1] != 0 || p[2] != 0)
        .count();
    serde_json::json!({"bytes": bytes.len(), "rgba_hash": hash.finish(), "nonblack_pixels": nonzero})
}

/// Capture at most 24 frames per process. GPU readback deliberately stalls
/// the queue and is unsuitable for normal playback or performance measurement.
pub(crate) fn trace_frame(
    state: &AppState,
    frame: &RenderedFrame,
    identity: FramePublishIdentity,
    source: u64,
    sequence: u64,
    outcome: &str,
) {
    static SEEN: OnceLock<Mutex<HashSet<(u32, u64, u64, u64, u64, String)>>> = OnceLock::new();
    if !enabled() || source == 0 {
        return;
    }
    {
        let mut seen = SEEN.get_or_init(Default::default).lock().unwrap();
        let key = (
            identity.kind.as_u32(),
            identity.generation,
            identity.revision,
            identity.frame_index,
            source,
            outcome.to_owned(),
        );
        if seen.len() >= 24 || !seen.insert(key) {
            return;
        }
    }
    let guard = state.preview_surface.lock();
    let gpu = match (guard.presenter.as_ref(), frame.texture.as_ref()) {
        (Some(presenter), Some(texture)) => match presenter.diagnostic_readback(texture) {
            Ok(bytes) => pixels_summary(&bytes),
            Err(error) => serde_json::json!({"readback_error": error}),
        },
        _ => serde_json::Value::Null,
    };
    ownership_trace::record(
        "qualified_frame",
        serde_json::json!({
            "kind": identity.kind.as_u32(), "context": identity.context_id,
            "generation": identity.generation, "revision": identity.revision,
            "source_set_fingerprint": source, "frame_index": identity.frame_index,
            "timeline_us": identity.timestamp_us, "presentation_sequence": sequence,
            "outcome": outcome, "width": frame.width, "height": frame.height,
            "texture_format": frame.texture.as_ref().map(|t| format!("{:?}", t.format())),
            "device_generation": frame.device_generation,
            "cpu_pixels": if frame.rgba.is_empty() { serde_json::Value::Null } else { pixels_summary(&frame.rgba) },
            "gpu_pixels": gpu, "skipped_source_count": frame.skipped_sources.len()
        }),
    );
}
