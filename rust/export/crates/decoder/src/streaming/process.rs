use std::collections::VecDeque;
use std::io::Read;
use std::process::{ChildStdout, Command as StdCommand, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, RwLock};

use anyhow::{Context, Result};
use tracing::debug;

use crate::{
    find_ffmpeg, kill_child_tree, FrameProvider, VideoFrame, VideoProvider, FFMPEG_DECODE_TIMEOUT,
};

use super::types::*;

/// Host-supplied containment for decoder-spawned children: assign `pid` to a
/// kill-on-job-close job so the OS terminates the child when the host
/// process exits for any reason (including a hard kill that cannot run
/// `Drop`). Returns whether assignment succeeded.
///
/// The decoder crate deliberately carries no Windows dependency: the shell
/// owns the job-object mechanism and registers it here once at startup.
/// Hosts that never register get [`ContainmentOutcome::NoHook`] and rely on
/// graceful kill/reap alone — containment is best-effort hardening layered
/// over the existing teardown, never a replacement for it.
pub type ChildContainmentHook = fn(u32) -> bool;

static CHILD_CONTAINMENT_HOOK: RwLock<Option<ChildContainmentHook>> = RwLock::new(None);

/// Install (or clear, with `None`) the child containment hook. Called once
/// by the host at startup, before any streaming child can spawn;
/// last-write-wins so a host cannot stack hooks.
pub fn register_child_containment_hook(hook: Option<ChildContainmentHook>) {
    *CHILD_CONTAINMENT_HOOK
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = hook;
}

/// Whether a containment hook is currently registered.
pub fn child_containment_registered() -> bool {
    CHILD_CONTAINMENT_HOOK
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_some()
}

/// Outcome of [`contain_child_process`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainmentOutcome {
    /// No hook registered: containment unavailable on this host.
    NoHook,
    /// The hook assigned the child to kill-on-job-close containment.
    Assigned,
    /// A hook is registered but assignment failed. Graceful kill/reap and
    /// thread joins still apply; the caller logs the failure.
    Failed,
}

/// Contain one spawned child through the registered hook, if any.
pub fn contain_child_process(pid: u32) -> ContainmentOutcome {
    let hook = *CHILD_CONTAINMENT_HOOK
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match hook {
        None => ContainmentOutcome::NoHook,
        Some(hook) => {
            if hook(pid) {
                ContainmentOutcome::Assigned
            } else {
                ContainmentOutcome::Failed
            }
        }
    }
}

/// Whether a new window must pass the aggregate admission gate before
/// spawning, or is admitted unconditionally (canonical precision path)
/// while still counting toward the aggregate total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlobalAdmission {
    Gated,
    Essential,
}

impl StreamingVideoProvider {
    /// True when the installed render-generation flag (if any) has been set:
    /// the worker already targets a newer frame, so a parked wait must abort
    /// instead of consuming its timeout. A dead weak reference (flag dropped)
    /// or no flag means "wait normally".
    pub(crate) fn cancel_requested(&self) -> bool {
        self.cancel_flag
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    /// Park the live child (if any): take it out under a short lock, tear it
    /// down with no lock held. Used when a wait is superseded or falls back
    /// so the next request reopens lazily instead of inheriting a dead child
    /// â€” without ever parking a lock-holder on thread joins.
    pub(crate) fn park_stream(&self) {
        let _ensure = self.ensure_lock.lock().unwrap_or_else(|p| p.into_inner());
        // The dedicated canonical child is private to the canonical path and
        // is not part of `state`: kill it here so it can never outlive the
        // provider or a fallback transition.
        if let Some(mut canonical) = self.canonical_stream.lock().unwrap().take() {
            Self::kill_stream(&mut canonical);
        }
        let old = {
            let mut state = lock_state(&self.state, "park_stream");
            match std::mem::replace(&mut *state, StreamState::Idle) {
                StreamState::Live(streams) => Some(streams),
                StreamState::Idle => None,
            }
        };
        if let Some(mut streams) = old {
            for stream in &mut streams {
                Self::kill_stream(stream);
            }
        }
    }

    /// Spawn the ffmpeg child positioned at `seek_ms` and start its reader.
    /// Frame 0 of the pipe is the frame at `seek_ms` (input `-ss`, same
    /// mechanism as the proven single-frame path â€” verified by oracle tests).
    ///
    /// No `-hwaccel auto`: hardware decoders (d3d11va/qsv/â€¦) produce slightly
    /// different pixel bytes than the software decoder, which would break the
    /// pixel-exact match with the single-frame path (oracle tests). Software
    /// decode on both paths keeps every frame identical, frame for frame.
    ///
    /// `consumer` names the clip the window belongs to; an empty string is
    /// the legacy, consumer-less window.
    pub(crate) fn spawn_stream(
        &self,
        seek_ms: f64,
        consumer: &str,
        cause: ner_protocol::perf::RespawnCause,
    ) -> Result<Stream> {
        let decode_config = *self.decode_config.lock().unwrap();
        let (stream_w, stream_h) =
            crate::preview_stream_dimensions_with(self.width, self.height, decode_config);
        self.spawn_stream_inner(
            seek_ms,
            consumer,
            cause,
            StreamPixelFormat::Rgba8,
            (stream_w, stream_h),
            PREFETCH_CAP,
            GlobalAdmission::Gated,
        )
    }

    /// Spawn the dedicated canonical child at the source geometry, delivering
    /// integer 16-bit RGBA. Owned exclusively by the canonical path (see
    /// `streaming/canonical.rs`); never part of the live window pool.
    pub(crate) fn spawn_canonical_stream(&self, seek_ms: f64) -> Result<Stream> {
        self.spawn_timed_canonical_stream(seek_ms, StreamPixelFormat::Rgba16)
    }

    pub(crate) fn spawn_timed_canonical_stream(
        &self, seek_ms: f64, format: StreamPixelFormat,
    ) -> Result<Stream> {
        let (stream_w, stream_h) = self.canonical_dimensions(format);
        let frame_bytes = stream_w as usize * stream_h as usize * format.bytes_per_pixel();
        self.spawn_stream_inner(
            seek_ms,
            "",
            ner_protocol::perf::RespawnCause::RequestedSeek {
                from: ner_protocol::perf::StillSourceRef::from_source_ms(seek_ms),
                to: ner_protocol::perf::StillSourceRef::from_source_ms(seek_ms),
                generation: 0,
            },
            format,
            (stream_w, stream_h),
            canonical_stream_capacity(frame_bytes),
            GlobalAdmission::Essential,
        )
    }

    pub(crate) fn canonical_dimensions(&self, format: StreamPixelFormat) -> (u32, u32) {
        if format == StreamPixelFormat::Rgba8 && !self.sequential_fetch.load(Ordering::Relaxed) {
            crate::preview_stream_dimensions_with(self.width, self.height, self.decode_config())
        } else {
            (self.width, self.height)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_stream_inner(
        &self,
        seek_ms: f64,
        consumer: &str,
        cause: ner_protocol::perf::RespawnCause,
        format: StreamPixelFormat,
        (stream_w, stream_h): (u32, u32),
        max_buffered_frames: usize,
        global_admission: GlobalAdmission,
    ) -> Result<Stream> {
        let ffmpeg = find_ffmpeg()?;
        // v13 Phase 1: the cause is attached at the DECISION point and carried
        // into the spawn. The provider's own counter counts every spawn; the
        // first is an Initial open, later ones are attributed Respawns.
        let prior_restarts = self.restarts.load(Ordering::Relaxed);
        let open_kind = if prior_restarts == 0 {
            ner_protocol::perf::DecoderOpenKind::Initial
        } else {
            ner_protocol::perf::DecoderOpenKind::Respawn(cause)
        };
        // Stage C: record the typed config and FFmpeg output dimensions at the
        // ACTUAL spawn site, before any inference from source metadata.
        if ner_protocol::perf::perf().is_enabled() {
            ner_protocol::perf::perf().record_decode(ner_protocol::perf::DecodeSample {
                event_kind: "spawn".to_string(),
                provider_key: consumer.to_string(),
                source_w: self.width,
                source_h: self.height,
                spawn_w: stream_w,
                spawn_h: stream_h,
                max_edge: stream_w.max(stream_h),
                seek_ms,
                at_ms: ner_protocol::perf::now_ms(),
                decoder_open_kind: Some(open_kind),
                target_source_media_us: (seek_ms * 1000.0) as i64,
                requested_source_ms: seek_ms,
                stream_seek_source_ms: seek_ms,
                ..Default::default()
            });
        }
        // Aggregate admission (Phase 4.2): the per-provider limit bounds one
        // provider; this gate bounds ALL simultaneously live streaming
        // children across providers. The guard moves into the Stream on
        // success and releases on every early-error return via Drop, so a
        // failed spawn can never leak a slot. Essential admissions (the
        // canonical precision path) are counted but never denied.
        let window_guard = match global_admission {
            GlobalAdmission::Gated => {
                let ceiling = global_live_stream_ceiling(
                    ner_protocol::resource_pressure::current_pressure_tier(),
                );
                match GlobalWindowGuard::try_acquire(&GLOBAL_WINDOW_LIMITER, ceiling) {
                    Some(guard) => guard,
                    None => {
                        self.capacity_deferrals.fetch_add(1, Ordering::Relaxed);
                        ner_protocol::perf::perf().decoder_capacity_deferred();
                        return Err(anyhow::anyhow!(
                            "{CAPACITY_EXHAUSTED}: global live-window ceiling ({ceiling}) \
                             reached across providers; the request for {seek_ms} ms is DEFERRED"
                        ));
                    }
                }
            }
            GlobalAdmission::Essential => GlobalWindowGuard::counted(&GLOBAL_WINDOW_LIMITER),
        };
        let seek_sec = (seek_ms / 1000.0).max(0.0);
        let mut cmd = StdCommand::new(&ffmpeg);
        crate::ffmpeg::no_window::no_window(&mut cmd);
        let timed = true;
        cmd.arg("-hide_banner")
            .arg("-nostats")
            .arg("-loglevel")
            .arg(if timed { "info" } else { "error" });
        if timed {
            // Seek to the preceding keyframe and preserve the presentation
            // clock. Accurate seek would discard the frame covering the target.
            cmd.arg("-copyts").arg("-start_at_zero").arg("-noaccurate_seek");
        }

        // Per-source decode policy, chosen ONCE at provider open from the
        // source's codec/profile/pixel format/geometry, the resolved FFmpeg
        // build's advertised `-hwaccels` and an explicit override. Respawns
        // reuse it: no repeated device probing, no blind hardware selection.
        // Sole exception: the HW→SW demotion latch (`maybe_demote_hw`),
        // which after repeated zero-frame startup deaths at the stall cap
        // forces software for this provider's lifetime.
        //
        // The frame contract is `-f rawvideo -pix_fmt rgba` on stdout, so a HW
        // surface must be downloaded to CPU — the measured reason HW decode
        // ran at 0.21x end-to-end. Software is therefore the default for every
        // source; HW is only reachable via an explicit, capability-validated
        // override (see `choose_source_decode_policy`).
        // HW→SW demotion latch wins over the original policy selection:
        // after repeated zero-frame startup deaths at the stall cap, every
        // later spawn in this provider's lifetime is software.
        match effective_hwaccel(&self.decode_policy, self.hw_demoted.load(Ordering::Relaxed)) {
            Some(backend) => {
                cmd.arg("-hwaccel").arg(backend);
                tracing::info!(
                    target: "ner_decoder",
                    backend,
                    reason = self.decode_policy.reason,
                    "per-source decode policy: hardware (explicit opt-in)"
                );
            }
            None => {
                // Software decode keeps the bounded thread count from the
                // policy (1..=4, tunable via OCTAVIUS_CPU_DECODE_THREADS).
                // `-threads 0` is never used: unbounded fan-out was observed
                // to exhaust the heap on memory-constrained machines.
                cmd.arg("-threads")
                    .arg(self.decode_policy.threads.to_string());
            }
        }

        cmd.arg("-ss")
            .arg(format!("{seek_sec:.6}"))
            .arg("-i")
            .arg(&self.path);

        if timed {
            let filter = if stream_w != self.width || stream_h != self.height {
                format!("scale={stream_w}:{stream_h},showinfo=checksum=0")
            } else {
                "showinfo=checksum=0".to_owned()
            };
            cmd.arg("-map").arg("0:v:0").arg("-an").arg("-sn").arg("-dn")
                .arg("-vf").arg(filter)
                .arg("-fps_mode").arg("passthrough");
        } else if stream_w != self.width || stream_h != self.height {
            cmd.arg("-vf").arg(format!("scale={stream_w}:{stream_h}"));
        }

        cmd.arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg(format.ffmpeg_pix_fmt())
            .arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().context("streaming ffmpeg spawn failed")?;
        // Hard-exit containment (Phase 4.2): hand the child to the host's
        // kill-on-job-close job, if one is registered, before starting any
        // plumbing threads. Failure is logged, never fatal — graceful
        // kill/reap below remains the primary teardown.
        match contain_child_process(child.id()) {
            ContainmentOutcome::Assigned | ContainmentOutcome::NoHook => {}
            ContainmentOutcome::Failed => {
                tracing::warn!(
                    target: "ner_decoder",
                    pid = child.id(),
                    "streaming child could not be assigned to kill-on-job-close containment; \
                     graceful kill/reap still applies"
                );
            }
        }
        let stdout: ChildStdout = child.stdout.take().context("streaming stdout not piped")?;
        let mut stderr = child.stderr.take().context("streaming stderr not piped")?;
        let (pts_sender, pts_receiver) = if timed {
            let (sender, receiver) = std::sync::mpsc::sync_channel(64);
            (Some(sender), Some(receiver))
        } else {
            (None, None)
        };
        // Drain stderr so the child can never block on a full pipe (same
        // rationale as `run_ffmpeg_bounded`). A failed drain thread is a
        // hard spawn failure: keeping the child would let it stall on a
        // full stderr pipe with nobody reading.
        let stderr_handle = match std::thread::Builder::new()
            .name("ffmpeg-stream-stderr".into())
            .spawn(move || {
                if let Some(sender) = pts_sender {
                    super::pts::drain_timestamps(stderr, sender);
                } else {
                    let _ = std::io::copy(&mut stderr, &mut std::io::sink());
                }
            }) {
            Ok(handle) => Some(handle),
            Err(error) => {
                kill_child_tree(&mut child);
                return Err(error).context("streaming stderr drain spawn failed");
            }
        };
        let frame_duration_ms = self.frame_duration_ms();
        let shared = Arc::new(Shared {
            buf: Mutex::new(VecDeque::new()),
            free_buffers: Mutex::new(Vec::new()),
            pixel_format: format,
            cvar: Condvar::new(),
            shutdown: Mutex::new(false),
            dead: Mutex::new(false),
            next_pts_ms: Mutex::new(seek_ms),
            pushed: Mutex::new(0),
            last_served_ms: Mutex::new(seek_ms - frame_duration_ms),
            first_pts_ms: seek_ms,
            served_count: Mutex::new(0),
            frame_duration_ms,
            width: stream_w,
            height: stream_h,
            spawned_at: std::time::Instant::now(),
            last_frame_produced_at: Mutex::new(None),
            last_frame_consumed_at: Mutex::new(None),
            last_produced_pts_ms: Mutex::new(None),
            buffer_high_watermark: std::sync::atomic::AtomicUsize::new(0),
            dropped_stale: std::sync::atomic::AtomicU64::new(0),
            reanchor_target_ms: Mutex::new(None),
        });
        let frame_bytes = stream_w as usize * stream_h as usize * format.bytes_per_pixel();
        let reader_shared = Arc::clone(&shared);
        let reader = std::thread::Builder::new()
            .name("ffmpeg-stream-reader".into())
            .spawn(move || reader_loop(stdout, reader_shared, frame_bytes, max_buffered_frames, pts_receiver));
        let reader = match reader {
            Ok(handle) => handle,
            Err(e) => {
                kill_child_tree(&mut child);
                return Err(e).context("streaming reader spawn failed");
            }
        };
        // The provider's own restart counter counts every spawn, including the
        // first. The GLOBAL counter separates the two: an open is a stream
        // coming up, a restart is an open that replaces a previous one. That
        // distinction is what makes "the live path kills and respawns the
        // child" visible as a number instead of an inference.
        self.restarts.fetch_add(1, Ordering::Relaxed);
        ner_protocol::perf::perf().decoder_opened();
        if prior_restarts > 0 {
            ner_protocol::perf::perf().decoder_restarted();
        }
        // Additive cause attribution. The existing counters above are kept
        // byte-for-byte identical so Phase 1 stays behaviour-neutral.
        ner_protocol::perf::perf().note_decoder_open_kind(open_kind);
        debug!(
            target: "native_preview",
            seek_ms = seek_ms,
            consumer = consumer,
            restarts = self.stream_restarts(),
            "video.stream-open",
        );
        Ok(Stream {
            canonical_last_request: None,
            canonical_held: None,
            child,
            reader: Some(reader),
            stderr: stderr_handle,
            shared,
            consumer: consumer.to_string(),
            _opened_at_read_seq: self.read_seq.load(Ordering::Relaxed),
            window_guard: Some(window_guard),
        })
    }

    /// Signal shutdown, kill the child tree, and join the plumbing threads.
    /// Reader threads exit on EOF once the child is gone, so the joins are
    /// bounded by process teardown, not by decode work.
    pub(crate) fn kill_stream(stream: &mut Stream) {
        *stream.shared.shutdown.lock().unwrap() = true;
        stream.shared.cvar.notify_all();
        kill_child_tree(&mut stream.child);
        if let Some(handle) = stream.reader.take() {
            let _ = handle.join();
        }
        if let Some(handle) = stream.stderr.take() {
            let _ = handle.join();
        }
        // The child is dead and its threads joined: return the aggregate
        // window slot now (the guard's Drop remains the backstop).
        if let Some(guard) = &stream.window_guard {
            guard.release();
        }
        // The decoder cursor is gone: the child is dead and the reader has
        // stopped. The live level drops here so a report shows decoders that
        // are ACTUALLY open, not decoders that were ever opened.
        ner_protocol::perf::perf().decoder_closed();
    }

    /// Random-access fallback through the proven single-frame path (same
    /// module tree, so `VideoProvider`'s private decode is directly reusable â€”
    /// no logic duplicated). Failure surfaces as `Err`: the renderer then
    /// reports the clip skipped instead of painting a fabricated frame.
    ///
    /// The fallback decoder is PERSISTENT (built once from this stream's own
    /// probe, reused across calls): its end-of-stream floor and held final
    /// frame survive between tail ticks, so only the first request past the
    /// last decodable frame pays for discovery and every later one serves the
    /// cached final frame with zero spawns.
    pub(crate) fn single_frame_fallback(&self, target_ms: f64) -> Result<VideoFrame> {
        // Known-dead tail: skip the 3-attempt ladder (every rung is a
        // guaranteed zero-byte spawn at a timestamp with no frame) and decode
        // one frame earlier directly. The served PTS names the older frame â€”
        // the same approximation hold-last-frame already returns, and the
        // caller memoizes it under the requested index exactly as before.
        let eff_target = match self.dead_tail_from() {
            Some(dead_from) if target_ms >= dead_from => {
                let stepped = self.dead_tail_step_back(target_ms);
                debug!(
                    target: "native_preview",
                    requested_source_ms = target_ms,
                    stepped_target_ms = stepped,
                    dead_tail_from_ms = dead_from,
                    "video.tail-known-dead-skipping-ladder",
                );
                stepped
            }
            _ => target_ms,
        };
        let config = self.decode_config();
        // The fallback ladder is part of the same supersede-able wait:
        // forward the installed flag so a mid-fallback supersede aborts
        // between rungs instead of after the whole rescue decode.
        let live = self
            .cancel_flag
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .and_then(|weak| weak.upgrade());
        let outcome = {
            let mut slot = self
                .fallback
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if slot.as_ref().is_some_and(|provider| provider.decode_config() != config) {
                *slot = None;
            }
            let persistent = slot.get_or_insert_with(|| {
                let provider = VideoProvider::from_parts_with_last_pts(
                    self.width,
                    self.height,
                    self.duration_ms,
                    self.fps,
                    self.path.clone(),
                    self.last_pts_ms,
                )
                .with_color(self.color.clone());
                provider.set_decode_config(config);
                Arc::new(provider)
            });
            // The slot lock is held across this decode: concurrent fallback
            // decodes for the SAME asset serialize instead of each spawning
            // ffmpeg (thundering herd on one dead tail), while different
            // assets use different providers and never contend. Live peeks
            // never take this lock (they clone the Arc out first), so the
            // serialization cannot stall the render thread.
            persistent.set_cancel_flag(live);
            let outcome =
                persistent.decode_frame_sync_with_timeout(eff_target, FFMPEG_DECODE_TIMEOUT);
            // Never leak this generation's flag into the next render: a stale
            // installed flag would abort an unrelated future decode.
            persistent.set_cancel_flag(None);
            outcome
        };
        outcome
    }
}

pub(crate) fn reader_loop(
    mut stdout: ChildStdout,
    shared: Arc<Shared>,
    frame_bytes: usize,
    max_buffered_frames: usize,
    pts_receiver: Option<std::sync::mpsc::Receiver<f64>>,
) {
    loop {
        {
            let mut buf = shared.buf.lock().unwrap();
            while buf.len() >= max_buffered_frames && !*shared.shutdown.lock().unwrap() {
                buf = shared.cvar.wait(buf).unwrap();
            }
            if *shared.shutdown.lock().unwrap() {
                return;
            }
        }
        let mut data = {
            let mut pool = shared.free_buffers.lock().unwrap();
            match pool.pop() {
                Some(buf) if buf.len() == frame_bytes => buf,
                _ => {
                    let mut v = Vec::new();
                    if let Err(err) = v.try_reserve_exact(frame_bytes) {
                        ner_protocol::resource_pressure::record_allocation_pressure(
                            ner_protocol::resource_pressure::AllocationPressure {
                                tag: "decoder_streaming_reader",
                                requested_bytes: frame_bytes,
                            },
                        );
                        tracing::error!(
                            target: "native_preview",
                            subsystem = "decoder_streaming_reader",
                            requested_bytes = frame_bytes,
                            width = shared.width,
                            height = shared.height,
                            purpose = "stream_frame_buffer",
                            error = %err,
                            "memory allocation failed in streaming reader; marking stream dead"
                        );
                        *shared.dead.lock().unwrap() = true;
                        shared.cvar.notify_all();
                        return;
                    }
                    v.resize(frame_bytes, 0);
                    v
                }
            }
        };
        match stdout.read_exact(&mut data) {
            Ok(()) => {
                let pts_ms = if let Some(receiver) = &pts_receiver {
                    match receiver.recv() {
                        Ok(pts) => pts,
                        Err(_) => {
                            *shared.dead.lock().unwrap() = true;
                            shared.cvar.notify_all();
                            return;
                        }
                    }
                } else {
                    let mut next = shared.next_pts_ms.lock().unwrap();
                    let pts = *next;
                    *next += shared.frame_duration_ms;
                    pts
                };
                {
                    let mut buf = shared.buf.lock().unwrap();
                    if *shared.shutdown.lock().unwrap() {
                        return;
                    }
                    buf.push_back(VideoFrame {
                        width: shared.width,
                        height: shared.height,
                        data,
                        pts_ms,
                        synthetic: false,
                    });
                    let depth = buf.len();
                    shared
                        .buffer_high_watermark
                        .fetch_max(depth, std::sync::atomic::Ordering::Relaxed);
                    *shared.pushed.lock().unwrap() += 1;
                    *shared.last_frame_produced_at.lock().unwrap() = Some(std::time::Instant::now());
                    *shared.last_produced_pts_ms.lock().unwrap() = Some(pts_ms);
                }
                shared.cvar.notify_one();
            }
            Err(_) => {
                *shared.dead.lock().unwrap() = true;
                shared.cvar.notify_all();
                return;
            }
        }
    }
}

#[cfg(test)]
mod software_decode_threads_tests {
    use super::*;

    #[test]
    fn streaming_policy_cpu_threads_are_bounded() {
        // The spawn now takes the thread count from the per-source policy;
        // pin the same invariant here so it cannot regress to `-threads 0`.
        let policy = crate::choose_source_decode_policy(
            &crate::SourceDecodeInfo::default(),
            &Default::default(),
            None,
        );
        assert!((1..=4).contains(&policy.threads), "streaming ffmpeg must not use all cores");
    }
}
