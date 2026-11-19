use std::collections::VecDeque;
use std::io::Read;
use std::process::{ChildStdout, Command as StdCommand, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex};

use anyhow::{Context, Result};
use tracing::debug;

use crate::{
    find_ffmpeg, kill_child_tree, FrameProvider, VideoFrame, VideoProvider, FFMPEG_DECODE_TIMEOUT,
};

use super::types::*;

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
        let ffmpeg = find_ffmpeg()?;
        let decode_config = *self.decode_config.lock().unwrap();
        let (stream_w, stream_h) =
            crate::preview_stream_dimensions_with(self.width, self.height, decode_config);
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
                max_edge: decode_config.max_edge,
                seek_ms,
                at_ms: ner_protocol::perf::now_ms(),
                decoder_open_kind: Some(open_kind),
                target_source_media_us: (seek_ms * 1000.0) as i64,
                requested_source_ms: seek_ms,
                stream_seek_source_ms: seek_ms,
                ..Default::default()
            });
        }
        let seek_sec = (seek_ms / 1000.0).max(0.0);
        let mut cmd = StdCommand::new(&ffmpeg);
        crate::ffmpeg::no_window::no_window(&mut cmd);
        cmd.arg("-hide_banner")
            .arg("-loglevel")
            .arg("error");

        // Decode strategy (measured on the 4K verification machine,
        // 2026-11-17): software by default â€” `-hwaccel cuda|d3d11va` decodes
        // faster than software there (3.4â€“4.9x vs 2.7x null sink) but the
        // HWâ†’CPU download the preview requires dragged the full pipeline to
        // 0.21x, so hardware decode is strictly an opt-in. Set
        // OCTAVIUS_PREVIEW_HWACCEL=cuda|d3d11va|qsv|videotoolbox to try it on
        // other hardware; `none`/unset keeps software. Preview frames are NOT
        // oracle-locked to software (the oracle locks single-frame vs streaming
        // SW paths), so the opt-in is safe there.
        match std::env::var("OCTAVIUS_PREVIEW_HWACCEL")
            .map(|v| v.trim().to_ascii_lowercase())
            .ok()
            .as_deref()
        {
            Some("cuda") | Some("nvdec") => {
                cmd.arg("-hwaccel").arg("cuda");
            }
            Some("d3d11va") => {
                cmd.arg("-hwaccel").arg("d3d11va");
            }
            Some("qsv") => {
                cmd.arg("-hwaccel").arg("qsv");
            }
            Some("videotoolbox") => {
                cmd.arg("-hwaccel").arg("videotoolbox");
            }
            _ => {
                // Software decode default: `-threads 0` lets FFmpeg choose.
                cmd.arg("-threads").arg("0");
            }
        }

        cmd.arg("-ss")
            .arg(format!("{seek_sec:.6}"))
            .arg("-i")
            .arg(&self.path);

        if stream_w != self.width || stream_h != self.height {
            cmd.arg("-vf").arg(format!("scale={stream_w}:{stream_h}"));
        }

        cmd.arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg("rgba")
            .arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().context("streaming ffmpeg spawn failed")?;
        let stdout: ChildStdout = child.stdout.take().context("streaming stdout not piped")?;
        let mut stderr = child.stderr.take().context("streaming stderr not piped")?;
        // Drain stderr so the child can never block on a full pipe (same
        // rationale as `run_ffmpeg_bounded`).
        let stderr_handle = std::thread::Builder::new()
            .name("ffmpeg-stream-stderr".into())
            .spawn(move || {
                let mut sink = Vec::new();
                let _ = stderr.read_to_end(&mut sink);
            })
            .ok();
        let frame_duration_ms = self.frame_duration_ms();
        let shared = Arc::new(Shared {
            buf: Mutex::new(VecDeque::new()),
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
        });
        let frame_bytes = (stream_w * stream_h * 4) as usize;
        let reader_shared = Arc::clone(&shared);
        let reader = std::thread::Builder::new()
            .name("ffmpeg-stream-reader".into())
            .spawn(move || reader_loop(stdout, reader_shared, frame_bytes));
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
            child,
            reader: Some(reader),
            stderr: stderr_handle,
            shared,
            consumer: consumer.to_string(),
            _opened_at_read_seq: self.read_seq.load(Ordering::Relaxed),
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
        let provider = VideoProvider::from_parts_with_last_pts(
            self.width,
            self.height,
            self.duration_ms,
            self.fps,
            self.path.clone(),
            self.last_pts_ms,
        );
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
            let persistent: &Arc<VideoProvider> = slot.get_or_insert_with(|| Arc::new(provider));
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

pub(crate) fn reader_loop(mut stdout: ChildStdout, shared: Arc<Shared>, frame_bytes: usize) {
    loop {
        {
            let mut buf = shared.buf.lock().unwrap();
            while buf.len() >= PREFETCH_CAP && !*shared.shutdown.lock().unwrap() {
                buf = shared.cvar.wait(buf).unwrap();
            }
            if *shared.shutdown.lock().unwrap() {
                return;
            }
        }
        let mut data = vec![0u8; frame_bytes];
        match stdout.read_exact(&mut data) {
            Ok(()) => {
                let pts_ms = {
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
                    *shared.pushed.lock().unwrap() += 1;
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
