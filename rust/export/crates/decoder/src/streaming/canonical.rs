//! Dedicated canonical (16-bit RGBA) streaming session.
//!
//! One private FFmpeg child per provider serves every high-bit-depth canonical
//! request. It is deliberately NOT part of the live window pool: a canonical
//! request can never reuse, reposition or drain an 8-bit live window, and the
//! live path never observes this child. The buffer is byte-bounded
//! ([`canonical_stream_capacity`]) and frames are integer 16-bit RGBA
//! (`rgba64le`, straight alpha) at the SOURCE geometry, matching the former
//! one-shot high-precision decode's output exactly while paying process
//! startup once instead of once per frame.
//!
//! The canonical pipe carries FFmpeg presentation timestamps alongside
//! passthrough frames. Selection uses the latest PTS at or before the target.

use anyhow::{anyhow, Result};

use crate::VideoFrame;

use super::types::*;

impl StreamingVideoProvider {
    /// A canonical frame at `target_ms` from the dedicated 16-bit stream.
    ///
    /// Reuses the child while it covers the target, repositions (kill +
    /// respawn at the target) otherwise, discards stale fronts, and never
    /// blocks another consumer: the live window pool is untouched.
    pub(crate) fn canonical_stream_frame(&self, target_ms: f64) -> Result<VideoFrame> {
        self.canonical_stream_frame_with_format(target_ms, StreamPixelFormat::Rgba16)
    }

    pub(crate) fn canonical_stream_frame_with_format(
        &self, target_ms: f64, format: StreamPixelFormat,
    ) -> Result<VideoFrame> {
        if !target_ms.is_finite() {
            return Err(anyhow!("canonical source time must be finite"));
        }
        let target_ms = self.clamp_target(target_ms).max(0.0);
        if self.cancel_requested() {
            return Err(crate::preview_cancel_error());
        }
        let mut slot = self.canonical_stream.lock().unwrap();
        let dimensions = self.canonical_dimensions(format);
        // Probe metadata and the child belong to the source observed at open.
        // Reopening the provider is required after an in-place replacement.
        if crate::media_identity::file_stat(&self.path) != self.source_stat {
            if let Some(mut old) = slot.take() {
                Self::kill_stream(&mut old);
            }
            return Err(anyhow!("canonical source changed; reopen the provider"));
        }
        // A repeated source-time request must not consume the next FIFO frame.
        if let Some(stream) = slot.as_ref() {
            if let Some(held) = stream.canonical_held.as_ref() {
                if stream.shared.pixel_format == format
                    && (stream.shared.width, stream.shared.height) == dimensions
                    && held.request_bits == target_ms.to_bits() {
                    return Ok(held.frame.clone());
                }
            }
        }
        let fd = self.frame_duration_ms();
        let replace = !slot.as_ref().is_some_and(|stream| {
            stream.shared.pixel_format == format
                && (stream.shared.width, stream.shared.height) == dimensions
                && stream.canonical_held.is_some()
                && stream.canonical_last_request.is_some_and(|bits| {
                    let previous = f64::from_bits(bits);
                    target_ms > previous && target_ms - previous < fd * 90.0
                })
        });
        if replace {
            if let Some(mut old) = slot.take() {
                Self::kill_stream(&mut old);
            }
            if self.cancel_requested() {
                return Err(crate::preview_cancel_error());
            }
            *slot = Some(self.spawn_timed_canonical_stream(target_ms, format)?);
        }
        let stream = slot.as_mut().expect("stream present");
        let candidate = stream.canonical_held.take().map(|held| held.frame);
        let shared = std::sync::Arc::clone(&stream.shared);

        let deadline = std::time::Instant::now() + STREAM_READ_TIMEOUT;
        let result = self.await_timed_canonical_frame(
            &shared,
            target_ms,
            deadline,
            candidate,
        );
        let frame = match result {
            Ok(frame) => frame,
            Err(error) => {
                if let Some(mut old) = slot.take() {
                    Self::kill_stream(&mut old);
                }
                return Err(error);
            }
        };
        stream.canonical_last_request = Some(target_ms.to_bits());
        stream.canonical_held = Self::hold_canonical_frame(target_ms, &frame);
        Ok(frame)
    }

    /// Consume frames through the target, retaining the first future frame.
    /// Waiting for that future frame establishes the selected interval even
    /// when source cadence is variable or the same frame covers many requests.
    fn await_timed_canonical_frame(
        &self, shared: &Shared, target_ms: f64, deadline: std::time::Instant,
        mut candidate: Option<VideoFrame>,
    ) -> Result<VideoFrame> {
        loop {
            if self.cancel_requested() {
                return Err(crate::preview_cancel_error());
            }
            let mut buf = shared.buf.lock().unwrap();
            while buf.front().is_some_and(|frame| frame.pts_ms <= target_ms + 0.000001) {
                let frame = buf.pop_front().unwrap();
                if candidate.as_ref().is_some_and(|old| frame.pts_ms < old.pts_ms) {
                    return Err(anyhow!("canonical presentation timestamps are out of order"));
                }
                candidate = Some(frame);
                shared.cvar.notify_all();
            }
            if buf.front().is_some_and(|frame| frame.pts_ms > target_ms + 0.000001) {
                return candidate.ok_or_else(|| anyhow!("no source frame at or before {target_ms} ms"));
            }
            if *shared.dead.lock().unwrap() {
                if let Some(frame) = candidate {
                    if self.last_pts_ms.is_some_and(|last| frame.pts_ms + 0.001 >= last)
                        || (self.last_pts_ms.is_none() && target_ms >= self.duration_ms - self.frame_duration_ms() * 2.0)
                    {
                        return Ok(frame);
                    }
                }
                return Err(anyhow!("canonical stream ended before the requested interval"));
            }
            if std::time::Instant::now() >= deadline {
                return Err(anyhow!("canonical timestamped stream read timed out"));
            }
            let _ = shared.cvar.wait_timeout(buf, std::time::Duration::from_millis(10));
        }
    }

    fn hold_canonical_frame(target_ms: f64, frame: &VideoFrame) -> Option<CanonicalHeld> {
        use ner_protocol::resource_pressure::{
            try_reserve_foreground, SubsystemAccounting, SubsystemMemory,
        };
        let _reservation = try_reserve_foreground(frame.data.len() as u64)?;
        let frame = frame.clone();
        let accounting = SubsystemAccounting::new(SubsystemMemory::DecoderMemo);
        accounting.set(frame.data.capacity() as u64);
        Some(CanonicalHeld { request_bits: target_ms.to_bits(), frame, _accounting: accounting })
    }

    /// Wait loop for one canonical frame: take a due frame, else park.
    ///
    /// Extracted verbatim from [`Self::canonical_stream_frame`] so the
    /// waiting behaviour is testable against a hand-built `Shared`
    /// without spawning the FFmpeg child. `cancelled` is the provider's
    /// own cancel predicate in production; `on_park` is a no-op in
    /// production and a park counter/signal in tests. Neither changes
    /// the take/park/deadline semantics.
    pub(crate) fn await_canonical_frame(
        shared: &std::sync::Arc<Shared>,
        target_ms: f64,
        fd: f64,
        deadline: std::time::Instant,
        cancelled: &dyn Fn() -> bool,
        on_park: &dyn Fn(),
    ) -> Result<VideoFrame> {
        loop {
            if cancelled() {
                return Err(crate::preview_cancel_error());
            }
            if *shared.dead.lock().unwrap() {
                return Err(anyhow!("canonical stream child died before the target frame"));
            }
            if let Some(frame) = Self::take_canonical_frame(shared, target_ms, fd) {
                return Ok(frame);
            }
            if std::time::Instant::now() >= deadline {
                return Err(anyhow!("canonical stream read timed out"));
            }
            // Park whenever no due frame was taken — including when the
            // buffer holds only a FUTURE frame (front PTS beyond
            // target + fd): re-checking immediately would spin on the
            // lock until the deadline. The reader notify_all()s on every
            // push (process.rs), so a due frame wakes us promptly; the
            // 10 ms slice bounds the cancel/dead/deadline re-checks at
            // loop top. Same park-in-slices pattern as provider.rs.
            on_park();
            let buf = shared.buf.lock().unwrap();
            let _ = shared
                .cvar
                .wait_timeout(buf, std::time::Duration::from_millis(10));
        }
    }

    /// Pop the frame due for `target_ms`, discarding stale fronts.
    ///
    /// Due = front PTS inside `[target − 1.5·fd, target + fd]`. The upper bound
    /// keeps a future frame from being served for an earlier target; the lower
    /// discards frames the request has already passed.
    fn take_canonical_frame(
        shared: &std::sync::Arc<Shared>,
        target_ms: f64,
        fd: f64,
    ) -> Option<VideoFrame> {
        let mut freed = false;
        let mut buf = shared.buf.lock().unwrap();
        while buf.front().is_some_and(|f| f.pts_ms < target_ms - fd * 1.5) {
            if let Some(old) = buf.pop_front() {
                let mut pool = shared.free_buffers.lock().unwrap();
                if pool.len() < PREFETCH_CAP {
                    pool.push(old.data);
                }
                freed = true;
            }
        }
        let due = buf
            .front()
            .is_some_and(|f| f.pts_ms >= target_ms - fd * 1.5 && f.pts_ms <= target_ms + fd);
        let frame = if due {
            let frame = buf.pop_front();
            freed = true;
            if let Some(f) = &frame {
                *shared.last_served_ms.lock().unwrap() = f.pts_ms;
                *shared.served_count.lock().unwrap() += 1;
            }
            frame
        } else {
            None
        };
        drop(buf);
        if freed {
            // Wake a reader blocked on queue space: without this the child
            // fills the queue once and never produces again.
            shared.cvar.notify_all();
        }
        frame
    }

    /// Byte-bounded queue depth of the dedicated canonical stream.
    pub fn canonical_stream_capacity_bytes(&self) -> usize {
        let frame_bytes = self.width as usize
            * self.height as usize
            * StreamPixelFormat::Rgba16.bytes_per_pixel();
        canonical_stream_capacity(frame_bytes)
    }
}

#[cfg(test)]
mod held_tests {
    use super::*;

    #[test]
    fn tagged_yuv_depth_range_and_hdr_match_matrix_reference() {
        struct FixtureDir(std::path::PathBuf);
        impl Drop for FixtureDir {
            fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
        }
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = FixtureDir(std::env::temp_dir().join(format!("octavius-colour-{unique}")));
        std::fs::create_dir(&root.0).unwrap();
        let ffmpeg = crate::find_ffmpeg().expect("FFmpeg required for colour fixtures");
        for (depth, format, matrix, transfer, primaries, full) in [
            (8_u32, "yuv444p", "bt709", "bt709", "bt709", false),
            (10, "yuv444p10le", "bt2020nc", "smpte2084", "bt2020", false),
            (12, "yuv444p12le", "bt709", "arib-std-b67", "bt2020", true),
            (16, "yuv444p16le", "bt709", "bt709", "bt709", false),
        ] {
            let scale = 1_u32 << (depth - 8);
            let values = [100 * scale, 90 * scale, 180 * scale];
            let raw = root.0.join(format!("source-{depth}.yuv"));
            let output = root.0.join(format!("source-{depth}.mkv"));
            let mut bytes = Vec::new();
            for value in values {
                for _ in 0..256 {
                    if depth == 8 { bytes.push(value as u8); }
                    else { bytes.extend_from_slice(&(value as u16).to_le_bytes()); }
                }
            }
            std::fs::write(&raw, bytes).unwrap();
            let status = std::process::Command::new(&ffmpeg)
                .args(["-v", "error", "-nostdin", "-n", "-f", "rawvideo", "-pix_fmt", format,
                    "-s", "16x16", "-color_range", if full { "pc" } else { "tv" },
                    "-colorspace", matrix, "-color_trc", transfer, "-color_primaries", primaries, "-i"]).arg(&raw)
                .args(["-c:v", "ffv1", "-pix_fmt", format, "-color_range", if full { "pc" } else { "tv" },
                    "-colorspace", matrix, "-color_trc", transfer, "-color_primaries", primaries])
                .arg(&output).status().unwrap();
            assert!(status.success(), "encode {format}");
            let provider = StreamingVideoProvider::open_blocking(&output).unwrap();
            let frame = provider.canonical_stream_frame_with_format(0.0, StreamPixelFormat::Rgba16).unwrap();
            let actual: Vec<f64> = frame.data[..8].chunks_exact(2)
                .map(|v| f64::from(u16::from_le_bytes([v[0], v[1]])) / 65535.0).collect();
            let max = f64::from((1_u32 << depth) - 1);
            let y = if full { f64::from(values[0]) / max }
                else { (f64::from(values[0]) - f64::from(16 * scale)) / f64::from(219 * scale) };
            let chroma_range = if full { max } else { f64::from(224 * scale) };
            let cb = (f64::from(values[1]) - f64::from(128 * scale)) / chroma_range;
            let cr = (f64::from(values[2]) - f64::from(128 * scale)) / chroma_range;
            let (kr, kb) = if matrix == "bt2020nc" { (0.2627, 0.0593) } else { (0.2126, 0.0722) };
            let r = y + 2.0 * (1.0 - kr) * cr;
            let b = y + 2.0 * (1.0 - kb) * cb;
            let g = (y - kr * r - kb * b) / (1.0 - kr - kb);
            for (channel, expected) in [r, g, b, 1.0].into_iter().enumerate() {
                assert!((actual[channel] - expected.clamp(0.0, 1.0)).abs() < 0.015,
                    "{format} {matrix} channel {channel}: {} vs {expected}", actual[channel]);
            }
            assert_eq!(provider.color.source.raw.transfer.as_deref(), Some(transfer));
            assert_eq!(provider.color.source.raw.primaries.as_deref(), Some(primaries));
        }
    }

    #[test]
    fn nonzero_container_start_uses_relative_presentation_clock() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let ffmpeg = crate::find_ffmpeg().expect("FFmpeg required for offset fixture");
        for extension in ["mkv", "mp4"] {
            let path = std::env::temp_dir().join(format!("octavius-offset-{unique}.{extension}"));
            struct Fixture(std::path::PathBuf);
            impl Drop for Fixture {
                fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
            }
            let _fixture = Fixture(path.clone());
            let status = std::process::Command::new(&ffmpeg)
                .args(["-v", "error", "-nostdin", "-n", "-f", "lavfi", "-i",
                    "testsrc2=s=128x72:r=25:d=2", "-c:v", "libx264", "-output_ts_offset", "5"])
                .arg(&path).status().unwrap();
            assert!(status.success());
            let provider = StreamingVideoProvider::open_blocking(&path).unwrap();
            assert!((provider.duration_ms - 2000.0).abs() < 1.0, "{extension} duration {}", provider.duration_ms);
            assert!((provider.last_pts_ms.unwrap() - 1960.0).abs() < 1.0, "{extension} last PTS");
            for (request, expected) in [(0.0, 0.0), (500.0, 480.0), (1960.0, 1960.0), (2200.0, 1960.0)] {
                let frame = provider.canonical_stream_frame_with_format(request, StreamPixelFormat::Rgba8).unwrap();
                assert!((frame.pts_ms - expected).abs() < 0.001, "{extension} request {request}: {}", frame.pts_ms);
            }
        }
    }

    #[test]
    fn variable_intervals_select_source_pts_on_seeks_and_repeated_requests() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("octavius-pts-{unique}.mkv"));
        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
        }
        let _fixture = Fixture(path.clone());
        let ffmpeg = crate::find_ffmpeg().expect("FFmpeg required for VFR fixture");
        let status = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-nostdin", "-n", "-filter_threads", "1",
                "-f", "lavfi", "-i", "testsrc2=s=128x72:d=2:r=25",
                "-vf", "settb=expr=1/1000,setpts=40*N+20*mod(N\\,2)",
                "-fps_mode", "vfr", "-enc_time_base", "1:1000", "-c:v", "ffv1"])
            .arg(&path).status().unwrap();
        assert!(status.success());
        let reference = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-i"]).arg(&path)
            .args(["-fps_mode", "passthrough", "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
            .output().unwrap();
        assert!(reference.status.success());
        let frame_bytes = 128 * 72 * 4;
        assert_eq!(reference.stdout.len(), frame_bytes * 50);
        let provider = StreamingVideoProvider::open_blocking(&path).unwrap();
        for time in [0, 25, 40, 55, 60, 65, 80, 100, 120, 160, 200, 40, 65, 1920, 1960] {
            let expected = (0..50).filter(|n| 40*n + 20*(n%2) <= time).last().unwrap();
            let frame = provider.canonical_stream_frame_with_format(
                time as f64, StreamPixelFormat::Rgba8).unwrap();
            assert_eq!(frame.pts_ms, (40*expected + 20*(expected%2)) as f64, "time {time}");
            assert_eq!(frame.data, reference.stdout[expected*frame_bytes..(expected+1)*frame_bytes], "time {time}");
        }
        use crate::FrameProvider;
        for time in [0, 25, 40, 55, 60, 65, 80, 100, 40, 65] {
            provider.prime_for_consumer("vfr-test", time as f64);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let frame = loop {
                if let Some(frame) = provider.try_get_frame_for("vfr-test", time as f64) {
                    break frame;
                }
                assert!(std::time::Instant::now() < deadline, "live frame timed out at {time}");
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            let expected = (0..50).filter(|n| 40*n + 20*(n%2) <= time).last().unwrap();
            assert_eq!(frame.pts_ms, (40*expected + 20*(expected%2)) as f64, "live time {time}");
            assert_eq!(frame.data, reference.stdout[expected*frame_bytes..(expected+1)*frame_bytes], "live time {time}");
            let blocking = provider.get_frame(time as f64).unwrap();
            assert_eq!(blocking.data, frame.data, "blocking time {time}");
        }
    }

    #[test]
    fn canonical_repeated_and_backward_requests_match_fresh_decode() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!(
            "octavius-canonical-{}-{unique}.mkv", std::process::id()
        ));
        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
        }
        let _fixture = Fixture(path.clone());
        let ffmpeg = crate::find_ffmpeg().expect("FFmpeg required for canonical fixture");
        let status = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-nostdin", "-n", "-filter_threads", "1",
                   "-f", "lavfi", "-i", "testsrc2=s=64x36:d=2:r=30",
                   "-c:v", "ffv1", "-pix_fmt", "yuv444p10le"])
            .arg(&path).status().expect("generate canonical fixture");
        assert!(status.success());
        let provider = StreamingVideoProvider::open_blocking(&path).unwrap();
        let first = provider.canonical_stream_frame(500.0).unwrap();
        let repeated = provider.canonical_stream_frame(500.0).unwrap();
        assert_eq!(first.data, repeated.data);
        assert_eq!(first.pts_ms, repeated.pts_ms);
        let next = provider.canonical_stream_frame(533.333333).unwrap();
        assert_ne!(first.data, next.data);
        let backward = provider.canonical_stream_frame(500.0).unwrap();
        let fresh = StreamingVideoProvider::open_blocking(&path).unwrap()
            .canonical_stream_frame(500.0).unwrap();
        assert_eq!(backward.data, fresh.data);
        assert_eq!(first.data, fresh.data);
        drop(provider);
        use std::io::Write;
        std::fs::OpenOptions::new().append(true).open(&path).unwrap()
            .write_all(&[0]).unwrap();
        let reopened = StreamingVideoProvider::open_blocking(&path);
        assert!(reopened.is_ok(), "fixture remains probeable after trailing byte");
        let changed = reopened.unwrap();
        std::fs::OpenOptions::new().append(true).open(&path).unwrap()
            .write_all(&[0]).unwrap();
        assert!(changed.canonical_stream_frame(500.0).is_err());
    }

    #[test]
    fn held_canonical_response_preserves_request_and_accounts_bytes() {
        let frame = VideoFrame {
            width: 2, height: 1, data: vec![11; 16], pts_ms: 1500.0, synthetic: false,
        };
        let held = StreamingVideoProvider::hold_canonical_frame(1500.0, &frame).unwrap();
        assert_eq!(held.request_bits, 1500.0f64.to_bits());
        assert_ne!(held.request_bits, 1500.1f64.to_bits());
        assert_eq!(held.frame.data, frame.data);
        assert_eq!(held._accounting.get(), held.frame.data.capacity() as u64);
    }
}
