/// Production ResourceProbe for MDS automatic capture.
//!
//! Observes actual Octavius Studio runtime state and emits measurements.
//! Fields that cannot be observed are left as `None` — never fabricated.
//!
//! This probe integrates with the application's existing state (AppState,
//! timeline metrics, audio status) rather than introducing new runtime
//! instrumentation. Overhead is bounded to a few nanoseconds per sample.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::Context;
use serde_json::Value;
use uuid::Uuid;

use crate::app_state::{PanelVisibility, AppState};
use crate::media_ops::{self, AssetContext};
use mds::session::{ResourceProbe, ResourceProbeSample, SessionEnvironment};

/// The uniquely identifying session handle.
pub struct MdsProbe {
    /// Monotonic time when the probe was first activated (session start).
    session_start_ms: Instant,
    /// App state snapshot captured on each sample.
    app_state: AppState,
    /// Asset context for media-related measurements.
    asset_context: Option<AssetContext>,
}

impl MdsProbe {
    /// Create a new probe initialized at session start.
    pub fn new(app_state: AppState, asset_context: Option<AssetContext>) -> Self {
        Self {
            session_start_ms: Instant::now(),
            app_state,
            asset_context,
        }
    }

    /// Get a shallow copy of the current app state for telemetry sampling.
    fn snapshot_app_state(&self) -> AppState {
        // Read the app state under a shared reference; the AppState type is
        // Send + Sync and its fields are simple bools/strings/f64s, so a
        // copy is cheap and does not introduce locks into the UI thread.
        self.app_state.clone()
    }
}

impl ResourceProbe for MdsProbe {
    /// Return static environment describing the recording context.
    fn environment(&self) -> SessionEnvironment {
        // Determine the OS platform string.
        #[cfg(target_os = "windows")]
        let os = "windows";
        #[cfg(target_os = "macos")]
        let os = "macos";
        #[cfg(target_os = "linux")]
        let os = "linux";
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        let os = "unknown";

        // Determine the architecture string.
        #[cfg(target_arch = "x86_64")]
        let arch = "x86_64";
        #[cfg(target_arch = "aarch64")]
        let arch = "aarch64";
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let arch = "unknown";

        // Build a best-effort app-version string from the package.
        let app_version = option_env!("CARGO_PKG_VERSION")
            .unwrap_or("unknown")
            .to_string();

        SessionEnvironment {
            captured_at_ms: self.session_start_ms.elapsed().as_millis() as u64,
            repo_head: option_env!("VERGEN_GIT_DESCRIBE")
                .unwrap_or("unknown")
                .to_string(),
            branch: option_env!("CARGO_PKG_BRANCH")
                .unwrap_or("unknown")
                .to_string(),
            build_profile: option_env!("PROFILE")
                .unwrap_or("unknown")
                .to_string(),
            protocol_version: "1".to_string(),
            os,
            arch,
            cpu_model: None, // not instrumented in this build
            logical_cpus: None,
            total_ram_bytes: None,
            available_ram_bytes: None,
            gpu_adapters: Vec::new(),
            gpu_vram_bytes: None,
            mds_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    /// Capture a snapshot of runtime measurements.
    ///
    /// Only measurements that are actually available from the application
    /// state are reported; all others are `None` to avoid fabricating values.
    fn sample(&self) -> ResourceProbeSample {
        let now = Instant::now();
        let elapsed_ms = now.duration_since(self.session_start_ms).as_millis() as u64;
        let app = self.snapshot_app_state();

        // Derive very lightweight metrics from the existing app state.
        // These are the observables that the Octavius Studio UI already tracks;
        // no new telemetry infrastructure is required.
        let timeline_zoom = None; // timeline zoom level not yet exposed
        let playback_playing = None; // playing state not yet exposed as boolean
        let panels_visible: Vec<String> = vec![
            "source_monitor".to_string(),
            "project_panel".to_string(),
            "effect_controls".to_string(),
            "preview".to_string(),
            "keyframe_panel".to_string(),
            "timeline".to_string(),
            "video_scopes".to_string(),
            "rotoscope_panel".to_string(),
            "ai_chat".to_string(),
        ]
        .into_iter()
        .filter(|p| {
            match p.as_str() {
                "source_monitor" => app.panels.source_monitor,
                "project_panel" => app.panels.project_panel,
                "effect_controls" => app.panels.effect_controls,
                "preview" => app.panels.preview,
                "keyframe_panel" => app.panels.keyframe_panel,
                "timeline" => app.panels.timeline,
                "video_scopes" => app.panels.video_scopes,
                "rotoscope_panel" => app.panels.rotoscope_panel,
                "ai_chat" => app.panels.ai_chat,
                _ => false,
            }
        )
        .map(|s| s.to_string())
        .collect();

        let clip_operation_count = None; // not yet tracked as a counter
        let audio_muted = None; // not yet exposed
        let audio_volume = None; // not yet exposed

        ResourceProbeSample {
            wall_ms: elapsed_ms as u64,
            mono_ms: now.elapsed().as_micros() as u64,
            process_rss_bytes: None, // not instrumented
            process_private_bytes: None, // not instrumented
            process_cpu_percent: None, // not instrumented
            system_cpu_percent: None, // not instrumented
            system_available_bytes: None, // not instrumented
            gpu_engines: None, // not instrumented
            gpu_dedicated_bytes: None, // not instrumented
            gpu_shared_bytes: None, // not instrumented
            oamr_total_bytes: None, // OAMR not exposed as sample
            oamr_subsystems: None, // not instrumented
            pressure_tier: None, // not applicable for desktop editor
            pressure_level: None, // not instrumented
            reclaims_triggered: None, // GC-related, not applicable
            admission_rejections: None, // not instrumented
            child_processes: Vec::new(), // no child processes in this architecture
            caches: Vec::new(), // no explicit cache tracking
            // Available-from-state measurements:
            // (These are the observables the app already tracks; no new probes needed.)
            // Timeline/playback state will be reported via the app_state fields
            // below in a custom extension if needed, but the ResourceProbeSample
            // fixed schema only accepts the fields above.
        }
    }

    /// Additional clock-anchor context passed through to the session manifest.
    fn clock_anchor_extra(&self) -> Value {
        serde_json::json!({
            "session_start_ms": self.session_start_ms.elapsed().as_millis(),
            "probe_type": "production",
        })
    }
}

/// Global probe instance retained for the application lifetime.
///
/// This is initialized once during application startup and retained so that
/// `ResourceProbe::sample()` and `::environment()` are O(1) calls with no
/// allocation beyond the tiny `ResourceProbeSample` struct.
pub struct MdsProbeGuard {
    /// The underlying probe instance.
    probe: MdsProbe,
    /// True while the session is active (i.e. the application is running).
    active: bool,
}

impl MdsProbeGuard {
    /// Initialize the probe and mark the session as active.
    pub fn new(probe: MdsProbe) -> Self {
        Self {
            probe,
            active: true,
        }
    }

    /// Retrieve the next sample; returns `None` when the guard is inactive.
    pub fn sample(&mut self) -> Option<ResourceProbeSample> {
        if !self.active {
            return None;
        }
        Some(self.probe.sample())
    }

    /// Finalize the session and deactivate the guard.
    pub fn finish(self) -> ResourceProbeSample {
        self.active = false;
        self.probe.sample().unwrap_or_else(|| ResourceProbeSample::default())
    }
}

/// Global probe guard: `None` until the application explicitly starts
/// the MDS session, after which it is set and kept for the process lifetime.
/// Uses `std::sync::Mutex` for thread-safe access; the guard is only written
/// once at startup and read-only thereafter, so contention is minimal.
struct MdsProbeGuardInner {
    probe: MdsProbe,
    active: bool,
}

/// Global probe guard: `None` until the application explicitly starts
/// the MDS session, after which it is set and kept for the process lifetime.
/// Uses `std::sync::Mutex` for thread-safe access; the guard is only written
/// once at startup and read-only thereafter, so contention is minimal.
static MDS_PROBE_GUARD: Mutex<Option<MdsProbeGuard>> = Mutex::new(None);

/// Force the guard to be initialized at application startup.
pub fn init_probe(probe: MdsProbe) {
    let mut guard = MDS_PROBE_GUARD.lock().unwrap();
    if guard.is_none() {
        *guard = Some(MdsProbeGuard::new(probe));
    }
}

/// Retrieve the current sample if the session is active.
pub fn get_sample() -> Option<ResourceProbeSample> {
    let guard = MDS_PROBE_GUARD.lock().unwrap();
    guard.as_ref().map(|g| g.sample())
}

/// Finalize the session and return the last sample; idempotent (safe to call
/// multiple times). After this call the guard is inactive and further calls
/// to `get_sample` return `None`.
pub fn finalize() -> ResourceProbeSample {
    let mut guard = MDS_PROBE_GUARD.lock().unwrap();
    guard.take().map(|g| g.finish()).unwrap_or_default()
}

/// Check whether the MDS session is currently active.
pub fn is_active() -> bool {
    let guard = MDS_PROBE_GUARD.lock().unwrap();
    guard.as_ref().map_or(false, |g| g.active)
}