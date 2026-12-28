//! Stage 2: Bounded, priority-aware render scheduler with newest-useful-frame
//! supersession and cooperative cancellation.
//!
//! Replaces unbounded per-call `spawn_blocking` task creation in
//! `octavius_render_frame` with a bounded worker pool, explicit pending queue
//! capacity, priority scheduling (`Playback` > `Interactive` > `Background`),
//! keyed newest-wins supersession, and safe-checkpoint cooperative
//! cancellation.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use tokio::sync::oneshot;

pub const DEFAULT_MAX_ACTIVE_RENDERS: usize = 1;
pub const DEFAULT_MAX_PENDING_RENDERS: usize = 8;
pub const RENDER_OVERLOADED_MESSAGE: &str = "RENDER_OVERLOADED: render scheduler queue saturated";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RenderPriority {
    Playback = 0,
    Interactive = 1,
    Background = 2,
}

impl RenderPriority {
    pub fn from_reason(reason: Option<&str>) -> Self {
        match reason.map(|r| r.trim().to_ascii_lowercase()).as_deref() {
            Some("playback") | Some("transport") | Some("live") => Self::Playback,
            Some("background") | Some("thumbnail") | Some("warm") | Some("prebake")
            | Some("prefetch") => Self::Background,
            _ => Self::Interactive,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelCheckpoint {
    PreSnapshot = 0,
    PreRaster = 1,
    PostRaster = 2,
    PrePublish = 3,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RenderTargetKey {
    pub priority: RenderPriority,
    pub width: u32,
    pub height: u32,
    pub still_quality: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RenderCancelToken {
    flag: Arc<AtomicBool>,
}

impl RenderCancelToken {
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn arc(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.flag)
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }
}

impl Default for RenderCancelToken {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct RenderSchedulerMetrics {
    pub requests_received: u64,
    pub requests_admitted: u64,
    pub requests_rejected: u64,
    pub active_count: usize,
    pub pending_count: usize,
    pub superseded_pending: u64,
    pub cancelled_cooperative: u64,
    pub completed_useful: u64,
    pub completed_obsolete_discarded: u64,
    /// Cumulative wait/execution totals (all jobs).
    pub total_queue_wait_us: u64,
    pub total_exec_us: u64,
    /// The four independent timing measurements required for Stage 5. All are
    /// derived from the same `std::time::Instant` clock domain.
    pub request_to_completion_us: u64,
    pub queue_wait_us: u64,
    pub execution_us: u64,
    /// Production timestamp -> publication timestamp, NOT request latency.
    pub frame_age_at_publish_us: u64,
    pub per_priority_completed: [u64; 3],
    pub checkpoint_cancels: [u64; 4],
    pub time_saved_estimate_us: u64,
}

#[derive(Debug, Clone)]
pub struct RenderJobContext {
    pub job_id: u64,
    pub priority: RenderPriority,
    pub generation: u64,
    pub revision: u64,
    pub time_ms: f64,
    pub enqueued_at: Instant,
    pub cancel: RenderCancelToken,
}

pub type RenderWorkFn<T> = Box<dyn FnOnce(&RenderJobContext) -> Result<T, String> + Send>;

struct PendingJob<T> {
    ctx: RenderJobContext,
    target: RenderTargetKey,
    work: RenderWorkFn<T>,
    reply: oneshot::Sender<Result<T, String>>,
}

struct ActiveJob {
    job_id: u64,
    priority: RenderPriority,
    generation: u64,
    revision: u64,
    target: RenderTargetKey,
    cancel: RenderCancelToken,
}

struct Inner<T> {
    pending: VecDeque<PendingJob<T>>,
    active: Vec<ActiveJob>,
    next_job_id: u64,
    shutdown: bool,
    max_active: usize,
    max_pending: usize,
    metrics: RenderSchedulerMetrics,
    /// Production time of the most recently completed render. Consumed by
    /// `record_frame_publish` so frame age is measured from pixels produced,
    /// not from request enqueue.
    last_produced_at: Option<Instant>,
}

pub struct RenderScheduler<T: Send + 'static> {
    inner: Arc<(Mutex<Inner<T>>, Condvar)>,
    workers: Mutex<Vec<std::thread::JoinHandle<()>>>,
    superseded_err: &'static str,
}

impl<T: Send + 'static> RenderScheduler<T> {
    pub fn new(max_active: usize, max_pending: usize, superseded_err: &'static str) -> Self {
        let max_active = max_active.max(1);
        let max_pending = max_pending.max(1);
        let inner = Arc::new((
            Mutex::new(Inner {
                pending: VecDeque::with_capacity(max_pending),
                active: Vec::with_capacity(max_active),
                next_job_id: 1,
                shutdown: false,
                max_active,
                max_pending,
                metrics: RenderSchedulerMetrics::default(),
                last_produced_at: None,
            }),
            Condvar::new(),
        ));

        let mut workers = Vec::with_capacity(max_active);
        for idx in 0..max_active {
            let shared = Arc::clone(&inner);
            let handle = std::thread::Builder::new()
                .name(format!("preview-render-worker-{idx}"))
                .spawn(move || Self::worker_loop(shared, superseded_err))
                .expect("spawn preview render worker");
            workers.push(handle);
        }

        Self {
            inner,
            workers: Mutex::new(workers),
            superseded_err,
        }
    }

    pub fn metrics(&self) -> RenderSchedulerMetrics {
        let (lock, _) = &*self.inner;
        let g = lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut m = g.metrics.clone();
        m.active_count = g.active.len();
        m.pending_count = g.pending.len();
        m
    }

    pub fn record_obsolete_discard(&self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
        g.metrics.completed_obsolete_discarded += 1;
    }

    /// Record publication of the most recently produced frame. This is the
    /// only place `frame_age_at_publish_us` is written; it consumes the
    /// production timestamp so a single frame cannot be aged twice.
    pub fn record_frame_publish(&self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(produced_at) = g.last_produced_at.take() {
            g.metrics.frame_age_at_publish_us = produced_at.elapsed().as_micros() as u64;
        }
    }

    /// Record the age of a live preview frame at publication. The age is
    /// computed by the delivery worker from the frame's ring production
    /// timestamp; the scheduler only publishes the measurement.
    pub fn record_publication_age_us(&self, age_us: u64) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
        g.metrics.frame_age_at_publish_us = age_us;
    }

    /// Record a cooperative cancellation at a safe pipeline checkpoint.
    pub fn note_checkpoint_cancel(&self, checkpoint: CancelCheckpoint) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
        g.metrics.checkpoint_cancels[checkpoint as usize] += 1;
        let avg_exec = Self::avg_exec_us(&g.metrics);
        if matches!(
            checkpoint,
            CancelCheckpoint::PreSnapshot | CancelCheckpoint::PreRaster
        ) {
            g.metrics.time_saved_estimate_us =
                g.metrics.time_saved_estimate_us.saturating_add(avg_exec);
        }
    }

    /// Record an obsolete completed render that was discarded before publish.
    pub fn note_obsolete_discarded(&self) {
        let (lock, _) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
        g.metrics.completed_obsolete_discarded += 1;
    }

    /// Cancel all active and pending jobs belonging to an older generation or
    /// revision (e.g., project switch, seek, or parameter edit).
    pub fn cancel_obsolete(&self, current_generation: u64, current_revision: u64, superseded_err: &str) {
        let (lock, cvar) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut cancelled = 0u64;
        for a in &g.active {
            if a.generation != current_generation || a.revision != current_revision {
                if !a.cancel.is_cancelled() {
                    a.cancel.cancel();
                    cancelled += 1;
                }
            }
        }
        g.metrics.cancelled_cooperative += cancelled;
        let avg = Self::avg_exec_us(&g.metrics);
        let mut kept = VecDeque::with_capacity(g.pending.len());
        while let Some(job) = g.pending.pop_front() {
            if job.ctx.generation != current_generation || job.ctx.revision != current_revision {
                job.ctx.cancel.cancel();
                g.metrics.superseded_pending += 1;
                g.metrics.time_saved_estimate_us =
                    g.metrics.time_saved_estimate_us.saturating_add(avg);
                let _ = job.reply.send(Err(superseded_err.to_string()));
            } else {
                kept.push_back(job);
            }
        }
        g.pending = kept;
        cvar.notify_all();
    }

    /// Cancel jobs belonging to ONE generation/revision (WP4.1/4.2): used
    /// when an IPC deadline fires so the blocked render is cancelled
    /// cooperatively (its ticket wait observes the job token) without
    /// disturbing unrelated generations. Pending matches reply immediately;
    /// the active match observes its token at the next checkpoint/poll.
    pub fn cancel_generation(
        &self,
        generation: u64,
        revision: u64,
        superseded_err: &'static str,
    ) {
        let (lock, cvar) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
        for a in &g.active {
            if a.generation == generation && a.revision == revision {
                a.cancel.cancel();
            }
        }
        let mut kept = VecDeque::with_capacity(g.pending.len());
        while let Some(job) = g.pending.pop_front() {
            if job.ctx.generation == generation && job.ctx.revision == revision {
                job.ctx.cancel.cancel();
                let _ = job.reply.send(Err(superseded_err.to_string()));
            } else {
                kept.push_back(job);
            }
        }
        g.pending = kept;
        cvar.notify_all();
    }

    /// Submit a render job with bounded admission, newest-wins supersession for
    /// matching targets, and cooperative cancellation of obsolete active work.
    pub fn submit(
        &self,
        priority: RenderPriority,
        generation: u64,
        revision: u64,
        time_ms: f64,
        target: RenderTargetKey,
        superseded_err: &'static str,
        work: RenderWorkFn<T>,
    ) -> oneshot::Receiver<Result<T, String>> {
        let (tx, rx) = oneshot::channel();
        let (lock, cvar) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());

        g.metrics.requests_received += 1;
        if g.shutdown {
            g.metrics.requests_rejected += 1;
            let _ = tx.send(Err(superseded_err.to_string()));
            return rx;
        }

        // 1. Cooperatively cancel any active job that is lower priority or
        //    belongs to an older generation/revision.
        let mut cancelled = 0u64;
        for a in &g.active {
            let should_cancel = (priority < a.priority)
                || (a.generation != generation || a.revision != revision)
                || (a.target == target && priority != RenderPriority::Background);
            if should_cancel && !a.cancel.is_cancelled() {
                crate::preview_production_diag::event("scheduler_cancel_requested", || serde_json::json!({
                    "job_id":a.job_id,"generation":a.generation,"revision":a.revision,
                    "new_generation":generation,"new_revision":revision,
                    "higher_priority":priority < a.priority,"same_target":a.target == target
                }));
                a.cancel.cancel();
                cancelled += 1;
            }
        }
        g.metrics.cancelled_cooperative += cancelled;

        // 2. Supersede obsolete pending jobs for the same target (newest-wins).
        let avg = Self::avg_exec_us(&g.metrics);
        let mut kept = VecDeque::with_capacity(g.pending.len());
        while let Some(old) = g.pending.pop_front() {
            let obsolete_era =
                old.ctx.generation != generation || old.ctx.revision != revision;
            let same_target_replaceable =
                old.target == target && priority <= old.ctx.priority;
            if obsolete_era || same_target_replaceable {
                old.ctx.cancel.cancel();
                g.metrics.superseded_pending += 1;
                g.metrics.time_saved_estimate_us =
                    g.metrics.time_saved_estimate_us.saturating_add(avg);
                let _ = old.reply.send(Err(superseded_err.to_string()));
            } else {
                kept.push_back(old);
            }
        }
        g.pending = kept;

        // 3. Enforce bounded pending capacity. If full, evict a lower-priority
        //    pending job if the incoming job has strictly higher priority;
        //    otherwise reject explicitly.
        if g.pending.len() >= g.max_pending {
            if let Some(evict_idx) = g
                .pending
                .iter()
                .rposition(|p| p.ctx.priority > priority)
            {
                if let Some(evicted) = g.pending.remove(evict_idx) {
                    evicted.ctx.cancel.cancel();
                    g.metrics.superseded_pending += 1;
                    let _ = evicted.reply.send(Err(superseded_err.to_string()));
                }
            } else {
                g.metrics.requests_rejected += 1;
                let _ = tx.send(Err(RENDER_OVERLOADED_MESSAGE.to_string()));
                return rx;
            }
        }

        let job_id = g.next_job_id;
        g.next_job_id += 1;
        g.metrics.requests_admitted += 1;

        let job = PendingJob {
            ctx: RenderJobContext {
                job_id,
                priority,
                generation,
                revision,
                time_ms,
                enqueued_at: Instant::now(),
                cancel: RenderCancelToken::new(),
            },
            target,
            work,
            reply: tx,
        };
        crate::preview_production_diag::event("scheduler_enqueue", || serde_json::json!({
            "job_id":job.ctx.job_id,"generation":generation,"revision":revision,"timeline_ms":time_ms
        }));
        g.pending.push_back(job);
        cvar.notify_one();
        rx
    }

    fn avg_exec_us(m: &RenderSchedulerMetrics) -> u64 {
        let done = m.completed_useful + m.completed_obsolete_discarded;
        if done == 0 {
            0
        } else {
            m.total_exec_us / done
        }
    }

    fn worker_loop(shared: Arc<(Mutex<Inner<T>>, Condvar)>, superseded_err: &'static str) {
        let (lock, cvar) = &*shared;
        loop {
            let job = {
                let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
                while !g.shutdown && (g.pending.is_empty() || g.active.len() >= g.max_active) {
                    g = cvar.wait(g).unwrap_or_else(|p| p.into_inner());
                }
                if g.shutdown {
                    return;
                }
                // Pick highest-priority (lowest enum discriminant) job, FIFO within priority.
                let best_idx = g
                    .pending
                    .iter()
                    .enumerate()
                    .min_by_key(|(idx, j)| (j.ctx.priority as u8, *idx))
                    .map(|(idx, _)| idx)
                    .unwrap_or(0);
                let job = g.pending.remove(best_idx).expect("checked non-empty");
                if job.ctx.cancel.is_cancelled() {
                    g.metrics.superseded_pending += 1;
                    let _ = job.reply.send(Err(superseded_err.to_string()));
                    continue;
                }
                g.active.push(ActiveJob {
                    job_id: job.ctx.job_id,
                    priority: job.ctx.priority,
                    generation: job.ctx.generation,
                    revision: job.ctx.revision,
                    target: job.target.clone(),
                    cancel: job.ctx.cancel.clone(),
                });
                job
            };

            let queue_wait_us = job.ctx.enqueued_at.elapsed().as_micros() as u64;
            let exec_t0 = Instant::now();
            crate::preview_production_diag::event("scheduler_start", || serde_json::json!({
                "job_id":job.ctx.job_id,"generation":job.ctx.generation,"revision":job.ctx.revision,
                "queue_wait_us":queue_wait_us
            }));
            let result = (job.work)(&job.ctx);
            let exec_us = exec_t0.elapsed().as_micros() as u64;
            crate::preview_production_diag::event("scheduler_complete", || serde_json::json!({
                "job_id":job.ctx.job_id,"generation":job.ctx.generation,"revision":job.ctx.revision,
                "execution_us":exec_us,"cancelled":job.ctx.cancel.is_cancelled(),
                "error":result.as_ref().err()
            }));
            let produced_at = Instant::now();
            let total_us = job.ctx.enqueued_at.elapsed().as_micros() as u64;

            {
                let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
                g.active.retain(|a| a.job_id != job.ctx.job_id);
                g.metrics.total_queue_wait_us =
                    g.metrics.total_queue_wait_us.saturating_add(queue_wait_us);
                g.metrics.total_exec_us = g.metrics.total_exec_us.saturating_add(exec_us);
                g.metrics.queue_wait_us = queue_wait_us;
                g.metrics.execution_us = exec_us;
                g.metrics.request_to_completion_us = total_us;

                match &result {
                    Ok(_) => {
                        g.metrics.completed_useful += 1;
                        // Production time is separate from request time. Frame
                        // age is filled in only when the frame is published.
                        g.last_produced_at = Some(produced_at);
                        g.metrics.per_priority_completed[job.ctx.priority as usize] += 1;
                    }
                    Err(msg) if msg == superseded_err => {
                        g.metrics.completed_obsolete_discarded += 1;
                    }
                    Err(_) => {}
                }
                cvar.notify_all();
            }

            let _ = job.reply.send(result);
        }
    }
}

impl<T: Send + 'static> RenderScheduler<T> {
    /// Close admission, cancel pending/active jobs and join workers within
    /// `timeout`. Returns survivor labels; handles that outlive the deadline
    /// stay in `workers` for a later retry.
    pub fn shutdown(&self, timeout: std::time::Duration) -> Vec<&'static str> {
        {
            let (lock, cvar) = &*self.inner;
            let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
            g.shutdown = true;
            for a in &g.active {
                a.cancel.cancel();
            }
            while let Some(job) = g.pending.pop_front() {
                job.ctx.cancel.cancel();
                let _ = job.reply.send(Err(self.superseded_err.to_string()));
            }
            cvar.notify_all();
        }
        let mut handles = self.workers.lock().unwrap_or_else(|p| p.into_inner());
        let deadline = std::time::Instant::now() + timeout;
        let mut retained = Vec::new();
        let mut survivors = Vec::new();
        for handle in handles.drain(..) {
            loop {
                if handle.is_finished() {
                    let _ = handle.join();
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    retained.push(handle);
                    survivors.push("render-scheduler-worker");
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        *handles = retained;
        survivors
    }
}

impl<T: Send + 'static> Drop for RenderScheduler<T> {
    fn drop(&mut self) {
        let survivors = self.shutdown(std::time::Duration::from_secs(3));
        if !survivors.is_empty() {
            tracing::warn!(
                target: "lifecycle",
                survivors = ?survivors,
                "RenderScheduler dropped with surviving workers"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    const SUPERSEDED: &str = "RENDER_SUPERSEDED";

    fn target(priority: RenderPriority) -> RenderTargetKey {
        RenderTargetKey {
            priority,
            width: 1280,
            height: 720,
            still_quality: None,
        }
    }

    #[test]
    fn bounded_active_and_pending_capacity_enforced() {
        let sched = RenderScheduler::<u64>::new(1, 2, SUPERSEDED);
        let active_now = Arc::new(AtomicUsize::new(0));
        let max_seen_active = Arc::new(AtomicUsize::new(0));
        let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
        let gate_rx = Arc::new(Mutex::new(gate_rx));

        // 1st job blocks the single active worker.
        let a1 = Arc::clone(&active_now);
        let m1 = Arc::clone(&max_seen_active);
        let grx = Arc::clone(&gate_rx);
        let rx0 = sched.submit(
            RenderPriority::Playback,
            1,
            1,
            0.0,
            target(RenderPriority::Playback),
            SUPERSEDED,
            Box::new(move |_| {
                let cur = a1.fetch_add(1, Ordering::SeqCst) + 1;
                m1.fetch_max(cur, Ordering::SeqCst);
                let _ = grx.lock().unwrap().recv();
                a1.fetch_sub(1, Ordering::SeqCst);
                Ok(0)
            }),
        );

        std::thread::sleep(Duration::from_millis(20));

        // 2 pending jobs with distinct targets fill max_pending = 2.
        let t1 = RenderTargetKey { width: 640, ..target(RenderPriority::Interactive) };
        let t2 = RenderTargetKey { width: 800, ..target(RenderPriority::Interactive) };
        let t3 = RenderTargetKey { width: 960, ..target(RenderPriority::Interactive) };

        let rx1 = sched.submit(RenderPriority::Interactive, 1, 1, 10.0, t1, SUPERSEDED, Box::new(|_| Ok(1)));
        let rx2 = sched.submit(RenderPriority::Interactive, 1, 1, 20.0, t2, SUPERSEDED, Box::new(|_| Ok(2)));
        let rx3 = sched.submit(RenderPriority::Interactive, 1, 1, 30.0, t3, SUPERSEDED, Box::new(|_| Ok(3)));

        // 3rd pending interactive job must be explicitly rejected.
        let r3 = rx3.blocking_recv().unwrap();
        assert_eq!(r3.unwrap_err(), RENDER_OVERLOADED_MESSAGE);

        let _ = gate_tx.send(());
        assert_eq!(rx0.blocking_recv().unwrap().unwrap(), 0);
        assert_eq!(rx1.blocking_recv().unwrap().unwrap(), 1);
        assert_eq!(rx2.blocking_recv().unwrap().unwrap(), 2);

        assert_eq!(max_seen_active.load(Ordering::SeqCst), 1);
        let m = sched.metrics();
        assert_eq!(m.requests_rejected, 1);
        assert_eq!(m.active_count, 0);
        assert_eq!(m.pending_count, 0);
    }

    #[test]
    fn dense_interactive_updates_only_complete_latest_target() {
        let sched = RenderScheduler::<u64>::new(1, 4, SUPERSEDED);
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let first = sched.submit(RenderPriority::Interactive, 1, 1, 0.0,
            target(RenderPriority::Interactive), SUPERSEDED, Box::new(move |ctx| {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                if ctx.cancel.is_cancelled() { Err(SUPERSEDED.to_string()) } else { Ok(0) }
            }));
        started_rx.recv().unwrap();
        let mut updates = Vec::new();
        for i in 1..=240u64 {
            updates.push(sched.submit(RenderPriority::Interactive, 1, 1, i as f64,
                target(RenderPriority::Interactive), SUPERSEDED, Box::new(move |_| Ok(i))));
        }
        release_tx.send(()).unwrap();
        assert_eq!(first.blocking_recv().unwrap().unwrap_err(), SUPERSEDED);
        for (i, result) in updates.into_iter().enumerate() {
            let result = result.blocking_recv().unwrap();
            if i == 239 { assert_eq!(result.unwrap(), 240); }
            else { assert_eq!(result.unwrap_err(), SUPERSEDED); }
        }
        assert_eq!(sched.metrics().superseded_pending, 239);
    }

    #[test]
    fn newest_wins_supersedes_pending_same_target_and_never_publishes_obsolete() {
        let sched = RenderScheduler::<u64>::new(1, 4, SUPERSEDED);
        let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
        let gate_rx = Arc::new(Mutex::new(gate_rx));

        let rx0 = sched.submit(
            RenderPriority::Background,
            1,
            1,
            0.0,
            target(RenderPriority::Background),
            SUPERSEDED,
            Box::new(move |ctx| {
                let _ = gate_rx.lock().unwrap().recv();
                if ctx.cancel.is_cancelled() {
                    return Err(SUPERSEDED.to_string());
                }
                Ok(0)
            }),
        );
        std::thread::sleep(Duration::from_millis(20));

        // Submit 5 interactive updates for the same target; only the 5th should execute.
        let mut rxs = Vec::new();
        for i in 1..=5u64 {
            rxs.push(sched.submit(
                RenderPriority::Interactive,
                1,
                1,
                i as f64 * 33.3,
                target(RenderPriority::Interactive),
                SUPERSEDED,
                Box::new(move |_| Ok(i)),
            ));
        }

        let _ = gate_tx.send(());
        // Background job was cooperatively cancelled by higher-priority Interactive.
        assert_eq!(rx0.blocking_recv().unwrap().unwrap_err(), SUPERSEDED);
        for (idx, rx) in rxs.into_iter().enumerate() {
            let res = rx.blocking_recv().unwrap();
            if idx < 4 {
                assert_eq!(res.unwrap_err(), SUPERSEDED);
            } else {
                assert_eq!(res.unwrap(), 5);
            }
        }
        let m = sched.metrics();
        assert_eq!(m.superseded_pending, 4);
        assert!(m.cancelled_cooperative >= 1);
        assert_eq!(m.completed_useful, 1);
    }

    #[test]
    fn playback_and_interactive_prioritized_over_background_without_starvation() {
        let sched = RenderScheduler::<&'static str>::new(1, 8, SUPERSEDED);
        let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
        let gate_rx = Arc::new(Mutex::new(gate_rx));
        let order = Arc::new(Mutex::new(Vec::new()));

        let rx0 = sched.submit(
            RenderPriority::Playback,
            1,
            1,
            0.0,
            RenderTargetKey { width: 100, ..target(RenderPriority::Playback) },
            SUPERSEDED,
            Box::new(move |_| {
                let _ = gate_rx.lock().unwrap().recv();
                Ok("init")
            }),
        );
        std::thread::sleep(Duration::from_millis(20));

        let o_bg = Arc::clone(&order);
        let rx_bg = sched.submit(
            RenderPriority::Background,
            1,
            1,
            10.0,
            target(RenderPriority::Background),
            SUPERSEDED,
            Box::new(move |_| {
                o_bg.lock().unwrap().push("bg");
                Ok("bg")
            }),
        );
        let o_int = Arc::clone(&order);
        let rx_int = sched.submit(
            RenderPriority::Interactive,
            1,
            1,
            20.0,
            target(RenderPriority::Interactive),
            SUPERSEDED,
            Box::new(move |_| {
                o_int.lock().unwrap().push("int");
                Ok("int")
            }),
        );
        let o_pb = Arc::clone(&order);
        let rx_pb = sched.submit(
            RenderPriority::Playback,
            1,
            1,
            30.0,
            RenderTargetKey { width: 200, ..target(RenderPriority::Playback) },
            SUPERSEDED,
            Box::new(move |_| {
                o_pb.lock().unwrap().push("pb");
                Ok("pb")
            }),
        );

        let _ = gate_tx.send(());
        let _ = rx0.blocking_recv();
        let _ = rx_pb.blocking_recv();
        let _ = rx_int.blocking_recv();
        let _ = rx_bg.blocking_recv();

        assert_eq!(*order.lock().unwrap(), vec!["pb", "int", "bg"]);
    }

    #[test]
    fn generation_fencing_and_revision_invalidation_cancel_safely_and_clean_up() {
        let sched = RenderScheduler::<u64>::new(1, 8, SUPERSEDED);
        let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
        let gate_rx = Arc::new(Mutex::new(gate_rx));
        let cleaned_up = Arc::new(AtomicBool::new(false));
        let cleaned_clone = Arc::clone(&cleaned_up);

        let rx_old = sched.submit(
            RenderPriority::Interactive,
            1,
            10,
            0.0,
            target(RenderPriority::Interactive),
            SUPERSEDED,
            Box::new(move |ctx| {
                let _ = gate_rx.lock().unwrap().recv();
                if ctx.cancel.is_cancelled() {
                    cleaned_clone.store(true, Ordering::Release);
                    return Err(SUPERSEDED.to_string());
                }
                Ok(1)
            }),
        );
        std::thread::sleep(Duration::from_millis(20));

        let rx_pending_old = sched.submit(
            RenderPriority::Background,
            1,
            10,
            50.0,
            target(RenderPriority::Background),
            SUPERSEDED,
            Box::new(|_| Ok(2)),
        );

        // Generation / revision moves forward -> cancel_obsolete!
        sched.cancel_obsolete(2, 11, SUPERSEDED);
        sched.note_checkpoint_cancel(CancelCheckpoint::PreRaster);

        let _ = gate_tx.send(());
        assert_eq!(rx_old.blocking_recv().unwrap().unwrap_err(), SUPERSEDED);
        assert_eq!(rx_pending_old.blocking_recv().unwrap().unwrap_err(), SUPERSEDED);
        assert!(cleaned_up.load(Ordering::Acquire));

        let m = sched.metrics();
        assert_eq!(m.active_count, 0);
        assert_eq!(m.pending_count, 0);
        assert_eq!(m.checkpoint_cancels[CancelCheckpoint::PreRaster as usize], 1);
    }

    #[test]
    fn sustained_mixed_priority_concurrent_requests_stay_bounded() {
        let sched = Arc::new(RenderScheduler::<u64>::new(1, 8, SUPERSEDED));
        let mut handles = Vec::new();
        for t in 0..4u64 {
            let s = Arc::clone(&sched);
            handles.push(std::thread::spawn(move || {
                for i in 0..50u64 {
                    let prio = match (t + i) % 3 {
                        0 => RenderPriority::Playback,
                        1 => RenderPriority::Interactive,
                        _ => RenderPriority::Background,
                    };
                    let rx = s.submit(
                        prio,
                        1,
                        i / 10 + 1,
                        i as f64 * 16.7,
                        target(prio),
                        SUPERSEDED,
                        Box::new(move |ctx| {
                            if ctx.cancel.is_cancelled() {
                                return Err(SUPERSEDED.to_string());
                            }
                            Ok(i)
                        }),
                    );
                    let _ = rx.blocking_recv();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let m = sched.metrics();
        assert_eq!(m.requests_received, 200);
        assert_eq!(m.active_count, 0);
        assert_eq!(m.pending_count, 0);
        assert!(m.completed_useful > 0);
    }

    #[test]
    fn timing_metrics_are_independent_and_frame_age_comes_from_production_time() {
        let sched = RenderScheduler::<u64>::new(1, 4, SUPERSEDED);
        let rx = sched.submit(
            RenderPriority::Interactive,
            1,
            1,
            0.0,
            target(RenderPriority::Interactive),
            SUPERSEDED,
            Box::new(|_| {
                std::thread::sleep(Duration::from_millis(5));
                Ok(7)
            }),
        );
        assert_eq!(rx.blocking_recv().unwrap().unwrap(), 7);

        let m = sched.metrics();
        assert!(m.execution_us >= 1_000, "execution time must be measured");
        assert!(
            m.request_to_completion_us >= m.execution_us,
            "request latency includes execution"
        );
        // No publication has been signalled yet: frame age must stay unset,
        // proving it is not a duplicate of request-to-completion.
        assert_eq!(m.frame_age_at_publish_us, 0);
        assert!(m.total_queue_wait_us >= m.queue_wait_us);

        std::thread::sleep(Duration::from_millis(3));
        sched.record_frame_publish();
        let m2 = sched.metrics();
        assert!(
            m2.frame_age_at_publish_us >= 2_000,
            "frame age must span production -> publication"
        );
        assert_ne!(
            m2.frame_age_at_publish_us, m2.request_to_completion_us,
            "frame age is a distinct measurement"
        );

        sched.record_obsolete_discard();
        assert_eq!(sched.metrics().completed_obsolete_discarded, 1);
    }

    #[test]
    fn shutdown_cancels_active_and_pending_rejects_new_and_is_idempotent() {
        let sched = RenderScheduler::<u64>::new(1, 2, SUPERSEDED);
        let active = sched.submit(
            RenderPriority::Playback,
            1,
            1,
            0.0,
            target(RenderPriority::Playback),
            SUPERSEDED,
            Box::new(|ctx| {
                while !ctx.cancel.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(SUPERSEDED.to_string())
            }),
        );
        std::thread::sleep(Duration::from_millis(20));
        let pending = sched.submit(
            RenderPriority::Interactive,
            1,
            1,
            10.0,
            RenderTargetKey { width: 640, ..target(RenderPriority::Interactive) },
            SUPERSEDED,
            Box::new(|_| Ok(1)),
        );
        let survivors = sched.shutdown(Duration::from_secs(2));
        assert!(survivors.is_empty(), "workers must join: {survivors:?}");
        assert!(active.blocking_recv().unwrap().is_err());
        assert!(pending.blocking_recv().unwrap().is_err());
        let after = sched.submit(
            RenderPriority::Interactive,
            1,
            1,
            20.0,
            RenderTargetKey { width: 800, ..target(RenderPriority::Interactive) },
            SUPERSEDED,
            Box::new(|_| Ok(2)),
        );
        assert!(after.blocking_recv().unwrap().is_err(), "admission is closed");
        assert!(
            sched.shutdown(Duration::from_secs(2)).is_empty(),
            "repeated shutdown is safe"
        );
    }
}
