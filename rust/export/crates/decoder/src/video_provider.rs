use super::*;
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::sync::Weak;
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

// ─── VideoProvider (ffmpeg CLI) ──────────────────────────────────────────────

pub struct VideoProvider {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) duration_ms: f64,
    pub(crate) fps: f64,
    pub(crate) path: PathBuf,
    pub(crate) cache: std::sync::Mutex<HashMap<i64, VideoFrame>>,
    pub(crate) cache_size: usize,
    /// Immutable decode configuration captured when this provider was opened.
    /// Never re-read from the process environment.
    pub(crate) decode_config: std::sync::Mutex<PreviewDecodeConfig>,
    /// Current render generation's cancellation flag (weak: the shell owns
    /// it). Checked between decode rungs so a superseded request aborts
    /// before burning the next ffmpeg spawn instead of after the whole
    /// ladder. `None` (the default) decodes normally.
    pub(crate) cancel_flag: std::sync::Mutex<Option<Weak<AtomicBool>>>,
    /// Tail-zone requests seen (source-boundary fast path below). Read via
    /// `stall_summary` as `calls`; one-shot providers have no streaming leg,
    /// so every other field stays zero by construction.
    pub(crate) tail_requests: AtomicU64,
    /// Tail-zone requests resolved to a real frame (rung-1 hit or hold-last
    /// rescue). Read via `stall_summary` as `fallbacks`.
    pub(crate) tail_resolves: AtomicU64,
    /// EVERY ffmpeg seek spent on a tail-zone request.
    ///
    /// The honest cost of a tail: one spawn is the target (the seek lands on
    /// a frame that exists). Two means the first seek hit the container's
    /// dead zone and a second spawn had to step back to a real frame — the
    /// 341 ms / 449 ms media fetch that turned one transition frame into a
    /// 936 ms render.
    pub(crate) tail_attempts: AtomicU64,
    /// Lowest source timestamp at/above which decode already proved there is
    /// no frame (end-of-stream floor, per asset). Requests here return the
    /// cached final frame with zero ffmpeg spawns instead of re-running the
    /// hold-last recovery ladder on the playback-critical path. `None` until
    /// the first proven tail rescue or served hold.
    pub(crate) eos_from_ms: std::sync::Mutex<Option<f64>>,
    /// Last successfully decoded frame (pixels plus TRUE pts). Served
    /// verbatim for requests at/above [`Self::eos_from_ms`]; updated on every
    /// successful decode so the held frame is always the freshest real one.
    pub(crate) last_good: std::sync::Mutex<Option<VideoFrame>>,
    /// The media's REAL last frame (the last video packet's PTS), when the
    /// probe could establish it.
    ///
    /// The tail seek lands HERE, so it lands on a frame that exists. Without
    /// it the tail seek uses the container's estimate, which routinely
    /// overshoots the video stream's end and makes ffmpeg return zero bytes.
    pub(crate) last_pts_ms: Option<f64>,
}

impl VideoProvider {
    pub(crate) const DEFAULT_CACHE_SIZE: usize = 32;

    /// How many ffmpeg seeks this provider spent on tail-zone requests.
    ///
    /// One per tail request is the target; two means the first seek landed in
    /// the container's dead zone and a second spawn had to step back to a
    /// frame that exists — the 341 ms / 449 ms media fetch that turned one
    /// transition frame into a 936 ms render.
    pub fn tail_attempts(&self) -> u64 {
        self.tail_attempts.load(Ordering::Relaxed)
    }

    /// Remember a proven end-of-stream floor for this asset.
    ///
    /// The floor is what lets every request at/above it be served from the
    /// held final frame with ZERO ffmpeg spawns. The streaming leg knows the
    /// overshoot (it sees the raw request); the one-shot leg does not,
    /// because it is handed an already-clamped position — so the streaming
    /// leg pushes the evidence down here.
    pub fn note_eos_floor(&self, rescued_pts_ms: f64) {
        self.note_eos(rescued_pts_ms);
    }

    /// Build without probing (probe already done at open): the streaming
    /// fallback's persistent instance and unit tests share this so every
    /// construction site carries the EOS memo fields by construction.
    pub(crate) fn from_parts(
        width: u32,
        height: u32,
        duration_ms: f64,
        fps: f64,
        path: PathBuf,
    ) -> Self {
        Self::from_parts_with_last_pts(width, height, duration_ms, fps, path, None)
    }

    /// [`Self::from_parts`] with the media's real last frame.
    ///
    /// `last_pts_ms` is the last video packet's PTS: the tail seek lands on
    /// it, so the tail resolves in ONE spawn instead of a zero-byte seek plus
    /// a step-back.
    pub(crate) fn from_parts_with_last_pts(
        width: u32,
        height: u32,
        duration_ms: f64,
        fps: f64,
        path: PathBuf,
        last_pts_ms: Option<f64>,
    ) -> Self {
        Self {
            width,
            height,
            duration_ms,
            fps,
            path,
            cache: std::sync::Mutex::new(HashMap::new()),
            cache_size: Self::DEFAULT_CACHE_SIZE,
            decode_config: std::sync::Mutex::new(preview_decode_config()),
            cancel_flag: std::sync::Mutex::new(None),
            tail_requests: AtomicU64::new(0),
            tail_resolves: AtomicU64::new(0),
            tail_attempts: AtomicU64::new(0),
            eos_from_ms: std::sync::Mutex::new(None),
            last_good: std::sync::Mutex::new(None),
            last_pts_ms,
        }
    }

    pub async fn open(path: &Path) -> Result<Self> {
        let info = probe_video(path).await?;
        info!(
            "Video: {}x{} @ {:.2}fps, {:.1}s",
            info.width,
            info.height,
            info.fps,
            info.duration_ms / 1000.0
        );
        Ok(Self::from_parts_with_last_pts(
            info.width,
            info.height,
            info.duration_ms,
            info.fps,
            path.to_path_buf(),
            info.last_pts_ms,
        ))
    }

    /// Blocking constructor — the preview path's entry point.
    ///
    /// The native preview opens providers from the shell's own threads (the
    /// render loop, the Tauri command thread), where there is no async context
    /// to await in and no executor to block on. Same probe, same result as
    /// [`VideoProvider::open`]; only the wait differs. Callers cache the
    /// provider, so this spawns ffmpeg once per distinct source.
    pub fn open_blocking(path: &Path) -> Result<Self> {
        Self::open_blocking_with_timeout(path, FFMPEG_PROBE_TIMEOUT)
    }

    /// Blocking open with a caller-supplied probe budget.
    ///
    /// Carries the snapshot's remaining budget into the probe so enabling
    /// native preview can never stall on one source past the whole-snapshot
    /// deadline. Fails fast (no spawn) on a non-positive budget.
    pub fn open_blocking_with_timeout(path: &Path, timeout: Duration) -> Result<Self> {
        let info = probe_video_sync_with_timeout(path, timeout)?;
        info!(
            "Video (blocking): {}x{} @ {:.2}fps, {:.1}s",
            info.width,
            info.height,
            info.fps,
            info.duration_ms / 1000.0
        );
        Ok(Self::from_parts(
            info.width,
            info.height,
            info.duration_ms,
            info.fps,
            path.to_path_buf(),
        ))
    }

    pub fn with_cache_size(mut self, size: usize) -> Self {
        self.cache_size = size;
        self
    }

    pub(crate) fn decode_frame_sync(&self, target_ms: f64) -> Result<VideoFrame> {
        self.decode_frame_sync_with_timeout(target_ms, FFMPEG_DECODE_TIMEOUT)
    }

    /// True when the installed render-generation flag (if any) has been set:
    /// a newer request superseded this decode. Same weak-flag semantics as
    /// the streaming wait — a dropped flag or no flag means "decode normally".
    pub(crate) fn cancel_requested(&self) -> bool {
        self.cancel_flag
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    pub(crate) fn frame_duration_ms(&self) -> f64 {
        if self.fps > 0.0 {
            1000.0 / self.fps
        } else {
            33.333
        }
    }

    /// Last timestamp the source can actually produce.
    ///
    /// With the probe's last-packet PTS this is the media's REAL last frame.
    /// Without it, this is a CONTAINER bound — the video stream routinely ends
    /// several frames earlier (observed 9.11 s container vs 9.0757 s last
    /// packet), so hitting it proves nothing about the stream.
    pub(crate) fn last_decodable_ms(&self) -> f64 {
        self.last_pts_ms
            .unwrap_or_else(|| (self.duration_ms - self.frame_duration_ms()).max(0.0))
    }

    /// The media's effective duration: the VIDEO stream's real end when the
    /// probe established it, otherwise the container's duration.
    ///
    /// Every "how close to the end are we?" question must be asked about the
    /// VIDEO, not the container: a file with a longer audio track has a
    /// container that runs on past the last picture, and asking about the
    /// container would put the whole last second of the picture into the
    /// "source tail" fast path.
    pub(crate) fn effective_duration_ms(&self) -> f64 {
        match self.last_pts_ms {
            Some(last) => (last + self.frame_duration_ms()).max(0.0),
            None => self.duration_ms,
        }
    }

    /// True only inside the source-boundary dead zone where a hold rescue is
    /// evidence of end-of-stream rather than a mid-file transient (same guard
    /// the streaming leg uses before memoizing a dead tail).
    pub(crate) fn in_eos_dead_zone(&self, requested_ms: f64) -> bool {
        requested_ms >= self.effective_duration_ms() - self.frame_duration_ms() * 7.0
    }

    /// End-of-stream fast path: a request at/above the memoized floor returns
    /// the cached final frame with zero ffmpeg spawns. `None` when this asset
    /// has no proven floor yet, or no frame has ever decoded (nothing to
    /// hold) — the caller then decodes normally.
    pub(crate) fn eos_cached(&self, target_ms: f64) -> Option<VideoFrame> {
        let floor = (*self
            .eos_from_ms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()))?;
        if target_ms < floor {
            return None;
        }
        self.last_good
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Remember a proven end-of-stream floor: `rescued_pts_ms` is the older
    /// frame hold-last-frame fell back to, so the stream dies just after it.
    /// Folds with `min` — floors only shrink as more evidence arrives, never
    /// grow back over a transient.
    pub(crate) fn note_eos(&self, rescued_pts_ms: f64) {
        let floor = rescued_pts_ms + self.frame_duration_ms();
        let mut slot = self
            .eos_from_ms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *slot = Some(slot.map_or(floor, |prev| prev.min(floor)));
    }

    /// Record a successful decode: refresh the held final frame, and — only
    /// when the served pixels are genuinely older than requested inside the
    /// dead zone — memoize the end-of-stream floor. A rung-1 hit at the
    /// clamped timestamp is a REAL frame there, never EOS evidence.
    pub(crate) fn note_success(&self, frame: &VideoFrame, requested_ms: f64) {
        *self
            .last_good
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(frame.clone());
        let tol = self.frame_duration_ms() * 0.5;
        if frame.pts_ms < requested_ms - tol && self.in_eos_dead_zone(requested_ms) {
            self.note_eos(frame.pts_ms);
        }
    }

    /// Nearest cached frame at/under `retry_ms` (hold-last ladder probe):
    /// during sequential tail playback the rescue target decoded moments
    /// earlier, so the ladder reuses it instead of re-spawning ffmpeg for the
    /// same bytes.
    pub(crate) fn cache_probe_at_or_before(&self, retry_ms: f64) -> Option<VideoFrame> {
        let cache = self.cache.lock().unwrap();
        cache
            .values()
            .filter(|f| f.pts_ms <= retry_ms + self.frame_duration_ms() * 0.5)
            .max_by(|a, b| {
                a.pts_ms
                    .partial_cmp(&b.pts_ms)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .cloned()
    }

    /// Decode with a caller-supplied per-attempt budget, clamped to
    /// [`FFMPEG_DECODE_TIMEOUT`].
    ///
    /// Each retry gets at most `timeout`, so the whole decode stays within
    /// `attempts × timeout` instead of hanging past the snapshot deadline.
    pub(crate) fn decode_frame_sync_with_timeout(
        &self,
        target_ms: f64,
        timeout: Duration,
    ) -> Result<VideoFrame> {
        let attempt_budget = timeout.min(FFMPEG_DECODE_TIMEOUT);
        let ffmpeg = find_ffmpeg()?;
        let (stream_w, stream_h) = preview_stream_dimensions_with(
            self.width,
            self.height,
            *self.decode_config.lock().unwrap(),
        );
        let expected = (stream_w * stream_h * 4) as usize;
        let duration_sec = self.duration_ms / 1000.0;

        let frame_duration_ms = if self.fps > 0.0 {
            1000.0 / self.fps
        } else {
            33.333
        };
        let max_ms = self.last_decodable_ms();
        let original_target_ms = target_ms;
        // Source-tail fast path (transition-tail stall fix): a request inside
        // the container's trailing dead zone — the container duration
        // routinely overshoots the last video packet by several frames —
        // cannot be served by seeking EARLIER input and decoding forward into
        // the same dead tail. Runs 2 and 3 do exactly that, so on this path
        // they are guaranteed zero-byte spawns on the render-critical path:
        // run the direct seek once, then step back to the last real frame.
        let tail_zone = is_tail_zone(original_target_ms, self.effective_duration_ms(), self.fps);
        let near_end = tail_zone;
        if tail_zone {
            self.tail_requests.fetch_add(1, Ordering::Relaxed);
            debug!(
                target: "native_preview",
                requested_source_ms = original_target_ms,
                clamped_ms = max_ms.min(original_target_ms),
                skipped_rungs = 2,
                "video.decode-tail-fastpath",
            );
            // Proven end-of-stream: serve the cached final frame with zero
            // ffmpeg spawns. This is what keeps a transition tail at 60 fps
            // instead of re-running the recovery ladder for every tick past
            // the last decodable frame.
            if let Some(held) = self.eos_cached(original_target_ms) {
                self.tail_resolves.fetch_add(1, Ordering::Relaxed);
                debug!(
                    target: "native_preview",
                    requested_source_ms = original_target_ms,
                    served_pts_ms = held.pts_ms,
                    "video.decode-eos-cached",
                );
                return Ok(held);
            }
        }

        // Clamp target_ms to the last decodable frame BEFORE any ffmpeg
        // invocation. Without this, ffmpeg's -ss receives a timestamp beyond
        // the source duration and returns black frames instead of the last
        // real frame.
        let target_ms = original_target_ms.min(max_ms);

        // THE TAIL SEEK POSITION — the fix for the zero-byte near-end decode.
        //
        // `max_ms` is the last timestamp the source can produce: the media's
        // REAL last frame when the probe established it, otherwise the
        // container's estimate (which routinely overshoots the video stream's
        // end — observed 9.11 s container vs 9.0757 s last packet).
        //
        // ffmpeg's `-ss T` DISCARDS every frame whose PTS is before T, so a
        // seek at the container's estimate lands 0.04 ms PAST the real last
        // packet and yields ZERO bytes — the observed "frame_too_small: 0
        // bytes" — and the ladder has to spend ANOTHER spawn stepping back
        // to a frame that exists.
        //
        // The seek position therefore depends on WHICH bound applies:
        //
        // * With the real last frame known: seek a hair BEFORE it (50 µs, so
        //   the packet's own rounding can never discard it). One spawn, and
        //   the served PTS is the media's real last frame.
        // * Without it: step back half a frame from the container's estimate,
        //   which lands inside the last frame for the usual one-frame
        //   overshoot. ffmpeg emits the first frame at or after the seek
        //   point, so the real last frame is still what comes out.
        //
        // The step applies ONLY when the request was actually clamped to the
        // end. A request inside the file seeks exactly, as before.
        let seek_ms = if tail_zone && original_target_ms >= max_ms {
            match self.last_pts_ms {
                Some(last) => (last - 0.05).max(0.0),
                None => (max_ms - frame_duration_ms * 0.5).max(0.0),
            }
        } else {
            target_ms
        };

        let time_sec = seek_ms / 1000.0;

        // Attempt 1: direct input seek (fast, works for most keyframe-aligned seeks)
        // Attempt 2: two-stage seek (0.5s earlier input + output seek forward)
        // Attempt 3: two-stage seek (2.0s earlier input + output seek forward)
        //
        // In the source tail zone only attempt 1 runs (see `tail_zone`
        // above): attempts 2-3 decode forward into the same dead tail.
        let offsets = [0.0_f64, 0.5, 2.0];
        let rung_total = if tail_zone { 1 } else { offsets.len() };
        let mut hw_failed = false;

        for (attempt, offset) in offsets.iter().enumerate().take(rung_total) {
            if tail_zone {
                // EVERY seek in the tail zone is a spawn. The count is the
                // honest measure of what a tail request costs: the tail seek
                // position must land on a frame that EXISTS, or the request
                // pays for a zero-byte spawn and then a second one stepping
                // back to a real frame.
                self.tail_attempts.fetch_add(1, Ordering::Relaxed);
            }
            // Cooperative generation boundary: a superseded request must not
            // burn another (up to 15 s) ffmpeg spawn for a frame nobody will
            // display. Checked per rung — and now also INSIDE each run via
            // the flag threaded into `run_ffmpeg_bounded` — so a supersede
            // during a slow child aborts that child instead of waiting it out.
            if self.cancel_requested() {
                debug!(
                    target: "native_preview",
                    path = %self.path.display(),
                    requested_source_ms = target_ms,
                    attempt = attempt + 1,
                    "video.decode-cancelled",
                );
                return Err(preview_cancel_error());
            }
            let mut cmd = StdCommand::new(&ffmpeg);
            crate::ffmpeg::no_window::no_window(&mut cmd);
            cmd.arg("-hide_banner")
                .arg("-loglevel")
                .arg("error");

            // On attempt 0, try optimal hardware acceleration if available.
            // If attempt 0 fails (e.g. unsupported codec for NVDEC), gracefully fall back
            // to multi-threaded CPU software decoding on subsequent attempts.
            let use_hw = if attempt == 0 && !hw_failed {
                optimal_hwaccel()
            } else {
                None
            };

            if let Some(hw) = use_hw {
                cmd.arg("-hwaccel").arg(hw);
            } else {
                cmd.arg("-threads").arg("0");
            }

            if *offset == 0.0 {
                // Direct input seek — current approach
                cmd.arg("-ss")
                    .arg(format!("{:.6}", time_sec))
                    .arg("-i")
                    .arg(&self.path);
            } else {
                // Two-stage seek: input seek earlier for keyframe stability,
                // then output seek forward to the exact requested timestamp.
                let early_sec = (time_sec - offset).max(0.0);
                let fwd_sec = time_sec - early_sec;
                cmd.arg("-ss")
                    .arg(format!("{:.6}", early_sec))
                    .arg("-i")
                    .arg(&self.path)
                    .arg("-ss")
                    .arg(format!("{:.6}", fwd_sec));
            }

            if stream_w != self.width || stream_h != self.height {
                cmd.arg("-vf").arg(format!("scale={stream_w}:{stream_h}"));
            }

            cmd.arg("-frames:v")
                .arg("1")
                .arg("-f")
                .arg("rawvideo")
                .arg("-pix_fmt")
                .arg("rgba")
                .arg("-");
            let attempt_t0 = Instant::now();
            let output =
                run_ffmpeg_bounded(&mut cmd, attempt_budget, "decode", &self.path, &|| {
                    self.cancel_requested()
                })
                .context("ffmpeg decode failed")?;
            let attempt_elapsed_us = attempt_t0.elapsed().as_micros() as u64;

            if !output.status.success() {
                if use_hw.is_some() {
                    hw_failed = true;
                    warn!(
                        "[DECODE] Hardware acceleration failed on {}; falling back to CPU software decoding",
                        self.path.display()
                    );
                }
                let stderr = String::from_utf8_lossy(&output.stderr);
                warn!(
                    "[DECODE] attempt={}/{} path={} target_ms={:.2} FAILED: {}",
                    attempt + 1,
                    rung_total,
                    self.path.display(),
                    target_ms,
                    stderr.trim()
                );
                continue;
            }

            let data = output.stdout;
            if data.len() == expected {
                let frame_data = data[..expected].to_vec();
                diag_capture_rgba(
                    &frame_data,
                    self.width,
                    self.height,
                    "pre_native_decoder_output",
                    &format!("t{:.0}", target_ms),
                );
                // Phase 0 frame-identity trace (diagnostic only): which
                // attempt produced the frame, and which (possibly clamped)
                // timestamp its `pts_ms` carries.
                debug!(
                    target: "native_preview",
                    requested_source_ms = original_target_ms,
                    decoded_pts_ms = target_ms,
                    attempt = attempt + 1,
                    attempt_elapsed_us = attempt_elapsed_us,
                    "video.decode",
                );
                if tail_zone {
                    self.tail_resolves.fetch_add(1, Ordering::Relaxed);
                }
                let served = VideoFrame {
                    width: stream_w,
                    height: stream_h,
                    data: frame_data,
                    pts_ms: target_ms,
                    synthetic: false,
                };
                self.note_success(&served, original_target_ms);
                return Ok(served);
            }

            if data.len() < expected {
                warn!(
                    "[DECODE] attempt={}/{} path={} target_ms={:.2} frame_too_small: {} bytes (expected {})",
                    attempt + 1,
                    rung_total,
                    self.path.display(),
                    target_ms,
                    data.len(),
                    expected
                );
                continue;
            }

            // data.len() > expected: truncate to exactly one frame
            // Phase 0 frame-identity trace (diagnostic only).
            debug!(
                target: "native_preview",
                requested_source_ms = original_target_ms,
                decoded_pts_ms = target_ms,
                attempt = attempt + 1,
                attempt_elapsed_us = attempt_elapsed_us,
                data_len = data.len(),
                "video.decode-truncated",
            );
            if tail_zone {
                self.tail_resolves.fetch_add(1, Ordering::Relaxed);
            }
            let served = VideoFrame {
                width: self.width,
                height: self.height,
                data: data[..expected].to_vec(),
                pts_ms: target_ms,
                synthetic: false,
            };
            self.note_success(&served, original_target_ms);
            return Ok(served);
        }

        // All three seek strategies exhausted — step back through the last
        // decodable frames as a hold-last-frame fallback (mirrors the
        // preview's HTMLVideoElement clamp / clip_eval trim clamp, and avoids
        // returning near-black for the outgoing tail of BETWEEN transitions
        // on butt-joined clips).
        //
        // A single retry at `max_ms` is NOT enough: the container duration
        // routinely overshoots the video stream end by several frames
        // (observed: duration 9.11s, last packet pts 9.0757s — a ~35ms
        // dead-zone), so `duration - 1 frame` itself decodes to zero bytes.
        // Each step seeks to a strictly earlier, real timestamp — never a
        // fabricated frame — and the first success wins with byte-exact
        // pixels from that timestamp.
        if tail_zone {
            // Bounded: 6 input-seek spawns worst case, each failing fast past
            // EOF, and only on this near-end path. The output-seek fallback
            // below is untouched for non-dead-zone failures (FLV quirk).
            const HOLD_LAST_STEPS: usize = 6;
            for step in 1..=HOLD_LAST_STEPS {
                let retry_ms = (max_ms - frame_duration_ms * step as f64).max(0.0);
                // Another spawn (see `tail_attempts` above).
                self.tail_attempts.fetch_add(1, Ordering::Relaxed);
                if self.cancel_requested() {
                    debug!(
                        target: "native_preview",
                        path = %self.path.display(),
                        requested_source_ms = target_ms,
                        "video.decode-cancelled",
                    );
                    return Err(preview_cancel_error());
                }
                // Sequential tail playback already decoded this rescue
                // target moments earlier: reuse it instead of re-spawning
                // ffmpeg for identical bytes.
                if let Some(held) = self.cache_probe_at_or_before(retry_ms) {
                    warn!(
                        "[DECODE] path={} target_ms={:.2} near_end={} — all {} attempt(s) failed, hold-last-frame step {}/{} at {:.2}ms CACHE HIT (pts {:.2}) — holding last frame",
                        self.path.display(), target_ms, near_end, rung_total, step, HOLD_LAST_STEPS, retry_ms, held.pts_ms,
                    );
                    self.tail_resolves.fetch_add(1, Ordering::Relaxed);
                    self.note_success(&held, original_target_ms);
                    return Ok(held);
                }
                warn!(
                    "[DECODE] path={} target_ms={:.2} near_end={} — all {} attempt(s) failed, hold-last-frame step {}/{} at {:.2}",
                    self.path.display(), target_ms, near_end, rung_total, step, HOLD_LAST_STEPS, retry_ms,
                );
                let time_sec = retry_ms / 1000.0;
                let mut cmd = StdCommand::new(&ffmpeg);
                crate::ffmpeg::no_window::no_window(&mut cmd);
                cmd.arg("-hide_banner")
                    .arg("-loglevel")
                    .arg("error")
                    .arg("-ss")
                    .arg(format!("{:.6}", time_sec))
                    .arg("-i")
                    .arg(&self.path)
                    .arg("-frames:v")
                    .arg("1")
                    .arg("-f")
                    .arg("rawvideo")
                    .arg("-pix_fmt")
                    .arg("rgba")
                    .arg("-");
                let out =
                    run_ffmpeg_bounded(&mut cmd, attempt_budget, "decode", &self.path, &|| {
                        self.cancel_requested()
                    });
                if let Ok(output) = out {
                    if output.status.success() && output.stdout.len() == expected {
                        warn!(
                            "[DECODE] path={} hold-last-frame step {} at {:.2}ms SUCCEEDED — holding last frame",
                            self.path.display(), step, retry_ms,
                        );
                        // Phase 0 frame-identity trace (diagnostic only).
                        // `pts_ms` carries the TRUE timestamp the pixels were
                        // decoded at (`retry_ms`), not the requested one: the
                        // streaming leg's hold detection (`frame.pts_ms <
                        // target - tol`) depends on the difference to memoize
                        // the dead tail, and mislabeling it as the target kept
                        // that memoization dead — every tail tick re-ran this
                        // ladder (the 647.9 ms transition frame in the
                        // 15 Oct capture).
                        debug!(
                            target: "native_preview",
                            requested_source_ms = original_target_ms,
                            decoded_pts_ms = retry_ms,
                            retry_ms = retry_ms,
                            hold_step = step,
                            "video.decode-last-frame",
                        );
                        self.tail_resolves.fetch_add(1, Ordering::Relaxed);
                        let served = VideoFrame {
                            width: self.width,
                            height: self.height,
                            data: output.stdout[..expected].to_vec(),
                            pts_ms: retry_ms,
                            synthetic: false,
                        };
                        self.note_success(&served, original_target_ms);
                        return Ok(served);
                    }
                }
            }
        }

        // Last resort: output seek with NO input seek (decode from the start
        // and drop until the target). Input seeks can make some demuxers drop
        // the video stream entirely — observed: FLV/F4V carrying an audio
        // stream returns zero video bytes on `-ss` before `-i` at ANY
        // timestamp, while `-ss` after `-i` decodes correctly. Slower (full
        // decode from 0), so it runs only after every input-seek strategy and
        // the near-end retry have failed.
        //
        // Skipped outright in the tail zone: a full-file decode for a
        // timestamp the container provably has no frame for is seconds of
        // synchronous work on the render-critical path for an answer already
        // known (fail fast; the renderer holds its last frame). Only
        // mid-file failures — where the FLV quirk above genuinely applies —
        // may pay for it.
        if !tail_zone {
            if self.cancel_requested() {
                debug!(
                    target: "native_preview",
                    path = %self.path.display(),
                    requested_source_ms = target_ms,
                    "video.decode-cancelled",
                );
                return Err(preview_cancel_error());
            }
            let mut cmd = StdCommand::new(&ffmpeg);
            crate::ffmpeg::no_window::no_window(&mut cmd);
            cmd.arg("-hide_banner")
                .arg("-loglevel")
                .arg("error")
                .arg("-i")
                .arg(&self.path)
                .arg("-ss")
                .arg(format!("{:.6}", time_sec))
                .arg("-frames:v")
                .arg("1")
                .arg("-f")
                .arg("rawvideo")
                .arg("-pix_fmt")
                .arg("rgba")
                .arg("-");
            let attempt_t0 = Instant::now();
            match run_ffmpeg_bounded(&mut cmd, attempt_budget, "decode", &self.path, &|| {
                self.cancel_requested()
            }) {
                Ok(output) if output.status.success() && output.stdout.len() == expected => {
                    debug!(
                        target: "native_preview",
                        requested_source_ms = original_target_ms,
                        decoded_pts_ms = target_ms,
                        attempt_elapsed_us = attempt_t0.elapsed().as_micros() as u64,
                        "video.decode-output-seek",
                    );
                    return Ok(VideoFrame {
                        width: self.width,
                        height: self.height,
                        data: output.stdout[..expected].to_vec(),
                        pts_ms: target_ms,
                        synthetic: false,
                    });
                }
                Ok(output) => {
                    warn!(
                        "[DECODE] path={} target_ms={:.2} output-seek fallback failed: status={} bytes={} (expected {})",
                        self.path.display(),
                        target_ms,
                        output.status,
                        output.stdout.len(),
                        expected,
                    );
                }
                Err(e) => {
                    warn!(
                        "[DECODE] path={} target_ms={:.2} output-seek fallback error: {e:#}",
                        self.path.display(),
                        target_ms,
                    );
                }
            }
        }

        // All strategies exhausted: FAIL the frame instead of publishing
        // near-black. A failed primary frame must never become a successful
        // gray frame — the renderer records the error (clip skipped, UI keeps
        // its last frame, next valid request recovers) while a fabricated
        // `Ok` would sail through every success check as valid pixels. The
        // near-EOF hold-last retry and the output-seek fallback above already
        // cover the legitimate tail and seek-averse containers; reaching here
        // means ffmpeg has nothing decodable at this timestamp.
        tracing::error!(
            "[DECODE] path={} target_ms={:.2} (duration={:.2}s) — all decode strategies failed, failing the frame (no gray fallback)",
            self.path.display(), target_ms, duration_sec,
        );
        Err(anyhow::anyhow!(
            "[DECODE] path={} target_ms={:.2}s — ffmpeg returned no decodable frame after all strategies",
            self.path.display(),
            target_ms / 1000.0,
        ))
    }
}

impl FrameProvider for VideoProvider {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    fn set_decode_config(&self, config: PreviewDecodeConfig) {
        *self.decode_config.lock().unwrap() = config;
    }
    fn decode_config(&self) -> PreviewDecodeConfig {
        *self.decode_config.lock().unwrap()
    }
    fn duration_ms(&self) -> f64 {
        self.duration_ms
    }
    fn fps(&self) -> f64 {
        self.fps
    }

    /// Tail-zone EOF status for one-shot providers. `None` until the first
    /// tail-zone request (nothing to report yet — the `None` contract for
    /// "no data" is preserved); afterwards `calls` counts requests that
    /// entered the source-tail fast path and `fallbacks` counts the ones
    /// resolved to a real frame (direct-seek hit or hold-last rescue). Every
    /// other field is zero by construction — a one-shot provider has no
    /// streaming leg to measure, and the zeros say exactly that.
    fn stall_summary(&self) -> Option<DecodeStallSummary> {
        let requests = self.tail_requests.load(Ordering::Relaxed);
        if requests == 0 {
            return None;
        }
        Some(DecodeStallSummary {
            calls: requests,
            fallbacks: self.tail_resolves.load(Ordering::Relaxed),
            ..DecodeStallSummary::default()
        })
    }

    /// Install (or clear) the render generation's cancellation flag; the
    /// one-shot decode ladder observes it between rungs. Weak reference, so
    /// a dropped generation can never pin the flag alive — and a dead weak
    /// reference simply decodes normally.
    fn set_cancel_flag(&self, cancel: Option<Arc<AtomicBool>>) {
        *self
            .cancel_flag
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            cancel.map(|flag| Arc::downgrade(&flag));
    }

    fn get_frame(&self, time_ms: f64) -> Result<VideoFrame> {
        let frame_idx = (time_ms * self.fps / 1000.0).round() as i64;
        // Phase 0 frame-identity trace (diagnostic only): requested source
        // time → quantized cache key. No behavior change.
        debug!(
            target: "native_preview",
            requested_source_ms = time_ms,
            requested_frame_idx = frame_idx,
            provider_fps = self.fps,
            "video.request",
        );
        {
            let cache = self.cache.lock().unwrap();
            if let Some(cached) = cache.get(&frame_idx) {
                debug!(
                    target: "native_preview",
                    requested_source_ms = time_ms,
                    requested_frame_idx = frame_idx,
                    decoded_pts_ms = cached.pts_ms,
                    "video.cache-hit",
                );
                return Ok(cached.clone());
            }
        }
        // Diagnostic only: wall time of the ffmpeg decode (cache misses only).
        let decode_t0 = Instant::now();
        let frame = self.decode_frame_sync(time_ms)?;
        debug!(
            target: "native_preview",
            requested_source_ms = time_ms,
            requested_frame_idx = frame_idx,
            decoded_pts_ms = frame.pts_ms,
            data_len = frame.data.len(),
            decode_elapsed_us = decode_t0.elapsed().as_micros() as u64,
            "video.decode-result",
        );
        {
            let mut cache = self.cache.lock().unwrap();
            if cache.len() >= self.cache_size {
                if let Some(min_key) = cache.keys().min().copied() {
                    cache.remove(&min_key);
                }
            }
            cache.insert(frame_idx, frame.clone());
        }
        Ok(frame)
    }
}
