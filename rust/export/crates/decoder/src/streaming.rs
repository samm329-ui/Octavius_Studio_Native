//! Persistent streaming video decode for continuous native preview playback.
//!
//! The per-frame path (`VideoProvider::decode_frame_sync_with_timeout`) spawns
//! a fresh `ffmpeg -ss … -frames:v 1` child per cache miss (~58 ms mean at the
//! measured fixture). This provider instead opens ONE ffmpeg child emitting a
//! continuous rawvideo pipe and serves sequential `get_frame` calls from it,
//! restarting the child only on large seeks. It implements the same
//! `FrameProvider` contract, so it is a drop-in `Arc<dyn FrameProvider>`;
//! `VideoProvider` is retained as the random-access fallback (and as the
//! pixel-correctness oracle in tests).
//!
//! Design constraints (reviewed):
//!
//! ## Decoder selection policy (measured 2026-11-17, RTX 1650 box, 720p H.264)
//!
//! Preview streaming children decode in **software** (`-threads 0`), always.
//! Measured: building an NVDEC session per spawned child cost 300 ms–1.5 s
//! (`prime_us` up to 1,524,785 µs on a seek), while software decode of one
//! 720×1280 frame costs ~10–15 ms across the worker threads — 20× cheaper
//! per restart, and same-bytes-identical to the single-frame oracle path.
//! This is why `optimal_hwaccel()` is deliberately NOT called from the
//! streaming spawn, and why the streaming path does not probe hardware at
//! all (no NVDEC session is ever built on this path).
//!
//! The single-frame random-access fallback (`VideoProvider`) still tries
//! hardware first (`optimal_hwaccel()`, cached once per process) and falls
//! back to software: it is the rare path, it is the pixel-correctness oracle
//! in tests (hardware decoders do not guarantee identical bytes), and the
//! session cost is paid only when a stream falls back. `OCTAVIUS_NO_HWACCEL=1`
//! forces software everywhere.
//!
//! Deliberately NOT done: an in-process libav demuxer to eliminate streaming
//! child restarts for far seeks. Without a command channel the CLI ffmpeg
//! model cannot reposition a live child, so far/backward seeks must respawn;
//! the restart cost is now dominated by software decode + pipe setup
//! (10–70 ms), not by hardware session init. A libav rewrite is a separate
//! architectural project and is not justified by the current measurements on
//! this machine (streaming is the correct default; NVDEC never wins here).
//!
//! Policy inputs to revisit this choice (in order of measured relevance):
//! codec support of the installed ffmpeg build, source dimensions (4K+ can
//! flip the decode-cost side of the ledger), frame rate, availability of
//! hardware decode for THAT codec, decoder session init cost, number of
//! active streams, sustained throughput, and memory pressure. Re-measure
//! before changing anything.
//!
//! * Prefetch is deliberately shallow (`PREFETCH_CAP` frames): the preview
//!   renderer decides which frame it wants, so a deep buffer would decode
//!   frames a scrub discards. The reader parks on backpressure instead of
//!   dropping, so pause/resume always finds the resume frame buffered.
//! * Decode failures are NEVER fabricated into gray frames here. A dead or
//!   stalled stream is killed and the request is retried through the proven
//!   single-frame path; only if that also fails does `get_frame` return `Err`
//!   (the renderer then reports the clip skipped — an honest signal).
//! * No `unsafe`. Pipes use the same drain-thread discipline as
//!   `run_ffmpeg_bounded`, and child teardown reuses `kill_child_tree`
//!   (`taskkill /PID /T /F` on Windows).

pub(crate) mod lag;
pub mod canonical;
pub mod process;
mod pts;
pub mod provider;
pub mod tail;
pub mod types;
pub mod windows;

#[cfg(test)]
mod tests;

pub use types::*;
