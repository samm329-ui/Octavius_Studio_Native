//! Octavius <-> Transit integration adapter.
//!
//! Builds a Transit session from an Octavius project's audio content and renders it offline
//! through the Transit engine (`file.bounce_mix`). This is a library linked into the Octavius
//! native application; it is not a bridge, server, subprocess or second application.
//!
//! Two entry points share one construction:
//! - [`build_session_from_project_json`] — builds the `Arc<Session>` (clips, gain, fades,
//!   solo/mute, master fader). Used by live playback (Phase B) and by the bounce.
//! - [`render_project_mix_json`] — builds the session, then renders it offline.
//!
//! Scope (Gate 2/6 vertical slice + Phase B session build):
//! - Audio-capable clips (clip type `video` or `audio`) on audio tracks are mapped: timeline
//!   position, source offset, clip gain (from `details.volume` percent, 100 = unity), fades.
//! - Media resolved `nativePath` → `src` → project asset-dir file NAME; decoded once per file.
//! - Muted audio tracks and (when any exist) non-soloed audio tracks are skipped; project
//!   `masterVolume` is applied to the Transit master fader.
//! - Clip-level FX, range FX, track FX, automation and `keyframesByClip` are NOT mapped;
//!   the live engine path (Phase B) uses the same builder until then.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use serde_json::json;

pub const SESSION_RATE: u32 = 48_000;

#[derive(Debug, Clone, Serialize)]
pub struct SkippedClip {
    pub clip_id: String,
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderReport {
    pub output_path: String,
    pub tracks_created: u32,
    pub sources_loaded: u32,
    pub clips_placed: u32,
    pub clips_skipped: Vec<SkippedClip>,
    pub seconds: f64,
    pub bytes: u64,
    pub peak_db: Option<f64>,
    pub lufs: Option<f64>,
    pub true_peak_db: Option<f64>,
    pub warnings: Vec<String>,
}

/// What [`build_session_from_project_json`] produced — handy for tests and for Phase B.
#[derive(Debug, Clone)]
pub struct SessionBuild {
    pub session: Arc<transit_model::Session>,
    pub tracks_created: u32,
    pub sources_loaded: u32,
    pub clips_placed: u32,
    pub clips_skipped: Vec<SkippedClip>,
    pub warnings: Vec<String>,
    pub master_db: f32,
}

fn ms_to_samples(ms: f64) -> i64 {
    (ms / 1000.0 * SESSION_RATE as f64).round() as i64
}

fn f64_to_db(gain: f64) -> f32 {
    if gain <= 0.0 { -100.0 } else { (20.0 * gain.log10()) as f32 }
}

/// Resolve the media file for a clip, in the same order the native shell resolves it.
fn resolve_clip_path(clip: &serde_json::Value, assets_dir: &Path) -> Option<PathBuf> {
    let details = &clip["details"];
    let absolute = |s: &serde_json::Value| -> Option<PathBuf> {
        let s = s.as_str()?.trim();
        if s.is_empty() { return None; }
        let p = PathBuf::from(s);
        p.is_absolute().then_some(p)
    };
    for key in ["nativePath", "src"] {
        if let Some(p) = absolute(&details[key]) {
            if p.exists() { return Some(p); }
        }
    }
    // Project-scoped fallback: the file NAME inside this project's asset directory.
    let name = details["src"].as_str().or_else(|| clip["assetId"].as_str()).and_then(|s| Path::new(s).file_name().map(|n| n.to_os_string()))?;
    let candidate = assets_dir.join(name);
    candidate.exists().then_some(candidate)
}

/// Build the Transit session from the given project JSON (no render).
///
/// `assets_dir` is the active project's asset directory (used only as the last path fallback;
/// callers are expected to have resolved `details.src` already, mirroring the native shell).
pub fn build_session_from_project_json(
    project: &serde_json::Value,
    assets_dir: &Path,
) -> Result<SessionBuild, String> {
    let mut warnings: Vec<String> = Vec::new();
    let project_name = project["name"].as_str().unwrap_or("Octavius").to_string();
    let mut session = transit_model::Session::new(&project_name, transit_time::SampleRate::HZ_48000);

    // ---- Pass 1: collect audio tracks in timeline (order) order ---------------------------
    let tracks_obj = project["tracks"].as_object().ok_or_else(|| "project has no tracks map".to_string())?;
    let mut tracks: Vec<&serde_json::Value> = tracks_obj
        .values()
        .filter(|t| t["group"].as_str() == Some("audio") || t["type"].as_str() == Some("audio"))
        .collect();
    tracks.sort_by_key(|t| t["order"].as_i64().unwrap_or(0));
    let any_solo = tracks.iter().any(|t| t["solo"].as_bool() == Some(true));

    // ---- Pass 2: gather candidate clips ---------------------------------------------------
    let clips_obj = project["clips"].as_object().ok_or_else(|| "project has no clips map".to_string())?;
    let mut skipped: Vec<SkippedClip> = Vec::new();
    let mut placed = 0u32;
    let mut sources_loaded = 0u32;
    let mut source_cache: BTreeMap<String, transit_model::SourceId> = BTreeMap::new();

    for track in &tracks {
        let track_id = track["id"].as_str().unwrap_or("").to_string();
        let track_name = track["name"].as_str().unwrap_or("Audio").to_string();
        let track_muted = track["muted"].as_bool() == Some(true);
        let track_solo = track["solo"].as_bool() == Some(true);
        if track_muted {
            // Report every clip on this track as skipped so the caller can attribute silence.
            for clip in clips_obj.values() {
                if clip["trackId"].as_str() == Some(track_id.as_str()) {
                    skipped.push(SkippedClip { clip_id: clip["id"].as_str().unwrap_or("").into(), name: clip["name"].as_str().unwrap_or("").into(), reason: "audio track muted".into() });
                }
            }
            continue;
        }
        if any_solo && !track_solo {
            for clip in clips_obj.values() {
                if clip["trackId"].as_str() == Some(track_id.as_str()) {
                    skipped.push(SkippedClip { clip_id: clip["id"].as_str().unwrap_or("").into(), name: clip["name"].as_str().unwrap_or("").into(), reason: "another audio track is soloed".into() });
                }
            }
            continue;
        }

        // The Transit track is created lazily so empty audio tracks do not produce
        // master-rerouted silence strips.
        let transit_track = session.add_track(
            transit_model::TrackKind::Audio,
            transit_model::ChannelFormat::for_channels(2),
            Some(&track_name),
        );

        for clip in clips_obj.values() {
            if clip["trackId"].as_str() != Some(track_id.as_str()) { continue; }
            let ctype = clip["type"].as_str().unwrap_or("");
            if ctype != "audio" && ctype != "video" { continue; }

            let clip_id = clip["id"].as_str().unwrap_or("").to_string();
            let clip_name = clip["name"].as_str().unwrap_or("clip").to_string();

            let from_ms = clip["display"]["from"].as_f64().unwrap_or(0.0);
            let to_ms = clip["display"]["to"].as_f64().unwrap_or(from_ms);
            let duration_samples = ms_to_samples(to_ms - from_ms).max(0);
            if duration_samples <= 0 {
                skipped.push(SkippedClip { clip_id, name: clip_name, reason: "zero-length clip".into() });
                continue;
            }
            let start_samples = ms_to_samples(from_ms).max(0);
            let offset_samples = ms_to_samples(clip["trim"]["from"].as_f64().unwrap_or(0.0).max(0.0)).max(0);

            let path = match resolve_clip_path(clip, assets_dir) {
                Some(p) => p,
                None => { skipped.push(SkippedClip { clip_id, name: clip_name, reason: "no media file resolved (nativePath/src)".into() }); continue; }
            };
            let key = path.to_string_lossy().into_owned();

            // ---- decode once per file, share across clips ---------------------------------
            let source_id = match source_cache.get(&key) {
                Some(id) => *id,
                None => {
                    let bytes = match std::fs::read(&path) {
                        Ok(b) => b,
                        Err(e) => { skipped.push(SkippedClip { clip_id, name: clip_name, reason: format!("cannot read media: {e}") }); continue; }
                    };
                    if bytes.len() > (1u64 << 30) as usize {
                        skipped.push(SkippedClip { clip_id, name: clip_name, reason: "media larger than 1 GiB (refused)".into() });
                        continue;
                    }
                    let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase());
                    let (_info, buffer) = match transit_audio_io::decode(&bytes, ext.as_deref()) {
                        Ok(v) => v,
                        Err(e) => { skipped.push(SkippedClip { clip_id, name: clip_name, reason: format!("decode failed: {e}") }); continue; }
                    };
                    let mut channels = buffer.channels;
                    if channels.len() > 2 {
                        channels.truncate(2);
                        warnings.push(format!("{}: channel {}..{} dropped (only stereo supported)", clip_name, 3, channels.len()));
                    }
                    if channels.len() == 0 || channels[0].is_empty() {
                        skipped.push(SkippedClip { clip_id, name: clip_name, reason: "decoded audio is empty".into() });
                        continue;
                    }
                    let file_rate = buffer.sample_rate;
                    if file_rate != SESSION_RATE && file_rate > 0 {
                        channels = transit_dsp::offline::resample(&channels, file_rate, SESSION_RATE);
                    }
                    let frames = channels[0].len() as u64;
                    let buf = transit_audio_io::AudioBuffer { sample_rate: SESSION_RATE, channels };
                    let id_u64 = session.alloc();
                    let source_id = transit_model::SourceId(id_u64);
                    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("source").to_string();
                    session.sources.push(transit_model::Source {
                        id: source_id,
                        name: stem,
                        path: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| key.clone()),
                        channels: u16::try_from(buf.num_channels()).unwrap_or(1),
                        frames,
                        sample_rate: SESSION_RATE,
                        format: transit_audio_io::FileFormat::Wav,
                        time_reference: 0,
                        unsaved: false,
                        disk: false,
                    });
                    session.pool.insert(source_id, Arc::new(transit_model::SourceAudio::new(buf)));
                    sources_loaded += 1;
                    source_cache.insert(key, source_id);
                    source_id
                }
            };

            // ---- place the clip -------------------------------------------------------------
            let trim_from_samples = offset_samples;
            let frames = session.source(source_id).map_or(0, |s| s.frames);
            if trim_from_samples >= i64::try_from(frames).unwrap_or(i64::MAX) {
                skipped.push(SkippedClip { clip_id, name: clip_name, reason: "trim offset beyond media length".into() });
                continue;
            }
            let cid = session.new_clip_id();
            let mut new_clip = transit_model::Clip::audio(cid, &clip_name, source_id, trim_from_samples, start_samples, duration_samples);

            // Clip gain: Octavius `details.volume` percent (100 = unity), 0 = silent.
            let volume_pct = clip["details"]["volume"].as_f64().unwrap_or(100.0);
            let gain = (volume_pct / 100.0).clamp(0.0, 4.0);
            new_clip.gain_db = f64_to_db(gain);

            // Fades: Octavius `fadeInMs` / `fadeOutMs` (linear ramps).
            let fade_in_ms = clip["details"]["fadeInMs"].as_f64().unwrap_or(0.0);
            let fade_out_ms = clip["details"]["fadeOutMs"].as_f64().unwrap_or(0.0);
            let fade_in = ms_to_samples(fade_in_ms.max(0.0)).max(0) as i64;
            let fade_out = ms_to_samples(fade_out_ms.max(0.0)).max(0) as i64;
            new_clip.fade_in = transit_model::Fade { len: fade_in.min(duration_samples), shape: transit_model::FadeShape::Linear, curvature: 0.0 };
            new_clip.fade_out = transit_model::Fade { len: fade_out.min(duration_samples), shape: transit_model::FadeShape::Linear, curvature: 0.0 };

            if let Some(tr) = session.track_mut(transit_track) {
                if let Some(playlist) = tr.playlist_mut() {
                    playlist.clips.push(new_clip);
                    playlist.clips.sort_by_key(|c| c.start);
                } else {
                    skipped.push(SkippedClip { clip_id, name: clip_name, reason: "track has no playlist".into() });
                    continue;
                }
                placed += 1;
            } else {
                skipped.push(SkippedClip { clip_id, name: clip_name, reason: "internal: track vanished".into() });
            }
        }
    }

    // ---- Master fader: Octavius `masterVolume` (1.0 = unity, linear multiplier) -------------
    let master_volume = project["masterVolume"].as_f64().unwrap_or(1.0).clamp(0.0, 4.0);
    let master_db = f64_to_db(master_volume);
    if let Some(idx) = session.tracks.iter().position(|t| t.kind == transit_model::TrackKind::Master) {
        session.tracks[idx].mixer.volume_db = master_db;
    } else {
        warnings.push("transit master track not found; project master volume not applied".into());
    }

    Ok(SessionBuild {
        session: Arc::new(session),
        tracks_created: tracks.len() as u32,
        sources_loaded,
        clips_placed: placed,
        clips_skipped: skipped,
        warnings,
        master_db,
    })
}

/// Build a Transit session from the given Octavius project JSON and render the mix offline.
///
/// `assets_dir` is the active project's asset directory (used only as the last path fallback;
/// callers are expected to have resolved `details.src` already, mirroring the native shell).
pub fn render_project_mix_json(
    project: &serde_json::Value,
    assets_dir: &Path,
    output_path: &Path,
) -> Result<RenderReport, String> {
    let built = build_session_from_project_json(project, assets_dir)?;
    if built.clips_placed == 0 {
        return Err(format!(
            "no playable audio clips found (skipped {} clip(s))",
            built.clips_skipped.len()
        ));
    }

    // ---- Offline render through the Transit engine ------------------------------------------
    let out = output_path.to_path_buf();
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot create output directory {}: {e}", parent.display()))?;
    }
    // `render_project_mix_json` built the session locally; bounce needs exclusive ownership or a
    // cloned snapshot — the engine wants an owned `Session`. `Arc::try_unwrap` recovers it here
    // because this path is the only owner right after the build.
    let session = match Arc::try_unwrap(built.session) {
        Ok(s) => s,
        Err(_) => return Err("session unexpectedly shared; bounce impossible".into()),
    };
    let mut engine = transit_engine::Engine::new(session);
    let result = engine
        .execute("file.bounce_mix", &json!({ "path": out.to_string_lossy(), "format": "wav" }))
        .map_err(|e| format!("transit offline render failed: {e}"))?;

    Ok(RenderReport {
        output_path: out.to_string_lossy().into_owned(),
        tracks_created: built.tracks_created,
        sources_loaded: built.sources_loaded,
        clips_placed: built.clips_placed,
        clips_skipped: built.clips_skipped,
        seconds: result["seconds"].as_f64().unwrap_or(0.0),
        bytes: result["bytes"].as_u64().unwrap_or(0),
        peak_db: result["peak_db"].as_f64(),
        lufs: result["lufs"].as_f64(),
        true_peak_db: result["true_peak_db"].as_f64(),
        warnings: built.warnings,
    })
}
