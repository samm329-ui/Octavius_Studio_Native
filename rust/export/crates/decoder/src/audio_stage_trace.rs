//! Opt-in, worker-local diagnostics for preview window preparation. No callback use.
use std::cell::RefCell;
use std::process::Child;
use std::time::Instant;

#[cfg(windows)]
mod cpu {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    #[repr(C)]
    #[derive(Default)]
    struct FileTime { low: u32, high: u32 }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn GetThreadTimes(h: *mut c_void, c: *mut FileTime, e: *mut FileTime,
            k: *mut FileTime, u: *mut FileTime) -> i32;
        fn GetProcessTimes(h: *mut c_void, c: *mut FileTime, e: *mut FileTime,
            k: *mut FileTime, u: *mut FileTime) -> i32;
    }
    fn ticks(t: &FileTime) -> u64 { (u64::from(t.high) << 32) | u64::from(t.low) }
    fn times(h: *mut c_void, process: bool) -> Option<u64> {
        let (mut c, mut e, mut k, mut u) = (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
        let ok = unsafe {
            if process { GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) }
            else { GetThreadTimes(h, &mut c, &mut e, &mut k, &mut u) }
        };
        (ok != 0).then(|| ticks(&k).saturating_add(ticks(&u)))
    }
    pub fn thread() -> Option<u64> { times(unsafe { GetCurrentThread() }, false) }
    pub fn child(child: &Child) -> Option<u64> { times(child.as_raw_handle(), true) }
}
#[cfg(not(windows))]
mod cpu {
    use std::process::Child;
    pub fn thread() -> Option<u64> { None }
    pub fn child(_: &Child) -> Option<u64> { None }
}

struct Context {
    clip: String,
    window: usize,
    revision: u64,
    serial: u64,
    origin: Instant,
    stages: Vec<serde_json::Value>,
    details: Vec<serde_json::Value>,
    dropped: usize,
}
thread_local! { static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) }; }

/// Opt-in cross-process qualification timestamps. Windows QPC is system-wide.
pub fn pipeline_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("OCTAVIUS_PIPELINE_TRACE").as_deref() == Some(std::ffi::OsStr::new("1")))
}
#[cfg(windows)]
pub fn pipeline_clock_us() -> Option<u64> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryPerformanceCounter(value: *mut i64) -> i32;
        fn QueryPerformanceFrequency(value: *mut i64) -> i32;
    }
    static FREQUENCY: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    let frequency = *FREQUENCY.get_or_init(|| {
        let mut value = 0;
        if unsafe { QueryPerformanceFrequency(&mut value) } != 0 { value } else { 0 }
    });
    let mut value = 0;
    if frequency <= 0 || unsafe { QueryPerformanceCounter(&mut value) } == 0 || value < 0 { return None; }
    Some(((value as u128 * 1_000_000) / frequency as u128) as u64)
}
#[cfg(not(windows))]
pub fn pipeline_clock_us() -> Option<u64> { None }

pub fn pipeline_event(name: &str, fields: impl FnOnce() -> serde_json::Value) {
    if !pipeline_enabled() { return; }
    use std::io::Write;
    // Separate files prevent interleaved output from the host and worker.
    static FILE: std::sync::OnceLock<Option<std::sync::Mutex<std::fs::File>>> = std::sync::OnceLock::new();
    let file = FILE.get_or_init(|| {
        let dir = std::env::var_os("OCTAVIUS_PIPELINE_TRACE_DIR")?;
        let path = std::path::PathBuf::from(dir).join(format!("pipeline-{}.jsonl", std::process::id()));
        std::fs::OpenOptions::new().create_new(true).write(true).open(path).ok().map(std::sync::Mutex::new)
    });
    let entry = serde_json::json!({"pipeline_trace":1,"event":name,
        "qpc_us":pipeline_clock_us(),"pid":std::process::id(),"fields":fields()});
    if let Some(file) = file {
        if let Ok(mut file) = file.lock() {
            let mut line = serde_json::to_vec(&entry).unwrap_or_default();
            line.push(b'\n');
            let _ = file.write_all(&line);
        }
    } else {
        eprintln!("{entry}");
    }
}
pub fn pipeline_context() -> Option<serde_json::Value> {
    if !pipeline_enabled() { return None; }
    CONTEXT.with(|c| c.borrow().as_ref().map(|v| serde_json::json!({
        "clip":v.clip,"window":v.window,"revision":v.revision,"seek_serial":v.serial
    })))
}

fn enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("OCTAVIUS_AUDIO_STAGE_TRACE").as_deref() == Some(std::ffi::OsStr::new("1")))
}

pub struct ContextGuard;

/// Only the preview preparation worker opens a context. Export and the device
/// callback never emit these records. Diagnostics are off by default.
pub fn begin(clip: &str, window: usize, revision: u64, serial: u64) -> Option<ContextGuard> {
    if !enabled() && !pipeline_enabled() { return None; }
    CONTEXT.with(|c| {
        let mut c = c.borrow_mut();
        if c.is_some() { return None; }
        *c = Some(Context { clip: clip.to_owned(), window, revision, serial, origin: Instant::now(), stages: Vec::new(), details: Vec::new(), dropped: 0 });
        Some(ContextGuard)
    })
}
impl Drop for ContextGuard {
    fn drop(&mut self) {
        let context = CONTEXT.with(|c| c.borrow_mut().take());
        if let Some(c) = context.filter(|_| enabled()) {
            eprintln!("{}", serde_json::json!({"audio_stage_trace": 1, "clip": c.clip,
                "window": c.window, "revision": c.revision, "seek_serial": c.serial,
                "end_unix_ms": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                    .ok().map(|d| d.as_secs_f64() * 1000.0),
                "total_wall_ms": c.origin.elapsed().as_secs_f64() * 1000.0,
                "stages": c.stages, "details": c.details, "dropped_stages": c.dropped}));
        }
    }
}

/// Lazily record bounded metadata only inside a preview preparation context.
pub fn active() -> bool {
    CONTEXT.with(|c| c.borrow().is_some())
}
pub fn detail(make: impl FnOnce() -> serde_json::Value) {
    CONTEXT.with(|c| {
        if let Some(ctx) = c.borrow_mut().as_mut() {
            if ctx.details.len() < 16 { ctx.details.push(make()); }
        }
    });
}

pub struct Stage {
    name: &'static str,
    start: Instant,
    offset_ms: f64,
    thread_start: Option<u64>,
    child_start: Option<u64>,
    child_end: Option<u64>,
}
pub fn stage(name: &'static str) -> Option<Stage> {
    if !enabled() { return None; }
    let offset_ms = CONTEXT.with(|c| c.borrow().as_ref().map(|v| v.origin.elapsed().as_secs_f64() * 1000.0))?;
    Some(Stage { name, start: Instant::now(), offset_ms, thread_start: cpu::thread(), child_start: None, child_end: None })
}
impl Stage {
    pub fn start_child(&mut self, child: &Child) { self.child_start = cpu::child(child); }
    pub fn finish_child(&mut self, child: &Child) { self.child_end = cpu::child(child); }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let wall = self.start.elapsed().as_secs_f64() * 1000.0;
        let thread_ms = self.thread_start.zip(cpu::thread()).map(|(a,b)| b.saturating_sub(a) as f64 / 10_000.0);
        let child_ms = self.child_start.zip(self.child_end).map(|(a,b)| b.saturating_sub(a) as f64 / 10_000.0);
        CONTEXT.with(|c| {
            if let Some(ctx) = c.borrow_mut().as_mut() {
                if ctx.stages.len() >= 48 { ctx.dropped += 1; return; }
                ctx.stages.push(serde_json::json!({"stage": self.name, "start_ms": self.offset_ms,
                    "wall_ms": wall, "thread_cpu_ms": thread_ms,
                    "worker_not_running_ms": thread_ms.map(|v| (wall-v).max(0.0)), "child_cpu_ms": child_ms}));
            }
        });
    }
}

// Separate sampled aggregates for the producer thread. The caller flushes
// outside its plan/ring locks. No device callback calls these functions.
#[derive(Clone, Copy)]
pub enum ProducerKind { Mix, RingInsert }
#[derive(Default)]
struct Aggregate { calls: u64, samples: u64, wall_ms: f64, cpu_ms: f64, cpu_samples: u64, max_ms: f64 }
struct ProducerStats { since: Instant, stages: [Aggregate; 2] }
thread_local! {
    static PRODUCER: RefCell<Option<ProducerStats>> = const { RefCell::new(None) };
}
pub struct ProducerStage { index: usize, start: Instant, cpu: Option<u64> }
pub fn producer_stage(kind: ProducerKind) -> Option<ProducerStage> {
    if !enabled() { return None; }
    let index = match kind { ProducerKind::Mix => 0, ProducerKind::RingInsert => 1 };
    let sample = PRODUCER.with(|p| {
        let mut p = p.borrow_mut();
        let p = p.get_or_insert_with(|| ProducerStats { since: Instant::now(), stages: std::array::from_fn(|_| Aggregate::default()) });
        p.stages[index].calls += 1;
        p.stages[index].calls % 16 == 0
    });
    sample.then(|| ProducerStage { index, start: Instant::now(), cpu: cpu::thread() })
}
impl Drop for ProducerStage {
    fn drop(&mut self) {
        let wall = self.start.elapsed().as_secs_f64() * 1000.0;
        let cpu = self.cpu.zip(cpu::thread()).map(|(a,b)| b.saturating_sub(a) as f64 / 10_000.0);
        PRODUCER.with(|p| {
            if let Some(p) = p.borrow_mut().as_mut() {
                let a = &mut p.stages[self.index];
                a.samples += 1; a.wall_ms += wall; a.max_ms = a.max_ms.max(wall);
                if let Some(cpu) = cpu { a.cpu_ms += cpu; a.cpu_samples += 1; }
            }
        });
    }
}
pub fn flush_producer() {
    if !enabled() { return; }
    PRODUCER.with(|p| {
        let mut p = p.borrow_mut();
        if !p.as_ref().is_some_and(|s| s.since.elapsed().as_secs() >= 1) { return; }
        let s = p.take().unwrap();
        for (name, a) in ["producer_mix_and_limit", "producer_ring_insert"].into_iter().zip(s.stages) {
            eprintln!("{}", serde_json::json!({"audio_producer_trace": 1, "stage": name,
                "calls": a.calls, "sample_every": 16, "samples": a.samples, "wall_sum_ms": a.wall_ms,
                "thread_cpu_sum_ms": if a.cpu_samples > 0 { Some(a.cpu_ms) } else { None },
                "cpu_samples": a.cpu_samples, "wall_max_ms": a.max_ms}));
        }
    });
}
// Optional FFmpeg lifecycle diagnostics. Times are observation times in the
// parent process. FFmpeg CLI log delivery can lag the underlying operation.
pub(crate) mod lifecycle {
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    #[derive(Clone)]
    pub(crate) struct Identity {
        clip: String,
        window: usize,
        revision: u64,
        serial: u64,
        origin: Instant,
    }

    pub(crate) fn capture() -> Option<Identity> {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ENABLED.get_or_init(|| std::env::var_os("OCTAVIUS_FFMPEG_LIFECYCLE_TRACE").as_deref()
            == Some(std::ffi::OsStr::new("1"))) {
            return None;
        }
        super::CONTEXT.with(|c| c.borrow().as_ref().map(|v| Identity {
            clip: v.clip.clone(), window: v.window, revision: v.revision,
            serial: v.serial, origin: v.origin,
        }))
    }

    pub(crate) fn event(id: &Identity, pid: Option<u32>, name: &str, data: serde_json::Value) {
        let unix_ms = SystemTime::now().duration_since(UNIX_EPOCH).ok()
            .map(|d| d.as_secs_f64() * 1000.0);
        eprintln!("{}", serde_json::json!({
            "ffmpeg_lifecycle_trace": 1, "clip": id.clip, "window": id.window,
            "revision": id.revision, "seek_serial": id.serial, "pid": pid,
            "event": name, "unix_ms": unix_ms,
            "request_elapsed_ms": id.origin.elapsed().as_secs_f64() * 1000.0,
            "data": data
        }));
    }

    // These are CLI log markers, not in-process timestamps. Missing markers
    // remain unknown. In particular encoder input follows filtering.
    pub(crate) fn marker(line: &str) -> Option<&'static str> {
        if line.contains("Opening '") && line.contains("for reading") { Some("input_open_begin_log") }
        else if line.contains("Before avformat_find_stream_info()") { Some("stream_discovery_begin_log") }
        else if line.contains("After avformat_find_stream_info()") { Some("stream_discovery_end_log") }
        else if line.starts_with("Input #") { Some("input_description_log") }
        else if line.contains("demuxer ->") && line.contains("type:audio") { Some("first_audio_demux_log") }
        else if line.contains("decoder ->") && line.contains("type:audio") { Some("first_audio_decode_log") }
        else if line.contains("encoder <-") && line.contains("type:audio") { Some("first_audio_encoder_input_log") }
        else if line.contains("Seeking to ") { Some("seek_log") }
        else { None }
    }

    pub(crate) fn drain_stderr(stderr: std::process::ChildStderr, id: Identity, pid: u32) {
        use std::io::{BufRead, Read};
        let mut reader = std::io::BufReader::new(stderr);
        let mut seen = std::collections::HashSet::new();
        let mut line = Vec::new();
        loop {
            line.clear();
            let result = Read::take(&mut reader, 16 * 1024).read_until(b'\n', &mut line);
            match result {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let text = String::from_utf8_lossy(&line);
                    if let Some(name) = marker(&text) {
                        if seen.insert(name) {
                            event(&id, Some(pid), name, serde_json::json!({
                                "marker": text.trim().chars().take(400).collect::<String>()
                            }));
                        }
                    }
                }
            }
        }
    }
}
