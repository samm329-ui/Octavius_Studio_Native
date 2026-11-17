//! Detection: clipping regions and silence regions.
//!
//! Both detectors reproduce the browser module's (`audio/measure/analyze.ts`)
//! definitions exactly, because the timeline markers and the auto-cut panel were
//! tuned against them:
//!
//! - **clipping** — a run of frames where ANY channel is at or above the
//!   threshold (`-0.3 dBFS` by default) lasting at least `min_duration_sec`
//!   (3 ms default);
//! - **silence** — runs of 10 ms RMS windows (all channels pooled) below the
//!   threshold (`-45 dBFS` default) lasting at least `min_duration_ms`
//!   (500 ms default), reporting the mean window level of the run.
//!
//! Region lists are capped (`MAX_REGIONS`) so a pathological file cannot
//! return a multi-megabyte payload; `truncated` says whether that happened.

use serde::{Deserialize, Serialize};

/// One detected region on the timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Region {
    pub start_sec: f64,
    pub end_sec: f64,
    pub duration_sec: f64,
    /// Loudest sample (clipping) / mean window level (silence), in dBFS.
    pub level_db: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectionReport {
    pub clipping: Vec<Region>,
    pub silence: Vec<Region>,
    /// True when a region list hit the cap and was cut short.
    pub truncated: bool,
}

pub const MAX_REGIONS: usize = 4096;

fn db(x: f64) -> f64 {
    if x > 0.0 {
        20.0 * x.log10()
    } else {
        f64::NEG_INFINITY
    }
}

fn linear(threshold_db: f64) -> f64 {
    10f64.powf(threshold_db / 20.0)
}

/// Frames where any channel reaches `threshold_db`.
pub fn clipping_regions(
    channels: &[Vec<f32>],
    frames: usize,
    sample_rate: u32,
    threshold_db: f64,
    min_duration_sec: f64,
) -> Vec<Region> {
    let sr = sample_rate.max(1) as f64;
    let threshold = linear(threshold_db) as f32;
    let mut out = Vec::new();
    let mut run_start: Option<usize> = None;
    let mut run_peak = 0.0f32;

    let flush = |start: usize, end: usize, peak: f32, out: &mut Vec<Region>| {
        let duration = (end - start) as f64 / sr;
        if duration >= min_duration_sec && end > start {
            out.push(Region {
                start_sec: start as f64 / sr,
                end_sec: end as f64 / sr,
                duration_sec: duration,
                level_db: db(peak as f64),
            });
        }
    };

    for i in 0..frames {
        let mut hot = false;
        let mut local_peak = 0.0f32;
        for ch in channels {
            if let Some(&s) = ch.get(i) {
                let a = s.abs();
                if a > local_peak {
                    local_peak = a;
                }
                if a >= threshold {
                    hot = true;
                }
            }
        }
        match (hot, run_start) {
            (true, None) => {
                run_start = Some(i);
                run_peak = local_peak;
            }
            (true, Some(_)) => run_peak = run_peak.max(local_peak),
            (false, Some(start)) => {
                flush(start, i, run_peak, &mut out);
                run_start = None;
                run_peak = 0.0;
            }
            (false, None) => {}
        }
    }
    if let Some(start) = run_start {
        flush(start, frames, run_peak, &mut out);
    }
    out
}

/// Runs of 10 ms RMS windows below `threshold_db`.
pub fn silence_regions(
    channels: &[Vec<f32>],
    frames: usize,
    sample_rate: u32,
    threshold_db: f64,
    min_duration_ms: f64,
) -> Vec<Region> {
    let sr = sample_rate.max(1) as f64;
    let threshold = linear(threshold_db) as f64;
    let win = ((sr * 0.01) as usize).max(64);
    let chans = channels.len().max(1);
    if frames < win {
        return Vec::new();
    }
    let windows = (frames - win) / win + 1;
    let mut levels = Vec::with_capacity(windows);
    let mut silent = Vec::with_capacity(windows);
    for w in 0..windows {
        let start = w * win;
        let mut sum_sq = 0.0f64;
        for ch in channels {
            for &s in ch.iter().take(start + win).skip(start) {
                sum_sq += (s as f64) * (s as f64);
            }
        }
        let rms = (sum_sq / (win * chans) as f64).sqrt();
        levels.push(db(rms));
        silent.push(rms < threshold);
    }

    let mut out = Vec::new();
    let mut run_start: Option<usize> = None;
    let flush = |start: usize, end: usize, levels: &[f64], out: &mut Vec<Region>| {
        let duration_ms = ((end - start) * win) as f64 * 1000.0 / sr;
        if duration_ms >= min_duration_ms && end > start {
            let mean = levels[start..end].iter().sum::<f64>() / (end - start) as f64;
            out.push(Region {
                start_sec: (start * win) as f64 / sr,
                end_sec: (end * win) as f64 / sr,
                duration_sec: duration_ms / 1000.0,
                level_db: mean,
            });
        }
    };
    for (w, &is_silent) in silent.iter().enumerate() {
        match (is_silent, run_start) {
            (true, None) => run_start = Some(w),
            (true, Some(_)) => {}
            (false, Some(start)) => {
                flush(start, w, &levels, &mut out);
                run_start = None;
            }
            (false, None) => {}
        }
    }
    if let Some(start) = run_start {
        flush(start, silent.len(), &levels, &mut out);
    }
    out
}

/// Both detectors, with the caps applied.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DetectOptions {
    pub clip_threshold_db: f64,
    pub clip_min_duration_sec: f64,
    pub silence_threshold_db: f64,
    pub silence_min_duration_ms: f64,
    pub max_regions: usize,
}

impl Default for DetectOptions {
    fn default() -> Self {
        Self {
            clip_threshold_db: -0.3,
            clip_min_duration_sec: 0.003,
            silence_threshold_db: -45.0,
            silence_min_duration_ms: 500.0,
            max_regions: MAX_REGIONS,
        }
    }
}

pub fn detect(
    channels: &[Vec<f32>],
    frames: usize,
    sample_rate: u32,
    opts: &DetectOptions,
) -> DetectionReport {
    let cap = opts.max_regions.max(1);
    let mut clipping = clipping_regions(
        channels,
        frames,
        sample_rate,
        opts.clip_threshold_db,
        opts.clip_min_duration_sec,
    );
    let mut silence = silence_regions(
        channels,
        frames,
        sample_rate,
        opts.silence_threshold_db,
        opts.silence_min_duration_ms,
    );
    let mut truncated = false;
    if clipping.len() > cap {
        clipping.truncate(cap);
        truncated = true;
    }
    if silence.len() > cap {
        silence.truncate(cap);
        truncated = true;
    }
    DetectionReport {
        clipping,
        silence,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48_000;

    fn sine(frames: usize, hz: f64, amp: f64) -> Vec<f32> {
        (0..frames)
            .map(|i| {
                let t = i as f64 / SR as f64;
                (2.0 * std::f64::consts::PI * hz * t).sin() as f32 * amp as f32
            })
            .collect()
    }

    #[test]
    fn a_full_scale_square_is_one_clipping_region() {
        let frames = 4800; // 100 ms
        let data: Vec<f32> = (0..frames)
            .map(|i| if (i / 10) % 2 == 0 { 1.0 } else { -1.0 })
            .collect();
        let regions = clipping_regions(&[data], frames, SR, -0.3, 0.003);
        assert_eq!(1, regions.len(), "{regions:?}");
        assert!((regions[0].start_sec - 0.0).abs() < 1e-9);
        assert!((regions[0].end_sec - 0.1).abs() < 1e-6);
        assert!((regions[0].level_db - 0.0).abs() < 1e-6);
    }

    #[test]
    fn a_quiet_tone_is_never_clipping() {
        let frames = 4800;
        let data = sine(frames, 1000.0, 0.5);
        assert!(clipping_regions(&[data], frames, SR, -0.3, 0.003).is_empty());
    }

    #[test]
    fn rms_derived_threshold_still_finds_hard_clipping() {
        // A 0.99 sine never reaches 0.995 (the -0.043 dBFS threshold itself)
        // but a clipped 1.4 sine is pinned at 1.0 for whole spans.
        let frames = 9600; // 200 ms
        let clean = sine(frames, 20.0, 0.99);
        let hot: Vec<f32> = sine(frames, 20.0, 1.4)
            .into_iter()
            .map(|s| s.clamp(-1.0, 1.0))
            .collect();
        assert!(clipping_regions(&[clean], frames, SR, -0.043, 0.003).is_empty());
        let found = clipping_regions(&[hot], frames, SR, -0.043, 0.003);
        assert!(!found.is_empty(), "hard-clipped sine must clip: {found:?}");
        let covered: f64 = found.iter().map(|r| r.duration_sec).sum();
        assert!(
            covered > 0.02,
            "the clipped spans must be more than a single window: {covered}"
        );
    }

    #[test]
    fn a_short_spike_below_the_minimum_duration_is_ignored() {
        let frames = 4800;
        let mut data = sine(frames, 440.0, 0.2);
        data[100] = 1.0; // single-frame spike = 1/48000 s < 3 ms
        assert!(
            clipping_regions(&[data], frames, SR, -0.3, 0.003).is_empty(),
            "a sub-millisecond spike must not create a region"
        );
    }

    #[test]
    fn clipping_on_either_channel_counts() {
        let frames = 480;
        let left = vec![0.0f32; frames];
        let mut right = vec![0.0f32; frames];
        for s in right.iter_mut().take(400).skip(100) {
            *s = 0.99;
        }
        let regions = clipping_regions(&[left, right], frames, SR, -0.3, 0.001);
        assert_eq!(1, regions.len());
        assert!((regions[0].duration_sec - 300.0 / SR as f64).abs() < 1e-6);
    }

    #[test]
    fn digital_silence_is_one_region_spanning_the_file() {
        let frames = SR as usize; // 1 s
        let regions = silence_regions(&[vec![0.0; frames]], frames, SR, -45.0, 500.0);
        assert_eq!(1, regions.len(), "{regions:?}");
        assert!((regions[0].start_sec - 0.0).abs() < 1e-9);
        assert!((regions[0].end_sec - 1.0).abs() < 0.03);
        assert!(regions[0].level_db.is_infinite());
    }

    #[test]
    fn adjacent_silence_windows_merge_into_one_region() {
        // 1.2 s of silence: the trailing partial window is dropped by the
        // window loop, exactly like the browser implementation.
        let frames = (SR as f64 * 1.2) as usize;
        let regions = silence_regions(&[vec![0.0; frames]], frames, SR, -45.0, 500.0);
        assert_eq!(1, regions.len());
    }

    #[test]
    fn a_loud_tone_between_silences_splits_the_regions() {
        let frames = SR as usize * 3;
        let mut data = vec![0.0f32; frames];
        for (i, s) in data
            .iter_mut()
            .enumerate()
            .take(SR as usize * 2)
            .skip(SR as usize)
        {
            let t = i as f64 / SR as f64;
            *s = (2.0 * std::f64::consts::PI * 1000.0 * t).sin() as f32 * 0.5;
        }
        let regions = silence_regions(&[data], frames, SR, -45.0, 500.0);
        assert_eq!(2, regions.len(), "{regions:?}");
        assert!(regions[0].end_sec <= 1.0 + 1e-6);
        assert!(regions[1].start_sec >= 2.0 - 1e-6);
    }

    #[test]
    fn a_silence_shorter_than_the_minimum_is_ignored() {
        let frames = SR as usize;
        let mut data = sine(frames, 440.0, 0.5);
        for s in data.iter_mut().take(6000) {
            *s = 0.0; // 125 ms of silence < 500 ms
        }
        assert!(silence_regions(&[data], frames, SR, -45.0, 500.0).is_empty());
    }

    #[test]
    fn sources_shorter_than_one_window_have_no_silence_regions() {
        let frames = 32;
        assert!(silence_regions(&[vec![0.0; frames]], frames, SR, -45.0, 1.0).is_empty());
    }

    #[test]
    fn region_lists_are_capped_and_flagged() {
        // 200-frame hot spans (4.2 ms > the 3 ms minimum) separated by cold
        // spans → many more regions than the cap allows.
        let mut data = vec![0.0f32; 20_000];
        for (i, s) in data.iter_mut().enumerate() {
            if (i / 200) % 2 == 0 {
                *s = 1.0;
            }
        }
        let opts = DetectOptions {
            max_regions: 5,
            ..DetectOptions::default()
        };
        let report = detect(&[data], 20_000, SR, &opts);
        assert!(report.truncated);
        assert_eq!(5, report.clipping.len());
    }

    #[test]
    fn empty_input_yields_nothing() {
        let report = detect(&[], 0, SR, &DetectOptions::default());
        assert!(report.clipping.is_empty() && report.silence.is_empty());
        assert!(!report.truncated);
    }
}
