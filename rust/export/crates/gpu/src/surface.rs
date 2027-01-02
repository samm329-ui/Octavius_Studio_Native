//! Native surface presentation of an already-rendered GPU texture.
//!
//! Terminology (review P0-1): this is **not** a zero-copy path. A GPU→GPU
//! fullscreen blit still runs. What is eliminated is:
//!
//! * the GPU→CPU readback (`copy_texture_to_buffer` + `map_async`),
//! * the CPU-mediated Tauri IPC frame transfer,
//! * the WebView texture upload.
//!
//! The presenter owns its own small blit pipeline but **shares the process's
//! one warm `GpuDevice`** (review P0-3): no second device, no second adapter,
//! and no mutable borrow of the renderer's `RenderGraphExecutor`.

use crate::device::GpuDevice;
use std::num::NonZeroIsize;
use wgpu::rwh::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};

mod blit;
mod overlay;
pub use overlay::{OverlayShape, SurfaceOverlay};

/// Frame latency hint for the swapchain. `2` is the wgpu default and avoids
/// the documented CPU↔GPU serialization that some backends exhibit with `1`.
const FRAME_LATENCY: u32 = 2;

fn diagnostic_swapchain_readback() -> bool {
    std::env::var_os("OCTAVIUS_PREVIEW_SWAPCHAIN_READBACK").as_deref()
        == Some(std::ffi::OsStr::new("1"))
}

/// Fail-closed error surface. Every variant is recoverable by falling back to
/// the existing WebView/ORPV delivery path.
#[derive(Debug, thiserror::Error)]
pub enum SurfacePresentError {
    #[error("invalid window handle")]
    InvalidHandle,
    #[error("adapter cannot present to this window")]
    UnsupportedSurface,
    #[error("no surface configuration for {width}x{height}")]
    NoConfig { width: u32, height: u32 },
    #[error("frame has no GPU texture")]
    NoTexture,
    #[error("frame device generation {frame:?} differs from presenter {presenter}")]
    DeviceMismatch { frame: Option<u64>, presenter: u64 },
    #[error("device reported lost")]
    DeviceLost,
    #[error("surface was lost")]
    SurfaceLost,
    #[error("gpu error: {0}")]
    Gpu(String),
}

impl SurfacePresentError {
    /// Whether a new presenter built from a fresh device can plausibly
    /// recover this failure. Configuration errors (an unsupported window,
    /// missing swapchain configuration) must remain fail-closed until the
    /// layout or window is explicitly rebuilt.
    pub fn is_recoverable(&self) -> bool {
        matches!(
            self,
            Self::DeviceLost | Self::SurfaceLost | Self::DeviceMismatch { .. }
        )
    }
}

/// Whether a call actually put pixels on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentResult {
    /// The texture was blitted and presented.
    Presented,
    /// The swapchain had no frame ready; no error, nothing presented.
    Skipped,
}

/// Correlation supplied by the preview owner for an opt-in sampled presentation.
#[derive(Clone, Copy)]
pub struct GpuPresentTrace {
    pub context_id: u64,
    pub generation: u64,
    pub revision: u64,
    pub frame_index: u64,
    pub timestamp_us: i64,
    pub emit: fn(GpuPresentTraceEvent),
}

#[derive(Clone, Copy)]
pub struct GpuPresentTraceEvent {
    pub trace: GpuPresentTrace,
    pub stage: &'static str,
    pub elapsed_us: u64,
    pub gpu_ns: Option<f64>,
    pub device_generation: u64,
}

impl GpuPresentTrace {
    fn record(self, stage: &'static str, elapsed_us: u64, gpu_ns: Option<f64>, device_generation: u64) {
        (self.emit)(GpuPresentTraceEvent { trace: self, stage, elapsed_us, gpu_ns, device_generation });
    }
}

/// Bound diagnostic query readbacks even if the device stops making progress.
struct TraceReadbackPermit;
impl TraceReadbackPermit {
    fn acquire() -> Option<Self> {
        trace_readbacks().fetch_update(std::sync::atomic::Ordering::AcqRel, std::sync::atomic::Ordering::Relaxed,
            |n| (n < 4).then_some(n + 1)).ok().map(|_| Self)
    }
}
impl Drop for TraceReadbackPermit {
    fn drop(&mut self) {
        trace_readbacks().fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}
fn trace_readbacks() -> &'static std::sync::atomic::AtomicUsize {
    static PENDING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    &PENDING
}

/// Presents `RenderedFrame.texture` onto a Win32-child-window swapchain.
///
/// Drop this **before** destroying its HWND: the `wgpu::Surface` borrows the
/// window handle for its whole lifetime (review P0-6).
pub struct SurfacePresenter {
    device: GpuDevice,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    bind_group_layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    /// Explicit FP16 → display blit for quality-profile frames.
    fp16_pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    generation: u64,
    overlay: Option<SurfaceOverlay>,
    overlay_renderer: overlay::OverlayRenderer,
}

impl SurfacePresenter {
    /// Diagnostic-only pattern, submitted through the same swapchain blit.
    /// The caller must explicitly enable qualification mode.
    pub fn present_diagnostic_bars(&mut self) -> Result<PresentResult, SurfacePresentError> {
        let (width, height) = self.size();
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = self.device.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("preview qualification bars"),
            size, mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let colors = [[255,255,255,255], [255,255,0,255], [0,255,255,255],
            [0,255,0,255], [255,0,255,255], [255,0,0,255], [0,0,255,255], [0,0,0,255]];
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        for _ in 0..height {
            for x in 0..width {
                pixels.extend_from_slice(&colors[((x as u64 * 8 / width as u64) as usize).min(7)]);
            }
        }
        self.device.queue.write_texture(
            wgpu::ImageCopyTexture { texture: &texture, mip_level: 0,
                origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &pixels, wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(width * 4),
                rows_per_image: Some(height) }, size);
        self.present(&texture, Some(self.generation))
    }

    /// Blocking GPU readback for opt-in qualification only.
    pub fn diagnostic_readback(&self, texture: &wgpu::Texture) -> Result<Vec<u8>, String> {
        crate::canonical::readback_canonical(&self.device, texture)
            .and_then(|frame| Ok(frame.to_rgba8_srgb_straight()?.data))
            .map_err(|error| error.to_string())
    }

    /// Present a validated GPU canonical frame without readback or upload.
    pub fn present_canonical(
        &mut self,
        frame: &crate::canonical::GpuCanonicalFrame,
    ) -> Result<PresentResult, SurfacePresentError> {
        self.present_canonical_with_trace(frame, None)
    }

    /// Optional diagnostics carry identity only. Presentation ownership is unchanged.
    pub fn present_canonical_with_trace(
        &mut self,
        frame: &crate::canonical::GpuCanonicalFrame,
        trace: Option<GpuPresentTrace>,
    ) -> Result<PresentResult, SurfacePresentError> {
        frame.validate_consumer_generation(self.generation)
            .map_err(|_| SurfacePresentError::DeviceMismatch {
                frame: Some(frame.device_generation), presenter: self.generation,
            })?;
        let fp16 = frame.descriptor.format == ner_color::frame::PixelFormat::Rgba16Float;
        self.present_with_pipeline(&frame.texture, Some(frame.device_generation), fp16, trace)
    }
    /// Create a presenter for `hwnd` using the process's existing warm device.
    ///
    /// # Safety
    ///
    /// `hwnd` must be a live Win32 window handle and must remain valid until
    /// this presenter (and the `wgpu::Surface` it owns) has been dropped.
    pub unsafe fn new(
        hwnd: isize,
        device: GpuDevice,
        width: u32,
        height: u32,
    ) -> Result<Self, SurfacePresentError> {
        let raw = NonZeroIsize::new(hwnd).ok_or(SurfacePresentError::InvalidHandle)?;
        // SAFETY: the caller guarantees a live HWND that outlives `self`. The
        // raw handles are copied into the surface and retained until drop.
        let surface = unsafe {
            device.instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: RawDisplayHandle::Windows(WindowsDisplayHandle::new()),
                raw_window_handle: RawWindowHandle::Win32(Win32WindowHandle::new(raw)),
            })
        }
        .map_err(|e| SurfacePresentError::Gpu(e.to_string()))?;

        if !device.adapter().is_surface_supported(&surface) {
            return Err(SurfacePresentError::UnsupportedSurface);
        }

        let config = Self::build_config(&surface, &device, width, height)?;
        tracing::info!(
            target: "native_preview",
            hwnd, width = config.width, height = config.height,
            format = ?config.format, present_mode = ?config.present_mode,
            alpha_mode = ?config.alpha_mode,
            capabilities = ?surface.get_capabilities(device.adapter()),
            "native preview swapchain configured for HWND"
        );
        let bind_group_layout = blit::create_blit_layout(&device);
        let (pipeline, sampler) = blit::build_blit(&device, config.format, &bind_group_layout);
        let (fp16_pipeline, _) = blit::build_fp16_blit(&device, config.format, &bind_group_layout);
        // Configure BEFORE handing the presenter out: `get_current_texture()`
        // panics ("Surface was not configured?") on an unconfigured surface.
        surface.configure(&device.device, &config);
        let generation = device.generation();
        let overlay_renderer = overlay::OverlayRenderer::new(&device, config.format);

        Ok(Self {
            device,
            surface,
            config,
            bind_group_layout,
            pipeline,
            fp16_pipeline,
            sampler,
            generation,
            overlay: None,
            overlay_renderer,
        })
    }

    /// Update editor-only presentation geometry. The source texture remains untouched.
    pub fn set_overlay(&mut self, overlay: Option<SurfaceOverlay>) {
        self.overlay = overlay;
        self.overlay_renderer.update(&self.device, self.overlay.as_ref(), self.size(), self.config.format);
    }

    /// Process-unique identity of the device that owns this presenter.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// True when the shared device has reported a genuine mid-session loss.
    pub fn is_lost(&self) -> bool {
        self.device.is_lost()
    }

    /// Current swapchain extent, in device pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Reconfigure for a new device-pixel extent. No-op when unchanged.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), SurfacePresentError> {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.config.width && height == self.config.height {
            return Ok(());
        }
        let previous_format = self.config.format;
        self.config = Self::build_config(&self.surface, &self.device, width, height)?;
        if self.config.format != previous_format {
            let (pipeline, sampler) =
                blit::build_blit(&self.device, self.config.format, &self.bind_group_layout);
            let (fp16_pipeline, _) =
                blit::build_fp16_blit(&self.device, self.config.format, &self.bind_group_layout);
            self.pipeline = pipeline;
            self.fp16_pipeline = fp16_pipeline;
            self.sampler = sampler;
            self.overlay_renderer = overlay::OverlayRenderer::new(&self.device, self.config.format);
        }
        self.overlay_renderer.update(&self.device, self.overlay.as_ref(), (width, height), self.config.format);
        self.surface.configure(&self.device.device, &self.config);
        Ok(())
    }

    /// Blit one rendered texture to the swapchain.
    ///
    /// The `device_generation` guard is mandatory: a texture created by a
    /// different device cannot legally be sampled here.
    pub fn present(
        &mut self,
        texture: &wgpu::Texture,
        device_generation: Option<u64>,
    ) -> Result<PresentResult, SurfacePresentError> {
        self.present_with_pipeline(texture, device_generation, false, None)
    }

    fn present_with_pipeline(
        &mut self,
        texture: &wgpu::Texture,
        device_generation: Option<u64>,
        fp16: bool,
        trace: Option<GpuPresentTrace>,
    ) -> Result<PresentResult, SurfacePresentError> {
        if self.device.is_lost() {
            return Err(SurfacePresentError::DeviceLost);
        }
        match device_generation {
            Some(generation) if generation == self.generation => {}
            other => return Err(SurfacePresentError::DeviceMismatch {
                frame: other,
                presenter: self.generation,
            }),
        }

        let acquire_started = trace.map(|_| std::time::Instant::now());
        let (width, height) = (self.config.width, self.config.height);
        // wgpu 0.19 reports "should be reconfigured" as `SurfaceTexture.suboptimal`,
        // NOT as a `SurfaceError` variant (review P0-2).
        let surface_texture = match self.surface.get_current_texture() {
            Ok(texture) => texture,
            Err(wgpu::SurfaceError::Timeout) => return Ok(PresentResult::Skipped),
            Err(wgpu::SurfaceError::Outdated) => {
                self.resize(width.max(1), height.max(1))?;
                self.surface
                    .get_current_texture()
                    .map_err(|e| SurfacePresentError::Gpu(e.to_string()))?
            }
            Err(wgpu::SurfaceError::Lost) => return Err(SurfacePresentError::SurfaceLost),
            Err(e) => return Err(SurfacePresentError::Gpu(e.to_string())),
        };
        if let (Some(trace), Some(started)) = (trace, acquire_started) {
            trace.record("surface_acquire", started.elapsed().as_micros() as u64, None, self.generation);
        }
        let suboptimal = surface_texture.suboptimal;

        let source_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("preview_surface_bind_group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&source_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let target_view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("preview_surface_present"),
            });
        // Sample the native blit and its overlay pass using GPU timestamps.
        // This measures this pass only, excluding scene rendering and upload.
        static TIMESTAMP_SUBMISSIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let timestamp_enabled = self.device.device.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let timestamp_sample = if timestamp_enabled {
            let id = TIMESTAMP_SUBMISSIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let selected = trace.is_some() || (id < 3600 && id % 30 == 0);
            selected.then(TraceReadbackPermit::acquire).flatten().map(|permit| {
                let queries = self.device.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("preview blit timestamps"), ty: wgpu::QueryType::Timestamp, count: 2,
                });
                let resolve = self.device.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("preview timestamp resolve"), size: 16,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                });
                let read = std::sync::Arc::new(self.device.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("preview timestamp read"), size: 16,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }));
                (id, queries, resolve, read, permit)
            })
        } else { None };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("preview_surface_blit"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: timestamp_sample.as_ref().map(|(_, queries, _, _, _)| wgpu::RenderPassTimestampWrites {
                    query_set: queries, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1),
                }),
                occlusion_query_set: None,
            });
            pass.set_pipeline(if fp16 {
                &self.fp16_pipeline
            } else {
                &self.pipeline
            });
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..6, 0..1);
            self.overlay_renderer.draw(&mut pass);
        }
        if let Some((_, queries, resolve, read, _)) = timestamp_sample.as_ref() {
            encoder.resolve_query_set(queries, 0..2, resolve, 0);
            encoder.copy_buffer_to_buffer(resolve, 0, read, 0, 16);
        }
        // Qualification only. Copy the actual render attachment before present
        // when the surface supports COPY_SRC. Never used as a delivery path.
        static READBACKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let readback = if diagnostic_swapchain_readback()
            && self.config.usage.contains(wgpu::TextureUsages::COPY_SRC)
            && matches!(self.config.format, wgpu::TextureFormat::Rgba8Unorm
                | wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm
                | wgpu::TextureFormat::Bgra8UnormSrgb)
            && READBACKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3
        {
            let pitch = (width * 4 + 255) & !255;
            let buffer = self.device.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("preview swapchain qualification"),
                size: pitch as u64 * height as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.copy_texture_to_buffer(
                wgpu::ImageCopyTexture { texture: &surface_texture.texture, mip_level: 0,
                    origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::ImageCopyBuffer { buffer: &buffer, layout: wgpu::ImageDataLayout {
                    offset: 0, bytes_per_row: Some(pitch), rows_per_image: Some(height) } },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 });
            Some((buffer, pitch))
        } else { None };
        // Opt-in completion observation. A queue callback includes polling and
        // scheduling delay; it is an upper bound, not a GPU timestamp query.
        static COMPLETION_PROBE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        static SUBMISSIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sample = if *COMPLETION_PROBE.get_or_init(|| {
            std::env::var_os("OCTAVIUS_PREVIEW_GPU_COMPLETION").as_deref()
                == Some(std::ffi::OsStr::new("1"))
        }) {
            let id = SUBMISSIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            (id < 3600 && id % 30 == 0).then(|| (id, std::time::Instant::now()))
        } else { None };
        let submit_started = trace.map(|_| std::time::Instant::now());
        self.device.queue.submit(Some(encoder.finish()));
        if let (Some(trace), Some(started)) = (trace, submit_started) {
            let submitted_at = std::time::Instant::now();
            trace.record("finish_and_submit", submitted_at.duration_since(started).as_micros() as u64, None, self.generation);
            if let Some(permit) = TraceReadbackPermit::acquire() {
                let device_generation = self.generation;
                self.device.queue.on_submitted_work_done(move || {
                    trace.record("queue_completion_observed", submitted_at.elapsed().as_micros() as u64, None, device_generation);
                    drop(permit);
                });
            } else {
                trace.record("completion_sample_capacity", 0, None, self.generation);
            }
            if !timestamp_enabled {
                trace.record("gpu_timestamp_unavailable", 0, None, self.generation);
            } else if timestamp_sample.is_none() {
                trace.record("gpu_query_capacity", 0, None, self.generation);
            }
        }
        if let Some((id, _queries, _resolve, read, permit)) = timestamp_sample {
            let period = self.device.queue.get_timestamp_period() as f64;
            let mapped = std::sync::Arc::clone(&read);
            let device_generation_for_trace = self.generation;
            read.slice(..).map_async(wgpu::MapMode::Read, move |result| {
                if result.is_ok() {
                    let data = mapped.slice(..).get_mapped_range();
                    let begin = u64::from_le_bytes(data[0..8].try_into().unwrap());
                    let end = u64::from_le_bytes(data[8..16].try_into().unwrap());
                    if let Some(ticks) = end.checked_sub(begin) {
                        if let Some(trace) = trace {
                            trace.record("blit_and_overlay_gpu", 0, Some(ticks as f64 * period), device_generation_for_trace);
                        } else {
                            eprintln!("[PREVIEW-GPU-TIMESTAMP] id={id} blit_and_overlay_ns={:.0} period_ns={period}", ticks as f64 * period);
                        }
                    }
                    drop(data);
                    mapped.unmap();
                } else {
                    if let Some(trace) = trace {
                        trace.record("gpu_query_map_failed", 0, None, device_generation_for_trace);
                    } else {
                        eprintln!("[PREVIEW-GPU-TIMESTAMP] id={id} map_failed={result:?}");
                    }
                }
                drop(permit);
            });
        }
        if timestamp_enabled {
            self.device.device.poll(wgpu::Maintain::Poll);
        }
        if let Some((id, started)) = sample {
            let submitted_us = started.elapsed().as_micros();
            self.device.queue.on_submitted_work_done(move || {
                eprintln!("[PREVIEW-GPU-FENCE] id={id} submit_us={submitted_us} observed_complete_us={}",
                    started.elapsed().as_micros());
            });
        }
        if let Some((buffer, pitch)) = readback {
            let (tx, rx) = std::sync::mpsc::channel();
            buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
            self.device.device.poll(wgpu::Maintain::Wait);
            match rx.recv() {
                Ok(Ok(())) => {
                    let data = buffer.slice(..).get_mapped_range();
                    let nonblack: usize = data.chunks_exact(pitch as usize)
                        .map(|row| row[..width as usize * 4].chunks_exact(4)
                            .filter(|p| p[0] != 0 || p[1] != 0 || p[2] != 0).count()).sum();
                    eprintln!("[PREVIEW-SWAPCHAIN] format={:?} size={}x{} nonblack={}",
                        self.config.format, width, height, nonblack);
                    drop(data);
                    buffer.unmap();
                }
                other => eprintln!("[PREVIEW-SWAPCHAIN] readback failed: {other:?}"),
            }
        }
        let present_started = trace.map(|_| std::time::Instant::now());
        surface_texture.present();
        if let (Some(trace), Some(started)) = (trace, present_started) {
            trace.record("present_call_return", started.elapsed().as_micros() as u64, None, self.generation);
        }
        if let Some((id, started)) = sample {
            eprintln!("[PREVIEW-GPU-PRESENT] id={id} cpu_present_return_us={}",
                started.elapsed().as_micros());
            self.device.device.poll(wgpu::Maintain::Poll);
        }

        if suboptimal {
            self.resize(width, height)?;
        }
        Ok(PresentResult::Presented)
    }

    fn build_config(
        surface: &wgpu::Surface<'_>,
        device: &GpuDevice,
        width: u32,
        height: u32,
    ) -> Result<wgpu::SurfaceConfiguration, SurfacePresentError> {
        let width = width.max(1);
        let height = height.max(1);
        let mut config = surface
            .get_default_config(device.adapter(), width, height)
            .ok_or(SurfacePresentError::NoConfig { width, height })?;
        config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        if diagnostic_swapchain_readback()
            && surface.get_capabilities(device.adapter()).usages.contains(wgpu::TextureUsages::COPY_SRC)
        {
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        // Live preview only needs the newest frame. On Windows, Mailbox
        // avoids the measured FIFO acquisition stalls when supported.
        // Fifo remains the guaranteed fallback and can be forced for diagnosis.
        config.present_mode = wgpu::PresentMode::Fifo;
        let force_fifo = std::env::var_os("OCTAVIUS_PRESENT_MODE").as_deref()
            == Some(std::ffi::OsStr::new("fifo"));
        if cfg!(windows) && !force_fifo {
            let modes = surface.get_capabilities(device.adapter()).present_modes;
            if modes.contains(&wgpu::PresentMode::Mailbox) {
                config.present_mode = wgpu::PresentMode::Mailbox;
            }
        }
        config.desired_maximum_frame_latency = FRAME_LATENCY;
        Ok(config)
    }

}

#[cfg(test)]
mod tests {
    #[test]
    fn diagnostic_readback_permits_are_bounded_and_released() {
        let permits: Vec<_> = (0..4).map(|_| super::TraceReadbackPermit::acquire().unwrap()).collect();
        assert!(super::TraceReadbackPermit::acquire().is_none());
        drop(permits);
        assert!(super::TraceReadbackPermit::acquire().is_some());
    }
    use super::*;

    #[tokio::test]
    async fn fp16_and_rgba8_blit_pipelines_build_on_real_device() {
        let Ok(Some(dev)) = GpuDevice::new().await else {
            eprintln!("SKIP fp16 blit pipeline build: no GPU adapter");
            return;
        };
        for format in [
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::Bgra8UnormSrgb,
            wgpu::TextureFormat::Rgba8Unorm,
        ] {
            let layout = blit::create_blit_layout(&dev);
            let (rgba_pipeline, _) = blit::build_blit(&dev, format, &layout);
            let (fp16_pipeline, _) = blit::build_fp16_blit(&dev, format, &layout);
            let _ = rgba_pipeline.get_bind_group_layout(0);
            let _ = fp16_pipeline.get_bind_group_layout(0);
        }
        eprintln!("[2C_PREVIEW] FP16/RGBA8 blit pipelines built on {}", dev.adapter_info.name);
    }

    #[test]
    fn device_and_surface_loss_are_recoverable_but_configuration_is_not() {
        assert!(SurfacePresentError::DeviceLost.is_recoverable());
        assert!(SurfacePresentError::SurfaceLost.is_recoverable());
        assert!(SurfacePresentError::DeviceMismatch {
            frame: Some(1),
            presenter: 0,
        }
        .is_recoverable());
        assert!(!SurfacePresentError::UnsupportedSurface.is_recoverable());
        assert!(!SurfacePresentError::InvalidHandle.is_recoverable());
        assert!(!SurfacePresentError::Gpu("bad pipeline".into()).is_recoverable());
    }

    #[test]
    fn present_result_is_copy_eq() {
        let a = PresentResult::Presented;
        let b = a;
        assert_eq!(a, b);
        assert_ne!(a, PresentResult::Skipped);
    }

    #[test]
    fn error_messages_are_lowercase_without_trailing_punctuation() {
        let err = SurfacePresentError::InvalidHandle;
        let message = err.to_string();
        assert!(message.chars().next().is_some_and(|c| c.is_lowercase()));
        assert!(!message.ends_with('.'));
    }
}
