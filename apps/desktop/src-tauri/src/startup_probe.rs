//! Staged startup probe: makes silent startup failure impossible.
//!
//! Every stage of native startup records a timestamped line to stderr and to
//! a per-process log file. The log file is the authoritative diagnostic
//! artifact: if the window never appears, the last recorded stage names the
//! boundary where startup stopped.
//!
//! Watchdog rule (deliberate): on timeout the watchdog always writes the log
//! and stderr. A native dialog is attempted **only** when a window has
//! already been shown (`Stage::WindowShown` reached) — proving the UI path
//! works. Popping another native UI operation while UI initialization itself
//! is suspect would risk compounding the failure.
//!
//! This module is pure observation: it changes no startup behavior, owns no
//! application state, and needs no Tauri runtime for its tests.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Ordered startup stages. Declaration order is the expected arrival order;
/// the probe asserts monotonicity in tests but never enforces it at runtime
/// (a stage arriving out of order is itself diagnostic data).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Stage {
    ProcessEntry,
    RunEnter,
    Builder,
    PluginDialog,
    PluginFs,
    StateNewEnter,
    StateNewExit,
    SetupEnter,
    GstConfigured,
    AppDataReady,
    GovernorStarted,
    PreviewServiceBound,
    WorkersSpawned,
    SetupExit,
    HandlerRegistered,
    EventLoopEnter,
    WindowShown,
    IpcReady,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Stage::ProcessEntry => "process-entry",
            Stage::RunEnter => "run-enter",
            Stage::Builder => "builder",
            Stage::PluginDialog => "plugin-dialog",
            Stage::PluginFs => "plugin-fs",
            Stage::StateNewEnter => "state-new-enter",
            Stage::StateNewExit => "state-new-exit",
            Stage::SetupEnter => "setup-enter",
            Stage::GstConfigured => "gst-configured",
            Stage::AppDataReady => "app-data-ready",
            Stage::GovernorStarted => "governor-started",
            Stage::PreviewServiceBound => "preview-service-bound",
            Stage::WorkersSpawned => "workers-spawned",
            Stage::SetupExit => "setup-exit",
            Stage::HandlerRegistered => "handler-registered",
            Stage::EventLoopEnter => "event-loop-enter",
            Stage::WindowShown => "window-shown",
            Stage::IpcReady => "ipc-ready",
        }
    }
}

struct Record {
    stage: Stage,
    elapsed_ms: u128,
}

struct Inner {
    log_path: PathBuf,
    start: Instant,
    records: parking_lot::Mutex<Vec<Record>>,
    finished: AtomicBool,
}

/// Shared startup probe. Cheap to clone (`Arc` inside); `Send + Sync` so any
/// thread (setup, workers, watchdog) can record stages.
#[derive(Clone)]
pub(crate) struct StartupProbe {
    inner: Arc<Inner>,
}

impl StartupProbe {
    /// Create the probe, open the per-process log file, and install the
    /// chaining panic hook. Call once at process entry.
    pub(crate) fn install() -> Self {
        let log_path =
            std::env::temp_dir().join(format!("octavius-startup-{}.log", std::process::id()));
        let probe = Self {
            inner: Arc::new(Inner {
                log_path,
                start: Instant::now(),
                records: parking_lot::Mutex::new(Vec::new()),
                finished: AtomicBool::new(false),
            }),
        };
        probe.write_line("probe-installed");
        install_panic_hook(probe.clone());
        probe.stage(Stage::ProcessEntry);
        probe
    }

    /// Record a stage: stderr + log file, timestamped from process entry.
    pub(crate) fn stage(&self, stage: Stage) {
        if stage == Stage::IpcReady {
            self.inner.finished.store(true, Ordering::SeqCst);
        }
        let elapsed_ms = self.inner.start.elapsed().as_millis();
        crate::preview_production_diag::event("startup", || serde_json::json!({
            "stage":stage.name(),"elapsed_ms":elapsed_ms
        }));
        self.inner.records.lock().push(Record { stage, elapsed_ms });
        self.write_line(&format!("stage={} t_ms={}", stage.name(), elapsed_ms));
    }

    /// Whether `stage` has been recorded yet.
    pub(crate) fn has(&self, stage: Stage) -> bool {
        self.inner.records.lock().iter().any(|r| r.stage == stage)
    }

    /// Path of the authoritative diagnostic log.
    pub(crate) fn log_path(&self) -> &PathBuf {
        &self.inner.log_path
    }

    fn write_line(&self, line: &str) {
        use std::io::Write as _;
        eprintln!("[startup-probe] {line}");
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.inner.log_path)
        {
            let epoch_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let _ = writeln!(
                file,
                "epoch_ms={epoch_ms} pid={} {line}",
                std::process::id()
            );
        }
    }
}

/// Process-wide probe handle. Set once by `run()` during startup so
/// command handlers (e.g. the readiness ping) can mark late stages without
/// taking new parameters. Absent in unit tests, where marking is a no-op.
static GLOBAL: std::sync::OnceLock<StartupProbe> = std::sync::OnceLock::new();

/// Publish the installed probe for command handlers.
pub(crate) fn set_global(probe: StartupProbe) {
    let _ = GLOBAL.set(probe);
}

/// Mark `stage` on the global probe, if one is installed.
pub(crate) fn mark_global(stage: Stage) {
    if let Some(probe) = GLOBAL.get() {
        probe.stage(stage);
    }
}

/// Spawn the startup watchdog. If the `IpcReady` stage is not reached within
/// `timeout`, the watchdog records the timeout (log + stderr) and invokes
/// `notify` **only** when a window has already been shown — i.e. only when
/// attempting a native dialog is proven safe. The caller supplies the dialog
/// itself so this module never touches UI APIs.
pub(crate) fn spawn_watchdog(
    probe: StartupProbe,
    timeout: Duration,
    notify: impl FnOnce() + Send + 'static,
) {
    std::thread::spawn(move || {
        let step = Duration::from_millis(100);
        let mut waited = Duration::ZERO;
        while waited < timeout {
            if probe.inner.finished.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(step);
            waited += step;
        }
        if probe.inner.finished.load(Ordering::SeqCst) {
            return;
        }
        let reached: Vec<String> = probe
            .inner
            .records
            .lock()
            .iter()
            .map(|r| format!("{}@{}ms", r.stage.name(), r.elapsed_ms))
            .collect();
        probe.write_line(&format!(
            "watchdog-timeout reached=[{}] log={}",
            reached.join(","),
            probe.log_path().display()
        ));
        if probe.has(Stage::WindowShown) {
            notify();
        } else {
            probe.write_line("watchdog-dialog-skipped reason=no-window-shown-yet");
        }
    });
}

fn install_panic_hook(probe: StartupProbe) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("<non-string panic payload>");
        let location = info
            .location()
            .map(|l| l.to_string())
            .unwrap_or_else(|| "<unknown location>".to_string());
        probe.write_line(&format!("panic payload={payload:?} at={location}"));
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_probe() -> StartupProbe {
        StartupProbe::install()
    }

    #[test]
    fn probe_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<StartupProbe>();
    }

    #[test]
    fn stages_record_in_order_with_monotonic_timestamps() {
        let probe = test_probe();
        // `install()` already recorded `process-entry`; continue from there.
        for stage in [Stage::RunEnter, Stage::Builder, Stage::IpcReady] {
            probe.stage(stage);
        }
        let records = probe.inner.records.lock();
        let names: Vec<&str> = records.iter().map(|r| r.stage.name()).collect();
        assert_eq!(
            names,
            vec!["process-entry", "run-enter", "builder", "ipc-ready"]
        );
        let monotonic = records
            .iter()
            .map(|r| r.elapsed_ms)
            .collect::<Vec<_>>()
            .windows(2)
            .all(|w| w[0] <= w[1]);
        // End the guard's scope before `has()` re-locks the same
        // non-reentrant `parking_lot::Mutex` (same-thread re-lock deadlocks).
        drop(records);
        assert!(monotonic, "timestamps must be monotonic");
        assert!(probe.has(Stage::Builder));
        assert!(!probe.has(Stage::WindowShown));
    }

    #[test]
    fn log_file_contains_every_recorded_stage() {
        let probe = test_probe();
        probe.stage(Stage::RunEnter);
        probe.stage(Stage::Builder);
        let body = std::fs::read_to_string(probe.log_path()).expect("log file must exist");
        assert!(body.contains("run-enter"), "log:\n{body}");
        assert!(body.contains("builder"), "log:\n{body}");
    }

    #[test]
    fn watchdog_notifies_only_when_window_shown() {
        // Case 1: window shown before timeout -> notify runs.
        let probe = test_probe();
        probe.stage(Stage::WindowShown);
        let fired = Arc::new(AtomicBool::new(false));
        let fired_clone = fired.clone();
        spawn_watchdog(probe, Duration::from_millis(50), move || {
            fired_clone.store(true, Ordering::SeqCst);
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while !fired.load(Ordering::SeqCst) {
            assert!(Instant::now() < deadline, "notify should have fired");
            std::thread::sleep(Duration::from_millis(10));
        }

        // Case 2: no window shown -> notify skipped, timeout recorded.
        let probe = test_probe();
        let fired = Arc::new(AtomicBool::new(false));
        let fired_clone = fired.clone();
        spawn_watchdog(probe.clone(), Duration::from_millis(50), move || {
            fired_clone.store(true, Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(400));
        assert!(!fired.load(Ordering::SeqCst), "notify must be skipped");
        let body = std::fs::read_to_string(probe.log_path()).expect("log file must exist");
        assert!(body.contains("watchdog-timeout"), "log:\n{body}");
        assert!(body.contains("watchdog-dialog-skipped"), "log:\n{body}");
    }

    #[test]
    fn watchdog_stays_silent_once_ready() {
        let probe = test_probe();
        let fired = Arc::new(AtomicBool::new(false));
        let fired_clone = fired.clone();
        spawn_watchdog(probe.clone(), Duration::from_millis(300), move || {
            fired_clone.store(true, Ordering::SeqCst);
        });
        probe.stage(Stage::IpcReady);
        std::thread::sleep(Duration::from_millis(600));
        assert!(
            !fired.load(Ordering::SeqCst),
            "ready probe must disarm the watchdog"
        );
    }

    #[test]
    fn panic_hook_chains_and_logs() {
        let probe = test_probe();
        let result = std::panic::catch_unwind(|| {
            panic!("probe hook self-test");
        });
        assert!(result.is_err());
        let body = std::fs::read_to_string(probe.log_path()).expect("log file must exist");
        assert!(body.contains("probe hook self-test"), "log:\n{body}");
    }
}
