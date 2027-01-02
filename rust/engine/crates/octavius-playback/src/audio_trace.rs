//! Opt-in, bounded diagnostic journal. Producers never wait for the reader.
//! The device callback records buffer handoff, not hardware playback.
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::io::{BufWriter, Write};
use std::time::{SystemTime, UNIX_EPOCH};
use std::time::{Duration, Instant};

const CAPACITY: u64 = 16_384;
const MAX_EVENTS: u64 = 250_000;
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Default, Serialize)]
pub(crate) struct Event {
    pub ns: u64,
    pub stage: &'static str,
    pub generation: u64,
    pub epoch: u64,
    pub transport_sequence: u64,
    pub block: u64,
    pub clip: u64,
    pub window: u64,
    pub source_start_x256: u64,
    pub source_end_x256: u64,
    pub ring_start: u64,
    pub ring_end: u64,
    pub output_start: u64,
    pub output_end: u64,
    pub flags: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<GateSnapshot>,
}

// Window states are 0=none, 1=pending, 2=preparing, 3=ready, 4=failed,
// 5=evicted, 6=whole-clip ready, 7=whole-clip unready. Guard bits are
// 1=not playing, 2=consumer generation mismatch, 4=priming.
#[derive(Clone, Copy, Default, Serialize)]
pub(crate) struct GateSnapshot {
    pub requested_frame: Option<u64>,
    pub requested_frame_known: bool,
    pub clip_revision: u64,
    pub window_start_frame: u64,
    pub window_end_frame: u64,
    pub window_state: u64,
    pub nearest_ready_window: Option<u64>,
    pub nearest_ready_start_frame: u64,
    pub nearest_ready_end_frame: u64,
    pub target_count: u64,
    pub ready: bool,
    pub playing: bool,
    pub buffering: bool,
    pub consumer_generation: u64,
    pub priming: bool,
    pub required_frames: u64,
    pub available_frames: u64,
    pub deficit_frames: u64,
    pub guard_mask: u64,
    // Bits identify guards actually evaluated on this path.
    pub guard_evaluated_mask: u64,
    // 0=pass, 1=not playing, 2=generation mismatch, 3=priming,
    // 4=readiness failed, 5=re-arm called, 6=armed, 7=still parked.
    pub reason: u64,
}

// A slot is published only after all fields are written. The reader advances
// tail only after copying it. Atomic fields avoid unsafe shared memory.
const FIELDS: usize = 35;
struct Slot {
    ready: AtomicU64,
    fields: [AtomicU64; FIELDS],
}
struct Journal {
    id: u64,
    origin: Instant,
    head: AtomicU64,
    tail: AtomicU64,
    dropped: AtomicU64,
    closed: AtomicBool,
    slots: Box<[Slot]>,
}

pub(crate) struct AudioTrace {
    journal: Arc<Journal>,
    pub transport_sequence: AtomicU64,
    pub output_frames: AtomicU64,
    pub next_block: AtomicU64,
    pub last_readiness: AtomicU64,
    pub last_gate: AtomicU64,
    pub last_callback_gate: AtomicU64,
}

impl AudioTrace {
    pub fn from_env() -> Option<Self> {
        if std::env::var_os("OCTAVIUS_SEEK_DEVICE_TRACE").as_deref()
            != Some(std::ffi::OsStr::new("1"))
        {
            return None;
        }
        let journal = Arc::new(Journal {
            id: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            origin: Instant::now(),
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            slots: (0..CAPACITY).map(|_| Slot {
                ready: AtomicU64::new(0),
                fields: std::array::from_fn(|_| AtomicU64::new(0)),
            }).collect(),
        });
        // A dedicated file avoids stderr backpressure and interleaved lines.
        // Each session owns its own file. Never overwrite an earlier trace.
        let mut path = std::env::var_os("OCTAVIUS_SEEK_DEVICE_TRACE_PATH")?;
        path.push(format!(".session-{}.jsonl", journal.id));
        let file = match std::fs::OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(file) => file,
            Err(e) => { eprintln!("[audio-device-trace] cannot open trace: {e}"); return None; }
        };
        let origin_unix_ns = SystemTime::now().duration_since(UNIX_EPOCH)
            .unwrap_or_default().as_nanos().min(u64::MAX as u128) as u64;
        let origin_unix_ns = origin_unix_ns.saturating_sub(
            journal.origin.elapsed().as_nanos().min(u64::MAX as u128) as u64
        );
        let reader = Arc::clone(&journal);
        if std::thread::Builder::new().name("audio-trace".into()).spawn(move || {
            let mut out = BufWriter::new(file);
            let _ = writeln!(out, "{}", serde_json::json!({
                "session": reader.id, "stage": "journal_start", "origin_unix_ns": origin_unix_ns
            }));
            let mut tail = 0;
            let mut last_dropped = 0;
            let mut last_report = Instant::now();
            loop {
                while tail < reader.head.load(Ordering::Acquire) {
                    let slot = &reader.slots[(tail % CAPACITY) as usize];
                    if slot.ready.load(Ordering::Acquire) != tail + 1 { break; }
                    let v: [u64; FIELDS] = std::array::from_fn(|i| slot.fields[i].load(Ordering::Relaxed));
                    let stage = match v[1] {
                        1 => "seek_accepted", 2 => "plan_flush", 3 => "plan_adopted",
                        4 => "window_ready", 5 => "window_rejected", 6 => "window_adopted",
                        7 => "ring_insert", 8 => "callback_consume", 9 => "device_buffer_ready_submission_unconfirmed",
                        10 => "window_prepare_start", 11 => "window_cancelled",
                        13 => "pcm_block_ready", 14 => "ring_insert_rejected",
                        15 => "readiness_change", 16 => "play_at_requested",
                        17 => "readiness_gate", 18 => "callback_gate",
                        19 => "rearm_enter", 20 => "rearm_result",
                        21 => "startup_admission_armed", 22 => "startup_audio_eligible",
                        23 => "startup_stale_rejected", 24 => "device_init_begin",
                        25 => "device_ready", 26 => "first_device_callback", 27 => "transport_started", 28 => "first_valid_device_cursor",
                        29 => "qualification_stale_plan_injected",
                        _ => "unknown",
                    };
                    let gate = if matches!(v[1], 17..=20) {
                        Some(GateSnapshot {
                            requested_frame: (v[15] != u64::MAX).then_some(v[15]),
                            clip_revision: v[16], window_start_frame: v[17], window_end_frame: v[18],
                            window_state: v[19], target_count: v[20], ready: v[21] != 0,
                            playing: v[22] != 0, buffering: v[23] != 0, consumer_generation: v[24],
                            priming: v[25] != 0, required_frames: v[26], available_frames: v[27],
                            deficit_frames: v[26].saturating_sub(v[27]),
                            guard_mask: v[28], reason: v[29],
                            requested_frame_known: v[30] != 0,
                            nearest_ready_window: (v[31] != u64::MAX).then_some(v[31]),
                            nearest_ready_start_frame: v[32], nearest_ready_end_frame: v[33],
                            guard_evaluated_mask: v[34],
                        })
                    } else { None };
                    let event = Event {
                        ns: v[0], stage, generation: v[2], epoch: v[3],
                        transport_sequence: v[4], block: v[5], clip: v[6], window: v[7],
                        source_start_x256: v[8], source_end_x256: v[9],
                        ring_start: v[10], ring_end: v[11], output_start: v[12],
                        output_end: v[13], flags: v[14], gate,
                    };
                    if writeln!(out, "{}", serde_json::json!({"session": reader.id, "event": event})).is_err() {
                        eprintln!("[audio-device-trace] file write failed");
                        return;
                    }
                    tail += 1;
                    reader.tail.store(tail, Ordering::Release);
                }
                let dropped = reader.dropped.load(Ordering::Relaxed);
                if dropped != last_dropped && (last_report.elapsed() >= Duration::from_secs(1) || reader.closed.load(Ordering::Acquire)) {
                    let _ = writeln!(out, "{}", serde_json::json!({"session": reader.id, "dropped": dropped}));
                    last_dropped = dropped;
                    last_report = Instant::now();
                }
                if out.flush().is_err() {
                    eprintln!("[audio-device-trace] file flush failed");
                    return;
                }
                if reader.closed.load(Ordering::Acquire) && tail == reader.head.load(Ordering::Acquire) { break; }
                std::thread::sleep(Duration::from_millis(20));
            }
        }).is_err() {
            eprintln!("[audio-device-trace] could not start diagnostic reader");
            return None;
        }
        Some(Self { journal, transport_sequence: AtomicU64::new(0), output_frames: AtomicU64::new(0), next_block: AtomicU64::new(1), last_readiness: AtomicU64::new(u64::MAX), last_gate: AtomicU64::new(u64::MAX), last_callback_gate: AtomicU64::new(u64::MAX) })
    }

    pub fn timestamp_ns(&self, at: Instant) -> u64 {
        at.saturating_duration_since(self.journal.origin).as_nanos().min(u64::MAX as u128) as u64
    }

    // One reservation attempt. Contention or a full journal drops the event
    // and increments a counter. No locks, allocation, I/O, or retry on callback.
    pub fn record(&self, code: u64, e: Event) {
        let j = &self.journal;
        let head = j.head.load(Ordering::Relaxed);
        if head >= MAX_EVENTS || head.saturating_sub(j.tail.load(Ordering::Acquire)) >= CAPACITY ||
            j.head.compare_exchange(head, head + 1, Ordering::AcqRel, Ordering::Relaxed).is_err()
        {
            j.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let slot = &j.slots[(head % CAPACITY) as usize];
        let values = [
            j.origin.elapsed().as_nanos().min(u64::MAX as u128) as u64, code,
            e.generation, e.epoch, e.transport_sequence, e.block, e.clip, e.window,
            e.source_start_x256, e.source_end_x256, e.ring_start, e.ring_end,
            e.output_start, e.output_end, e.flags,
        ];
        for (field, value) in slot.fields.iter().zip(values) { field.store(value, Ordering::Relaxed); }
        if let Some(g) = e.gate {
            let values = [g.requested_frame.unwrap_or(u64::MAX), g.clip_revision,
                g.window_start_frame, g.window_end_frame, g.window_state, g.target_count,
                u64::from(g.ready), u64::from(g.playing), u64::from(g.buffering),
                g.consumer_generation, u64::from(g.priming), g.required_frames,
                g.available_frames, g.guard_mask, g.reason, u64::from(g.requested_frame_known),
                g.nearest_ready_window.unwrap_or(u64::MAX), g.nearest_ready_start_frame,
                g.nearest_ready_end_frame, g.guard_evaluated_mask];
            for (field, value) in slot.fields[15..].iter().zip(values) { field.store(value, Ordering::Relaxed); }
        }
        slot.ready.store(head + 1, Ordering::Release);
    }
}

impl Drop for AudioTrace {
    fn drop(&mut self) { self.journal.closed.store(true, Ordering::Release); }
}

// Stable only within this process. Computed on worker threads, never on the callback.
pub(crate) fn clip_key(id: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut h);
    h.finish()
}
