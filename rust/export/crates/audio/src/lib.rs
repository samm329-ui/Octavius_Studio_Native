pub mod analysis;
pub mod automation;
pub mod dsp;
pub mod probe;
#[cfg(test)]
mod probe_tests;
pub mod rack;
pub mod range_effects;

use anyhow::{Context, Result};
use ner_protocol::snapshot::ExportSnapshot;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};
use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use tracing::{debug, info, warn};

// ─── Decoded Audio Cache (Phase 4: 128 MB LRU budget for 8 GB baseline) ──────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedCacheStats {
    pub hits: usize,
    pub misses: usize,
    pub entries: usize,
    pub bytes: usize,
}

static CACHE_HITS: AtomicUsize = AtomicUsize::new(0);
static CACHE_MISSES: AtomicUsize = AtomicUsize::new(0);

struct DecodedCacheEntry {
    fingerprint: (SystemTime, u64),
    data: Arc<DecodedAudioData>,
    byte_size: usize,
    last_access: Instant,
}

static DECODED_AUDIO_CACHE: std::sync::LazyLock<Mutex<HashMap<PathBuf, DecodedCacheEntry>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

const MAX_CACHE_BYTES: usize = 128 * 1024 * 1024; // 128 MB

pub fn decoded_cache_stats() -> DecodedCacheStats {
    let hits = CACHE_HITS.load(Ordering::Relaxed);
    let misses = CACHE_MISSES.load(Ordering::Relaxed);
    let (entries, bytes) = if let Ok(guard) = DECODED_AUDIO_CACHE.lock() {
        let count = guard.len();
        let total_b = guard.values().map(|e| e.byte_size).sum();
        (count, total_b)
    } else {
        (0, 0)
    };
    DecodedCacheStats {
        hits,
        misses,
        entries,
        bytes,
    }
}

pub fn clear_decoded_cache() {
    if let Ok(mut guard) = DECODED_AUDIO_CACHE.lock() {
        guard.clear();
    }
    CACHE_HITS.store(0, Ordering::Relaxed);
    CACHE_MISSES.store(0, Ordering::Relaxed);
}

/// Mixed audio output with PCM samples.
#[derive(Debug, Clone)]
pub struct MixedAudio {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
    pub duration_secs: f64,
}

/// Audio mixer that decodes, resamples, and mixes audio tracks.
pub struct AudioMixer {
    target_sample_rate: u32,
    target_channels: u16,
}

impl AudioMixer {
    pub fn new(target_sample_rate: u32, target_channels: u16) -> Self {
        Self {
            target_sample_rate,
            target_channels,
        }
    }

    /// Render all audio from the snapshot into a single mixed output.
    pub fn render_audio(&self, snapshot: &ExportSnapshot, assets_dir: &Path) -> Result<MixedAudio> {
        // The mix is a WHOLE-TIMELINE render: the cost scales with project
        // length, so it is the number that decides whether "press play" can
        // be instantaneous. It is measured here, at the one place that knows
        // the whole cost.
        let mix_started = std::time::Instant::now();
        let mut all_l: Vec<f32> = Vec::new();
        let mut all_r: Vec<f32> = Vec::new();
        let mut max_duration_secs: f64 = 0.0;
        let mut tail_seconds: f64 = 0.0;
        let any_solo = snapshot.tracks.iter().any(|t| t.solo);
        // Per-track accumulation buffers (the track-chain scope boundary).
        let mut per_track: std::collections::HashMap<String, (Vec<f32>, Vec<f32>)> =
            std::collections::HashMap::new();

        for clip in &snapshot.clips {
            // Video clips contribute their EMBEDDED audio: that is the only
            // sound a screen recording has, and the preview plays it too.
            // When the user extracts audio from a video, the video's volume
            // becomes 0 and the extracted companion audio clip carries the
            // sound — so the video's own contribution is silence here, not a
            // duplicate. Pictures and procedural clips have no audio.
            let is_video = clip.clip_type == "video";
            if clip.clip_type != "audio" && !is_video {
                continue;
            }

            // Muted tracks never mix; soloed isolation never mixes silent
            // tracks. Mute always wins over solo.
            let track_state = snapshot
                .tracks
                .iter()
                .find(|t| t.id == clip.track_id)
                .map(|t| (t.muted, t.solo))
                .unwrap_or((false, false));
            if track_state.0 {
                continue;
            }
            if any_solo && !track_state.1 {
                continue;
            }

            if let Some(src) = clip.details.get("src") {
                if let Some(src_str) = src.as_str() {
                    // One shared interpretation with the video providers
                    // (`ner_decoder::resolve_media_path`): `nativePath` first,
                    // then asset-protocol URLs, content hashes, file URLs and
                    // paths. Joining an asset URL against the assets dir (the
                    // old behavior) produced garbage that mixed as silence.
                    let native = clip
                        .details
                        .get("nativePath")
                        .or_else(|| clip.details.get("native_path"))
                        .and_then(|v| v.as_str());
                    let Some(asset_path) =
                        ner_decoder::resolve_media_path(src_str, native, assets_dir)
                    else {
                        if is_video {
                            debug!("Video has no resolvable audio source: {src_str}");
                        } else {
                            warn!("Audio asset not found: {src_str}");
                        }
                        continue;
                    };

                    match self.decode_audio_file(&asset_path) {
                        Ok(decoded) => {
                            debug!(
                                "Decoded audio: {} ({} Hz, {} ch, {:.2}s)",
                                src_str,
                                decoded.sample_rate,
                                decoded.channels,
                                decoded.duration_secs
                            );

                            let samples = decoded.samples.clone();
                            let channels = decoded.channels.max(1);

                            // 1. Resample to target rate first (rack math is sr-agnostic but timing is not).
                            let samples = if decoded.sample_rate != self.target_sample_rate {
                                self.resample(&samples, decoded.sample_rate, channels)?
                            } else {
                                samples
                            };

                            // 2. Trim offset BEFORE rate manipulation (source-time domain).
                            let trim_offset_secs = (clip.trim.from.max(0.0)) / 1000.0;
                            let trim_samples = (trim_offset_secs * self.target_sample_rate as f64)
                                as usize
                                * channels as usize;
                            let trimmed: Vec<f32> = if trim_samples < samples.len() {
                                samples[trim_samples..].to_vec()
                            } else {
                                Vec::new()
                            };

                            // 3. Effective rate: (timeRemap/100) * playbackRate — static or keyframed.
                            // Mirrors preview effectivePlaybackRate (video.tsx:742, audio.tsx:31).
                            let static_pr: f64 = clip
                                .details
                                .get("playbackRate")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(1.0);
                            let static_tr_pct: f64 = clip
                                .details
                                .get("timeRemap")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(100.0);
                            let static_effective =
                                ((static_tr_pct / 100.0) * static_pr.max(0.0)).max(0.0625);
                            let rate_auto =
                                rack::automation_helpers::playback_rate_automation(snapshot, clip);
                            let tr_auto =
                                rack::automation_helpers::time_remap_automation(snapshot, clip);
                            let needs_resample = (static_effective - 1.0).abs() > 1e-9
                                || rate_auto.is_some()
                                || tr_auto.is_some();
                            let rated = if needs_resample {
                                rack::automation_helpers::apply_effective_rate(
                                    &trimmed,
                                    channels,
                                    static_pr,
                                    static_tr_pct,
                                    rate_auto.as_ref(),
                                    tr_auto.as_ref(),
                                    self.target_sample_rate as f64,
                                )
                            } else {
                                trimmed
                            };

                            // 4. Deinterleave to planar stereo (mono → replicated).
                            let mut stereo = to_stereo(&rated, channels);

                            // 5. Effect rack (contract §5–§14): enabled effects in
                            //    clip order, automation from keyframesByClip.
                            // Video clips also carry VISUAL effects (blur,
                            // crop, colour, …). Only the audio rack's kinds
                            // apply to their sound; forwarding a visual kind
                            // would hard-fail the whole mix.
                            let mut owned: Vec<ner_protocol::snapshot::Effect> = clip
                                .applied_effects
                                .iter()
                                .filter(|e| e.enabled)
                                .filter(|e| !is_video || rack::is_supported_kind(&e.kind))
                                .cloned()
                                .collect();
                            if !owned.is_empty() {
                                // Measurement-driven effects: inject measured
                                // values as `__` params (TS host contract).
                                inject_measurements(&mut owned, &stereo, self.target_sample_rate);
                                tracing::debug!(
                                    target: "native_preview",
                                    "[NATIVE-PREVIEW][AUDIO] clip={} rack processing kinds={:?}",
                                    clip.id,
                                    owned.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
                                );
                                let mut rack = rack::build_rack(
                                    &owned,
                                    &clip.id,
                                    &|e: &ner_protocol::snapshot::Effect| {
                                        rack::EffectAutomation::collect(
                                            Some(&snapshot.keyframes_by_clip),
                                            &clip.id,
                                            &e.id,
                                            &e.params,
                                        )
                                    },
                                )
                                .map_err(|e| anyhow::anyhow!(e))?;
                                let mut buf = rack::StereoBuf {
                                    l: stereo.0,
                                    r: stereo.1,
                                };
                                rack.process(&mut buf, self.target_sample_rate as f64)
                                    .map_err(|e| anyhow::anyhow!(e))?;
                                stereo = (buf.l, buf.r);

                                // Tail padding is the MAX across clips (contract §16).
                                let tail = rack.tail_seconds(self.target_sample_rate as f64);
                                if tail > tail_seconds {
                                    tail_seconds = tail;
                                }
                            }

                            // 5b. Time-windowed ("range") effects: same
                            // placement as clip-level effects, applied only
                            // to their window(s) of this clip instance.
                            crate::range_effects::apply_range_effects(
                                &mut stereo.0,
                                &mut stereo.1,
                                clip,
                                snapshot,
                                self.target_sample_rate as f64,
                                is_video,
                            )
                            .map_err(|e| anyhow::anyhow!(e))?;

                            // 6. Clip volume (static or keyframed, percent → linear).
                            let volume_auto =
                                rack::automation_helpers::volume_automation(snapshot, clip);
                            let volume: f64 = clip
                                .details
                                .get("volume")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(1.0);
                            let (mut l, mut r) = rack::automation_helpers::apply_volume(
                                stereo.0,
                                stereo.1,
                                volume,
                                volume_auto.as_ref(),
                                self.target_sample_rate as f64,
                            );

                            // 7. Bound contribution to the timeline window.
                            let source_duration_secs =
                                (clip.trim.to - clip.trim.from) / 1000.0 / static_effective;
                            let trimmed_duration_secs =
                                (l.len() as f64) / self.target_sample_rate as f64;
                            let effective_duration =
                                source_duration_secs.min(trimmed_duration_secs);
                            let max_mix = (effective_duration * self.target_sample_rate as f64)
                                .floor() as usize;

                            let mix_len = l.len().min(max_mix);

                            // G-C: Audio fades (fadeInMs / fadeOutMs): linear ramp gain across the clip's effective window.
                            let fade_in_ms = clip
                                .details
                                .get("fadeInMs")
                                .or_else(|| clip.details.get("fade_in_ms"))
                                .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
                                .unwrap_or(0.0)
                                .max(0.0);
                            let fade_out_ms = clip
                                .details
                                .get("fadeOutMs")
                                .or_else(|| clip.details.get("fade_out_ms"))
                                .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
                                .unwrap_or(0.0)
                                .max(0.0);

                            if (fade_in_ms > 0.0 || fade_out_ms > 0.0) && mix_len > 0 {
                                rack::automation_helpers::apply_fades(
                                    &mut l[..mix_len],
                                    &mut r[..mix_len],
                                    fade_in_ms,
                                    fade_out_ms,
                                    self.target_sample_rate as f64,
                                );
                            }

                            let clip_start_secs = clip.display.from / 1000.0;
                            let (tl, tr) = per_track.entry(clip.track_id.clone()).or_default();
                            self.mix_stereo(
                                tl,
                                tr,
                                &l[..mix_len],
                                &r[..mix_len],
                                clip_start_secs,
                            );

                            let clip_end = clip_start_secs + effective_duration;
                            if clip_end > max_duration_secs {
                                max_duration_secs = clip_end;
                            }
                        }
                        Err(e) => {
                            if is_video {
                                // Silent footage is normal (b-roll, muted
                                // captures): the clip adds nothing.
                                debug!("Video has no decodable audio {}: {e:#}", src_str);
                            } else {
                                warn!("Failed to decode audio {}: {}", src_str, e);
                            }
                        }
                    }
                }
            }
        }

        // ─── Track scope: post-mix insert chain per track ─────────────────
        // Deterministic order: track.order, then id. Each track accumulates
        // independently of clip ordering (clips are iterated in snapshot
        // order); the chain sees the track's full mix including fades.
        let mut track_tail_seconds: f64 = 0.0;
        let mut track_order: Vec<&ner_protocol::snapshot::ExportTrack> =
            snapshot.tracks.iter().collect();
        track_order.sort_by(|a, b| a.order.cmp(&b.order).then(a.id.cmp(&b.id)));
        for track in track_order {
            let Some((tl, tr)) = per_track.remove(&track.id) else {
                continue; // silent track: a chain on silence is identity
            };
            if tl.is_empty() {
                continue;
            }
            let enabled: Vec<ner_protocol::snapshot::Effect> = track
                .effects
                .iter()
                .filter(|e| e.is_enabled())
                .cloned()
                .collect();
            let (mut l, mut r) = (tl, tr);
            if !enabled.is_empty() {
                // Owner key for the track-scope automation lanes. The keyframe
                // bag is keyed by owner; clip and track owners share the bag.
                let owner = format!("track:{}", track.id);
                let mut rack = rack::build_rack(
                    &enabled,
                    &owner,
                    &|e: &ner_protocol::snapshot::Effect| {
                        rack::EffectAutomation::collect(
                            Some(&snapshot.keyframes_by_clip),
                            &owner,
                            &e.id,
                            &e.params,
                        )
                    },
                )
                .map_err(|e| anyhow::anyhow!(e))?;
                let tail = rack.tail_seconds(self.target_sample_rate as f64);
                if tail > track_tail_seconds {
                    track_tail_seconds = tail;
                }
                let mut buf = rack::StereoBuf { l, r };
                rack.process(&mut buf, self.target_sample_rate as f64)
                    .map_err(|e| anyhow::anyhow!(e))?;
                l = buf.l;
                r = buf.r;
            }
            if track.format.as_deref() == Some("mono") {
                for i in 0..l.len() {
                    let m = 0.5 * (l[i] + r[i]);
                    l[i] = m;
                    r[i] = m;
                }
            }
            self.mix_stereo(&mut all_l, &mut all_r, &l, &r, 0.0);
        }

        // Clips on a track_id with no matching ExportTrack entry in the snapshot
        // (e.g. legacy/partial snapshots and fixtures with empty `tracks`) still
        // carry audio. Dropping that buffer renders pure silence — a silent
        // data-loss regression introduced with the track-scope boundary. These
        // clips get no insert chain (there is no track to read one from) and
        // mix straight to the master, in deterministic track-id order.
        if !per_track.is_empty() {
            let mut orphan_ids: Vec<String> = per_track.keys().cloned().collect();
            orphan_ids.sort();
            for track_id in orphan_ids {
                if let Some((l, r)) = per_track.remove(&track_id) {
                    if l.is_empty() {
                        continue;
                    }
                    warn!(
                        "Audio clip(s) reference track '{track_id}' which has no matching \
                         ExportTrack; mixing without a track insert chain"
                    );
                    self.mix_stereo(&mut all_l, &mut all_r, &l, &r, 0.0);
                }
            }
        }
        tail_seconds += track_tail_seconds;

        // Tail padding: the max tail across all clips' racks so reverb/delay
        // ring out past the last clip (contract §16) — computed during mixing.
        let total_samples =
            ((max_duration_secs + tail_seconds) * self.target_sample_rate as f64) as usize;
        let channel_samples = total_samples * self.target_channels as usize;

        let master_volume = snapshot.master_volume.clamp(0.0, 4.0);
        let mut samples: Vec<f32> = vec![0.0f32; channel_samples.max(all_l.len() * 2)];
        for i in 0..all_l.len() {
            let base = i * 2;
            if base + 1 < samples.len() {
                // Contract §16: pure summation, NO per-sample soft clip.
                samples[base] = all_l[i] * master_volume;
                samples[base + 1] = all_r[i] * master_volume;
            }
        }

        info!(
            "Mixed audio: {} samples, {} Hz, {} ch, {:.2}s (tail {:.2}s)",
            samples.len(),
            self.target_sample_rate,
            self.target_channels,
            max_duration_secs,
            tail_seconds
        );

        // The mix cost, into the shared performance registry: mixes and the
        // microseconds each one took. A report can then say "audio mix: 3
        // mixes, 7.9 s total" instead of leaving the play-latency mystery
        // unattributed.
        ner_protocol::perf::perf().audio_mixed(
            mix_started.elapsed().as_micros() as u64,
            samples.len() as u64,
        );

        // Stage 15: Audio mix log (diag)
        if std::env::var("EXPORT_DIAG")
            .map(|v| v == "1")
            .unwrap_or(false)
        {
            let track_count = snapshot
                .clips
                .iter()
                .filter(|c| c.clip_type == "audio")
                .count();
            tracing::info!(
                "[AUDIO] Mixing Complete\n  Audio Tracks: {}\n  Sample Rate: {} Hz\n  Channels: {}\n  Total Samples: {}\n  Duration: {:.2}s",
                track_count, self.target_sample_rate, self.target_channels, samples.len(), max_duration_secs,
            );
        }

        Ok(MixedAudio {
            sample_rate: self.target_sample_rate,
            channels: self.target_channels,
            samples,
            duration_secs: max_duration_secs,
        })
    }

    /// Decode one stored audio file to interleaved PCM (symphonia first, the
    /// shared ffmpeg fallback second). Public so `analysis` can reuse this one
    /// decoder chain instead of growing a second one.
    ///
    /// Phase 4: Caches decoded PCM by file path and (mtime, len) fingerprint in
    /// `DECODED_AUDIO_CACHE` under a 128 MB LRU budget. Subsequent accesses (or
    /// parameter-update re-renders) hit the cache in < 0.05 ms without I/O.
    pub fn decode_audio_file(&self, path: &Path) -> Result<DecodedAudioData> {
        let path_buf = path.to_path_buf();
        let fingerprint = std::fs::metadata(path).ok().and_then(|m| {
            let mtime = m.modified().ok()?;
            let len = m.len();
            Some((mtime, len))
        });

        if let Some(fp) = fingerprint {
            if let Ok(mut guard) = DECODED_AUDIO_CACHE.lock() {
                if let Some(entry) = guard.get_mut(&path_buf) {
                    if entry.fingerprint == fp {
                        CACHE_HITS.fetch_add(1, Ordering::Relaxed);
                        entry.last_access = Instant::now();
                        return Ok((*entry.data).clone());
                    }
                }
            }
        }
        CACHE_MISSES.fetch_add(1, Ordering::Relaxed);

        let decoded = self.decode_audio_file_uncached(path)?;

        if let Some(fp) = fingerprint {
            if let Ok(mut guard) = DECODED_AUDIO_CACHE.lock() {
                let byte_size = decoded.samples.len() * 4;
                let mut current_bytes: usize = guard.values().map(|e| e.byte_size).sum();
                while current_bytes + byte_size > MAX_CACHE_BYTES && !guard.is_empty() {
                    if let Some(oldest_key) = guard
                        .iter()
                        .min_by_key(|(_, e)| e.last_access)
                        .map(|(k, _)| k.clone())
                    {
                        if let Some(evicted) = guard.remove(&oldest_key) {
                            current_bytes = current_bytes.saturating_sub(evicted.byte_size);
                        }
                    } else {
                        break;
                    }
                }
                guard.insert(
                    path_buf,
                    DecodedCacheEntry {
                        fingerprint: fp,
                        data: Arc::new(decoded.clone()),
                        byte_size,
                        last_access: Instant::now(),
                    },
                );
            }
        }

        Ok(decoded)
    }

    fn decode_audio_file_uncached(&self, path: &Path) -> Result<DecodedAudioData> {
        let symphonia_err = match self.decode_audio_file_symphonia(path) {
            Ok(decoded) if !decoded.samples.is_empty() => return Ok(decoded),
            Ok(_) => "in-process decoder produced no samples".to_string(),
            Err(e) => format!("{e:#}"),
        };
        debug!(
            "symphonia could not decode {} ({symphonia_err}); retrying via ffmpeg",
            path.display()
        );
        let decoded = ner_decoder::decode_audio_via_ffmpeg(path).with_context(|| {
            format!(
                "Failed to decode audio {} (in-process decoder: {symphonia_err})",
                path.display()
            )
        })?;
        let duration_secs = if decoded.sample_rate > 0 && decoded.channels > 0 {
            decoded.data.len() as f64 / (decoded.sample_rate as f64 * decoded.channels as f64)
        } else {
            0.0
        };
        Ok(DecodedAudioData {
            sample_rate: decoded.sample_rate,
            channels: decoded.channels,
            samples: decoded.data,
            duration_secs,
        })
    }

    fn decode_audio_file_symphonia(&self, path: &Path) -> Result<DecodedAudioData> {
        let file = File::open(path)
            .with_context(|| format!("Failed to open audio file: {}", path.display()))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .context("Failed to probe audio format")?;

        let mut format_reader = probed.format;

        let track = format_reader
            .default_track()
            .context("No audio tracks found")?;

        let track_id = track.id;
        let codec_params = track.codec_params.clone();

        let mut decoder: Box<dyn Decoder> = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .context("Failed to create decoder")?;

        let sample_rate = codec_params.sample_rate.unwrap_or(44100);
        let channels = codec_params.channels.map(|c| c.count() as u16).unwrap_or(2);

        let mut samples: Vec<f32> = Vec::new();

        loop {
            let packet = match format_reader.next_packet() {
                Ok(p) => p,
                Err(symphonia::core::errors::Error::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break
                }
                Err(e) => {
                    warn!("Error reading audio packet: {}", e);
                    break;
                }
            };

            if packet.track_id() != track_id {
                continue;
            }

            match decoder.decode(&packet) {
                Ok(audio_buf) => {
                    self.extract_samples(&audio_buf, &mut samples);
                }
                Err(symphonia::core::errors::Error::DecodeError(ref msg)) => {
                    warn!("Decode error: {}", msg);
                }
                Err(e) => {
                    warn!("Error decoding audio: {}", e);
                    break;
                }
            }
        }

        let duration_secs = if sample_rate > 0 {
            samples.len() as f64 / (sample_rate as f64 * channels as f64)
        } else {
            0.0
        };

        Ok(DecodedAudioData {
            sample_rate,
            channels,
            samples,
            duration_secs,
        })
    }

    fn extract_samples(&self, audio_buf: &AudioBufferRef, out: &mut Vec<f32>) {
        match audio_buf {
            AudioBufferRef::F32(buf) => {
                let channel_count = buf.spec().channels.count();
                let frames = buf.frames();
                for frame_idx in 0..frames {
                    for ch in 0..channel_count {
                        out.push(buf.chan(ch)[frame_idx]);
                    }
                }
            }
            AudioBufferRef::F64(buf) => {
                let channel_count = buf.spec().channels.count();
                let frames = buf.frames();
                for frame_idx in 0..frames {
                    for ch in 0..channel_count {
                        out.push(buf.chan(ch)[frame_idx] as f32);
                    }
                }
            }
            AudioBufferRef::S32(buf) => {
                let channel_count = buf.spec().channels.count();
                let frames = buf.frames();
                for frame_idx in 0..frames {
                    for ch in 0..channel_count {
                        out.push(buf.chan(ch)[frame_idx] as f32 / i32::MAX as f32);
                    }
                }
            }
            AudioBufferRef::S16(buf) => {
                let channel_count = buf.spec().channels.count();
                let frames = buf.frames();
                for frame_idx in 0..frames {
                    for ch in 0..channel_count {
                        out.push(buf.chan(ch)[frame_idx] as f32 / i16::MAX as f32);
                    }
                }
            }
            _ => {
                warn!("Unsupported audio format in buffer");
            }
        }
    }

    fn resample(&self, samples: &[f32], src_rate: u32, channels: u16) -> Result<Vec<f32>> {
        if samples.is_empty() || src_rate == self.target_sample_rate {
            return Ok(samples.to_vec());
        }

        let ch = channels as usize;
        let frame_count = samples.len() / ch;
        if frame_count == 0 {
            return Ok(Vec::new());
        }

        // Deinterleave into per-channel buffers
        let mut deinterleaved: Vec<Vec<f32>> = vec![Vec::with_capacity(frame_count); ch];
        for frame in samples.chunks(ch) {
            for (c, &sample) in frame.iter().enumerate() {
                if c < ch {
                    deinterleaved[c].push(sample);
                }
            }
        }

        use rubato::{
            Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType,
            WindowFunction,
        };

        let params = SincInterpolationParameters {
            sinc_len: 256,
            f_cutoff: 0.95,
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: 256,
            window: WindowFunction::BlackmanHarris2,
        };

        let ratio = self.target_sample_rate as f64 / src_rate as f64;
        let mut resampler = SincFixedIn::<f32>::new(ratio, 2.0, params, frame_count, ch)
            .context("Failed to create resampler")?;

        let output = resampler
            .process(&deinterleaved, None)
            .context("Resampling failed")?;

        // Re-interleave
        let out_frames = output.iter().map(|c| c.len()).min().unwrap_or(0);
        let mut result = Vec::with_capacity(out_frames * ch);
        for frame_idx in 0..out_frames {
            for c in 0..ch {
                if let Some(sample) = output[c].get(frame_idx) {
                    result.push(*sample);
                } else {
                    result.push(0.0);
                }
            }
        }

        Ok(result)
    }

    /// Pure additive stereo mix into planar deinterleaved accumulators.
    /// Contract §16: NO per-sample soft clip — headroom is preserved and the
    /// ceiling is enforced only by the master/delivery stage.
    fn mix_stereo(
        &self,
        out_l: &mut Vec<f32>,
        out_r: &mut Vec<f32>,
        l: &[f32],
        r: &[f32],
        start_secs: f64,
    ) {
        let start_sample = (start_secs * self.target_sample_rate as f64) as usize;
        let needed = start_sample + l.len().max(r.len());
        if out_l.len() < needed {
            out_l.resize(needed, 0.0);
            out_r.resize(needed, 0.0);
        }
        for (i, &s) in l.iter().enumerate() {
            out_l[start_sample + i] += s;
        }
        for (i, &s) in r.iter().enumerate() {
            out_r[start_sample + i] += s;
        }
    }
}

/// Deinterleave interleaved mono/stereo into planar (L, R). Mono is replicated.
fn to_stereo(data: &[f32], channels: u16) -> (Vec<f32>, Vec<f32>) {
    match channels.max(1) {
        1 => {
            let l = data.to_vec();
            (l.clone(), l)
        }
        _ => {
            let mut l = Vec::with_capacity(data.len() / 2);
            let mut r = Vec::with_capacity(data.len() / 2);
            for frame in data.chunks(2) {
                l.push(frame.first().copied().unwrap_or(0.0));
                r.push(frame.get(1).copied().unwrap_or(0.0));
            }
            (l, r)
        }
    }
}

/// Measurement-driven effect inputs (TS host contract: `__`-prefixed params
/// are injected by the host, never stored in project state).
fn inject_measurements(
    effects: &mut [ner_protocol::snapshot::Effect],
    stereo: &(Vec<f32>, Vec<f32>),
    sample_rate: u32,
) {
    let (l, r) = stereo;
    let peak = l
        .iter()
        .chain(r.iter())
        .map(|s| s.abs())
        .fold(0.0f32, f32::max);
    let peak_db = 20.0 * (peak.max(1e-6) as f64).log10();
    // Per-channel peaks for unlinked peak-normalize (TS parity).
    let peak_l_db = 20.0 * (l.iter().map(|s| s.abs()).fold(0.0f32, f32::max).max(1e-6) as f64).log10();
    let peak_r_db = 20.0 * (r.iter().map(|s| s.abs()).fold(0.0f32, f32::max).max(1e-6) as f64).log10();
    for e in effects.iter_mut() {
        if e.kind == "normalize" && !e.params.contains_key("__measuredPeakDb") {
            e.params
                .insert("__measuredPeakDb".into(), serde_json::json!(peak_db));
        }
        if e.kind == "normalize" && !e.params.contains_key("__measuredPeakL") {
            e.params
                .insert("__measuredPeakL".into(), serde_json::json!(peak_l_db));
        }
        if e.kind == "normalize" && !e.params.contains_key("__measuredPeakR") {
            e.params
                .insert("__measuredPeakR".into(), serde_json::json!(peak_r_db));
        }
        if e.kind == "loudness-normalize" && !e.params.contains_key("__measuredLufs") {
            let lufs = rack::measure_lufs_stereo(l, r, sample_rate as f64);
            if lufs.is_finite() {
                e.params
                    .insert("__measuredLufs".into(), serde_json::json!(lufs));
            }
        }
    }
}

/// One dry clip prepared for the live session path (octavius-playback's
/// `AudioSession`): decode → resample → trim → rate → stereo, with the
/// measurement-driven `__` params injected into the enabled effect list.
///
/// This is the per-clip pipeline of `render_audio` WITHOUT the rack/volume/
/// fade legs — those are applied by the session so a live parameter change
/// re-renders ONE clip, never the whole timeline. The two paths share decode,
/// resample, trim and rate BY CONSTRUCTION (they call the same private
/// helpers); keep the duplicated trim/rate/stereo block in sync with
/// `render_audio` if that pipeline ever changes.
#[derive(Debug, Clone)]
pub struct PreparedDryClip {
    pub clip_id: String,
    /// Planar dry PCM, at this mixer's target sample rate.
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    /// Enabled effects for the clip, with `__measured*` params injected.
    pub effects: Vec<ner_protocol::snapshot::Effect>,
}

impl AudioMixer {
    /// Prepare ONE clip's dry PCM + measurement-injected effect list, mirroring
    /// the per-clip leg of `render_audio` exactly. Returns `Ok(None)` when the
    /// clip is not audible through this path (muted track, missing/unresolvable
    /// source, decode failure, zero-length output) — the same skips
    /// `render_audio` performs silently, kept as an explicit `None` so the
    /// session can report a prepared-clip count.
    pub fn prepare_dry_clip(
        &self,
        snapshot: &ExportSnapshot,
        clip: &ner_protocol::snapshot::ExportClip,
        assets_dir: &Path,
    ) -> Result<Option<PreparedDryClip>> {
        let is_video = clip.clip_type == "video";
        if clip.clip_type != "audio" && !is_video {
            return Ok(None);
        }
        let any_solo = snapshot.tracks.iter().any(|t| t.solo);
        let track_state = snapshot
            .tracks
            .iter()
            .find(|t| t.id == clip.track_id)
            .map(|t| (t.muted, t.solo));
        if track_state.map(|(m, _)| m).unwrap_or(false) {
            return Ok(None);
        }
        if any_solo && !track_state.map(|(_, s)| s).unwrap_or(false) {
            return Ok(None);
        }
        let Some(src_str) = clip.details.get("src").and_then(|v| v.as_str()) else {
            return Ok(None);
        };
        let native = clip
            .details
            .get("nativePath")
            .or_else(|| clip.details.get("native_path"))
            .and_then(|v| v.as_str());
        let Some(asset_path) = ner_decoder::resolve_media_path(src_str, native, assets_dir) else {
            debug!("AudioSession: asset not found: {src_str}");
            return Ok(None);
        };
        let decoded = match self.decode_audio_file(&asset_path) {
            Ok(d) => d,
            Err(e) => {
                if is_video {
                    debug!("AudioSession: video has no decodable audio {}: {e:#}", asset_path.display());
                } else {
                    warn!("AudioSession: failed to decode {}: {e:#}", asset_path.display());
                }
                return Ok(None);
            }
        };
        let channels = decoded.channels.max(1);
        let samples = if decoded.sample_rate != self.target_sample_rate {
            self.resample(&decoded.samples, decoded.sample_rate, channels)?
        } else {
            decoded.samples
        };
        // Trim offset BEFORE rate manipulation (source-time domain).
        let trim_offset_secs = clip.trim.from.max(0.0) / 1000.0;
        let trim_samples = (trim_offset_secs * self.target_sample_rate as f64) as usize
            * channels as usize;
        let trimmed: Vec<f32> = if trim_samples < samples.len() {
            samples[trim_samples..].to_vec()
        } else {
            Vec::new()
        };
        // Effective rate: (timeRemap/100) * playbackRate — static or keyframed.
        let static_pr: f64 = clip
            .details
            .get("playbackRate")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0);
        let static_tr_pct: f64 = clip
            .details
            .get("timeRemap")
            .and_then(|v| v.as_f64())
            .unwrap_or(100.0);
        let static_effective = ((static_tr_pct / 100.0) * static_pr.max(0.0)).max(0.0625);
        let rate_auto = rack::automation_helpers::playback_rate_automation(snapshot, clip);
        let tr_auto = rack::automation_helpers::time_remap_automation(snapshot, clip);
        let needs_resample = (static_effective - 1.0).abs() > 1e-9
            || rate_auto.is_some()
            || tr_auto.is_some();
        let rated = if needs_resample {
            rack::automation_helpers::apply_effective_rate(
                &trimmed,
                channels,
                static_pr,
                static_tr_pct,
                rate_auto.as_ref(),
                tr_auto.as_ref(),
                self.target_sample_rate as f64,
            )
        } else {
            trimmed
        };
        let (l, r) = to_stereo(&rated, channels);
        if l.is_empty() {
            return Ok(None);
        }
        // Effect rack: enabled effects in clip order, video clips limited to
        // audio kinds (same as render_audio), with __measured injection so
        // measurement-driven stages see the same values the export path feeds.
        let mut owned: Vec<ner_protocol::snapshot::Effect> = clip
            .applied_effects
            .iter()
            .filter(|e| e.enabled)
            .filter(|e| !is_video || rack::is_supported_kind(&e.kind))
            .cloned()
            .collect();
        if !owned.is_empty() {
            inject_measurements(&mut owned, &(l.clone(), r.clone()), self.target_sample_rate);
        }
        Ok(Some(PreparedDryClip {
            clip_id: clip.id.clone(),
            l,
            r,
            effects: owned,
        }))
    }
}

/// Decoded interleaved PCM plus its source format.
#[derive(Debug, Clone)]
pub struct DecodedAudioData {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
    pub duration_secs: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Write a minimal PCM WAV (no ffmpeg needed): 0.5s 440Hz sine,
    /// 44100Hz stereo 16-bit — forces the mixer through its resample leg
    /// (target 48000) exactly like real imports.
    fn write_sine_wav(path: &Path) {
        let rate: u32 = 44100;
        let frames: usize = (rate as f64 * 0.5) as usize;
        let mut data = Vec::with_capacity(44 + frames * 4);
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&((36 + frames * 4) as u32).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");
        data.extend_from_slice(&16u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&2u16.to_le_bytes());
        data.extend_from_slice(&rate.to_le_bytes());
        data.extend_from_slice(&(rate * 4).to_le_bytes());
        data.extend_from_slice(&4u16.to_le_bytes());
        data.extend_from_slice(&16u16.to_le_bytes());
        data.extend_from_slice(b"data");
        data.extend_from_slice(&(frames as u32 * 4).to_le_bytes());
        for i in 0..frames {
            let s = ((i as f64 / rate as f64) * 440.0 * 2.0 * std::f64::consts::PI).sin();
            let v = (s * 20000.0) as i16;
            data.extend_from_slice(&v.to_le_bytes());
            data.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(path, data).unwrap();
    }

    fn mix_snapshot_with_src(src: &str) -> ExportSnapshot {
        use ner_protocol::snapshot::{ExportClip, ExportTrack, TimeRange, SNAPSHOT_VERSION};
        let mut details = std::collections::HashMap::new();
        details.insert(
            "src".to_string(),
            serde_json::Value::String(src.to_string()),
        );
        ExportSnapshot {
            version: SNAPSHOT_VERSION,
            evaluator_version: 2,
            scene_revision: 1,
            id: "mix-test".into(),
            name: "mix-test".into(),
            fps: 30.0,
            width: 64,
            height: 64,
            duration_ms: 500.0,
            start_frame: 0,
            end_frame: 15,
            total_frames: 15,
            background: Default::default(),
            tracks: vec![ExportTrack {
                id: "a1t".into(),
                track_type: "audio".into(),
                group: String::new(),
                name: "A1".into(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["a1".into()],
                format: None,
            solo: false,
            effects: vec![],
            }],
            clips: vec![ExportClip {
                id: "a1".into(),
                clip_type: "audio".into(),
                track_id: "a1t".into(),
                name: "a1".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 500.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 500.0,
                },
                transform: Default::default(),
                details,
                applied_effects: vec![],
                keyframe_ids: vec![],
                source_fps: None,
                source_duration: None,
                is_merged: Some(false),
                merged_clip_data: None,
            }],
            transitions: vec![],
            keyframes_by_clip: Default::default(),
            fonts: vec![],
            master_volume: 1.0,
            global_grading: Default::default(),
        }
    }

    /// Serializes tests that mutate or assert the process-global decoded
    /// cache counters — Batch 2B harness correction. The cache itself and
    /// its production behavior are unchanged; only the tests are ordered.
    static DECODE_CACHE_TEST_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn decode_cache_test_lock() -> std::sync::MutexGuard<'static, ()> {
        DECODE_CACHE_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// An absolute-path wav must mix to non-silent PCM through the shared
    /// resolver — the regression test for "asset URL joined against the
    /// assets dir mixes as silence".
    #[test]
    fn absolute_wav_mixes_to_audible_pcm() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-mix-test");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        write_sine_wav(&wav);
        let snapshot = mix_snapshot_with_src(&wav.to_string_lossy());
        let mixed = AudioMixer::new(48000, 2)
            .render_audio(&snapshot, &dir)
            .expect("mix must succeed");
        let peak = mixed.samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(
            peak > 0.1,
            "mixed sine must be audible (peak {peak}), not silence"
        );
        // 0.5s at 48kHz stereo = 48000 samples nominal; the 44100→48000
        // rubato leg drops edge frames (~0.6%), so bound below nominal.
        assert!(
            mixed.samples.len() >= 46000,
            "0.5s clip at 48kHz stereo must yield ~48000 samples, got {}",
            mixed.samples.len()
        );
    }

    /// The native-import shape — asset-protocol `src` plus `nativePath` —
    /// must mix the stored file, not the URL.
    #[test]
    fn asset_url_with_native_path_mixes_the_stored_file() {
        let _cache_lock = decode_cache_test_lock();
        let dir = std::env::temp_dir().join("ner-audio-mix-nativepath");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("stored-tone.wav");
        write_sine_wav(&wav);
        let mut snapshot = mix_snapshot_with_src("http://asset.localhost/C:/scope-denied/tone.wav");
        let details = &mut snapshot.clips[0].details;
        details.insert(
            "nativePath".to_string(),
            serde_json::Value::String(wav.to_string_lossy().into_owned()),
        );
        let mixed = AudioMixer::new(48000, 2)
            .render_audio(&snapshot, &dir)
            .expect("mix must succeed");
        let peak = mixed.samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(
            peak > 0.1,
            "nativePath target must mix audible (peak {peak}) despite dead asset src"
        );
    }

    #[test]
    fn test_decoded_audio_cache_hit_and_eviction() {
        let _cache_lock = decode_cache_test_lock();
        clear_decoded_cache();
        let dir = std::env::temp_dir().join("ner-audio-cache-test");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("cache-tone.wav");
        write_sine_wav(&wav);

        let mixer = AudioMixer::new(48000, 2);

        let s0 = decoded_cache_stats();
        assert_eq!(s0.hits, 0);
        assert_eq!(s0.misses, 0);
        assert_eq!(s0.entries, 0);

        // 1. First decode -> Cache miss, added to cache
        let d1 = mixer.decode_audio_file(&wav).expect("first decode succeeds");
        let s1 = decoded_cache_stats();
        assert_eq!(s1.misses, 1);
        assert_eq!(s1.hits, 0);
        assert_eq!(s1.entries, 1);
        assert!(s1.bytes > 0);

        // 2. Second decode -> Cache hit, instant return
        let t0 = std::time::Instant::now();
        let d2 = mixer.decode_audio_file(&wav).expect("second decode succeeds");
        let hit_elapsed = t0.elapsed();
        let s2 = decoded_cache_stats();
        assert_eq!(s2.misses, 1);
        assert_eq!(s2.hits, 1);
        assert_eq!(s2.entries, 1);
        assert_eq!(d1.samples.len(), d2.samples.len());
        assert!(
            hit_elapsed.as_micros() < 500,
            "Cache hit should take < 0.5 ms, took {:?}",
            hit_elapsed
        );

        // 3. Clear cache
        clear_decoded_cache();
        let s3 = decoded_cache_stats();
        assert_eq!(s3.entries, 0);
        assert_eq!(s3.bytes, 0);
    }
}
