//! Streaming decoded preview frames to the frontend WebGPU canvas.
//!
//! THE ONE AND ONLY frame-delivery path on the desktop:
//!
//! ```text
//! Timeline → Timeline Evaluation → Media Decode → GPU Composition
//!   → this module → Tauri IPC channel → <canvas> + WebGPU (navigator.gpu)
//! ```
//!
//! There is no native child window, no swapchain, no surface attachment and
//! no HWND anywhere in this path — the pixels land in an HTML canvas
//! element that belongs to the React panel, so CSS transforms, stacking and
//! animations apply to the preview exactly as they do to every other DOM
//! node.
//!
//! Wire format of every message (little-endian):
//!
//! ```text
//! Offset  Size  Field
//! 0       4     magic   = "ORPV"
//! 4       4     version = 1
//! 8       4     width
//! 12      4     height
//! 16      4     flags  (bit 0: frame was GPU-generated but read back)
//! 20      …     RGBA8 pixels, width × height × 4 bytes
//! ```
//!
//! Backpressure is self-limiting: the delivery loop takes the NEWEST ring
//! frame (coalescing older ones), and the JavaScript side consumes with a
//! memcpy into a GPU texture. The IPC channel's internal data queue only
//! grows when the page is slower than the producer — bounded in practice by
//! the Half-quality render policy during playback; an `OCTAVIUS_PREVIEW_*`
//! budget knob remains the lever if a machine cannot hold up.

use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use tauri::ipc::{InvokeResponseBody, JavaScriptChannelId};
use tauri::Webview;

use crate::preview_pipeline::RenderedFrame;

/// Frame message magic: "ORPV" little-endian.
const FRAME_MAGIC: u32 = u32::from_le_bytes(*b"ORPV");
/// Wire format version.
const FRAME_VERSION: u32 = 1;
/// Serialized header length, in bytes.
const HEADER_LEN: usize = 20;
/// Bit 0 of flags: the frame was produced by the GPU pipeline (still
/// read back to RGBA for the stream — the bit is informational only).
const FLAG_GPU_READBACK: u32 = 1;

/// Outcome of one attempted frame delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamSend {
    /// The frame was handed to the channel.
    Sent,
    /// No stream is attached (or the stream was disabled); nothing left.
    NotAttached,
    /// The channel rejected the payload or is gone; the stream was torn
    /// down so the next attempt reports `NotAttached`.
    Dead,
}

pub struct FrameStream {
    inner: Mutex<Option<tauri::ipc::Channel<InvokeResponseBody>>>,
    /// Frames handed to the channel since attach (for diagnostics).
    sent: AtomicU64,
    /// Frames delivered to the channel since boot (lifetime).
    lifetime_sent: AtomicU64,
}

impl Default for FrameStream {
    fn default() -> Self {
        Self {
            inner: Mutex::new(None),
            sent: AtomicU64::new(0),
            lifetime_sent: AtomicU64::new(0),
        }
    }
}

impl FrameStream {
    pub fn new() -> Self {
        Self::default()
    }

    /// Attach a JavaScript channel (`"__CHANNEL__:N"`, the wire id the
    /// frontend registers with `transformCallback`). Replaces any attached
    /// channel — attach is idempotent and the newest wins, exactly one
    /// pipeline is ever live.
    pub fn attach(&self, webview: Webview, channel_id: JavaScriptChannelId) {
        let channel = channel_id.channel_on(webview);
        *self.inner.lock() = Some(channel);
        self.sent.store(0, Ordering::Relaxed);
        tracing::info!("[FRAME-STREAM] stream attached — one authoritative preview pipeline is live");
    }

    /// Attach a raw channel (the test/integration seam). Installing a
    /// channel directly exercises the exact same delivery path the frontend
    /// drives over IPC — no webview required.
    #[cfg(test)]
    pub fn attach_channel(&self, channel: tauri::ipc::Channel<InvokeResponseBody>) {
        *self.inner.lock() = Some(channel);
        self.sent.store(0, Ordering::Relaxed);
    }

    /// Detach the channel (app shutdown, preview hard-off). No frame ever
    /// reaches a detached stream again.
    pub fn detach(&self) {
        *self.inner.lock() = None;
        tracing::info!("[FRAME-STREAM] stream detached");
    }

    /// True while a channel is attached and the JS side is the live consumer.
    pub fn is_attached(&self) -> bool {
        self.inner.lock().is_some()
    }

    /// Frames handed to the channel for the current attachment.
    pub fn sent(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }

    /// Lifetime frame count (diagnostics).
    pub fn lifetime_sent(&self) -> u64 {
        self.lifetime_sent.load(Ordering::Relaxed)
    }

    /// Hand one frame to the frontend.
    ///
    /// `pixels` is RGBA8, exactly `width * height * 4` bytes — the caller
    /// provides it from the CPU readback; a GPU-only frame carries
    /// `rendered.texture` this function cannot ship over IPC and reports
    /// `NotAttached`-adjacent failure via the zero-length return.
    pub fn send_rgba(&self, width: u32, height: u32, pixels: &[u8]) -> StreamSend {
        debug_assert_eq!(
            pixels.len(),
            (width as usize) * (height as usize) * 4,
            "RGBA buffer must be exactly width*height*4"
        );
        let channel = {
            let mut guard = self.inner.lock();
            match guard.take() {
                Some(channel) => channel,
                None => return StreamSend::NotAttached,
            }
        };
        let mut message = Vec::with_capacity(HEADER_LEN + pixels.len());
        message.extend_from_slice(&FRAME_MAGIC.to_le_bytes());
        message.extend_from_slice(&FRAME_VERSION.to_le_bytes());
        message.extend_from_slice(&width.to_le_bytes());
        message.extend_from_slice(&height.to_le_bytes());
        message.extend_from_slice(&FLAG_GPU_READBACK.to_le_bytes());
        message.extend_from_slice(pixels);

        let outcome = match channel.send(InvokeResponseBody::Raw(message)) {
            Ok(()) => {
                self.sent.fetch_add(1, Ordering::Relaxed);
                self.lifetime_sent.fetch_add(1, Ordering::Relaxed);
                StreamSend::Sent
            }
            Err(e) => {
                tracing::warn!("[FRAME-STREAM] channel rejected the frame ({e}); detaching stream");
                StreamSend::Dead
            }
        };
        if outcome != StreamSend::Dead {
            *self.inner.lock() = Some(channel);
        }
        outcome
    }

    /// Push one rendered frame's CPU pixels to the frontend.
    pub fn send_frame(&self, frame: &RenderedFrame) -> StreamSend {
        if frame.rgba.is_empty() {
            // GPU-only frames are not streamable — the live context asks
            // for readback while the stream is attached, so reaching here
            // always carries pixels.
            return StreamSend::NotAttached;
        }
        self.send_rgba(frame.width, frame.height, &frame.rgba)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn capturing_channel() -> (
        tauri::ipc::Channel<InvokeResponseBody>,
        Arc<Mutex<Vec<Vec<u8>>>>,
    ) {
        let captured = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let sink = captured.clone();
        let channel = tauri::ipc::Channel::new(move |body| {
            match body {
                InvokeResponseBody::Raw(bytes) => {
                    sink.lock().expect("captured sink poisoned").push(bytes);
                }
                InvokeResponseBody::Json(_) => {
                    panic!("frame stream must send raw bytes, not JSON")
                }
            }
            Ok(())
        });
        (channel, captured)
    }

    /// The frame stream must deliver exactly one "ORPV" message per frame,
    /// with the exact pixel payload, in attach order.
    #[test]
    fn send_rgba_delivers_one_message_per_frame() {
        let stream = FrameStream::new();
        let (channel, captured) = capturing_channel();
        stream.attach_channel(channel);

        let rgba = vec![0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        assert_eq!(StreamSend::Sent, stream.send_rgba(2, 1, &rgba));
        assert_eq!(StreamSend::Sent, stream.send_rgba(2, 1, &rgba));
        assert_eq!(2, stream.sent());
        assert!(stream.is_attached());

        let messages = captured.lock().unwrap();
        assert_eq!(2, messages.len());
        for msg in messages.iter() {
            assert_eq!(HEADER_LEN + 8, msg.len());
            assert_eq!(&FRAME_MAGIC.to_le_bytes(), &msg[0..4]);
            assert_eq!(FRAME_VERSION, u32::from_le_bytes(msg[4..8].try_into().unwrap()));
            assert_eq!(2, u32::from_le_bytes(msg[8..12].try_into().unwrap()));
            assert_eq!(1, u32::from_le_bytes(msg[12..16].try_into().unwrap()));
            assert_eq!(rgba, msg[HEADER_LEN..]);
        }
    }

    /// Two attaches in a row: the second channel receives frames, the first
    /// receives nothing further — exactly one pipeline is ever live.
    #[test]
    fn reattach_replaces_the_stream() {
        let stream = FrameStream::new();
        let (first, first_captured) = capturing_channel();
        let (second, second_captured) = capturing_channel();
        stream.attach_channel(first);
        stream.send_rgba(1, 1, &[1, 2, 3, 4]);
        stream.attach_channel(second);
        assert_eq!(StreamSend::Sent, stream.send_rgba(1, 1, &[5, 6, 7, 8]));

        assert_eq!(1, first_captured.lock().unwrap().len());
        assert_eq!(1, second_captured.lock().unwrap().len());
    }

    /// A detached stream refuses frames until re-attached.
    #[test]
    fn detached_stream_delivers_nothing() {
        let stream = FrameStream::new();
        let (channel, captured) = capturing_channel();
        stream.attach_channel(channel);
        stream.detach();
        assert_eq!(StreamSend::NotAttached, stream.send_rgba(1, 1, &[1, 2, 3, 4]));
        assert!(captured.lock().unwrap().is_empty());
        assert!(!stream.is_attached());

        let (again, again_captured) = capturing_channel();
        stream.attach_channel(again);
        assert_eq!(StreamSend::Sent, stream.send_rgba(1, 1, &[9, 9, 9, 9]));
        assert_eq!(1, again_captured.lock().unwrap().len());
    }

    /// A channel whose handler errors tears the stream down to `Dead` — the
    /// next call reports `NotAttached`, and the frame is reported lost.
    #[test]
    fn failing_channel_tears_the_stream_down() {
        let stream = FrameStream::new();
        let failing = tauri::ipc::Channel::new(|_body| -> tauri::Result<()> {
            Err(tauri::Error::InvalidArgs("frame_stream", "frame", serde_json::Error::io(
                std::io::Error::other("boom"),
            )))
        });
        stream.attach_channel(failing);
        assert_eq!(StreamSend::Dead, stream.send_rgba(1, 1, &[1, 2, 3, 4]));
        assert!(!stream.is_attached());
        assert_eq!(StreamSend::NotAttached, stream.send_rgba(1, 1, &[1, 2, 3, 4]));
    }
}
