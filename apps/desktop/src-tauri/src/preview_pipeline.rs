//! Preview pipeline — monotonic transport anchor + newest-frame-wins renderer
//! + delivery worker.

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};

use octavius_playback::frame_cache::FrameKey;
use octavius_playback::scene::{PreviewBackend, PreviewRenderContext, SceneStageTimings};

use ner_decoder::FrameProvider;
use ner_renderer::fonts::build_font_store_with_deadline;
use ner_renderer::FontStore;
use octavius_core::model::{ClipType, Project};

pub(crate) use crate::media_providers;
pub(crate) use crate::PreviewConfig;

pub mod settings;
pub mod timing;
pub mod scheduler;
pub mod ring;
pub(crate) mod gpu_flight;
pub mod tap;
pub mod waker;
pub mod snapshot;
pub(crate) mod snapshot_memory;
pub mod render;
#[cfg(test)]
mod tests;

pub use settings::*;
pub use timing::*;
pub use scheduler::*;
pub use ring::*;
pub use tap::*;
pub use waker::*;
pub use snapshot::*;
pub use render::*;

/// Materialize a GPU output on demand using its originating shared device.
pub(crate) fn read_gpu_preview_rgba(
    device: &ner_gpu::GpuDevice,
    texture: &wgpu::Texture,
    generation: Option<u64>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    if device.is_lost() || generation != Some(device.generation())
        || texture.width() != width || texture.height() != height
    {
        return Err("Preview GPU frame device or dimensions changed.".into());
    }
    let pixels = ner_gpu::readback_canonical(device, texture)
        .and_then(|frame| Ok(frame.to_rgba8_srgb_straight()?.data))
        .map_err(|error| error.to_string())?;
    if (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4))
        != Some(pixels.len())
    {
        return Err("Incomplete GPU preview readback.".into());
    }
    Ok(pixels)
}
