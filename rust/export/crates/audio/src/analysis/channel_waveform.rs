//! Source-frame based, mergeable waveform statistics.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelPeakBucket {
    pub min: f32,
    pub max: f32,
    pub sum_squares: f64,
    pub sample_frames: u64,
}

impl ChannelPeakBucket {
    fn empty() -> Self {
        Self {
            min: 0.0,
            max: 0.0,
            sum_squares: 0.0,
            sample_frames: 0,
        }
    }

    fn push(&mut self, sample: f32) {
        if self.sample_frames == 0 {
            self.min = sample;
            self.max = sample;
        } else {
            self.min = self.min.min(sample);
            self.max = self.max.max(sample);
        }
        self.sum_squares += f64::from(sample).powi(2);
        self.sample_frames += 1;
    }

    pub fn merge(self, other: Self) -> Self {
        if self.sample_frames == 0 {
            return other;
        }
        if other.sample_frames == 0 {
            return self;
        }
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
            sum_squares: self.sum_squares + other.sum_squares,
            sample_frames: self.sample_frames + other.sample_frames,
        }
    }

    pub fn rms(self) -> f32 {
        if self.sample_frames == 0 {
            0.0
        } else {
            (self.sum_squares / self.sample_frames as f64).sqrt() as f32
        }
    }
}

/// Each bucket contains one statistic per channel. All channels share frame bounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelWaveformLevel {
    pub source_start_frame: u64,
    pub sample_rate: u32,
    pub frames_per_bucket: u64,
    pub channels: usize,
    pub buckets: Vec<Vec<ChannelPeakBucket>>,
}

/// Accumulates adjacent interleaved PCM chunks without resetting bucket boundaries.
pub struct ChannelWaveformBuilder {
    level: ChannelWaveformLevel,
    pending: Vec<ChannelPeakBucket>,
}

impl ChannelWaveformBuilder {
    pub fn new(start: u64, rate: u32, channels: usize, frames_per_bucket: u64) -> Self {
        assert!(rate > 0 && channels > 0 && frames_per_bucket > 0);
        Self {
            level: ChannelWaveformLevel {
                source_start_frame: start,
                sample_rate: rate,
                frames_per_bucket,
                channels,
                buckets: Vec::new(),
            },
            pending: vec![ChannelPeakBucket::empty(); channels],
        }
    }

    pub fn push_interleaved(&mut self, samples: &[f32]) -> Result<(), &'static str> {
        if samples.len() % self.level.channels != 0 {
            return Err("incomplete interleaved sample frame");
        }
        if samples.iter().any(|sample| !sample.is_finite()) {
            return Err("non-finite PCM sample");
        }
        for frame in samples.chunks_exact(self.level.channels) {
            for (bucket, &sample) in self.pending.iter_mut().zip(frame) {
                bucket.push(sample);
            }
            if self.pending[0].sample_frames == self.level.frames_per_bucket {
                self.level.buckets.push(std::mem::replace(
                    &mut self.pending,
                    vec![ChannelPeakBucket::empty(); self.level.channels],
                ));
            }
        }
        Ok(())
    }

    pub fn finish(mut self) -> ChannelWaveformLevel {
        if self.pending[0].sample_frames > 0 {
            self.level.buckets.push(self.pending);
        }
        self.level
    }
}

impl ChannelWaveformLevel {
    /// Return whole source-grid buckets covering the requested relative range.
    /// The returned source start and frame counts describe the outward alignment.
    pub fn view(&self, start: u64, end: u64, requested: usize) -> Self {
        let requested = requested.max(1);
        let base = self.frames_per_bucket.max(1);
        let mut width = base;
        while end.saturating_sub(start).div_ceil(width) > requested as u64 {
            let Some(next) = width.checked_mul(2) else {
                break;
            };
            width = next;
        }
        let first = ((start / width) * (width / base)).min(self.buckets.len() as u64) as usize;
        let last = (end.div_ceil(width) * (width / base)).min(self.buckets.len() as u64) as usize;
        let mut level = Self {
            source_start_frame: self.source_start_frame.saturating_add(first as u64 * base),
            sample_rate: self.sample_rate,
            frames_per_bucket: base,
            channels: self.channels,
            buckets: self.buckets[first..last.max(first)].to_vec(),
        };
        while level.frames_per_bucket < width {
            level = level.coarsen();
        }
        level
    }

    /// Compatibility envelope for consumers that draw one combined lane.
    pub fn combined(&self) -> super::waveform::WaveformLevel {
        let buckets = self
            .buckets
            .iter()
            .map(|channels| {
                let min = channels.iter().map(|b| b.min).reduce(f32::min).unwrap_or(0.0);
                let max = channels.iter().map(|b| b.max).reduce(f32::max).unwrap_or(0.0);
                let energy: f64 = channels.iter().map(|b| b.sum_squares).sum();
                let count: u64 = channels.iter().map(|b| b.sample_frames).sum();
                super::waveform::PeakBucket {
                    min,
                    max,
                    peak: min.abs().max(max.abs()),
                    rms: if count == 0 {
                        0.0
                    } else {
                        (energy / count as f64).sqrt() as f32
                    },
                }
            })
            .collect::<Vec<_>>();
        let frames = self
            .buckets
            .iter()
            .map(|b| b.first().map_or(0, |v| v.sample_frames))
            .sum::<u64>();
        super::waveform::WaveformLevel {
            bucket_count: buckets.len(),
            frames_per_bucket: self.frames_per_bucket as usize,
            frames: frames as usize,
            buckets,
        }
    }

    /// Merge adjacent buckets, preserving energy and the short final bucket.
    pub fn coarsen(&self) -> Self {
        let buckets = self
            .buckets
            .chunks(2)
            .map(|pair| {
                if pair.len() == 1 {
                    return pair[0].clone();
                }
                pair[0]
                    .iter()
                    .zip(&pair[1])
                    .map(|(&a, &b)| a.merge(b))
                    .collect()
            })
            .collect();
        Self {
            source_start_frame: self.source_start_frame,
            sample_rate: self.sample_rate,
            frames_per_bucket: self.frames_per_bucket.saturating_mul(2),
            channels: self.channels,
            buckets,
        }
    }
}

/// AAC can synthesize perceptual noise from decoder history. A fresh seek
/// can therefore produce different peaks from a continuous decode. For AAC
/// waveform analysis use the existing FFmpeg range backend, which produced
/// identical source-frame samples in the seek/continuous qualification.
/// PCM and other formats retain the normal in-process-first policy.
fn aac_waveform_stream(path: &std::path::Path, ordinal: Option<usize>) -> Option<usize> {
    use symphonia::core::{formats::FormatOptions, io::MediaSourceStream,
        meta::MetadataOptions, probe::Hint, codecs::CODEC_TYPE_AAC};
    let file = std::fs::File::open(path).ok()?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) { hint.with_extension(ext); }
    let probed = symphonia::default::get_probe()
        .format(&hint, stream, &FormatOptions::default(), &MetadataOptions::default()).ok()?;
    let tracks = probed.format.tracks();
    let selected = match ordinal {
        Some(index) => tracks.iter().filter(|t| crate::is_audio_track(t)).nth(index)?,
        None => crate::select_audio_track(tracks, probed.format.default_track().map(|t| t.id))?,
    };
    if selected.codec_params.codec != CODEC_TYPE_AAC { return None; }
    tracks.iter().filter(|t| crate::is_audio_track(t)).position(|t| t.id == selected.id)
}

/// Decode independently of playback, preserving source-frame coordinates across
/// bounded reads. Each invocation owns its decoder requests and cancellation.
pub fn decode_range_to_channel_waveform(
    path: &std::path::Path,
    start_sec: f64,
    end_sec: f64,
    buckets_per_sec: usize,
    cancel: &dyn Fn() -> bool,
) -> anyhow::Result<ChannelWaveformLevel> {
    decode_range_to_channel_waveform_on_stream(path, start_sec, end_sec, buckets_per_sec, None, cancel)
}

/// Analyze the same audio-stream ordinal selected by the clip's playback path.
pub fn decode_range_to_channel_waveform_on_stream(
    path: &std::path::Path,
    start_sec: f64,
    end_sec: f64,
    buckets_per_sec: usize,
    audio_stream: Option<usize>,
    cancel: &dyn Fn() -> bool,
) -> anyhow::Result<ChannelWaveformLevel> {
    anyhow::ensure!(
        start_sec.is_finite() && end_sec.is_finite() && start_sec >= 0.0 && end_sec > start_sec,
        "invalid waveform range"
    );
    let mixer = crate::AudioMixer::new(48_000, 2);
    let aac_stream = aac_waveform_stream(path, audio_stream);
    let mut builder: Option<ChannelWaveformBuilder> = None;
    let mut cursor = start_sec;
    let mut geometry: Option<(u32, usize)> = None;
    let mut processed_frames = 0_u64;
    // Bound both a single decode and the total number of requests.
    for _ in 0..4096 {
        anyhow::ensure!(!cancel(), "waveform analysis cancelled");
        if cursor >= end_sec {
            break;
        }
        let end = (cursor + 32.0).min(end_sec);
        let (decoded, actual_ms) = if let Some(stream) = aac_stream {
            match mixer.decode_audio_range_selected(
                path, cursor * 1000.0, Some(end * 1000.0),
                crate::AudioDecoderPolicy::FfmpegOnly, Some(stream), cancel,
            ) {
                Ok((audio, start, _)) => (audio, start),
                Err(error) => {
                    anyhow::ensure!(!cancel(), "waveform analysis cancelled");
                    tracing::warn!(%error, "AAC waveform fallback to in-process decoder; seek peaks may vary");
                    let (audio, start, _) = mixer.decode_audio_range_selected(
                        path, cursor * 1000.0, Some(end * 1000.0),
                        crate::AudioDecoderPolicy::Auto, audio_stream, cancel,
                    )?;
                    (audio, start)
                }
            }
        } else {
            let (audio, start, _) = mixer.decode_audio_range_selected(
                path, cursor * 1000.0, Some(end * 1000.0),
                crate::AudioDecoderPolicy::Auto, audio_stream, cancel,
            )?;
            (audio, start)
        };
        let rate = decoded.sample_rate;
        let channels = decoded.channels as usize;
        anyhow::ensure!(rate > 0 && channels > 0, "invalid decoded audio geometry");
        if let Some(g) = geometry {
            anyhow::ensure!(
                g == (rate, channels),
                "audio geometry changed during analysis"
            );
        } else {
            geometry = Some((rate, channels));
            builder = Some(ChannelWaveformBuilder::new(
                (start_sec * f64::from(rate)).round() as u64,
                rate,
                channels,
                (f64::from(rate) / buckets_per_sec.max(1) as f64)
                    .round()
                    .max(1.0) as u64,
            ));
        }
        let actual = (actual_ms / 1000.0 * f64::from(rate)).round() as i64;
        let wanted = (cursor * f64::from(rate)).round() as i64;
        let end_frame = (end * f64::from(rate)).round() as i64;
        anyhow::ensure!(actual <= wanted, "decoder skipped requested source frames");
        let lead = (wanted - actual) as usize;
        let available = decoded.samples.len() / channels;
        if lead >= available {
            break;
        }
        let take = ((end_frame - wanted).max(0) as usize).min(available - lead);
        if take == 0 {
            break;
        }
        let width = (f64::from(rate) / buckets_per_sec.max(1) as f64)
            .round()
            .max(1.0) as u64;
        let next_frames = processed_frames.saturating_add(take as u64);
        let bytes_per_bucket = std::mem::size_of::<Vec<ChannelPeakBucket>>()
            .saturating_add(channels.saturating_mul(std::mem::size_of::<ChannelPeakBucket>()))
            .saturating_add(std::mem::size_of::<super::waveform::PeakBucket>());
        anyhow::ensure!(
            next_frames
                .div_ceil(width)
                .saturating_mul(bytes_per_bucket as u64)
                <= 32 * 1024 * 1024,
            "waveform chunk exceeds analysis memory budget"
        );
        builder
            .as_mut()
            .unwrap()
            .push_interleaved(&decoded.samples[lead * channels..(lead + take) * channels])
            .map_err(anyhow::Error::msg)?;
        processed_frames = next_frames;
        cursor = (wanted as f64 + take as f64) / f64::from(rate);
        if wanted + (take as i64) < end_frame {
            break;
        }
        if (cursor - end_sec).abs() < 0.5 / f64::from(rate) {
            break;
        }
    }
    anyhow::ensure!(!cancel(), "waveform analysis cancelled");
    let level = builder
        .ok_or_else(|| anyhow::anyhow!("waveform decode produced no audio"))?
        .finish();
    anyhow::ensure!(
        !level.buckets.is_empty(),
        "waveform decode produced no frames"
    );
    Ok(level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_chunks_and_uneven_merge_preserve_energy() {
        let mut builder = ChannelWaveformBuilder::new(123, 48_000, 2, 2);
        builder.push_interleaved(&[1.0, 0.0]).unwrap();
        builder.push_interleaved(&[-1.0, 0.5, 0.0, -0.5]).unwrap();
        let fine = builder.finish();
        assert_eq!(fine.buckets.len(), 2);
        assert_eq!(fine.buckets[1][0].sample_frames, 1);
        let coarse = fine.coarsen();
        assert_eq!(coarse.source_start_frame, 123);
        assert_eq!(coarse.buckets[0][0].sum_squares, 2.0);
        assert_eq!(coarse.buckets[0][0].sample_frames, 3);
        assert_eq!(coarse.buckets[0][1].sum_squares, 0.5);
        assert!((coarse.buckets[0][1].rms() - (0.5_f32 / 3.0).sqrt()).abs() < 1e-6);
        assert_eq!(coarse.buckets[0][0].min, -1.0);
        assert_eq!(coarse.buckets[0][1].max, 0.5);
    }

    #[test]
    fn rejects_invalid_input_without_mutating_builder() {
        let mut builder = ChannelWaveformBuilder::new(0, 44_100, 2, 4);
        assert!(builder.push_interleaved(&[1.0]).is_err());
        assert!(builder.push_interleaved(&[f32::NAN, 0.0]).is_err());
        assert!(builder.finish().buckets.is_empty());
    }
}
