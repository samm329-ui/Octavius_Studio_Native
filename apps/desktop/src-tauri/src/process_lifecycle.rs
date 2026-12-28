//! Process-lifetime hardening for media child processes.
//!
//! The 4B audit found two gaps that handled cancellation cannot cover:
//!
//! 1. A hard-killed shell left its ffmpeg child running; the child finished
//!    writing an orphaned `.ingest-*` staging file. On Windows a child does not
//!    die with its parent, so every bounded ffmpeg child is assigned to a job
//!    object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. When the shell exits
//!    for any reason — including `TerminateProcess` — the OS closes the job
//!    handle and terminates the child.
//! 2. The orphaned staging file still needs reclaiming. On boot we sweep the
//!    active project's assets directory, removing a staging file only when the
//!    process id embedded in its name is gone. A live owner (another instance
//!    mid-extraction) is never disturbed.

use std::path::Path;

use octavius_app::asset_store::{sweep_abandoned_staging, StagingSweepReport};

/// Is `pid` still running?
///
/// Used only to decide whether a staging file is abandoned. A process we can
/// open is alive while `GetExitCodeProcess` reports `STILL_ACTIVE`; a query
/// failure keeps the file (treated as alive). A pid we cannot open is treated
/// as gone — that is the crash signature being reclaimed. Our own staging files
/// are created by this user's process tree, so `QUERY_LIMITED_INFORMATION` is
/// sufficient for the case that matters.
#[cfg(windows)]
pub(crate) fn pid_is_alive(pid: u32) -> bool {
    if pid == std::process::id() {
        return true;
    }
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    const STILL_ACTIVE: u32 = 259;
    // SAFETY: a query-only handle to another process; closed immediately after.
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => {
                let mut code = 0u32;
                let queried = GetExitCodeProcess(handle, &mut code).is_ok();
                let _ = CloseHandle(handle);
                !queried || code == STILL_ACTIVE
            }
            Err(_) => false,
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn pid_is_alive(pid: u32) -> bool {
    pid == std::process::id()
}

/// Reclaim abandoned `.ingest-*` staging files in a project assets directory.
/// Returns a report for logging; never fails the caller.
pub(crate) fn sweep_project_staging(dir: &Path) -> StagingSweepReport {
    let report = sweep_abandoned_staging(dir, &pid_is_alive);
    if report.removed > 0 || report.failed > 0 {
        eprintln!(
            "[staging-recovery] {}: removed={} kept_live={} kept_self={} skipped={} failed={}",
            dir.display(),
            report.removed,
            report.kept_live,
            report.kept_self,
            report.skipped,
            report.failed
        );
    }
    report
}

/// Reclaim abandoned staging across every project under the projects root.
///
/// The shell can start a fresh project, so sweeping only the active project
/// would leave a crashed sibling project's husk behind forever. Each
/// `<root>/project-*/assets` directory is swept with the same pid-liveness
/// guard, so concurrent live extractions anywhere are preserved.
pub(crate) fn sweep_all_project_staging(projects_root: &Path) -> StagingSweepReport {
    let mut total = StagingSweepReport::default();
    let entries = match std::fs::read_dir(projects_root) {
        Ok(entries) => entries,
        Err(_) => return total,
    };
    for entry in entries.flatten() {
        let assets = entry.path().join("assets");
        if !assets.is_dir() {
            continue;
        }
        let report = sweep_project_staging(&assets);
        total.removed += report.removed;
        total.kept_live += report.kept_live;
        total.kept_self += report.kept_self;
        total.skipped += report.skipped;
        total.failed += report.failed;
    }
    if total.removed > 0 || total.failed > 0 {
        eprintln!(
            "[staging-recovery] boot total: removed={} kept_live={} kept_self={} skipped={} failed={}",
            total.removed, total.kept_live, total.kept_self, total.skipped, total.failed
        );
    }
    total
}

/// The private kill-on-close job handle, created once for this process.
///
/// The handle must outlive every child and is closed only when this process
/// exits, which is exactly what triggers the kill. One leaked handle for the
/// process lifetime is intentional. Returning `None` means the OS refused the
/// job; child teardown falls back to cooperative kill/reap.
#[cfg(windows)]
fn containment_job() -> Option<windows::Win32::Foundation::HANDLE> {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    static JOB: OnceLock<usize> = OnceLock::new();
    let stored = JOB.get_or_init(|| {
        // SAFETY: creates a private, unnamed job object owned by this process.
        unsafe {
            let job = match CreateJobObjectW(None, PCWSTR::null()) {
                Ok(job) => job,
                Err(_) => return 0,
            };
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let configured = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .is_ok();
            if !configured {
                let _ = CloseHandle(job);
                return 0;
            }
            job.0 as usize
        }
    });
    (*stored != 0).then(|| HANDLE(*stored as *mut c_void))
}

/// Put this process in the containment job at startup.
///
/// Windows propagates job membership to descendants, so every decoder, audio
/// mixer, muxer, and helper process launched after this point is covered
/// without patching individual spawn sites. This closes the crash/hard-kill
/// gap for export children, which are spawned several crates below the shell.
#[cfg(windows)]
pub(crate) fn contain_current_process() -> bool {
    use windows::Win32::System::JobObjects::AssignProcessToJobObject;
    use windows::Win32::System::Threading::GetCurrentProcess;

    let Some(job) = containment_job() else {
        return false;
    };
    // SAFETY: the pseudo-handle is always valid for the current process.
    unsafe { AssignProcessToJobObject(job, GetCurrentProcess()).is_ok() }
}

#[cfg(not(windows))]
pub(crate) fn contain_current_process() -> bool {
    false
}

/// Assign `pid` to the process-lifetime job so Windows terminates it when this
/// process exits. Returns false if the job could not be created or assigned;
/// the caller keeps working (cancel/timeout still kill the child).
#[cfg(windows)]
pub(crate) fn assign_kill_on_close(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::JobObjects::AssignProcessToJobObject;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

    // When the current process was admitted to the job at startup, Windows
    // already placed every descendant in it. Re-assigning would be redundant
    // and can fail; report success because containment is in force.
    if SELF_CONTAINED.load(std::sync::atomic::Ordering::Acquire) {
        return true;
    }
    let Some(job) = containment_job() else {
        return false;
    };
    // SAFETY: `PROCESS_SET_QUOTA | PROCESS_TERMINATE` are the rights
    // `AssignProcessToJobObject` requires; the handle is closed just below.
    unsafe {
        let process = match OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) {
            Ok(process) => process,
            Err(_) => return false,
        };
        let assigned = AssignProcessToJobObject(job, process).is_ok();
        let _ = CloseHandle(process);
        assigned
    }
}

#[cfg(windows)]
static SELF_CONTAINED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
pub(crate) fn install_process_containment() {
    let ok = contain_current_process();
    SELF_CONTAINED.store(ok, std::sync::atomic::Ordering::Release);
    if ok {
        tracing::info!("process containment active: descendant media/export children die with the shell");
    } else {
        tracing::warn!(
            "process containment unavailable; per-child job assignment and cooperative teardown remain"
        );
    }
}

#[cfg(not(windows))]
pub(crate) fn install_process_containment() {}

#[cfg(not(windows))]
pub(crate) fn assign_kill_on_close(_pid: u32) -> bool {
    false
}

/// Cooperative shutdown coordinator and panic-visible worker supervisor (Volume D).
#[derive(Debug, Default)]
pub struct ShutdownCoordinator {
    shutting_down: std::sync::atomic::AtomicBool,
    active_workers: std::sync::atomic::AtomicUsize,
}

impl ShutdownCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request_shutdown(&self) {
        self.shutting_down
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn active_workers(&self) -> usize {
        self.active_workers
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Execute `work` with active-worker accounting and panic capture so worker
    /// panics are logged and surfaced rather than silently vanishing.
    pub fn run_supervised<F, T>(&self, label: &'static str, work: F) -> Result<T, String>
    where
        F: FnOnce() -> T + std::panic::UnwindSafe,
    {
        if self.is_shutting_down() {
            return Err(format!("{label}: cancelled due to shutdown"));
        }
        self.active_workers
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let res = std::panic::catch_unwind(work);
        self.active_workers
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        match res {
            Ok(val) => Ok(val),
            Err(payload) => {
                let msg = payload
                    .downcast_ref::<&str>()
                    .map(|s| (*s).to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "unknown panic".to_string());
                tracing::error!(target: "lifecycle", "[WORKER-PANIC] {label}: {msg}");
                Err(format!("{label} panicked: {msg}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_coordinator_cancels_new_work_and_captures_panics() {
        let coord = ShutdownCoordinator::new();
        let ok = coord.run_supervised("ok-task", || 42).unwrap();
        assert_eq!(ok, 42);
        assert_eq!(coord.active_workers(), 0);

        let panic_err = coord
            .run_supervised("panic-task", || -> i32 { panic!("boom") })
            .unwrap_err();
        assert!(panic_err.contains("boom"));
        assert_eq!(coord.active_workers(), 0);

        coord.request_shutdown();
        let cancelled = coord.run_supervised("after-shutdown", || 1).unwrap_err();
        assert!(cancelled.contains("shutdown"));
    }

    #[test]
    fn begin_shutdown_closes_admission_and_repeated_shutdown_is_idempotent() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        let sup = WorkerSupervisor::new();
        let token = sup.stop_token();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        sup.spawn_thread("cooperative", move |stop| {
            started_tx.send(()).unwrap();
            while !stop.is_cancelled() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        })
        .unwrap();
        started_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
        assert!(sup.begin_shutdown());
        assert!(token.is_cancelled());
        assert!(
            sup.spawn_thread("after-begin", |_| {}).is_err(),
            "admission must close at begin_shutdown"
        );
        rt.block_on(async {
            sup.shutdown_async(std::time::Duration::from_secs(2))
                .await
                .unwrap();
            // A second call observes Stopped and succeeds without touching
            // the already-empty handle set.
            sup.shutdown_async(std::time::Duration::from_secs(2))
                .await
                .unwrap();
        });
        assert_eq!(sup.state(), SupervisorState::Stopped);
    }

    #[test]
    fn worker_supervisor_2x2_cooperative_noncooperative_and_concurrency() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();

        // 1. Cooperative thread + task + child -> Ok(()) and Stopped
        let sup = WorkerSupervisor::new();
        sup.spawn_thread("coop-thread", |stop| {
            while !stop.is_cancelled() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }).unwrap();
        rt.block_on(async {
            let token = sup.stop_token();
            sup.spawn_task("coop-task", async move {
                token.cancelled().await;
            }).unwrap();
            let ctok = sup.stop_token();
            sup.spawn_child(async move {
                ctok.cancelled().await;
            }).unwrap();
            sup.shutdown_async(std::time::Duration::from_secs(2)).await.expect("cooperative shutdown");
        });
        assert_eq!(sup.state(), SupervisorState::Stopped);
        assert!(sup.spawn_thread("after-stop", |_| {}).is_err());

        // 2. Non-cooperative thread + task -> Err(Timeout) with survivors retained & retryable
        let sup2 = WorkerSupervisor::new();
        let release = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let rel_t = release.clone();
        let w_thread = sup2.spawn_thread("stuck-thread", move |_| {
            while !rel_t.load(std::sync::atomic::Ordering::Acquire) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }).unwrap();
        let rel_k = release.clone();
        rt.block_on(async {
            let _w_task = sup2.spawn_task("stuck-task", async move {
                while !rel_k.load(std::sync::atomic::Ordering::Acquire) {
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            }).unwrap();
            let err = sup2.shutdown_async(std::time::Duration::from_millis(40)).await.unwrap_err();
            match err {
                ShutdownTimeout::TimedOut { survivors } => {
                    assert!(survivors.iter().any(|(id, _)| *id == w_thread));
                    assert!(
                        survivors.iter().any(|(_, label)| *label == "stuck-thread"),
                        "surviving workers must be reported by label"
                    );
                    assert_eq!(survivors.len(), 2);
                }
                other => panic!("expected TimedOut, got {other:?}"),
            }
            assert_eq!(sup2.state(), SupervisorState::Stopping);
            // Release workers and retry shutdown -> succeeds
            release.store(true, std::sync::atomic::Ordering::Release);
            sup2.shutdown_async(std::time::Duration::from_secs(2)).await.expect("retry succeeds");
            assert_eq!(sup2.state(), SupervisorState::Stopped);
        });

        // 3. shutdown_blocking inside Tokio runtime returns WouldBlockRuntime
        let sup3 = WorkerSupervisor::new();
        rt.block_on(async {
            assert_eq!(
                sup3.shutdown_blocking(std::time::Duration::from_millis(10)),
                Err(ShutdownTimeout::WouldBlockRuntime)
            );
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupervisorState {
    Running,
    Stopping,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorkerId(pub u64);

pub enum WorkerHandle {
    Thread(std::thread::JoinHandle<()>),
    Task(tokio::task::JoinHandle<()>),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SupervisorError {
    #[error("worker supervisor admission closed")]
    AdmissionClosed,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShutdownTimeout {
    #[error("shutdown timed out with {survivors:?} surviving workers")]
    TimedOut {
        survivors: Vec<(WorkerId, &'static str)>,
    },
    #[error("shutdown_blocking called inside a Tokio runtime")]
    WouldBlockRuntime,
}

struct SupervisorInner {
    state: SupervisorState,
    handles: Vec<(WorkerId, &'static str, WorkerHandle)>,
    children: Vec<(WorkerId, tokio::task::JoinHandle<()>)>,
}

/// Shared worker/task supervisor with lock-serialized `Running -> Stopping -> Stopped`
/// admission and non-detaching bounded join (`W-D3`).
pub struct WorkerSupervisor {
    stop: tokio_util::sync::CancellationToken,
    inner: std::sync::Mutex<SupervisorInner>,
    next_id: std::sync::atomic::AtomicU64,
    /// Serialises overlapping shutdown callers. Without it, a second caller
    /// could drain an empty handle set while the first is still joining and
    /// falsely mark the supervisor `Stopped`.
    shutdown_serial: tokio::sync::Mutex<()>,
}

impl Default for WorkerSupervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkerSupervisor {
    pub fn new() -> Self {
        Self {
            stop: tokio_util::sync::CancellationToken::new(),
            inner: std::sync::Mutex::new(SupervisorInner {
                state: SupervisorState::Running,
                handles: Vec::new(),
                children: Vec::new(),
            }),
            next_id: std::sync::atomic::AtomicU64::new(1),
            shutdown_serial: tokio::sync::Mutex::new(()),
        }
    }

    /// Close worker admission and cancel the shared stop token.
    ///
    /// Split from [`Self::shutdown_async`] so the caller can wake workers
    /// parked on non-token primitives (for example `PreviewWaker`) BETWEEN
    /// cancellation and the join. Returns whether this call performed the
    /// Running -> Stopping transition.
    pub fn begin_shutdown(&self) -> bool {
        {
            let mut guard = self.inner.lock().unwrap();
            if guard.state != SupervisorState::Running {
                return false;
            }
            guard.state = SupervisorState::Stopping;
        }
        self.stop.cancel();
        true
    }

    pub fn stop_token(&self) -> tokio_util::sync::CancellationToken {
        self.stop.clone()
    }

    pub fn state(&self) -> SupervisorState {
        self.inner.lock().unwrap().state
    }

    pub fn spawn_thread<F>(&self, label: &'static str, f: F) -> Result<WorkerId, SupervisorError>
    where
        F: FnOnce(tokio_util::sync::CancellationToken) + Send + 'static,
    {
        let mut guard = self.inner.lock().unwrap();
        if guard.state != SupervisorState::Running {
            return Err(SupervisorError::AdmissionClosed);
        }
        let id = WorkerId(self.next_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let token = self.stop.clone();
        let handle = std::thread::Builder::new()
            .name(label.to_string())
            .spawn(move || f(token))
            .map_err(|_| SupervisorError::AdmissionClosed)?;
        guard.handles.push((id, label, WorkerHandle::Thread(handle)));
        Ok(id)
    }

    pub fn spawn_task<F>(&self, label: &'static str, fut: F) -> Result<WorkerId, SupervisorError>
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        let mut guard = self.inner.lock().unwrap();
        if guard.state != SupervisorState::Running {
            return Err(SupervisorError::AdmissionClosed);
        }
        let id = WorkerId(self.next_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let handle = tokio::spawn(fut);
        guard.handles.push((id, label, WorkerHandle::Task(handle)));
        Ok(id)
    }

    /// Admission-checked child task wrapper: every child task MUST go through this
    /// instead of calling `TaskTracker::spawn` or `tokio::spawn` directly.
    pub fn spawn_child<F>(&self, fut: F) -> Result<WorkerId, SupervisorError>
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        let mut guard = self.inner.lock().unwrap();
        if guard.state != SupervisorState::Running {
            return Err(SupervisorError::AdmissionClosed);
        }
        let id = WorkerId(self.next_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let handle = tokio::spawn(fut);
        guard.children.push((id, handle));
        Ok(id)
    }

    pub fn abandon(&self, worker_id: WorkerId) -> bool {
        let mut guard = self.inner.lock().unwrap();
        let before = guard.handles.len() + guard.children.len();
        guard.handles.retain(|(id, label, _)| {
            if *id == worker_id {
                tracing::warn!(target: "lifecycle", "[SUPERVISOR] abandoning worker {:?} ({})", id, label);
                false
            } else {
                true
            }
        });
        guard.children.retain(|(id, _)| *id != worker_id);
        (guard.handles.len() + guard.children.len()) < before
    }

    pub async fn shutdown_async(&self, timeout: std::time::Duration) -> Result<(), ShutdownTimeout> {
        let _serial = self.shutdown_serial.lock().await;
        // Admission closes before cancellation; a caller may already have
        // done this to wake non-token waiters, in which case it is a no-op.
        self.begin_shutdown();
        let (drained_handles, drained_children) = {
            let mut guard = self.inner.lock().unwrap();
            if guard.state == SupervisorState::Stopped {
                return Ok(());
            }
            (
                std::mem::take(&mut guard.handles),
                std::mem::take(&mut guard.children),
            )
        };
        let deadline = tokio::time::Instant::now() + timeout;
        let mut surviving_handles = Vec::new();
        let mut surviving_children = Vec::new();

        for (id, label, handle) in drained_handles {
            match handle {
                WorkerHandle::Thread(jh) => {
                    let mut jh_opt = Some(jh);
                    let res = loop {
                        if jh_opt.as_ref().is_some_and(|h| h.is_finished()) {
                            let h = jh_opt.take().unwrap();
                            match tokio::task::spawn_blocking(move || h.join()).await {
                                Ok(Ok(())) => {}
                                Ok(Err(_)) => tracing::error!(
                                    target: "lifecycle",
                                    "[SUPERVISOR] worker {label} panicked"
                                ),
                                Err(error) => tracing::error!(
                                    target: "lifecycle",
                                    "[SUPERVISOR] worker {label} join failed: {error}"
                                ),
                            }
                            break Ok(());
                        }
                        if tokio::time::Instant::now() >= deadline {
                            break Err(jh_opt.take().unwrap());
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                    };
                    if let Err(jh) = res {
                        surviving_handles.push((id, label, WorkerHandle::Thread(jh)));
                    }
                }
                WorkerHandle::Task(mut jh) => {
                    match tokio::time::timeout_at(deadline, &mut jh).await {
                        Ok(Ok(())) => {}
                        Ok(Err(error)) => tracing::error!(
                            target: "lifecycle",
                            "[SUPERVISOR] task {label} failed: {error}"
                        ),
                        Err(_) => surviving_handles.push((id, label, WorkerHandle::Task(jh))),
                    }
                }
            }
        }

        for (id, mut jh) in drained_children {
            match tokio::time::timeout_at(deadline, &mut jh).await {
                Ok(_) => {}
                Err(_) => surviving_children.push((id, jh)),
            }
        }

        let mut guard = self.inner.lock().unwrap();
        guard.handles.extend(surviving_handles);
        guard.children.extend(surviving_children);
        if guard.handles.is_empty() && guard.children.is_empty() {
            guard.state = SupervisorState::Stopped;
            Ok(())
        } else {
            let survivors = guard.handles.iter().map(|(id, label, _)| (*id, *label)).collect();
            Err(ShutdownTimeout::TimedOut { survivors })
        }
    }

    pub fn shutdown_blocking(&self, timeout: std::time::Duration) -> Result<(), ShutdownTimeout> {
        if tokio::runtime::Handle::try_current().is_ok() {
            return Err(ShutdownTimeout::WouldBlockRuntime);
        }
        tauri::async_runtime::block_on(self.shutdown_async(timeout))
    }
}