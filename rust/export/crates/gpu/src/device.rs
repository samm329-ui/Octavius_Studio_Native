use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use anyhow::Result;

/// Process-wide counter handing out a fresh identity to every device build.
/// Two devices built in the same process NEVER share a generation, even if
/// they come from identical adapters — that is exactly the invariant the
/// presenter uses to refuse textures from an incompatible device.
static NEXT_DEVICE_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Set when the application is tearing down (main window close requested).
/// wgpu 0.19 unconditionally fires the device-lost closure with
/// `DeviceLostReason::Unknown`/`"Device dropped."` whenever the last `Device`
/// handle drops — which happens at every clean shutdown. Without this gate a
/// routine exit is indistinguishable in the logs from a real mid-session
/// loss. Set via [`mark_shutdown`]; the device-loss callback reads it.
pub(crate) static APP_SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

/// Process-wide count of devices wgpu reported lost *while the app was not
/// shutting down*. Diagnostic only — recovery cadence is driven by the
/// preview slot's own cooldown, not by this counter.
static DEVICE_LOSS_EVENTS: AtomicU64 = AtomicU64::new(0);

/// Mark the application as tearing down. Idempotent; called once from the
/// main-window close hook.
pub fn mark_shutdown() {
    APP_SHUTTING_DOWN.store(true, Ordering::Release);
}

/// Number of genuine mid-session device losses recorded so far (i.e. the
/// device-lost callback fired while the app was not shutting down).
pub fn device_loss_event_count() -> u64 {
    DEVICE_LOSS_EVENTS.load(Ordering::Relaxed)
}

/// Wraps a wgpu device and queue with adapter info for diagnostics.
///
/// Cloning shares the SAME underlying device: the inner handle block is
/// reference-counted (wgpu 0.19's `Device`/`Queue` are not `Clone`, so the
/// sharing lives one level up). A clone therefore never creates a second
/// device — it is how preview contexts share one warm device instead of each
/// paying acquisition. Field reads (`device.device`, `.queue`,
/// `.adapter_info`, `.limits`, `.device_lost`) keep working through the
/// [`Deref`](std::ops::Deref) impl below.
#[derive(Clone)]
pub struct GpuDevice {
    inner: Arc<GpuDeviceInner>,
}

/// Shared handle block behind [`GpuDevice`]. Public only because it names
/// the `Deref` target; construct devices via `GpuDevice::new`, never
/// directly. `adapter_info` stays public (cross-crate diagnostics read it);
/// everything else is crate-internal.
pub struct GpuDeviceInner {
    pub instance: wgpu::Instance,
    /// The adapter this device was created from. wgpu 0.19's `Adapter` is not
    /// `Clone` (it owns a registration into its instance), so it is moved in
    /// here once and never duplicated — surface-capability queries use it
    /// instead of re-requesting a second adapter.
    pub(crate) adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_info: wgpu::AdapterInfo,
    pub limits: wgpu::Limits,
    /// Process-unique identity assigned at device creation. Two devices never
    /// share one, even when they are built back-to-back in the same process
    /// from the same adapter. Presenters use it to refuse textures whose
    /// originating device is not this one.
    pub(crate) device_generation: u64,
    /// Set to true when the device is suspected lost
    /// (`set_device_lost_callback` below writes it; [`GpuDevice::is_lost`]
    /// reads it; the recovery boundary in the preview context consumes it)
    pub(crate) device_lost: Arc<AtomicBool>,
    /// Set when this device is being discarded deliberately (e.g. it lost
    /// the shared-slot publish race and is dropped right afterwards). The
    /// unconditional wgpu 0.19 drop-closure fires for this drop exactly as
    /// it does for an unexpected loss, so without this mark every race loser
    /// is misreported as a device loss.
    pub(crate) expected_drop: Arc<AtomicBool>,
}

impl std::ops::Deref for GpuDevice {
    type Target = GpuDeviceInner;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl GpuDevice {
    /// Initialize a GPU device, requesting the high-performance adapter.
    /// Returns Ok(None) if no GPU adapter is available (caller should fall back to CPU).
    pub async fn new() -> Result<Option<Self>> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
            })
            .await;

        let adapter = match adapter {
            Some(a) => a,
            None => {
                tracing::warn!("[GPU] No GPU adapter found");
                return Ok(None);
            }
        };

        let adapter_info = adapter.get_info();
        tracing::info!(
            "[GPU] Adapter: {} ({:?}) backend={:?}",
            adapter_info.name,
            adapter_info.device_type,
            adapter_info.backend,
        );

        let device_lost = Arc::new(AtomicBool::new(false));
        let expected_drop = Arc::new(AtomicBool::new(false));

        // Hardware timestamps are opt-in for qualification. Request only a
        // feature the selected adapter actually supports.
        let timestamp_requested = std::env::var_os("OCTAVIUS_PREVIEW_GPU_TIMESTAMPS").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        let required_features = if timestamp_requested && adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            wgpu::Features::TIMESTAMP_QUERY
        } else {
            wgpu::Features::empty()
        };
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("Native Export GPU Renderer"),
                    required_features,
                    required_limits: wgpu::Limits::default(),
                },
                None,
            )
            .await?;

        let limits = device.limits();
        let device_generation = NEXT_DEVICE_GENERATION.fetch_add(1, Ordering::Relaxed);

        // Device-loss signal (the executor's `is_lost` gate reads this flag):
        // wgpu-core invokes the callback exactly once when the underlying HAL
        // device dies (driver reset, adapter removal), on the thread that
        // detected it — hence `Send`. Capturing a flag clone (not `self`) is
        // what keeps the callback alive independently of the wrapper that
        // registered it.
        //
        // Note: wgpu 0.19 ALSO fires this closure — with `DeviceLostReason::
        // Unknown` and the message "Device dropped." — when the last `Device`
        // handle is dropped for any reason, including clean shutdown. The
        // `APP_SHUTTING_DOWN` gate distinguishes the two: at shutdown this is
        // an informational line and the flag is NOT set; mid-session it is a
        // real loss, the flag IS set, and the recovery boundary retires the
        // slot.
        let lost_flag = device_lost.clone();
        let expected_flag = expected_drop.clone();
        device.set_device_lost_callback(move |reason, message| {
            if APP_SHUTTING_DOWN.load(Ordering::Acquire) || expected_flag.load(Ordering::Acquire) {
                tracing::info!(
                    target: "native_preview",
                    reason = ?reason,
                    message = message,
                    generation = device_generation,
                    "[GPU] device dropped (expected teardown, not a loss)"
                );
                return;
            }
            DEVICE_LOSS_EVENTS.fetch_add(1, Ordering::Relaxed);
            tracing::error!(
                target: "native_preview",
                reason = ?reason,
                message = message,
                generation = device_generation,
                "[GPU] device LOST (flag set; preview recovery boundary will retire it)"
            );
            lost_flag.store(true, Ordering::SeqCst);
        });

        // wgpu 0.19's DEFAULT uncaptured-error handler panics. After a real
        // loss the device is invalid, so every remaining create/submit on it
        // becomes a validation error — without this handler each one would
        // panic the calling worker (the live render worker runs under
        // `run_guarded`, which records and RE-RAISES: a dead worker, not a
        // recovery). Logging instead degrades a lost or buggy device to
        // per-frame executor failures and the existing per-frame CPU
        // fallback, while the loss flag above drives the one-time
        // retirement. Errors still surface per frame in logs; nothing is
        // silently swallowed.
        device.on_uncaptured_error(Box::new(|error| {
            tracing::error!("[GPU] uncaptured wgpu error: {error}");
        }));

        tracing::info!(
            "[GPU] Device initialized: max_texture_dimension_2d={}",
            limits.max_texture_dimension_2d,
        );

        Ok(Some(Self {
            inner: Arc::new(GpuDeviceInner {
                instance,
                adapter,
                device,
                queue,
                adapter_info,
                limits,
                device_generation,
                device_lost,
                expected_drop,
            }),
        }))
    }

    /// Mark the device as lost (called when an unrecoverable GPU error is detected).
    pub fn mark_lost(&self) {
        self.device_lost.store(true, Ordering::SeqCst);
    }

    /// Mark this device's drop as expected (a superseded build being
    /// discarded). The drop-closure logs for information; nothing is marked
    /// lost and no recovery is triggered.
    pub fn mark_expected_drop(&self) {
        self.expected_drop.store(true, Ordering::Release);
    }

    /// Check whether the device has been marked as lost.
    pub fn is_lost(&self) -> bool {
        self.device_lost.load(Ordering::SeqCst)
    }

    /// Process-unique identity of this device. Two devices never share one.
    /// The presenter refuses GPU frames whose `device_generation` does not
    /// match this value — a texture created by a different Device cannot be
    /// sampled legally by this one's pipeline.
    pub fn generation(&self) -> u64 {
        self.device_generation
    }

    /// The adapter this device was created from. Surface capability queries
    /// must use the same adapter that created the device/surface pair.
    pub fn adapter(&self) -> &wgpu::Adapter {
        &self.adapter
    }

    /// Whether the device can handle a texture of the given dimensions.
    pub fn can_support_texture(&self, width: u32, height: u32) -> bool {
        width <= self.limits.max_texture_dimension_2d
            && height <= self.limits.max_texture_dimension_2d
    }
}
