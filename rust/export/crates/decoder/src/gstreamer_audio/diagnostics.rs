//! Opt-in diagnostics for live audio qualification. The GLib warning handler is
//! process-wide when enabled. A warning lists active graphs, since GLib does not
//! supply the originating pipeline.
use gstreamer as gst;
use gst::prelude::*;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::{atomic::{AtomicU64, Ordering}, Mutex, Once, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

thread_local! {
    static CONTEXT: RefCell<Option<Value>> = const { RefCell::new(None) };
}
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static ACTIVE: OnceLock<Mutex<BTreeMap<u64, Value>>> = OnceLock::new();
static INSTALL: Once = Once::new();

pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("OCTAVIUS_GST_AUDIO_DIAGNOSTICS").is_some())
}

fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH)
        .map(|v| v.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

fn active() -> &'static Mutex<BTreeMap<u64, Value>> {
    ACTIVE.get_or_init(Default::default)
}

fn emit(event: Value) {
    eprintln!("{}", json!({"gst_audio_trace": event, "unix_ms": now_ms()}));
}

fn install() {
    INSTALL.call_once(|| {
        // Preserve the warning text on stderr as well as recording candidates.
        // This handler does not claim a unique graph when reads overlap.
        for domain in ["GStreamer", "GStreamer-Audio"] {
        let _ = gst::glib::log_set_handler(
            Some(domain), gst::glib::LogLevels::LEVEL_WARNING, false, false,
            |domain, _, message| {
                eprintln!("{}-WARNING: {}", domain.unwrap_or("GStreamer"), message);
                let graphs = active().lock().unwrap_or_else(|e| e.into_inner())
                    .values().cloned().collect::<Vec<_>>();
                emit(json!({"event":"glib_warning", "message":message, "active_graphs":graphs}));
            },
        );
        }
    });
}

/// Carry the native preparation identity into the reader on this thread.
pub fn with_context<T>(context: Value, f: impl FnOnce() -> T) -> T {
    if !enabled() { return f(); }
    struct Restore(Option<Value>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CONTEXT.with(|c| { c.replace(self.0.take()); });
        }
    }
    let _restore = Restore(CONTEXT.with(|c| c.replace(Some(context))));
    f()
}

pub(super) struct GraphTrace(Option<u64>);

impl GraphTrace {
    pub(super) fn new(path: &std::path::Path, phase: &str, stream: Option<usize>) -> Self {
        if !enabled() { return Self(None); }
        install();
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let context = CONTEXT.with(|c| c.borrow().clone());
        let graph = json!({"id":id, "phase":phase, "path":path.to_string_lossy(),
            "ordinal":stream, "context":context, "state":"created", "streams":[]});
        active().lock().unwrap_or_else(|e| e.into_inner()).insert(id, graph.clone());
        emit(json!({"event":"graph_created", "graph":graph}));
        Self(Some(id))
    }

    pub(super) fn attach(&self, pipeline: &gst::Pipeline, bus: &gst::Bus) {
        let Some(id) = self.0 else { return; };
        let pipeline_name = pipeline.name().to_string();
        bus.set_sync_handler(move |_, msg| {
            let source = msg.src().map(|s| s.name().to_string());
            let detail = match msg.view() {
                gst::MessageView::StateChanged(s) if source.as_deref() == Some(&pipeline_name) => {
                    let state = format!("{:?}", s.current());
                    if let Some(graph) = active().lock().unwrap_or_else(|e| e.into_inner()).get_mut(&id) {
                        graph["state"] = json!(state);
                    }
                    Some(json!({"type":"state_changed", "old":format!("{:?}", s.old()),
                        "current":state, "pending":format!("{:?}", s.pending())}))
                }
                gst::MessageView::Warning(w) => Some(json!({"type":"warning", "error":w.error().to_string(), "debug":w.debug().map(|v| v.to_string())})),
                gst::MessageView::Error(e) => Some(json!({"type":"error", "error":e.error().to_string(), "debug":e.debug().map(|v| v.to_string())})),
                gst::MessageView::StreamStart(_) => Some(json!({"type":"stream_start"})),
                gst::MessageView::StreamCollection(c) => {
                    let collection = c.stream_collection();
                    let streams = (0..collection.size()).filter_map(|i| collection.stream(i))
                        .map(|s| json!({"id":s.stream_id().map(|v| v.to_string()),
                            "type":format!("{:?}", s.stream_type())})).collect::<Vec<_>>();
                    if let Some(graph) = active().lock().unwrap_or_else(|e| e.into_inner()).get_mut(&id) {
                        graph["streams"] = json!(streams);
                    }
                    Some(json!({"type":"stream_collection", "streams":streams}))
                }
                gst::MessageView::AsyncDone(_) => Some(json!({"type":"async_done"})),
                gst::MessageView::Eos(_) => Some(json!({"type":"eos"})),
                _ => None,
            };
            if let Some(detail) = detail {
                emit(json!({"event":"bus", "id":id, "source":source,
                    "seqnum":format!("{:?}", msg.seqnum()), "detail":detail}));
            }
            gst::BusSyncReply::Pass
        });
    }

    pub(super) fn id(&self) -> Option<u64> { self.0 }
}

pub(super) fn element(id: u64, element: &gst::Element) {
    let factory = element.factory().map(|f| f.name().to_string());
    emit(json!({"event":"element", "id":id, "name":element.name().to_string(),
        "factory":factory}));
    if factory.as_deref() == Some("mfaacdec") {
        for direction in ["sink", "src"] {
            if let Some(pad) = element.static_pad(direction) {
                pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
                    if let Some(gst::PadProbeData::Event(event)) = info.data.as_ref() {
                        if let gst::EventView::Caps(caps) = event.view() {
                            emit(json!({"event":"decoder_caps", "id":id, "factory":"mfaacdec",
                                "direction":direction, "caps":caps.caps().to_string()}));
                        }
                    }
                    gst::PadProbeReturn::Ok
                });
            }
        }
    }
}

pub(super) fn pad(id: Option<u64>, stream: Option<String>, selected: bool, caps: &gst::Caps) {
    if let Some(id) = id {
        if let Some(graph) = active().lock().unwrap_or_else(|e| e.into_inner()).get_mut(&id) {
            if let Some(streams) = graph["streams"].as_array_mut() {
                streams.push(json!({"id":stream, "selected":selected}));
            }
        }
        emit(json!({"event":"pad", "id":id, "stream_id":stream, "selected":selected, "caps":caps.to_string()}));
    }
}

impl Drop for GraphTrace {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            active().lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            emit(json!({"event":"graph_closed", "id":id}));
        }
    }
}
