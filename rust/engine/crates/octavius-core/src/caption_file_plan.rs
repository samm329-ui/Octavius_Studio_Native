//! Native SRT/VTT placement and clip construction. Parsing stays at the input
//! boundary. The returned commands are committed under the caller's fence.
use crate::caption_plan::resolve_ranges;
use crate::commands::EditorCommand;
use crate::model::{Project, TimeRange, TrackGroup, TrackType};
use serde::{Deserialize, Serialize};
use serde_json::json;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCue {
    pub start_ms: f64,
    pub end_ms: f64,
    pub text: String,
    pub id: Option<String>,
    pub settings: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileImportRequest {
    pub cues: Vec<FileCue>,
    pub offset_ms: f64,
    pub track_id: Option<String>,
    pub source_name: String,
    pub format: String,
    pub font_size: f64,
    pub font_family: String,
    pub font_url: String,
    pub scale: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileImportPlan {
    pub commands: Vec<EditorCommand>,
    pub clip_ids: Vec<String>,
    pub track_id: String,
    pub warnings: Vec<String>,
    pub specs: Vec<FilePreview>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    pub from: f64,
    pub to: f64,
    pub text: String,
    pub words: Vec<serde_json::Value>,
    pub word_timing_source: &'static str,
}

pub fn plan(project: &Project, request: FileImportRequest) -> Result<FileImportPlan, String> {
    if request.cues.len() > 10_000
        || request.cues.iter().map(|c| c.text.len()).sum::<usize>() > 8_000_000
    {
        return Err("Caption import exceeds the size limit".into());
    }
    if !request.offset_ms.is_finite()
        || !request.font_size.is_finite()
        || request.font_size <= 0.0
        || !request.scale.is_finite()
        || request.scale <= 0.0
        || !matches!(request.format.as_str(), "srt" | "vtt")
    {
        return Err("Invalid caption import settings".into());
    }
    let mut cues = Vec::new();
    let mut warnings = Vec::new();
    for cue in request.cues {
        if !cue.start_ms.is_finite()
            || !cue.end_ms.is_finite()
            || cue.end_ms <= cue.start_ms
            || cue.text.trim().is_empty()
        {
            warnings.push("Skipped an empty or invalid cue".into());
            continue;
        }
        let from = (cue.start_ms + request.offset_ms).round().max(0.0);
        let to = (cue.end_ms + request.offset_ms).round().max(0.0);
        if !from.is_finite() || !to.is_finite() || to <= from {
            warnings.push("Skipped a cue outside the timeline".into());
            continue;
        }
        cues.push((from, to, cue.text, cue.id, cue.settings));
    }
    if cues.is_empty() {
        return Err("No usable captions found".into());
    }
    cues.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let ranges = resolve_ranges(
        &cues.iter().map(|c| (c.0, c.1, 1.0)).collect::<Vec<_>>(),
        0.0,
    );
    let mut commands = Vec::new();
    let existing = match request.track_id.as_deref() {
        Some(id) => {
            let track = project
                .tracks
                .get(id)
                .ok_or("Caption track does not exist")?;
            if track.group != TrackGroup::Subtitle || track.locked {
                return Err("Caption track is unavailable or locked".into());
            }
            Some(track.id.clone())
        }
        None => project
            .tracks
            .values()
            .filter(|t| t.group == TrackGroup::Subtitle)
            .min_by_key(|t| (t.order, t.id.clone()))
            .map(|t| t.id.clone()),
    };
    let track_id = if let Some(id) = existing {
        if project.tracks.get(&id).is_some_and(|t| t.locked) {
            return Err("Caption track is locked".into());
        }
        id
    } else {
        let order = project
            .tracks
            .values()
            .map(|t| t.order)
            .max()
            .unwrap_or(-1)
            .saturating_add(1);
        let mut track = crate::reducer::text::make_text_track(order);
        track.track_type = TrackType::Caption;
        track.group = TrackGroup::Subtitle;
        track.name = "S1".into();
        let id = track.id.clone();
        commands.push(EditorCommand::AddTrack { track });
        id
    };
    let mut clip_ids = Vec::new();
    let mut specs = Vec::new();
    for ((_, _, text, cue_id, cue_settings), range) in cues.into_iter().zip(ranges) {
        if range.shift != 0.0 {
            warnings.push("Shifted an overlapping cue".into());
        }
        let tokens: Vec<&str> = text.split_whitespace().collect();
        let total: usize = tokens
            .iter()
            .map(|t| t.graphemes(true).count().max(1))
            .sum();
        let mut consumed = 0usize;
        let words: Vec<_> = tokens.iter().map(|word| {
            let start = range.from + (range.to - range.from) * consumed as f64 / total as f64;
            consumed += word.graphemes(true).count().max(1);
            let end = range.from + (range.to - range.from) * consumed as f64 / total as f64;
            json!({"word": word, "start": start, "end": end, "is_keyword": false, "is_power": false})
        }).collect();
        specs.push(FilePreview {
            from: range.from,
            to: range.to,
            text: text.clone(),
            words: words.clone(),
            word_timing_source: "synthetic",
        });
        let mut clip = crate::reducer::text::make_text_clip(&track_id, range.from, true);
        clip.display = TimeRange {
            from: range.from,
            to: range.to,
        };
        clip.trim = TimeRange {
            from: 0.0,
            to: range.to - range.from,
        };
        clip.transform.scale_x = request.scale;
        clip.transform.scale_y = request.scale;
        clip.details = json!({
            "text": text, "fontSize": request.font_size, "fontFamily": request.font_family,
            "fontUrl": request.font_url, "textAlign": "center", "words": words,
            "wordTimingSource": "synthetic", "appearedColor": "#FFFFFF",
            "activeColor": "#A0D83E", "activeFillColor": "transparent", "color": "#FFFFFF",
            "effects": {"stroke": {"enabled": true, "layers": [{"color":"#000000","width":2,"opacity":1}]}}
        });
        clip.metadata = Some(json!({"sourceUrl": request.source_name,
            "importedCaptionFile": {"format": request.format, "cueId": cue_id, "settings": cue_settings}, "words": words}));
        clip_ids.push(clip.id.clone());
        commands.push(EditorCommand::AddClip {
            clip,
            trackId: Some(track_id.clone()),
        });
    }
    Ok(FileImportPlan {
        commands,
        clip_ids,
        track_id,
        warnings,
        specs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::create_empty_project;

    fn request() -> FileImportRequest {
        FileImportRequest {
            cues: vec![
                FileCue {
                    start_ms: 0.0,
                    end_ms: 1000.0,
                    text: "hello world".into(),
                    id: Some("cue-1".into()),
                    settings: Some("align:start".into()),
                },
                FileCue {
                    start_ms: 800.0,
                    end_ms: 850.0,
                    text: "short".into(),
                    id: None,
                    settings: None,
                },
            ],
            offset_ms: 100.0,
            track_id: None,
            source_name: "test.srt".into(),
            format: "srt".into(),
            font_size: 32.0,
            font_family: "Inter".into(),
            font_url: String::new(),
            scale: 1.0,
        }
    }

    #[test]
    fn plans_native_clips_and_preserves_short_cues() {
        let p = create_empty_project("test");
        let plan = plan(&p, request()).unwrap();
        assert_eq!(plan.clip_ids.len(), 2);
        assert_eq!(plan.specs[0].from, 100.0);
        assert_eq!(plan.specs[0].to, 900.0);
        assert_eq!(plan.specs[1].to - plan.specs[1].from, 50.0);
        assert_eq!(plan.commands.len(), 3);
        let EditorCommand::AddClip { clip, .. } = &plan.commands[1] else { panic!("expected caption") };
        assert_eq!(clip.metadata.as_ref().unwrap()["importedCaptionFile"]["cueId"], "cue-1");
        assert_eq!(clip.metadata.as_ref().unwrap()["importedCaptionFile"]["settings"], "align:start");
    }

    #[test]
    fn rejects_missing_track_and_invalid_settings() {
        let p = create_empty_project("test");
        let mut req = request();
        req.track_id = Some("missing".into());
        assert!(plan(&p, req).is_err());
        let mut req = request();
        req.offset_ms = f64::NAN;
        assert!(plan(&p, req).is_err());
    }
}
