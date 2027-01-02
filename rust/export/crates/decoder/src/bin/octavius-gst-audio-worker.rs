//! Opt-in audio worker. The desktop supervisor owns its lifetime and mapping.
use std::io::{self, BufRead, Read, Write};
use std::path::Path;

const MAX_REQUEST: usize = 64 * 1024;
const MAX_MAPPING: usize = 32 * 1024 * 1024;

fn decode(
    request: &serde_json::Value,
    cancel: &dyn Fn() -> bool,
) -> anyhow::Result<ner_decoder::gstreamer_audio::LiveAudioPcm> {
    let path = request["path"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("missing path"))?;
    let start = request["start_ms"]
        .as_f64()
        .ok_or_else(|| anyhow::anyhow!("missing start"))?;
    let end = request["end_ms"]
        .as_f64()
        .ok_or_else(|| anyhow::anyhow!("missing end"))?;
    anyhow::ensure!(
        start.is_finite()
            && end.is_finite()
            && start >= 0.0
            && end > start
            && end - start <= 30_000.0,
        "invalid window"
    );
    let stream = request["stream"]
        .as_u64()
        .map(usize::try_from)
        .transpose()?;
    ner_decoder::gstreamer_audio::read_live_audio(Path::new(path), start, Some(end), stream, cancel)
}

fn once() -> anyhow::Result<()> {
    let mut input = Vec::new();
    io::stdin()
        .take(MAX_REQUEST as u64 + 1)
        .read_to_end(&mut input)?;
    anyhow::ensure!(input.len() <= MAX_REQUEST, "request too large");
    let pcm = decode(&serde_json::from_slice(&input)?, &|| false)?;
    let header = serde_json::to_vec(&serde_json::json!({
        "sample_rate": pcm.sample_rate, "channels": pcm.channels,
        "start_ms": pcm.start_ms, "samples": pcm.samples.len()
    }))?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    out.write_all(&(u32::try_from(header.len())?).to_le_bytes())?;
    out.write_all(&header)?;
    for sample in pcm.samples {
        out.write_all(&sample.to_le_bytes())?;
    }
    out.flush()?;
    Ok(())
}

#[cfg(windows)]
mod mapping {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
        fn MapViewOfFile(
            handle: *mut c_void,
            access: u32,
            high: u32,
            low: u32,
            size: usize,
        ) -> *mut c_void;
        fn UnmapViewOfFile(address: *const c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    pub struct View {
        handle: *mut c_void,
        address: *mut c_void,
        size: usize,
    }
    impl View {
        pub fn open(name: &str, size: usize) -> anyhow::Result<Self> {
            anyhow::ensure!(
                name.starts_with("Local\\OctaviusGst-")
                    && !name.contains('\0')
                    && name.len() < 128
                    && size > 0
                    && size <= super::MAX_MAPPING,
                "invalid mapping"
            );
            let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            unsafe {
                let handle = OpenFileMappingW(2, 0, name.as_ptr());
                anyhow::ensure!(
                    !handle.is_null(),
                    "open mapping: {}",
                    std::io::Error::last_os_error()
                );
                let address = MapViewOfFile(handle, 2, 0, 0, size);
                if address.is_null() {
                    let error = std::io::Error::last_os_error();
                    CloseHandle(handle);
                    anyhow::bail!("map view: {error}");
                }
                Ok(Self {
                    handle,
                    address,
                    size,
                })
            }
        }
        pub fn write(&mut self, samples: &[f32]) -> anyhow::Result<usize> {
            let bytes = samples
                .len()
                .checked_mul(4)
                .ok_or_else(|| anyhow::anyhow!("size overflow"))?;
            anyhow::ensure!(bytes <= self.size, "PCM exceeds mapping");
            // The supervisor owns the mapping and reads only after the ACK.
            let out = unsafe { std::slice::from_raw_parts_mut(self.address.cast::<u8>(), bytes) };
            for (chunk, sample) in out.chunks_exact_mut(4).zip(samples) {
                chunk.copy_from_slice(&sample.to_le_bytes());
            }
            Ok(bytes)
        }
    }
    impl Drop for View {
        fn drop(&mut self) {
            unsafe {
                UnmapViewOfFile(self.address);
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
mod cancellation {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    pub struct Event(*mut c_void);
    impl Event {
        pub fn open(request: &serde_json::Value) -> anyhow::Result<Option<Self>> {
            let Some(name) = request["cancel_event"].as_str() else {
                return Ok(None);
            };
            anyhow::ensure!(
                name.starts_with("Local\\OctaviusGst-")
                    && name.ends_with("-cancel")
                    && name.len() < 140
                    && !name.contains('\0'),
                "invalid cancellation event"
            );
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            let handle = unsafe { OpenEventW(0x00100000, 0, wide.as_ptr()) };
            anyhow::ensure!(
                !handle.is_null(),
                "open cancellation event: {}",
                std::io::Error::last_os_error()
            );
            Ok(Some(Self(handle)))
        }
        pub fn signalled(&self) -> bool {
            // Treat an invalid wait result as cancellation.
            unsafe { WaitForSingleObject(self.0, 0) != 258 }
        }
    }
    impl Drop for Event {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn thread_cpu_us() -> Option<u64> {
    use std::ffi::c_void;
    #[repr(C)]
    #[derive(Default)]
    struct FileTime { low: u32, high: u32 }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn GetThreadTimes(h: *mut c_void, c: *mut FileTime, e: *mut FileTime,
                          k: *mut FileTime, u: *mut FileTime) -> i32;
    }
    let (mut c, mut e, mut k, mut u) = (FileTime::default(), FileTime::default(),
                                      FileTime::default(), FileTime::default());
    if unsafe { GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u) } == 0 { return None; }
    let ticks = |t: FileTime| ((t.high as u64) << 32) | t.low as u64;
    Some((ticks(k).saturating_add(ticks(u))) / 10)
}

#[cfg(windows)]
fn publish(view: &mut mapping::View, samples: &[f32], id: u64, generation: u64) -> anyhow::Result<usize> {
    use ner_decoder::audio_stage_trace as trace;
    if !trace::pipeline_enabled() { return view.write(samples); }
    trace::pipeline_event("shared_memory_write_start", || serde_json::json!({
        "id":id,"generation":generation,"bytes":samples.len()*4
    }));
    let start = std::time::Instant::now();
    let cpu = thread_cpu_us();
    let result = view.write(samples);
    let cpu_us = cpu.zip(thread_cpu_us()).map(|(a,b)| b.saturating_sub(a));
    let wall_us = start.elapsed().as_micros() as u64;
    trace::pipeline_event("shared_memory_published", || serde_json::json!({
        "id":id,"generation":generation,"bytes":result.as_ref().ok(),
        "write_wall_us":wall_us,"write_thread_cpu_us":cpu_us
    }));
    result
}

// Qualification only. No desktop reader uses this entry point.
#[cfg(all(windows, debug_assertions))]
fn qualify_replay(schedule: &Path, mode: &str, mapping_name: &str) -> anyhow::Result<()> {
    use ner_decoder::audio_stage_trace as trace;
    use std::collections::HashMap;
    anyhow::ensure!(matches!(mode, "decode" | "publish" | "both"), "invalid replay mode");
    let rows: Vec<serde_json::Value> = serde_json::from_reader(std::fs::File::open(schedule)?)?;
    anyhow::ensure!(rows.len() <= 2000, "replay too large");
    let mut view = mapping::View::open(mapping_name, MAX_MAPPING)?;
    let mut templates: HashMap<String, Vec<f32>> = HashMap::new();
    if mode == "publish" {
        // Decode one representative per source before the timed interval.
        let mut largest: HashMap<String, &serde_json::Value> = HashMap::new();
        for row in &rows {
            let path = row["path"].as_str().ok_or_else(|| anyhow::anyhow!("missing path"))?.to_owned();
            let bytes = row["bytes"].as_u64().unwrap_or(0);
            if largest.get(&path).is_none_or(|old| old["bytes"].as_u64().unwrap_or(0) < bytes) {
                largest.insert(path, row);
            }
        }
        for (path, row) in largest {
            let bytes = usize::try_from(row["bytes"].as_u64().unwrap_or(0))?;
            anyhow::ensure!(bytes > 0 && bytes <= MAX_MAPPING && bytes % 4 == 0, "invalid replay size");
            let pcm = decode(row, &|| false)?;
            anyhow::ensure!(!pcm.samples.is_empty(), "empty representative PCM");
            let count = bytes / 4;
            let data = pcm.samples.iter().copied().cycle().take(count).collect();
            templates.insert(path, data);
        }
    }
    println!("{}", serde_json::json!({"ready":true,"mode":mode,"requests":rows.len()}));
    io::stdout().flush()?;
    let mut signal = String::new();
    io::stdin().read_line(&mut signal)?;
    anyhow::ensure!(signal.trim() == "go", "missing replay start");
    trace::pipeline_event("replay_begin", || serde_json::json!({"mode":mode}));
    let origin = std::time::Instant::now();
    let mut completed = 0usize;
    let mut errors = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let offset = row["offset_ms"].as_u64().ok_or_else(|| anyhow::anyhow!("missing offset"))?;
        let due = origin + std::time::Duration::from_millis(offset);
        if let Some(delay) = due.checked_duration_since(std::time::Instant::now()) {
            std::thread::sleep(delay);
        }
        let lateness = std::time::Instant::now().saturating_duration_since(due).as_micros() as u64;
        let result = (|| -> anyhow::Result<()> {
            if mode == "publish" {
                let path = row["path"].as_str().ok_or_else(|| anyhow::anyhow!("missing path"))?;
                let count = usize::try_from(row["bytes"].as_u64().unwrap_or(0))? / 4;
                let samples = templates.get(path).ok_or_else(|| anyhow::anyhow!("missing template"))?;
                anyhow::ensure!(count <= samples.len(), "invalid template length");
                publish(&mut view, &samples[..count], index as u64, 1)?;
            } else {
                trace::pipeline_event("replay_decode_start", || serde_json::json!({"index":index}));
                let pcm = decode(row, &|| false)?;
                trace::pipeline_event("replay_decode_end", || serde_json::json!({"index":index}));
                if mode == "both" {
                    publish(&mut view, &pcm.samples, index as u64, 1)?;
                } else {
                    std::hint::black_box(&pcm.samples);
                }
            }
            Ok(())
        })();
        if let Err(error) = result { errors.push(format!("{index}: {error:#}")); }
        else { completed += 1; }
        trace::pipeline_event("replay_request_done", || serde_json::json!({
            "index":index,"lateness_us":lateness
        }));
    }
    trace::pipeline_event("replay_end", || serde_json::json!({"completed":completed,"errors":errors.len()}));
    println!("{}", serde_json::json!({"completed":completed,"errors":errors,
        "elapsed_ms":origin.elapsed().as_millis()}));
    Ok(())
}

#[cfg(windows)]
fn serve() -> anyhow::Result<()> {
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut output = io::BufWriter::new(io::stdout().lock());
    loop {
        let mut line = Vec::new();
        (&mut input)
            .take(MAX_REQUEST as u64 + 1)
            .read_until(b'\n', &mut line)?;
        if line.is_empty() {
            break;
        }
        anyhow::ensure!(
            line.len() <= MAX_REQUEST && line.last() == Some(&b'\n'),
            "invalid request line"
        );
        let request: serde_json::Value = serde_json::from_slice(&line)?;
        let id = request["id"]
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("missing id"))?;
        let generation = request["generation"]
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("missing generation"))?;
        ner_decoder::audio_stage_trace::pipeline_event("worker_accept", ||
            serde_json::json!({"id":id,"generation":generation}));
        // Qualification handshake lets the supervisor cancel an in-flight job.
        serde_json::to_writer(
            &mut output,
            &serde_json::json!({
                "id": id, "generation": generation, "stage": "started"
            }),
        )?;
        output.write_all(b"\n")?;
        output.flush()?;
        let cancellation = cancellation::Event::open(&request)?;
        let cancelled = || cancellation.as_ref().is_some_and(|event| event.signalled());
        if let Some(delay) = request["qualification_delay_ms"].as_u64() {
            anyhow::ensure!(delay <= 2000, "qualification delay too long");
            let until = std::time::Instant::now() + std::time::Duration::from_millis(delay);
            while std::time::Instant::now() < until && !cancelled() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        let result = (|| -> anyhow::Result<serde_json::Value> {
            let name = request["mapping"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("missing mapping"))?;
            let size = usize::try_from(
                request["capacity"]
                    .as_u64()
                    .ok_or_else(|| anyhow::anyhow!("missing capacity"))?,
            )?;
            let mut view = mapping::View::open(name, size)?;
            ner_decoder::audio_stage_trace::pipeline_event("decode_start", ||
                serde_json::json!({"id":id,"generation":generation}));
            let decoded = decode(&request, &cancelled);
            ner_decoder::audio_stage_trace::pipeline_event("decode_end", ||
                serde_json::json!({"id":id,"generation":generation,"ok":decoded.is_ok()}));
            let pcm = decoded?;
            let bytes = publish(&mut view, &pcm.samples, id, generation)?;
            Ok(
                serde_json::json!({"id": id, "generation": generation, "ok": true,
                "sample_rate": pcm.sample_rate, "channels": pcm.channels,
                "start_ms": pcm.start_ms, "samples": pcm.samples.len(), "bytes": bytes}),
            )
        })();
        let response = result.unwrap_or_else(|e| serde_json::json!({
            "id": id, "generation": generation, "ok": false, "error": format!("{e:#}"),
            "no_audio": e.downcast_ref::<ner_decoder::gstreamer_audio::NoAudioStream>().is_some()
        }));
        serde_json::to_writer(&mut output, &response)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
}

fn main() {
    #[cfg(all(windows, debug_assertions))]
    {
        let args: Vec<_> = std::env::args().collect();
        if args.get(1).is_some_and(|v| v == "--qualify-replay") {
            let result = if args.len() == 5 {
                qualify_replay(Path::new(&args[2]), &args[3], &args[4])
            } else { Err(anyhow::anyhow!("expected schedule, mode and mapping")) };
            if let Err(error) = result { eprintln!("{error:#}"); std::process::exit(1); }
            return;
        }
    }
    let result = if std::env::args().any(|a| a == "--serve") {
        #[cfg(windows)]
        {
            serve()
        }
        #[cfg(not(windows))]
        {
            anyhow::bail!("persistent mapping qualification requires Windows");
        }
    } else {
        once()
    };
    if let Err(error) = result {
        eprintln!("audio worker: {error:#}");
        std::process::exit(1);
    }
}
