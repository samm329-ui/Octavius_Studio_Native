//! N5 scene + player evaluation bridge.
//!
//! TS sources (frozen, behavioral spec):
//! - `player/player.tsx` — `DEFAULT_DURATION`, `computedDuration`,
//!   `safeFps`/`safeWidth`/`safeHeight` fallbacks, `isPlaying`/`playheadTime`
//!   subscription, background from root sequence.
//! - `player/live-playhead.ts` — live ref + ~10Hz store throttle; native keeps
//!   the same split: the transport clock is authoritative per-frame, the
//!   engine `SET_PLAYHEAD` write is the UI projection path.
//! - `player/media-playhead.ts` — media-authoritative playhead with scalar
//!   rate inversion (`chosenFrom + sourceMs / effectiveRate`, floored at
//!   `0.0625`); keyframed speed inversion is live via `source_time.rs`
//!   (structured integrator, honors handles/presets since 2026-11-13).
//! - `player/filter-active-clips.ts` — active window
//!   `[display.from - eps, display.to + hold + eps)`, `BOUNDARY_EPSILON_MS =
//!   0.5`, IN/OUT edge windows, canonical BETWEEN overlap.
//! - `render/shared/evaluation-input.ts` (`LiveEvaluationInput`) — fps `??
//!   30`, canvas `?? 1920x1080`, background + globalGrading pass-through,
//!   active clips `from <= t < to` sorted by `display.from`, duration `seq
//!   ?? 0`, track order sorted by `order`, transitions + keyframesByClip +
//!   fonts pass-through.
//! - `engine/selectors.ts` — `selectDuration` (`seq?.duration ?? 10000`),
//!   `selectFps` (`?? 30`), `selectNaturalEndMs` (rounded max `display.to`,
//!   `0` when empty).
//! - `engine/engine-core.ts` — `clampPlayheadToContent` (reused from
//!   `octavius_core::reducer`, never duplicated here).
//! - `scene/preview-transport.tsx` + `engine/capability-map.ts` — STOP =
//!   `setPlaying(false) + setPlayhead(0) + seekPlayer(0)`; scrub/seek pauses.
//!
//! Frame evaluation itself stays in `ner-evaluation`; frame pixels stay in
//! `ner-renderer` (reused, never forked). This module owns the live-project
//! → `ProjectState` bridge, the evaluation context N6/N7 consume, transport
//! clock semantics, and the monitor render entry point.
//!
//! TTR: not applicable — modules above are React/Remotion components, cross-
//! module imports, or store-coupled logic (see cycle-13 checkpoint for the
//! recorded `tr.cmd` failures). Ports below are minimal semantic adaptations.
//!
//! Deliberate boundaries (owning nodes):
//! - keyframe tracks → live (`projection.rs` forwards them via
//!   `canonical_keyframe_tracks` into the native `ProjectState`; scalar
//!   `playbackRate`/`timeRemap` inversion is live, mirroring media-playhead).
//! - fonts pass through as metadata only (glyph raster stays N8).
//! - `ClipType::Transition` clips are skipped: the TS export contract
//!   (`render/export/types.ts`) has no `"transition"` clip type and the TS
//!   composition renders no layer for them either.
//! - media decode/probe stays N12: clips whose provider is absent render as
//!   transparent (ner `NO_PROVIDER` skip), never as fake pixels.

pub mod context;
pub mod projection;
pub mod rendering;
pub mod warming;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod matte_preview_tests;

pub use context::*;
pub use projection::*;
pub use rendering::*;
pub use warming::*;

/// Re-exported so the still path can name drained fetch failures without a
/// direct `ner-renderer` dependency.
pub use ner_renderer::{FrameFetchFailure, FrameFetchFailureReason, SharedGpuDevice};
