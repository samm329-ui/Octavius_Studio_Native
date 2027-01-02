//! Opt-in production Preview diagnostics. No GPU readback or UI transport.
//! Set OCTAVIUS_PREVIEW_DIAGNOSTICS=1 before launch. Events go to a bounded
//! nonblocking queue and a process-local JSONL file in the temporary directory.
use serde_json::Value;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendTiming {
    pub request_epoch_ms: f64,
    pub ipc_epoch_ms: f64,
}

static EPOCH: OnceLock<Instant> = OnceLock::new();
static SENDER: OnceLock<Option<mpsc::SyncSender<Value>>> = OnceLock::new();
static NEXT_ACQUISITION: AtomicU64 = AtomicU64::new(1);
static DROPPED: AtomicU64 = AtomicU64::new(0);

pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("OCTAVIUS_PREVIEW_DIAGNOSTICS").as_deref() == Some(std::ffi::OsStr::new("1")))
}

pub fn now_us() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_micros() as u64
}

pub fn next_acquisition() -> u64 {
    if enabled() { NEXT_ACQUISITION.fetch_add(1, Ordering::Relaxed) } else { 0 }
}

pub fn fingerprint(key: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    key.hash(&mut hash);
    hash.finish()
}

/// Existing renderer wall-clock stage counters. These are CPU-observed spans,
/// not GPU timestamp queries or an additional readback.
pub fn scene_timing(t: &crate::preview_pipeline::PreviewTiming) -> Value {
    let mut v = serde_json::json!({
        "backend":format!("{:?}", t.backend), "eval_us":t.eval_us,
        "convert_us":t.convert_us, "submit_us":t.submit_us,
        "graph_build_us":t.graph_build_us, "other_us":t.other_us,
        "frame_total_us":t.frame_total_us, "internal_width":t.internal_width,
        "internal_height":t.internal_height, "output_width":t.output_width,
        "output_height":t.output_height, "project_to_state_us":t.project_to_state_us,
        "decode_us":t.decode_us, "fetch_only_us":t.fetch_only_us,
        "alloc_us":t.alloc_us, "upload_us":t.upload_us
    });
    let pixel = serde_json::json!({
        "effects_us":t.effects_us, "composite_us":t.composite_us,
        "grading_us":t.grading_us, "transition_us":t.transition_us,
        "readback_us":t.readback_us, "scale_us":t.scale_us,
        "visible_clips":t.visible_clips, "rendered_clips":t.rendered_clips
    });
    if let (Some(dst), Some(src)) = (v.as_object_mut(), pixel.as_object()) {
        dst.extend(src.clone());
    }
    v
}

fn sender() -> Option<&'static mpsc::SyncSender<Value>> {
    SENDER.get_or_init(|| {
        if !enabled() { return None; }
        let directory = std::env::var_os("OCTAVIUS_PREVIEW_DIAGNOSTIC_DIR")
            .map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let path = directory.join(format!("octavius-preview-diagnostic-{}.jsonl", std::process::id()));
        let (tx, rx) = mpsc::sync_channel::<Value>(4096);
        let wall_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        let mono_us = now_us();
        std::thread::Builder::new().name("preview-diagnostic-writer".into()).spawn(move || {
            // File creation and writes stay on the diagnostic worker.
            let Ok(mut file) = std::fs::File::create(&path) else { return };
            let _ = writeln!(file, "{}", serde_json::json!({"event":"clock_anchor","wall_ms":wall_ms,"mono_us":mono_us}));
            // Keep long qualification sessions bounded on disk without silently
            // stopping at the first segment. All segments share the clock anchor.
            const EVENTS_PER_SEGMENT: usize = 200_000;
            const MAX_SEGMENTS: usize = 8;
            let mut segment = 0usize;
            let mut count = 0usize;
            for value in rx {
                if count == EVENTS_PER_SEGMENT {
                    if segment + 1 == MAX_SEGMENTS {
                        let _ = writeln!(file, "{}", serde_json::json!({"event":"diagnostic_limit_reached","segment":segment}));
                        break;
                    }
                    let next = segment + 1;
                    let next_path = path.with_extension(format!("part-{next}.jsonl"));
                    match std::fs::File::create(next_path) {
                        Ok(next_file) => {
                            file = next_file;
                            segment = next;
                            count = 0;
                            let _ = writeln!(file, "{}", serde_json::json!({
                                "event":"clock_anchor","wall_ms":wall_ms,"mono_us":mono_us,"segment":segment
                            }));
                        }
                        Err(_) => {
                            let _ = writeln!(file, "{}", serde_json::json!({"event":"diagnostic_segment_open_failed","segment":next}));
                            break;
                        }
                    }
                }
                let _ = writeln!(file, "{}", value);
                count += 1;
            }
        }).ok()?;
        Some(tx)
    }).as_ref()
}

pub fn event(name: &str, fields: impl FnOnce() -> Value) {
    if !enabled() { return; }
    let Some(tx) = sender() else { return };
    let qpc = if ner_decoder::audio_stage_trace::pipeline_enabled() {
        ner_decoder::audio_stage_trace::pipeline_clock_us()
    } else { None };
    let entry = serde_json::json!({"event":name,"mono_us":now_us(),"qpc_us":qpc,
        "dropped_events":DROPPED.load(Ordering::Relaxed),"fields":fields()});
    if tx.try_send(entry).is_err() { DROPPED.fetch_add(1, Ordering::Relaxed); }
}
