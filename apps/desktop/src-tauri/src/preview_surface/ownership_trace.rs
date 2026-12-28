//! Opt-in diagnostics for native presentation ownership. The marker must exist
//! before launch. No media paths or pixel data are recorded.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

fn trace_file() -> &'static Option<Mutex<File>> {
    static FILE: OnceLock<Option<Mutex<File>>> = OnceLock::new();
    FILE.get_or_init(|| {
        let dir = std::env::temp_dir();
        if !dir.join("octavius-preview-ownership-trace.enable").is_file() {
            return None;
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(format!("octavius-preview-ownership-{}.jsonl", std::process::id())))
            .ok()
            .map(Mutex::new)
    })
}

pub(super) fn record(event: &str, fields: serde_json::Value) {
    let Some(file) = trace_file() else { return };
    let timestamp_ms = SystemTime::now().duration_since(UNIX_EPOCH)
        .unwrap_or_default().as_millis();
    if let Ok(mut file) = file.lock() {
        let entry = serde_json::json!({"timestamp_ms": timestamp_ms, "event": event, "fields": fields});
        let _ = writeln!(file, "{entry}");
    }
}
