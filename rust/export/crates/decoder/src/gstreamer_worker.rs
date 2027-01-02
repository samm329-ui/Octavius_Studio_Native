//! Opt-in Windows live-reader supervisor. One request owns the mapping at a
//! time. The child is attached to a kill-on-close job before it is used.
use crate::gstreamer_audio::{LiveAudioPcm, NoAudioStream};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc, Mutex, OnceLock,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CAPACITY: usize = 32 * 1024 * 1024;
const MAX_LINE: usize = 64 * 1024;
static SERIAL: AtomicU64 = AtomicU64::new(1);
static WORKER: OnceLock<Mutex<Option<Worker>>> = OnceLock::new();
#[cfg(debug_assertions)]
static QUALIFIED_REQUESTS: AtomicU64 = AtomicU64::new(0);

#[repr(C)]
struct BasicLimits {
    process_time: i64,
    job_time: i64,
    flags: u32,
    min_working_set: usize,
    max_working_set: usize,
    active_processes: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
}
#[repr(C)]
struct ExtendedLimits {
    basic: BasicLimits,
    io: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}
#[link(name = "kernel32")]
extern "system" {
    fn CreateFileMappingW(
        file: *mut c_void,
        attributes: *mut c_void,
        protection: u32,
        high: u32,
        low: u32,
        name: *const u16,
    ) -> *mut c_void;
    fn MapViewOfFile(
        mapping: *mut c_void,
        access: u32,
        high: u32,
        low: u32,
        size: usize,
    ) -> *mut c_void;
    fn UnmapViewOfFile(view: *mut c_void) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> *mut c_void;
    fn SetInformationJobObject(job: *mut c_void, class: i32, info: *const c_void, size: u32)
        -> i32;
    fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
    fn CreateEventW(
        attributes: *mut c_void,
        manual: i32,
        initial: i32,
        name: *const u16,
    ) -> *mut c_void;
    fn SetEvent(event: *mut c_void) -> i32;
    fn ResetEvent(event: *mut c_void) -> i32;
}

struct CancelEvent {
    handle: usize,
    name: String,
}
impl CancelEvent {
    fn new(mapping: &Mapping) -> Result<Self> {
        let name = format!("{}-cancel", mapping.name);
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let handle = unsafe { CreateEventW(std::ptr::null_mut(), 1, 0, wide.as_ptr()) };
        ensure!(
            !handle.is_null(),
            "create cancellation event: {}",
            std::io::Error::last_os_error()
        );
        Ok(Self {
            handle: handle as usize,
            name,
        })
    }
    fn signal(&self) -> Result<()> {
        ensure!(
            unsafe { SetEvent(self.handle as *mut c_void) } != 0,
            "signal cancellation: {}",
            std::io::Error::last_os_error()
        );
        Ok(())
    }
    fn reset(&self) -> Result<()> {
        ensure!(
            unsafe { ResetEvent(self.handle as *mut c_void) } != 0,
            "reset cancellation: {}",
            std::io::Error::last_os_error()
        );
        Ok(())
    }
}
impl Drop for CancelEvent {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle as *mut c_void);
        }
    }
}

// Handles are used exclusively under the supervisor mutex.
struct Mapping {
    handle: usize,
    view: usize,
    name: String,
}
impl Mapping {
    fn new() -> Result<Self> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let name = format!(
            "Local\\OctaviusGst-{}-{}-{}",
            std::process::id(),
            stamp,
            SERIAL.fetch_add(1, Ordering::Relaxed)
        );
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let handle = CreateFileMappingW(
                -1isize as *mut c_void,
                std::ptr::null_mut(),
                4,
                0,
                CAPACITY as u32,
                wide.as_ptr(),
            );
            ensure!(
                !handle.is_null(),
                "create PCM mapping: {}",
                std::io::Error::last_os_error()
            );
            let view = MapViewOfFile(handle, 6, 0, 0, CAPACITY);
            if view.is_null() {
                let error = std::io::Error::last_os_error();
                CloseHandle(handle);
                bail!("map PCM: {error}");
            }
            Ok(Self {
                handle: handle as usize,
                view: view as usize,
                name,
            })
        }
    }
    fn samples(&self, count: usize) -> Result<Vec<f32>> {
        ensure!(count <= CAPACITY / 4, "PCM exceeds mapping");
        // Read only after the worker's completion acknowledgement.
        let bytes = unsafe { std::slice::from_raw_parts(self.view as *const u8, count * 4) };
        Ok(bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect())
    }
}
impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view as *mut c_void);
            CloseHandle(self.handle as *mut c_void);
        }
    }
}
struct Job(usize);
impl Job {
    fn attach(child: &Child) -> Result<Self> {
        unsafe {
            let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            ensure!(
                !job.is_null(),
                "create worker job: {}",
                std::io::Error::last_os_error()
            );
            let owned = Self(job as usize);
            let mut limits: ExtendedLimits = std::mem::zeroed();
            limits.basic.flags = 0x2000; // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            ensure!(
                SetInformationJobObject(
                    job,
                    9,
                    (&limits as *const ExtendedLimits).cast(),
                    std::mem::size_of::<ExtendedLimits>() as u32
                ) != 0,
                "configure worker job: {}",
                std::io::Error::last_os_error()
            );
            ensure!(
                AssignProcessToJobObject(job, child.as_raw_handle().cast()) != 0,
                "attach worker job: {}",
                std::io::Error::last_os_error()
            );
            Ok(owned)
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0 as *mut c_void);
        }
    }
}
struct Worker {
    child: Child,
    _job: Job,
    mapping: Mapping,
    replies: mpsc::Receiver<Result<Value>>,
    generation: u64,
    executable: PathBuf,
    cancel_event: CancelEvent,
    pending: Option<(u64, Instant)>,
}
impl Worker {
    fn start(executable: &Path) -> Result<Self> {
        let mapping = Mapping::new()?;
        let cancel_event = CancelEvent::new(&mapping)?;
        let mut child = Command::new(executable)
            .arg("--serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .context("launch audio worker")?;
        let job = match Job::attach(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        let stdout = child.stdout.take().context("worker stdout")?;
        let (tx, replies) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            let mut input = BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                let result = (&mut input)
                    .take((MAX_LINE + 1) as u64)
                    .read_until(b'\n', &mut line)
                    .map_err(anyhow::Error::from)
                    .and_then(|n| {
                        ensure!(
                            n > 0 && n <= MAX_LINE && line.last() == Some(&b'\n'),
                            "invalid worker reply"
                        );
                        Ok(serde_json::from_slice(&line)?)
                    });
                let done = result.is_err();
                if tx.try_send(result).is_err() || done {
                    break;
                }
            }
        });
        let generation = SERIAL.fetch_add(1, Ordering::Relaxed);
        Ok(Self {
            child,
            _job: job,
            mapping,
            replies,
            generation,
            executable: executable.to_owned(),
            cancel_event,
            pending: None,
        })
    }
    fn receive(&self, id: u64, deadline: Instant, cancel: &dyn Fn() -> bool) -> Result<Value> {
        loop {
            ensure!(!cancel(), "worker request cancelled");
            ensure!(Instant::now() < deadline, "worker request timed out");
            match self.replies.recv_timeout(Duration::from_millis(10)) {
                Ok(reply) => {
                    let value = reply?;
                    ensure!(
                        value["id"] == id && value["generation"] == self.generation,
                        "stale worker reply"
                    );
                    return Ok(value);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                Err(mpsc::RecvTimeoutError::Disconnected) => bail!("worker disconnected"),
            }
        }
    }
    fn request(
        &mut self,
        path: &Path,
        start: f64,
        end: f64,
        stream: Option<usize>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<LiveAudioPcm> {
        // A cancelled request still owns the mapping until its completion
        // acknowledgement. Drain it before resetting the event or sending work.
        if let Some((old_id, deadline)) = self.pending {
            loop {
                let reply = self.receive(old_id, deadline, cancel)?;
                if reply.get("ok").is_some() {
                    break;
                }
                ensure!(reply["stage"] == "started", "invalid cancelled reply");
            }
            self.pending = None;
            #[cfg(debug_assertions)]
            eprintln!("{{\"gst_worker\":\"cancel_drained\"}}");
        }
        ensure!(!cancel(), "worker request cancelled");
        self.cancel_event.reset()?;
        let id = SERIAL.fetch_add(1, Ordering::Relaxed);
        let request = json!({"id": id, "generation": self.generation, "mapping": self.mapping.name,
            "cancel_event": self.cancel_event.name, "capacity": CAPACITY, "path": path,
            "start_ms": start, "end_ms": end, "stream": stream});
        let mut line = serde_json::to_vec(&request)?;
        ensure!(line.len() < MAX_LINE, "worker request too large");
        line.push(b'\n');
        let input = self.child.stdin.as_mut().context("worker stdin")?;
        crate::audio_stage_trace::pipeline_event("audio_request_submit", || json!({
            "id":id,"generation":self.generation,"context":crate::audio_stage_trace::pipeline_context(),
            "start_ms":start,"end_ms":end
        }));
        input.write_all(&line)?;
        input.flush()?;
        let deadline = Instant::now() + Duration::from_secs(45);
        self.pending = Some((id, deadline));
        let started = self.receive(id, deadline, cancel)?;
        ensure!(started["stage"] == "started", "invalid worker start");
        #[cfg(debug_assertions)]
        {
            static FAILED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if std::env::var_os("OCTAVIUS_QUALIFY_GST_WORKER_FAIL_ONCE").is_some()
                && QUALIFIED_REQUESTS.load(Ordering::Acquire) >= 8
                && !FAILED.swap(true, Ordering::AcqRel)
            {
                let _ = self.child.kill();
                bail!("qualification worker termination");
            }
        }
        let done = self.receive(id, deadline, cancel)?;
        crate::audio_stage_trace::pipeline_event("audio_request_received", || json!({
            "id":id,"generation":self.generation,"ok":done["ok"]
        }));
        self.pending = None;
        if done["ok"] != true {
            if done["no_audio"] == true {
                return Err(NoAudioStream.into());
            }
            bail!(
                "worker decode: {}",
                done["error"].as_str().unwrap_or("unknown")
            );
        }
        let channels = u16::try_from(done["channels"].as_u64().context("missing channels")?)?;
        let sample_rate = u32::try_from(
            done["sample_rate"]
                .as_u64()
                .context("missing sample rate")?,
        )?;
        let samples = usize::try_from(done["samples"].as_u64().context("missing samples")?)?;
        let bytes = usize::try_from(done["bytes"].as_u64().context("missing byte count")?)?;
        let start_ms = done["start_ms"].as_f64().context("missing start")?;
        ensure!(
            channels > 0
                && channels <= 64
                && sample_rate > 0
                && start_ms.is_finite()
                && samples <= CAPACITY / 4
                && bytes == samples * 4
                && samples % channels as usize == 0,
            "invalid worker PCM metadata"
        );
        Ok(LiveAudioPcm {
            channels,
            sample_rate,
            start_ms,
            samples: self.mapping.samples(samples)?,
        })
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Explicit opt-in only. A transport failure gets one fresh worker and mapping.
/// Decode failures and cancellation never fall back to another reader.
pub fn read(
    path: &Path,
    start: f64,
    end: Option<f64>,
    stream: Option<usize>,
    cancel: &dyn Fn() -> bool,
) -> Result<LiveAudioPcm> {
    let end = end.context("worker requires a bounded window")?;
    ensure!(
        start.is_finite()
            && end.is_finite()
            && start >= 0.0
            && end > start
            && end - start <= 30_000.0,
        "invalid worker window"
    );
    let configured = std::env::var_os("OCTAVIUS_GST_AUDIO_WORKER")
        .context("worker executable not configured")?;
    let executable = if configured == "bundled" {
        std::env::current_exe()?
            .parent()
            .context("desktop executable directory")?
            .join("octavius-gst-audio-worker.exe")
    } else {
        PathBuf::from(configured)
    };
    ensure!(
        executable.is_absolute() && executable.is_file(),
        "worker executable must be an absolute file"
    );
    let lock = WORKER.get_or_init(Default::default);
    let mut slot = loop {
        ensure!(!cancel(), "worker request cancelled");
        match lock.try_lock() {
            Ok(slot) => break slot,
            Err(std::sync::TryLockError::WouldBlock) => {
                std::thread::sleep(Duration::from_millis(5))
            }
            Err(error) => bail!("worker supervisor poisoned: {error}"),
        }
    };
    if slot.as_ref().is_some_and(|w| w.executable != executable) {
        *slot = None;
    }
    for attempt in 0..2 {
        if slot.is_none() {
            let started = Instant::now();
            *slot = Some(Worker::start(&executable)?);
            #[cfg(debug_assertions)]
            eprintln!(
                "{{\"gst_worker\":\"started\",\"attempt\":{attempt},\"setup_ms\":{}}}",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        let requested = Instant::now();
        match slot
            .as_mut()
            .unwrap()
            .request(path, start, end, stream, cancel)
        {
            Ok(pcm) => {
                #[cfg(debug_assertions)]
                if std::env::var_os("OCTAVIUS_QUALIFY_GST_WORKER_FAIL_ONCE").is_some() {
                    QUALIFIED_REQUESTS.fetch_add(1, Ordering::Release);
                }
                #[cfg(debug_assertions)]
                if std::env::var_os("OCTAVIUS_QUALIFY_GST_WORKER_FAIL_ONCE").is_some()
                    || std::env::var_os("OCTAVIUS_GST_WORKER_METRICS").is_some()
                {
                    eprintln!(
                        "{{\"gst_worker\":\"completed\",\"attempt\":{attempt},\"request_ms\":{}}}",
                        requested.elapsed().as_secs_f64() * 1000.0
                    );
                }
                return Ok(pcm);
            }
            Err(error) if error.downcast_ref::<NoAudioStream>().is_some() => return Err(error),
            Err(error) => {
                if cancel() && slot.as_ref().is_some_and(|w| w.pending.is_none()) {
                    return Err(error);
                }
                if cancel() && slot.as_ref().is_some_and(|w| w.pending.is_some()) {
                    // The worker observes the event inside the decoder. Its
                    // acknowledgement fences the mapping before the next request.
                    if slot.as_ref().unwrap().cancel_event.signal().is_ok() {
                        #[cfg(debug_assertions)]
                        eprintln!("{{\"gst_worker\":\"cancel_signalled\"}}");
                        return Err(error);
                    }
                }
                // Any incomplete exchange invalidates the mapping and process.
                *slot = None;
                #[cfg(debug_assertions)]
                eprintln!(
                    "{{\"gst_worker\":\"discarded\",\"attempt\":{attempt},\"reason\":{}}}",
                    json!(error.to_string())
                );
                if cancel() || attempt == 1 || error.to_string().starts_with("worker decode:") {
                    return Err(error);
                }
            }
        }
    }
    unreachable!()
}
