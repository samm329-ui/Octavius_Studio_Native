pub mod canonical;
pub mod device;
pub mod executor;
pub mod parity_probe;
pub mod readback_ring;
pub mod resource_budget;
pub mod shader_cache;
pub mod shaders;
pub mod surface;

pub use canonical::{
    canonical_to_gpu_bytes, canonical_working_f16_bytes, gpu_readback_to_canonical,
    readback_canonical, upload_canonical_texture, upload_canonical_working_texture,
    GpuCanonicalFrame, GpuFrameError, GpuRepresentation, GPU_COPY_ROW_ALIGNMENT, GPU_F16_BYTES_PER_PIXEL, GPU_F16_FORMAT,
    GPU_WORKING_ALPHA, GPU_WORKING_BYTES_PER_PIXEL, GPU_WORKING_COLOR, GPU_WORKING_FORMAT,
};
pub use device::{device_loss_event_count, mark_shutdown, GpuDevice};
pub use executor::effects::{has_shader_for, supports_shader_kind};
pub use executor::{GpuFetchFailure, GpuFetchFailureReason, RenderGraphExecutor};
pub use parity_probe::{render_effect_probe, render_transition_probe_with_frames};
pub use readback_ring::{ReadbackLease, ReadbackRing, READBACK_RING_CAPACITY};
pub use resource_budget::{GPU_LAST_GOOD_MEDIA_MAX_ENTRIES, GPU_MEDIA_TEXTURE_BUDGET_BYTES};
pub use shader_cache::ShaderCache;
pub use surface::{PresentResult, SurfacePresentError, SurfacePresenter};

#[cfg(test)]
mod canonical_tests;
