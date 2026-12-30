//! Offline clipping worker: audio extraction, local Whisper transcription,
//! pipeline analysis, rendering and durable persistence. Runs on a dedicated
//! thread; no HTTP server, no Python and no network at inference.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use octavius_captions::models::resolver::resolve_profile;
use octavius_captions::{
    run_pipeline, CaptionOptions, EngineBundle, Intensity, Language, PipelineConfig, ScoringMode,
};
use octavius_clipping::timebase::SourceMapping;
use octavius_clipping::{
    finalize, render_all, run_with_mapping, ClippingError, EliminationEvidence, EliminationReason,
    EliminationStage, Phase, PipelineInput, TimedSentence, TimedWord,
};
use tauri::{AppHandle, Emitter, Manager};

use super::clipping::{data_root, finish_job, set_store, update_job};
use super::clipping_dto::ClippingProgress;
use crate::AppState;

pub(crate) const PROGRESS_EVENT: &str = "octavius://clipping-progress";

struct CleanupDirectory(std::path::PathBuf);

impl Drop for CleanupDirectory {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(path = %self.0.display(), %error, "clipping cleanup failed");
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    app: &AppHandle,
    state: &AppState,
    job_id: &str,
    clip_id: &str,
    source: &Path,
    source_name: &str,
    mapping: SourceMapping,
    ffmpeg: &Path,
    app_data: &Path,
    language: &str,
    project_epoch: uuid::Uuid,
    cancel: &AtomicBool,
) -> std::result::Result<usize, ClippingError> {
    let lang = Language::parse(language).unwrap_or(Language::En);
    // One canonical resolver, one verified manifest, no silent Lite downgrade.
    let profile = resolve_profile(app_data, None)
        .map_err(|e| ClippingError::ModelMissing(e.to_string()))?;
    let tmp = std::env::temp_dir().join(format!("octavius-clipping-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).map_err(|e| ClippingError::MediaIo(e.to_string()))?;
    let _tmp_cleanup = CleanupDirectory(tmp.clone());
    let wav = tmp.join("audio.wav");

    let result = (|| -> std::result::Result<usize, ClippingError> {
        let status = {
            use std::os::windows::process::CommandExt;
            let mut cmd = std::process::Command::new(ffmpeg);
            cmd.creation_flags(0x0800_0000);
            cmd.arg("-hide_banner").arg("-loglevel").arg("error").arg("-y")
                .arg("-i").arg(source).arg("-vn")
                .arg("-c:a").arg("pcm_s16le").arg("-ar").arg("16000").arg("-ac").arg("1")
                .arg(&wav)
                .stderr(std::process::Stdio::piped());
            let mut child = cmd
                .spawn()
                .map_err(|e| ClippingError::MediaIo(format!("ffmpeg spawn failed: {e}")))?;
            let stderr = child.stderr.take();
            // Bounded wait (Increment G2): cancellation or the wedge
            // bound now terminates the conversion child instead of
            // blocking this worker until ffmpeg exits on its own.
            let is_cancelled = || cancel.load(Ordering::SeqCst);
            match super::media::wait_child_bounded(
                &mut child,
                stderr,
                super::media::AUDIO_CONVERSION_TIMEOUT,
                Some(&is_cancelled),
                "ffmpeg audio conversion",
            ) {
                Ok((status, _stderr)) => status,
                Err(e) => {
                    return Err(if cancel.load(Ordering::SeqCst) {
                        ClippingError::Cancelled
                    } else {
                        ClippingError::MediaIo(e)
                    })
                }
            }
        };
        if !status.success() {
            return Err(ClippingError::MediaIo("audio conversion failed".to_string()));
        }

        let requested_code = match lang {
            Language::En => Some("en"),
            Language::Hi => Some("hi"),
            Language::Bn => Some("bn"),
            // Hinglish is a prompt style, not a Whisper code: use auto-detect.
            Language::Hinglish => None,
        };
        let engines = EngineBundle::installed(profile, app_data, requested_code)
            .map_err(|e| ClippingError::ModelMissing(e.to_string()))?;
        let mut cfg = PipelineConfig::default();
        cfg.values.sentence_max_words = 8;
        cfg.values.sentence_max_words_strict = 8;
        let options = CaptionOptions {
            target_lang: lang,
            requested_language: requested_code.map(str::to_string),
            detect_speakers: false,
            intensity: Intensity::Medium,
            profile,
            source_lang_override: None,
            data_dir: Some(app_data.to_path_buf()),
            scoring_mode: ScoringMode::KeywordOnly,
        };
        let job = job_id.to_string();
        let worker_app = app.clone();
        let captions = run_pipeline(&wav, &options, &engines, &cfg, |event| {
            let _ = worker_app.emit(PROGRESS_EVENT, ClippingProgress {
                job_id: job.clone(),
                phase: Phase::Transcribing.as_str().to_string(),
                stage: event.stage,
                percent: (20 + event.percent.clamp(0, 100) / 5) as u32,
                completed: 0,
                total: 0,
            });
        }, || cancel.load(Ordering::SeqCst))
        .map_err(|e| {
            if cancel.load(Ordering::SeqCst) {
                ClippingError::Cancelled
            } else {
                ClippingError::MediaIo(e.to_string())
            }
        })?;
        if cancel.load(Ordering::SeqCst) {
            return Err(ClippingError::Cancelled);
        }

        let sentences: Vec<TimedSentence> = captions
            .segments
            .into_iter()
            .map(|segment| TimedSentence {
                text: segment.text,
                start_s: segment.start,
                end_s: segment.end,
                words: segment.words.into_iter().map(|word| TimedWord {
                    word: word.word,
                    start_s: word.start,
                    end_s: word.end,
                    score: word.score,
                }).collect(),
            })
            .collect();
        let input = PipelineInput {
            clip_id: clip_id.to_string(),
            asset_fingerprint: octavius_media::media_hash::sha256_of_file(source)
                .map_err(|e| ClippingError::MediaIo(format!("{e:#}")))?,
            source_name: source_name.to_string(),
            sentences,
            // Full media duration: candidate times are source-media times, so
            // they cannot be derived from the trimmed display length.
            audio_duration_s: mapping.audio_duration_seconds(),
        };

        let job = job_id.to_string();
        let worker_app = app.clone();
        let state_for_progress = app.state::<AppState>();
        // Single monotonic progress contract at the producer: an internal
        // phase may restart, but emitted percentages never decrease.
        let last_percent = std::sync::Mutex::new(0u32);
        let mut outcome = run_with_mapping(input, &job, Some(mapping), |mut event| {
            {
                let mut last = last_percent.lock().unwrap();
                event.percent = last.max(event.percent);
                *last = event.percent;
            }
            let mut queue = state_for_progress.clipping.lock();
            update_job(&mut queue, &job, &event);
            drop(queue);
            let _ = worker_app.emit(PROGRESS_EVENT, ClippingProgress {
                job_id: job.clone(),
                phase: event.phase.as_str().to_string(),
                stage: event.stage,
                percent: event.percent,
                completed: event.completed,
                total: event.total,
            });
        }, &|| cancel.load(Ordering::SeqCst))?;

        // Reject candidates that reference source media outside the visible
        // timeline clip. This is a typed source-time check, not a timing guess.
        let before = outcome.clip_set.candidates.len();
        let mut range_eliminations = Vec::new();
        let candidates = std::mem::take(&mut outcome.clip_set.candidates);
        let mut kept = Vec::with_capacity(candidates.len());
        for candidate in candidates {
            if !mapping.candidate_is_visible(candidate.hook_start, candidate.ending_end) {
                range_eliminations.push(EliminationEvidence::new(
                    candidate.id.clone(),
                    EliminationStage::SourceRangeValidation,
                    EliminationReason::SourceRangeNotVisible {
                        hook_start_s: candidate.hook_start,
                        ending_end_s: candidate.ending_end,
                    },
                ));
                continue;
            }
            let ranges_ok = candidate.ranges().iter().all(|range| {
                mapping
                    .validate_render_range(
                        (range.0 * 1000.0).round() as i64,
                        (range.1 * 1000.0).round() as i64,
                    )
                    .is_ok()
            });
            if !ranges_ok {
                // Deterministic: record the first range that failed validation.
                if let Some(bad) = candidate.ranges().into_iter().find(|range| {
                    mapping
                        .validate_render_range(
                            (range.0 * 1000.0).round() as i64,
                            (range.1 * 1000.0).round() as i64,
                        )
                        .is_err()
                }) {
                    range_eliminations.push(EliminationEvidence::new(
                        candidate.id.clone(),
                        EliminationStage::SourceRangeValidation,
                        EliminationReason::RenderRangeInvalid {
                            start_s: bad.0,
                            end_s: bad.1,
                        },
                    ));
                }
                continue;
            }
            kept.push(candidate);
        }
        outcome.clip_set.candidates = kept;
        outcome.clip_set.eliminations.extend(range_eliminations);
        if outcome.clip_set.candidates.is_empty() {
            return Err(ClippingError::NoCandidates);
        }
        if outcome.clip_set.candidates.len() < before {
            // Keep ranking bookkeeping consistent with what will be rendered.
            outcome.ranking.ranked.truncate(outcome.clip_set.candidates.len());
        }

        // Stage into a job-private directory and publish with job-unique file
        // names. A cancel/failure can never partially overwrite media that a
        // previously imported set still references.
        let final_dir = data_root(app).join("sets").join(clip_id);
        let job_tag: String = job_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
            .collect();
        let staged_dir = final_dir.join(format!(".staging-{job_tag}"));
        let _stage_cleanup = CleanupDirectory(staged_dir.clone());
        let job = job_id.to_string();
        let worker_app = app.clone();
        let publish = (|| -> std::result::Result<Vec<String>, ClippingError> {
            let outputs = render_all(
                ffmpeg,
                source,
                &staged_dir,
                &outcome.clip_set.candidates,
                &format!("{job_tag}_"),
                &|| cancel.load(Ordering::SeqCst),
                |done, total| {
                    let _ = worker_app.emit(PROGRESS_EVENT, ClippingProgress {
                        job_id: job.clone(),
                        phase: Phase::Rendering.as_str().to_string(),
                        stage: format!("Rendering clip {done}/{total}"),
                        percent: 90 + ((done as f64 / total.max(1) as f64) * 9.0) as u32,
                        completed: done as u32,
                        total: total as u32,
                    });
                },
            )?;
            std::fs::create_dir_all(&final_dir)
                .map_err(|e| ClippingError::Persistence(e.to_string()))?;
            let mut names = Vec::with_capacity(outputs.len());
            for output in outputs {
                let name = output
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| ClippingError::MediaIo("invalid rendered file name".to_string()))?
                    .to_string();
                let target = final_dir.join(&name);
                if target.exists() {
                    return Err(ClippingError::Persistence(format!(
                        "rendered file already exists: {name}"
                    )));
                }
                std::fs::rename(&output, &target)
                    .map_err(|e| ClippingError::Persistence(e.to_string()))?;
                names.push(name);
            }
            Ok(names)
        })();
        let output_names = publish?;
        let set = finalize(outcome, output_names)?;
        let store = set_store(app);
        let project = state.store.lock();
        let mut queue = state.clipping.lock();
        if project.epoch() != project_epoch || cancel.load(Ordering::SeqCst) {
            for name in &set.render_outputs {
                let _ = std::fs::remove_file(final_dir.join(name));
            }
            return Err(if cancel.load(Ordering::SeqCst) {
                ClippingError::Cancelled
            } else {
                ClippingError::MediaIo("active project changed during clipping".into())
            });
        }
        if let Err(error) = store.save(&set) {
            for name in &set.render_outputs {
                let _ = std::fs::remove_file(final_dir.join(name));
            }
            return Err(error);
        }
        finish_job(&mut queue, job_id, octavius_clipping::ClippingStatus::Complete, None, set.candidates.len());
        Ok(set.candidates.len())
    })();
    result
}
