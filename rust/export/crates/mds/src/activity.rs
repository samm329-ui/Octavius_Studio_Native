//! Diagnostic activity-state manager.
//!
//! Two orthogonal states are tracked because they answer different questions:
//!
//! - **Interaction** (`Active` / `Idle`): meaningful user input with a 1500 ms
//!   hysteresis window. Pointer movement alone updates only the pointer clock
//!   and never counts as meaningful editing work.
//! - **Runtime work** (`Busy` / `Idle`): foreground/background work tracked by
//!   RAII leases and recent-activity timestamps (playback, decode, render, GPU
//!   submit, export, mask inference, animation, cache work, persistence, IPC).
//!   It remains measurable while the cursor is stationary.
//!
//! Combined states drive the measurement profile:
//! - `ActiveInteraction` -> Active (or Deep when a deep window is armed)
//! - `IdleInteractionRuntimeBusy` -> Active (or Deep)
//! - `GenuineIdle` -> Baseline (low-frequency health sampling)
//!
//! The manager is process-global (`global_activity()`) so hooks can record
//! activity even before a session starts, and a session can observe the state
//! without duplicating the state machine.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::schema::EventKind;

/// Quiet time required to enter idle interaction (hysteresis band).
pub const IDLE_INTERACTION_ENTER_MS: u64 = 1_500;

/// Recent runtime-activity hold window; a lease keeps runtime busy while held.
pub const ACTIVE_WORK_HOLD_MS: u64 = 400;

/// Sentinel for "no runtime work has ever been noted". Distinct from `0`,
/// which is a valid `mono_ms()` timestamp in the first millisecond of process
/// life.
const NEVER_WORK_MS: u64 = u64::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionKind {
    PointerMove,
    Click,
    Key,
    TextInput,
    DragStart,
    DragMove,
    DragEnd,
    Wheel,
    Scroll,
    Selection,
    Panel,
    Timeline,
    Control,
    Command,
    Other,
}

impl InteractionKind {
    /// Pointer movement alone is NOT meaningful editing work.
    pub fn is_meaningful(self) -> bool {
        !matches!(self, InteractionKind::PointerMove)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            InteractionKind::PointerMove => "pointer_move",
            InteractionKind::Click => "click",
            InteractionKind::Key => "key",
            InteractionKind::TextInput => "text_input",
            InteractionKind::DragStart => "drag_start",
            InteractionKind::DragMove => "drag_move",
            InteractionKind::DragEnd => "drag_end",
            InteractionKind::Wheel => "wheel",
            InteractionKind::Scroll => "scroll",
            InteractionKind::Selection => "selection",
            InteractionKind::Panel => "panel",
            InteractionKind::Timeline => "timeline",
            InteractionKind::Control => "control",
            InteractionKind::Command => "command",
            InteractionKind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> InteractionKind {
        match s {
            "pointer_move" | "pointermove" => InteractionKind::PointerMove,
            "click" | "pointerdown" | "mousedown" => InteractionKind::Click,
            "key" | "keydown" => InteractionKind::Key,
            "text_input" | "input" => InteractionKind::TextInput,
            "drag_start" | "dragstart" => InteractionKind::DragStart,
            "drag_move" | "drag" | "dragmove" => InteractionKind::DragMove,
            "drag_end" | "dragend" | "drop" => InteractionKind::DragEnd,
            "wheel" => InteractionKind::Wheel,
            "scroll" => InteractionKind::Scroll,
            "selection" => InteractionKind::Selection,
            "panel" => InteractionKind::Panel,
            "timeline" => InteractionKind::Timeline,
            "control" => InteractionKind::Control,
            "command" => InteractionKind::Command,
            _ => InteractionKind::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeWorkKind {
    Playback,
    Audio,
    Seek,
    Decode,
    Render,
    GpuSubmit,
    Transition,
    Animation,
    Export,
    MaskInference,
    CacheWork,
    Persistence,
    MediaLoad,
    AsyncPipeline,
    Ipc,
    Other,
}

impl RuntimeWorkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RuntimeWorkKind::Playback => "playback",
            RuntimeWorkKind::Audio => "audio",
            RuntimeWorkKind::Seek => "seek",
            RuntimeWorkKind::Decode => "decode",
            RuntimeWorkKind::Render => "render",
            RuntimeWorkKind::GpuSubmit => "gpu_submit",
            RuntimeWorkKind::Transition => "transition",
            RuntimeWorkKind::Animation => "animation",
            RuntimeWorkKind::Export => "export",
            RuntimeWorkKind::MaskInference => "mask_inference",
            RuntimeWorkKind::CacheWork => "cache_work",
            RuntimeWorkKind::Persistence => "persistence",
            RuntimeWorkKind::MediaLoad => "media_load",
            RuntimeWorkKind::AsyncPipeline => "async_pipeline",
            RuntimeWorkKind::Ipc => "ipc",
            RuntimeWorkKind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> RuntimeWorkKind {
        match s {
            "playback" => RuntimeWorkKind::Playback,
            "audio" => RuntimeWorkKind::Audio,
            "seek" => RuntimeWorkKind::Seek,
            "decode" => RuntimeWorkKind::Decode,
            "render" => RuntimeWorkKind::Render,
            "gpu_submit" => RuntimeWorkKind::GpuSubmit,
            "transition" => RuntimeWorkKind::Transition,
            "animation" => RuntimeWorkKind::Animation,
            "export" => RuntimeWorkKind::Export,
            "mask_inference" => RuntimeWorkKind::MaskInference,
            "cache_work" => RuntimeWorkKind::CacheWork,
            "persistence" => RuntimeWorkKind::Persistence,
            "media_load" => RuntimeWorkKind::MediaLoad,
            "async_pipeline" => RuntimeWorkKind::AsyncPipeline,
            "ipc" => RuntimeWorkKind::Ipc,
            _ => RuntimeWorkKind::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionState {
    Active,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeState {
    Busy,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeasurementState {
    ActiveInteraction,
    IdleInteractionRuntimeBusy,
    GenuineIdle,
}

impl MeasurementState {
    pub fn as_str(self) -> &'static str {
        match self {
            MeasurementState::ActiveInteraction => "active_interaction",
            MeasurementState::IdleInteractionRuntimeBusy => "idle_interaction_runtime_busy",
            MeasurementState::GenuineIdle => "genuine_idle",
        }
    }
}

/// Measurement detail profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MeasurementProfile {
    /// Low-frequency health, resource totals, errors, lifecycle, state changes.
    Baseline,
    /// Normal editing: commands, IPC, pipeline spans, queues, caches, frames.
    #[default]
    Active,
    /// Targeted bounded window with fine-grained timing and hot events.
    Deep,
}

impl MeasurementProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            MeasurementProfile::Baseline => "baseline",
            MeasurementProfile::Active => "active",
            MeasurementProfile::Deep => "deep",
        }
    }

    pub fn parse(s: &str) -> MeasurementProfile {
        match s.to_ascii_lowercase().as_str() {
            "baseline" => MeasurementProfile::Baseline,
            "deep" => MeasurementProfile::Deep,
            _ => MeasurementProfile::Active,
        }
    }

    /// Resource sampling cadence for this profile.
    pub fn sample_interval_ms(self) -> u64 {
        match self {
            MeasurementProfile::Baseline => 2_000,
            MeasurementProfile::Active => 500,
            MeasurementProfile::Deep => 200,
        }
    }

    /// Event kinds retained under this profile.
    ///
    /// Baseline keeps lifecycle, errors, state transitions, markers,
    /// annotations, user interactions, commands and visual-state evidence so a
    /// transition out of idle is never lost. Active and Deep keep all kinds
    /// (still bounded by the queue capacity).
    pub fn accepts(self, kind: EventKind) -> bool {
        match self {
            MeasurementProfile::Baseline => matches!(
                kind,
                EventKind::Lifecycle
                    | EventKind::StateTransition
                    | EventKind::SessionControl
                    | EventKind::Marker
                    | EventKind::Annotation
                    | EventKind::Error
                    | EventKind::UserInteraction
                    | EventKind::Command
                    | EventKind::VisualState
            ),
            MeasurementProfile::Active | MeasurementProfile::Deep => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivitySnapshot {
    pub interaction: InteractionState,
    pub runtime: RuntimeState,
    pub measurement_state: MeasurementState,
    pub effective_profile: MeasurementProfile,
    pub reason: String,
    pub last_meaningful_input_ms: u64,
    pub last_pointer_move_ms: u64,
    pub active_work: u32,
    pub last_work_ms: u64,
    pub deep_active_until_ms: u64,
    pub transitions: u64,
}

pub struct ActivityManager {
    created_ms: u64,
    last_meaningful_input_ms: AtomicU64,
    last_pointer_move_ms: AtomicU64,
    active_work: AtomicU32,
    last_work_ms: AtomicU64,
    last_runtime_activity_ms: AtomicU64,
    transitions: AtomicU64,
    last: Mutex<Option<ActivitySnapshot>>,
}

impl ActivityManager {
    pub fn new(now_ms: u64) -> Self {
        Self {
            created_ms: now_ms,
            last_meaningful_input_ms: AtomicU64::new(now_ms),
            last_pointer_move_ms: AtomicU64::new(0),
            active_work: AtomicU32::new(0),
            last_work_ms: AtomicU64::new(NEVER_WORK_MS),
            last_runtime_activity_ms: AtomicU64::new(NEVER_WORK_MS),
            transitions: AtomicU64::new(0),
            last: Mutex::new(None),
        }
    }

    /// Record user interaction. Returns `true` when it counted as meaningful.
    pub fn note_interaction(&self, kind: InteractionKind, now_ms: u64) -> bool {
        if !kind.is_meaningful() {
            self.last_pointer_move_ms.store(now_ms, Ordering::Relaxed);
            return false;
        }
        self.last_meaningful_input_ms
            .store(now_ms, Ordering::Relaxed);
        true
    }

    /// Record pointer movement only (never extends meaningful activity).
    pub fn note_pointer_move(&self, now_ms: u64) {
        self.last_pointer_move_ms.store(now_ms, Ordering::Relaxed);
    }

    /// Note that runtime work just happened (frame delivered, decode, etc.).
    pub fn note_runtime_activity(&self, now_ms: u64) {
        self.last_runtime_activity_ms
            .store(now_ms, Ordering::Relaxed);
    }

    /// Begin a runtime work lease; runtime stays `Busy` while any lease lives
    /// and for `ACTIVE_WORK_HOLD_MS` after the last one ends.
    pub fn begin_work(&self, _kind: RuntimeWorkKind, now_ms: u64) -> WorkLease<'_> {
        self.active_work.fetch_add(1, Ordering::AcqRel);
        self.last_work_ms.store(now_ms, Ordering::Relaxed);
        WorkLease { manager: self }
    }

    fn end_work(&self) {
        let _ = self
            .active_work
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |v| {
                Some(v.saturating_sub(1))
            });
        self.last_work_ms
            .store(crate::clock::mono_ms(), Ordering::Relaxed);
    }

    /// Compute the current snapshot without mutating transition history.
    pub fn compute_snapshot(
        &self,
        now_ms: u64,
        config_profile: MeasurementProfile,
        auto_idle_throttle: bool,
        deep_until_ms: u64,
    ) -> ActivitySnapshot {
        let last_input = self.last_meaningful_input_ms.load(Ordering::Relaxed);
        let quiet_since = last_input.max(self.created_ms);
        let interaction_active =
            now_ms.saturating_sub(quiet_since) < IDLE_INTERACTION_ENTER_MS;
        let interaction = if interaction_active {
            InteractionState::Active
        } else {
            InteractionState::Idle
        };

        let active_work = self.active_work.load(Ordering::Acquire);
        let lease_ms = self.last_work_ms.load(Ordering::Relaxed);
        let activity_ms = self.last_runtime_activity_ms.load(Ordering::Relaxed);
        // The sentinel distinguishes "never noted" from a real timestamp of
        // `0` (first millisecond of process life). Without it, a session
        // started in the first 400 ms reported a phantom runtime-busy window.
        let lease_recent =
            lease_ms != NEVER_WORK_MS && now_ms.saturating_sub(lease_ms) < ACTIVE_WORK_HOLD_MS;
        let activity_recent = activity_ms != NEVER_WORK_MS
            && now_ms.saturating_sub(activity_ms) < ACTIVE_WORK_HOLD_MS;
        let last_work = match (lease_ms, activity_ms) {
            (NEVER_WORK_MS, NEVER_WORK_MS) => 0,
            (NEVER_WORK_MS, a) => a,
            (l, NEVER_WORK_MS) => l,
            (l, a) => l.max(a),
        };
        let runtime_busy = active_work > 0 || lease_recent || activity_recent;
        let runtime = if runtime_busy {
            RuntimeState::Busy
        } else {
            RuntimeState::Idle
        };

        let measurement_state = if interaction_active {
            MeasurementState::ActiveInteraction
        } else if runtime_busy {
            MeasurementState::IdleInteractionRuntimeBusy
        } else {
            MeasurementState::GenuineIdle
        };

        // A deep window (`deep_until_ms != 0`) overrides the base profile while
        // active regardless of whether the session's configured profile is
        // Active or Deep. Deep windows are always bounded; when one expires the
        // effective profile reverts to Active (or Baseline when genuinely idle).
        let deep_window_active = deep_until_ms != 0 && now_ms < deep_until_ms;
        let deep_window_expired = deep_until_ms != 0 && now_ms >= deep_until_ms;
        let effective_profile = if deep_window_active {
            MeasurementProfile::Deep
        } else if config_profile == MeasurementProfile::Baseline {
            MeasurementProfile::Baseline
        } else if auto_idle_throttle && measurement_state == MeasurementState::GenuineIdle {
            MeasurementProfile::Baseline
        } else {
            MeasurementProfile::Active
        };

        let reason = if deep_window_active {
            "deep_window_active"
        } else if deep_window_expired {
            "deep_window_expired"
        } else if interaction_active {
            "meaningful_input_within_hysteresis"
        } else if runtime_busy {
            "runtime_work_active"
        } else {
            "no_input_and_no_runtime_work"
        }
        .to_string();

        ActivitySnapshot {
            interaction,
            runtime,
            measurement_state,
            effective_profile,
            reason,
            last_meaningful_input_ms: last_input,
            last_pointer_move_ms: self.last_pointer_move_ms.load(Ordering::Relaxed),
            active_work,
            last_work_ms: last_work,
            deep_active_until_ms: if deep_window_active { deep_until_ms } else { 0 },
            transitions: self.transitions.load(Ordering::Relaxed),
        }
    }

    /// Poll activity state. Returns the current snapshot plus the previous
    /// snapshot when `measurement_state` or `effective_profile` changed.
    pub fn poll(
        &self,
        now_ms: u64,
        config_profile: MeasurementProfile,
        auto_idle_throttle: bool,
        deep_until_ms: u64,
    ) -> (ActivitySnapshot, Option<ActivitySnapshot>) {
        let next = self.compute_snapshot(now_ms, config_profile, auto_idle_throttle, deep_until_ms);
        let mut guard = match self.last.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        let changed = match guard.as_ref() {
            None => true,
            Some(prev) => {
                prev.measurement_state != next.measurement_state
                    || prev.effective_profile != next.effective_profile
                    || prev.interaction != next.interaction
                    || prev.runtime != next.runtime
            }
        };
        if changed {
            let prev = guard.clone();
            let count = self.transitions.fetch_add(1, Ordering::Relaxed) + 1;
            let mut stored = next.clone();
            stored.transitions = count;
            *guard = Some(stored.clone());
            if prev.is_some() {
                return (stored, prev);
            }
            return (stored, None);
        }
        // State did not change, but fast-moving counters (pointer movement,
        // work leases, last-input timestamps) still belong in the snapshot.
        let transitions = guard.as_ref().map(|g| g.transitions).unwrap_or(0);
        let mut fresh = next;
        fresh.transitions = transitions;
        if let Some(g) = guard.as_mut() {
            g.last_pointer_move_ms = fresh.last_pointer_move_ms;
            g.last_meaningful_input_ms = fresh.last_meaningful_input_ms;
            g.last_work_ms = fresh.last_work_ms;
            g.active_work = fresh.active_work;
        }
        (fresh, None)
    }

    /// Last snapshot if `poll` has been called.
    pub fn current(&self) -> Option<ActivitySnapshot> {
        self.last.lock().ok().and_then(|g| g.clone())
    }

    pub fn transition_count(&self) -> u64 {
        self.transitions.load(Ordering::Relaxed)
    }
}

/// RAII runtime-work lease.
pub struct WorkLease<'a> {
    manager: &'a ActivityManager,
}

impl Drop for WorkLease<'_> {
    fn drop(&mut self) {
        self.manager.end_work();
    }
}

static GLOBAL_ACTIVITY: OnceLock<ActivityManager> = OnceLock::new();

/// Process-global activity manager shared by hooks and the session recorder.
pub fn global_activity() -> &'static ActivityManager {
    GLOBAL_ACTIVITY.get_or_init(|| ActivityManager::new(crate::clock::mono_ms()))
}

/// Global runtime-work lease helper.
pub fn begin_global_work(kind: RuntimeWorkKind) -> WorkLease<'static> {
    global_activity().begin_work(kind, crate::clock::mono_ms())
}

/// Global recent-runtime-activity note.
pub fn note_global_runtime_activity() {
    global_activity().note_runtime_activity(crate::clock::mono_ms());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_move_alone_does_not_keep_interaction_active() {
        let m = ActivityManager::new(0);
        assert!(m.note_interaction(InteractionKind::Click, 1_000));
        let (snap, _) = m.poll(1_200, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.interaction, InteractionState::Active);
        assert_eq!(snap.measurement_state, MeasurementState::ActiveInteraction);

        // Pointer moves after 2s quiet must not re-enter ActiveInteraction.
        for t in [2_600, 3_000, 4_000, 5_000] {
            assert!(!m.note_interaction(InteractionKind::PointerMove, t));
            let (snap, _) = m.poll(t, MeasurementProfile::Active, true, 0);
            assert_eq!(snap.interaction, InteractionState::Idle, "t={t}");
            assert_eq!(snap.measurement_state, MeasurementState::GenuineIdle);
            assert_eq!(snap.effective_profile, MeasurementProfile::Baseline);
        }
        assert!(m.current().unwrap().last_pointer_move_ms >= 5_000);
    }

    #[test]
    fn hysteresis_enters_idle_after_quiet_window_and_exits_immediately() {
        let m = ActivityManager::new(0);
        m.note_interaction(InteractionKind::Key, 1_000);
        // 1499 ms quiet: still active.
        let (snap, _) = m.poll(2_499, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.interaction, InteractionState::Active);
        // 1500 ms quiet: idle.
        let (snap, transition) = m.poll(2_500, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.interaction, InteractionState::Idle);
        assert_eq!(snap.measurement_state, MeasurementState::GenuineIdle);
        assert!(transition.is_some());

        // Meaningful input immediately exits idle (no exit hysteresis delay).
        m.note_interaction(InteractionKind::Control, 2_600);
        let (snap, transition) = m.poll(2_601, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.interaction, InteractionState::Active);
        assert_eq!(snap.measurement_state, MeasurementState::ActiveInteraction);
        assert!(transition.is_some());
    }

    #[test]
    fn runtime_work_keeps_measuring_while_cursor_is_stationary() {
        let m = ActivityManager::new(0);
        m.note_interaction(InteractionKind::Click, 100);
        // Well past interaction idle.
        let lease = m.begin_work(RuntimeWorkKind::Export, 3_000);
        let (snap, _) = m.poll(3_100, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.interaction, InteractionState::Idle);
        assert_eq!(snap.runtime, RuntimeState::Busy);
        assert_eq!(
            snap.measurement_state,
            MeasurementState::IdleInteractionRuntimeBusy
        );
        assert_eq!(snap.effective_profile, MeasurementProfile::Active);
        drop(lease);
        // Hold window keeps runtime busy briefly after lease release.
        let (snap, _) = m.poll(crate::clock::mono_ms() + 50, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.runtime, RuntimeState::Busy);
    }

    #[test]
    fn recent_runtime_activity_counts_without_lease() {
        let m = ActivityManager::new(0);
        m.note_runtime_activity(10_000);
        let (snap, _) = m.poll(10_100, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.runtime, RuntimeState::Busy);
        assert_eq!(
            snap.measurement_state,
            MeasurementState::IdleInteractionRuntimeBusy
        );
    }

    #[test]
    fn deep_profile_window_is_bounded_and_reverts() {
        let m = ActivityManager::new(0);
        m.note_interaction(InteractionKind::Click, 1_000);
        let until = 5_000;
        let (snap, _) = m.poll(2_000, MeasurementProfile::Deep, true, until);
        assert_eq!(snap.effective_profile, MeasurementProfile::Deep);
        assert_eq!(snap.reason, "deep_window_active");
        // After the window expires it reverts to Active (interaction still
        // active at 4_000? no: at 6_000 interaction is idle -> Baseline).
        let (snap, _) = m.poll(6_000, MeasurementProfile::Deep, true, until);
        assert_ne!(snap.effective_profile, MeasurementProfile::Deep);
        assert_eq!(snap.reason, "deep_window_expired");
    }

    #[test]
    fn baseline_profile_filters_hot_kinds_but_keeps_errors_and_transitions() {
        assert!(!MeasurementProfile::Baseline.accepts(EventKind::FrameStage));
        assert!(!MeasurementProfile::Baseline.accepts(EventKind::Span));
        assert!(MeasurementProfile::Baseline.accepts(EventKind::Error));
        assert!(MeasurementProfile::Baseline.accepts(EventKind::StateTransition));
        assert!(MeasurementProfile::Baseline.accepts(EventKind::UserInteraction));
        assert!(MeasurementProfile::Active.accepts(EventKind::FrameStage));
        assert!(MeasurementProfile::Deep.accepts(EventKind::FrameStage));
    }

    #[test]
    fn runtime_is_not_busy_before_any_work_is_noted() {
        // Session started in the first milliseconds of process life: the
        // unset last_work timestamp (0) must not read as "work 0 ms ago".
        let m = ActivityManager::new(0);
        let (snap, _) = m.poll(60, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.runtime, RuntimeState::Idle);
        assert_eq!(snap.measurement_state, MeasurementState::ActiveInteraction);
        // Real runtime activity still keeps runtime busy for the hold window,
        // including when the timestamp itself is `0` (first ms of process).
        m.note_runtime_activity(0);
        let (snap, _) = m.poll(100, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.runtime, RuntimeState::Busy);
        assert_eq!(snap.measurement_state, MeasurementState::ActiveInteraction);
        // Past the interaction hysteresis window the state is idle-interaction
        // with runtime still busy.
        m.note_runtime_activity(2_000);
        let (snap, _) = m.poll(2_100, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.runtime, RuntimeState::Busy);
        assert_eq!(snap.measurement_state, MeasurementState::IdleInteractionRuntimeBusy);
        // Past the hold window without further work -> genuine idle.
        let (snap, _) = m.poll(2_500, MeasurementProfile::Active, true, 0);
        assert_eq!(snap.runtime, RuntimeState::Idle);
        assert_eq!(snap.measurement_state, MeasurementState::GenuineIdle);
    }
}
