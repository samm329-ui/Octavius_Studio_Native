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
//! Wire format is the ORPV v2 header (`preview_identity.rs`, 72 bytes) plus
//! RGBA8 pixels. Every frame carries its producing context, generation,
//! revision, monotonic publication sequence and exact timeline position, so
//! the canvas can reject a frame that is no longer allowed to be shown.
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

use crate::preview_identity::{
    next_context_id, write_header, FLAG_GPU_READBACK, FramePublishIdentity, HEADER_LEN,
};
use crate::preview_pipeline::RenderedFrame;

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
    /// Identity of the currently attached context (1 = canonical live).
    context_id: AtomicU64,
    /// Monotonic publication sequence for this attachment. Reset on attach,
    /// NEVER on generation change: sequence ordering survives supersession.
    sequence: AtomicU64,
}

impl Default for FrameStream {
    fn default() -> Self {
        Self {
            inner: Mutex::new(None),
            sent: AtomicU64::new(0),
            lifetime_sent: AtomicU64::new(0),
            context_id: AtomicU64::new(0),
            sequence: AtomicU64::new(0),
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
    pub fn attach(&self, webview: Webview, channel_id: JavaScriptChannelId) -> u64 {
        let channel = channel_id.channel_on(webview);
        let context_id = next_context_id();
        *self.inner.lock() = Some(channel);
        self.sent.store(0, Ordering::Relaxed);
        self.sequence.store(0, Ordering::Release);
        self.context_id.store(context_id, Ordering::Release);
        tracing::info!(
            context_id,
            "[FRAME-STREAM] stream attached — one authoritative preview pipeline is live"
        );
        context_id
    }

    /// Attach a raw channel (the test/integration seam). Installing a
    /// channel directly exercises the exact same delivery path the frontend
    /// drives over IPC — no webview required.
    #[cfg(test)]
    pub fn attach_channel(&self, channel: tauri::ipc::Channel<InvokeResponseBody>) -> u64 {
        let context_id = next_context_id();
        *self.inner.lock() = Some(channel);
        self.sent.store(0, Ordering::Relaxed);
        self.sequence.store(0, Ordering::Release);
        self.context_id.store(context_id, Ordering::Release);
        context_id
    }

    /// The context id of the current attachment. Producers stamp it into
    /// every frame so a frame from a detached attachment cannot be presented.
    pub fn context_id(&self) -> u64 {
        self.context_id.load(Ordering::Acquire)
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
    pub fn send_rgba(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        identity: &FramePublishIdentity,
    ) -> StreamSend {
        debug_assert_eq!(
            pixels.len(),
            (width as usize) * (height as usize) * 4,
            "RGBA buffer must be exactly width*height*4"
        );
        // Hold the channel guard across the send. The old take/send/reinsert
        // pattern let a concurrent attach install a new channel that was then
        // overwritten by the old one being reinserted — a stale attachment
        // could silently replace a newer one. One guard makes ownership
        // atomic for the whole delivery; attach/detach simply wait.
        let mut guard = self.inner.lock();
        let Some(channel) = guard.as_ref() else {
            return StreamSend::NotAttached;
        };
        let sequence = self.sequence.fetch_add(1, Ordering::AcqRel) + 1;
        let mut message = Vec::with_capacity(HEADER_LEN + pixels.len());
        write_header(
            &mut message,
            width,
            height,
            FLAG_GPU_READBACK,
            identity,
            sequence,
        );
        message.extend_from_slice(pixels);

        // Stage D: the real ORPV wire byte count, measured at the send site.
        let wire_bytes = message.len() as u64;
        match channel.send(InvokeResponseBody::Raw(message)) {
            Ok(()) => {
                ner_protocol::perf::perf().orpv_payload(wire_bytes);
                self.sent.fetch_add(1, Ordering::Relaxed);
                self.lifetime_sent.fetch_add(1, Ordering::Relaxed);
                StreamSend::Sent
            }
            Err(e) => {
                tracing::warn!("[FRAME-STREAM] channel rejected the frame ({e}); detaching stream");
                *guard = None;
                StreamSend::Dead
            }
        }
    }

    /// Push one rendered frame's CPU pixels to the frontend.
    pub fn send_frame(&self, frame: &RenderedFrame, identity: &FramePublishIdentity) -> StreamSend {
        if frame.rgba.is_empty() {
            // GPU-only frames are not streamable — the live context asks
            // for readback while the stream is attached, so reaching here
            // always carries pixels.
            return StreamSend::NotAttached;
        }
        self.send_rgba(frame.width, frame.height, &frame.rgba, identity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview_identity::{
        PreviewContextKind, FRAME_MAGIC, FRAME_VERSION,
    };
    use std::sync::{Arc, Mutex};

    fn identity() -> FramePublishIdentity {
        FramePublishIdentity {
            kind: PreviewContextKind::Live,
            context_id: 1,
            generation: 1,
            revision: 1,
            frame_index: 1,
            timestamp_us: 33_333,
        }
    }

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
        assert_eq!(StreamSend::Sent, stream.send_rgba(2, 1, &rgba, &identity()));
        assert_eq!(StreamSend::Sent, stream.send_rgba(2, 1, &rgba, &identity()));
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
        stream.send_rgba(1, 1, &[1, 2, 3, 4], &identity());
        stream.attach_channel(second);
        assert_eq!(StreamSend::Sent, stream.send_rgba(1, 1, &[5, 6, 7, 8], &identity()));

        assert_eq!(1, first_captured.lock().unwrap().len());
        assert_eq!(1, second_captured.lock().unwrap().len());
    }

    /// Publication sequence is monotonic across generation changes within one
    /// attachment; a new attachment gets a fresh context id and sequence.
    #[test]
    fn sequence_survives_generations_and_reattach_starts_new_context() {
        let stream = FrameStream::new();
        let (first, first_captured) = capturing_channel();
        let context_id = stream.attach_channel(first);
        let mut id = identity();
        id.context_id = context_id;
        stream.send_rgba(1, 1, &[1, 2, 3, 4], &id);
        id.generation = 99;
        stream.send_rgba(1, 1, &[5, 6, 7, 8], &id);

        let (second, second_captured) = capturing_channel();
        let new_context_id = stream.attach_channel(second);
        assert_ne!(context_id, new_context_id);
        id.context_id = new_context_id;
        id.generation = 1;
        stream.send_rgba(1, 1, &[9, 9, 9, 9], &id);

        let first_msgs = first_captured.lock().unwrap();
        assert_eq!(2, first_msgs.len());
        assert_eq!(1, u64::from_le_bytes(first_msgs[0][48..56].try_into().unwrap()));
        assert_eq!(2, u64::from_le_bytes(first_msgs[1][48..56].try_into().unwrap()));
        assert_eq!(
            context_id,
            u64::from_le_bytes(first_msgs[0][24..32].try_into().unwrap())
        );
        drop(first_msgs);

        let second_msgs = second_captured.lock().unwrap();
        assert_eq!(1, second_msgs.len());
        assert_eq!(1, u64::from_le_bytes(second_msgs[0][48..56].try_into().unwrap()));
        assert_eq!(
            new_context_id,
            u64::from_le_bytes(second_msgs[0][24..32].try_into().unwrap())
        );
    }

    /// A detached stream refuses frames until re-attached.
    #[test]
    fn detached_stream_delivers_nothing() {
        let stream = FrameStream::new();
        let (channel, captured) = capturing_channel();
        stream.attach_channel(channel);
        stream.detach();
        assert_eq!(StreamSend::NotAttached, stream.send_rgba(1, 1, &[1, 2, 3, 4], &identity()));
        assert!(captured.lock().unwrap().is_empty());
        assert!(!stream.is_attached());

        let (again, again_captured) = capturing_channel();
        stream.attach_channel(again);
        assert_eq!(StreamSend::Sent, stream.send_rgba(1, 1, &[9, 9, 9, 9], &identity()));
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
        assert_eq!(StreamSend::Dead, stream.send_rgba(1, 1, &[1, 2, 3, 4], &identity()));
        assert!(!stream.is_attached());
        assert_eq!(StreamSend::NotAttached, stream.send_rgba(1, 1, &[1, 2, 3, 4], &identity()));
    }
}
