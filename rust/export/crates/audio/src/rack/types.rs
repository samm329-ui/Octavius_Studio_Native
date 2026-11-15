pub use crate::automation::{EffectAutomation, ParamAutomation};

pub const BLOCK: usize = 128;

pub struct StereoBuf {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}

impl StereoBuf {
    pub fn len(&self) -> usize {
        self.l.len()
    }
    pub fn is_empty(&self) -> bool {
        self.l.is_empty()
    }
}

/// Absolute origin, in frames, of the buffer passed to [`Stage::process`].
///
/// This is the clip-local processed-PCM frame coordinate — the same value the
/// whole-clip renderer used when it derived `t_ms` from the buffer-local
/// offset. Block processing passes the running frame position so animated
/// automation reads the same times and FFT/STFT hop gates phase-align exactly
/// with a whole-buffer render. `Rack::process` passes 0 (whole-buffer).
///
/// Latency model (Stage E, integer frames only):
///
/// * `latency_samples` — *reported* latency: what the algorithm embodies
///   (diagnostics, `StreamStats`, seek-preroll planning). Integer sum over
///   stages; no float accumulation anywhere.
/// * `compensation_latency_samples` — how much the **direct/dominant path** is
///   shifted. Tail-only processors (reverb wet branch) report 0 here; true
///   lookahead processors (streaming limiter) report their lookahead; the
///   whole-buffer limiter self-compensates and reports 0.
/// * `LatencyKind` — algorithmic / lookahead / warm-up classification of the
///   reported latency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LatencyKind {
    None,
    /// Latency from buffering windows (FFT/STFT partition fill).
    Algorithmic,
    /// Latency from a lookahead (brickwall limiter, de-click, pitch shift).
    Lookahead,
    /// Latency from an internal ramp that must fill before steady state.
    WarmUp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LatencyInfo {
    pub frames: usize,
    pub kind: LatencyKind,
}

impl Default for LatencyInfo {
    fn default() -> Self {
        Self {
            frames: 0,
            kind: LatencyKind::None,
        }
    }
}

pub trait Stage: Send + Sync {
    fn process(
        &mut self,
        buf: &mut StereoBuf,
        sr: f64,
        auto: &EffectAutomation,
        origin_frames: u64,
    );
    fn latency_samples(&self, _sr: f64) -> usize {
        0
    }
    fn tail_seconds(&self, _auto: &EffectAutomation) -> f64 {
        0.0
    }
    /// Reported latency, classified. Default derives from `latency_samples`.
    fn latency_info(&self, sr: f64) -> LatencyInfo {
        let frames = self.latency_samples(sr);
        LatencyInfo {
            frames,
            kind: if frames == 0 {
                LatencyKind::None
            } else {
                LatencyKind::Algorithmic
            },
        }
    }
    /// How much this stage shifts the direct path, in integer frames. Drives
    /// latency-compensation (ALC) at the session mixer. Defaults to 0 (most
    /// stages are direct-path transparent).
    fn compensation_latency_samples(&self, _sr: f64) -> usize {
        0
    }
    /// Preroll history this stage needs to reconstruct deterministically at a
    /// seek destination (frames of the *dry* source fed before the
    /// destination, discarded from output). 0 = stateless or fast-decaying.
    fn preroll_frames(&self, _auto: &EffectAutomation, _sr: f64) -> u64 {
        0
    }
    /// When true, the stage's state cannot be reconstructed from a bounded
    /// window (e.g. an incremental phase accumulator whose rate lane is
    /// animated) — the worker must preroll from frame 0 for the clip.
    fn rebuild_from_zero_on_seek(&self, _auto: &EffectAutomation) -> bool {
        false
    }
    /// Live gain-reduction telemetry in dB (negative), when the stage is a
    /// true gain-reduction stage. `None` for stages that don't reduce gain.
    /// Read by the rack after each block to feed GR meters; never used for DSP.
    fn gr_db(&self) -> Option<f32> {
        None
    }
}

// ─── JSON param helpers ─────────────────────────────────────────────────────

pub fn pj(params: &std::collections::HashMap<String, serde_json::Value>, k: &str, fb: f64) -> f64 {
    params.get(k).and_then(|v| v.as_f64()).unwrap_or(fb)
}
pub fn pb(
    params: &std::collections::HashMap<String, serde_json::Value>,
    k: &str,
    fb: bool,
) -> bool {
    params.get(k).and_then(|v| v.as_bool()).unwrap_or(fb)
}
pub fn ps(
    params: &std::collections::HashMap<String, serde_json::Value>,
    k: &str,
    fb: &str,
) -> String {
    params
        .get(k)
        .and_then(|v| v.as_str())
        .unwrap_or(fb)
        .to_string()
}

/// Automation-aware read: animated params read the lane; static params read
/// the JSON directly so runtime-injected values (`__measuredPeakDb`, …) are
/// honored (mirrors the TS `__`-prefixed measurement contract).
pub fn val(
    params: &std::collections::HashMap<String, serde_json::Value>,
    auto: &EffectAutomation,
    k: &str,
    t_ms: f64,
    fb: f64,
) -> f64 {
    if auto.is_animated(k) {
        auto.value(k, t_ms, fb)
    } else {
        pj(params, k, fb)
    }
}

// ─── 5.1 Gain ───────────────────────────────────────────────────────────────


